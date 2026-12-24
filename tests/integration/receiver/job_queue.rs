//! The instruction queue answered where the receiver serves it (`docs/api.md`, 「Instructions」
//! and 「Notices」): the rows each route writes, what it tells the instruction pass, and how
//! far a row has gone. Each test writes rows of its own; the queue's own
//! limits are bmo-job's, read through its port.

use axum::http::StatusCode;
use sea_orm::Value;
use serde_json::json;

use crate::integration::common::Scratch;
use crate::integration::common::queue::{Front, get, post, put, remove, stood};
use crate::integration::common::units::{AGENT, OWNER, OWNERS_ACCOUNT, owned_by, registration};

async fn rows(scratch: &Scratch, sql: &str, values: Vec<Value>) -> i64 {
  scratch.count(sql, values).await
}

async fn texts(scratch: &Scratch, sql: &str) -> Vec<String> {
  scratch.texts(sql).await
}

// The room's registration standing, as the receiver writes it on first seeing the room.
async fn registered(scratch: &Scratch, chat_id: i64) {
  scratch
    .run(
      r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES ($1, 'a room')"#,
      vec![chat_id.into()],
    )
    .await;
}

// The agents the agency registers, owned by the owner's account, the first the default answerer and every one in
// `resting` asleep, and the room naming `named` among its answerers.
async fn answering(front: &Front, scratch: &Scratch, chat_id: i64, named: &[&str], resting: &[&str]) {
  let mut agents = [registration(AGENT, "Agent A", ["a"].to_vec(), None)].to_vec();

  for name in ["agent-b", "agent-c"] {
    let mut agent = owned_by(registration(name, name, [name].to_vec(), None), OWNERS_ACCOUNT);

    agent.awake = !resting.contains(&name);
    agents.push(agent);
  }

  front.standing.agency.registering(agents);

  for name in named {
    scratch
      .run(
        r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2)"#,
        vec![chat_id.into(), (*name).into()],
      )
      .await;
  }
}

#[tokio::test]
async fn an_order_queued_for_a_room_writes_its_row_and_is_read_back_as_pending() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  registered(&scratch, 7).await;

  let (made, queued) = post(
    &front,
    "/instructions",
    json!({
      "agentName": AGENT, "room": 7, "said": { "order": "check the queue and say nothing." },
      "sort": "job", "summary": "the queue standing",
    }),
  )
  .await;

  assert_eq!(made, StatusCode::CREATED);
  let id = queued["id"].as_i64().unwrap();

  assert_eq!(
    get(&front, &format!("/instructions/{id}")).await,
    (StatusCode::OK, json!({ "id": id, "state": "pending" })),
  );
  assert_eq!(
    rows(
      &scratch,
      r#"SELECT COUNT(*) FROM "instructions" WHERE "id" = $1 AND "sort" = 'job' AND "agent" = $2"#,
      vec![id.into(), AGENT.into()]
    )
    .await,
    1,
  );
  assert_eq!(
    texts(&scratch, &format!(r#"SELECT "text" FROM "instructions" WHERE "id" = {id}"#)).await,
    ["check the queue and say nothing."],
  );
  assert_eq!(front.kicked.times(), 1, "a room reply brings the pass forward as it lands");
}

// An old producer still sends the `whisper` field it once used for a row the room heard nothing of. The body
// reads without it and the row stands as an ordinary instruction.
#[tokio::test]
async fn an_old_body_carrying_the_dropped_whisper_field_queues_an_ordinary_instruction() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  registered(&scratch, 7).await;

  let (made, queued) = post(
    &front,
    "/instructions",
    json!({
      "agentName": AGENT, "room": 7, "said": { "order": "check the queue and say nothing." },
      "sort": "job", "whisper": true,
    }),
  )
  .await;

  assert_eq!(made, StatusCode::CREATED);
  let id = queued["id"].as_i64().unwrap();

  assert_eq!(
    get(&front, &format!("/instructions/{id}")).await,
    (StatusCode::OK, json!({ "id": id, "state": "pending" })),
  );
  assert_eq!(
    rows(
      &scratch,
      r#"SELECT COUNT(*) FROM "instructions" WHERE "id" = $1 AND "agent_only" = false AND "cause" = 'reply'"#,
      vec![id.into()]
    )
    .await,
    1,
  );
}

