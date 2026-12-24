//! The deployment briefing (docs/wake.md, 「Quiet instructions」): at a round of the owner's private chat that
//! finds deployments gone live since the agent last briefed the owner, one quiet row for that chat naming them and
//! asking the agent to tell the owner what went live. The moment is the agent's, whatever sessions it answers on. A
//! deployment is no session event: nothing here says a session reopened. The row is written before the round asks
//! for its riders, so the round carries it.

use std::path::{Path, PathBuf};

use receiver_policy::fill_marks;
use receiver_policy::restart::RESTART;
use serde_json::Value;

use super::instructions::{Cause, Queued, queue};
use crate::now_ms;
use crate::receiver::Receiver;
use crate::receiver::wake::agents;
use crate::store::settings;

// The folder a unit's deploy root is named by, before the unit's name.
const ROOT_PREFIX: &str = "bmo-";

// The deployment record under a deploy root.
const RECORD: &str = "deployed.json";

// How much of a commit stands for a version where the record names none.
const COMMIT_CHARS: usize = 12;

/// One unit's deployment as its record tells it (docs/boundary-api.md, 「The deployments」).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deployed {
  pub unit: String,
  pub version: String,
  pub message: Option<String>,
  pub commit: Option<String>,
  pub at: i64,
}

// A moment as a record writes it: an RFC 3339 time, or epoch milliseconds.
fn moment(value: &Value) -> Option<i64> {
  value.as_i64().or_else(|| {
    chrono::DateTime::parse_from_rfc3339(value.as_str()?)
      .ok()
      .map(|at| at.timestamp_millis())
  })
}

