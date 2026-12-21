//! Succession as this server drives it: where a room's owner has been silent for the room's wait, this server's
//! voters claim, and once the succession has stood its period one of them closes it.

use std::collections::BTreeMap;

use ::federation::events::{Event, Kind};
use ::federation::ids::{RoomId, UserId};
use ::federation::resolve::{Resolution, resolve};
use serde_json::json;

use super::intake::{self, NotTaken};
use super::{Federation, store};
use crate::receiver::Receiver;

/// One pass at `now` over every room.
pub async fn tick(receiver: &Receiver, now: i64) {
  let Some(federation) = receiver.federation() else { return };
  let rooms = match store::rooms(receiver.db()).await {
    Ok(rooms) => rooms,
    Err(why) => return eprintln!("bmo-receiver: federation: {}", why.detail),
  };
  for room in rooms {
    if let Err(why) = room_tick(receiver, federation, room, now).await {
      eprintln!("bmo-receiver: federation: room {room}: its succession was not looked at: {why}");
    }
  }
}

// When the succession opened: the claim that made a majority of the voters.
fn opened(events: &BTreeMap<::federation::ids::EventId, &Event>, known: &Resolution) -> Option<i64> {
  let mut claims: BTreeMap<&UserId, i64> = BTreeMap::new();
  for id in &known.order {
    let claim = events
      .get(id)
      .filter(|event| event.body.kind == Kind::SuccessionClaim && known.is_valid(id));
    if let Some(event) = claim
      && known.state.succession.claims.contains(&event.body.sender)
    {
      claims.entry(&event.body.sender).or_insert(event.body.origin_ts);
    }
  }
  let mut claimed: Vec<i64> = claims.into_values().collect();
  claimed.sort_unstable();

  claimed.get(known.state.voters().len() / 2).copied()
}

async fn room_tick(
  receiver: &Receiver,
  federation: &Federation,
  room: RoomId,
  now: i64,
) -> Result<(), NotTaken> {
  let all = store::events(receiver.db(), room).await?;
  let known = resolve(room, &all)?;
  let mine: Vec<UserId> = known
    .state
    .voters()
    .into_iter()
    .filter(|voter| *voter.server() == federation.name)
    .cloned()
    .collect();
  if mine.is_empty() {
    return Ok(());
  }
  let mut events = BTreeMap::new();
  for event in &all {
    events.insert(event.id()?, event);
  }
  let settings = &known.state.settings;
  let past = |since: i64, secs: u64| {
    now.saturating_sub(since) >= i64::try_from(secs).unwrap_or(i64::MAX).saturating_mul(1000)
  };
  // The owner was last heard from in its own newest event, or when the room last changed hands.
  let heard = known
    .order
    .iter()
    .filter(|id| known.is_valid(id))
    .filter_map(|id| events.get(id))
    .filter(|event| event.body.sender == known.state.owner || event.body.kind == Kind::SuccessionClose)
    .map(|event| event.body.origin_ts)
    .max();
  let Some(heard) = heard else { return Ok(()) };

  if past(heard, settings.succession_wait_secs) {
    for voter in mine.iter().filter(|voter| !known.state.succession.claims.contains(voter)) {
      emit(receiver, federation, room, voter.clone(), Kind::SuccessionClaim).await?;
    }
  }
  if known.state.succession.open
    && opened(&events, &known).is_some_and(|since| past(since, settings.succession_period_secs))
    && let Some(voter) = mine.first()
  {
    emit(receiver, federation, room, voter.clone(), Kind::SuccessionClose).await?;
  }

  Ok(())
}

// Written where the room permits it: a close with nobody to name is not.
async fn emit(
  receiver: &Receiver,
  federation: &Federation,
  room: RoomId,
  sender: UserId,
  kind: Kind,
) -> Result<(), NotTaken> {
  match intake::emit(receiver.db(), federation, room, sender, kind, json!({})).await {
    Ok(_) | Err(NotTaken::Denied) => Ok(()),
    Err(why) => Err(why),
  }
}
