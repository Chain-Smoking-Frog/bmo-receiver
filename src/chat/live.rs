//! A live voice talk on the record (docs/messages.md, 「The live talk」): the talks held open, and what is kept of
//! each part said in one.

use super::talk_floor;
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

/// The kind of an agent's line once it was heard sounding in a live talk, whose `sent_at` is that moment.
pub const SAID: &str = "live-said";

/// The kind of a sound that is no speech, heard in a live talk.
pub const SOUND: &str = "live-sound";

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
  /// The talk it was said in.
  #[serde(default)]
  pub talk: String,
  /// When its speaker stopped, in epoch milliseconds; a line kept without it has only when it began.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub ended_at: Option<i64>,
  /// How long after that the engine told it, and of that how long turning it into words took.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub quiet_ms: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub hear_ms: Option<i64>,
  /// Whether the quiet after it has woken the talk's session.
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub rested: bool,
  /// The sounds heard before it that woke nobody.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub sounds: Vec<Unheard>,
}

/// One label of a sound, as the engine tells it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Label {
  pub name: String,
  pub code: String,
  pub score: f64,
}

/// What is kept of a sound heard in a live talk.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Noise {
  pub talk: String,
  pub sounds: Vec<Label>,
  /// Whether it woke the room as it came; one that did not waits for the talk's next part.
  pub woke: bool,
}

impl Noise {
  pub fn names(&self) -> Vec<String> {
    self.sounds.iter().map(|label| label.name.clone()).collect()
  }
}

/// A sound that waits to be told: its message and the names of its labels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Unheard {
  pub message_id: i64,
  pub names: Vec<String>,
}

/// A line of the record as a live talk left it.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
  Part(Part),
  Sound(Noise),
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
  keep_line(db, chat_id, message_id, LIVE, part).await
}

/// The line kept as a sound heard in a live talk.
pub async fn keep_sound(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
  noise: &Noise,
) -> Result<(), Fault> {
  keep_line(db, chat_id, message_id, SOUND, noise).await
}

async fn keep_line(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
  kind: &str,
  live: &impl Serialize,
) -> Result<(), Fault> {
  let live = serde_json::to_string(live).map_err(|why| Fault::new(why.to_string()))?;

  run(
    db,
    r#"UPDATE "messages" SET "kind" = $3, "live" = $4 WHERE "chat_id" = $1 AND "message_id" = $2"#,
    vec![chat_id.into(), message_id.into(), kind.into(), live.into()],
  )
  .await
  .map(drop)
}

fn read<T: serde::de::DeserializeOwned>(live: &str) -> Result<T, Fault> {
  serde_json::from_str(live).map_err(|why| Fault::new(why.to_string()))
}

/// What a live talk left of a line, none for a line that is neither a part nor a sound of one.
pub async fn line_of(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
) -> Result<Option<Line>, Fault> {
  let row = one(
    db,
    r#"SELECT "kind", "live" FROM "messages"
       WHERE "chat_id" = $1 AND "message_id" = $2 AND "live" IS NOT NULL AND "kind" IS DISTINCT FROM $3"#,
    vec![chat_id.into(), message_id.into(), SAID.into()],
  )
  .await?;
  let Some(row) = row else {
    return Ok(None);
  };
  let kind: Option<String> = row.try_get("", "kind")?;
  let live: String = row.try_get("", "live")?;

  Ok(Some(match kind.as_deref() {
    Some(SOUND) => Line::Sound(read(&live)?),
    _ => Line::Part(read(&live)?),
  }))
}

/// A line an agent said, by when it was sent, with what is kept of its sounding once it was heard.
pub struct SaidLine {
  pub sent_at: i64,
  pub kept: Option<String>,
}

/// The agent's standing line of that number, one of no other kind.
pub async fn said_line(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
  agent: &str,
) -> Result<Option<SaidLine>, Fault> {
  let row = one(
    db,
    r#"SELECT "sent_at", "live" FROM "messages"
       WHERE "chat_id" = $1 AND "message_id" = $2 AND "agent_name" = $3 AND "deleted_at" IS NULL
         AND ("kind" IS NULL OR "kind" = $4)"#,
    vec![chat_id.into(), message_id.into(), agent.into(), SAID.into()],
  )
  .await?;

  row
    .map(|row| {
      Ok(SaidLine {
        sent_at: row.try_get("", "sent_at")?,
        kept: row.try_get("", "live")?,
      })
    })
    .transpose()
}

