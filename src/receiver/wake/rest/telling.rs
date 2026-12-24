//! The rest's lines in the rooms (docs/voiced-notices.md, 「Rest and a run's fall」), told by one task that wakes as
//! something is noted and on the rest policy's clock. A usage limit is told by each agent it silences, in its own
//! name: in every administrator's private room it answers, and in each room where it left a person's words
//! unanswered. The lifting is told where the limit was, once the deployment has answered for the policy's while, so
//! a limit that lifts and falls again is one limit to the rooms. What was told stands in the store before it is
//! said, so neither a restart nor a send that broke says a line twice.

use std::collections::BTreeMap;
use std::time::Duration;

use futures_util::future::join_all;
use receiver_codes::FixedLine;
use receiver_policy::chat_health::CHAT_HEALTH;
use receiver_policy::rest::REST;
use receiver_ports::agency::RestKind;

use super::{HELD_ROOM, HeldRoom, LIMIT, Limit, NOTICE, Stage, ahead, rest, road_answers};
use crate::chat::notices::{Voiced, queue_notice_as};
use crate::chat::reply::say_line_as;
use crate::chat::restart::{kick, notice_enabled};
use crate::listings::Asked;
use crate::receiver::wake::{agents, wakes_nobody};
use crate::receiver::{NotReceived, Receiver};
use crate::roads::archived;
use crate::roads::providers::{self, Outcome};
use crate::store::{Fault, settings};

// The setting the moment the deployment was first read answering again stands under, in epoch milliseconds, while a
// lifting is still to be told (docs/store.md, 「The settings」).
const OPEN_SINCE: &str = "rest_open_since";

/// The telling for as long as the process stands: one pass at a time, as something is noted and on the rest
/// policy's clock.
pub fn keep(receiver: Receiver) {
  tokio::spawn(async move {
    loop {
      if let Err(why) = pass(&receiver, crate::now_ms()).await {
        eprintln!("bmo-receiver: the rest's lines in the rooms: {why}");
      }

      tokio::select! {
        () = receiver.rest_telling().notified() => {}
        () = tokio::time::sleep(Duration::from_secs(REST.lift_check_seconds)) => {}
      }
    }
  });
}

/// One pass at `now`, in epoch milliseconds: the limit told where it is still owed while the deployment rests for
/// one, the lifting once it has answered for long enough. The agency answers `limit` for a refused login too, so a
/// rest is told as a limit only while a limit it published stands.
pub async fn pass(receiver: &Receiver, now: i64) -> Result<(), NotReceived> {
  let db = receiver.db();
  // Read before the agency is asked, so what is noted meanwhile is never taken for part of a rest that is over.
  let limit = settings::get(db, LIMIT).await?;
  let records = records(receiver).await?;
  let standing = rest(receiver).await?;

  if !standing.resting {
    return opened(receiver, now, limit, records).await;
  }

  settings::forget(db, OPEN_SINCE).await?;

  let published = limit.as_deref().and_then(Limit::read).filter(|limit| limit.stands(now));

  match published {
    Some(limit) if standing.kind == Some(RestKind::Limit) => {
      // The published end is that of the last login that closed, the agency's answer the earliest reopening.
      let until = standing.until.filter(|until| ahead(*until, now)).or(limit.until);

      begun(receiver, now, &FixedLine::RestBegins { until }, records).await
    }
    _ => Ok(()),
  }
}

/// One agent in one room, and what the store keeps of the two.
#[derive(Clone)]
struct Told {
  chat_id: i64,
  agent: String,
  record: HeldRoom,
  // The record as the store held it; none where it held none.
  stored: Option<String>,
}

impl Told {
  fn key(&self) -> String {
    HELD_ROOM.key(self.chat_id, &[&self.agent])
  }

  async fn keep(&self, receiver: &Receiver, record: &HeldRoom) -> Result<(), Fault> {
    settings::set(receiver.db(), &self.key(), &record.kept()).await
  }

  async fn forget(&self, receiver: &Receiver) -> Result<(), Fault> {
    settings::forget(receiver.db(), &self.key()).await
  }

  // Whether the rest's line is kept from the room: an administrator's private room where it is locked or only
  // read, and any other where nothing wakes an agent or which is the infrastructure room.
  async fn kept_from(&self, receiver: &Receiver) -> Result<bool, NotReceived> {
    let (db, chat_id) = (receiver.db(), self.chat_id);

    if self.record.voiced {
      return Ok(
        archived::archived(db, chat_id).await?.is_some()
          || providers::read_only(db, receiver.roads(), chat_id).await?,
      );
    }

    Ok(
      Some(chat_id) == receiver.deployment().infra_room || wakes_nobody(receiver, chat_id).await?.is_some(),
    )
  }

