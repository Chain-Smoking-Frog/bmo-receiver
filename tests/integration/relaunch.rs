//! The deployment briefing (`docs/wake.md`, 「Quiet instructions」): a round of the owner's private chat that finds
//! deployments gone live since the agent last briefed the owner writes one quiet row for that chat, naming them and
//! asking the agent to brief him on them, read from stand-in deployment records. A deployment of any unit, the agency's
//! among them, is briefed and never told as the session's relaunch.

use std::path::Path;
use std::time::Duration;

use serde_json::json;
use tempfile::tempdir;

use bmo_receiver::chat::around::Around;
use bmo_receiver::chat::conversation::Hooks;
use bmo_receiver::chat::relaunch::{Briefings, deployments, instruction};
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::now_ms;
use bmo_receiver::roads::own_program;
use bmo_receiver::store::settings;

use crate::integration::common::Scratch;
use crate::integration::common::units::{
  ADDRESS, AGENT, OWNER, OWNERS_ACCOUNT, deployment, registration, unrun,
};

const ROOM: i64 = 7;

// A room where the agent keeps a program of its own.
const APART: i64 = 8;

// A unit's deploy root with its record.
fn deployed(roots: &Path, folder: &str, record: serde_json::Value) {
  let root = roots.join(folder);

  std::fs::create_dir_all(&root).unwrap();
  std::fs::write(root.join("deployed.json"), record.to_string()).unwrap();
}

// An RFC 3339 time, as the testbed writes a record's moment.
fn written(at: i64) -> String {
  chrono::DateTime::from_timestamp_millis(at).unwrap().to_rfc3339()
}

