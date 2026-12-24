//! The room a tool call comes from, read off the session record the tool host hands over and never off the call's
//! arguments, so a caller cannot choose it.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::Path;

use serde_json::{Map, Value};

const CHAT_VARIABLE: &str = "BMO_RUN_CHAT";

/// The room the round a call is made in answers, none where it cannot be told. `variables` are the run's own and
/// `labels` the record's: where `labels.place` holds a `run.json`, that run alone is read, and a person's line or a
/// run that cannot be read names no room.
pub fn calling_room(variables: &BTreeMap<String, String>, labels: &Map<String, Value>) -> Option<i64> {
  let own = || variables.get(CHAT_VARIABLE).and_then(|chat| chat.trim().parse().ok());
  let Some(place) = labels.get("place").and_then(Value::as_str).filter(|place| !place.is_empty()) else {
    return own();
  };
  let read = match std::fs::read_to_string(Path::new(place).join("run.json")) {
    Ok(read) => read,
    Err(error) if error.kind() == ErrorKind::NotFound => return own(),
    Err(_) => return None,
  };
  let run: Value = serde_json::from_str(&read).ok()?;

  if run.get("person").and_then(Value::as_bool) == Some(true) {
    return None;
  }

  run.get("env")?.get(CHAT_VARIABLE)?.as_str()?.trim().parse().ok()
}
