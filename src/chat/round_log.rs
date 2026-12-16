//! The round log (docs/instruction.md, 「The round log」): a row for a round's own send and one for its end, read
//! back by round. The rows of a judgement, an audit, a closing check or an instruction stage are no longer written.

use std::collections::{BTreeSet, HashMap, HashSet};

use receiver_ports::gate::IndexEntry;
use sea_orm::{ConnectionTrait, QueryResult};
use serde_json::{Value, json};

use crate::receiver::Receiver;
use crate::store::{Fault, settings};
use crate::{all, now_ms, one, run};

/// What the session held as a round's send went out: the session it continued and each path it held with the
/// version.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Before {
  pub session: Option<String>,
  pub loads: HashMap<String, String>,
}

/// The brain memory a piece read is, off the two path forms the gate builds for one memory: `memories/<id>` and
/// `memories/<room>/memory-<id>`. The room's due list, `memories/<room>`, is none.
pub fn memory_of(path: &str, chat_id: i64) -> Option<i64> {
  let rest = path.strip_prefix("memories/")?;

  match rest.split_once('/') {
    None => rest.parse::<i64>().ok().filter(|id| *id != chat_id),
    Some((room, slug)) => {
      room.parse::<i64>().ok()?;
      slug.strip_prefix("memory-")?.parse::<i64>().ok()
    }
  }
}

/// What a round read from the brain (docs/instruction.md, 「The round log」): every piece the session read itself
/// through the index, by the loads it gained or changed and by the index reads its runs logged, a piece the session
/// already held at that version standing as held.
pub async fn reads(
  receiver: &Receiver,
  agent: &str,
  chat_id: i64,
  session: Option<&str>,
  before: &Before,
  runs: &[String],
) -> Vec<Read> {
  let after = super::context::loaded_in(receiver, session).await.unwrap_or_default();
  let earlier = if before.session.as_deref() == session {
    before.loads.clone()
  } else {
    Default::default()
  };
  let room_audience = crate::audience::audience(receiver, chat_id, agent).await;
  let index: Vec<(String, IndexEntry)> = receiver
    .units()
    .gate
    .index(chat_id, session, Some(agent), room_audience)
    .await
    .ok()
    .flatten()
    .unwrap_or_default()
    .into_iter()
    .flat_map(|group| {
      let name = group.group;

      group.entries.into_iter().map(move |entry| (name.clone(), entry))
    })
    .filter(|(_, entry)| !entry.path.is_empty())
    .collect();
  let named: HashMap<&str, &IndexEntry> =
    index.iter().map(|(_, entry)| (entry.path.as_str(), entry)).collect();
  let read = |path: &str, how: &str| Read {
    path: path.to_owned(),
    holds: named.get(path).map(|entry| entry.holds.clone()),
    memory_id: named.get(path).and_then(|entry| entry.memory_id).or_else(|| memory_of(path, chat_id)),
    how: how.to_owned(),
  };
  let mut pulled: BTreeSet<(String, &'static str)> = after
    .iter()
    .filter(|(path, version)| earlier.get(*path) != Some(*version))
    .map(|(path, _)| (path.clone(), "read"))
    .collect();
  let gained: HashSet<String> = pulled.iter().map(|(path, _)| path.clone()).collect();

  for path in logged_reads(receiver, runs, &index).await {
    if gained.contains(&path) {
      continue;
    }

    let held = earlier
      .get(&path)
      .is_some_and(|version| after.get(&path).is_none_or(|now| now == version));

    pulled.insert((path, if held { "held" } else { "read" }));
  }

  pulled.into_iter().map(|(path, how)| read(&path, how)).collect()
}

// The paths of the index's pieces a round's runs logged a read of: each call whose input names an entry of the
// index by its group and slug.
async fn logged_reads(receiver: &Receiver, runs: &[String], index: &[(String, IndexEntry)]) -> Vec<String> {
  let agency = &receiver.units().agency;
  let mut paths = vec![];

  for run in runs {
    for line in agency.run_log(run, None).await.unwrap_or_default() {
      if line.get("kind").and_then(serde_json::Value::as_str) != Some("tool") {
        continue;
      }

      let Some(input) = line
        .get("text")
        .and_then(serde_json::Value::as_str)
        .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
      else {
        continue;
      };
      let field = |name: &str| input.get(name).and_then(serde_json::Value::as_str).map(str::to_owned);
      let (Some(group), Some(slug)) = (field("group"), field("slug")) else { continue };

      if let Some((_, entry)) = index.iter().find(|(named, entry)| *named == group && entry.slug == slug) {
        paths.push(entry.path.clone());
      }
    }
  }

  paths
}

/// The name the message send's row goes by.
pub const MESSAGE: &str = "message";

/// What a row of the log is a row of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
  /// The round's own send, whose answer is the message.
  Round,
  /// The round's end.
  End,
}

impl Kind {
  pub fn word(self) -> &'static str {
    match self {
      Self::Round => "round",
      Self::End => "end",
    }
  }
}

/// What the journal records where a run failed with nothing said of why.
pub const NO_REASON: &str = "none given";

