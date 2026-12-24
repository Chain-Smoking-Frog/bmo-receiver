//! The rest's gate as the agency holds it (docs/receiver.md, 「Where it stands」): the receiver closes a room's
//! round while the deployment rests, and takes it only where the agent's one road answers through it. A rest
//! lifted past its end is reported here for the restart's clock. A usage limit that silenced the deployment, as
//! the agency publishes it, is told in its fixed line in every administrator's private room and in every other
//! room the rest silences (docs/voiced-notices.md, 「Rest and a run's fall」), once for the window spent and again
//! as it opens; an outage is told to the administrators alone. The rest itself, when a login begins it and the
//! logins it is read against, are the agency's: the receiver reads them across its port. Nothing here opens a
//! session, starts a send or queues a row: what is spent is the model a round would need.

use std::collections::BTreeMap;

use futures_util::future::BoxFuture;
use receiver_codes::FixedLine;
use receiver_ports::agency::{Event, Rest, RestKind};
use serde::{Deserialize, Serialize};

use crate::accounts::{Concerned, concerned_rooms};
use crate::chat::restart::notice_enabled;
use crate::hearing::Hearer;
use crate::listings::Asked;
use crate::receiver::wake::agents;
use crate::receiver::{Inbound, NotReceived, NotSaid, Receiver, listening, rows};
use crate::roads::{archived, providers};
use crate::room_record::setting::{ROOM, RoomSetting};
use crate::store::{Fault, settings};

// The setting the moment the rest first held a word back stands under, in epoch milliseconds, kept until the rest
// lifts and its backlog is served (docs/messages.md, 「Backlog」).
const HELD_SINCE: &str = "rest_held_since";

// The setting the standing silence is named by, in the store so a restart cannot lose it (docs/store.md,
// 「The settings」).
const SILENCE: &str = "rest_silence";

/// The mark a room's own telling of one silence stands under, kept in the store as well, so a room told is told
/// no second time however often the pass runs and whatever restarts between (docs/store.md, 「The settings」). A
/// room's removal takes its mark, by this declaration beside the mark.
pub static TOLD: RoomSetting = RoomSetting {
  prefix: "rest_silence_told:",
  parts: &[ROOM],
  why: "the rest's lines in the rooms",
};

crate::room_setting!(TOLD);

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
}

/// The record `HELD_ROOM` keeps, as JSON.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldRoom {
  pub stage: Stage,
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
/// left unanswered; an agent's lines alone record nothing, and a record that stands is left as it is.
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

  if messages.iter().all(|message| agents.contains(&message.message_id)) {
    return;
  }

  let held = serde_json::json!(HeldRoom { stage: Stage::Held }).to_string();

  if let Err(why) = settings::held_or_set(db, &HELD_ROOM.key(chat_id, &[agent]), &held).await {
    eprintln!("chat {chat_id}: that the rest kept {agent} from answering was not kept: {why}");
  }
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

/// The fixed line a rest begins with: a limit's names when it ends, an outage's says the provider stopped answering.
pub fn rest_line(kind: RestKind, until: Option<i64>) -> FixedLine {
  match kind {
    RestKind::Limit => FixedLine::RestBegins { until },
    RestKind::Outage => FixedLine::ProviderDown,
  }
}

/// The line the administrators hear as an outage silences the deployment, in each of their private rooms; none
/// where a room's rest switch is off.
pub async fn tell_rest(receiver: &Receiver, line: &FixedLine) -> Result<(), NotSaid> {
  let owner = Concerned::Administrator;
  let mut failed = None;

  for room in concerned_rooms(receiver, owner, "the rest's beginning").await {
    if let Err(why) = say_under_switch(receiver, room, line).await {
      failed = Some(why);
    }
  }

  failed.map_or(Ok(()), Err)
}

/// A fixed line said in one room under that room's own rest switch, rendered in the rooms' language where the web
/// unit stands: whether it was said, false where the switch is off there.
async fn say_under_switch(receiver: &Receiver, chat_id: i64, line: &FixedLine) -> Result<bool, NotSaid> {
  if !notice_enabled(receiver.db(), chat_id, NOTICE).await {
    return Ok(false);
  }

  receiver.speech().say_line(chat_id, line).await.map(|_| true)
}

