//! The agency's events as the receiver hears them (docs/boundary-api.md, 「The agency」; docs/wake.md, 「An
//! agent's reset」 and 「What the agency's events wake」): each kind published on the stand-in session's
//! stream and handed to the part of the receiver that owns its effect, which takes another agent's rows,
//! queues the owner's facts, notices and orders, or says its line in the owner's chat.

use std::sync::Arc;
use std::time::Duration;

use bmo_receiver::chat::instructions::{Queued, queue};
use bmo_receiver::chat::overtime::{self, Overtime};
use bmo_receiver::chat::reset::{RESET, Reset, Resets, take};
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::hearing::{Hearer, Hearing};
use bmo_receiver::receiver::wake::rest::{self, RESTING, Rests};
use bmo_receiver::road_facts::{ROAD_CHANGED, RoadChanges, RoadFact};
use bmo_receiver::verbs::reload::{DOCUMENTS_MOVED, Places, Reloads};
use bmo_receiver::workers::{DOWNGRADED, Workers};
use bmo_receiver::{all, now_ms, run};
use receiver_ports::agency::{Rest, RestKind};
use sea_orm::DatabaseConnection;
use serde_json::json;

use crate::integration::common::Scratch;
use crate::integration::common::session::StandInSession;
use crate::integration::common::units::{
  AGENT, OWNER, OWNERS_ACCOUNT, StandInChat, Standing, owned_by, registration, standing,
};

/// The other agent a reset is of.
const OTHER: &str = "agent-c";

/// A room the other agent answers alone.
const ALONE: i64 = -100;

/// A room the other agent shares with the default answerer.
const SHARED: i64 = -200;

/// A room the event calls the other agent's alone that the record says another agent answers too.
const CLAIMED: i64 = -300;

/// One instruction row as a test reads it back.
#[derive(Debug)]
struct Row {
  agent: String,
  chat_id: i64,
  text: String,
  kind: Option<String>,
  sort: Option<String>,
  rides: i64,
  ride_until: Option<i64>,
}

/// A receiver hearing the stand-in session's stream through every hearer the service stands with.
struct Heard {
  _scratch: Scratch,
  data: tempfile::TempDir,
  standing: Standing,
  chat: Arc<StandInChat>,
  session: Arc<StandInSession>,
}

impl Heard {
  async fn on() -> Self {
    Heard::on_road(StandInChat::new("road-a").owners(OWNER), None).await
  }

  // The same, on the chat service given, the other agent owned by the account given where one is.
  async fn on_road(chat: StandInChat, others_owner: Option<i64>) -> Self {
    let scratch = Scratch::new().await;
    crate::integration::common::session::no_stages(scratch.db()).await;
    let data = tempfile::tempdir().unwrap();
    let chat = Arc::new(chat);
    let standing = standing(scratch.db(), DataRoot::new(data.path()), vec![chat.clone()]);
    let session = Arc::new(StandInSession::new("agent-a@agent", "unused"));
    let mut agent = registration(AGENT, "Agent A", vec!["agent-a"], None);

    agent.row.insert("sessionScope".to_owned(), json!("agent"));

    let other = registration(OTHER, "Agent C", vec!["agent-c"], None);
    let other = match others_owner {
      Some(account) => owned_by(other, account),
      None => other,
    };

    standing.agency.registering(vec![agent, other]);
    standing.agency.carrying_on(session.clone());

    let receiver = &standing.receiver;
    let places = Places {
      tree: Some(data.path().to_path_buf()),
      brain: data.path().join("brain"),
    };
    let hearers: Vec<Arc<dyn Hearer>> = vec![
      Arc::new(Resets::new(receiver.clone())),
      Arc::new(Reloads::new(receiver.clone(), places)),
      Arc::new(Rests::new(receiver.clone())),
      Arc::new(Workers::new(receiver.clone())),
      Arc::new(Overtime::new(receiver.clone())),
      Arc::new(RoadChanges::new(receiver.clone())),
    ];

    Hearing::new(hearers).keep(standing.agency.clone());
    until("the stream opened", || async { session.listeners() == 1 }).await;

    Heard {
      _scratch: scratch,
      data,
      standing,
      chat,
      session,
    }
  }