/// How a send of the round ended: answered, or failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answered {
  Answered,
  Failed,
}

impl Answered {
  pub fn word(self) -> &'static str {
    match self {
      Self::Answered => "answered",
      Self::Failed => "failed",
    }
  }
}

/// One thing a round read from the brain (docs/instruction.md, 「The round log」): its path, what it holds, the brain
/// memory it is where it is one, and how it was read — `attached`, `held` or `read`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Read {
  pub path: String,
  pub holds: Option<String>,
  /// The brain memory the piece is, where it is one.
  #[serde(rename = "memoryId", default, skip_serializing_if = "Option::is_none")]
  pub memory_id: Option<i64>,
  pub how: String,
}

impl Read {
  /// Whether the piece went in full, attached or read, rather than as a mark of what the session held.
  pub fn full(&self) -> bool {
    self.how == "attached" || self.how == "read"
  }
}

/// The log of one round as it is written: the round, the room and the agent, whose conversations tell each row,
/// the number the next row takes, counted from 1, and the answer the last send gave, which the next is compared
/// with.
pub struct Log {
  receiver: Receiver,
  round: String,
  chat_id: i64,
  agent: String,
  number: i64,
  last: Option<String>,
}

impl Log {
  pub fn new(receiver: &Receiver, round: &str, chat_id: i64, agent: &str) -> Self {
    Log {
      receiver: receiver.clone(),
      round: round.to_owned(),
      chat_id,
      agent: agent.to_owned(),
      number: 1,
      last: None,
    }
  }

  /// A send of the round written down: its question, its answer where it gave one, how it ended, what the row says
  /// beside that ending (why a run failed) and how long it took.
  pub async fn round(
    &mut self,
    kind: Kind,
    question: &str,
    answer: Option<&str>,
    ended: Answered,
    detail: Option<&str>,
    ms: i64,
  ) {
    let changed = match (answer, self.last.as_deref()) {
      (Some(answer), Some(last)) => answer.trim() != last.trim(),
      _ => false,
    };
    let row = Row {
      kind,
      question,
      answer,
      changed,
      outcome: ended.word(),
      detail,
      ms,
      reads: &[],
      session: None,
    };

    self.write(&row).await;

    if let Some(answer) = answer {
      self.last = Some(answer.to_owned());
    }
  }

  /// The round's end written down, why it ended so, what the round read from the brain and the session its send
  /// ran on.
  pub async fn end(&mut self, detail: &str, ms: i64, reads: &[Read], session: Option<&str>) {
    let row = Row {
      kind: Kind::End,
      question: "",
      answer: None,
      changed: false,
      outcome: "message",
      detail: Some(detail),
      ms,
      reads,
      session,
    };

    self.write(&row).await;
  }

  async fn write(&mut self, row: &Row<'_>) {
    let at = now_ms();
    let number = self.number;
    let loaded = if row.kind == Kind::End {
      loaded(self.receiver.db(), self.chat_id, row.session)
        .await
        .inspect_err(|why| {
          eprintln!(
            "chat {}: what the session read before the round could not be counted: {}",
            self.chat_id, why.detail
          )
        })
        .ok()
    } else {
      None
    };
    let written = run(
      self.receiver.db(),
      r#"INSERT INTO "instruction_rounds" ("round", "chat_id", "agent", "number", "question", "kind", "answer_chars",
           "changed", "outcome", "detail", "answer", "ms", "at", "reads", "session", "loaded", "versions")
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17)"#,
      vec![
        self.round.clone().into(),
        self.chat_id.into(),
        self.agent.clone().into(),
        number.into(),
        row.question.into(),
        row.kind.word().into(),
        row.chars().into(),
        row.changed.into(),
        row.outcome.into(),
        row.detail.map(str::to_owned).into(),
        row.answer.map(str::to_owned).into(),
        row.ms.into(),
        at.into(),
        (!row.reads.is_empty()).then(|| serde_json::to_string(row.reads).unwrap_or_default()).into(),
        row.session.map(str::to_owned).into(),
        loaded.into(),
        Option::<String>::None.into(),
      ],
    )
    .await;

    self.number += 1;

    if let Err(why) = written {
      eprintln!("chat {}: a round could not be written down: {}", self.chat_id, why.detail);
    }
  }
}

struct Row<'a> {
  kind: Kind,
  question: &'a str,
  answer: Option<&'a str>,
  changed: bool,
  outcome: &'a str,
  detail: Option<&'a str>,
  ms: i64,
  reads: &'a [Read],
  session: Option<&'a str>,
}

impl Row<'_> {
  fn chars(&self) -> i64 {
    self.answer.map_or(0, |answer| answer.chars().count() as i64)
  }
}

/// Where the round log's last row as a session's ended generation was released is kept: the end rows after it
/// alone count what the session's present generation read (docs/instruction.md, 「The round log」).
pub fn cut_key(session: &str) -> String {
  format!("loaded_cut:{session}")
}

