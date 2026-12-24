//! The rows the receiver reads and writes as it judges a message (docs/store.md): a room's settings, its title and
//! read position, the messages themselves, and the mode the deployment listens in.

use std::collections::BTreeSet;

use sea_orm::{ConnectionTrait, DatabaseConnection, DbErr, QueryResult};

use super::Inbound;
use crate::room_record::{As, RoomHolding, Rows};
use crate::{Fault, all, chat_ids, one, run};

// A room's picture is a row of the pictures naming the room as its subject, and its file.
crate::room_holding!(RoomHolding::Goes {
  rows: Rows {
    table: "avatars",
    condition: "kind = 'room' AND subject_id = $1",
    room: As::Number,
    reads: &[],
  },
  column: None,
  files: Some("path"),
  why: "the picture a room wears is part of its registration",
});

// The largest number a room is told apart by without losing a digit on any reader of the database.
const SAFE_INTEGER: i64 = (1 << 53) - 1;

/// Whether a room's messages can be kept: every room whose number the database holds whole.
pub fn is_numbered_whole(chat_id: i64) -> bool {
  (-SAFE_INTEGER..=SAFE_INTEGER).contains(&chat_id)
}

/// Whether a room's registration stands: the database holds a row the receiver writes as it first sees the room — a
/// chat service's numbering of it, its title, a message kept from it, or its mode where it was added. Removing a
/// registration takes all four (docs/receiver.md, 「Removing a room's registration」).
pub async fn is_registered<C: ConnectionTrait>(db: &C, chat_id: i64) -> Result<bool, Fault> {
  Ok(
    one(
      db,
      r#"SELECT 1 AS "one" WHERE EXISTS (SELECT 1 FROM "provider_rooms" WHERE "chat_id" = $1)
           OR EXISTS (SELECT 1 FROM "chat_titles" WHERE "chat_id" = $1)
           OR EXISTS (SELECT 1 FROM "messages" WHERE "chat_id" = $1)
           OR EXISTS (SELECT 1 FROM "added_rooms" WHERE "chat_id" = $1)"#,
      vec![chat_id.into()],
    )
    .await?
    .is_some(),
  )
}

/// Every room whose registration stands, by the same four rows [`is_registered`] reads.
pub async fn registered_rooms(db: &DatabaseConnection) -> Result<Vec<i64>, Fault> {
  all(
    db,
    r#"SELECT "chat_id" FROM "provider_rooms" UNION SELECT "chat_id" FROM "chat_titles"
       UNION SELECT DISTINCT "chat_id" FROM "messages" UNION SELECT "chat_id" FROM "added_rooms"
       ORDER BY "chat_id""#,
    vec![],
  )
  .await?
  .iter()
  .map(|row| row.try_get::<i64>("", "chat_id").map_err(Fault::from))
  .collect()
}

/// Where work kept from a room is told: the room it was filed from, or a private room found off an account once
/// that room's registration is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeptWorkRoom {
  /// The chat told; none where the room is removed and no private room stands to be told in.
  pub chat_id: Option<i64>,
  /// The room it was filed from, where that room's registration is gone and a private room is told instead.
  pub removed: Option<i64>,
}

/// Where the news, the questions and the answers of work filed from a room go: that room while its registration
/// stands, and the `fallback` room the caller found off an account once it is removed, never into a platform chat a
/// send would register again (docs/receiver.md, 「Removing a room's registration」).
pub async fn kept_work_room<C: ConnectionTrait>(
  db: &C,
  chat_id: i64,
  fallback: Option<i64>,
) -> Result<KeptWorkRoom, Fault> {
  Ok(KeptWorkRoom::of(chat_id, fallback, is_registered(db, chat_id).await?))
}

impl KeptWorkRoom {
  /// Where work filed from a room is told, for a room whose registration is known to stand or to be gone.
  pub fn of(chat_id: i64, fallback: Option<i64>, registered: bool) -> Self {
    let removed = fallback != Some(chat_id) && !registered;

    Self {
      chat_id: if removed { fallback } else { Some(chat_id) },
      removed: removed.then_some(chat_id),
    }
  }
}