  // Whether the agent still answers in the room: one the room designates, or one a person called into it by name
  // and the agency still registers and binds to no other room, whose account has not left.
  async fn answers(&self, receiver: &Receiver) -> Result<bool, NotReceived> {
    let stands = if self.record.called {
      agents::registered(receiver, &self.agent)
        .await?
        .is_some_and(|agent| agent.may_stand_in(self.chat_id))
    } else {
      designated(receiver, self.chat_id).await?.contains(&self.agent)
    };

    Ok(stands && agents::account_stands(receiver, &self.agent).await)
  }

  // The record after a send that certainly did not go: tried once more after a wait that doubles each time.
  fn failed(&self, stage: Stage, now: i64) -> HeldRoom {
    HeldRoom {
      stage,
      tries: self.record.tries + 1,
      next_at: Some(now + (REST.say_again_seconds << self.record.tries) * 1_000),
      ..self.record.clone()
    }
  }

  fn due(&self, now: i64) -> bool {
    self.record.tries < REST.say_tries && self.record.next_at.is_none_or(|next| next <= now)
  }

  // The line said as the agent and what it came to. The send goes on in a task of its own past the policy's wait, so
  // a service that never answers holds no later line; what it comes to then is not known here, and may be that it went.
  async fn say(&self, receiver: &Receiver, line: &FixedLine, what: &'static str) -> Outcome {
    let (told, line, speaking) = (self.clone(), line.clone(), receiver.clone());
    let saying = tokio::spawn(async move {
      match say_line_as(&speaking, &told.agent, told.chat_id, &line).await {
        Ok(_) => Outcome::Taken,
        Err(why) => {
          let outcome = why.outcome();

          told.unsaid(what, why);
          outcome
        }
      }
    });

    match tokio::time::timeout(receiver.say_rest_within(), saying).await {
      Ok(Ok(outcome)) => outcome,
      Ok(Err(why)) => {
        self.unsaid(what, format!("its send broke off: {why}"));
        Outcome::Unsure
      }
      Err(_) => {
        self.unsaid(what, "its send is not answered yet, so it counts as told");
        Outcome::Unsure
      }
    }
  }

  fn unsaid(&self, what: &str, why: impl std::fmt::Display) {
    eprintln!("chat {}: {what} of {}: {why}", self.chat_id, self.agent);
  }
}

// The agents that answer a room, by name; an error where whose private room it is decides and cannot be read, so no
// record goes for a read that failed.
pub(super) async fn designated(receiver: &Receiver, chat_id: i64) -> Result<Vec<String>, NotReceived> {
  let room = receiver.roads().room_facts(chat_id).await?;
  let (agents, _) = agents::room_designated_if_read(receiver, chat_id, room, Asked::Send).await?;

  Ok(agents.into_iter().map(|agent| agent.name).collect())
}

async fn records(receiver: &Receiver) -> Result<Vec<Told>, Fault> {
  let mut records = vec![];

  for (named, stored) in settings::named(receiver.db(), HELD_ROOM.prefix).await? {
    let read = named
      .split_once(':')
      .and_then(|(room, agent)| Some((room.parse::<i64>().ok()?, agent.to_owned())))
      .zip(serde_json::from_str::<HeldRoom>(&stored).ok());
    let Some(((chat_id, agent), record)) = read else {
      eprintln!("bmo-receiver: the record of a room the rest held, {named}, does not read");
      continue;
    };

    records.push(Told {
      chat_id,
      agent,
      record,
      stored: Some(stored),
    });
  }

  Ok(records)
}

// The limit told by every agent it silences, each room on its own so none waits for another's send. Where the
// administrators cannot be read nobody is told this time, since how a room hears the lifting depends on whether it
// is one of theirs.
async fn begun(
  receiver: &Receiver,
  now: i64,
  line: &FixedLine,
  records: Vec<Told>,
) -> Result<(), NotReceived> {
  let administrators = receiver.read_administrators_private_rooms().await?;
  let mut told: BTreeMap<(i64, String), Told> =
    records.into_iter().map(|told| ((told.chat_id, told.agent.clone()), told)).collect();

  for chat_id in &administrators {
    let agents = match designated(receiver, *chat_id).await {
      Ok(agents) => agents,
      Err(why) => {
        eprintln!("chat {chat_id}: who answers it was not read, so the limit's line waits there: {why}");
        continue;
      }
    };

    for agent in agents {
      told.entry((*chat_id, agent.clone())).or_insert_with(|| Told {
        chat_id: *chat_id,
        agent,
        record: HeldRoom::held(false),
        stored: None,
      });
    }
  }

  let telling = told.into_values().map(|mut told| {
    if told.record.stage == Stage::Held {
      told.record.voiced = administrators.contains(&told.chat_id);
    }

    async move {
      if let Err(why) = tell_begun(receiver, now, line, &told).await {
        told.unsaid("the limit's line", why);
      }
    }
  });

  join_all(telling).await;

  Ok(())
}

