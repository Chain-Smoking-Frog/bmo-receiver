//! The commands on the binary's own (docs/boundary-api.md, 「Configuration」): what `--help` lists, every flat
//! name read as the command it names, and the route table the `routes` command prints — the same names the
//! router answers, each once.

use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

use axum::http::{HeaderMap, StatusCode};
use axum::{Json, Router};
use bmo_receiver::routes::served;
use serde_json::json;

use crate::tool_env::configuration;

// The commands the binary declares, as its subcommands' names come to.
const COMMANDS: [&str; 24] = [
  "serve",
  "routes",
  "deliver-waiting",
  "tool-env",
  "keyed",
  "health",
  "nouns",
  "private-rooms",
  "quiet",
  "owner-room",
  "import",
  "room",
  "talk",
  "photo",
  "react",
  "pin",
  "sticker",
  "draw",
  "handoff",
  "avatar",
  "notice-switch",
  "default-answerer",
  "message",
  "federation",
];

// What the help lists: the commands, and the built-in `help` beside them.
const LISTED: [&str; 25] = [
  "serve",
  "routes",
  "deliver-waiting",
  "tool-env",
  "keyed",
  "health",
  "nouns",
  "private-rooms",
  "quiet",
  "owner-room",
  "import",
  "room",
  "talk",
  "photo",
  "react",
  "pin",
  "sticker",
  "draw",
  "handoff",
  "avatar",
  "notice-switch",
  "default-answerer",
  "message",
  "federation",
  "help",
];

// The nouns `bmo` dispatches to this command, each on the operations machine.
const NOUNS: [&str; 22] = [
  "room say\thome",
  "room registration\thome",
  "room add\thome",
  "room fill-files\thome",
  "room mend-lines\thome",
  "room list\thome",
  "room show\thome",
  "room set\thome",
  "room remove\thome",
  "room member\thome",
  "room answerer\thome",
  "avatar\thome",
  "notice-switch\thome",
  "default-answerer\thome",
  "message\thome",
  "talk\thome",
  "photo\thome",
  "react\thome",
  "pin\thome",
  "sticker\thome",
  "draw\thome",
  "handoff\thome",
];

// The binary run with `words`, from wherever the test stands.
fn run(words: &[&str]) -> Output {
  Command::new(env!("CARGO_BIN_EXE_bmo-receiver")).args(words).output().unwrap()
}

fn said(output: &Output) -> String {
  let out = String::from_utf8_lossy(&output.stdout).into_owned();
  let err = String::from_utf8_lossy(&output.stderr).into_owned();

  out + err.as_str()
}

// The command names the help lists, in the order it lists them.
fn listed(help: &Output) -> Vec<String> {
  said(help)
    .lines()
    .skip_while(|line| !line.trim_start().starts_with("Commands:"))
    .skip(1)
    .take_while(|line| line.starts_with("  "))
    .map(|line| line.split_whitespace().next().unwrap_or_default().to_owned())
    .collect::<Vec<String>>()
}

#[test]
fn the_help_lists_every_command_and_none_of_two_words() {
  let help = run(&["--help"]);
  let words = said(&help);

  assert!(help.status.success(), "the help was refused: {words}");
  let names = listed(&help);
  let wanted = LISTED.into_iter().map(|name| name.to_owned()).collect::<Vec<String>>();

  assert_eq!(names, wanted, "the help lists {names:?} instead of {wanted:?}");
  assert!(
    names.iter().all(|name| !name.contains(' ')),
    "a command of two words is listed: {names:?}"
  );
}

#[test]
fn every_flat_name_reads_as_its_command() {
  for command in COMMANDS {
    let asked = run(&[command, "--help"]);
    let words = said(&asked);

    assert!(asked.status.success(), "{command} is not a command: {words}");
    assert!(words.contains(command), "{command} reads as another command: {words}");
  }

  let unknown = run(&["no-such-command"]);
  let words = said(&unknown);

  assert_eq!(unknown.status.code(), Some(2), "an unknown command is taken: {words}");
}

#[test]
fn the_nouns_bmo_dispatches_are_declared_one_a_line() {
  let printed = run(&["nouns"]);
  let words = said(&printed);

  assert!(printed.status.success(), "the nouns were refused: {words}");

  let lines: Vec<String> = String::from_utf8_lossy(&printed.stdout).lines().map(str::to_owned).collect();
  let wanted: Vec<String> = NOUNS.iter().map(|noun| (*noun).to_owned()).collect();

  assert_eq!(lines, wanted, "the command declares {lines:?} instead of {wanted:?}");
}

#[test]
fn every_noun_reads_as_the_command_bmo_dispatches() {
  let nouns: [&[&str]; 20] = [
    &["room", "say"],
    &["room", "registration"],
    &["room", "add"],
    &["room", "list"],
    &["room", "show"],
    &["room", "set"],
    &["room", "remove"],
    &["room", "member"],
    &["room", "answerer"],
    &["avatar"],
    &["notice-switch"],
    &["default-answerer"],
    &["message"],
    &["talk"],
    &["photo"],
    &["react"],
    &["pin"],
    &["sticker"],
    &["draw"],
    &["handoff"],
  ];

  for noun in nouns {
    let mut asked = noun.to_vec();

    asked.push("--help");
    let help = run(&asked);
    let words = said(&help);

    assert!(help.status.success(), "{noun:?} is not a command: {words}");
    assert!(words.contains(noun[noun.len() - 1]), "{noun:?} reads as another command: {words}");
  }
}