  fn db(&self) -> &DatabaseConnection {
    self.standing.receiver.db()
  }

  async fn sql(&self, statement: &str) {
    run(self.db(), statement, vec![]).await.unwrap();
  }

  async fn count(&self, statement: &str) -> i64 {
    let rows = all(self.db(), statement, vec![]).await.unwrap();

    rows.len() as i64
  }

  // The rooms a table holds rows of, in order.
  async fn rooms(&self, table: &str) -> Vec<i64> {
    all(self.db(), &format!(r#"SELECT "chat_id" FROM "{table}" ORDER BY "chat_id""#), vec![])
      .await
      .unwrap()
      .iter()
      .map(|row| row.try_get::<i64>("", "chat_id").unwrap())
      .collect()
  }

  // Every run record's run name, in order.
  async fn runs(&self) -> Vec<String> {
    all(self.db(), r#"SELECT "run" FROM "run_records" ORDER BY "run""#, vec![])
      .await
      .unwrap()
      .iter()
      .map(|row| row.try_get::<String>("", "run").unwrap())
      .collect()
  }

  async fn rows(&self) -> Vec<Row> {
    all(
      self.db(),
      r#"SELECT "agent", "chat_id", "text", "kind", "sort", "rides", "ride_until"
         FROM "instructions" WHERE "let_go" IS NULL ORDER BY "id""#,
      vec![],
    )
    .await
    .unwrap()
    .iter()
    .map(|row| Row {
      agent: row.try_get("", "agent").unwrap(),
      chat_id: row.try_get("", "chat_id").unwrap(),
      text: row.try_get("", "text").unwrap(),
      kind: row.try_get("", "kind").unwrap(),
      sort: row.try_get("", "sort").unwrap(),
      rides: row.try_get("", "rides").unwrap(),
      ride_until: row.try_get("", "ride_until").unwrap(),
    })
    .collect()
  }

  // The rows of a kind once as many as `count` stand.
  async fn kept(&self, kind: &str, count: usize) -> Vec<Row> {
    until(kind, || async { self.of_kind(kind).await.len() == count }).await;
    self.of_kind(kind).await
  }

  async fn of_kind(&self, kind: &str) -> Vec<Row> {
    self.rows().await.into_iter().filter(|row| row.kind.as_deref() == Some(kind)).collect()
  }

  // Every line said in the owner's chat, as the words it carried.
  fn said(&self) -> Vec<String> {
    self.chat.sent().iter().map(|send| serde_json::to_string(send).unwrap()).collect()
  }
}

// Waits, bounded, until `holds` does.
async fn until<F, T>(what: &str, holds: F)
where
  F: Fn() -> T,
  T: Future<Output = bool>,
{
  let waited = tokio::time::timeout(Duration::from_secs(20), async {
    while !holds().await {
      tokio::time::sleep(Duration::from_millis(5)).await;
    }
  })
  .await;

  assert!(waited.is_ok(), "{what} never came");
}

#[tokio::test]
async fn an_agents_reset_takes_its_rows_of_the_ranges_named_and_the_record_of_its_rooms_alone() {
  let heard = Heard::on().await;

  heard.sql(&format!(r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ({ALONE}, '{OTHER}'), ({SHARED}, '{OTHER}'), ({SHARED}, '{AGENT}'), ({CLAIMED}, '{OTHER}'), ({CLAIMED}, '{AGENT}')"#)).await;

  for room in [ALONE, SHARED, CLAIMED] {
    heard
      .sql(&format!(r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_name", "sent_at", "text") VALUES ({room}, 1, 'tester', 1, 'words')"#))
      .await;
    heard
      .sql(&format!(
        r#"INSERT INTO "chat_reads" ("chat_id", "last_read_message_id") VALUES ({room}, 1)"#
      ))
      .await;
  }

  for agent in [OTHER, AGENT] {
    queue(heard.db(), agent, SHARED, "an instruction", &Queued::default()).await.unwrap();
    heard
      .sql(&format!(
        r#"INSERT INTO "room_windows" ("chat_id", "agent", "open_until") VALUES ({SHARED}, '{agent}', 1)"#
      ))
      .await;
    heard.sql(&format!(r#"INSERT INTO "people_reads" ("agent", "chat_id", "message_id", "read_at") VALUES ('{agent}', {SHARED}, 1, 1)"#)).await;
  }

  // A run of the room answered alone, one of the other agent's own in the shared room, one of the default answerer's
  // there, one of the room the event calls alone that the record says another agent answers, and a job's.
  let other_run = format!("chat:{SHARED}:2:1");

  for run in [
    format!("chat:{ALONE}:1:1"),
    other_run.clone(),
    format!("chat:{SHARED}:3:1"),
    format!("chat:{CLAIMED}:4:1"),
    "bmo-task-1".to_owned(),
  ] {
    heard
      .sql(&format!(
        r#"INSERT INTO "run_records" ("run", "kind", "text", "at") VALUES ('{run}', 'note', 'a note', 1)"#
      ))
      .await;
  }

  heard.session.told(
    RESET,
    json!({
      "agent": OTHER,
      "ranges": ["conversation", "person"],
      "alone": [ALONE, CLAIMED],
      "shared": [SHARED],
      "runs": [other_run],
      "by": "tester",
      "at": 1,
    }),
  );
  until("the reset's rows taken", || async {
    heard.count(&format!(r#"SELECT 1 FROM "people_reads" WHERE "agent" = '{OTHER}'"#)).await == 0
  })
  .await;

  assert_eq!(
    heard.rooms("messages").await,
    [CLAIMED, SHARED],
    "the room answered alone loses its record"
  );
  assert_eq!(heard.rooms("chat_reads").await, [CLAIMED, SHARED], "and its read mark");
  assert_eq!(
    heard.runs().await,
    ["bmo-task-1".to_owned(), format!("chat:{SHARED}:3:1"), format!("chat:{CLAIMED}:4:1"),],
    "the alone room's run records go by name, the other agent's own run record by the name its log gave, and \
     the other agents' and the job's stay"
  );

  for table in ["instructions", "room_windows", "people_reads"] {
    let agents: Vec<String> = all(heard.db(), &format!(r#"SELECT "agent" FROM "{table}""#), vec![])
      .await
      .unwrap()
      .iter()
      .map(|row| row.try_get::<String>("", "agent").unwrap())
      .collect();

    assert_eq!(agents, [AGENT], "the other agent's own {table} go and the default answerer's stay");
  }
}

#[tokio::test]
async fn a_dry_run_counts_the_run_records_a_reset_would_take_and_writes_nothing() {
  let heard = Heard::on().await;

  heard.sql(&format!(r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ({ALONE}, '{OTHER}'), ({CLAIMED}, '{OTHER}'), ({CLAIMED}, '{AGENT}')"#)).await;
  heard
    .sql(&format!(r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_name", "sent_at", "text") VALUES ({ALONE}, 1, 'tester', 1, 'words')"#))
    .await;
  heard
    .sql(&format!(
      r#"INSERT INTO "chat_reads" ("chat_id", "last_read_message_id") VALUES ({ALONE}, 1)"#
    ))
    .await;
  queue(heard.db(), OTHER, SHARED, "an instruction", &Queued::default()).await.unwrap();
  heard
    .sql(&format!(
      r#"INSERT INTO "room_windows" ("chat_id", "agent", "open_until") VALUES ({SHARED}, '{OTHER}', 1)"#
    ))
    .await;
  heard.sql(&format!(r#"INSERT INTO "people_reads" ("agent", "chat_id", "message_id", "read_at") VALUES ('{OTHER}', {SHARED}, 1, 1)"#)).await;

  for run in [format!("chat:{ALONE}:1:1"), format!("chat:{SHARED}:2:1"), format!("chat:{SHARED}:3:1")] {
    heard
      .sql(&format!(
        r#"INSERT INTO "run_records" ("run", "kind", "text", "at") VALUES ('{run}', 'note', 'a note', 1)"#
      ))
      .await;
  }

  let reset = Reset {
    agent: OTHER.to_owned(),
    ranges: vec!["conversation".to_owned(), "person".to_owned()],
    alone: vec![ALONE, CLAIMED],
    runs: vec![format!("chat:{SHARED}:2:1")],
  };
  let taken = take(&heard.standing.receiver, &reset, true).await.unwrap();
  let counted = |table: &str| taken.iter().find(|(name, _)| *name == table).map(|(_, rows)| *rows);

  assert_eq!(counted("messages"), Some(1), "the alone room's message would go");
  assert_eq!(counted("chat_reads"), Some(1), "and its read mark");
  assert_eq!(counted("run_records"), Some(2), "the alone room's run record and the other agent's own");
  assert_eq!(counted("instructions"), Some(1), "the other agent's own quiet instruction");
  assert_eq!(counted("room_windows"), Some(1), "and its window");
  assert_eq!(counted("people_reads"), Some(1), "and the mark its book read");
  assert_eq!(
    heard.runs().await,
    [format!("chat:{ALONE}:1:1"), format!("chat:{SHARED}:2:1"), format!("chat:{SHARED}:3:1"),],
    "the dry run leaves every run record where it stands"
  );
  assert_eq!(heard.count(r#"SELECT 1 FROM "messages""#).await, 1, "and every other row");
}

#[tokio::test]
async fn a_reset_of_the_person_range_alone_keeps_the_agents_conversation() {
  let heard = Heard::on().await;

  heard
    .sql(&format!(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ({ALONE}, '{OTHER}')"#
    ))
    .await;
  heard
    .sql(&format!(r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_name", "sent_at", "text") VALUES ({ALONE}, 1, 'tester', 1, 'words')"#))
    .await;
  heard.sql(&format!(r#"INSERT INTO "people_reads" ("agent", "chat_id", "message_id", "read_at") VALUES ('{OTHER}', {ALONE}, 1, 1)"#)).await;
  queue(heard.db(), OTHER, ALONE, "an instruction", &Queued::default()).await.unwrap();

  heard
    .session
    .told(RESET, json!({ "agent": OTHER, "ranges": ["person"], "alone": [ALONE], "shared": [] }));
  until("the marks taken", || async {
    heard.count(r#"SELECT 1 FROM "people_reads""#).await == 0
  })
  .await;

  assert_eq!(heard.count(r#"SELECT 1 FROM "messages""#).await, 1, "the room's record stays");
  assert_eq!(heard.rows().await.len(), 1, "the other agent's instruction stays");
}

#[tokio::test]
async fn a_jobs_run_fallen_to_a_lesser_model_is_voiced_to_the_owner_by_its_role_repository_and_checkout() {
  let heard = Heard::on().await;

  heard.session.told(
    DOWNGRADED,
    json!({
      "worker": "repo-a-w2", "repository": "repo-a", "role": "builder", "launched": "model-a",
      "answeredOn": ["model-b"], "dropped": true, "job": 9,
    }),
  );

  let rows = heard.kept("worker-downgrade:repo-a-w2:builder", 1).await;

  assert_eq!((rows[0].chat_id, rows[0].sort.as_deref()), (OWNER, Some("notice")));
  assert!(rows[0].text.contains("came off model-b instead of model-a"), "{}", rows[0].text);
  assert!(
    rows[0]
      .text
      .contains("the role \"builder\" in the repository \"repo-a\" (checkout \"repo-a-w2\")"),
    "{}",
    rows[0].text
  );
  assert!(rows[0].text.contains("It happened on job #9."));
  assert!(rows[0].text.contains("That session has been dropped"));
}

#[tokio::test]
async fn a_jobs_run_in_a_checkout_no_repository_holds_is_voiced_by_its_checkout_alone() {
  let heard = Heard::on().await;

  heard.session.told(
    DOWNGRADED,
    json!({
      "worker": "gone-w1", "repository": null, "role": "builder", "launched": "model-a",
      "answeredOn": ["model-b"], "dropped": false, "job": null,
    }),
  );

  let rows = heard.kept("worker-downgrade:gone-w1:builder", 1).await;

  assert!(
    rows[0]
      .text
      .contains("in the checkout \"gone-w1\", which no repository holds any longer"),
    "{}",
    rows[0].text
  );
  assert!(!rows[0].text.contains("the repository \""), "{}", rows[0].text);
}

#[tokio::test]
async fn a_closed_road_is_told_to_the_owner_once_its_command_set_apart_exactly_as_the_agency_wrote_it() {
  let heard = Heard::on().await;
  let command = r#"CLAUDE_CONFIG_DIR="/srv/accounts/account a" claude auth login --console 'x'"#;

  heard.session.told(
    ROAD_CHANGED,
    json!({
      "fact": "road-closed", "supervisor": null, "role": "builder",
      "reasons": [{ "provider": "claude-code", "reason": "the login is gone" }, { "provider": "deepseek", "reason": "the balance is spent" }],
      "command": command, "reopensAt": 1_900_000_000,
    }),
  );

  let rows = heard.kept("road-changed:role:builder", 1).await;

  assert_eq!(
    (rows[0].agent.as_str(), rows[0].chat_id, rows[0].rides),
    (AGENT, OWNER, 0),
    "it opens the owner's round"
  );
  assert_eq!(
    rows[0].text,
    format!(
      "No road of the role builder can answer now. Why each road could not: claude-code: the login is gone; \
       deepseek: the balance is spent. The owner reopens it with `{command}`. The first road reopens by itself \
       at 2030-03-17T17:46:40Z."
    ),
    "one line, the command whole in backticks"
  );

  // A newer fact of the same role takes the place of one not yet told, so none is said twice.
  heard.session.told(
    ROAD_CHANGED,
    json!({
      "fact": "road-moved", "supervisor": null, "role": "builder",
      "from": { "provider": "claude-code", "model": "model-a", "account": "account-a" },
      "to": { "provider": "deepseek", "model": "model-b", "account": null },
      "reasons": [{ "provider": "claude-code", "reason": "the login is gone" }],
    }),
  );

  until("the moved fact", || async {
    heard
      .of_kind("road-changed:role:builder")
      .await
      .iter()
      .any(|row| row.text.contains("The work of the role builder moved from"))
  })
  .await;

  let rows = heard.of_kind("road-changed:role:builder").await;
  let moved: Vec<&Row> = rows
    .iter()
    .filter(|row| row.text.contains("The work of the role builder moved from"))
    .collect();

  assert_eq!(moved.len(), 1);
  assert!(
    rows.iter().filter(|row| row.text.contains("No road of the role builder")).count() <= 1,
    "none is said twice"
  );
  assert!(
    moved[0]
      .text
      .contains("moved from claude-code · model-a (account account-a) to deepseek · model-b"),
    "{}",
    moved[0].text
  );
  assert_eq!(
    heard
      .count(&format!(r#"SELECT 1 FROM "instructions" WHERE "chat_id" <> {OWNER}"#))
      .await,
    0,
    "no other room hears of it"
  );
}

#[tokio::test]
async fn a_supervisors_road_is_told_in_the_private_room_of_the_account_owning_it_and_nowhere_else() {
  // The other agent's owning account reaches its person one to one in room -500; the owner keeps his own room.
  let heard =
    Heard::on_road(StandInChat::new("road-a").owners(OWNER).privating(-500, 5_005), Some(55)).await;

  heard.standing.web.linking(5_005, "55".to_owned());
  heard.session.told(
    ROAD_CHANGED,
    json!({
      "fact": "road-closed", "supervisor": OTHER, "role": null,
      "reasons": [{ "provider": "claude-code", "reason": "the login is gone" }],
    }),
  );

  let rows = heard.kept(&format!("road-changed:supervisor:{OTHER}"), 1).await;

  assert_eq!(rows[0].chat_id, -500, "it goes to the owning account's private room");
  assert_eq!(
    heard.count(&format!(r#"SELECT 1 FROM "instructions" WHERE "chat_id" = {OWNER}"#)).await,
    0,
    "the owner's room is not its stand-in"
  );
}

#[tokio::test]
async fn a_supervisors_road_whose_owning_account_keeps_no_private_room_is_told_nowhere() {
  let heard = Heard::on_road(StandInChat::new("road-a").owners(OWNER), Some(55)).await;

  heard.session.told(
    ROAD_CHANGED,
    json!({
      "fact": "road-closed", "supervisor": OTHER, "role": null,
      "reasons": [{ "provider": "claude-code", "reason": "the login is gone" }],
    }),
  );
  // A later fact of a role, told in the owner's room, stands as the mark that the first was handled.
  heard.session.told(
    ROAD_CHANGED,
    json!({
      "fact": "road-closed", "supervisor": null, "role": "builder",
      "reasons": [{ "provider": "claude-code", "reason": "the login is gone" }],
    }),
  );
  heard.kept("road-changed:role:builder", 1).await;

  assert_eq!(
    heard.count(r#"SELECT 1 FROM "instructions""#).await,
    1,
    "no room stands in for the missing one"
  );
}

#[test]
fn a_supervisors_road_is_named_as_the_supervisor_and_keyed_by_it() {
  let fact: RoadFact = serde_json::from_value(json!({
    "fact": "road-returned", "supervisor": "agent-a", "role": null,
    "from": { "provider": "deepseek", "model": "model-b", "account": null },
    "to": { "provider": "claude-code", "model": "model-a", "account": null },
  }))
  .unwrap();

  assert_eq!(fact.row().key(), "supervisor:agent-a");
  assert!(
    fact
      .fact()
      .starts_with("The work of the supervisor agent-a is back on claude-code · model-a"),
    "{}",
    fact.fact()
  );
}

// The deployment resting for a usage limit, as the agency answers it.
fn limit() -> Rest {
  Rest {
    resting: true,
    until: Some(1_900_000_000),
    kind: Some(RestKind::Limit),
  }
}

#[tokio::test]
async fn the_deployment_resting_is_told_in_its_fixed_lines() {
  let heard = Heard::on().await;

  // A limit is told by a task of its own, which the event wakes, and only while the agency answers that it rests
  // (docs/voiced-notices.md, 「Rest and a run's fall」).
  rest::keep(heard.standing.receiver.clone());
  heard.standing.agency.at_rest(limit());
  heard.session.told(
    RESTING,
    json!({ "account": "account-a", "kind": "limit", "until": 1_900_000_000, "notice": "resting" }),
  );
  until("the limit's line in the owner's chat", || async { heard.said().len() == 1 }).await;
  heard.session.told(
    RESTING,
    json!({ "account": null, "kind": "outage", "until": 1_900_000_000, "notice": "down" }),
  );
  until("two lines in the owner's chat", || async { heard.said().len() == 2 }).await;

  let said = heard.said();

  // The limit's line is the receiver's own sentence and the outage's the web unit's rendering.
  assert!(said[0].contains("(UTC+09:00)"), "{}", said[0]);
  assert!(said[1].contains("provider-down in en"), "{}", said[1]);
  assert!(heard.rows().await.is_empty(), "neither wakes a session");
}

// The owner's private chat's rest switch off keeps the rest's line from him.
#[tokio::test]
async fn the_rest_switch_off_keeps_the_rests_line_from_the_owner() {
  let heard = Heard::on().await;

  bmo_receiver::receiver::rows::set_notice(heard.db(), OWNER, "rest", false)
    .await
    .unwrap();
  heard.standing.agency.at_rest(limit());
  heard.session.told(
    RESTING,
    json!({ "account": "account-a", "kind": "limit", "until": 1_900_000_000, "notice": "resting" }),
  );
  // A later fact of a role stands as the mark that the rest was handled.
  heard.session.told(
    ROAD_CHANGED,
    json!({
      "fact": "road-closed", "supervisor": null, "role": "builder",
      "reasons": [{ "provider": "claude-code", "reason": "the login is gone" }],
    }),
  );
  heard.kept("road-changed:role:builder", 1).await;
  rest::pass(&heard.standing.receiver, now_ms()).await.unwrap();

  assert!(heard.said().is_empty(), "{:?}", heard.said());
}

#[tokio::test]
async fn a_run_past_its_clock_is_an_order_withdrawn_where_its_ask_closes_before_a_round_took_it() {
  let heard = Heard::on().await;
  let asked = |ask: i64, run: &str| {
    json!({
      "ask": ask, "agent": "worker-a", "run": run, "what": "a job's send", "startedAt": now_ms() - 600_000,
      "boundMs": 300_000, "lastActivityAt": null, "lastActivity": null,
      "verb": "bmo-agency overtime",
    })
  };

  // The worker the runs are of is the owner's, as the agency registers it, so its orders reach his private room.
  let mut agents = heard.standing.agency.agents();

  agents.push(owned_by(registration("worker-a", "Worker A", vec![], None), OWNERS_ACCOUNT));
  heard.standing.agency.registering(agents);
  heard.session.told(overtime::ASKED, asked(5, "run-1"));
  heard.session.told(overtime::ASKED, asked(6, "run-2"));

  let order = heard.kept("overtime:run-1", 1).await;
  heard.kept("overtime:run-2", 1).await;

  assert_eq!((order[0].agent.as_str(), order[0].chat_id), (AGENT, OWNER));
  let text = &order[0].text;

  assert!(!text.contains('\n'), "the order is one line: {text}");
  assert!(
    text.starts_with(
      "ask #5: the run run-1 of worker-a (a job's send) reached its clock; running for 10 minutes"
    ),
    "{text}"
  );
  assert!(
    text.ends_with(
      "; clock 5 minutes; last activity nothing recorded; keep it with `bmo-agency overtime --keep 5` or cut it \
       with `bmo-agency overtime --cut 5`; nothing is cut before a verdict"
    ),
    "{text}"
  );
  assert_eq!(
    heard
      .count(r#"SELECT 1 FROM "instructions" WHERE "kind" = 'overtime:run-1' AND "publisher" = 'job'"#)
      .await,
    1,
    "the order is told as a job's"
  );

  // The second order has been handed to a round, which a closing no longer withdraws.
  heard
    .sql(r#"UPDATE "instructions" SET "handed_at" = 1 WHERE "kind" = 'overtime:run-2'"#)
    .await;
  heard
    .session
    .told(overtime::CLOSED, json!({ "ask": 6, "run": "run-2", "verdict": "ended", "by": null }));
  heard
    .session
    .told(overtime::CLOSED, json!({ "ask": 5, "run": "run-1", "verdict": "keep", "by": "agent" }));
  heard.kept("overtime:run-1", 0).await;

  assert_eq!(heard.of_kind("overtime:run-2").await.len(), 1);
}

#[tokio::test]
async fn a_brain_reload_tells_the_named_agents_sessions_in_the_named_rooms_by_a_row_riding_for_good() {
  let heard = Heard::on().await;
  let document = format!("rooms/{ALONE}/people/someone.md");

  heard.sql(&format!(r#"INSERT INTO "bmo_rooms" ("chat_id") VALUES ({ALONE})"#)).await;
  heard.session.told(
    DOCUMENTS_MOVED,
    json!({ "paths": [document], "now": false, "agent": AGENT, "rooms": [ALONE, SHARED] }),
  );

  let rows = heard.kept(&format!("reload:{AGENT}"), 1).await;
  let whole = heard.data.path().join("brain").join(&document);

  assert_eq!(rows[0].chat_id, ALONE, "only a room holding the agent's session is told");
  assert_eq!((rows[0].rides, rows[0].ride_until), (2, None), "it rides any room's round, for good");
  assert_eq!(rows[0].text, format!("documents updated: {}", whole.display()));
}

#[tokio::test]
async fn a_reload_naming_no_rooms_carries_a_shipped_documents_text_read_from_the_document_tree() {
  let heard = Heard::on().await;
  let document = "prompts/agents/chat/notes/one.md";
  let file = heard.data.path().join(document);

  std::fs::create_dir_all(file.parent().unwrap()).unwrap();
  std::fs::write(&file, "The note as it stands now.").unwrap();
  heard.sql(&format!(r#"INSERT INTO "bmo_rooms" ("chat_id") VALUES ({ALONE})"#)).await;
  heard
    .session
    .told(DOCUMENTS_MOVED, json!({ "paths": [document], "now": true, "agent": null, "rooms": [] }));

  let rows = heard.kept(&format!("reload:{AGENT}"), 1).await;

  assert_eq!(rows[0].chat_id, ALONE);
  assert_eq!(rows[0].text, format!("documents updated: {document}"));
}