/// A room put on the listen list with the owner's allow command, and any denial of it let go.
pub async fn allow_chat(db: &DatabaseConnection, chat_id: i64) -> Result<(), Fault> {
  run(db, r#"DELETE FROM "denied_chats" WHERE "chat_id" = $1"#, vec![chat_id.into()]).await?;
  run(
    db,
    r#"INSERT INTO "allowed_chats" ("chat_id") VALUES ($1) ON CONFLICT DO NOTHING"#,
    vec![chat_id.into()],
  )
  .await
  .map(drop)
}

/// A room taken off the listen list with the owner's deny command and denied, so nothing else that stands it on the
/// console's room list makes it listened to (docs/wake.md, 「Who reaches the session」).
pub async fn deny_chat(db: &DatabaseConnection, chat_id: i64) -> Result<(), Fault> {
  run(db, r#"DELETE FROM "allowed_chats" WHERE "chat_id" = $1"#, vec![chat_id.into()]).await?;
  run(
    db,
    r#"INSERT INTO "denied_chats" ("chat_id") VALUES ($1) ON CONFLICT DO NOTHING"#,
    vec![chat_id.into()],
  )
  .await
  .map(drop)
}

/// The rooms the owner denied and has not allowed since.
pub async fn denied<C: ConnectionTrait>(db: &C) -> Result<BTreeSet<i64>, Fault> {
  chat_ids(db, r#"SELECT "chat_id" FROM "denied_chats""#, vec![]).await
}

/// The listen list: the rooms the owner allowed with his allow command and has not denied since (docs/store.md,
/// 「The tables」). It gates no message; the console reads it to tell a room he uses from one a chat service
/// merely numbered.
pub async fn listen_list<C: ConnectionTrait>(db: &C) -> Result<BTreeSet<i64>, Fault> {
  chat_ids(db, r#"SELECT "chat_id" FROM "allowed_chats""#, vec![]).await
}

pub async fn set_chat_title<C: ConnectionTrait>(db: &C, chat_id: i64, title: &str) -> Result<(), Fault> {
  run(
    db,
    r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES ($1, $2)
       ON CONFLICT ("chat_id") DO UPDATE SET "title" = excluded."title""#,
    vec![chat_id.into(), title.into()],
  )
  .await
  .map(drop)
}

/// A room's kept title replaced by what its chat service calls the room now (docs/receiver.md, 「A room's
/// title」): a blank title changes nothing, and one equal to the kept title writes nothing. Whether the kept title
/// changed.
pub async fn retitle<C: ConnectionTrait>(db: &C, chat_id: i64, title: &str) -> Result<bool, Fault> {
  if title.trim().is_empty() {
    return Ok(false);
  }

  let written = run(
    db,
    r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES ($1, $2)
       ON CONFLICT ("chat_id") DO UPDATE SET "title" = excluded."title"
       WHERE "chat_titles"."title" IS DISTINCT FROM excluded."title""#,
    vec![chat_id.into(), title.into()],
  )
  .await?;

  Ok(written > 0)
}

/// A message written down, or written again where the room already holds its number, as the same message read
/// again (docs/messages.md, 「The archive」): the sender's number, time, words, reply, road and album are taken from
/// it, and what the receiver wrote of the row stands — the answer's wait and round, the record's edit, deletion and
/// pin, the hearing and a stored picture the message brings none of, and, where the message names no agent, the
/// kept agent's name and voice. The agent whose words these are and the voice they went out in are set on a send
/// the receiver archives itself and on a provider's line under the room's own number, and none on any other message
/// a provider handed over (docs/store.md, 「The tables」). Its words and transcript are written as they came. A
/// message written for the first time is a `spoken` signal for the brain, in the same write (docs/receiver.md,
/// 「What the brain is told happened」).
pub async fn save_message(
  db: &DatabaseConnection,
  message: &Inbound,
  agent_name: Option<&str>,
  voice: Option<&str>,
) -> Result<(), Fault> {
  run(
    db,
    r#"WITH "kept" AS (
       INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "image_path", "image_state", "transcript", "voice_seconds", "voice_state", "reply_to_message_id", "quoted_passage", "via", "album", "agent_name", "voice", "reader_account")
       VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)
       ON CONFLICT ("chat_id", "message_id") DO UPDATE SET "sender_id" = excluded."sender_id",
         "sender_name" = CASE WHEN excluded."agent_name" IS NULL AND "messages"."agent_name" IS NOT NULL
           THEN "messages"."sender_name" ELSE excluded."sender_name" END,
         "sent_at" = excluded."sent_at",
         "text" = CASE WHEN "messages"."edited_at" IS NULL AND "messages"."deleted_at" IS NULL
           THEN excluded."text" ELSE "messages"."text" END,
         "image_path" = COALESCE(excluded."image_path", "messages"."image_path"),
         "image_state" = COALESCE(excluded."image_state", "messages"."image_state"),
         "transcript" = COALESCE(excluded."transcript", "messages"."transcript"),
         "voice_seconds" = COALESCE(excluded."voice_seconds", "messages"."voice_seconds"),
         "voice_state" = COALESCE(excluded."voice_state", "messages"."voice_state"),
         "reply_to_message_id" = excluded."reply_to_message_id", "quoted_passage" = excluded."quoted_passage",
         "via" = excluded."via", "album" = excluded."album",
         "agent_name" = COALESCE(excluded."agent_name", "messages"."agent_name"),
         "voice" = CASE WHEN excluded."agent_name" IS NULL THEN "messages"."voice" ELSE excluded."voice" END,
         "reader_account" = COALESCE(excluded."reader_account", "messages"."reader_account")
       RETURNING "chat_id", "message_id", "sender_id", "sent_at", "agent_name", (xmax = 0) AS "new"
       )
       INSERT INTO "brain_signals" ("id", "event", "chat_id", "sender_id", "agent", "at")
       SELECT 'spoken:' || "chat_id" || ':' || "message_id" || ':' || "sent_at", 'spoken', "chat_id", "sender_id",
         "agent_name", "sent_at"
       FROM "kept" WHERE "new" AND ("sender_id" IS NOT NULL OR "agent_name" IS NOT NULL)
       ON CONFLICT ("id") DO NOTHING"#,
    vec![
      message.chat_id.into(),
      message.message_id.into(),
      message.sender_id.into(),
      message.sender_name.clone().into(),
      message.sent_at.into(),
      message.text.clone().into(),
      message.image_path.clone().into(),
      message.image_state.clone().into(),
      message.transcript.clone().into(),
      message.voice_seconds.into(),
      message.voice_state.clone().into(),
      message.reply_to_message_id.into(),
      message.quoted_passage.clone().into(),
      message.via.clone().into(),
      message.album.into(),
      agent_name.into(),
      voice.into(),
      message.reader_account.into(),
    ],
  )
  .await
  .map(drop)
}

/// The words typed with a message's file, empty where none were.
pub async fn save_caption(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
  caption: &str,
) -> Result<(), Fault> {
  run(
    db,
    r#"UPDATE "messages" SET "caption" = $1 WHERE "chat_id" = $2 AND "message_id" = $3"#,
    vec![caption.into(), chat_id.into(), message_id.into()],
  )
  .await
  .map(drop)
}

/// Where a message's file stands while none is kept: `gathering` on its way, `failed` where it cannot arrive, none
/// otherwise.
pub async fn set_file_state(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
  state: Option<&str>,
) -> Result<(), Fault> {
  run(
    db,
    r#"UPDATE "messages" SET "file_state" = $1 WHERE "chat_id" = $2 AND "message_id" = $3"#,
    vec![state.map(str::to_owned).into(), chat_id.into(), message_id.into()],
  )
  .await
  .map(drop)
}

/// The words a kept message is judged by for waking: those typed with its file where the row keeps them, else
/// `text`.
pub async fn wake_words(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
  text: &str,
) -> Result<String, Fault> {
  let row = one(
    db,
    r#"SELECT "caption" FROM "messages" WHERE "chat_id" = $1 AND "message_id" = $2"#,
    vec![chat_id.into(), message_id.into()],
  )
  .await?;
  let caption = row.map(|row| row.try_get::<Option<String>>("", "caption")).transpose()?.flatten();

  Ok(caption.unwrap_or_else(|| text.to_owned()))
}

/// What a voice note's recording was heard as: its transcript, how long it ran and whether it could be heard.
pub async fn set_voice(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
  transcript: Option<&str>,
  seconds: Option<f64>,
  state: &str,
) -> Result<(), Fault> {
  run(
    db,
    r#"UPDATE "messages" SET "transcript" = $1, "voice_seconds" = $2, "voice_state" = $3
       WHERE "chat_id" = $4 AND "message_id" = $5"#,
    vec![
      transcript.map(|one| one.to_owned()).into(),
      seconds.into(),
      state.into(),
      chat_id.into(),
      message_id.into(),
    ],
  )
  .await
  .map(drop)
}

// A kept row as the receiver hands a message on. A row that names no road of its own is read as having come in on
// `via`.
fn inbound_of(row: &QueryResult, via: &str) -> Result<Inbound, DbErr> {
  Ok(Inbound {
    chat_id: row.try_get("", "chat_id")?,
    message_id: row.try_get("", "message_id")?,
    sender_id: row.try_get("", "sender_id")?,
    sender_name: row.try_get("", "sender_name")?,
    sent_at: row.try_get("", "sent_at")?,
    text: row.try_get("", "text")?,
    image_path: row.try_get("", "image_path")?,
    image_state: row.try_get("", "image_state")?,
    transcript: row.try_get("", "transcript")?,
    voice_seconds: row.try_get("", "voice_seconds")?,
    voice_state: row.try_get("", "voice_state")?,
    reply_to_message_id: row.try_get("", "reply_to_message_id")?,
    quoted_passage: row.try_get("", "quoted_passage")?,
    via: row.try_get::<Option<String>>("", "via")?.unwrap_or_else(|| via.to_owned()),
    reader_account: row.try_get("", "reader_account")?,
    mode: None,
    via_reader: None,
    agents_own: Some(row.try_get::<Option<String>>("", "agent_name")?.is_some()),
    album: row.try_get("", "album")?,
  })
}

/// The agent whose words the room keeps under a number, where it keeps a line of an agent's there.
pub async fn kept_agent(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
) -> Result<Option<String>, Fault> {
  let row = one(
    db,
    r#"SELECT "agent_name" FROM "messages" WHERE "chat_id" = $1 AND "message_id" = $2"#,
    vec![chat_id.into(), message_id.into()],
  )
  .await?;

  Ok(row.map(|row| row.try_get::<Option<String>>("", "agent_name")).transpose()?.flatten())
}

/// One kept message, or nothing where the room holds no message under that number.
pub async fn message(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
  via: &str,
) -> Result<Option<Inbound>, Fault> {
  let row = one(
    db,
    r#"SELECT * FROM "messages" WHERE "chat_id" = $1 AND "message_id" = $2"#,
    vec![chat_id.into(), message_id.into()],
  )
  .await?;

  Ok(row.map(|row| inbound_of(&row, via)).transpose()?)
}

// The rows of a room's record that are its conversation: every message but one of kind `thinking`, which the room
// is shown and no round is handed (docs/messages.md, 「A working round's thinking」).
const SPOKEN: &str = r#""kind" IS DISTINCT FROM 'thinking'"#;

/// SQL for whether the row aliased `line` stands after the row aliased `mark` as a read position counts a room's
/// lines: by when each was written down where either was said or heard in a live talk, whose `sent_at` is its
/// sound's and may be earlier than lines already read; else by when each was sent and then written down.
pub fn stands_after(line: &str, mark: &str) -> String {
  format!(
    r#"(CASE WHEN "{line}"."live" IS NOT NULL OR "{mark}"."live" IS NOT NULL THEN "{line}"."rowid" > "{mark}"."rowid"
        ELSE ("{line}"."sent_at", "{line}"."rowid") > ("{mark}"."sent_at", "{mark}"."rowid") END)"#
  )
}