/// The line timed by when it was heard, its place as a read position counts it left where it was written.
pub async fn keep_said(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
  sent_at: i64,
  kept: &impl Serialize,
) -> Result<(), Fault> {
  let kept = serde_json::to_string(kept).map_err(|why| Fault::new(why.to_string()))?;

  run(
    db,
    r#"UPDATE "messages" SET "kind" = $3, "live" = $4, "sent_at" = $5 WHERE "chat_id" = $1 AND "message_id" = $2
         AND "kind" IS NULL AND "deleted_at" IS NULL"#,
    vec![chat_id.into(), message_id.into(), SAID.into(), kept.into(), sent_at.into()],
  )
  .await
  .map(drop)
}

/// The talk's parts written before the line, the latest written first.
pub async fn parts_before(
  db: &DatabaseConnection,
  chat_id: i64,
  talk: &str,
  line: i64,
) -> Result<Vec<i64>, Fault> {
  let rows = all(
    db,
    r#"SELECT "p"."message_id" FROM "messages" "p"
       JOIN "messages" "l" ON "l"."chat_id" = $1 AND "l"."message_id" = $2
       WHERE "p"."chat_id" = $1 AND "p"."kind" = $3 AND "p"."live"::jsonb ->> 'talk' = $4
         AND "p"."deleted_at" IS NULL AND "p"."rowid" < "l"."rowid"
       ORDER BY "p"."rowid" DESC LIMIT 20"#,
    vec![chat_id.into(), line.into(), LIVE.into(), talk.into()],
  )
  .await?;

  rows.iter().map(|row| Ok(row.try_get("", "message_id")?)).collect()
}

/// The part taken as rested, once: where it is the talk's last, its speaker did not sound finished and no agent
/// has said anything since.
pub async fn rest(
  db: &DatabaseConnection,
  chat_id: i64,
  talk: &str,
  message_id: i64,
) -> Result<bool, Fault> {
  let Some(Line::Part(part)) = line_of(db, chat_id, message_id).await? else {
    return Ok(false);
  };

  if !part.more || part.rested || part.talk != talk {
    return Ok(false);
  }

  let since = one(
    db,
    r#"SELECT 1 AS "one" FROM "messages" "s"
       JOIN "messages" "p" ON "p"."chat_id" = $1 AND "p"."message_id" = $2
       WHERE "s"."chat_id" = $1 AND "s"."rowid" > "p"."rowid" AND "s"."deleted_at" IS NULL
         AND "s"."kind" IS DISTINCT FROM 'thinking'
         AND (("s"."kind" = $3 AND "s"."live"::jsonb ->> 'talk' = $4) OR "s"."agent_name" IS NOT NULL)
       LIMIT 1"#,
    vec![chat_id.into(), message_id.into(), LIVE.into(), talk.into()],
  )
  .await?;

  if since.is_some() {
    return Ok(false);
  }

  keep_part(
    db,
    chat_id,
    message_id,
    &Part {
      rested: true,
      ..part
    },
  )
  .await?;

  Ok(true)
}

/// The room's sounds that woke nobody and were kept after its last part was, oldest first: those of `talk` and after
/// its last part, where one is named.
pub async fn held_sounds(
  db: &DatabaseConnection,
  chat_id: i64,
  talk: Option<&str>,
) -> Result<Vec<Unheard>, Fault> {
  let rows = all(
    db,
    r#"SELECT "s"."message_id", "s"."live" FROM "messages" "s"
       WHERE "s"."chat_id" = $1 AND "s"."kind" = $2 AND "s"."deleted_at" IS NULL
         AND ($4::text IS NULL OR "s"."live"::jsonb ->> 'talk' = $4)
         AND NOT EXISTS (SELECT 1 FROM "messages" "p"
           WHERE "p"."chat_id" = "s"."chat_id" AND "p"."kind" = $3
             AND ($4::text IS NULL OR "p"."live"::jsonb ->> 'talk' = $4)
             AND "p"."rowid" > "s"."rowid")
       ORDER BY "s"."sent_at", "s"."rowid""#,
    vec![chat_id.into(), SOUND.into(), LIVE.into(), talk.map(str::to_owned).into()],
  )
  .await?;
  let mut held = Vec::new();

  for row in &rows {
    let noise: Noise = read(&row.try_get::<String>("", "live")?)?;

    if !noise.woke {
      held.push(Unheard {
        message_id: row.try_get("", "message_id")?,
        names: noise.names(),
      });
    }
  }

  Ok(held)
}

