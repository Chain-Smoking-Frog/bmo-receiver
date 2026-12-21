use federation::Error;
use federation::events::{CreateContent, Event, Kind};
use federation::ids::RoomId;
use serde_json::{Value, json};

use crate::common::{body, message, person, secret, server};

fn create() -> Event {
  let content = serde_json::to_value(CreateContent {
    keys: secret(1).public(),
  })
  .unwrap();
  let mut body = body(Kind::Create, None, person(1, "a.example/bmo"), content);
  body.prev = Vec::new();
  body.depth = 0;
  body.sign(&secret(1)).unwrap()
}

#[test]
fn the_room_is_named_by_its_create_events_id() {
  let event = create();
  assert_eq!(event.room_id(), Ok(RoomId(event.id().unwrap().0)));
  let room = event.room_id().unwrap();
  assert_eq!(message(room).sign(&secret(1)).unwrap().room_id(), Ok(room));

  let mut named = create().body;
  named.room = Some(room);
  assert_eq!(named.sign(&secret(1)).unwrap().room_id(), Err(Error::Room));
  let mut roomless = message(room);
  roomless.room = None;
  let roomless = roomless.sign(&secret(1)).unwrap();
  assert_eq!(roomless.verify(&secret(1).public().signing), Err(Error::Room));
}

#[test]
fn an_id_stays_through_writing_and_reading() {
  let event = message(RoomId([3; 32])).sign(&secret(1)).unwrap();
  let written = serde_json::to_string_pretty(&event).unwrap();
  let read: Event = serde_json::from_str(&written).unwrap();
  assert_eq!(read, event);
  assert_eq!(read.id(), event.id());
  assert_eq!(read.verify(&secret(1).public().signing), Ok(()));
}

#[test]
fn any_changed_field_breaks_the_signature() {
  let event = message(RoomId([3; 32])).sign(&secret(1)).unwrap();
  let key = secret(1).public().signing;
  let written = serde_json::to_value(&event).unwrap();
  let changes = [
    ("room", json!(RoomId([4; 32]))),
    ("kind", json!("redact")),
    ("sender", json!("@2:a.example/bmo")),
    ("origin", json!("a.example/bmp")),
    ("prev", json!([])),
    ("auth", written["prev"].clone()),
    ("depth", json!(2)),
    ("content", json!({ "text": "hellp" })),
    ("origin_ts", json!(1)),
  ];
  for (field, value) in changes {
    let mut changed: Value = written.clone();
    changed[field] = value;
    let changed: Event = serde_json::from_value(changed).unwrap();
    assert_ne!(changed.id(), event.id(), "{field}");
    assert_eq!(changed.verify(&key), Err(Error::Signature), "{field}");
  }
  assert_eq!(event.verify(&secret(2).public().signing), Err(Error::Signature));
}

#[test]
fn a_countersignature_leaves_the_id_and_speaks_for_its_server_alone() {
  let mut event = message(RoomId([3; 32])).sign(&secret(1)).unwrap();
  let id = event.id();
  event.countersign(server("b.example"), &secret(2)).unwrap();
  assert_eq!(event.id(), id);
  assert_eq!(event.verify_acceptance(&secret(2).public().signing), Ok(()));
  assert_eq!(event.verify_acceptance(&secret(1).public().signing), Err(Error::Signature));
  event.accepted_by.as_mut().unwrap().server = server("c.example");
  assert_eq!(event.verify_acceptance(&secret(2).public().signing), Err(Error::Signature));
}

#[test]
fn only_words_redactions_and_profiles_move_no_rights() {
  for kind in [Kind::Message, Kind::Redact, Kind::ProfileOffer] {
    assert!(!kind.is_power());
  }
  for kind in [Kind::Create, Kind::Join, Kind::Kick, Kind::ServerKey, Kind::EpochKey] {
    assert!(kind.is_power());
  }
}
