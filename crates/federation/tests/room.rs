//! A room built event by event, each signed and countersigned as its servers would.

use std::collections::BTreeMap;

use federation::events::{Body, Event, JoinContent, Kind};
use federation::ids::{EventId, RoomId, UserId};
use federation::keys::ServerSecret;
use federation::permissions::{INVITED, Permission};
use federation::resolve::{Resolution, resolve};
use federation::tokens::{InviteClaims, InviteToken, TokenId};
use serde_json::{Value, json};

use crate::common::{NOW, person, secret, server};

pub fn owner() -> UserId {
  person(1, "a.example")
}
pub fn ann() -> UserId {
  person(2, "b.example")
}
pub fn bob() -> UserId {
  person(3, "c.example")
}
pub fn cat() -> UserId {
  person(4, "d.example")
}
pub fn dan() -> UserId {
  person(5, "e.example")
}

/// The keys of the server a user is on.
pub fn keys_of(user: &UserId) -> ServerSecret {
  secret(user.server().as_str().as_bytes()[0])
}

pub struct Room {
  pub id: RoomId,
  pub events: Vec<Event>,
  pub head: EventId,
  depth: BTreeMap<EventId, u64>,
  /// Added to every sender's clock.
  clock: i64,
}

impl Room {
  pub fn created(clock: i64) -> Self {
    let creator = owner();
    let event = Body {
      room: None,
      kind: Kind::Create,
      origin: creator.server().clone(),
      prev: Vec::new(),
      auth: Vec::new(),
      depth: 0,
      content: json!({ "keys": keys_of(&creator).public() }),
      origin_ts: NOW + clock,
      sender: creator,
    }
    .sign(&keys_of(&owner()))
    .unwrap();
    let head = event.id().unwrap();
    Self {
      id: RoomId(head.0),
      events: vec![event],
      head,
      depth: BTreeMap::from([(head, 0)]),
      clock,
    }
  }

  pub fn body(&self, sender: &UserId, kind: Kind, content: Value, prev: &[EventId]) -> Body {
    Body {
      room: Some(self.id),
      kind,
      sender: sender.clone(),
      origin: sender.server().clone(),
      prev: prev.to_vec(),
      auth: Vec::new(),
      depth: 1 + prev.iter().map(|id| self.depth[id]).max().unwrap(),
      content,
      origin_ts: NOW + self.clock,
    }
  }

  pub fn push(&mut self, event: Event) -> EventId {
    let id = event.id().unwrap();
    self.depth.insert(id, event.body.depth);
    self.events.push(event);
    id
  }

  /// An event after `prev`, signed by its sender's server.
  pub fn after(&mut self, prev: &[EventId], sender: &UserId, kind: Kind, content: Value) -> EventId {
    let event = self.body(sender, kind, content, prev).sign(&keys_of(sender)).unwrap();
    self.push(event)
  }

  /// An event after the head, which it becomes.
  pub fn then(&mut self, sender: &UserId, kind: Kind, content: Value) -> EventId {
    self.head = self.after(&[self.head], sender, kind, content);
    self.head
  }

  pub fn token(&self, issuer: &UserId, number: u8) -> InviteToken {
    let claims = InviteClaims {
      token_id: TokenId([number; 16]),
      room: self.id,
      issuer: issuer.clone(),
      issuer_server: issuer.server().clone(),
      grants: INVITED.into(),
      expires_at: NOW,
    };
    InviteToken::signed(claims, &keys_of(issuer)).unwrap()
  }

  /// A join on `issuer`'s token, countersigned by the issuer's server.
  pub fn join_after(&mut self, prev: &[EventId], user: &UserId, issuer: &UserId, number: u8) -> EventId {
    let content = JoinContent {
      keys: keys_of(user).public(),
      token: Some(self.token(issuer, number)),
      owner: None,
    };
    let content = serde_json::to_value(content).unwrap();
    let mut event = self.body(user, Kind::Join, content, prev).sign(&keys_of(user)).unwrap();
    event.countersign(server(issuer.server().as_str()), &keys_of(issuer)).unwrap();
    self.push(event)
  }

  pub fn join(&mut self, user: &UserId, number: u8) -> EventId {
    self.head = self.join_after(&[self.head], user, &owner(), number);
    self.head
  }

  pub fn say_after(&mut self, prev: &[EventId], sender: &UserId, text: &str) -> EventId {
    self.after(prev, sender, Kind::Message, json!({ "text": text }))
  }

  pub fn say(&mut self, sender: &UserId, text: &str) -> EventId {
    self.head = self.say_after(&[self.head], sender, text);
    self.head
  }

  pub fn resolve(&self) -> Resolution {
    resolve(self.id, &self.events).expect("a room")
  }

  pub fn texts(&self, resolution: &Resolution) -> Vec<String> {
    let mut texts: Vec<String> = resolution
      .order
      .iter()
      .filter(|id| resolution.is_valid(id))
      .map(|id| self.events.iter().find(|event| event.id().unwrap() == *id).unwrap())
      .filter(|event| event.body.kind == Kind::Message)
      .map(|event| event.body.content["text"].as_str().unwrap().to_owned())
      .collect();
    texts.sort();
    texts
  }
}

pub fn user(user: &UserId) -> Value {
  json!({ "user": user })
}

pub fn permissions(user: &UserId, permissions: &[Permission]) -> Value {
  json!({ "user": user, "permissions": permissions })
}

/// The owner, `admins` who may invite, kick and grant, and the others, on one line.
pub fn gathered(admins: &[UserId], members: &[UserId]) -> Room {
  let mut room = Room::created(0);
  gather(&mut room, admins, members);
  room
}

pub fn gather(room: &mut Room, admins: &[UserId], members: &[UserId]) {
  for (number, joining) in admins.iter().chain(members).enumerate() {
    room.join(joining, number as u8 + 1);
  }
  for admin in admins {
    room.then(&owner(), Kind::AppointAdmin, user(admin));
    let held = [Permission::Invite, Permission::Kick, Permission::Redact, Permission::Settings];
    room.then(&owner(), Kind::Grant, permissions(admin, &held));
  }
}

/// Every arrival order of the same events answers the same room. `times` shuffles from a fixed seed, shared
/// among threads since each resolution verifies every signature anew.
pub fn same_in_any_order(room: &Room, times: usize) {
  let whole = room.resolve();
  let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
  let mut events = room.events.clone();
  let orders: Vec<Vec<Event>> = (0..times)
    .map(|_| {
      for last in (1..events.len()).rev() {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        events.swap(last, (seed >> 33) as usize % (last + 1));
      }
      events.clone()
    })
    .collect();
  let threads = std::thread::available_parallelism().map_or(1, usize::from);
  std::thread::scope(|scope| {
    for share in orders.chunks(times.div_ceil(threads)) {
      let whole = &whole;
      scope.spawn(move || {
        for order in share {
          let other = resolve(room.id, order).expect("a room");
          assert_eq!(other.state, whole.state);
          assert_eq!(other.order, whole.order);
          assert!(whole.order.iter().all(|id| other.is_valid(id) == whole.is_valid(id)));
        }
      });
    }
  });
}