/// What the rest's pass left owed: the administrators' private rooms that heard the limit and are to hear its
/// lifting in their agent's voice, the one round each the lifting costs (docs/voiced-notices.md, 「Rest and a run's
/// fall」).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Told {
  pub voiced_lifting: Vec<i64>,
}

// The name one spent window is marked by: the silence's kind and the moment first read for it, so an `until` that
// moves while the silence stands tells nobody again.
fn silence_named(until: Option<i64>) -> String {
  match until {
    Some(until) => format!("limit:{until}"),
    None => "limit:none".to_owned(),
  }
}

// A room's own mark of the silence it was told, built through its declaration.
fn mark_of(chat_id: i64) -> String {
  TOLD.key(chat_id, &[])
}

/// Whether the rest's lines are kept from a room: the infrastructure room, which hears nothing of the agent's own
/// state, an archived room, a read-only room, and any room the receiver does not listen to but an administrator's
/// private one. It is asked as a window is told spent and again as its lifting is, since a room can change between.
async fn kept_from(receiver: &Receiver, administrators: &[i64], chat_id: i64) -> Result<bool, Fault> {
  let db = receiver.db();

  Ok(
    Some(chat_id) == receiver.deployment().infra_room
      || archived::archived(db, chat_id).await?.is_some()
      || providers::read_only(db, receiver.roads(), chat_id).await?
      || !(administrators.contains(&chat_id) || listening::listens(db, chat_id).await?),
  )
}

/// Every room the rest's line is still owed in for the silence named, in the order they are told: each
/// administrator's private room first, then every other room the receiver listens to, each where a road holds it
/// and its answering agent is one the rest silences. A room whose mark holds the silence already is passed over
/// before anything else of it is read, and one whose roads or whose agent's road cannot be read waits for the next
/// pass.
async fn rooms_owed(receiver: &Receiver, silence: &str) -> Result<Vec<i64>, NotReceived> {
  let db = receiver.db();
  let administrators = concerned_rooms(receiver, Concerned::Administrator, "the rest's line").await;
  let mut standing = administrators.clone();

  for chat_id in listening::listened(db).await? {
    if !standing.contains(&chat_id) {
      standing.push(chat_id);
    }
  }

  let mut owed = vec![];
  // The road of each answering agent is asked once, however many rooms it answers.
  let mut silenced: BTreeMap<String, bool> = BTreeMap::new();

  for chat_id in standing {
    if settings::get(db, &mark_of(chat_id)).await?.as_deref() == Some(silence)
      || kept_from(receiver, &administrators, chat_id).await?
    {
      continue;
    }

    match receiver.roads().unasked(chat_id).await {
      Ok(Some(_)) => {}
      Ok(None) => continue,
      Err(why) => {
        eprintln!(
          "bmo-receiver: the roads of {chat_id} were not read, so the rest's line waits there: {why}"
        );
        continue;
      }
    }

    let agent = agents::voice_of(receiver, chat_id, Asked::Notice).await?;

    if !silenced.contains_key(&agent) {
      let answers = road_answers(receiver, &agent).await.unwrap_or_else(|why| {
        eprintln!(
          "bmo-receiver: the road of {agent} was not read, so the rest's line waits in its rooms: {why}"
        );

        true
      });

      silenced.insert(agent.clone(), !answers);
    }

    if silenced[&agent] {
      owed.push(chat_id);
    }
  }

  Ok(owed)
}

/// The rest's lines in the rooms, both ways, off the deployment's rest as the agency answers it: the line a spent
/// window is told in where a limit's silence stands and a room's mark does not hold it yet, and the lifting where
/// the deployment rests no longer. A silence that stands for an outage leaves every mark as it is, so a limit that
/// turned into an outage is lifted only once the deployment answers again. Nothing here opens a session, starts a
/// send or queues a row.
pub async fn tell_rooms(receiver: &Receiver) -> Result<Told, NotReceived> {
  let _telling = receiver.rest_telling().lock().await;
  let standing = rest(receiver).await?;

  match (standing.resting, standing.kind) {
    (true, Some(RestKind::Limit)) => {
      tell_spent(receiver, standing.until).await?;

      Ok(Told::default())
    }
    (false, _) => tell_opened(receiver).await,
    _ => Ok(Told::default()),
  }
}

