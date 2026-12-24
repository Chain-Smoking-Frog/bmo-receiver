//! Where the time of a talk's answer went (docs/messages.md, 「The live talk」): from the end of the part answered
//! to the first sound heard of the answer, the stages of it that are known.

use receiver_ports::agency::RunLine;
use sea_orm::DatabaseConnection;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::attach::answered_within;
use super::live::{self, Line};
use crate::receiver::{Receiver, rows};
use crate::{Fault, one};

/// The stages of one answer in milliseconds, which add up to the total where all are known.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stages {
  /// The silence waited on before the part was cut.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub quiet_ms: Option<i64>,
  /// Turning the part into words.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub hearing_ms: Option<i64>,
  /// Keeping it and handing it to the agency.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub kept_ms: Option<i64>,
  /// Getting it into the program.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub entered_ms: Option<i64>,
  /// The program held by a memory read.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub recall_ms: Option<i64>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub thinking_ms: Option<i64>,
  /// From the call of `speak` to the line in the room.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub speak_ms: Option<i64>,
  /// Making its first sound.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub voice_ms: Option<i64>,
  /// From that sound at the listener to its playing.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub play_ms: Option<i64>,
  pub total_ms: i64,
}

/// What is known of when an answer's way was passed, in epoch milliseconds where it is a moment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Moments {
  pub ended: i64,
  pub quiet_ms: Option<i64>,
  pub hear_ms: Option<i64>,
  pub received: Option<i64>,
  pub entered: Option<i64>,
  pub recall_ms: Option<i64>,
  pub called: Option<i64>,
  pub spoke: i64,
  pub sounded: i64,
  pub play_ms: Option<i64>,
}

impl Moments {
  /// The stages between them, each moment held between the one before it and the sounding.
  pub fn stages(&self) -> Stages {
    let mut at = self.ended;
    let sounded = self.sounded.max(self.ended);
    let mut passed = |moment: Option<i64>| {
      moment.map(|moment| {
        at = moment.clamp(at, sounded);
        at
      })
    };
    let ended = Some(self.ended);
    let cut = passed(self.quiet_ms.zip(self.hear_ms).map(|(quiet, hear)| self.ended + quiet - hear));
    let told = passed(self.quiet_ms.map(|quiet| self.ended + quiet));
    let received = passed(self.received);
    let entered = passed(self.entered);
    let called = passed(self.called);
    let spoke = passed(Some(self.spoke));
    let first = passed(Some(sounded - self.play_ms.unwrap_or_default().max(0)));
    let between = |from: Option<i64>, to: Option<i64>| from.zip(to).map(|(from, to)| to - from);
    let working = between(entered, called);
    let recall = working.map(|working| self.recall_ms.unwrap_or_default().clamp(0, working));

    Stages {
      quiet_ms: between(ended, cut),
      hearing_ms: between(cut, told),
      kept_ms: between(told, received),
      entered_ms: between(received, entered),
      recall_ms: recall,
      thinking_ms: working.zip(recall).map(|(working, recall)| working - recall),
      speak_ms: between(called, spoke),
      voice_ms: between(spoke, first),
      play_ms: self.play_ms.and(between(first, Some(sounded))),
      total_ms: sounded - self.ended,
    }
  }
}

#[derive(Deserialize)]
struct Hook {
  hook: String,
  at: i64,
  #[serde(default, rename = "recallMs")]
  recall_ms: Option<i64>,
}

// One `time` line of a run's log (the agency's `docs/run-records.md`, 「A live talk's times」).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Timed {
  messages: Vec<i64>,
  #[serde(default)]
  received_at: Option<i64>,
  #[serde(default)]
  entered_at: Option<i64>,
  #[serde(default)]
  hooks: Vec<Hook>,
}

fn field<'a>(line: &'a RunLine, name: &str) -> &'a str {
  line.get(name).and_then(Value::as_str).unwrap_or_default()
}

fn speaks(line: &RunLine) -> bool {
  field(line, "kind") == "tool"
    && (field(line, "name").ends_with("speak") || field(line, "text").contains("bmo/speak"))
}

