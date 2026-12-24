//! The rest's gate as the agency holds it (docs/receiver.md, 「Where it stands」): the receiver closes a room's
//! round while the deployment rests, and takes it only where the agent's one road answers through it. A rest
//! lifted past its end is reported here for the restart's clock. What a rest held is noted here, the rooms where it
//! left a person's words unanswered and the usage limit the agency published, for the telling to say in the rooms
//! (`telling`); an outage is told to the administrators alone, as it is heard. The rest itself, when a login begins
//! it and the logins it is read against, are the agency's: the receiver reads them across its port.

mod telling;

use futures_util::future::BoxFuture;
use receiver_codes::FixedLine;
use receiver_ports::agency::{Event, Rest, RestKind};
use serde::{Deserialize, Serialize};

use crate::accounts::{Concerned, concerned_rooms};
use crate::chat::restart::notice_enabled;
use crate::hearing::Hearer;
use crate::receiver::wake::agents::group_room;
use crate::receiver::{Inbound, NotReceived, NotSaid, Receiver, rows};
use crate::room_record::setting::{ROOM, RoomSetting};
use crate::store::{Fault, settings};

pub use telling::{RestTelling, keep, pass};

// The setting the moment the rest first held a word back stands under, in epoch milliseconds, kept until the rest
// lifts and its backlog is served (docs/messages.md, 「Backlog」).
const HELD_SINCE: &str = "rest_held_since";

// The setting the usage limit the agency last published stands under, as JSON, until the deployment is read
// answering again (docs/store.md, 「The settings」).
const LIMIT: &str = "rest_limit";

/// A usage limit as the agency published it: when it ends, in epoch seconds where that is known, and when it was
/// heard, in epoch milliseconds, so two that end alike stand apart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Limit {
  until: Option<i64>,
  heard_at: i64,
}

impl Limit {
  fn read(stored: &str) -> Option<Self> {
    serde_json::from_str(stored)
      .map_err(|why| eprintln!("bmo-receiver: the usage limit kept does not read: {why}"))
      .ok()
  }

  // Whether it has not ended at `now`, in epoch milliseconds.
  fn stands(&self, now: i64) -> bool {
    self.until.is_none_or(|until| ahead(until, now))
  }
}

// Whether `until`, in epoch seconds, is still to come at `now`, in epoch milliseconds, however large the end is.
fn ahead(until: i64, now: i64) -> bool {
  until.saturating_mul(1_000) > now
}

/// The switch, read in each room a line is said in, that the rest's line and its lifting stand under.
pub const NOTICE: &str = "rest";

/// What the store keeps of one agent the rest kept from answering a person in one room, under the room and the
/// agent (docs/store.md, 「The settings」). A room's removal takes its records, by this declaration beside them.
pub static HELD_ROOM: RoomSetting = RoomSetting {
  prefix: "rest_room:",
  parts: &[ROOM, "agent"],
  why: "the agents the rest kept from answering a room",
};

crate::room_setting!(HELD_ROOM);

/// How far the telling of one held room stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
  /// A person's words went unanswered there, and the room was told nothing yet.
  Held,
  /// The room was told of the limit, or is being told.
  Begun,
  /// The deployment answers again and the room is still to be told so, the send that said it not having arrived.
  Ending,
}

/// The record `HELD_ROOM` keeps, as JSON.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldRoom {
  pub stage: Stage,
  /// Whether the room is an administrator's private one, which hears the lifting in the agent's own voice.
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub voiced: bool,
  /// Whether a person called the agent into the room by name, which the room does not designate.
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub called: bool,
  /// The person's messages it was kept from, by their numbers, where whether it answers the room was not settled as
  /// they were held; none once it is.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub unsettled: Vec<i64>,
  /// How many sends of the line owed surely did not arrive.
  #[serde(default)]
  pub tries: u32,
  /// Before when the line owed is not tried again, in epoch milliseconds.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub next_at: Option<i64>,
}

impl HeldRoom {
  fn held(called: bool) -> Self {
    HeldRoom {
      stage: Stage::Held,
      voiced: false,
      called,
      unsettled: vec![],
      tries: 0,
      next_at: None,
    }
  }

