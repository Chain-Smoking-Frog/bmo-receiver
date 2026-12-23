//! The room's situation note (docs/instruction.md, 「The situation note」): one light round reads the room's note as it
//! stands and the messages that came in since it last read the room's record, writes it afresh and keeps it for the
//! room with the row it read to. The note is the receiver's own row, one a room. It is written when the agent's
//! session leaves a room it answered in, before a handoff and on a keepalive touch, and, for a supervisor whose live
//! talks are told of its work, after a working round that changed something.

use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::fill_marks;
use sea_orm::DatabaseConnection;

use std::sync::LazyLock;

use regex::Regex;

use crate::chat::promises::own_sentences;
use crate::chat::shape::Reading;
use crate::js;
use crate::receiver::{Inbound, Receiver, rows};
use crate::store::settings;
use crate::{Fault, now_ms, one, run};

/// The room's note as it stands, none where the room has none yet.
pub async fn read(db: &DatabaseConnection, chat_id: i64) -> Result<Option<String>, Fault> {
  let Some(row) =
    one(db, r#"SELECT "text" FROM "room_situations" WHERE "chat_id" = $1"#, vec![chat_id.into()]).await?
  else {
    return Ok(None);
  };

  let text: String = row.try_get("", "text")?;

  Ok((!text.trim().is_empty() && !first_person_claim(&text, &CHAT_ROUND.situation.claim)).then_some(text))
}

/// The room's note replaced by what the update round wrote, and the row of the room's record it has read to, taken
/// only where the note changed; the position moves even where the note stands.
pub async fn write(
  db: &DatabaseConnection,
  chat_id: i64,
  text: &str,
  read_through: Option<i64>,
) -> Result<(), Fault> {
  run(
    db,
    r#"INSERT INTO "room_situations" ("chat_id", "text", "updated_at", "read_through")
       VALUES ($1, $2, $3, $4)
       ON CONFLICT ("chat_id") DO UPDATE SET
         "updated_at" = CASE WHEN "room_situations"."text" IS DISTINCT FROM excluded."text"
           THEN excluded."updated_at" ELSE "room_situations"."updated_at" END,
         "text" = excluded."text",
         "read_through" = COALESCE(excluded."read_through", "room_situations"."read_through")"#,
    vec![chat_id.into(), text.into(), now_ms().into(), read_through.into()],
  )
  .await?;

  Ok(())
}

/// The row of the room's record the note has read to, none where the room has no note yet.
pub async fn read_through(db: &DatabaseConnection, chat_id: i64) -> Result<Option<i64>, Fault> {
  let Some(row) = one(
    db,
    r#"SELECT "read_through" FROM "room_situations" WHERE "chat_id" = $1"#,
    vec![chat_id.into()],
  )
  .await?
  else {
    return Ok(None);
  };

  Ok(row.try_get::<Option<i64>>("", "read_through")?)
}

/// The room's note and when it last changed, none where the room has none yet.
pub async fn read_at(db: &DatabaseConnection, chat_id: i64) -> Result<Option<(String, i64)>, Fault> {
  let Some(row) = one(
    db,
    r#"SELECT "text", "updated_at" FROM "room_situations" WHERE "chat_id" = $1"#,
    vec![chat_id.into()],
  )
  .await?
  else {
    return Ok(None);
  };

  let text: String = row.try_get("", "text")?;
  let updated_at: i64 = row.try_get("", "updated_at")?;

  Ok(
    (!text.trim().is_empty() && !first_person_claim(&text, &CHAT_ROUND.situation.claim))
      .then_some((text, updated_at)),
  )
}

/// The note as it stood when a round judged these messages, kept on each message it judged with whether that round
/// changed it, so the console's judgement record says what the room's situation was as the round read it.
pub async fn attach(
  db: &DatabaseConnection,
  chat_id: i64,
  messages: &[i64],
  note: Option<&str>,
  changed: bool,
) -> Result<(), Fault> {
  for message_id in messages {
    run(
      db,
      r#"UPDATE "messages" SET "situation" = $1, "situation_changed" = $2 WHERE "chat_id" = $3 AND "message_id" = $4"#,
      vec![
        note.map(str::to_owned).into(),
        Some(changed).into(),
        chat_id.into(),
        (*message_id).into(),
      ],
    )
    .await?;
  }

  Ok(())
}

/// Whether a gap as long as `standing` messages is read as its newest `gap` alone: a room the note has not read
/// for long is caught up from its latest messages, so one round is never asked to read a whole backlog; a gap of 0
/// reads every message since the mark.
pub fn catch_up(gap: usize, standing: i64) -> bool {
  gap > 0 && standing > i64::try_from(gap).unwrap_or(i64::MAX)
}

/// The one round that updates the note: the system's own line naming the room and what the note holds. The session
/// reads the note and the room's record for itself.
pub fn update_prompt(chat_id: i64) -> String {
  let said = &CHAT_ROUND.situation;

  let marks = [("room", &*chat_id.to_string()), ("ceiling", &*said.ceiling_chars.to_string())];

  super::instructions::plain(&said.tag, &fill_marks(&said.line, &marks), now_ms())
}

/// A first-person claim that the agent replied, sent, attached or fixed something: the note may not hold one,
/// whether it wrote it or copied it from the room.
fn first_person_claim(text: &str, claim: &str) -> bool {
  static ENGLISH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
      r"(?i)\b(i|i'm|i've|i have|we|we're|we've|we have)\b.{0,60}\b(replied|answered|sent|attached|fixed|handled|delivered|corrected|updated|wrote|posted|uploaded)\b",
    )
    .expect("a first-person claim pattern")
  });
  let korean = Regex::new(claim).is_ok_and(|pattern| pattern.is_match(text));

  ENGLISH.is_match(text) || korean
}