async fn tell_begun(
  receiver: &Receiver,
  now: i64,
  line: &FixedLine,
  told: &Told,
) -> Result<(), NotReceived> {
  let begun = HeldRoom {
    stage: Stage::Begun,
    tries: 0,
    next_at: None,
    ..told.record.clone()
  };

  match told.record.stage {
    Stage::Begun => return Ok(()),
    // The lifting never arrived, so the room still holds that the limit stands.
    Stage::Ending => return Ok(told.keep(receiver, &begun).await?),
    Stage::Held => {}
  }

  if !told.due(now)
    || told.kept_from(receiver).await?
    || !notice_enabled(receiver.db(), told.chat_id, NOTICE).await
  {
    return Ok(());
  }

  if !told.answers(receiver).await? {
    return Ok(told.forget(receiver).await?);
  }

  if road_answers(receiver, &told.agent).await? {
    return Ok(());
  }

  told.keep(receiver, &begun).await?;

  let owed = match told.say(receiver, line, "the limit's line").await {
    Outcome::Taken | Outcome::Unsure => return Ok(()),
    // A refused line is not tried again under this limit.
    Outcome::Refused => HeldRoom {
      tries: REST.say_tries,
      ..told.record.clone()
    },
    Outcome::Again => told.failed(Stage::Held, now),
  };

  Ok(told.keep(receiver, &owed).await?)
}

// The deployment answers. What was held and never told is over at once; a room that was told hears the lifting once
// the deployment has answered for the policy's while.
async fn opened(
  receiver: &Receiver,
  now: i64,
  limit: Option<String>,
  records: Vec<Told>,
) -> Result<(), NotReceived> {
  let db = receiver.db();

  if let Some(limit) = limit {
    settings::forget_as(db, LIMIT, &limit).await?;
  }

  let (held, told): (Vec<Told>, Vec<Told>) =
    records.into_iter().partition(|told| told.record.stage == Stage::Held);

  for held in held {
    if let Some(stored) = &held.stored {
      settings::forget_as(db, &held.key(), stored).await?;
    }
  }

  if told.is_empty() {
    return Ok(settings::forget(db, OPEN_SINCE).await?);
  }

  let since: i64 = settings::held_or_set(db, OPEN_SINCE, &now.to_string())
    .await?
    .parse()
    .map_err(|why| Fault::new(format!("since when the deployment answers does not read: {why}")))?;

  if now - since < REST.lifted_after_seconds * 1_000 {
    return Ok(());
  }

  join_all(told.iter().map(|told| async move {
    if let Err(why) = tell_lifted(receiver, now, told).await {
      told.unsaid("the lifting", why);
    }
  }))
  .await;

  Ok(())
}

async fn tell_lifted(receiver: &Receiver, now: i64, told: &Told) -> Result<(), NotReceived> {
  if !told.due(now) {
    return Ok(());
  }

  if told.kept_from(receiver).await? || !notice_enabled(receiver.db(), told.chat_id, NOTICE).await {
    return Ok(told.forget(receiver).await?);
  }

  // The instruction pass lets go of a voiced notice whose agent answers the room no more, so there only an agent that
  // is gone altogether is looked for.
  let stands = match told.record.voiced {
    true => agents::registered(receiver, &told.agent).await?.is_some(),
    false => told.answers(receiver).await?,
  };

  if !stands {
    return Ok(told.forget(receiver).await?);
  }

  if !road_answers(receiver, &told.agent).await? {
    return Ok(());
  }

  if told.record.voiced {
    return voice_lifted(receiver, told).await;
  }

  told.forget(receiver).await?;

  let outcome = told.say(receiver, &FixedLine::RestEnds, "the lifting").await;
  let ending = told.failed(Stage::Ending, now);

  if outcome == Outcome::Again && ending.tries < REST.say_tries {
    told.keep(receiver, &ending).await?;
  }

  Ok(())
}

// An administrator's private room hears the lifting in the agent's own voice: a model answers again by then, and
// that round carries on the work the rest held. The record goes once the row stands, so a row not written is
// written at the next pass.
async fn voice_lifted(receiver: &Receiver, told: &Told) -> Result<(), NotReceived> {
  let said = &CHAT_HEALTH.rest_lifted;
  let notice = Voiced {
    fact: said.fact.clone(),
    // A row replaces a waiting one of its kind in the room, whichever agent's it is.
    kind: Some(format!("{}:{}", said.kind, told.agent)),
    events: vec![],
    rides: false,
  };

  queue_notice_as(receiver, &told.agent, told.chat_id, &notice).await?;
  told.forget(receiver).await?;
  kick(receiver);

  Ok(())
}
