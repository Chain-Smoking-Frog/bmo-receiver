//! The receiver's side of the tool host's call protocol: a request read or refused, the round's variables read from
//! the record, and an answer written as the protocol writes one.

use std::collections::BTreeMap;

use serde_json::json;

use tool_call::{Answer, Asked, Session, differences, read_handed, read_handed_with};

#[test]
fn a_call_is_read_with_its_record_and_another_protocol_or_shape_is_refused() {
  let handed = read_handed(
    json!({
      "protocol": 1,
      "kind": "call",
      "entry": "bmo/say",
      "arguments": { "text": "hello" },
      "session": {
        "line": "chat",
        "capabilities": ["room.tools"],
        "dataRoot": "/data",
        "place": "/data/places/a",
        "runVariables": { "BMO_RUN_CHAT": "-5" },
      },
      "callback": "/run/socket",
    })
    .to_string()
    .as_bytes(),
  )
  .unwrap();

  assert_eq!(
    handed.asked,
    Asked::Call {
      entry: "bmo/say".into(),
      arguments: json!({ "text": "hello" }),
      first_asked_at: None
    }
  );
  assert_eq!(handed.session.data_root.to_str(), Some("/data"));
  assert_eq!(handed.session.place.as_ref().and_then(|place| place.to_str()), Some("/data/places/a"));
  assert_eq!(
    read_handed(
      json!({ "protocol": 1, "kind": "helper", "socket": "/s", "session": {} })
        .to_string()
        .as_bytes()
    )
    .unwrap()
    .asked,
    Asked::Other,
  );
  assert!(
    read_handed(
      json!({ "protocol": 2, "kind": "call", "entry": "x", "session": {} })
        .to_string()
        .as_bytes()
    )
    .unwrap_err()
    .contains("protocol 2")
  );
  assert!(read_handed("not json".as_bytes()).unwrap_err().contains("does not read"));
}

#[test]
fn the_places_run_variables_stand_over_the_records_own_and_a_persons_line_names_none_from_the_place() {
  let place = tempfile::tempdir().unwrap();
  let record = |run: serde_json::Value| {
    std::fs::write(place.path().join("run.json"), run.to_string()).unwrap();

    Session {
      place: Some(place.path().to_path_buf()),
      run_variables: BTreeMap::from([
        ("BMO_RUN_AGENT".to_owned(), "agent-b".to_owned()),
        ("BMO_RUN_CHAT".to_owned(), " 1 ".to_owned()),
      ]),
      ..Session::default()
    }
  };

  assert_eq!(
    record(json!({ "env": { "BMO_RUN_AGENT": "agent-a", "BMO_RUN_CHAT": "-5" } })).line_variables(),
    BTreeMap::from([
      ("BMO_RUN_AGENT".to_owned(), "agent-a".to_owned()),
      ("BMO_RUN_CHAT".to_owned(), "-5".to_owned()),
    ]),
  );
  assert_eq!(
    record(json!({ "person": true, "env": { "BMO_RUN_AGENT": "agent-a" } })).line_variables(),
    BTreeMap::from([
      ("BMO_RUN_AGENT".to_owned(), "agent-b".to_owned()),
      ("BMO_RUN_CHAT".to_owned(), " 1 ".to_owned()),
    ]),
  );
  assert_eq!(Session::default().line_variables(), BTreeMap::new());
}

#[test]
fn an_answer_is_written_as_the_protocol_writes_one() {
  assert_eq!(
    serde_json::to_value(Answer::refusal("no room")).unwrap(),
    json!({ "content": [{ "type": "text", "text": "no room" }], "isError": true })
  );
  assert_eq!(Answer::failure("down").plain(), "ERROR: down");
}

#[test]
fn a_manifest_that_names_no_entry_differs_from_the_executable_nowhere() {
  let dir = tempfile::tempdir().unwrap();

  std::fs::write(dir.path().join("tool.toml"), "tool = { name = \"none\", protocol = 1 }\n").unwrap();
  assert_eq!(differences(dir.path(), &[]), Vec::<String>::new());
}

// The tool host's record names no data root and no place of its own: the call's BMO_DATA_DIR gives the one, the
// record's labels the other (docs/chat-mcp.md, 「How a call runs」).
#[test]
fn a_tool_host_record_takes_its_data_root_from_the_call_and_its_place_from_its_labels() {
  // The call's data root is handed in, not read from this process's environment, which a runner may set.
  let handed = read_handed_with(
    serde_json::json!({
      "protocol": 1,
      "kind": "call",
      "entry": "bmo/say",
      "arguments": { "text": "a line" },
      "session": {
        "holderName": "agent-a",
        "namespaces": ["bmo"],
        "capabilities": ["room.tools"],
        "grants": [],
        "labels": { "line": "chat", "place": "/srv/data/agent-places/agent-a" },
        "expiresAt": null,
        "createdAt": 1
      }
    })
    .to_string()
    .as_bytes(),
    Some("/srv/data".to_owned()),
  )
  .unwrap();
  let session = handed.session;

  assert_eq!(session.data_root, std::path::PathBuf::from("/srv/data"));
  assert_eq!(session.place, Some(std::path::PathBuf::from("/srv/data/agent-places/agent-a")));

  // A record that names its own keeps them.
  let own = tool_call::Session {
    data_root: "/own".into(),
    place: Some("/own/place".into()),
    ..tool_call::Session::default()
  }
  .completed(Some("/srv/data".to_owned()));

  assert_eq!((own.data_root, own.place), ("/own".into(), Some("/own/place".into())));
}
