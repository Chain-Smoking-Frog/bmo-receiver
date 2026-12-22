//! A live voice talk on the record (docs/messages.md, 「The live talk」): the kinds its lines stand under, the talk
//! and the room's lines a turn is asked with, and the one writer of each turn's answer.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::fill_marks;
use receiver_ports::agency::{LiveAsk, LiveLine};
use sea_orm::DatabaseConnection;

use crate::receiver::speech::KeptLine;
use crate::receiver::{Inbound, Receiver, rows};
use crate::roads::providers::Carried;
use crate::roads::record::{self, Act};
use crate::{Fault, all, one, run};

/// The kind of a line said in a live talk, which the talk itself answered or is answering.
pub const LIVE: &str = "live";

/// The kind of a person's line in a live talk that was handed to the supervisor's own round.
pub const LIVE_HANDED: &str = "live-handed";

// The turns a later word of what was heard can still reach.
const TURNS: usize = 64;

/// The line kept under `kind`.
pub async fn mark(db: &DatabaseConnection, chat_id: i64, message_id: i64, kind: &str) -> Result<(), Fault> {
  run(
    db,
    r#"UPDATE "messages" SET "kind" = $3 WHERE "chat_id" = $1 AND "message_id" = $2"#,
    vec![chat_id.into(), message_id.into(), kind.into()],
  )
  .await
  .map(drop)
}

/// Who a live talk's voice recognised as a line's speaker, kept with the line beside its sender.
pub async fn mark_speaker(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
  speaker: &str,
) -> Result<(), Fault> {
  run(
    db,
    r#"UPDATE "messages" SET "heard_speaker" = $3 WHERE "chat_id" = $1 AND "message_id" = $2"#,
    vec![chat_id.into(), message_id.into(), speaker.into()],
  )
  .await
  .map(drop)
}

/// What a line says of the voice it was spoken in, as the policy words it: none for a line no voice was told of.
pub fn voice_phrase(speaker: Option<&str>, unknown: Option<i64>) -> Option<String> {
  let shape = &CHAT_ROUND.shape;

  match (speaker, unknown) {
    (Some(name), _) => Some(fill_marks(&shape.voice_heard_as, &[("name", name)])),
    (None, Some(number)) => {
      Some(fill_marks(&shape.voice_heard_unknown, &[("number", &number.to_string())]))
    }
    (None, None) => None,
  }
}

/// The phrase of every line among `messages` of one room that carries a recognised voice.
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
    r#"SELECT "message_id", "heard_speaker", "heard_unknown" FROM "messages"
       WHERE "chat_id" = $1 AND "sent_at" >= $2 AND ("heard_speaker" IS NOT NULL OR "heard_unknown" IS NOT NULL)"#,
    vec![chat_id.into(), first.into()],
  )
  .await?;
  let mut phrases = HashMap::new();

  for row in &rows {
    let speaker: Option<String> = row.try_get("", "heard_speaker")?;
    let unknown: Option<i64> = row.try_get("", "heard_unknown")?;

    if let Some(phrase) = voice_phrase(speaker.as_deref(), unknown) {
      phrases.insert(row.try_get("", "message_id")?, phrase);
    }
  }

  Ok(phrases)
}

/// A line's words with the phrase of its voice before them, where it has one.
fn voiced(phrase: Option<&String>, text: String) -> String {
  match phrase {
    Some(phrase) => format!("({phrase}) {text}"),
    None => text,
  }
}

// The kind of every live line among `messages` of one room.
async fn kinds(
  db: &DatabaseConnection,
  chat_id: i64,
  messages: &[Inbound],
) -> Result<HashMap<i64, String>, Fault> {
  let Some(first) = messages.iter().map(|message| message.sent_at).min() else {
    return Ok(HashMap::new());
  };
  let rows = all(
    db,
    r#"SELECT "message_id", "kind" FROM "messages" WHERE "chat_id" = $1 AND "sent_at" >= $2 AND "kind" IN ($3, $4)"#,
    vec![chat_id.into(), first.into(), LIVE.into(), LIVE_HANDED.into()],
  )
  .await?;

  rows
    .iter()
    .map(|row| Ok((row.try_get("", "message_id")?, row.try_get("", "kind")?)))
    .collect()
}

