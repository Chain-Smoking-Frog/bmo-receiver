//! Servers, keys and events the tests share.

use federation::events::{Body, Kind};
use federation::ids::{EventId, RoomId, ServerName, UserId};
use federation::keys::ServerSecret;
use serde_json::{Value, json};

pub const NOW: i64 = 1_000_000;

pub fn server(name: &str) -> ServerName {
  name.parse().expect("a server name")
}

pub fn secret(seed: u8) -> ServerSecret {
  ServerSecret::from_bytes([seed; 32], [seed.wrapping_add(1); 32])
}

pub fn person(account: i64, on: &str) -> UserId {
  UserId::account(account, server(on)).expect("a user id")
}

pub fn body(kind: Kind, room: Option<RoomId>, sender: UserId, content: Value) -> Body {
  let origin = sender.server().clone();
  let prev = vec![EventId([1; 32])];
  Body {
    room,
    kind,
    sender,
    origin,
    prev,
    auth: Vec::new(),
    depth: 1,
    content,
    origin_ts: NOW,
  }
}

pub fn message(room: RoomId) -> Body {
  body(Kind::Message, Some(room), person(1, "a.example/bmo"), json!({ "text": "hello" }))
}