// The log of the run that wrote the message, empty where it cannot be read.
async fn run_lines(receiver: &Receiver, chat_id: i64, message_id: i64) -> Result<Vec<RunLine>, Fault> {
  let row = one(
    receiver.db(),
    r#"SELECT "round" FROM "messages" WHERE "chat_id" = $1 AND "message_id" = $2"#,
    vec![chat_id.into(), message_id.into()],
  )
  .await?;
  let Some(round) = row.map(|row| row.try_get::<Option<String>>("", "round")).transpose()?.flatten() else {
    return Ok(Vec::new());
  };
  let agency = receiver.units().agency.clone();
  let bound = receiver.answer_within();
  let read = async {
    let runs = answered_within(bound, "the round's runs", agency.round_runs(&round)).await?;
    let Some(run) = runs.into_iter().max() else {
      return Ok(Vec::new());
    };

    let (run, mut lines, mut after) = (run.to_string(), Vec::<RunLine>::new(), None);

    // A read is one page from the oldest line on.
    loop {
      let page = answered_within(bound, "the run's log", agency.run_log(&run, after)).await?;
      let last = page.last().and_then(|line| line.get("id")).and_then(Value::as_i64);

      lines.extend(page);

      if last <= after {
        return Ok::<_, receiver_ports::http::PortFailure>(lines);
      }

      after = last;
    }
  };

  Ok(read.await.unwrap_or_else(|why| {
    eprintln!("chat {chat_id}: the times of message {message_id}'s run were not read: {why}");
    Vec::new()
  }))
}

// The latest written of the talk's parts among `among`, or of those written before `line`.
async fn part_answered(
  db: &DatabaseConnection,
  chat_id: i64,
  talk: &str,
  line: i64,
  among: Option<&[i64]>,
) -> Result<Option<(i64, live::Part)>, Fault> {
  let candidates = live::parts_before(db, chat_id, talk, line).await?;

  for message in candidates {
    if among.is_some_and(|among| !among.contains(&message)) {
      continue;
    }

    if let Some(Line::Part(part)) = live::line_of(db, chat_id, message).await? {
      return Ok(Some((message, part)));
    }
  }

  Ok(None)
}

/// A line of a talk as it was heard.
pub struct Sounding<'a> {
  pub chat_id: i64,
  pub talk: &'a str,
  pub message_id: i64,
  pub spoke: i64,
  pub sounded: i64,
  pub play_ms: Option<i64>,
}

/// The part the line answers, and the stages from its end to the sounding: none where the line answers no part of
/// the talk, and no stages where an earlier line answered that part.
pub async fn of(receiver: &Receiver, line: Sounding<'_>) -> Result<(Option<i64>, Option<Stages>), Fault> {
  let Sounding {
    chat_id,
    talk,
    message_id,
    spoke,
    sounded,
    play_ms,
  } = line;
  let db = receiver.db();
  let lines = run_lines(receiver, chat_id, message_id).await?;
  let timed: Vec<Timed> = lines
    .iter()
    .filter(|line| field(line, "kind") == "time")
    .filter_map(|line| serde_json::from_str(field(line, "text")).ok())
    .collect();
  let at = |line: &RunLine| line.get("at").and_then(Value::as_i64);
  let called = lines.iter().filter(|line| speaks(line)).filter_map(at).filter(|&at| at <= spoke).max();
  let by = called.unwrap_or(spoke);
  let word = timed
    .iter()
    .filter(|timed| timed.entered_at.is_some_and(|entered| entered <= by))
    .max_by_key(|timed| timed.entered_at);
  let mut found = match word {
    Some(word) => part_answered(db, chat_id, talk, message_id, Some(&word.messages)).await?,
    None => None,
  };

  if found.is_none() {
    found = part_answered(db, chat_id, talk, message_id, None).await?;
  }

  let Some((answers, part)) = found else { return Ok((None, None)) };
  let Some(ended) = part.ended_at else { return Ok((Some(answers), None)) };

  if rows::answered_aloud(db, chat_id, answers).await? {
    return Ok((Some(answers), None));
  }

  let word = word.filter(|word| word.messages.contains(&answers));
  let received = word.and_then(|word| word.received_at);
  let recalled: i64 = timed
    .iter()
    .flat_map(|timed| &timed.hooks)
    .filter(|hook| hook.hook != "behind" && received.is_some_and(|from| hook.at >= from) && hook.at <= by)
    .filter_map(|hook| hook.recall_ms)
    .sum();
  let moments = Moments {
    ended,
    quiet_ms: part.quiet_ms,
    hear_ms: part.hear_ms,
    received,
    entered: word.and_then(|word| word.entered_at),
    recall_ms: Some(recalled),
    called,
    spoke,
    sounded,
    play_ms,
  };

  Ok((Some(answers), Some(moments.stages())))
}