/// The line a read position that has taken `among` stands at, or every line of the room where none are named: the
/// later written down of the last one sent and the last one of a live talk, so nothing before it reads as new.
pub async fn mark_of(
  db: &DatabaseConnection,
  chat_id: i64,
  among: Option<&[i64]>,
) -> Result<Option<i64>, Fault> {
  if among.is_some_and(<[i64]>::is_empty) {
    return Ok(None);
  }

  let held = among.map_or_else(String::new, |ids| {
    let marks: Vec<String> = (0..ids.len()).map(|at| format!("${}", at + 2)).collect();

    format!(r#" AND "message_id" IN ({})"#, marks.join(", "))
  });
  let mut values = vec![chat_id.into()];

  values.extend(among.unwrap_or_default().iter().map(|&id| id.into()));

  let row = one(
    db,
    &format!(
      r#"SELECT "message_id" FROM (
           (SELECT "message_id", "rowid" FROM "messages" WHERE "chat_id" = $1 AND {SPOKEN}{held}
              ORDER BY "sent_at" DESC, "rowid" DESC LIMIT 1)
           UNION ALL
           (SELECT "message_id", "rowid" FROM "messages" WHERE "chat_id" = $1 AND "live" IS NOT NULL{held}
              ORDER BY "rowid" DESC LIMIT 1)
         ) "last" ORDER BY "rowid" DESC LIMIT 1"#
    ),
    values,
  )
  .await?;

  Ok(row.map(|row| row.try_get("", "message_id")).transpose()?)
}