// A moment as the instruction names it.
fn named(at: i64) -> String {
  chrono::DateTime::from_timestamp_millis(at)
    .unwrap()
    .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

// The briefing rows a chat holds: each its text, how it rides and until when (`-` where it rides for good), and
// the name of its kind.
async fn rows(scratch: &Scratch, chat_id: i64) -> Vec<String> {
  scratch
    .texts(&format!(
      r#"SELECT "text" || ' | ' || "rides"::text || ' ' || COALESCE("ride_until"::text, '-') || ' ' || split_part("kind", ':', 1) FROM "instructions" WHERE "chat_id" = {chat_id} AND "sort" = 'briefing' AND "let_go" IS NULL ORDER BY "id""#
    ))
    .await
}

#[tokio::test]
async fn a_round_is_told_of_the_deployments_since_the_owner_was_last_briefed() {
  let scratch = Scratch::new().await;
  let data = tempdir().unwrap();
  let roots = tempdir().unwrap();
  let standing = unrun(scratch.db(), DataRoot::new(data.path()), vec![], deployment());
  let receiver = standing.receiver.clone();
  let now = now_ms();

  deployed(
    roots.path(),
    "bmo-approval",
    json!({ "commit": "a".repeat(40), "subject": "subject a", "message": "message a", "version": "1.2.0", "at": written(now - 60_000) }),
  );
  deployed(
    roots.path(),
    "bmo-attendance",
    json!({ "commit": "0123456789abcdef", "subject": "subject b", "version": "0.3.0", "at": now - 30_000 }),
  );
  deployed(
    roots.path(),
    "bmo-schedule",
    json!({ "commit": "c".repeat(40), "subject": "long gone", "at": written(now - 7_200_000) }),
  );
  deployed(roots.path(), "ms-teams", json!({ "subject": "no deploy root", "at": now }));
  std::fs::create_dir_all(roots.path().join("bmo-kakaotalk")).unwrap();

  // The first round of a session never briefed names the deployments within the fresh while, oldest first, the
  // record's own version, and its message before its subject.
  let around = Around::new(receiver.clone()).reading_deploys(Some(roots.path().to_path_buf()));

  around.riders(AGENT, OWNER).await;

  assert_eq!(
    rows(&scratch, OWNER).await,
    [format!(
      "approval 1.2.0 live {}: message a (aaaaaaaaaaaa); attendance 0.3.0 live {}: subject b (0123456789ab) | 1 - deployments-briefed",
      named(now - 60_000),
      named(now - 30_000),
    )],
  );
  // It rides for good and not for a while: `rides` names a rider either way, so the empty `ride_until` is what
  // tells the two apart (docs/bmo-window.md, 「Rows that ride」).
  assert!(
    rows(&scratch, OWNER).await.iter().all(|row| row.contains("| 1 - ")),
    "the briefing rides for good: {:?}",
    rows(&scratch, OWNER).await
  );
  // A later round, with nothing deployed since, writes nothing.
  around.riders(AGENT, OWNER).await;
  assert_eq!(rows(&scratch, OWNER).await.len(), 1);

  // The agency deployed since the briefing is briefed like any unit, and never as a relaunch: only that deployment
  // is named, with its commit standing in for a version the record names none, after the row already written.
  tokio::time::sleep(Duration::from_millis(20)).await;
  let agency_at = now_ms() - 5;
  deployed(
    roots.path(),
    "bmo-agency",
    json!({ "commit": "d".repeat(40), "subject": "agency subject", "at": agency_at }),
  );
  tokio::time::sleep(Duration::from_millis(20)).await;
  around.riders(AGENT, OWNER).await;
  assert_eq!(
    rows(&scratch, OWNER).await[1..],
    [format!(
      "agency dddddddddddd live {}: agency subject (dddddddddddd) | 1 - deployments-briefed",
      named(agency_at),
    )],
  );

  assert!(
    rows(&scratch, OWNER)
      .await
      .iter()
      .all(|row| !row.contains("relaunch") && !row.contains("reopen"))
  );

  // Another unit deployed since is briefed as well, the briefing following any deployment rather than one unit's.
  tokio::time::sleep(Duration::from_millis(20)).await;
  let unit_at = now_ms() - 5;
  deployed(
    roots.path(),
    "bmo-attendance",
    json!({ "commit": "e".repeat(40), "subject": "subject b again", "version": "0.4.0", "at": unit_at }),
  );
  tokio::time::sleep(Duration::from_millis(20)).await;
  around.riders(AGENT, OWNER).await;
  assert!(rows(&scratch, OWNER).await[2].contains("attendance 0.4.0 live"));

  // The next process's first round, with nothing deployed since, writes nothing more.
  Briefings::new(Some(roots.path().to_path_buf())).note(&receiver, AGENT, OWNER).await;
  assert_eq!(rows(&scratch, OWNER).await.len(), 3);

  // Named no deploy roots, nothing is read or written.
  Around::new(receiver.clone()).riders(AGENT, 8).await;
  assert_eq!(
    scratch
      .texts(r#"SELECT "key" FROM "settings" WHERE "key" LIKE '%briefed_at%' ORDER BY "key""#)
      .await,
    [format!("{AGENT}_briefed_at")],
  );
}

#[test]
fn a_record_missing_its_commit_or_message_is_named_by_what_it_holds() {
  let roots = tempdir().unwrap();

  deployed(
    roots.path(),
    "bmo-approval",
    json!({ "subject": "no commit", "version": "1.0.0", "at": 1_700_000_000_000i64 }),
  );
  deployed(
    roots.path(),
    "bmo-attendance",
    json!({ "version": "2.0.0", "at": 1_700_000_001_000i64 }),
  );

  let text = instruction(&deployments(roots.path(), None));

  assert_eq!(
    text,
    "approval 1.0.0 live 2023-11-14T22:13:20Z: no commit; attendance 2.0.0 live 2023-11-14T22:13:21Z"
  );
}

#[tokio::test]
async fn the_briefing_goes_to_every_administrators_private_room() {
  let scratch = Scratch::new().await;
  let data = tempdir().unwrap();
  let roots = tempdir().unwrap();
  let standing = unrun(scratch.db(), DataRoot::new(data.path()), vec![], deployment());
  let receiver = standing.receiver.clone();

  deployed(
    roots.path(),
    "bmo-approval",
    json!({ "commit": "a".repeat(40), "subject": "subject a", "at": now_ms() - 60_000 }),
  );
  Around::new(receiver.clone())
    .reading_deploys(Some(roots.path().to_path_buf()))
    .riders(AGENT, OWNER)
    .await;

  assert_eq!(rows(&scratch, OWNER).await.len(), 1, "the briefing stands in the owner's private room");
}

#[tokio::test]
async fn the_briefing_goes_to_every_administrators_private_room_as_found_and_not_to_the_services_one_to_one()
 {
  const PRIVATE: i64 = -11;

  let scratch = Scratch::new().await;
  let data = tempdir().unwrap();
  let roots = tempdir().unwrap();
  let standing = unrun(scratch.db(), DataRoot::new(data.path()), vec![], deployment());
  let receiver = standing.receiver.clone();

  crate::integration::common::kept_private_to(&receiver, PRIVATE, OWNERS_ACCOUNT).await;

  deployed(
    roots.path(),
    "bmo-approval",
    json!({ "commit": "a".repeat(40), "subject": "subject a", "at": now_ms() - 60_000 }),
  );
  Around::new(receiver.clone())
    .reading_deploys(Some(roots.path().to_path_buf()))
    .riders(AGENT, PRIVATE)
    .await;

  assert_eq!(
    rows(&scratch, PRIVATE).await.len(),
    1,
    "the briefing stands in the owner's private room"
  );
  assert!(
    rows(&scratch, OWNER).await.is_empty(),
    "the chat service's one-to-one hears nothing of it"
  );
}

#[tokio::test]
async fn only_an_agent_that_answers_the_owners_room_writes_his_briefing() {
  let scratch = Scratch::new().await;
  let data = tempdir().unwrap();
  let roots = tempdir().unwrap();
  let standing = unrun(scratch.db(), DataRoot::new(data.path()), vec![], deployment());
  let receiver = standing.receiver.clone();
  let around = Around::new(receiver.clone()).reading_deploys(Some(roots.path().to_path_buf()));

  deployed(
    roots.path(),
    "bmo-approval",
    json!({ "commit": "a".repeat(40), "subject": "subject a", "at": now_ms() - 60_000 }),
  );

  // A person's own supervisor, answering a room of theirs and not the owner's, writes nothing and keeps no moment.
  around.riders("agent-b", ROOM).await;
  assert!(
    rows(&scratch, OWNER).await.is_empty(),
    "no briefing for an agent the owner's room never hands to"
  );
  assert!(
    scratch
      .texts(r#"SELECT "key" FROM "settings" WHERE "key" LIKE 'agent-b_briefed_at%'"#)
      .await
      .is_empty(),
    "its moment stays unset"
  );

  // The agent that answers the owner's room briefs him as before.
  around.riders(AGENT, OWNER).await;
  assert_eq!(rows(&scratch, OWNER).await.len(), 1);
}

// One session for every room or one for each, and a room, the private one among them, keeping a program of the
// agent's own: the deployment is briefed once, by the private room's round.
#[tokio::test]
async fn a_deployment_is_briefed_once_whatever_sessions_the_agent_answers_on() {
  for scope in [None, Some("agent")] {
    for private_apart in [false, true] {
      let scratch = Scratch::new().await;
      let data = tempdir().unwrap();
      let roots = tempdir().unwrap();
      let standing = unrun(scratch.db(), DataRoot::new(data.path()), vec![], deployment());
      let receiver = standing.receiver.clone();
      let mut agent = registration(AGENT, "Agent A", vec![ADDRESS], None);

      if let Some(scope) = scope {
        agent.row.insert("sessionScope".to_owned(), json!(scope));
      }

      standing.agency.registering(vec![agent]);
      own_program::set_supervisor(receiver.db(), APART, AGENT, true, 1).await.unwrap();

      if private_apart {
        own_program::set_supervisor(receiver.db(), OWNER, AGENT, true, 1).await.unwrap();
      }

      let at = now_ms() - 60_000;

      deployed(
        roots.path(),
        "bmo-approval",
        json!({ "commit": "a".repeat(40), "subject": "subject a", "at": at }),
      );

      let around = Around::new(receiver.clone()).reading_deploys(Some(roots.path().to_path_buf()));
      let case = format!("scope {scope:?}, private room apart: {private_apart}");

      for room in [ROOM, APART] {
        around.riders(AGENT, room).await;
      }

      assert!(rows(&scratch, OWNER).await.is_empty(), "{case}");

      for room in [OWNER, ROOM, APART, OWNER] {
        around.riders(AGENT, room).await;
      }

      assert_eq!(
        rows(&scratch, OWNER).await,
        [format!("{} | 1 - deployments-briefed", instruction(&deployments(roots.path(), None)))],
        "{case}"
      );
      assert!(rows(&scratch, ROOM).await.is_empty(), "{case}");
      assert!(rows(&scratch, APART).await.is_empty(), "{case}");
      assert_eq!(
        settings::get(receiver.db(), &format!("{AGENT}_briefed_at")).await.unwrap(),
        Some(at.to_string()),
        "the moment is the deployment's, so one recorded while the round read is not passed over: {case}"
      );
    }
  }
}

// No riders are handed here, so the first row still waits when the second deployment is briefed.
#[tokio::test]
async fn a_deployment_no_round_has_told_stays_beside_the_next_one() {
  let scratch = Scratch::new().await;
  let data = tempdir().unwrap();
  let roots = tempdir().unwrap();
  let standing = unrun(scratch.db(), DataRoot::new(data.path()), vec![], deployment());
  let receiver = standing.receiver.clone();
  let briefings = Briefings::new(Some(roots.path().to_path_buf()));

  // Another room's round comes first and sets the moment the later deployments are read against.
  briefings.note(&receiver, AGENT, ROOM).await;

  for unit in ["approval", "attendance"] {
    tokio::time::sleep(Duration::from_millis(5)).await;
    deployed(roots.path(), &format!("bmo-{unit}"), json!({ "version": "1.0.0", "at": now_ms() }));
    briefings.note(&receiver, AGENT, OWNER).await;
  }

  let held = rows(&scratch, OWNER).await;

  assert_eq!(held.len(), 2, "{held:?}");
  assert!(held[0].contains("approval 1.0.0") && !held[0].contains("attendance"), "{held:?}");
  assert!(held[1].contains("attendance 1.0.0") && !held[1].contains("approval"), "{held:?}");
}
