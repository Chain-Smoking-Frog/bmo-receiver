//! The gate port: the brain's index read, a room's judgements written and a supervisor's gate options copied
//! (`docs/boundary-api.md`, 「The gate」). The bodies are the gate's published shapes (`docs/api.md`): camelCase
//! keys, epoch milliseconds, and the gate's own names — `roomId`, `messageId`, `gateName`, `agentName` and
//! `fromAgentName`.

use futures_util::future::BoxFuture;
use reqwest::Method;
use serde::{Deserialize, Serialize};

use crate::http::{Answer, Caller, Peer};

/// An event a round carries: its kind, and the item it is about where it is about one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SituationEvent {
  pub kind: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub item_id: Option<i64>,
}

/// Whom a room's reference may reach for an agent: `internal` where everyone in the room stands in the company of
/// the agent's owner, `external` where anyone else sits there or who sits there could not be read
/// (`docs/receiver.md`, 「Whether someone outside the company sits in a room」).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Audience {
  Internal,
  External,
}

impl Audience {
  /// The word the gate reads it by.
  pub fn as_str(self) -> &'static str {
    match self {
      Self::Internal => "internal",
      Self::External => "external",
    }
  }
}

/// A decision written into a room's log: a round's skip, a re-ask, an answer sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Judgement {
  pub room_id: i64,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub message_id: Option<i64>,
  pub gate_name: String,
  pub verdict: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub detail: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub ms: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub round: Option<String>,
}

/// Every call the receiver makes on the gate.
pub trait Gate: Send + Sync {
  fn judge<'a>(&'a self, judgement: &'a Judgement) -> BoxFuture<'a, Answer<()>>;

  /// Every judgement of the room written at or after `since`, in epoch milliseconds, and naming no message yet,
  /// filed under `message_id`: a round's judgements under the message its answer went out as.
  fn attach<'a>(&'a self, room_id: i64, message_id: i64, since: i64) -> BoxFuture<'a, Answer<()>>;

  /// The gate options of `from_agent_name` copied, as they are now, for the agent that has just stood up.
  fn copy_options<'a>(&'a self, agent_name: &'a str, from_agent_name: &'a str)
  -> BoxFuture<'a, Answer<()>>;

  /// The brain's index for an agent in a room and the audience the room holds, its unread counted against the
  /// session's loads; none where the gate serves no index.
  fn index<'a>(
    &'a self,
    _room: i64,
    _session: Option<&'a str>,
    _agent: Option<&'a str>,
    _audience: Audience,
  ) -> BoxFuture<'a, Answer<Option<Vec<IndexGroup>>>> {
    Box::pin(async { Ok(None) })
  }

  /// Each original put into `language`, in the order given; one call takes at most sixteen.
  fn translate<'a>(
    &'a self,
    language: &'a str,
    originals: &'a [String],
  ) -> BoxFuture<'a, Answer<Vec<Reading>>>;
}

/// One group of the brain's index as the gate answers it: its name, how many of its entries the session has not
/// read, what changed lately, where anything did, and its entries.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct IndexGroup {
  pub group: String,
  pub unread: u64,
  #[serde(default)]
  pub hint: Option<String>,
  #[serde(default)]
  pub entries: Vec<IndexEntry>,
}

/// One entry of the brain's index: its slug, what it holds, and the path a piece read of it is recorded under among
/// the session's loads.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct IndexEntry {
  pub slug: String,
  pub holds: String,
  #[serde(default)]
  pub path: String,
  /// The brain memory the entry is, where the gate names one.
  #[serde(default, rename = "memoryId")]
  pub memory_id: Option<i64>,
}

/// One original as the gate's translation reads it: `whole` where no part of it was left as it was.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Reading {
  pub text: String,
  pub whole: bool,
}

#[derive(Deserialize)]
struct Readings {
  readings: Vec<Reading>,
}

#[derive(Serialize)]
struct Translating<'a> {
  language: &'a str,
  originals: &'a [String],
}

#[derive(Deserialize)]
struct Index {
  groups: Vec<IndexGroup>,
}

/// The gate over HTTP.
#[derive(Debug, Clone)]
pub struct HttpGate {
  caller: Caller,
}

impl HttpGate {
  pub fn new(peer: &Peer) -> Self {
    Self::with_caller(Caller::new(peer))
  }

  pub fn with_caller(caller: Caller) -> Self {
    Self { caller }
  }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Attached {
  room_id: i64,
  message_id: i64,
  since: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Copied<'a> {
  agent_name: &'a str,
  from_agent_name: &'a str,
}

impl Gate for HttpGate {
  fn translate<'a>(
    &'a self,
    language: &'a str,
    originals: &'a [String],
  ) -> BoxFuture<'a, Answer<Vec<Reading>>> {
    Box::pin(async move {
      let asked = Translating {
        language,
        originals,
      };
      let answered: Readings = self.caller.post(&["translations"], &asked).await?;

      Ok(answered.readings)
    })
  }

  fn index<'a>(
    &'a self,
    room: i64,
    session: Option<&'a str>,
    agent: Option<&'a str>,
    audience: Audience,
  ) -> BoxFuture<'a, Answer<Option<Vec<IndexGroup>>>> {
    Box::pin(async move {
      let mut query = vec![("room", room.to_string())];

      query.extend(session.map(|session| ("session", session.to_owned())));
      query.extend(agent.map(|agent| ("agent", agent.to_owned())));
      query.push(("audience", audience.as_str().to_owned()));

      let index: Index = self.caller.get(&["reference", "index"], &query).await?;

      Ok(Some(index.groups))
    })
  }

  fn judge<'a>(&'a self, judgement: &'a Judgement) -> BoxFuture<'a, Answer<()>> {
    Box::pin(self.caller.done(Method::POST, &["judgements"], judgement))
  }

  fn attach<'a>(&'a self, room_id: i64, message_id: i64, since: i64) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async move {
      self
        .caller
        .done(
          Method::POST,
          &["judgements", "attached"],
          &Attached {
            room_id,
            message_id,
            since,
          },
        )
        .await
    })
  }

  fn copy_options<'a>(
    &'a self,
    agent_name: &'a str,
    from_agent_name: &'a str,
  ) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async move {
      self
        .caller
        .done(
          Method::POST,
          &["options", "copied"],
          &Copied {
            agent_name,
            from_agent_name,
          },
        )
        .await
    })
  }
}