/// Whether a line of the room heard sounding was kept as the answer to `part`, with the stages of its time.
pub async fn answered_aloud(db: &DatabaseConnection, chat_id: i64, part: i64) -> Result<bool, Fault> {
  let found = one(
    db,
    r#"SELECT 1 AS "one" FROM "messages" WHERE "chat_id" = $1 AND "kind" = $2
       AND "live"::jsonb ->> 'answers' = $3 AND "live"::jsonb -> 'stages' IS NOT NULL LIMIT 1"#,
    vec![chat_id.into(), crate::chat::live::SAID.into(), part.to_string().into()],
  )
  .await?;

  Ok(found.is_some())
}

/// Whether the message left the room.
pub async fn is_deleted(db: &DatabaseConnection, chat_id: i64, message_id: i64) -> Result<bool, Fault> {
  let found = one(
    db,
    r#"SELECT 1 AS "one" FROM "messages" WHERE "chat_id" = $1 AND "message_id" = $2 AND "deleted_at" IS NOT NULL"#,
    vec![chat_id.into(), message_id.into()],
  )
  .await?;

  Ok(found.is_some())
}

/// Whether the room's record holds the message.
pub async fn holds_message<C: ConnectionTrait>(
  db: &C,
  chat_id: i64,
  message_id: i64,
) -> Result<bool, Fault> {
  let sql = r#"SELECT 1 AS "one" FROM "messages" WHERE "chat_id" = $1 AND "message_id" = $2"#;

  Ok(one(db, sql, vec![chat_id.into(), message_id.into()]).await?.is_some())
}