/// The spent side alone, for a limit's `rest.changed`: the line in every room not yet told where the agency answers
/// that a limit's silence stands, and nothing else. The lifting is left to the rest's pass, which queues the
/// administrators' voiced notice it owes, so an event that comes as the rest already lifts takes no mark away.
pub async fn tell_spent_rooms(receiver: &Receiver) -> Result<(), NotReceived> {
  let _telling = receiver.rest_telling().lock().await;
  let standing = rest(receiver).await?;

  if standing.resting && standing.kind == Some(RestKind::Limit) {
    tell_spent(receiver, standing.until).await?;
  }

  Ok(())
}

// The line each room not yet told hears as the window stands spent, its mark written as the line is said: a room
// whose switch is off is told nothing and marked nothing, and a line that could not be said is marked nothing, so
// the next pass says it.
async fn tell_spent(receiver: &Receiver, until: Option<i64>) -> Result<(), NotReceived> {
  let db = receiver.db();
  let silence = match settings::get(db, SILENCE).await? {
    Some(silence) => silence,
    None => {
      let silence = silence_named(until);

      settings::set(db, SILENCE, &silence).await?;
      println!("the deployment rests for a usage limit ({silence}): the rooms it silences are told");

      silence
    }
  };

  for chat_id in rooms_owed(receiver, &silence).await? {
    match say_under_switch(receiver, chat_id, &FixedLine::RestBegins { until }).await {
      Ok(true) => settings::set(db, &mark_of(chat_id), &silence).await?,
      Ok(false) => {}
      Err(why) => eprintln!("bmo-receiver: the rest's line was not said in {chat_id}: {why}"),
    }
  }

  Ok(())
}

// The lifting in every room that was told, each mark forgotten with it: an administrator's private room hears it
// in the agent's voice instead, which the caller queues, and every other room hears the fixed line. A room the
// rest's lines are kept from by now hears neither and loses its mark all the same; one that could not be read keeps
// its mark for the next pass.
async fn tell_opened(receiver: &Receiver) -> Result<Told, NotReceived> {
  let db = receiver.db();
  let marked = settings::named(db, TOLD.prefix).await?;

  settings::forget(db, SILENCE).await?;

  if marked.is_empty() {
    return Ok(Told::default());
  }

  let administrators = concerned_rooms(receiver, Concerned::Administrator, "the rest's lifting").await;
  let mut owed = Told::default();

  for chat_id in marked.iter().filter_map(|(named, _)| named.parse::<i64>().ok()) {
    let kept_from = match kept_from(receiver, &administrators, chat_id).await {
      Ok(kept_from) => kept_from,
      Err(why) => {
        eprintln!("bmo-receiver: {chat_id} was not read, so the lifting waits there: {why}");
        continue;
      }
    };

    if let Err(why) = settings::forget(db, &mark_of(chat_id)).await {
      eprintln!("bmo-receiver: the mark of {chat_id} was not forgotten, so the lifting waits there: {why}");
      continue;
    }

    if kept_from {
      continue;
    }

    if administrators.contains(&chat_id) {
      if notice_enabled(db, chat_id, NOTICE).await {
        owed.voiced_lifting.push(chat_id);
      }
    } else if let Err(why) = say_under_switch(receiver, chat_id, &FixedLine::RestEnds).await {
      eprintln!("bmo-receiver: the lifting's line was not said in {chat_id}: {why}");
    }
  }

  println!("the usage limit lifted: the rooms told of it are told so");

  Ok(owed)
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

/// The deployment's rests as the service hears them on the agency's stream: a limit's silence told in its fixed
/// line in every room the rest silences, an outage's in the administrators' private rooms, so the line goes out
/// as the silence begins rather than at the rest's next pass.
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
        // The rooms are told off the agency's own answer and the marks, the same road the rest's pass takes, so
        // an event heard twice and a restart mid-telling each tell nobody again.
        RestKind::Limit => {
          if let Err(why) = tell_spent_rooms(&self.receiver).await {
            eprintln!("bmo-receiver: the rest's lines were not said in the rooms: {why}");
          }
        }
        RestKind::Outage => {
          if let Err(why) = tell_rest(&self.receiver, &rest_line(silenced.kind, silenced.until)).await {
            eprintln!("bmo-receiver: the outage notice failed for the administrators' rooms: {why}");
          }
        }
      }
    })
  }
}
