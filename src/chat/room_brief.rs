//! A room's brief as its session is told of it (docs/bmo-window.md, 「What every round carries」): the
//! `[room-brief]` line a round opens with where the session does not hold the brief as it stands, the room's own
//! and its link's while that is in effect.

use sea_orm::ConnectionTrait;
use serde::{Deserialize, Serialize};

use super::cache::{Route, reset_reason, waits_for_quiet};
use super::generation;
use super::instructions::{self, Notice};
use super::lane::agent_of;
use super::output_language::generation_of;
use crate::receiver::Receiver;
use crate::roads::brief::brief;
use crate::roads::program_room;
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

/// The line a round of the room going on `session` of the lane `lane` opens with, where the room has a brief the
/// session does not hold as it stands.
pub async fn line(
  receiver: &Receiver,
  lane: &str,
  unified: bool,
  chat_id: i64,
  session: &str,
) -> Result<Option<(String, Told)>, Fault> {
  let db = receiver.db();
  let linked = program_room::in_effect(db, &agent_of(lane), chat_id).await?.and_then(|link| link.brief);
  let briefs: Vec<String> = brief(db, chat_id).await?.into_iter().chain(linked).collect();

  if briefs.is_empty() {
    return Ok(None);
  }

  let brief = briefs.join("\n");
  let state = receiver.units().agency.state(session).await.unwrap_or_default();
  // A round is composed before its ask releases a generation the agency opened, or replaces the session, so
  // what either will do is read here: the round's own send is then the fresh session's first.
  let renewing = generation::pending(db, lane, session).await?
    || unified && {
      let asked = Route {
        provider: state.provider.clone().unwrap_or_default(),
        model: state.model.clone().unwrap_or_default(),
        session: Some(session.to_owned()),
        transcript: None,
      };

      reset_reason(db, lane, &asked, &state)
        .await?
        .is_some_and(|reason| !waits_for_quiet(reason))
    };
  let record = Record {
    // A session about to be opened anew names its generation only once the send is taken.
    generation: state.generation.as_i64().filter(|generation| *generation > 0 && !renewing),
    brief,
  };
  let kept: Option<Record> = settings::get(db, &TOLD.key(chat_id, &[session]))
    .await?
    .and_then(|kept| serde_json::from_str(&kept).ok());

  if !renewing && kept.as_ref() == Some(&record) {
    return Ok(None);
  }

  let line = instructions::line(&Notice {
    id: 0,
    text: record.brief.clone(),
    publisher: CHAT_ROUND.room_brief.tag.clone(),
    room: chat_id,
    names_room: true,
    again: false,
    at: now_ms(),
  });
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
