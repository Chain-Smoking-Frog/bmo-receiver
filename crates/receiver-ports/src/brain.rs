//! The brain's port: a session's fold reported to the agent's brain, the voice print a person is linked to, and
//! the keys of one person told to every brain
//! (`docs/boundary-api.md`, 「The brain」; the brain's `docs/boundary-api.md`). Bodies are camelCase, behind
//! the bearer token the configuration holds for it. Every call is offered once: a refused connection ends it.
//! The agent's brain is kept by the agent's name once a lookup found it, and let go where the brain answers a
//! call on it 404, so the next call looks it up again.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use futures_util::future::BoxFuture;
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};

use crate::http::{Answer, Caller, Patience, Peer};

#[derive(Deserialize)]
struct Brain {
  id: i64,
}

#[derive(Deserialize)]
struct Page {
  items: Vec<Brain>,
}

/// The subject type a person stands under in the brain, keyed by the sender number the receiver holds.
pub const PERSON: &str = "person";

// The key the memory linking a person to a voice print stands under.
fn voice_link_key(print_key: &str) -> String {
  format!("voiceprint:{print_key}")
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NewMemory<'a> {
  #[serde(rename = "type")]
  kind: &'a str,
  text: &'a str,
  actor_name: &'a str,
  key: &'a str,
  subjects: [NewSubject<'a>; 1],
}

#[derive(Serialize)]
struct NewSubject<'a> {
  #[serde(rename = "type")]
  kind: &'a str,
  key: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Move<'a> {
  status: &'a str,
  actor_name: &'a str,
}

#[derive(Deserialize)]
struct Row {
  id: i64,
}

#[derive(Deserialize)]
struct Rows {
  items: Vec<Row>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Fold<'a> {
  session_key: &'a str,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Folded {
  cleared_count: i64,
}

#[derive(Serialize)]
struct PersonKeys<'a> {
  keys: &'a [String],
}

/// The rows a join of a person's keys changed, over every brain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Joined {
  pub subjects: i64,
  pub subject_links: i64,
  pub keys: i64,
}

/// A subject a signal names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SignalSubject {
  #[serde(rename = "type")]
  pub kind: &'static str,
  pub key: String,
}

/// Something that happened, as the brain's promises wait for it (the brain's `POST /signals`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Signal {
  /// Names it, so one told twice counts once.
  pub id: String,
  pub event: String,
  pub subjects: Vec<SignalSubject>,
  /// When it happened, in milliseconds since the epoch.
  pub at: i64,
  /// The agent that did it.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub agent: Option<String>,
}

#[derive(Deserialize)]
struct PersonJoined {
  joined: Joined,
}

/// Every call the receiver makes on the brain: each for an agent's one brain, none where the agent has none or more
/// than one, but the join of a person's keys and the signals, which are every brain's.
pub trait BrainUnit: Send + Sync {
  /// A session's fold reported to the agent's brain under its key; the marks it cleared.
  fn fold<'a>(&'a self, agent: &'a str, session_key: &'a str) -> BoxFuture<'a, Answer<Option<i64>>>;

  /// The agent's brain told that the person keyed `person` has the voice print `print_key`, as the fact `text`; one
  /// that already stands for the print is left.
  fn link_voice<'a>(
    &'a self,
    _agent: &'a str,
    _person: &'a str,
    _print_key: &'a str,
    _text: &'a str,
  ) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async { Ok(()) })
  }

  /// The name a person first heard by the voice print `print_key` goes by, written to the agent's brain.
  fn name_person<'a>(
    &'a self,
    _agent: &'a str,
    _person: &'a str,
    _print_key: &'a str,
    _name: &'a str,
  ) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async { Ok(()) })
  }

  /// The fact linking a person to the voice print `print_key` ended in the agent's brain.
  fn unlink_voice<'a>(&'a self, _agent: &'a str, _print_key: &'a str) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async { Ok(()) })
  }

  /// Something that happened told to every brain's promises.
  fn signal<'a>(&'a self, _signal: &'a Signal) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async { Ok(()) })
  }

  /// The keys named are one person's, joined in every brain that holds a person under any of them, the subject
  /// under the first standing; nothing is joined on a brain that keeps no people.
  fn join_person<'a>(&'a self, _keys: &'a [String]) -> BoxFuture<'a, Answer<Joined>> {
    Box::pin(async { Ok(Joined::default()) })
  }
}

/// The brain over HTTP, with the agents' brains it has found.
#[derive(Debug, Clone)]
pub struct HttpBrain {
  caller: Caller,
  brains: Arc<Mutex<HashMap<String, i64>>>,
}

