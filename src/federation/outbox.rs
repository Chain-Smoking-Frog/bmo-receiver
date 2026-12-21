//! The events on their way to other servers, and the catching up with a server once it is reached again.

use std::time::Duration;

use ::federation::ids::{RoomId, ServerName};
use ::federation::resolve::resolve;
use serde_json::json;

use super::intake::{self, BATCH, NotTaken};
use super::{store, succession};
use crate::now_ms;
use crate::receiver::Receiver;
use crate::store::Fault;

const FIRST_DELAY_MS: i64 = 1_000;
const LONGEST_DELAY_MS: i64 = 60 * 60 * 1000;
// How often the waiting events are looked at.
const TICK: Duration = Duration::from_secs(2);
// How many of those ticks pass between looks at the rooms' successions.
const SUCCESSION_TICKS: u32 = 30;

/// The wait after a failure that followed a wait of `delay`: twice as long, to an hour.
pub fn next_delay(delay: i64) -> i64 {
  delay.saturating_mul(2).clamp(FIRST_DELAY_MS, LONGEST_DELAY_MS)
}

/// One pass at `now` over the servers whose turn has come.
pub async fn tick(receiver: &Receiver, now: i64) -> Result<(), Fault> {
  for server in store::due(receiver.db(), now).await? {
    send(receiver, &server, now).await?;
  }

  Ok(())
}

async fn send(receiver: &Receiver, server: &ServerName, now: i64) -> Result<(), Fault> {
  let Some(federation) = receiver.federation() else {
    return Ok(());
  };
  let waiting = store::waiting(receiver.db(), server, BATCH as i64).await?;
  let mut events = Vec::new();
  let mut read: Option<(RoomId, Vec<_>)> = None;
  for (room, id) in &waiting {
    if read.as_ref().is_none_or(|(held, _)| held != room) {
      read = Some((*room, store::events(receiver.db(), *room).await?));
    }
    let copies = read.iter().flat_map(|(_, events)| events);
    events.extend(copies.filter(|event| event.id() == Ok(*id)).cloned());
  }

  let secret = federation.keys()?.current();
  let content = json!({ "events": events });
  let delay = store::delay(receiver.db(), server).await?;
  let told = federation
    .client
    .send(server, reqwest::Method::PUT, "/federation/v1/events", Some(&content), &secret)
    .await;

  match told {
    Ok(_) => {
      for (room, id) in waiting {
        store::sent(receiver.db(), server, room, id).await?;
      }
      if delay > 0 {
        store::wait(receiver.db(), server, 0, 0).await?;
        catch_up(receiver, Some(server)).await;
      }
    }
    Err(why) => {
      let delay = next_delay(delay);
      if delay == FIRST_DELAY_MS {
        eprintln!("bmo-receiver: federation: {why}");
      }
      store::wait(receiver.db(), server, delay, now + delay).await?;
    }
  }

  Ok(())
}

/// Asks the other servers of each room for what this one lacks: `only` that server, or every one.
pub async fn catch_up(receiver: &Receiver, only: Option<&ServerName>) {
  let rooms = match store::rooms(receiver.db()).await {
    Ok(rooms) => rooms,
    Err(why) => return eprintln!("bmo-receiver: federation: {}", why.detail),
  };
  for room in rooms {
    if let Err(why) = catch_up_room(receiver, room, only).await {
      eprintln!("bmo-receiver: federation: room {room} was not caught up: {why}");
    }
  }
}

async fn catch_up_room(
  receiver: &Receiver,
  room: RoomId,
  only: Option<&ServerName>,
) -> Result<(), NotTaken> {
  let Some(federation) = receiver.federation() else {
    return Ok(());
  };
  let events = store::events(receiver.db(), room).await?;
  let known = resolve(room, &events)?;
  let others: Vec<ServerName> = known
    .state
    .current_servers()
    .into_iter()
    .filter(|server| **server != federation.name && only.is_none_or(|only| only == *server))
    .cloned()
    .collect();
  for server in others {
    loop {
      let held = store::events(receiver.db(), room).await?;
      // A server that does not answer is left; another may hold the same.
      let Ok(answer) = intake::missing_of(receiver, room, &server, &held).await else {
        break;
      };
      let more = answer.more;
      let taken = intake::take(receiver, room, answer.events, Some(&server)).await?;
      if taken.kept.is_empty() || !more {
        break;
      }
    }
  }

  Ok(())
}

/// Sends what waits, on and on, after catching up with what was missed while the receiver was down.
pub fn keep(receiver: Receiver) {
  tokio::spawn(async move {
    catch_up(&receiver, None).await;
    let mut ticks = tokio::time::interval(TICK);
    let mut passed = 0;
    loop {
      ticks.tick().await;
      passed = (passed + 1) % SUCCESSION_TICKS;
      if passed == 0 {
        succession::tick(&receiver, now_ms()).await;
      }
      if let Err(why) = tick(&receiver, now_ms()).await {
        eprintln!("bmo-receiver: federation: {}", why.detail);
      }
    }
  });
}
