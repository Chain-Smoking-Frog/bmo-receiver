//! The wait tool's entries (docs/reminders.md, 「The wait tool」): the manifest held to the executable, a wait
//! answered with its note once its moment has come, and a watch answered once its check holds, each run waited on
//! to its end.

use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};
use tempfile::tempdir;

use tool_call::{Answer, differences, read_handed};
use wait_tool::{ENTRIES, WaitInput, answer, call, wait_end};

fn folder() -> &'static Path {
  Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn handed(entry: &str, arguments: Value) -> tool_call::Handed {
  read_handed(
    json!({ "protocol": 1, "kind": "call", "entry": entry, "arguments": arguments, "session": {} })
      .to_string()
      .as_bytes(),
  )
  .unwrap()
}

fn answered(said: Value) -> Answer {
  serde_json::from_value(said).unwrap()
}

#[test]
fn the_manifest_and_the_executable_declare_the_same_entries() {
  assert_eq!(differences(folder(), ENTRIES), Vec::<String>::new());
}

#[test]
fn every_manual_the_manifest_names_stands_beside_it() {
  let manifest: toml::Table = std::fs::read_to_string(folder().join("tool.toml")).unwrap().parse().unwrap();

  for entry in manifest["entry"].as_array().unwrap() {
    let manual = entry["manual"].as_str().unwrap();

    assert!(folder().join(manual).is_file(), "{manual}");
    assert_eq!(entry["unbounded"].as_bool(), Some(true), "{manual}");
    assert_eq!(entry["ends_at_stop"].as_bool(), Some(true), "a wait never holds the tool host's stop");
    assert_eq!(entry["hints"]["idempotent"].as_bool(), Some(true), "the host takes a wait up again");
  }
}

#[test]
fn a_wait_ends_seconds_from_now_or_at_the_moment_it_names_and_is_refused_both_or_neither() {
  let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
  let input = |seconds: Option<u64>, until: Option<&str>| WaitInput {
    seconds,
    until: until.map(str::to_owned),
    check: None,
    every: None,
    note: "n".to_owned(),
  };

  assert_eq!(wait_end(&input(Some(30), None), now), Ok(now + Duration::from_secs(30)));
  assert_eq!(
    wait_end(&input(None, Some("1970-01-01T09:00:10+09:00")), now),
    Ok(SystemTime::UNIX_EPOCH + Duration::from_secs(10)),
  );
  assert_eq!(
    wait_end(&input(Some(1), Some("1970-01-01T00:00:00Z")), now),
    Err("give seconds or until, not both".to_owned())
  );
  assert_eq!(wait_end(&input(None, None), now), Err("give seconds or until".to_owned()));
  assert!(
    wait_end(&input(None, Some("tomorrow at nine")), now)
      .unwrap_err()
      .starts_with("until is not a date")
  );
  assert!(wait_end(&input(Some(u64::MAX), None), now).unwrap_err().contains("past any clock"));
}

#[tokio::test]
async fn a_wait_answers_its_note_once_its_seconds_have_passed() {
  let started = Instant::now();
  let said =
    answered(answer(handed("bmo/wait", json!({ "seconds": 1, "note": "look again" }))).await.unwrap());

  assert!(started.elapsed() >= Duration::from_secs(1));
  assert!(!said.is_error, "{}", said.plain());
  assert!(said.plain().starts_with("look again\nwaited until "), "{}", said.plain());
}

#[tokio::test]
async fn a_wait_taken_up_again_counts_its_seconds_from_when_it_was_first_asked() {
  let request = json!({
    "protocol": 1,
    "kind": "call",
    "entry": "bmo/wait",
    "arguments": { "seconds": 5, "note": "late" },
    "first_asked_at": 1_000_000,
    "session": {},
  });
  let said = answered(answer(read_handed(request.to_string().as_bytes()).unwrap()).await.unwrap());

  assert_eq!(said.plain(), "late\nwaited until 1970-01-01T00:16:45Z");
}

#[tokio::test]
async fn a_moment_already_past_is_answered_at_once_and_a_moment_that_does_not_read_is_refused() {
  let said = call("wait", json!({ "until": "2000-01-01T00:00:00Z", "note": "late" }), None).await;

  assert_eq!(said.plain(), "late\nwaited until 2000-01-01T00:00:00Z");

  let refused = call("wait", json!({ "until": "soon", "note": "n" }), None).await;

  assert!(refused.is_error);
  assert!(refused.plain().starts_with("until is not a date"), "{}", refused.plain());
}

#[tokio::test]
async fn a_watch_answers_once_its_check_exits_zero_with_what_it_wrote() {
  let scratch = tempdir().unwrap();
  let flag = scratch.path().join("flag");
  let check = format!("if [ -e {0} ]; then echo found; exit 0; fi; touch {0}; exit 1", flag.display());
  let said = call("wait", json!({ "check": check, "every": 1, "note": "it is there" }), None).await;

  assert!(!said.is_error, "{}", said.plain());
  assert_eq!(said.plain(), "it is there\nthe check held on run 2; it wrote:\nfound");
}

#[tokio::test]
async fn a_check_run_longer_than_its_every_is_waited_on_to_its_end() {
  let started = Instant::now();
  let said = call("wait", json!({ "check": "sleep 1.2; echo done", "every": 1, "note": "n" }), None).await;

  assert!(started.elapsed() >= Duration::from_millis(1200));
  assert!(!said.is_error, "{}", said.plain());
  assert_eq!(said.plain(), "n\nthe check held on run 1; it wrote:\ndone");
}

#[tokio::test]
async fn a_watch_takes_no_span_to_lapse_in() {
  let refused = call("wait", json!({ "check": "true", "within": 1, "note": "n" }), None).await;

  assert!(refused.is_error);
  assert!(refused.plain().contains("within"), "{}", refused.plain());
}

#[tokio::test]
async fn a_watch_with_no_check_and_an_unknown_entry_are_refused() {
  let refused = call("wait", json!({ "check": "  ", "note": "n" }), None).await;

  assert!(refused.is_error);
  assert_eq!(refused.plain(), "check names no command");

  let unknown = answered(answer(handed("bmo/remind", json!({}))).await.unwrap());

  assert!(unknown.is_error);
  assert_eq!(unknown.plain(), "ERROR: this executable holds no entry bmo/remind");
}

#[tokio::test]
async fn a_wait_given_a_check_and_a_moment_is_refused() {
  let refused = call("wait", json!({ "check": "true", "seconds": 1, "note": "n" }), None).await;

  assert!(refused.is_error);
  assert_eq!(refused.plain(), "give check or seconds or until, not both");
}
