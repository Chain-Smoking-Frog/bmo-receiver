//! The going-down line the service says to the owner as it stops (docs/voiced-notices.md, 「Deploy and restart」):
//! the deployment's, where a fresh record says a deployment asked for the stop, the unannounced one otherwise, and
//! nothing where the owner turned restart notices off. It is said as a fixed line, kept in the owner's room under
//! that kind so a screen stands it as a system line; the line is the web unit's to word.

use crate::integration::common::Scratch;
use std::sync::Arc;

use crate::integration::common::units::{
  AGENT, OWNER, StandInChat, deployment, registration, standing, unrun, woken,
};
use bmo_chat_client::ChatSend;
use bmo_receiver::chat::restart::{notice_enabled, queue_back_notice, say_stop, stop_line};
use bmo_receiver::data_root::DataRoot;
use receiver_codes::FixedLine;
use receiver_policy::restart::RESTART;
use serde_json::json;
use tempfile::TempDir;

const NOW: i64 = 1_790_000_000_000;

async fn record(scratch: &Scratch, reason: serde_json::Value) {
  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ('restart_reason', $1)
         ON CONFLICT ("key") DO UPDATE SET "value" = excluded."value""#,
      vec![reason.to_string().into()],
    )
    .await;
}

#[tokio::test]
async fn a_deployments_stop_line_names_its_items_where_a_fresh_record_stands() {
  let scratch = Scratch::new().await;
  let data = TempDir::new().unwrap();
  let receiver = standing(scratch.db(), DataRoot::new(data.path()), vec![]).receiver;

  record(&scratch, json!({ "purpose": "why", "commit": "abc", "items": [1358, 1360], "at": NOW })).await;

  assert_eq!(
    stop_line(&receiver, OWNER, NOW + 5_000).await,
    Some(FixedLine::GoingDownForUpdate {
      items: vec![1358, 1360]
    }),
    "the deployment's line, naming its items"
  );

  record(&scratch, json!({ "purpose": "why", "commit": "abc", "items": [], "at": NOW })).await;

  assert_eq!(
    stop_line(&receiver, OWNER, NOW + 5_000).await,
    Some(FixedLine::GoingDownForUpdate { items: vec![] })
  );
  // The record stands for the start to spend.
  assert_eq!(
    scratch
      .count(r#"SELECT COUNT(*) FROM "settings" WHERE "key" = 'restart_reason'"#, vec![])
      .await,
    1
  );
  assert_eq!(scratch.count(r#"SELECT COUNT(*) FROM "instructions""#, vec![]).await, 0);
}

#[tokio::test]
async fn the_unannounced_stop_line_stands_without_a_fresh_record_and_none_where_notices_are_off() {
  let scratch = Scratch::new().await;
  let data = TempDir::new().unwrap();
  let receiver = standing(scratch.db(), DataRoot::new(data.path()), vec![]).receiver;
  let unannounced = Some(FixedLine::GoingDown);

  assert_eq!(stop_line(&receiver, OWNER, NOW).await, unannounced);

  record(&scratch, json!({ "purpose": "why", "commit": "abc", "items": [7], "at": NOW })).await;

  assert_eq!(
    stop_line(&receiver, OWNER, NOW + RESTART.fresh_minutes * 60_000 + 1).await,
    unannounced,
    "a record older than the policy's fresh stretch speaks for no stop"
  );

  scratch
    .run(
      r#"INSERT INTO "chat_notices" ("chat_id", "kind", "enabled") VALUES ($1, 'restart', 0)"#,
      vec![OWNER.into()],
    )
    .await;

  assert_eq!(stop_line(&receiver, OWNER, NOW).await, None);
  assert!(!notice_enabled(scratch.db(), OWNER, "restart").await);
}

#[tokio::test]
async fn the_stop_line_is_kept_in_the_owners_room_as_a_fixed_line_and_carried_as_its_words_alone() {
  let scratch = Scratch::new().await;
  let data = TempDir::new().unwrap();
  let chat = Arc::new(StandInChat::new("road-a").owners(OWNER));
  let standing = woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat.clone()], deployment()));

  say_stop(&standing.receiver).await;

  assert_eq!(
    scratch
      .texts(&format!(
        r#"SELECT "text" || ' | ' || "line" FROM "messages" WHERE "chat_id" = {OWNER} AND "kind" = 'fixed-line'"#
      ))
      .await,
    [format!("going-down in en | {}", json!({ "code": "going-down", "fields": {} }))],
    "kept as the fixed line it is said from"
  );

  let carried: Vec<String> = chat
    .sent()
    .into_iter()
    .filter_map(|sent| match sent.send {
      ChatSend::Text { text, .. } => Some(text),
      _ => None,
    })
    .collect();

  assert_eq!(carried, ["going-down in en"], "the chat service is handed the words alone");
}

