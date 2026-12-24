//! A live voice talk on the record (docs/messages.md, 「The live talk」): the talks held open, and what is kept of
//! each part said in one.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::fill_marks;
use sea_orm::DatabaseConnection;
use serde::{Deserialize, Serialize};

use crate::receiver::Inbound;
use crate::roads::providers::SaidBy;
use crate::{Fault, all, one, run};

/// The kind of a part said in a live talk.
pub const LIVE: &str = "live";

// The kind older rows of a live talk were handed on under.
const LIVE_HANDED: &str = "live-handed";

// The talks held open at once.
const TALKS: usize = 64;

/// The agent's voice a part was said over: its message and how many seconds of it were heard.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Cut {
  pub message_id: i64,
  pub seconds: f64,
}

/// How a part of a live talk was said.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
  /// The silence between the speaker's part before and this one; none for a talk's first.
  pub after_ms: Option<u64>,
  /// Whether the speaker did not sound finished, or was speaking on already.
  pub more: bool,
  pub cut: Option<Cut>,
  /// Whether the engine has no more to tell of who said it; a line kept with no word of it is so.
  #[serde(default = "nothing_more")]
  pub settled: bool,
}

fn nothing_more() -> bool {
  true
}

/// The line kept as a part of a live talk.
pub async fn keep_part(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
  part: &Part,
) -> Result<(), Fault> {
  let part = serde_json::to_string(part).map_err(|why| Fault::new(why.to_string()))?;

  run(
    db,
    r#"UPDATE "messages" SET "kind" = $3, "live" = $4 WHERE "chat_id" = $1 AND "message_id" = $2"#,
    vec![chat_id.into(), message_id.into(), LIVE.into(), part.into()],
  )
  .await
  .map(drop)
}

/// How a line was said in a live talk, none for a line that is no part of one.
pub async fn part_of(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
) -> Result<Option<Part>, Fault> {
  let row = one(
    db,
    r#"SELECT "live" FROM "messages" WHERE "chat_id" = $1 AND "message_id" = $2 AND "live" IS NOT NULL"#,
    vec![chat_id.into(), message_id.into()],
  )
  .await?;
  let Some(row) = row else {
    return Ok(None);
  };
  let part: String = row.try_get("", "live")?;

  serde_json::from_str(&part).map(Some).map_err(|why| Fault::new(why.to_string()))
}

/// Whether a part of a live talk is among `messages`, whichever rooms they are of; one not read counts as none.
pub async fn holds_part(db: &DatabaseConnection, messages: &[Inbound]) -> bool {
  for message in messages {
    if matches!(part_of(db, message.chat_id, message.message_id).await, Ok(Some(_))) {
      return true;
    }
  }

  false
}

/// The lines among `messages` of one room that were said in a live talk.
pub async fn live_lines(
  db: &DatabaseConnection,
  chat_id: i64,
  messages: &[Inbound],
) -> Result<HashSet<i64>, Fault> {
  let Some(first) = messages.iter().map(|message| message.sent_at).min() else {
    return Ok(HashSet::new());
  };
  let rows = all(
    db,
    r#"SELECT "message_id" FROM "messages" WHERE "chat_id" = $1 AND "sent_at" >= $2 AND "kind" IN ($3, $4)"#,
    vec![chat_id.into(), first.into(), LIVE.into(), LIVE_HANDED.into()],
  )
  .await?;

  rows.iter().map(|row| Ok(row.try_get("", "message_id")?)).collect()
}

/// A live talk held open: who speaks in it, in which room and to whom.
pub struct Talk {
  pub room: i64,
  pub account: i64,
  pub supervisor: String,
  /// The sender its parts are kept under, the name beside them and who the room's other providers are told said
  /// them.
  pub sender_id: i64,
  pub name: String,
  pub said_by: SaidBy,
  /// Held while a part is kept and handed to the room, so a talk's parts go in one at a time.
  pub order: tokio::sync::Mutex<()>,
}

// Each talk under its name.
type Held = VecDeque<(String, Arc<Talk>)>;

/// The live talks held open, the oldest let go past the cap.
#[derive(Clone, Default)]
pub struct Talks(Arc<Mutex<Held>>);