/// A session's ended generation cut off from the count: the round log's last row written down as its cut, so the
/// next round of the session in any room counts from 0.
pub async fn cut<C: ConnectionTrait>(db: &C, session: &str) -> Result<(), Fault> {
  let last = one(db, r#"SELECT COALESCE(MAX("id"), 0) AS "last" FROM "instruction_rounds""#, vec![])
    .await?
    .map(|row| row.try_get::<i64>("", "last"))
    .transpose()?
    .unwrap_or_default();

  settings::set(db, &cut_key(session), &last.to_string()).await
}

/// How many pieces the room's earlier rounds of the session's present generation read in full before a round
/// (docs/instruction.md, 「The round log」): the latest earlier end after the session's cut, its own count and its
/// reads that went in full, a held one counting nothing; 0 where no such end of the room and session stands or the
/// round ran on no session.
pub async fn loaded<C: ConnectionTrait>(db: &C, chat_id: i64, session: Option<&str>) -> Result<i64, Fault> {
  let Some(session) = session else {
    return Ok(0);
  };
  let after = settings::get(db, &cut_key(session))
    .await?
    .and_then(|held| held.parse::<i64>().ok())
    .unwrap_or_default();
  let latest = one(
    db,
    r#"SELECT "loaded", "reads" FROM "instruction_rounds"
         WHERE "chat_id" = $1 AND "session" = $2 AND "kind" = 'end' AND "id" > $3 ORDER BY "id" DESC LIMIT 1"#,
    vec![chat_id.into(), session.into(), after.into()],
  )
  .await?;
  let Some(latest) = latest else {
    return Ok(0);
  };
  let before = latest.try_get::<Option<i64>>("", "loaded")?.unwrap_or_default();
  let full = latest
    .try_get::<Option<String>>("", "reads")?
    .and_then(|reads| serde_json::from_str::<Vec<Read>>(&reads).ok())
    .unwrap_or_default()
    .iter()
    .filter(|read| read.full())
    .count() as i64;

  Ok(before + full)
}

/// A row of the log as the routes answer it.
pub fn member(row: &QueryResult) -> Result<Value, Fault> {
  Ok(json!({
    "id": row.try_get::<i64>("", "id")?,
    "agentName": row.try_get::<String>("", "agent")?,
    "number": row.try_get::<i64>("", "number")?,
    "question": row.try_get::<String>("", "question")?,
    "kind": row.try_get::<String>("", "kind")?,
    "answerChars": row.try_get::<i64>("", "answer_chars")?,
    "changed": row.try_get::<bool>("", "changed")?,
    "outcome": row.try_get::<String>("", "outcome")?,
    "detail": row.try_get::<Option<String>>("", "detail")?,
    "answer": row.try_get::<Option<String>>("", "answer")?,
    "ms": row.try_get::<i64>("", "ms")?,
    "at": row.try_get::<i64>("", "at")?,
    "reads": row
      .try_get::<Option<String>>("", "reads")?
      .and_then(|reads| serde_json::from_str::<Vec<Read>>(&reads).ok())
      .unwrap_or_default(),
    "session": row.try_get::<Option<String>>("", "session")?,
    "loaded": row.try_get::<Option<i64>>("", "loaded")?,
    "versions": row
      .try_get::<Option<String>>("", "versions")?
      .and_then(|versions| serde_json::from_str::<Value>(&versions).ok())
      .unwrap_or_else(|| json!([])),
  }))
}

/// A room's newest rounds, at most `limit` of them, oldest first, and whether older rounds stand.
pub async fn newest_rounds<C: ConnectionTrait>(
  db: &C,
  chat_id: i64,
  limit: u64,
) -> Result<(Vec<String>, bool), Fault> {
  let rows = all(
    db,
    r#"SELECT "round" FROM "instruction_rounds" WHERE "chat_id" = $1
         GROUP BY "round" ORDER BY max("id") DESC LIMIT $2"#,
    vec![chat_id.into(), (limit + 1).into()],
  )
  .await?;
  let mut rounds = rows
    .iter()
    .map(|row| row.try_get::<String>("", "round"))
    .collect::<Result<Vec<String>, _>>()?;
  let more = rounds.len() as u64 > limit;

  rounds.truncate(limit as usize);
  rounds.reverse();

  Ok((rounds, more))
}

/// The rows of the rounds named, each round's in the order they were written, a round with none not in it.
pub async fn read<C: ConnectionTrait>(
  db: &C,
  chat_id: i64,
  rounds: &[String],
) -> Result<Vec<Value>, Fault> {
  let mut read: Vec<(String, Vec<Value>)> = vec![];

  for round in rounds {
    let rows = all(
      db,
      r#"SELECT "id", "agent", "number", "question", "kind", "answer_chars", "changed", "outcome", "detail",
                "answer", "ms", "at", "reads", "session", "loaded", "versions"
           FROM "instruction_rounds" WHERE "chat_id" = $1 AND "round" = $2 ORDER BY "id""#,
      vec![chat_id.into(), round.clone().into()],
    )
    .await?;

    if !rows.is_empty() {
      read.push((round.clone(), rows.iter().map(member).collect::<Result<Vec<Value>, Fault>>()?));
    }
  }

  Ok(read.into_iter().map(|(round, rows)| json!({ "round": round, "rows": rows })).collect())
}
