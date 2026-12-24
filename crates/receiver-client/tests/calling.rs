//! The room a tool call is told apart by: the run its place names, and the run's own variables only where the
//! record has no place or the place holds no run.

use std::collections::BTreeMap;

use receiver_client::calling_room;
use serde_json::{Map, Value, json};

// The room asked of a place holding `run` as its `run.json`, the call's own variables naming another room.
fn room_of(run: Option<&str>) -> Option<i64> {
  let place = tempfile::tempdir().expect("a place");

  if let Some(run) = run {
    std::fs::write(place.path().join("run.json"), run).expect("a run");
  }

  let mut labels = Map::new();

  labels.insert("place".to_owned(), json!(place.path()));

  calling_room(&own(), &labels)
}

fn own() -> BTreeMap<String, String> {
  BTreeMap::from([("BMO_RUN_CHAT".to_owned(), "-5".to_owned())])
}

#[test]
fn the_run_a_place_names_tells_the_room() {
  let run = json!({ "person": false, "env": { "BMO_RUN_CHAT": "-910" } }).to_string();

  assert_eq!(room_of(Some(&run)), Some(-910));
}

#[test]
fn a_place_s_run_that_names_no_room_is_never_filled_from_the_call_s_variables() {
  let typed: Value = json!({ "person": true, "env": { "BMO_RUN_CHAT": "-910" } });

  assert_eq!(room_of(Some(&typed.to_string())), None, "a line a person typed");
  assert_eq!(room_of(Some("{")), None, "a broken run");
  assert_eq!(room_of(Some(r#"{"person": false, "env": {}}"#)), None, "a run with no room");
}

#[test]
fn a_record_with_no_run_to_read_tells_the_room_of_its_variables() {
  assert_eq!(room_of(None), Some(-5), "a place holding no run");
  assert_eq!(calling_room(&own(), &Map::new()), Some(-5), "a record with no place");
}