/// How a line was said in a live talk: the kind it stands under and, for a person's line, the words the live answer
/// to it said aloud.
pub struct Aloud {
  pub kind: String,
  pub answer: Option<String>,
}

/// How a line was said in a live talk, none for a line said elsewhere. A person's line is answered by the first live
/// line after it, when that one is an agent's own.
pub async fn spoken_aloud(db: &DatabaseConnection, message: &Inbound) -> Result<Option<Aloud>, Fault> {
  let Some(row) = one(
    db,
    r#"SELECT "kind", "agent_name" FROM "messages" WHERE "chat_id" = $1 AND "message_id" = $2 AND "kind" IN ($3, $4)"#,
    vec![message.chat_id.into(), message.message_id.into(), LIVE.into(), LIVE_HANDED.into()],
  )
  .await?
  else {
    return Ok(None);
  };
  let kind: String = row.try_get("", "kind")?;
  let agent: Option<String> = row.try_get("", "agent_name")?;
  let answer = match agent {
    Some(_) => None,
    None => answer_to(db, message).await?,
  };

  Ok(Some(Aloud { kind, answer }))
}

// The words of the agent's live line that follows a person's, before any other live line.
async fn answer_to(db: &DatabaseConnection, message: &Inbound) -> Result<Option<String>, Fault> {
  let next = one(
    db,
    r#"SELECT n."agent_name", n."kind", n."text" FROM "messages" n
       JOIN "messages" me ON me."chat_id" = n."chat_id" AND me."message_id" = $2
       WHERE n."chat_id" = $1 AND n."deleted_at" IS NULL AND n."kind" IN ($3, $4)
         AND (n."sent_at" > me."sent_at" OR (n."sent_at" = me."sent_at" AND n."message_id" < me."message_id"))
       ORDER BY n."sent_at", n."message_id" DESC LIMIT 1"#,
    vec![message.chat_id.into(), message.message_id.into(), LIVE.into(), LIVE_HANDED.into()],
  )
  .await?;
  let Some(next) = next else {
    return Ok(None);
  };
  let agent: Option<String> = next.try_get("", "agent_name")?;
  let kind: String = next.try_get("", "kind")?;

  if agent.is_none() || kind != LIVE {
    return Ok(None);
  }

  let text: String = next.try_get("", "text")?;

  Ok(Some(text).filter(|text| !text.trim().is_empty()))
}

/// The lines among `messages` that stayed in the live talk: an agent's own among them is one its rounds read, and a
/// person's is answered already.
pub async fn stayed_live(
  db: &DatabaseConnection,
  chat_id: i64,
  messages: &[Inbound],
) -> Result<HashSet<i64>, Fault> {
  Ok(
    kinds(db, chat_id, messages)
      .await?
      .into_iter()
      .filter(|(_, kind)| kind == LIVE)
      .map(|(id, _)| id)
      .collect(),
  )
}

/// What a turn is asked with: every line of the room since `since` as the talk, whoever said it and however, and the
/// latest lines before it beside it.
pub async fn ask(
  receiver: &Receiver,
  supervisor: &str,
  since: i64,
  utterance: &Inbound,
  said: String,
) -> Result<LiveAsk, Fault> {
  let db = receiver.db();
  let chat_id = utterance.chat_id;
  let latest = rows::recent_messages(db, chat_id, CHAT_ROUND.recent_messages, "").await?;
  let agents = rows::agent_lines(db, chat_id, &latest).await?;
  let voices = voice_phrases(db, chat_id, &latest).await?;
  let mut ask = LiveAsk {
    said: voiced(voices.get(&utterance.message_id), said),
    ..LiveAsk::default()
  };

  for message in latest {
    let text = match message.voice_state.as_deref() {
      Some("failed") => continue,
      _ => message.transcript.unwrap_or(message.text),
    };

    if message.message_id == utterance.message_id || text.trim().is_empty() {
      continue;
    }

    let line = LiveLine {
      own: agents.get(&message.message_id).is_some_and(|agent| agent == supervisor),
      text: voiced(voices.get(&message.message_id), text),
    };

    if message.sent_at >= since {
      ask.talk.push(line);
    } else {
      ask.recent.push(line);
    }
  }

  Ok(ask)
}