// A sentence flattened for a copy comparison.
fn flattened(text: &str) -> String {
  text
    .to_lowercase()
    .split_whitespace()
    .collect::<Vec<_>>()
    .join(" ")
    .trim_matches(|one: char| !one.is_alphanumeric())
    .to_owned()
}

/// Whether the note repeats a sentence of a line the round was shown: a message, the agent's own answer, or a
/// quiet instruction.
fn copies(answer: &str, shown: &[String]) -> bool {
  let lines: Vec<String> = shown.iter().map(|line| flattened(line)).collect();

  own_sentences(answer).iter().any(|sentence| {
    let sentence = flattened(sentence);

    sentence.chars().count() >= 12 && lines.iter().any(|line| line.contains(&sentence))
  })
}

/// The note an update round's answer writes: one line, under the policy's ceiling, none where the round skipped,
/// waited or said nothing, and none that copies a shown line or makes a first-person claim of a reply, a fix, an
/// attachment or a send.
pub fn note_from_answer(answer: &str, shown: &[String]) -> Option<String> {
  let said = &CHAT_ROUND.situation;
  let text = crate::form::strip_prompt_scaffolding(answer);
  let text = text.trim();

  if text.is_empty() {
    return None;
  }

  if first_person_claim(text, &said.claim) || copies(text, shown) {
    return None;
  }

  let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
  let kept = if js::units(&flat) > said.ceiling_chars {
    let room = said.ceiling_chars.saturating_sub(js::units(&said.cut));
    let units: Vec<u16> = flat.encode_utf16().take(room).collect();

    format!("{}{}", String::from_utf16_lossy(&units), said.cut)
  } else {
    flat
  };

  (!kept.is_empty()).then_some(kept)
}

/// Where the rooms an agent owes a situation note are kept (docs/instruction.md, 「The situation note」).
pub fn owed_key(agent: &str) -> String {
  format!("{agent}_notes_owed")
}

/// The rooms an agent has sent a round's message in since their note was last updated, in the order of the last
/// answer: the last of them is the room it last answered in.
pub async fn owed(db: &DatabaseConnection, agent: &str) -> Vec<i64> {
  match settings::get(db, &owed_key(agent)).await {
    Ok(held) => held.and_then(|held| serde_json::from_str(&held).ok()).unwrap_or_default(),
    Err(why) => {
      eprintln!("{agent}: the rooms owed a situation note could not be read: {}", why.detail);

      vec![]
    }
  }
}

