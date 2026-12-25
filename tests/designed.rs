//! The relations the receiver's design holds (`relations.toml`, docs/receiver.md, 「Who may call the receiver」): the file
//! reads, every object stands in the receiver's own namespace, every subject is of a kind a declaration may carry, no
//! line stands twice, and every kind of object a route is about is held by a line of the file.

use std::collections::BTreeSet;

use axum::http::Method;
use bmo_receiver::designed::lines;
use bmo_receiver::routes::keys::{CHAT, Kind, kind_of, relation_of};

// The relations the web unit takes.
const RELATIONS: [&str; 6] = ["owner", "editor", "viewer", "member", "admin", "act_for"];

// What a namespace, a kind or an id is written in: lowercase letters, digits, `-` and `_`.
fn named(part: &str) -> bool {
  !part.is_empty()
    && part
      .bytes()
      .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_')
}

// An object `<namespace>/<kind>:<id>`, where the id may be `*`.
fn object_of(text: &str) -> Option<(&str, &str, &str)> {
  let (name, id) = text.split_once(':')?;
  let (namespace, kind) = name.split_once('/')?;

  (named(namespace) && named(kind) && (id == "*" || named(id))).then_some((namespace, kind, id))
}

#[test]
fn every_line_names_an_object_of_the_receivers_own_and_a_subject_a_declaration_may_carry() {
  let lines = lines().expect("the file reads");

  assert!(!lines.is_empty());

  let mut seen = BTreeSet::new();

  for line in &lines {
    let (namespace, _, id) =
      object_of(&line.object).unwrap_or_else(|| panic!("{} is no object", line.object));

    assert_eq!(namespace, "receiver", "{} stands in another unit's namespace", line.object);
    assert!(RELATIONS.contains(&line.relation.as_str()), "{} is no relation", line.relation);
    assert!(!line.why.trim().is_empty(), "{} {} has no why", line.subject, line.object);
    assert!(line.why.is_ascii(), "{}'s why is English: {}", line.subject, line.why);

    if id == "*" {
      assert!(
        ["viewer", "editor", "member", "act_for"].contains(&line.relation.as_str()),
        "{} {} {}: a whole kind takes viewer, editor, member and act_for alone",
        line.subject,
        line.relation,
        line.object
      );
    }

    match line.subject.split_once(':') {
      Some(("service", namespace)) => {
        assert!(namespace == "?" || named(namespace), "{} is no service", line.subject)
      }
      Some(("public", "anyone" | "")) | Some(("user", "*")) | Some(("system", "root")) => {}
      Some((kind, _)) if kind.contains('/') => {
        assert!(object_of(&line.subject).is_some(), "{}", line.subject)
      }
      _ => panic!("{} is no subject a declaration may carry", line.subject),
    }

    assert!(
      seen.insert((line.subject.clone(), line.relation.clone(), line.object.clone())),
      "{} {} {} stands twice",
      line.subject,
      line.relation,
      line.object
    );
  }
}

#[test]
fn every_kind_of_object_a_route_is_about_is_held_by_a_line_and_the_console_holds_what_it_files() {
  let lines = lines().expect("the file reads");
  let held = |object: &str, relation: &str| {
    lines
      .iter()
      .any(|line| line.object == object && (line.relation == relation || line.relation == "editor"))
  };

  for kind in [
    Kind::Health,
    Kind::Room,
    Kind::Person,
    Kind::Send,
    Kind::Instruction,
    Kind::Holder,
    Kind::Event,
    Kind::Hook,
    Kind::Mark,
    Kind::Supervisor,
    Kind::Words,
    Kind::Removal,
    Kind::ProgramRoom,
  ] {
    assert!(held(kind.object(), "viewer"), "no line gives {}", kind.object());
  }

  for line in &lines {
    if line.object.ends_with(":*") && line.relation != "act_for" {
      assert!(
        line.object == "receiver/chat:*"
          || [
            "room",
            "person",
            "send",
            "instruction",
            "holder",
            "event",
            "hook",
            "mark",
            "supervisor",
            "words",
            "removal",
            "program-room",
          ]
          .iter()
          .any(|kind| line.object == format!("receiver/{kind}:*")),
        "{} is the object of no kind a route is about",
        line.object
      );
    }
  }

  assert!(
    lines.iter().any(|line| line.subject == "service:web"
      && line.relation == "act_for"
      && line.object == "receiver/user:*"),
    "the console acts for people"
  );
}