/// Whether a session has seen the room.
pub async fn session_saw<C: ConnectionTrait>(db: &C, session: &str, chat_id: i64) -> Result<bool, Fault> {
  let sql = r#"SELECT 1 AS "one" FROM "bmo_session_rooms" WHERE "session_id" = $1 AND "chat_id" = $2"#;

  Ok(one(db, sql, vec![session.into(), chat_id.into()]).await?.is_some())
}

/// A supervisor added to those the room names; one it names already stays as it is.
pub async fn add_supervisor<C: ConnectionTrait>(
  db: &C,
  chat_id: i64,
  supervisor: &str,
) -> Result<(), Fault> {
  run(
    db,
    r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2) ON CONFLICT DO NOTHING"#,
    vec![chat_id.into(), supervisor.into()],
  )
  .await
  .map(drop)
}

/// The room's latest messages, oldest first in the room's line: by when each was sent, and then by when it was
/// written down, with the row of the room's record each stands at. A thinking message is none of them.
pub async fn recent_rows(
  db: &DatabaseConnection,
  chat_id: i64,
  count: u64,
  via: &str,
) -> Result<Vec<(i64, Inbound)>, Fault> {
  let rows = all(
    db,
    &format!(
      r#"SELECT * FROM (SELECT * FROM "messages" WHERE "chat_id" = $1 AND {SPOKEN} ORDER BY "sent_at" DESC, "rowid" DESC LIMIT $2) "m"
         ORDER BY "sent_at", "rowid""#
    ),
    vec![chat_id.into(), i64::try_from(count).unwrap_or(i64::MAX).into()],
  )
  .await?;
  let mut found = Vec::with_capacity(rows.len());

  for row in &rows {
    found.push((row.try_get("", "rowid")?, inbound_of(row, via)?));
  }

  Ok(found)
}