/// When the talk's speaker last stopped, none before its first part.
pub async fn last_said(db: &DatabaseConnection, chat_id: i64, talk: &str) -> Result<Option<i64>, Fault> {
  let row = one(
    db,
    r#"SELECT MAX(COALESCE(("live"::jsonb ->> 'endedAt')::bigint, "sent_at")) AS "at" FROM "messages"
       WHERE "chat_id" = $1 AND "kind" = $2 AND "live"::jsonb ->> 'talk' = $3"#,
    vec![chat_id.into(), LIVE.into(), talk.into()],
  )
  .await?;

  Ok(row.map(|row| row.try_get("", "at")).transpose()?.flatten())
}

/// When the first of `messages` was asked: where one is a part of a live talk the moment its speaker stopped, else
/// when it was sent.
pub async fn asked_at(db: &DatabaseConnection, messages: &[Inbound]) -> Option<i64> {
  let mut first: Option<i64> = None;

  for message in messages {
    let ended = match line_of(db, message.chat_id, message.message_id).await {
      Ok(Some(Line::Part(part))) => part.ended_at,
      _ => None,
    };
    let at = ended.unwrap_or(message.sent_at);

    first = Some(first.map_or(at, |first| first.min(at)));
  }

  first
}

/// Whether a part or a sound of a live talk is among `messages`, whichever rooms they are of; one not read counts as
/// none.
pub async fn holds_live(db: &DatabaseConnection, messages: &[Inbound]) -> bool {
  for message in messages {
    if matches!(line_of(db, message.chat_id, message.message_id).await, Ok(Some(_))) {
      return true;
    }
  }

  false
}

/// The sounds that the parts among `messages` name as heard before them.
pub async fn told_by(db: &DatabaseConnection, messages: &[Inbound]) -> Result<HashSet<i64>, Fault> {
  let mut told = HashSet::new();

  for message in messages {
    if let Some(Line::Part(part)) = line_of(db, message.chat_id, message.message_id).await? {
      told.extend(part.sounds.iter().map(|sound| sound.message_id));
    }
  }

  Ok(told)
}

/// The lines among `messages` of one room that were said or heard in a live talk.
pub async fn live_lines(
  db: &DatabaseConnection,
  chat_id: i64,
  messages: &[Inbound],
) -> Result<HashSet<i64>, Fault> {
  lines_of(db, chat_id, messages, &[LIVE, LIVE_HANDED, SOUND]).await
}

/// The lines among `messages` of one room that are sounds of a live talk.
pub async fn sound_lines(
  db: &DatabaseConnection,
  chat_id: i64,
  messages: &[Inbound],
) -> Result<HashSet<i64>, Fault> {
  lines_of(db, chat_id, messages, &[SOUND]).await
}

async fn lines_of(
  db: &DatabaseConnection,
  chat_id: i64,
  messages: &[Inbound],
  kinds: &[&str],
) -> Result<HashSet<i64>, Fault> {
  let Some(first) = messages.iter().map(|message| message.sent_at).min() else {
    return Ok(HashSet::new());
  };
  let marks: Vec<String> = (0..kinds.len()).map(|at| format!("${}", at + 3)).collect();
  let sql = format!(
    r#"SELECT "message_id" FROM "messages" WHERE "chat_id" = $1 AND "sent_at" >= $2 AND "kind" IN ({})"#,
    marks.join(", ")
  );
  let mut values = vec![chat_id.into(), first.into()];

  values.extend(kinds.iter().map(|&kind| kind.into()));

  let rows = all(db, &sql, values).await?;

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
  /// What the agent talked to is called by.
  pub called: Vec<String>,
  /// Held while a part is kept and handed to the room, so a talk's parts go in one at a time.
  pub order: tokio::sync::Mutex<()>,
  pub floor: talk_floor::Floor,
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

  /// Whether a talk is held in a room, whoever answers it.
  pub fn held_in(&self, room: i64) -> bool {
    self.held().iter().any(|(_, talk)| talk.room == room)
  }

  /// The account of the newest talk held in a room that `supervisor` answers.
  pub fn account_in(&self, room: i64, supervisor: &str) -> Option<i64> {
    self.talk_in(room, supervisor).map(|talk| talk.account)
  }

  /// The newest talk held in a room that `supervisor` answers.
  pub fn talk_in(&self, room: i64, supervisor: &str) -> Option<Arc<Talk>> {
    let held = self.held();

    held
      .iter()
      .rev()
      .find(|(_, talk)| talk.room == room && talk.supervisor == supervisor)
      .map(|(_, talk)| talk.clone())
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
