//! A room's brief as its session is told of it (docs/bmo-window.md, 「What every round carries」): the
//! `[room-brief]` line a round opens with where the session does not hold the brief as it stands.

use sea_orm::ConnectionTrait;
use serde::{Deserialize, Serialize};

use super::output_language::generation_of;
use crate::receiver::Receiver;
use crate::roads::brief::brief;
use crate::room_record::setting::{ROOM, RoomSetting};
use crate::store::settings;
use crate::{Fault, now_ms};
use receiver_policy::chat_round::CHAT_ROUND;

/// What each session was last told of each room's brief.
pub const TOLD: RoomSetting = RoomSetting {
  prefix: "brief_told:",
  parts: &["session", ROOM],
  why: "the brief of the room a session was last told",
};
crate::room_setting!(TOLD);

/// The brief a session was told, on the generation it stood on.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Record {
  generation: Option<i64>,
  brief: String,
}

/// A brief's line a round's prompt carries, recorded once the round's send is taken.
#[derive(Debug)]
pub struct Told {
  chat_id: i64,
  session: String,
  record: Record,
}

/// The line a round of the room going on `session` opens with, where the room has a brief that session and
/// generation have not been told as it stands.
pub async fn line(
  receiver: &Receiver,
  chat_id: i64,
  session: &str,
) -> Result<Option<(String, Told)>, Fault> {
  let Some(brief) = brief(receiver.db(), chat_id).await? else {
    return Ok(None);
  };
  let record = Record {
    generation: generation_of(receiver, session).await,
    brief,
  };
  let kept: Option<Record> = settings::get(receiver.db(), &TOLD.key(chat_id, &[session]))
    .await?
    .and_then(|kept| serde_json::from_str(&kept).ok());

  if kept.as_ref() == Some(&record) {
    return Ok(None);
  }

  let line = super::instructions::plain(&CHAT_ROUND.room_brief.tag, &record.brief, now_ms());
  let told = Told {
    chat_id,
    session: session.to_owned(),
    record,
  };

  Ok(Some((line, told)))
}

/// The line recorded as told, its round's send taken by `session`, which names a session that had no generation
/// yet when the line was made.
pub async fn told(receiver: &Receiver, told: Told, session: Option<&str>) {
  let Told {
    chat_id,
    session: mut taken,
    mut record,
  } = told;

  if record.generation.is_none() {
    if let Some(session) = session {
      taken = session.to_owned();
    }

    record.generation = generation_of(receiver, &taken).await;
  }

  let Ok(value) = serde_json::to_string(&record) else {
    return;
  };
  let key = TOLD.key(chat_id, &[&taken]);

  if let Err(why) = settings::set(receiver.db(), &key, &value).await {
    eprintln!("the brief told under {key} was not recorded: {}", why.detail);
  }
}

/// What a session was told of any room's brief, let go: a folded or ended session holds none of it.
pub async fn forget(db: &impl ConnectionTrait, session: &str) -> Result<(), Fault> {
  let prefix = format!("{}{session}:", TOLD.prefix);

  for (room, _) in settings::named(db, &prefix).await? {
    settings::forget(db, &format!("{prefix}{room}")).await?;
  }

  Ok(())
}