/// How many of the room's messages were written down after one row of its record, a thinking message never
/// counted.
pub async fn count_since_row(db: &DatabaseConnection, chat_id: i64, after: i64) -> Result<i64, Fault> {
  let row = one(
    db,
    &format!(
      r#"SELECT COUNT(*) AS "standing" FROM "messages" WHERE "chat_id" = $1 AND "rowid" > $2 AND {SPOKEN}"#
    ),
    vec![chat_id.into(), after.into()],
  )
  .await?;

  Ok(row.map(|row| row.try_get::<i64>("", "standing")).transpose()?.unwrap_or(0))
}

/// The room's messages written down after one row of the room's record, oldest first, with the row each stands
/// at; a thinking message is none of them.
pub async fn messages_since_row(
  db: &DatabaseConnection,
  chat_id: i64,
  after: i64,
  via: &str,
) -> Result<Vec<(i64, Inbound)>, Fault> {
  let rows = all(
    db,
    &format!(
      r#"SELECT * FROM "messages" WHERE "chat_id" = $1 AND "rowid" > $2 AND {SPOKEN} ORDER BY "sent_at", "rowid""#
    ),
    vec![chat_id.into(), after.into()],
  )
  .await?;
  let mut found = Vec::with_capacity(rows.len());

  for row in &rows {
    found.push((row.try_get("", "rowid")?, inbound_of(row, via)?));
  }

  Ok(found)
}

/// The room's latest messages, oldest first in the room's line: by when each was sent, and then by when it was
/// written down.
pub async fn recent_messages(
  db: &DatabaseConnection,
  chat_id: i64,
  count: u64,
  via: &str,
) -> Result<Vec<Inbound>, Fault> {
  Ok(
    recent_rows(db, chat_id, count, via)
      .await?
      .into_iter()
      .map(|(_, message)| message)
      .collect(),
  )
}

/// The room's messages after one as a read position counts them (`stands_after`), in the order they were sent, or
/// after its number where the room no longer holds it.
pub async fn messages_after(
  db: &DatabaseConnection,
  chat_id: i64,
  after: i64,
  via: &str,
) -> Result<Vec<Inbound>, Fault> {
  let rows = all(
    db,
    &format!(
      r#"SELECT "m".* FROM "messages" "m"
         LEFT JOIN "messages" "c" ON "c"."chat_id" = $1 AND "c"."message_id" = $2
         WHERE "m"."chat_id" = $1 AND "m".{SPOKEN}
           AND CASE WHEN "c"."message_id" IS NULL THEN "m"."message_id" > $2 ELSE {} END
         ORDER BY "m"."sent_at", "m"."rowid""#,
      stands_after("m", "c")
    ),
    vec![chat_id.into(), after.into()],
  )
  .await?;

  Ok(rows.iter().map(|row| inbound_of(row, via)).collect::<Result<_, _>>()?)
}

/// Which of `messages` in a room the record keeps as an agent's line, each under the name of the agent it keeps
/// that line for: the row names its agent, set there by the one decision that settles whose a line is
/// (`docs/messages.md`, 「The archive」). A sender's number settles nothing of it: in a room read through a
/// person's account the person's lines and the agent's share one number.
///
/// A row the record marks an agent's line and gives back no readable number or name is a failure of this read,
/// never a person's line: the whose of that row is unsettled, and a reading that must not guess reads the whole
/// read's failure as it reads one the database refused.
pub async fn agent_lines(
  db: &DatabaseConnection,
  chat_id: i64,
  messages: &[Inbound],
) -> Result<std::collections::HashMap<i64, String>, Fault> {
  let Some(first) = messages.iter().map(|message| message.message_id).min() else {
    return Ok(Default::default());
  };
  let rows = all(
    db,
    r#"SELECT "message_id", "agent_name" FROM "messages" WHERE "chat_id" = $1 AND "agent_name" IS NOT NULL AND "message_id" >= $2"#,
    vec![chat_id.into(), first.into()],
  )
  .await?;
  let named: std::collections::HashSet<i64> = messages.iter().map(|message| message.message_id).collect();
  let mut lines = std::collections::HashMap::new();

  for row in rows.iter() {
    let id = row.try_get::<i64>("", "message_id").map_err(|why| {
      Fault::new(format!("a line of room {chat_id} kept as an agent's gave back no number: {why}"))
    })?;

    if !named.contains(&id) {
      continue;
    }

    let agent = row.try_get::<String>("", "agent_name").map_err(|why| {
      Fault::new(format!("line {id} of room {chat_id} is kept as an agent's with no name: {why}"))
    })?;

    lines.insert(id, agent);
  }

  Ok(lines)
}