  // The stored record with these messages added, any of which may have called the agent; none where whether it
  // answers the room is settled, or the record holds them all.
  fn unsettled_with(stored: &str, persons: &[i64]) -> Option<Self> {
    let mut record: HeldRoom = serde_json::from_str(stored).ok()?;
    let more: Vec<i64> =
      persons.iter().copied().filter(|number| !record.unsettled.contains(number)).collect();

    if record.unsettled.is_empty() || more.is_empty() {
      return None;
    }

    record.unsettled.extend(more);

    Some(record)
  }

  // The record as the store keeps it.
  fn kept(&self) -> String {
    serde_json::json!(self).to_string()
  }
}

/// Words of one room the rest held back from an agent: the earliest moment one was sent is kept, so the backlog
/// that serves the held words as the rest lifts reaches back to it, and the room is recorded as `note_unanswered`
/// records it.
pub async fn note_held(receiver: &Receiver, agent: &str, chat_id: i64, messages: &[Inbound]) {
  if let Some(earliest) = messages.iter().map(|message| message.sent_at).min() {
    keep_held_since(receiver, earliest).await;
  }

  note_unanswered(receiver, agent, chat_id, messages).await;
}

/// A room recorded as one where the rest kept an agent from answering, where a person's words are among those it
/// left unanswered; an agent's lines alone record nothing. A record that stands takes the words in where whether
/// the agent answers the room is not settled yet, and is left as it is otherwise. A record written wakes the telling.
pub async fn note_unanswered(receiver: &Receiver, agent: &str, chat_id: i64, messages: &[Inbound]) {
  let db = receiver.db();
  let agents = match rows::agent_message_ids(db, chat_id, messages).await {
    Ok(agents) => agents,
    Err(why) => {
      eprintln!(
        "chat {chat_id}: whose words the rest held from {agent} was not read, so none is noted: {why}"
      );
      return;
    }
  };

  let persons: Vec<i64> = messages
    .iter()
    .map(|message| message.message_id)
    .filter(|number| !agents.contains(number))
    .collect();

  if persons.is_empty() {
    return;
  }

  if let Err(why) = record_held(receiver, agent, chat_id, persons).await {
    eprintln!("chat {chat_id}: that the rest kept {agent} from answering was not kept: {why}");
  }
}

async fn record_held(
  receiver: &Receiver,
  agent: &str,
  chat_id: i64,
  persons: Vec<i64>,
) -> Result<(), Fault> {
  let db = receiver.db();
  let key = HELD_ROOM.key(chat_id, &[agent]);

  while let Some(stored) = settings::get(db, &key).await? {
    let Some(more) = HeldRoom::unsettled_with(&stored, &persons) else {
      return Ok(());
    };

    if settings::set_as(db, &key, &stored, &more.kept()).await? {
      receiver.rest_telling().notify_one();

      return Ok(());
    }
  }

  // An agent a group room does not designate was called into it by name. Nobody is called into a one-to-one: one
  // that does not designate the agent was not read as the wake took it. The telling settles that, and a room not read
  // now.
  let unsettled = HeldRoom {
    unsettled: persons,
    ..HeldRoom::held(false)
  };
  let record = match telling::designated(receiver, chat_id).await {
    Ok((_, designated)) if designated.iter().any(|one| one.name == agent) => HeldRoom::held(false),
    Ok((room, _)) if group_room(room) => HeldRoom::held(true),
    Ok(_) => unsettled,
    Err(why) => {
      eprintln!("chat {chat_id}: whether the room designates {agent} was not read: {why}");
      unsettled
    }
  };

  settings::held_or_set(db, &key, &record.kept()).await?;
  receiver.rest_telling().notify_one();

  Ok(())
}

async fn keep_held_since(receiver: &Receiver, sent_at: i64) {
  let db = receiver.db();
  let kept = settings::get(db, HELD_SINCE)
    .await
    .ok()
    .flatten()
    .and_then(|held| held.trim().parse::<i64>().ok());

  if kept.is_some_and(|kept| kept <= sent_at) {
    return;
  }

  if let Err(why) = settings::set(db, HELD_SINCE, &sent_at.to_string()).await {
    eprintln!("bmo-receiver: the moment the rest held a word was not kept: {why}");
  }
}