// A moment as the instruction names it: RFC 3339 in UTC, to the second.
fn moment_text(at: i64) -> String {
  chrono::DateTime::from_timestamp_millis(at)
    .map(|at| at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
    .unwrap_or_else(|| at.to_string())
}

// The first of the fields a record carries words in, on one line.
fn words(record: &Value, fields: &[&str]) -> Option<String> {
  fields.iter().find_map(|field| {
    let said = record[*field].as_str()?.split_whitespace().collect::<Vec<&str>>().join(" ");

    (!said.is_empty()).then_some(said)
  })
}

/// The deployment a unit's deploy root records, or none where it holds no record that reads.
pub fn deployment(root: &Path, unit: &str) -> Option<Deployed> {
  let text = std::fs::read_to_string(root.join(RECORD)).ok()?;
  let record: Value = serde_json::from_str(&text).ok()?;
  let at = moment(&record["at"])?;
  let committed = || {
    let commit: String = record["commit"].as_str()?.chars().take(COMMIT_CHARS).collect();

    (!commit.is_empty()).then_some(commit)
  };
  let commit = committed();
  let version = words(&record, &["version"]).or_else(|| commit.clone()).unwrap_or_default();

  Some(Deployed {
    unit: unit.to_owned(),
    version,
    message: words(&record, &["message", "summary", "subject"]),
    commit,
    at,
  })
}

/// Every unit's deployment the deploy roots' folder holds, oldest first; with `only`, those units' alone.
pub fn deployments(roots: &Path, only: Option<&[String]>) -> Vec<Deployed> {
  let Ok(folders) = std::fs::read_dir(roots) else {
    return vec![];
  };
  let mut found: Vec<Deployed> = folders
    .filter_map(Result::ok)
    .filter_map(|folder| {
      let name = folder.file_name().to_string_lossy().into_owned();
      let unit = name.strip_prefix(ROOT_PREFIX)?.to_owned();

      if only.is_some_and(|only| !only.contains(&unit)) {
        return None;
      }

      deployment(&folder.path(), &unit)
    })
    .collect();

  found.sort_by(|one, other| one.at.cmp(&other.at).then_with(|| one.unit.cmp(&other.unit)));
  found
}

/// The repository a unit's deploy root is named for.
pub fn repository_of(unit: &str) -> String {
  format!("{ROOT_PREFIX}{unit}")
}

/// The one line naming the deployments since the last briefing, in the restart policy's words.
pub fn instruction(deployed: &[Deployed]) -> String {
  let said = &RESTART.briefing;
  let clauses: Vec<String> = deployed
    .iter()
    .map(|one| {
      let at = moment_text(one.at);
      let marks = [("unit", one.unit.as_str()), ("version", one.version.as_str()), ("at", at.as_str())];

      match (&one.message, &one.commit) {
        (Some(message), Some(commit)) => fill_marks(
          &said.deployed,
          &[marks[0], marks[1], marks[2], ("message", message.as_str()), ("commit", commit.as_str())],
        ),
        (None, Some(commit)) => {
          fill_marks(&said.no_message, &[marks[0], marks[1], marks[2], ("commit", commit.as_str())])
        }
        (Some(message), None) => fill_marks(
          &said.deployed_no_commit,
          &[marks[0], marks[1], marks[2], ("message", message.as_str())],
        ),
        (None, None) => fill_marks(&said.no_message_no_commit, &marks),
      }
    })
    .collect();

  clauses.join(&said.joiner)
}

/// Where the units' deploy roots stand, which leaves the briefing unwritten where it names none.
pub struct Briefings {
  roots: Option<PathBuf>,
}

impl Briefings {
  pub fn new(roots: Option<PathBuf>) -> Self {
    Self { roots }
  }

  /// At a round's start: an agent with no briefing moment has it set the restart policy's fresh while back, by a
  /// round of any room. At a round of the owner's private room, deployments live since the moment are written as
  /// the owner's briefing and the moment moves to the latest of them; a row still waiting stays beside the new one.
  /// Only an agent that answers that room, by the rule the wake reads who answers a room by, briefs him: another
  /// agent's rounds write nothing, since a row for an agent that does not answer a room is never handed there.
  pub async fn note(&self, receiver: &Receiver, agent: &str, chat_id: i64) {
    let Some(roots) = &self.roots else {
      return;
    };
    // The briefing is the agent's owner account's, in that account's private room as anyone's is found; with none
    // found the briefing's moment stays, so it is written once the room is found.
    let Some(owner) = crate::accounts::agents_private_room(receiver, agent).await else {
      return;
    };

    match agents::answers(receiver, agent, owner, crate::listings::Asked::Notice).await {
      Ok(true) => {}
      Ok(false) => return,
      Err(why) => {
        eprintln!(
          "chat {chat_id}: whether {agent} answers the owner's room could not be read, so no briefing: {why}"
        );
        return;
      }
    }

    let db = receiver.db();
    let now = now_ms();
    let key = format!("{agent}_briefed_at");
    let fresh = now - RESTART.fresh_minutes * 60_000;
    let since = match settings::held_or_set(db, &key, &fresh.to_string()).await {
      Ok(held) => held.parse().unwrap_or(fresh),
      Err(why) => {
        eprintln!("{agent}: the moment of the last briefing could not be read: {}", why.detail);
        return;
      }
    };

    if chat_id != owner {
      return;
    }

    let deployed: Vec<Deployed> =
      deployments(roots, None).into_iter().filter(|one| one.at > since).collect();
    let Some(latest) = deployed.last().map(|one| one.at) else {
      return;
    };

    let said = &RESTART.briefing;
    // A kind of its own, so the row of a round that failed and gave it back is not replaced by this one.
    let kind = format!("{}:{now}", said.kind);
    let queued = Queued {
      kind: Some(&kind),
      sort: Some(&said.sort),
      rides_for_good: true,
      cause: Cause::Housekeeping,
      ..Queued::default()
    };

    match queue(db, agent, owner, &instruction(&deployed), &queued).await {
      Ok(id) => {
        println!(
          "chat {chat_id}: {agent}'s briefing on {} deployment(s), instruction {id}",
          deployed.len()
        );

        if let Err(why) = settings::set(db, &key, &latest.to_string()).await {
          eprintln!("{agent}: the moment of the last briefing could not be kept: {}", why.detail);
        }
      }
      Err(why) => eprintln!("chat {chat_id}: the deployment briefing was not written: {}", why.detail),
    }
  }
}
