//! Whose words the rounds carried in a room hold (docs/api.md, 「Supervisors」).

use std::collections::BTreeSet;

use axum::extract::{Path, RawQuery, State};
use serde::Deserialize;
use serde_json::json;

use super::{Answered, Served, answered, query};
use crate::chat::conversation::{Answering, HeardMessage};
use crate::presence::taken;

#[derive(Deserialize, Default)]
struct Asked {
  #[serde(default)]
  supervisor: Option<String>,
  #[serde(default)]
  message: Option<i64>,
}

// The senders asked about, and whether one of the words is nobody's who can be named.
struct Speakers {
  senders: BTreeSet<i64>,
  unknown: bool,
}

/// `GET /rooms/{roomId}/speaking`: the accounts of the people whose words the rounds carried in the room hold, or
/// of the one who said `message`, whether some word is of a speaker no account is known for, and whether any round
/// is carried there at all.
pub async fn speaking(State(served): State<Served>, Path(room): Path<i64>, raw: RawQuery) -> Answered {
  let asked = query::<Asked>(raw)?;
  let receiver = &served.receiver;
  let supervisor = asked.supervisor.as_deref().map(str::trim).filter(|name| !name.is_empty());
  let rounds = receiver.runner().map(|runner| runner.carried_in(supervisor, room)).unwrap_or_default();
  let Speakers {
    senders,
    mut unknown,
  } = match asked.message {
    Some(message) => of_message(&rounds, message),
    None => of_rounds(&rounds),
  };
  let mut accounts = BTreeSet::new();

  for sender in senders {
    match taken::linked(receiver, sender).await {
      Some(account) => {
        accounts.insert(account);
      }
      None => unknown = true,
    }
  }

  answered(json!({ "accounts": accounts, "unknown": unknown, "carried": !rounds.is_empty() }))
}

// A word brought in from elsewhere is somebody else's, as a word with no sender is.
fn of_rounds(rounds: &[(Answering, Vec<HeardMessage>)]) -> Speakers {
  Speakers {
    senders: rounds.iter().flat_map(|(answering, _)| answering.peoples.iter().copied()).collect(),
    unknown: rounds.iter().any(|(answering, _)| answering.brought_in || answering.unattributed),
  }
}

// Words of another room may stand in a round under their own numbers, so every held message of the number counts.
fn of_message(rounds: &[(Answering, Vec<HeardMessage>)], message: i64) -> Speakers {
  let senders: BTreeSet<i64> = rounds
    .iter()
    .flat_map(|(_, heard)| heard)
    .filter(|said| said.message_id == message)
    .map(|said| said.sender)
    .collect();
  let unknown = senders.is_empty();

  Speakers { senders, unknown }
}