impl HttpBrain {
  /// The brain at the peer's address, each call offered once.
  pub fn new(peer: &Peer) -> Self {
    Self::with_caller(Caller::new(peer).with_patience(Patience {
      every: Duration::ZERO,
      ..Patience::default()
    }))
  }

  pub fn with_caller(caller: Caller) -> Self {
    Self {
      caller,
      brains: Arc::default(),
    }
  }

  fn kept(&self) -> std::sync::MutexGuard<'_, HashMap<String, i64>> {
    self.brains.lock().unwrap_or_else(PoisonError::into_inner)
  }

  // The agent's one brain: the one kept, else the one a lookup finds, kept from then on.
  async fn brain_of(&self, agent: &str) -> Answer<Option<i64>> {
    if let Some(id) = self.kept().get(agent) {
      return Ok(Some(*id));
    }

    let query = [("agentKey", agent.to_owned()), ("limit", "2".to_owned())];
    let page: Page = self.caller.get(&["brains"], &query).await?;
    let [brain] = page.items.as_slice() else {
      return Ok(None);
    };

    self.kept().insert(agent.to_owned(), brain.id);

    Ok(Some(brain.id))
  }

  // A memory about one person written under a key to the agent's brain; a live one holding the key is left.
  async fn written(&self, agent: &str, kind: &str, person: &str, key: &str, text: &str) -> Answer<()> {
    let Some(brain) = self.brain_of(agent).await? else {
      return Ok(());
    };
    let memory = NewMemory {
      kind,
      text,
      actor_name: agent,
      key,
      subjects: [NewSubject {
        kind: PERSON,
        key: person,
      }],
    };
    let written: Answer<IgnoredAny> =
      self.caller.post(&["brains", &brain.to_string(), "memories"], &memory).await;

    match written {
      Err(failure) if failure.status() == Some(409) => Ok(()),
      written => self.settled(agent, written).map(drop),
    }
  }

  // A call on the agent's brain's answer: a 404 lets the kept brain go.
  fn settled<T>(&self, agent: &str, answer: Answer<T>) -> Answer<Option<T>> {
    match answer {
      Ok(answer) => Ok(Some(answer)),
      Err(failure) if failure.status() == Some(404) => {
        self.kept().remove(agent);

        Ok(None)
      }
      Err(failure) => Err(failure),
    }
  }
}

impl BrainUnit for HttpBrain {
  fn fold<'a>(&'a self, agent: &'a str, session_key: &'a str) -> BoxFuture<'a, Answer<Option<i64>>> {
    Box::pin(async move {
      let Some(brain) = self.brain_of(agent).await? else {
        return Ok(None);
      };
      let brain = brain.to_string();
      let folded: Answer<Folded> =
        self.caller.post(&["brains", &brain, "folds"], &Fold { session_key }).await;

      Ok(self.settled(agent, folded)?.map(|folded| folded.cleared_count))
    })
  }

  fn link_voice<'a>(
    &'a self,
    agent: &'a str,
    person: &'a str,
    print_key: &'a str,
    text: &'a str,
  ) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async move { self.written(agent, "fact", person, &voice_link_key(print_key), text).await })
  }

  fn name_person<'a>(
    &'a self,
    agent: &'a str,
    person: &'a str,
    print_key: &'a str,
    name: &'a str,
  ) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async move {
      let key = format!("voiceprint-name:{print_key}");

      self.written(agent, "name", person, &key, name).await
    })
  }

  fn unlink_voice<'a>(&'a self, agent: &'a str, print_key: &'a str) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async move {
      let Some(brain) = self.brain_of(agent).await? else {
        return Ok(());
      };
      let brain = brain.to_string();
      let query = [
        ("key", voice_link_key(print_key)),
        ("status", "active".to_owned()),
        ("record", "false".to_owned()),
      ];
      let read: Answer<Rows> = self.caller.get(&["brains", &brain, "memories"], &query).await;
      let Some(read) = self.settled(agent, read)? else {
        return Ok(());
      };

      for row in read.items {
        let moved = Move {
          status: "invalidated",
          actor_name: agent,
        };
        let _: IgnoredAny =
          self.caller.patch(&["brains", &brain, "memories", &row.id.to_string()], &moved).await?;
      }

      Ok(())
    })
  }

  fn signal<'a>(&'a self, signal: &'a Signal) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async move {
      let _: IgnoredAny = self.caller.post(&["signals"], signal).await?;

      Ok(())
    })
  }

  fn join_person<'a>(&'a self, keys: &'a [String]) -> BoxFuture<'a, Answer<Joined>> {
    Box::pin(async move {
      let answer: PersonJoined = self.caller.post(&["person-joins"], &PersonKeys { keys }).await?;

      Ok(answer.joined)
    })
  }
}
