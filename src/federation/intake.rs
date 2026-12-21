//! How an event comes to be kept: one another server sends, one this server writes, and a join it takes in.

use std::collections::{BTreeMap, BTreeSet};

use ::federation::events::{Body, Event, Kind};
use ::federation::ids::{EventId, RoomId, ServerName, UserId};
use ::federation::keys::{KeyRotation, PublicKey, ServerSecret};
use ::federation::resolve::{Resolution, resolve};
use ::federation::tokens::{self, InviteToken};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::keys::KeyFolder;
use super::{Federation, incoming, outgoing, store};
use sea_orm::DatabaseConnection;

use crate::now_ms;
use crate::receiver::Receiver;
use crate::store::Fault;

/// The most events one request or answer between servers carries.
pub const BATCH: usize = 100;
// The most bytes one event may be written in.
const EVENT_BYTES: usize = 64 * 1024;
// The most answers asked of a server for the events before the ones it sent.
const ROUNDS: usize = 100;
// The most events a new one names before it.
const HEADS: usize = 20;

#[derive(Debug, thiserror::Error)]
pub enum NotTaken {
  #[error(transparent)]
  Store(#[from] Fault),
  #[error("this server holds no such room")]
  NoRoom,
  #[error("the room's rules refuse it: {0}")]
  Refused(::federation::Error),
  #[error("the room does not permit it")]
  Denied,
}

impl From<::federation::Error> for NotTaken {
  fn from(why: ::federation::Error) -> Self {
    Self::Refused(why)
  }
}

/// What came of keeping events: those newly kept, and the room as it now stands.
pub struct Taken {
  pub kept: Vec<EventId>,
  pub room: Resolution,
}

/// The answer to a request for what a server lacks.
#[derive(Deserialize, Serialize)]
pub struct Events {
  pub events: Vec<Event>,
  #[serde(default)]
  pub more: bool,
}

/// Where a new event follows: the newest events no other follows yet, and the depth after them.
fn place(events: &[Event], room: &Resolution) -> Result<(Vec<EventId>, u64), NotTaken> {
  let followed: BTreeSet<EventId> =
    events.iter().flat_map(|event| event.body.prev.iter().copied()).collect();
  let mut heads: Vec<EventId> = room
    .order
    .iter()
    .rev()
    .filter(|id| !followed.contains(id))
    .copied()
    .take(HEADS)
    .collect();
  heads.sort();
  let depth = events
    .iter()
    .filter(|event| event.id().is_ok_and(|id| heads.contains(&id)))
    .map(|event| event.body.depth + 1)
    .max()
    .ok_or(NotTaken::NoRoom)?;

  Ok((heads, depth))
}

fn ids(events: &[Event]) -> Result<BTreeSet<EventId>, NotTaken> {
  Ok(events.iter().map(Event::id).collect::<Result<_, _>>()?)
}

/// The first [`BATCH`] events of a room, in its order, that are not among or before those in `have`.
pub fn page(events: &[Event], room: &Resolution, have: Vec<EventId>) -> Events {
  let mut copies: BTreeMap<EventId, Vec<&Event>> = BTreeMap::new();
  for event in events {
    if let Ok(id) = event.id() {
      copies.entry(id).or_default().push(event);
    }
  }
  let mut had = BTreeSet::new();
  let mut next = have;
  while let Some(id) = next.pop() {
    if let Some(found) = copies.get(&id)
      && had.insert(id)
    {
      next.extend(&found[0].body.prev);
    }
  }
  let mut lacked = room.order.iter().filter(|id| room.is_authentic(id) && !had.contains(id));
  let events = lacked
    .by_ref()
    .take(BATCH)
    .flat_map(|id| copies.get(id).into_iter().flatten().map(|event| (*event).clone()))
    .collect();

  Events {
    events,
    more: lacked.next().is_some(),
  }
}

fn federation(receiver: &Receiver) -> Result<&Federation, NotTaken> {
  receiver.federation().map(|federation| &**federation).ok_or(NotTaken::NoRoom)
}

/// Keeps of `incoming` what is new and truly signed. Where one follows events this server lacks, `from` is asked
/// for them first. An event that does not count now is kept too, since what counts depends on all of them.
pub async fn take(
  receiver: &Receiver,
  room: RoomId,
  mut incoming: Vec<Event>,
  from: Option<&ServerName>,
) -> Result<Taken, NotTaken> {
  let stored = store::events(receiver.db(), room).await?;
  incoming.retain(|event| {
    event.room_id() == Ok(room)
      && serde_json::to_vec(event).is_ok_and(|bytes| bytes.len() <= EVENT_BYTES)
      && !stored.contains(event)
  });

  if let Some(from) = from {
    fetch_missing(receiver, room, &stored, &mut incoming, from).await?;
  }

  let mut all = stored.clone();
  all.extend(incoming.iter().cloned());
  let resolution = resolve(room, &all)?;
  let mut kept = Vec::new();
  for event in &incoming {
    let id = event.id()?;
    if resolution.is_authentic(&id) {
      store::keep_event(receiver.db(), room, event, now_ms()).await?;
      kept.push(id);
    }
  }

  if !kept.is_empty() {
    // What was kept is shown; a failure there leaves the events standing for the next pass.
    if let Err(why) = incoming::apply(receiver, room).await {
      eprintln!("bmo-receiver: federated room {room}: its events were not shown: {why}");
    }
  }

  Ok(Taken {
    kept,
    room: resolution,
  })
}

fn lacks(stored: &[Event], incoming: &[Event]) -> Result<bool, NotTaken> {
  let mut held = ids(stored)?;
  held.extend(ids(incoming)?);

  Ok(incoming.iter().any(|event| event.body.prev.iter().any(|prev| !held.contains(prev))))
}

// Asks `from` for what is not held until it has no more.
async fn fetch_missing(
  receiver: &Receiver,
  room: RoomId,
  stored: &[Event],
  incoming: &mut Vec<Event>,
  from: &ServerName,
) -> Result<(), NotTaken> {
  if stored.is_empty() || !lacks(stored, incoming)? {
    return Ok(());
  }
  let mut held = stored.to_vec();
  for _ in 0..ROUNDS {
    let answer = missing_of(receiver, room, from, &held).await?;
    let before = held.len();
    for event in answer.events {
      if event.room_id() == Ok(room) && !held.contains(&event) && !incoming.contains(&event) {
        held.push(event);
      }
    }
    if held.len() == before || !answer.more {
      break;
    }
  }
  incoming.extend(held.split_off(stored.len()));

  Ok(())
}

/// The secret that signs as the room knows this server.
pub fn secret_in(federation: &Federation, room: &Resolution) -> Result<ServerSecret, NotTaken> {
  let known = room.state.servers.get(&federation.name).ok_or(NotTaken::Denied)?;

  federation.keys()?.signing_as(&known.signing).ok_or(NotTaken::Denied)
}

/// Asks `server` for the events of a room that `held` lacks. Every id held is named: the newest alone would
/// not do, as the other server may not have them.
pub async fn missing_of(
  receiver: &Receiver,
  room: RoomId,
  server: &ServerName,
  held: &[Event],
) -> Result<Events, NotTaken> {
  let have = ids(held)?;
  let federation = federation(receiver)?;
  let secret = federation.keys()?.current();
  let path = format!("/federation/v1/rooms/{room}/missing");

  federation
    .client
    .ask(server, reqwest::Method::POST, &path, &json!({ "have": have }), &secret)
    .await
    .map_err(|why| NotTaken::Store(Fault::new(why.to_string())))
}

/// Queues an event for every server of `servers` but this one.
pub async fn pass_on(
  db: &DatabaseConnection,
  federation: &Federation,
  room: RoomId,
  event: EventId,
  servers: BTreeSet<ServerName>,
) -> Result<(), NotTaken> {
  for server in servers.iter().filter(|server| **server != federation.name) {
    store::queue(db, server, room, event, now_ms()).await?;
  }

  Ok(())
}

fn servers(room: &Resolution) -> BTreeSet<ServerName> {
  room.state.current_servers().into_iter().cloned().collect()
}

/// Writes an event of this server's `sender` after everything it holds, where the room's rules permit it, and
/// queues it for the servers that were in the room before it or are after.
pub async fn emit(
  db: &DatabaseConnection,
  federation: &Federation,
  room: RoomId,
  sender: UserId,
  kind: Kind,
  content: Value,
) -> Result<EventId, NotTaken> {
  let mut all = store::events(db, room).await?;
  let before = resolve(room, &all)?;
  let (prev, depth) = place(&all, &before)?;
  let secret = secret_in(federation, &before)?;
  let mut event = Body {
    room: Some(room),
    kind,
    origin: federation.name.clone(),
    sender,
    prev,
    auth: Vec::new(),
    depth,
    content,
    origin_ts: now_ms(),
  }
  .sign(&secret)?;
  // A join counts only with a member server's countersignature, and this one is a member.
  if kind == Kind::Join {
    event.countersign(federation.name.clone(), &secret)?;
  }
  let id = event.id()?;
  all.push(event.clone());
  let after = resolve(room, &all)?;
  if !after.is_valid(&id) {
    return Err(NotTaken::Denied);
  }
  store::keep_event(db, room, &event, now_ms()).await?;
  let mut told = servers(&before);
  told.extend(servers(&after));
  pass_on(db, federation, room, id, told).await?;

  Ok(id)
}

/// Where a join on `token` would follow: what the joining server writes its join after. Answered only for a live
/// token of the room.
pub async fn join_place(
  receiver: &Receiver,
  room: RoomId,
  token: &InviteToken,
) -> Result<(Vec<EventId>, u64), NotTaken> {
  let all = store::events(receiver.db(), room).await?;
  if !store::holds(receiver.db(), room).await? {
    return Err(NotTaken::NoRoom);
  }
  let known = resolve(room, &all)?;
  let issuer = known.state.servers.get(&token.claims.issuer_server).ok_or(NotTaken::Denied)?;
  token.verify(&issuer.signing)?;
  token.check_live(now_ms())?;
  if token.claims.room != room {
    return Err(NotTaken::Denied);
  }
  place(&all, &known)
}

/// Takes a join in under the key its server's request was verified with: countersigns it, keeps it where the
/// room then counts it, passes it on and answers the room's first events; the joining server asks for the rest.
pub async fn accept_join(
  receiver: &Receiver,
  room: RoomId,
  mut join: Event,
  origin_key: &PublicKey,
) -> Result<Events, NotTaken> {
  let federation = federation(receiver)?;
  let _one_at_a_time = federation.accepting.lock().await;
  if !store::holds(receiver.db(), room).await? {
    return Err(NotTaken::NoRoom);
  }
  let mut all = store::events(receiver.db(), room).await?;
  let known = resolve(room, &all)?;
  if join.room_id() != Ok(room) || join.body.kind != Kind::Join {
    return Err(NotTaken::Denied);
  }
  let token: Option<InviteToken> = join
    .body
    .content
    .get("token")
    .and_then(|token| serde_json::from_value(token.clone()).ok());
  let issuer = token
    .and_then(|token| known.state.servers.get(&token.claims.issuer_server).copied())
    .ok_or(NotTaken::Denied)?;
  let secret = secret_in(federation, &known)?;
  tokens::accept(&mut join, origin_key, &issuer.signing, now_ms(), federation.name.clone(), &secret)?;
  let id = join.id()?;
  all.push(join.clone());
  let after = resolve(room, &all)?;
  if !after.is_valid(&id) {
    return Err(NotTaken::Denied);
  }
  store::keep_event(receiver.db(), room, &join, now_ms()).await?;
  pass_on(receiver.db(), federation, room, id, servers(&known)).await?;
  welcome(receiver.db(), federation, room, &after).await?;
  let all = store::events(receiver.db(), room).await?;
  let after = resolve(room, &all)?;

  Ok(page(&all, &after, Vec::new()))
}

// A server that just came in is sealed a new key at once, with the earlier ones where the room shows its
// history: nobody may speak for a while, and it is to read what was said.
async fn welcome(
  db: &DatabaseConnection,
  federation: &Federation,
  room: RoomId,
  known: &Resolution,
) -> Result<(), NotTaken> {
  let mine = known.state.members.keys().find(|member| *member.server() == federation.name);
  if let Some(sender) = mine.filter(|_| known.state.needs_epoch()) {
    outgoing::epoch(db, federation, room, known, sender.clone()).await?;
  }

  Ok(())
}

/// New keys for this server, told to every room it is in under the key each room still knows it by; how many.
pub async fn rotate_keys(receiver: &Receiver) -> Result<usize, NotTaken> {
  let federation = federation(receiver)?;
  let keys = KeyFolder::new(&federation.folder)
    .rotate(now_ms())
    .map_err(|why| NotTaken::Store(Fault::new(format!("the federation keys: {why}"))))?;
  let next = keys.current().public();
  let mut told = 0;
  for room in store::rooms(receiver.db()).await? {
    let known = resolve(room, &store::events(receiver.db(), room).await?)?;
    let mine = known.state.members.keys().find(|member| *member.server() == federation.name);
    let (Some(sender), Ok(before)) = (mine.cloned(), secret_in(federation, &known)) else {
      continue;
    };
    let rotation = KeyRotation::signed(&federation.name, &before, next)?;
    let content =
      serde_json::to_value(rotation).map_err(|why| NotTaken::Store(Fault::new(why.to_string())))?;
    emit(receiver.db(), federation, room, sender, Kind::ServerKey, content).await?;
    told += 1;
  }

  Ok(told)
}