#[tokio::test]
async fn a_job_status_naming_no_supervisor_goes_to_the_rooms_voice_then_the_default_answerers_owners_private_room()
 {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  // The room that answers has its own agent: the status goes there, not to the deployment's default.
  registered(&scratch, 7).await;
  answering(&front, &scratch, 7, &["agent-b"], &[]).await;

  let (_, queued) = post(
    &front,
    "/instructions",
    json!({ "room": 7, "said": { "order": "the job ended whole." }, "sort": "job" }),
  )
  .await;
  let id = queued["id"].as_i64().unwrap();

  assert_eq!(
    texts(
      &scratch,
      &format!(
        r#"SELECT "agent" || '|' || "chat_id" || '|' || "text" FROM "instructions" WHERE "id" = {id}"#
      )
    )
    .await,
    ["agent-b|7|the job ended whole."]
  );

  // The owner's own item stays in his private room, and an item with no room answerer falls back there too.
  registered(&scratch, 8).await;
  answering(&front, &scratch, OWNER, &[AGENT], &[]).await;

  let (_, own) = post(
    &front,
    "/instructions",
    json!({ "room": OWNER, "said": { "order": "the owner's item ended." }, "sort": "job" }),
  )
  .await;
  let (_, nowhere) = post(
    &front,
    "/instructions",
    json!({ "room": 8, "said": { "order": "an item with no room's voice ended." }, "sort": "job" }),
  )
  .await;

  for (queued, text) in [(own, "the owner's item ended."), (nowhere, "an item with no room's voice ended.")]
  {
    let id = queued["id"].as_i64().unwrap();

    assert_eq!(
      texts(
        &scratch,
        &format!(
          r#"SELECT "agent" || '|' || "chat_id" || '|' || "text" FROM "instructions" WHERE "id" = {id}"#
        )
      )
      .await,
      [format!("{AGENT}|{OWNER}|{text}")]
    );
  }
}

#[tokio::test]
async fn an_instruction_withdrawn_before_a_took_it_leaves_nothing_and_a_handed_one_is_not_withdrawn() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  registered(&scratch, 7).await;

  let (_, queued) = post(
    &front,
    "/instructions",
    json!({ "room": 7, "said": { "order": "an order for the room." }, "sort": "job" }),
  )
  .await;
  let id = queued["id"].as_i64().unwrap();

  assert_eq!(
    remove(&front, &format!("/instructions/{id}")).await,
    (StatusCode::NO_CONTENT, json!({}))
  );
  assert_eq!(
    rows(
      &scratch,
      r#"SELECT COUNT(*) FROM "instructions" WHERE "id" = $1 AND "let_go" IS DISTINCT FROM 'withdrawn'"#,
      vec![id.into()]
    )
    .await,
    0
  );
  assert_eq!(get(&front, &format!("/instructions/{id}")).await.0, StatusCode::NOT_FOUND);

  let (_, queued) = post(
    &front,
    "/instructions",
    json!({ "room": 7, "said": { "order": "an order a round took." }, "sort": "job" }),
  )
  .await;
  let handed = queued["id"].as_i64().unwrap();

  scratch
    .run(r#"UPDATE "instructions" SET "handed_at" = 1 WHERE "id" = $1"#, vec![handed.into()])
    .await;

  assert_eq!(
    remove(&front, &format!("/instructions/{handed}")).await,
    (StatusCode::NO_CONTENT, json!({})),
  );
  assert_eq!(
    get(&front, &format!("/instructions/{handed}")).await,
    (StatusCode::OK, json!({ "id": handed, "state": "handed" })),
  );
}