impl Talks {
  fn held(&self) -> std::sync::MutexGuard<'_, Held> {
    self.0.lock().unwrap_or_else(PoisonError::into_inner)
  }

  /// The name of the talk switched on in `room` at `since`.
  pub fn name(room: i64, since: i64) -> String {
    format!("{room}-{since}")
  }

  /// The talk held under its name, and the room left with no talk where the oldest was let go to make room.
  pub fn open(&self, since: i64, talk: Talk) -> (String, Option<i64>) {
    let name = Self::name(talk.room, since);
    let mut talks = self.held();

    talks.retain(|(held, _)| *held != name);
    talks.push_back((name.clone(), Arc::new(talk)));

    let dropped = (talks.len() > TALKS).then(|| talks.pop_front()).flatten();
    let emptied = dropped
      .map(|(_, talk)| talk.room)
      .filter(|room| !talks.iter().any(|(_, held)| held.room == *room));

    (name, emptied)
  }

  pub fn named(&self, name: &str) -> Option<Arc<Talk>> {
    self.held().iter().find(|(held, _)| held == name).map(|(_, talk)| talk.clone())
  }

  /// The account of the newest talk held in a room that `supervisor` answers.
  pub fn account_in(&self, room: i64, supervisor: &str) -> Option<i64> {
    let held = self.held();

    held
      .iter()
      .rev()
      .find(|(_, talk)| talk.room == room && talk.supervisor == supervisor)
      .map(|(_, talk)| talk.account)
  }

  /// The talk let go, where it is the account's own; whether that left the room with no talk.
  pub fn close(&self, room: i64, since: i64, account: i64) -> bool {
    let name = Self::name(room, since);
    let mut talks = self.held();
    let before = talks.len();

    talks.retain(|(held, talk)| *held != name || talk.account != account);

    talks.len() < before && !talks.iter().any(|(_, talk)| talk.room == room)
  }
}

/// Who spoke a line, kept beside its sender: the name of a recognised voice, else the number of an unrecognised one.
pub async fn mark_speaker(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
  speaker: Option<&str>,
  unknown: Option<i64>,
) -> Result<(), Fault> {
  run(
    db,
    r#"UPDATE "messages" SET "heard_speaker" = $3, "heard_unknown" = $4
       WHERE "chat_id" = $1 AND "message_id" = $2"#,
    vec![chat_id.into(), message_id.into(), speaker.into(), unknown.into()],
  )
  .await
  .map(drop)
}

/// `speaker` put on those of `messages` that carry no name yet, answered with the ones it was put on.
pub async fn name_speaker(
  db: &DatabaseConnection,
  chat_id: i64,
  messages: &[i64],
  speaker: &str,
) -> Result<Vec<i64>, Fault> {
  if messages.is_empty() {
    return Ok(Vec::new());
  }

  let marks: Vec<String> = (0..messages.len()).map(|at| format!("${}", at + 3)).collect();
  let sql = format!(
    r#"UPDATE "messages" SET "heard_speaker" = $2, "heard_unknown" = NULL
       WHERE "chat_id" = $1 AND "heard_speaker" IS NULL AND "message_id" IN ({})
       RETURNING "message_id""#,
    marks.join(", ")
  );
  let mut values = vec![chat_id.into(), speaker.into()];

  values.extend(messages.iter().map(|&message| message.into()));

  let rows = all(db, &sql, values).await?;

  rows.iter().map(|row| Ok(row.try_get("", "message_id")?)).collect()
}

/// What a line says of the voice it was spoken in, as the policy words it: none for a line no voice was told of.
pub fn voice_phrase(speaker: Option<&str>, unknown: Option<i64>, settled: bool) -> Option<String> {
  let shape = &CHAT_ROUND.shape;

  match (speaker, unknown) {
    (Some(name), _) => Some(fill_marks(&shape.voice_heard_as, &[("name", name)])),
    (None, Some(number)) => {
      let words = if settled { &shape.voice_heard_unknown } else { &shape.voice_heard_telling };

      Some(fill_marks(words, &[("number", &number.to_string())]))
    }
    (None, None) => None,
  }
}

/// The phrase of every line among `messages` of one room that carries a voice.
pub async fn voice_phrases(
  db: &DatabaseConnection,
  chat_id: i64,
  messages: &[Inbound],
) -> Result<HashMap<i64, String>, Fault> {
  let Some(first) = messages.iter().map(|message| message.sent_at).min() else {
    return Ok(HashMap::new());
  };
  let rows = all(
    db,
    r#"SELECT "message_id", "heard_speaker", "heard_unknown", "live" FROM "messages"
       WHERE "chat_id" = $1 AND "sent_at" >= $2 AND ("heard_speaker" IS NOT NULL OR "heard_unknown" IS NOT NULL)"#,
    vec![chat_id.into(), first.into()],
  )
  .await?;
  let mut phrases = HashMap::new();

  for row in &rows {
    let speaker: Option<String> = row.try_get("", "heard_speaker")?;
    let unknown: Option<i64> = row.try_get("", "heard_unknown")?;
    let live: Option<String> = row.try_get("", "live")?;
    let part = live
      .map(|live| serde_json::from_str::<Part>(&live))
      .transpose()
      .map_err(|why| Fault::new(why.to_string()))?;
    let settled = part.is_none_or(|part| part.settled);

    if let Some(phrase) = voice_phrase(speaker.as_deref(), unknown, settled) {
      phrases.insert(row.try_get("", "message_id")?, phrase);
    }
  }

  Ok(phrases)
}
