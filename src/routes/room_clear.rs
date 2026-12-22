//! A room's record cleared from the console (docs/receiver.md, 「Clearing a room's record」): every message of the
//! room and every file kept under them go, for everyone, and the room, its members, its agents and its settings
//! stay. The agents' sessions and the chat services' own chats are not touched.

use axum::extract::{RawQuery, State};
use axum::http::StatusCode;
use sea_orm::TransactionTrait;
use serde::Deserialize;
use serde_json::json;

use super::room_removal::files_under;
use super::writable::WritableRoom;
use super::{Answered, Served, answered, refused, store};
use crate::data_root::room_path;
use crate::receiver::Receiver;
use crate::store::Fault;
use crate::{all, one, run};

/// The tables whose rows are the room's messages and what hangs on them. What a number is kept for
/// (`message_number_marks`), what a round or an instruction wrote down and the room's own settings are not here.
const TAKEN: &[&str] = &[
  "message_reactions",
  "message_read_counts",
  "message_metadata",
  "message_undelivered",
  "message_file_asks",
  "collected_items",
  "room_deliveries",
  "people_reads",
  "chat_reads",
  "messages",
];

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ClearAsked {
  #[serde(default)]
  by: String,
}

/// `GET /rooms/{roomId}/own-room`: the supervisor whose default one-to-one room this is, none for any other room.
/// Asks the agency, which the room reads do not.
pub async fn own_room(
  State(served): State<Served>,
  axum::extract::Path(room): axum::extract::Path<i64>,
) -> Answered {
  let receiver: Receiver = (*served.receiver).clone();
  let supervisor = crate::private_rooms::default_room_of(&receiver, room)
    .await
    .map_err(|why| refused(StatusCode::BAD_GATEWAY, "upstream-failed", &why.to_string()))?;

  answered(json!({ "supervisor": supervisor }))
}

// The rows of the room's messages taken in one write, answering how many messages went.
async fn take_rows(receiver: &Receiver, room: i64) -> Result<(u64, Vec<String>), Fault> {
  let transaction = receiver.db().begin().await.map_err(Fault::from)?;
  let mut messages = 0;
  // The folders kept to send the room's messages again, read in the write that takes their rows.
  let kept = all(
    &transaction,
    r#"SELECT "kept_in" FROM "message_undelivered" WHERE "chat_id" = $1 AND "kept_in" IS NOT NULL"#,
    vec![room.into()],
  )
  .await?
  .iter()
  .map(|row| row.try_get::<String>("", "kept_in"))
  .collect::<Result<_, _>>()?;

  for table in TAKEN {
    let taken = run(
      &transaction,
      &format!(r#"DELETE FROM "{table}" WHERE "chat_id" = $1"#),
      vec![room.into()],
    )
    .await?;

    if *table == "messages" {
      messages = taken;
    }
  }

  transaction.commit().await.map_err(Fault::from)?;

  Ok((messages, kept))
}

/// `DELETE /rooms/{roomId}/messages?by=`: the room's messages and kept files cleared, by an account that governs the
/// room, while no round stands in it (docs/receiver.md, 「Clearing a room's record」).
pub async fn clear(State(served): State<Served>, raw: RawQuery, writable: WritableRoom) -> Answered {
  let room = writable.room;
  let asked = super::query::<ClearAsked>(raw)?;
  let receiver: Receiver = (*served.receiver).clone();
  let by = asked.by.trim();

  if by.is_empty() {
    return Err(refused(
      StatusCode::BAD_REQUEST,
      "bad-request",
      "a room is cleared by naming the account in `by`",
    ));
  }

  if !super::governs_room(&receiver, by, room).await? {
    return Err(super::not_room_leader("a room's record is cleared"));
  }

  if crate::room_moves::at_work(&receiver, room) {
    return Err(refused(
      StatusCode::CONFLICT,
      "round-running",
      "a round stands in the room, and its answer would look for a message cleared under it",
    ));
  }

  let present = one(
    receiver.db(),
    r#"SELECT 1 AS "held" FROM "messages" WHERE "chat_id" = $1 LIMIT 1"#,
    vec![room.into()],
  )
  .await
  .map_err(store)?
  .is_some();
  let (messages, kept) =
    if present { take_rows(&receiver, room).await.map_err(store)? } else { (0, vec![]) };

  for folder in kept {
    let held = receiver.data_root().resends().join(folder);

    if let Err(why) = tokio::fs::remove_dir_all(&held).await {
      eprintln!("bmo-receiver: {} kept to send a message again was not removed: {why}", held.display());
    }
  }
  let mut files = 0;

  for folder in [receiver.data_root().collected(), receiver.data_root().images()] {
    let held = room_path(&folder, room);

    files += files_under(&held).len();

    if let Err(why) = tokio::fs::remove_dir_all(&held).await
      && why.kind() != std::io::ErrorKind::NotFound
    {
      return Err(refused(
        StatusCode::INTERNAL_SERVER_ERROR,
        "failed",
        &format!("{}: {why}", held.display()),
      ));
    }
  }

  receiver.news().room_cleared(room);
  eprintln!(
    "bmo-receiver: the room {room}'s record was cleared ({messages} messages, {files} files), as {by} asked"
  );

  answered(json!({ "messages": messages, "files": files }))
}