async fn keep_owed(db: &DatabaseConnection, agent: &str, rooms: &[i64]) {
  let kept = settings::set(db, &owed_key(agent), &serde_json::to_string(rooms).unwrap_or_default()).await;

  if let Err(why) = kept {
    eprintln!("{agent}: the rooms owed a situation note were not kept: {}", why.detail);
  }
}

/// A room the agent has just sent a round's message in: owed a note, and the room last answered in.
pub async fn owe(db: &DatabaseConnection, agent: &str, chat_id: i64) {
  let mut rooms = owed(db, agent).await;

  if rooms.last() == Some(&chat_id) {
    return;
  }

  rooms.retain(|room| *room != chat_id);
  rooms.push(chat_id);
  keep_owed(db, agent, &rooms).await;
}

/// A room whose note has been updated, or whose record holds nothing its note has not read: owed none.
pub async fn settle(db: &DatabaseConnection, agent: &str, chat_id: i64) {
  let mut rooms = owed(db, agent).await;

  if !rooms.contains(&chat_id) {
    return;
  }

  rooms.retain(|room| *room != chat_id);
  keep_owed(db, agent, &rooms).await;
}

/// One room's note update, ready to be asked: the round's prompt, and what its answer is read against.
pub struct Update {
  pub chat_id: i64,
  pub prompt: String,
  pub lines: Vec<String>,
  pub old: Option<String>,
  through: Option<i64>,
}

impl Update {
  /// Whether the room's record holds something the note has not read.
  pub fn unread(&self) -> bool {
    self.through.is_some()
  }
}

/// The update of a room's note as its round is asked (docs/instruction.md, 「The situation note」): the note as it
/// stands and what it has not read — the room's record after the row it read to, or, where the room has no note
/// yet, the latest messages the policy names, so the first note has a room to stand on. A gap longer than the
/// policy's bound is read as its newest messages alone. None where the record holds nothing the note has not read.
pub async fn update_of(receiver: &Receiver, chat_id: i64) -> Result<Option<Update>, Fault> {
  Ok(Some(renewal_of(receiver, chat_id).await?).filter(Update::unread))
}

/// The update of a room's note asked whatever its record holds, as the work may have moved with no line said.
pub async fn renewal_of(receiver: &Receiver, chat_id: i64) -> Result<Update, Fault> {
  let db = receiver.db();
  let gap = CHAT_ROUND.situation.gap_messages;
  let unread = match read_through(db, chat_id).await? {
    Some(after) => {
      let standing = rows::count_since_row(db, chat_id, after).await?;

      if catch_up(gap, standing) {
        rows::recent_rows(db, chat_id, gap as u64, "").await?
      } else {
        rows::messages_since_row(db, chat_id, after, "").await?
      }
    }
    None => rows::recent_rows(db, chat_id, CHAT_ROUND.recent_messages, "").await?,
  };

  let through = unread.iter().map(|(row, _)| *row).max();
  let mut messages: Vec<Inbound> = unread.into_iter().map(|(_, message)| message).collect();

  messages.sort_by_key(|message| (message.sent_at, message.message_id));

  let lines = Reading { receiver }.lines(&messages).await?;
  let old = read(db, chat_id).await?;

  Ok(Update {
    chat_id,
    prompt: update_prompt(chat_id),
    lines,
    old,
    through,
  })
}

/// What an update round answered, kept: the note it wrote, or the note as it stood where it wrote none, with the
/// row the round read to. The note it wrote where that differs from the one that stood.
pub async fn written(
  db: &DatabaseConnection,
  update: &Update,
  answer: &str,
) -> Result<Option<String>, Fault> {
  let Some(note) = note_from_answer(answer, &update.lines).or(update.old.clone()) else {
    return Ok(None);
  };

  write(db, update.chat_id, &note, update.through).await?;

  Ok((update.old.as_ref() != Some(&note)).then_some(note))
}