/// Which of `messages` in a room the record keeps as an agent's line.
pub async fn agent_message_ids(
  db: &DatabaseConnection,
  chat_id: i64,
  messages: &[Inbound],
) -> Result<std::collections::HashSet<i64>, Fault> {
  Ok(agent_lines(db, chat_id, messages).await?.into_keys().collect())
}

/// The name a room's own service last showed a sender by there: their latest row that came in on any road but
/// the record's own, whose rows are the console's; none where no such row names them.
pub async fn shown_name(
  db: &DatabaseConnection,
  chat_id: i64,
  sender_id: i64,
  record: &str,
) -> Result<Option<String>, Fault> {
  let row = one(
    db,
    r#"SELECT "sender_name" FROM "messages" WHERE "chat_id" = $1 AND "sender_id" = $2
       AND ("via" IS NULL OR "via" <> $3) ORDER BY "sent_at" DESC, "rowid" DESC LIMIT 1"#,
    vec![chat_id.into(), sender_id.into(), record.into()],
  )
  .await?;

  Ok(
    row
      .map(|row| row.try_get::<String>("", "sender_name"))
      .transpose()?
      .filter(|name| !name.trim().is_empty()),
  )
}

/// The room's read position moved to a message.
pub async fn set_last_read(db: &DatabaseConnection, chat_id: i64, message_id: i64) -> Result<(), Fault> {
  run(
    db,
    r#"INSERT INTO "chat_reads" ("chat_id", "last_read_message_id") VALUES ($1, $2)
       ON CONFLICT ("chat_id") DO UPDATE SET "last_read_message_id" = excluded."last_read_message_id""#,
    vec![chat_id.into(), message_id.into()],
  )
  .await
  .map(drop)
}

/// How long the room waited for an answer, from when it was asked to now, written onto the message it went out
/// as; nothing where the moment asked lies ahead. Both moments are epoch milliseconds and the wait is kept in
/// seconds.
pub async fn record_answer_wait(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
  asked_at: i64,
  sent_at: i64,
) -> Result<(), Fault> {
  if sent_at < asked_at {
    return Ok(());
  }

  run(
    db,
    r#"UPDATE "messages" SET "answer_seconds" = $1 WHERE "chat_id" = $2 AND "message_id" = $3"#,
    vec![((sent_at - asked_at) / 1_000).into(), chat_id.into(), message_id.into()],
  )
  .await
  .map(drop)
}

/// The round a message went out in, named on its row.
pub async fn mark_message_round(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
  round: &str,
) -> Result<(), Fault> {
  run(
    db,
    r#"UPDATE "messages" SET "round" = $1 WHERE "chat_id" = $2 AND "message_id" = $3"#,
    vec![round.into(), chat_id.into(), message_id.into()],
  )
  .await
  .map(drop)
}