#[test]
fn the_handoff_help_says_the_session_hands_over_at_its_next_round() {
  let help = run(&["handoff", "--help"]);
  let words = said(&help);

  assert!(help.status.success(), "the help was refused: {words}");
  assert!(
    words
      .contains("hands over at its next round: it writes its handoff note and a fresh session opens on it"),
    "{words}"
  );
  assert!(!words.contains("--room"), "the handover is the agent's, not a room's: {words}");
}

#[test]
fn the_routes_command_prints_the_table_once_each() {
  let printed = run(&["routes"]);
  let words = said(&printed);

  assert!(printed.status.success(), "the routes were refused: {words}");
  let names = String::from_utf8_lossy(&printed.stdout)
    .into_owned()
    .lines()
    .map(|line| line.to_owned())
    .collect::<Vec<String>>();
  let table = served();

  assert_eq!(names, table, "the printed routes are not the table");

  let unique = names.iter().map(|name| name.to_owned()).collect::<std::collections::BTreeSet<String>>();

  assert_eq!(unique.len(), names.len(), "a route is printed twice: {names:?}");
}

#[test]
fn a_configuration_that_does_not_read_ends_the_ask_with_2() {
  // No configuration stands in a test run's own directory, so the service cannot be reached.
  let health = run(&["health"]);
  let words = said(&health);

  assert_eq!(health.status.code(), Some(2), "the health ask ended as it stands: {words}");
  assert!(
    words.contains("the configuration could not be read"),
    "the health ask says otherwise: {words}"
  );
}

#[test]
fn a_negative_room_reads_as_a_noun_steps_room_and_not_as_an_option() {
  let asked = run(&["room", "member", "list", "-9001"]);
  let words = said(&asked);

  assert!(
    words.contains("the configuration could not be read"),
    "the words were not taken: {words}"
  );
}

#[test]
fn a_noun_steps_words_make_its_request() {
  use bmo_receiver::command::{VerbArgs, request, step_of};
  use room_calls::verbs::{Noun, Step};
  use serde_json::json;

  let words = |words: &[&str]| VerbArgs {
    words: words.iter().map(|word| (*word).to_owned()).collect(),
    set: vec![],
    add: vec![],
    remove: vec![],
    filter: vec![],
    confirm: false,
  };

  let mut member = words(&["add", "-9001", "9", "10"]);
  let step = step_of(Noun::RoomMember, &mut member).unwrap();
  let asked = request(Noun::RoomMember, step, member).unwrap();

  assert_eq!(step, Step::Add);
  assert_eq!(asked.room, Some(-9001));
  assert_eq!(asked.key, Some(json!([9, 10])));

  let mut room = words(&["-9001"]);

  room.set = vec!["archived=true".to_owned(), "title=Weekly notes".to_owned()];
  room.add = vec!["rights=let-in".to_owned(), "rights=take-out".to_owned()];
  room.confirm = true;

  let asked = request(Noun::Room, Step::Set, room).unwrap();

  assert_eq!(asked.room, None);
  assert_eq!(asked.key, Some(json!(-9001)));
  assert_eq!(asked.set.get("archived"), Some(&json!(true)));
  assert_eq!(asked.set.get("title"), Some(&json!("Weekly notes")));
  assert_eq!(asked.add.get("rights"), Some(&json!(["let-in", "take-out"])));
  assert_eq!(asked.dry_run, Some(false));

  assert!(step_of(Noun::Message, &mut words(&["read"])).is_err());
}

#[tokio::test]
async fn a_room_verb_goes_under_the_rounds_key_or_the_command_lines_and_once_more_under_the_token() {
  let carried: Arc<Mutex<Vec<String>>> = Arc::default();
  let heard = carried.clone();
  // A receiver that takes its token and refuses every key.
  let answered = move |headers: HeaderMap| {
    let heard = heard.clone();

    async move {
      let bearer = headers.get("authorization").and_then(|value| value.to_str().ok()).unwrap_or_default();
      let bearer = bearer.strip_prefix("Bearer ").unwrap_or_default().to_owned();
      let status = if bearer == "shared-token" { StatusCode::ACCEPTED } else { StatusCode::FORBIDDEN };

      heard.lock().unwrap().push(bearer);

      (status, Json(json!({ "agentName": "agent-a", "sessionReason": "asked" })))
    }
  };
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let listen = listener.local_addr().unwrap().to_string();

  tokio::spawn(async move { axum::serve(listener, Router::new().fallback(answered)).await.unwrap() });

  let folder = tempfile::tempdir().unwrap();
  let data = tempfile::tempdir().unwrap();

  std::fs::create_dir_all(data.path().join("env/identity")).unwrap();
  std::fs::write(data.path().join("env/identity/agency.token"), "key-of-the-agency\n").unwrap();
  std::fs::write(data.path().join("env/identity/cli.token"), "key-of-the-command-line\n").unwrap();

  let config = configuration(folder.path(), data.path(), &listen, "shared-token");

  for (round, key) in [(Some("agent-a"), "key-of-the-agency"), (None, "key-of-the-command-line")] {
    let mut verb = tokio::process::Command::new(env!("CARGO_BIN_EXE_bmo-receiver"));

    verb
      .arg("--config")
      .arg(&config)
      .args(["handoff", "agent-a", "--reason", "start afresh"]);
    verb.env_remove("BMO_AGENT_PLACE").env_remove("BMO_RUN_AGENT");

    if let Some(agent) = round {
      verb.env("BMO_RUN_AGENT", agent);
    }

    let output = verb.output().await.unwrap();

    assert!(output.status.success(), "{}", said(&output));
    assert_eq!(
      std::mem::take(&mut *carried.lock().unwrap()),
      [key, "shared-token"],
      "in the round of {round:?}"
    );
  }
}