/// The moment the rest first held a word back, taken as it is read: none where it held none.
pub async fn take_held(receiver: &Receiver) -> Result<Option<i64>, Fault> {
  Ok(
    settings::take(receiver.db(), HELD_SINCE)
      .await?
      .and_then(|held| held.trim().parse().ok()),
  )
}

/// The moment the rest first held a word back, left in place.
pub async fn held_since(receiver: &Receiver) -> Result<Option<i64>, Fault> {
  Ok(
    settings::get(receiver.db(), HELD_SINCE)
      .await?
      .and_then(|held| held.trim().parse().ok()),
  )
}

/// The deployment's rest: whether it stands, until when, and why.
pub async fn rest(receiver: &Receiver) -> Result<Rest, NotReceived> {
  receiver.units.agency.rest().await.map_err(NotReceived::from)
}

/// Whether the deployment rests now.
pub async fn resting(receiver: &Receiver) -> Result<bool, NotReceived> {
  Ok(rest(receiver).await?.resting)
}

/// Whether an agent's one road takes a send now, while the rest closes Claude Code's.
pub async fn road_answers(receiver: &Receiver, agent: &str) -> Result<bool, NotReceived> {
  receiver.units.agency.road_answers(agent).await.map_err(NotReceived::from)
}

/// Why the deployment rested where its rest has just passed: none while it still rests or rested for no reason
/// that ended the silence.
pub async fn clear_passed_rests(receiver: &Receiver) -> Result<Option<RestKind>, NotReceived> {
  receiver
    .units
    .agency
    .passed_rest()
    .await
    .map(|passed| passed.kind)
    .map_err(NotReceived::from)
}

/// The line the administrators hear as an outage silences the deployment, in each of their private rooms; none
/// where a room's rest switch is off.
pub async fn tell_rest(receiver: &Receiver, line: &FixedLine) -> Result<(), NotSaid> {
  let owner = Concerned::Administrator;
  let mut failed = None;

  for room in concerned_rooms(receiver, owner, "the rest's beginning").await {
    if notice_enabled(receiver.db(), room, NOTICE).await
      && let Err(why) = receiver.speech().say_line(room, line).await
    {
      failed = Some(why);
    }
  }

  failed.map_or(Ok(()), Err)
}

/// The kind a rest is published under where it closed the last login that would answer.
pub const RESTING: &str = "rest.changed";

/// A rest that silenced the deployment: why, and until when in epoch seconds where it is known.
#[derive(Debug, Deserialize)]
pub struct Silenced {
  pub kind: RestKind,
  #[serde(default)]
  pub until: Option<i64>,
}

/// The deployment's rests as the service hears them on the agency's stream. The stream hands its next event only
/// once this one is heard, so nothing is said in a room here: a limit still standing is kept for the telling, which
/// is woken, and an outage is told the administrators in a task of its own.
pub struct Rests {
  receiver: Receiver,
}

impl Rests {
  pub fn new(receiver: Receiver) -> Self {
    Rests { receiver }
  }
}

impl Hearer for Rests {
  fn kinds(&self) -> &'static [&'static str] {
    &[RESTING]
  }

  fn hear<'a>(&'a self, event: &'a Event) -> BoxFuture<'a, ()> {
    Box::pin(async move {
      let silenced = match serde_json::from_value::<Silenced>(event.data.clone()) {
        Ok(silenced) => silenced,
        Err(why) => {
          eprintln!("bmo-receiver: a rest that does not read: {why}");
          return;
        }
      };

      match silenced.kind {
        RestKind::Limit => {
          let now = crate::now_ms();
          let limit = Limit {
            until: silenced.until,
            heard_at: now,
          };

          if !limit.stands(now) {
            return;
          }

          match settings::set(self.receiver.db(), LIMIT, &serde_json::json!(limit).to_string()).await {
            Ok(()) => self.receiver.rest_telling().notify_one(),
            Err(why) => eprintln!("bmo-receiver: the usage limit heard was not kept: {why}"),
          }
        }
        RestKind::Outage => {
          let receiver = self.receiver.clone();

          tokio::spawn(async move {
            if let Err(why) = tell_rest(&receiver, &FixedLine::ProviderDown).await {
              eprintln!("bmo-receiver: the outage notice failed for the administrators' rooms: {why}");
            }
          });
        }
      }
    })
  }
}