#[tokio::test]
async fn the_restart_back_notice_goes_to_every_administrators_private_room() {
  let scratch = Scratch::new().await;
  let data = TempDir::new().unwrap();
  let standing = unrun(scratch.db(), DataRoot::new(data.path()), vec![], deployment());

  standing.agency.registering(vec![registration(AGENT, "Agent A", vec![], None)]);
  queue_back_notice(&standing.receiver).await;

  assert_eq!(
    scratch
      .texts(r#"SELECT "kind" || ' ' || "chat_id" FROM "instructions" WHERE "kind" = 'restart-back'"#)
      .await,
    [format!("restart-back {OWNER}")],
    "the back notice stands in the owner's private room"
  );
}

#[tokio::test]
async fn the_back_notice_says_a_round_was_cut_when_a_handed_row_was_left_behind() {
  let scratch = Scratch::new().await;
  let data = TempDir::new().unwrap();
  let standing = standing(scratch.db(), DataRoot::new(data.path()), vec![]);
  let now = bmo_receiver::now_ms();

  record(
    &scratch,
    json!({
      "unit": "unit-a", "purpose": "why", "subject": "the subject",
      "commit": "abc", "at": now,
    }),
  )
  .await;
  scratch
    .run(
      r#"INSERT INTO "instructions" ("chat_id", "agent", "text", "created_at", "handed_at")
         VALUES ($1, $2, 'a round was reading this', $3, $3)"#,
      vec![OWNER.into(), AGENT.into(), now.into()],
    )
    .await;

  queue_back_notice(&standing.receiver).await;

  let told = scratch
    .texts(r#"SELECT "text" FROM "instructions" WHERE "kind" = 'restart-back'"#)
    .await;

  assert_eq!(told.len(), 1, "{told:?}");
  assert_eq!(
    told[0],
    "The service is back up after a deployment; unit unit-a; why it went live, as the deployer put it: why; commit \
     abc; subject: the subject; it cut a chat round that was running; what that round had read is handed back after \
     the restart"
  );
}

fn own(at: i64) -> bmo_receiver::chat::relaunch::Deployed {
  bmo_receiver::chat::relaunch::Deployed {
    unit: "unit-a".to_owned(),
    version: "1.2.0".to_owned(),
    message: Some("the deploy's message".to_owned()),
    commit: Some("0123456789ab".to_owned()),
    at,
  }
}

// The back notice a start leaves: the recorded reason where one stands, the receiver's own fresh deployment record
// where none does, and the unannounced restart where neither speaks.
#[test]
fn the_back_notice_names_the_unit_commit_subject_item_and_whether_it_cut_a_round_or_job() {
  use bmo_receiver::chat::restart::back_notice;

  let reason = json!({
    "unit": "unit-a",
    "commit": "0123456789ab",
    "subject": "the deploy's subject",
    "purpose": "why it went live",
    "job": { "todoId": 7, "title": "the item it served" },
    "cut": "round",
  });
  let notice = back_notice(Some(&reason));
  let told = notice.fact;

  assert!(notice.rides, "the back notice after a deployment opens no round of its own");

  assert_eq!(
    told,
    "The service is back up after a deployment; unit unit-a; why it went live, as the deployer put it: why it \
     went live; commit 0123456789ab; subject: the deploy's subject; the deployment was run by the job for TODO \
     #7 \"the item it served\", which is still at work and sends its own report when it ends; it cut a chat \
     round that was running; what that round had read is handed back after the restart"
  );

  let job = json!({ "unit": "unit-a", "commit": "0123456789ab", "subject": "s", "cut": "job" });
  assert!(
    back_notice(Some(&job))
      .fact
      .ends_with("it cut a job that was running; the job's own report follows when it ends")
  );

  let none = json!({ "unit": "unit-a", "commit": "0123456789ab", "subject": "s" });
  assert!(back_notice(Some(&none)).fact.ends_with("; no chat round or job was cut"));
}

#[tokio::test]
async fn a_start_with_no_recorded_reason_tells_its_own_fresh_deployment_and_never_an_unannounced_restart() {
  use bmo_receiver::chat::restart::{back_notice, take_reason};

  let scratch = Scratch::new().await;
  let now = bmo_receiver::now_ms();
  let fresh = own(now - 60_000);
  let reason = take_reason(scratch.db(), Some(&fresh))
    .await
    .expect("the own record speaks for the start");

  assert_eq!(reason["purpose"], "the deploy's message");
  assert_eq!(reason["unit"], "unit-a");
  assert_eq!(reason["subject"], "the deploy's message");
  assert_eq!(reason["commit"], "0123456789ab");

  let told = back_notice(Some(&reason)).fact;

  assert!(told.contains("the deploy's message") && told.contains("0123456789ab"), "{told}");
  assert!(!told.contains(&RESTART.unannounced.fact), "{told}");

  let stale = own(now - (RESTART.fresh_minutes + 1) * 60_000);

  assert_eq!(
    take_reason(scratch.db(), Some(&stale)).await,
    None,
    "a stale record speaks for no start"
  );
  assert_eq!(take_reason(scratch.db(), None).await, None);

  record(&scratch, json!({ "purpose": "the recorded purpose", "commit": "fedcba", "at": now })).await;

  let recorded = take_reason(scratch.db(), Some(&fresh)).await.unwrap();

  assert_eq!(
    recorded["purpose"], "the recorded purpose",
    "a recorded reason comes first, and is spent"
  );
  assert_eq!(take_reason(scratch.db(), None).await, None);
}

#[tokio::test]
async fn the_stop_line_is_kept_in_every_administrators_private_room() {
  const SECOND_ACCOUNT: i64 = 4_242;
  const SECOND_ROOM: i64 = -9_000_000_000_020;

  let scratch = Scratch::new().await;
  let data = TempDir::new().unwrap();
  let chat = Arc::new(StandInChat::new("road-a").holding(&[SECOND_ROOM]).owners(OWNER));
  let standing = woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat.clone()], deployment()));

  standing.web.admin(SECOND_ACCOUNT.to_string());
  crate::integration::common::kept_private_to(&standing.receiver, SECOND_ROOM, SECOND_ACCOUNT).await;
  bmo_receiver::receiver::rows::allow_chat(scratch.db(), SECOND_ROOM).await.unwrap();

  say_stop(&standing.receiver).await;

  for room in [OWNER, SECOND_ROOM] {
    assert_eq!(
      scratch
        .count(
          r#"SELECT COUNT(*) FROM "messages" WHERE "chat_id" = $1 AND "kind" = 'fixed-line'"#,
          vec![room.into()],
        )
        .await,
      1,
      "the line is kept in the room {room}"
    );
  }
}