#[tokio::test]
async fn a_fact_queued_for_a_room_stands_as_its_compact_json_alone() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  registered(&scratch, 7).await;

  let (_, queued) = post(
    &front,
    "/instructions",
    json!({ "room": 7, "said": { "fact": { "code": "job-ended", "item": 12 } }, "sort": "job" }),
  )
  .await;
  let id = queued["id"].as_i64().unwrap();

  assert_eq!(
    rows(
      &scratch,
      r#"SELECT COUNT(*) FROM "instructions" WHERE "id" = $1 AND "chat_id" = $2"#,
      vec![id.into(), 7.into()]
    )
    .await,
    1,
  );
  assert_eq!(
    texts(&scratch, &format!(r#"SELECT "text" FROM "instructions" WHERE "id" = {id}"#)).await,
    [r#"{"code":"job-ended","item":12}"#],
  );
}

#[tokio::test]
async fn a_runs_result_queued_for_its_room_keeps_the_agent_that_asked_its_road_and_its_run() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  registered(&scratch, 7).await;
  answering(&front, &scratch, 7, &["agent-b"], &[]).await;

  let (made, queued) = post(
    &front,
    "/instructions",
    json!({
      "agentName": "agent-b", "room": 7, "said": { "order": "the search came back." },
      "sort": "search", "via": "road-a", "run": 31,
    }),
  )
  .await;

  assert_eq!(made, StatusCode::CREATED);
  assert_eq!(
    rows(
      &scratch,
      r#"SELECT COUNT(*) FROM "instructions" WHERE "id" = $1 AND "chat_id" = 7 AND "agent" = 'agent-b'
           AND "via" = 'road-a' AND "run_id" = 31 AND "sort" = 'search' AND "text" = 'the search came back.'"#,
      vec![queued["id"].as_i64().unwrap().into()],
    )
    .await,
    1,
  );
}

// The row each of these asks writes for the room: whose it is, with the road, the run and the words it was given.
async fn queued_as(scratch: &Scratch, id: i64, agent: &str) -> i64 {
  rows(
    scratch,
    r#"SELECT COUNT(*) FROM "instructions" WHERE "id" = $1 AND "chat_id" = 7 AND "agent" = $2
         AND "via" = 'road-a' AND "run_id" = 31 AND "sort" = 'search' AND "text" = 'the search came back.'"#,
    vec![id.into(), agent.into()],
  )
  .await
}

async fn run_ending(front: &Front, asker: &str) -> i64 {
  let (made, queued) = post(
    front,
    "/instructions",
    json!({
      "agentName": asker, "room": 7, "said": { "order": "the search came back." },
      "sort": "search", "via": "road-a", "run": 31,
    }),
  )
  .await;

  assert_eq!(made, StatusCode::CREATED);

  queued["id"].as_i64().unwrap()
}

#[tokio::test]
async fn a_runs_result_whose_asker_no_longer_answers_a_room_naming_nobody_goes_to_the_default_answerer() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  registered(&scratch, 7).await;
  answering(&front, &scratch, 7, &[], &[]).await;

  let id = run_ending(&front, "agent-b").await;

  assert_eq!(queued_as(&scratch, id, AGENT).await, 1);
}

#[tokio::test]
async fn a_runs_result_whose_asker_rests_goes_to_the_first_awake_answerer_the_room_names() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  registered(&scratch, 7).await;
  answering(&front, &scratch, 7, &["agent-b", "agent-c"], &["agent-b"]).await;

  let resting = run_ending(&front, "agent-b").await;
  let gone = run_ending(&front, AGENT).await;

  assert_eq!(queued_as(&scratch, resting, "agent-c").await, 1);
  assert_eq!(queued_as(&scratch, gone, "agent-c").await, 1);
}