/// One turn's answer as the record holds it.
pub struct Turn {
  chat_id: i64,
  supervisor: String,
  answer: Option<i64>,
  // Whether the caller said what was heard, after which nothing else writes the answer.
  cut: bool,
}

impl Turn {
  /// The answer as the model wrote it, unless what was heard of it has been said already: the number it stands
  /// under.
  pub async fn written(&mut self, receiver: &Receiver, words: &str) -> Result<Option<i64>, Fault> {
    if !self.cut && !words.trim().is_empty() {
      self.keep(receiver, words.trim()).await?;
    }

    Ok(self.answer)
  }

  /// The answer as far as it was heard: nothing heard leaves no answer.
  pub async fn heard(&mut self, receiver: &Receiver, text: &str) -> Result<Option<i64>, Fault> {
    let db = receiver.db();
    let text = text.trim();

    self.cut = true;

    match self.answer {
      Some(answer) if text.is_empty() => {
        let resends = receiver.data_root().resends();

        record::act(db, self.chat_id, answer, Act::Delete { resends: &resends }).await?;
        self.answer = None;
        receiver.news().publish(&crate::events::message_changed(self.chat_id, answer));
      }
      Some(answer) => {
        rows::update_message_text(db, self.chat_id, answer, text).await?;
        receiver.news().publish(&crate::events::message_changed(self.chat_id, answer));
      }
      None if !text.is_empty() => self.keep(receiver, text).await?,
      None => {}
    }

    Ok(self.answer)
  }

  async fn keep(&mut self, receiver: &Receiver, text: &str) -> Result<(), Fault> {
    let line = KeptLine {
      chat_id: self.chat_id,
      text,
      reply_to: None,
      sent: None,
      agent: Some(&self.supervisor),
      voice: None,
      line: None,
    };
    let answer =
      receiver.speech().kept_carrying(&line, Carried::words(text)).await.map_err(|why| {
        Fault::new(format!("the live answer in room {} was not kept: {why}", self.chat_id))
      })?;

    mark(receiver.db(), self.chat_id, answer, LIVE).await?;
    self.answer = Some(answer);

    Ok(())
  }
}

type Shared = Arc<tokio::sync::Mutex<Turn>>;

// Each turn under its room and the number of what was said.
type Latest = VecDeque<((i64, i64), Shared)>;

/// The latest turns of the live talks, by the room and the number of what was said.
#[derive(Clone, Default)]
pub struct Turns(Arc<Mutex<Latest>>);

impl Turns {
  /// A turn opened for what was just said, the oldest let go past the cap.
  pub fn open(&self, chat_id: i64, said: i64, supervisor: &str) -> Shared {
    let turn = Arc::new(tokio::sync::Mutex::new(Turn {
      chat_id,
      supervisor: supervisor.to_owned(),
      answer: None,
      cut: false,
    }));
    let mut turns = self.0.lock().unwrap_or_else(PoisonError::into_inner);

    turns.push_back(((chat_id, said), turn.clone()));

    if turns.len() > TURNS {
      turns.pop_front();
    }

    turn
  }

  pub fn of(&self, chat_id: i64, said: i64) -> Option<Shared> {
    let turns = self.0.lock().unwrap_or_else(PoisonError::into_inner);

    turns.iter().find(|(key, _)| *key == (chat_id, said)).map(|(_, turn)| turn.clone())
  }
}