#[test]
fn a_route_is_judged_by_the_kind_its_path_is_about_and_a_read_asks_for_viewer_and_any_other_call_for_editor()
 {
  for (method, path, kind) in [
    ("GET", "/health", Kind::Health),
    ("GET", "/rooms/7/messages", Kind::Room),
    ("PUT", "/rooms/7/title", Kind::Room),
    ("GET", "/accounts/5/private-room", Kind::Room),
    ("GET", "/accounts/5/rooms", Kind::Person),
    ("GET", "/acting-account", Kind::Person),
    ("POST", "/instructions", Kind::Instruction),
    ("POST", "/rooms/7/notices", Kind::Instruction),
    ("PUT", "/room-holders/holder-a", Kind::Holder),
    ("GET", "/events", Kind::Event),
    ("POST", "/hooks/room-title", Kind::Hook),
    ("POST", "/touch/ping", Kind::Hook),
    ("POST", "/rooms/7/read-marks", Kind::Mark),
    ("POST", "/read-mark-counts", Kind::Mark),
    ("POST", "/sends", Kind::Send),
    ("POST", "/handoffs/s1", Kind::Send),
    ("GET", "/supervisors/agent-a/rooms", Kind::Supervisor),
    ("POST", "/rooms/7/words", Kind::Words),
    ("POST", "/rooms/7/word-files", Kind::Words),
    ("PATCH", "/rooms/7/messages/21", Kind::Words),
    ("POST", "/rooms/7/messages/21/forwards", Kind::Words),
    ("POST", "/rooms/7/live-talks", Kind::Words),
    ("DELETE", "/rooms/7/live-talks", Kind::Words),
    ("POST", "/rooms/7/live-parts", Kind::Words),
    ("POST", "/rooms/7/live-sounds", Kind::Words),
    ("PUT", "/rooms/7/live-hearing", Kind::Words),
    ("POST", "/rooms/7/live-rests", Kind::Words),
    ("PUT", "/rooms/7/live-lines/21/sounded", Kind::Words),
    ("PUT", "/rooms/7/live-parts/21/claim", Kind::Send),
    ("POST", "/rooms/7/talk-reports", Kind::Send),
    ("DELETE", "/rooms/7/messages/21", Kind::Room),
    ("GET", "/accounts/5/removal", Kind::Removal),
    ("DELETE", "/accounts/5", Kind::Removal),
    ("DELETE", "/org-units/3", Kind::Removal),
    ("PUT", "/rooms/7/program-room", Kind::ProgramRoom),
    ("GET", "/rooms/7/program-room", Kind::Room),
    ("DELETE", "/rooms/7/program-room", Kind::Room),
    ("GET", "/program-rooms", Kind::Room),
    ("GET", "/rooms/7/speaking", Kind::Room),
  ] {
    let method = Method::from_bytes(method.as_bytes()).unwrap();

    assert_eq!(kind_of(&method, path), kind, "{method} {path}");
  }

  assert_eq!(relation_of(&Method::GET), "viewer");

  for write in [Method::POST, Method::PUT, Method::PATCH, Method::DELETE] {
    assert_eq!(relation_of(&write), "editor", "{write}");
  }
}

#[test]
fn every_call_a_unit_makes_is_held_by_a_line_of_its_own() {
  let lines = lines().expect("the file reads");
  let held = |unit: &str, object: &str, relation: &str| {
    lines.iter().any(|line| {
      line.subject == format!("service:{unit}")
        && line.object == object
        && (line.relation == relation || line.relation == "editor")
    })
  };

  for (unit, method, path) in [
    ("web", Method::GET, "/health"),
    ("?", Method::POST, "/instructions"),
    ("?", Method::GET, "/accounts/7/private-room"),
    ("?", Method::GET, "/acting-account"),
    ("?", Method::GET, "/rooms/7"),
    ("?", Method::GET, "/accounts/7/rooms"),
    ("cli", Method::POST, "/instructions"),
    ("cli", Method::GET, "/rooms/7/registration"),
    ("cli", Method::POST, "/rooms/7/file-fills"),
    ("cli", Method::POST, "/handovers/agent-a"),
    ("?", Method::GET, "/acting-ground"),
    ("gate", Method::GET, "/events"),
    ("gate", Method::GET, "/rooms/7/audience"),
    ("job", Method::GET, "/accounts/7/private-room"),
    ("job", Method::POST, "/instructions"),
    ("job", Method::GET, "/instructions/1"),
    ("job", Method::DELETE, "/instructions/1"),
    ("pocket", Method::POST, "/instructions"),
    ("testbed", Method::POST, "/instructions"),
  ] {
    let object = kind_of(&method, path).object();

    assert!(held(unit, object, relation_of(&method)), "{unit} {method} {path} on {object}");
  }

  // The chat services' routes are judged on an object of their own.
  assert!(held("?", CHAT, relation_of(&Method::GET)), "an attached service reads a chat account");
}

// One line missing stops every attached service that asks for it at once.
#[test]
fn every_right_an_attached_service_may_ask_for_is_open() {
  let lines = lines().expect("the file reads");

  for (relation, object) in [
    ("act_for", "receiver/user:*"),
    ("editor", "receiver/room:*"),
    ("editor", "receiver/instruction:*"),
    ("editor", "receiver/hook:*"),
    ("editor", "receiver/program-room:*"),
    ("editor", "receiver/chat:*"),
    ("viewer", "receiver/room:*"),
    ("viewer", "receiver/person:*"),
    ("viewer", "receiver/chat:*"),
  ] {
    assert!(
      lines
        .iter()
        .any(|line| line.subject == "service:?" && line.relation == relation && line.object == object),
      "{relation} {object} is not open"
    );
  }
}