#[tokio::test]
async fn an_instruction_for_a_room_whose_registration_is_gone_goes_to_the_owners_chat_naming_the_room() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  front
    .standing
    .agency
    .registering([registration(AGENT, "Agent A", ["a"].to_vec(), None)].to_vec());

  // A row of the owner's own, of the kind the removed room's row names.
  let (_, own) = post(
    &front,
    "/instructions",
    json!({ "said": { "order": "the owner's own row." }, "sort": "job", "kind": "search-ended" }),
  )
  .await;
  let (made, queued) = post(
    &front,
    "/instructions",
    json!({
      "agentName": "agent-b", "room": 9, "said": { "order": "the search came back." },
      "sort": "search", "kind": "search-ended", "via": "road-a", "run": 31,
    }),
  )
  .await;

  assert_eq!(made, StatusCode::CREATED);
  let id = queued["id"].as_i64().unwrap();

  // It is the owner's chat's voice that takes it, on no road and of no kind, with its run kept.
  assert_eq!(
    rows(
      &scratch,
      r#"SELECT COUNT(*) FROM "instructions" WHERE "id" = $1 AND "chat_id" = $2 AND "agent" = $3
           AND "via" IS NULL AND "kind" IS NULL AND "run_id" = 31 AND "sort" = 'search'"#,
      vec![id.into(), OWNER.into(), AGENT.into()],
    )
    .await,
    1,
  );
  let text = texts(&scratch, &format!(r#"SELECT "text" FROM "instructions" WHERE "id" = {id}"#)).await;

  assert!(text[0].starts_with("This came back from work started in room 9,"), "{}", text[0]);
  assert!(text[0].ends_with(" the search came back."), "{}", text[0]);

  // Nothing is written for the removed room, and the owner's own row of that kind stands.
  assert_eq!(
    rows(&scratch, r#"SELECT COUNT(*) FROM "instructions" WHERE "chat_id" = 9"#, vec![]).await,
    0
  );
  assert_eq!(
    get(&front, &format!("/instructions/{}", own["id"].as_i64().unwrap())).await,
    (StatusCode::OK, json!({ "id": own["id"].as_i64().unwrap(), "state": "pending" })),
  );
}

#[tokio::test]
async fn a_notice_voiced_in_a_room_is_queued_for_the_rooms_voice_and_replaces_one_of_the_same_kind() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  front
    .standing
    .agency
    .registering([registration(AGENT, "Agent A", ["a"].to_vec(), None)].to_vec());

  let (made, queued) = post(
    &front,
    "/rooms/7/notices",
    json!({
      "fact": { "code": "rest-lifted" },
      "kind": "rest-lifted",
    }),
  )
  .await;

  assert_eq!(made, StatusCode::CREATED);
  assert_eq!(
    texts(
      &scratch,
      r#"SELECT "text" FROM "instructions" WHERE "chat_id" = 7 AND "kind" = 'rest-lifted'"#
    )
    .await,
    [r#"{"code":"rest-lifted"}"#],
  );

  let (_, again) = post(
    &front,
    "/rooms/7/notices",
    json!({
      "fact": "the rest is over",
      "kind": "rest-lifted",
    }),
  )
  .await;

  assert_eq!(
    rows(
      &scratch,
      r#"SELECT COUNT(*) FROM "instructions" WHERE "chat_id" = 7 AND "kind" = 'rest-lifted' AND "let_go" IS NULL"#,
      vec![]
    )
    .await,
    1,
  );
  assert_ne!(again["id"].as_i64().unwrap(), queued["id"].as_i64().unwrap());
  assert_eq!(
    texts(
      &scratch,
      r#"SELECT "text" FROM "instructions" WHERE "chat_id" = 7 AND "kind" = 'rest-lifted' AND "let_go" IS NULL"#
    )
    .await,
    ["the rest is over"],
  );
  assert_eq!(front.kicked.times(), 0);
}

#[tokio::test]
async fn a_quiet_instruction_is_queued_under_the_sort_its_kind_names_and_wakes_the_rooms_round() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  registered(&scratch, 7).await;

  for kind in ["watch", "reminder"].to_vec() {
    let (made, _) = post(
      &front,
      "/instructions",
      json!({
        "agentName": AGENT,
        "room": 7,
        "said": { "order": "the memo the brain wrote." },
        "sort": kind,
      }),
    )
    .await;

    assert_eq!(made, StatusCode::CREATED);
    assert_eq!(
      rows(
        &scratch,
        r#"SELECT COUNT(*) FROM "instructions" WHERE "sort" = $1 AND "text" = $2"#,
        vec![kind.into(), "the memo the brain wrote.".into()],
      )
      .await,
      1,
    );
  }

  assert_eq!(front.kicked.times(), 2);
}

#[tokio::test]
async fn a_unit_declared_a_holder_keeps_its_declaration_and_declaring_again_replaces_it() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  assert_eq!(
    put(
      &front,
      "/room-holders/unit-a",
      json!({ "address": "http://[::1]:9", "holdings": [{ "name": "rows", "effect": "kept" }] }),
    )
    .await,
    (StatusCode::NO_CONTENT, json!({})),
  );
  assert_eq!(
    rows(
      &scratch,
      r#"SELECT COUNT(*) FROM "settings" WHERE "key" = 'room_holder:unit-a'"#,
      vec![]
    )
    .await,
    1,
  );

  put(
    &front,
    "/room-holders/unit-a",
    json!({ "address": "http://127.0.0.1:8", "holdings": [{ "name": "rows", "effect": "warns" }] }),
  )
  .await;

  assert_eq!(
    rows(
      &scratch,
      r#"SELECT COUNT(*) FROM "settings" WHERE "key" = 'room_holder:unit-a'"#,
      vec![]
    )
    .await,
    1,
  );
  assert!(
    texts(&scratch, r#"SELECT "value" FROM "settings" WHERE "key" = 'room_holder:unit-a'"#)
      .await
      .first()
      .cloned()
      .unwrap_or_default()
      .contains("warns"),
  );
}

// A console room on the record, where a line said into it is kept.
const PERSONS_ROOM: i64 = -9_000_000_000_124;

// The person's room standing on the record road, as the console opened it.
async fn on_record(scratch: &Scratch) {
  registered(scratch, PERSONS_ROOM).await;
  scratch
    .run(
      r#"INSERT INTO "provider_rooms" ("provider", "room_id", "chat_id", "title") VALUES ('record', $1, $2, 'a person')"#,
      vec![PERSONS_ROOM.to_string().into(), PERSONS_ROOM.into()],
    )
    .await;
}

#[tokio::test]
async fn a_supply_closed_line_is_said_once_into_the_room_as_its_instruction_is_written() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  on_record(&scratch).await;

  let line = json!({ "code": "supply-closed", "why": "no-lendable", "until": null });
  let body = json!({
    "agentName": AGENT, "room": PERSONS_ROOM, "said": { "fact": "No supply is left for this run." },
    "sort": "notice", "kind": "supply:supply-closed:agent-a", "ridesForGood": true, "line": line,
  });
  let (made, first) = post(&front, "/instructions", body.clone()).await;

  assert_eq!(made, StatusCode::CREATED, "{first}");

  let (_, again) = post(&front, "/instructions", body).await;

  assert_eq!(again["id"], first["id"], "the repeat writes no second row");
  assert_eq!(
    texts(
      &scratch,
      &format!(r#"SELECT "text" || ' | ' || "kind" || ' | ' || "line" FROM "messages" WHERE "chat_id" = {PERSONS_ROOM}"#)
    )
    .await,
    [format!(
      "supply-closed in en | fixed-line | {}",
      json!({ "code": "supply-closed", "fields": { "why": "no-lendable", "until": null } })
    )],
    "the room hears the line once, kept as the fixed line it is",
  );
  assert_eq!(front.kicked.times(), 0, "a row riding for good opens no round");
}

#[tokio::test]
async fn a_research_failed_line_is_said_once_and_its_instruction_stays_queued_for_the_agent() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  on_record(&scratch).await;

  let line = json!({ "code": "research-failed", "run": 629, "why": "no TITLE: line" });
  let body = json!({
    "agentName": AGENT, "room": PERSONS_ROOM, "said": { "fact": "Research run 629 failed." },
    "sort": "notice", "kind": "research:failed:629", "run": 629, "line": line,
  });
  let (made, first) = post(&front, "/instructions", body.clone()).await;

  assert_eq!(made, StatusCode::CREATED, "{first}");

  let (_, again) = post(&front, "/instructions", body).await;

  assert_eq!(again["id"], first["id"], "the repeat writes no second row");
  assert_eq!(
    texts(
      &scratch,
      &format!(r#"SELECT "text" || ' | ' || "kind" || ' | ' || "line" FROM "messages" WHERE "chat_id" = {PERSONS_ROOM}"#)
    )
    .await,
    [format!(
      "research-failed in en | fixed-line | {}",
      json!({ "code": "research-failed", "fields": { "run": 629, "why": "no TITLE: line" } })
    )],
    "the room hears the line once, kept as the fixed line it is",
  );
  assert_eq!(rows(&scratch, r#"SELECT COUNT(*) FROM "instructions""#, vec![]).await, 1);
  assert_eq!(
    rows(&scratch, r#"SELECT COUNT(*) FROM "instructions" WHERE "rides" <> 2"#, vec![]).await,
    1,
    "the instruction stays queued for the agent"
  );
}

#[tokio::test]
async fn an_instruction_carrying_a_line_the_receiver_alone_says_is_refused_and_writes_nothing() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  on_record(&scratch).await;

  let (status, _) = post(
    &front,
    "/instructions",
    json!({ "room": PERSONS_ROOM, "said": { "fact": "a fact" }, "sort": "notice", "line": { "code": "chat-denied" } }),
  )
  .await;

  assert_eq!(status, StatusCode::BAD_REQUEST);
  assert_eq!(rows(&scratch, r#"SELECT COUNT(*) FROM "instructions""#, vec![]).await, 0);
  assert_eq!(rows(&scratch, r#"SELECT COUNT(*) FROM "messages""#, vec![]).await, 0);
}

#[tokio::test]
async fn an_instruction_carrying_a_line_that_does_not_read_is_queued_and_says_no_line() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  on_record(&scratch).await;

  for (n, line) in [json!({ "code": "no-such-line" }), json!({ "code": "supply-closed" })]
    .into_iter()
    .enumerate()
  {
    let (status, body) = post(
      &front,
      "/instructions",
      json!({
        "room": PERSONS_ROOM, "said": { "fact": format!("a fact {n}") }, "sort": "notice", "line": line,
      }),
    )
    .await;

    assert_eq!(status, StatusCode::CREATED, "{line}: {body}");
  }

  assert_eq!(rows(&scratch, r#"SELECT COUNT(*) FROM "instructions""#, vec![]).await, 2);
  assert_eq!(rows(&scratch, r#"SELECT COUNT(*) FROM "messages""#, vec![]).await, 0);
}

#[tokio::test]
async fn an_instruction_naming_no_room_is_refused_while_the_administrator_keeps_no_private_room() {
  let scratch = Scratch::unseeded().await;
  let front = stood(&scratch, OWNER).await;

  // No private room of the administrator's account is kept, and no service holds a one-to-one with him.

  let (status, refusal) = post(
    &front,
    "/instructions",
    json!({ "said": { "order": "the job ended whole." }, "sort": "job" }),
  )
  .await;

  assert_eq!(
    (status, refusal["code"].clone()),
    (StatusCode::NOT_FOUND, json!("private-room-missing"))
  );
  assert_eq!(rows(&scratch, r#"SELECT COUNT(*) FROM "instructions""#, vec![]).await, 0);
}

#[tokio::test]
async fn a_job_status_for_a_room_with_no_answerer_is_refused_where_its_person_keeps_no_private_room() {
  let scratch = Scratch::unseeded().await;
  let front = stood(&scratch, OWNER).await;

  registered(&scratch, 8).await;

  let (status, refusal) = post(
    &front,
    "/instructions",
    json!({ "room": 8, "said": { "order": "an item with no room's voice ended." }, "sort": "job" }),
  )
  .await;

  assert_eq!(
    (status, refusal["code"].clone()),
    (StatusCode::NOT_FOUND, json!("private-room-missing"))
  );
  assert_eq!(rows(&scratch, r#"SELECT COUNT(*) FROM "instructions""#, vec![]).await, 0);
}

// Where an instruction row was queued: its agent and room.
async fn queued_at(scratch: &Scratch, queued: &serde_json::Value) -> Vec<String> {
  let id = queued["id"].as_i64().unwrap();

  texts(
    scratch,
    &format!(r#"SELECT "agent" || '|' || "chat_id" FROM "instructions" WHERE "id" = {id}"#),
  )
  .await
}

#[tokio::test]
async fn a_job_status_follows_the_supervisor_that_ordered_its_item_and_never_another_one() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  // Room 7 names agent-b, turned off there, and agent-c, its voice; agent-b answers room 9 as well.
  for room in [7, 9] {
    registered(&scratch, room).await;
  }
  answering(&front, &scratch, OWNER, &[AGENT], &[]).await;
  answering(&front, &scratch, 7, &["agent-b", "agent-c"], &[]).await;
  answering(&front, &scratch, 9, &["agent-b"], &[]).await;
  scratch
    .run(
      r#"INSERT INTO "room_supervisors_off" ("chat_id", "supervisor") VALUES (7, 'agent-b')"#,
      vec![],
    )
    .await;

  let order = |text: &str| json!({ "agentName": "agent-b", "room": 7, "said": { "order": text }, "sort": "job", "kind": text });
  let (_, woken) = post(&front, "/instructions", order("an item agent-b ordered ended.")).await;

  assert_eq!(
    queued_at(&scratch, &woken).await,
    ["agent-b|9"],
    "the orderer is woken where it answers"
  );

  // Once it answers no room at all, the owner's private room is told, in that room's voice.
  scratch
    .run(
      r#"DELETE FROM "room_supervisors" WHERE "chat_id" = 9 AND "supervisor" = 'agent-b'"#,
      vec![],
    )
    .await;

  let (_, owners) = post(&front, "/instructions", order("another item agent-b ordered ended.")).await;

  assert_eq!(queued_at(&scratch, &owners).await, [format!("{AGENT}|{OWNER}")]);

  // Turned on again, it hears the notice in the item's room itself.
  scratch.run(r#"DELETE FROM "room_supervisors_off""#, vec![]).await;

  let (_, own) = post(&front, "/instructions", order("a third item agent-b ordered ended.")).await;

  assert_eq!(queued_at(&scratch, &own).await, ["agent-b|7"]);
  assert_eq!(
    rows(&scratch, r#"SELECT COUNT(*) FROM "instructions" WHERE "agent" = 'agent-c'"#, vec![]).await,
    0,
    "the room's voice never takes a notice its orderer is named on"
  );
}

#[tokio::test]
async fn a_job_status_naming_no_registered_supervisor_goes_to_the_default_one_and_no_other() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  registered(&scratch, 7).await;
  answering(&front, &scratch, OWNER, &[AGENT], &[]).await;
  answering(&front, &scratch, 7, &["agent-b"], &[]).await;

  let (status, queued) = post(
    &front,
    "/instructions",
    json!({ "agentName": "no-such-agent", "room": 7, "said": { "order": "an item ended." }, "sort": "job" }),
  )
  .await;

  assert_eq!(status, StatusCode::CREATED, "{queued}");
  assert_eq!(queued_at(&scratch, &queued).await, [format!("{AGENT}|{OWNER}")]);
  assert_eq!(
    rows(&scratch, r#"SELECT COUNT(*) FROM "instructions" WHERE "agent" = 'agent-b'"#, vec![]).await,
    0
  );
}