/// The title the room goes by, where it has one.
pub async fn chat_title(db: &DatabaseConnection, chat_id: i64) -> Result<Option<String>, Fault> {
  let row =
    one(db, r#"SELECT "title" FROM "chat_titles" WHERE "chat_id" = $1"#, vec![chat_id.into()]).await?;

  Ok(row.map(|row| row.try_get("", "title")).transpose()?)
}

/// Whether a message carries a file a person handed over — a voice note, a sound, a video or a document — that the
/// room's store kept or tried to keep.
pub async fn carries_file(db: &DatabaseConnection, chat_id: i64, message_id: i64) -> Result<bool, Fault> {
  Ok(
    one(
      db,
      r#"SELECT 1 AS "one" FROM "collected_items"
         WHERE "chat_id" = $1 AND "message_id" = $2 AND "kind" IN ('audio', 'video', 'animation', 'sticker', 'document') AND "source" NOT LIKE 'agent:%'
         LIMIT 1"#,
      vec![chat_id.into(), message_id.into()],
    )
    .await?
    .is_some(),
  )
}

/// The last message the room's session has read, where it has read any.
pub async fn last_read(db: &DatabaseConnection, chat_id: i64) -> Result<Option<i64>, Fault> {
  let position = one(
    db,
    r#"SELECT "last_read_message_id" FROM "chat_reads" WHERE "chat_id" = $1"#,
    vec![chat_id.into()],
  )
  .await?;

  Ok(position.map(|row| row.try_get("", "last_read_message_id")).transpose()?)
}

/// Whether the room's session has already read this message: it does not stand after the room's read position
/// (`stands_after`).
pub async fn is_read(db: &DatabaseConnection, chat_id: i64, message_id: i64) -> Result<bool, Fault> {
  let Some(last_read) = self::last_read(db, chat_id).await? else {
    return Ok(false);
  };
  let compared = one(
    db,
    &format!(
      r#"SELECT CASE WHEN {} THEN 0 ELSE 1 END AS "earlier" FROM "messages" "m", "messages" "r"
         WHERE "m"."chat_id" = $1 AND "m"."message_id" = $2 AND "r"."chat_id" = $1 AND "r"."message_id" = $3"#,
      stands_after("m", "r")
    ),
    vec![chat_id.into(), message_id.into(), last_read.into()],
  )
  .await?;

  Ok(match compared {
    Some(row) => row.try_get::<i32>("", "earlier")? == 1,
    None => message_id <= last_read,
  })
}

/// A room's own word on opening pictures.
pub async fn set_photo_look(db: &DatabaseConnection, chat_id: i64, look: bool) -> Result<(), Fault> {
  run(
    db,
    r#"INSERT INTO "photo_chats" ("chat_id", "look") VALUES ($1, $2) ON CONFLICT ("chat_id") DO UPDATE SET "look" = excluded."look""#,
    vec![chat_id.into(), i64::from(look).into()],
  )
  .await
  .map(drop)
}

/// One of the operating notices a room can switch off: the `restart` notice.
pub async fn set_notice(db: &DatabaseConnection, chat_id: i64, kind: &str, on: bool) -> Result<(), Fault> {
  run(
    db,
    r#"INSERT INTO "chat_notices" ("chat_id", "kind", "enabled") VALUES ($1, $2, $3)
       ON CONFLICT ("chat_id", "kind") DO UPDATE SET "enabled" = excluded."enabled""#,
    vec![chat_id.into(), kind.into(), i64::from(on).into()],
  )
  .await
  .map(drop)
}

pub async fn set_muted(
  db: &DatabaseConnection,
  chat_id: i64,
  user_id: i64,
  muted: bool,
) -> Result<(), Fault> {
  let sql = if muted {
    r#"INSERT INTO "muted_members" ("chat_id", "user_id") VALUES ($1, $2) ON CONFLICT DO NOTHING"#
  } else {
    r#"DELETE FROM "muted_members" WHERE "chat_id" = $1 AND "user_id" = $2"#
  };

  run(db, sql, vec![chat_id.into(), user_id.into()]).await.map(drop)
}

/// Who a kept message is said by written over: the name it stands under, the agent whose words it holds and the
/// voice it went out in, its sender, words and number left as they are; whether the room held the message at all.
pub async fn set_speaker(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
  name: &str,
  agent_name: &str,
  voice: Option<&str>,
) -> Result<bool, Fault> {
  Ok(
    run(
      db,
      r#"UPDATE "messages" SET "sender_name" = $1, "agent_name" = $2, "voice" = $3
         WHERE "chat_id" = $4 AND "message_id" = $5"#,
      vec![name.into(), agent_name.into(), voice.into(), chat_id.into(), message_id.into()],
    )
    .await?
      > 0,
  )
}

/// A kept message's words written over; whether the room held the message at all. What the platform said of the
/// edit beside the words is the chat service's own, kept there.
pub async fn update_message_text(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
  text: &str,
) -> Result<bool, Fault> {
  Ok(
    run(
      db,
      r#"UPDATE "messages" SET "text" = $1 WHERE "chat_id" = $2 AND "message_id" = $3"#,
      vec![text.to_owned().into(), chat_id.into(), message_id.into()],
    )
    .await?
      > 0,
  )
}
