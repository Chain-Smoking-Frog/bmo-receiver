//! What the routes hold a supervisor of one room to (docs/api.md, 「Supervisors」): seated, read,
//! told, watched and sending in that room alone, and nothing kept of it once it is removed.

use std::time::Duration;

use axum::http::StatusCode;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::receiver::wake::agents;
use receiver_ports::agency::Agent;
use serde_json::{Value, json};

use bmo_receiver::chat::conversation::Answering;

use crate::integration::common::Scratch;
use crate::integration::common::queue::{Front, front_of, get, post, put, remove, stood};
use crate::integration::common::units::{AGENT, OWNER, OWNERS_ACCOUNT, owned_by, registration, standing};

const OWN: i64 = -170;
const OTHER: i64 = -171;
const BOUND: &str = "agent-b";

fn bound() -> Agent {
  let mut agent = owned_by(registration(BOUND, "Agent B", vec!["bee"], None), OWNERS_ACCOUNT);

  agent.row.insert("boundRoom".to_owned(), json!(OWN));
  agent
}

// The front with the supervisor of `OWN` registered beside the deployment's agent, both rooms kept.
async fn bench(scratch: &Scratch) -> Front {
  let front = stood(scratch, OWNER).await;

  front
    .standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", vec![], None), bound()]);
  scratch.message(OWN, 1, OWNER).await;
  scratch.message(OTHER, 1, OWNER).await;

  front
}

async fn rows_of(scratch: &Scratch, sql: &str) -> i64 {
  scratch.count(sql, vec![BOUND.into()]).await
}

#[tokio::test]
async fn it_is_seated_in_its_own_room_alone_and_numbered_there_until_it_is_removed() {
  let scratch = Scratch::new().await;
  let front = bench(&scratch).await;
  let seat = json!({ "supervisor": BOUND });
  let numbered = r#"SELECT COUNT(*) FROM "provider_users" WHERE "user_id" = $1"#;

  for (path, body) in [
    (format!("/rooms/{OTHER}/supervisors"), seat.clone()),
    ("/rooms".to_owned(), json!({ "title": "A room", "supervisors": [BOUND] })),
  ] {
    let (status, answer) = post(&front, &path, body).await;

    assert_eq!(
      (status, &answer["code"]),
      (StatusCode::CONFLICT, &json!("room-bound")),
      "{path}: {answer}"
    );
  }

  let (status, answer) =
    put(&front, &format!("/rooms/{OTHER}/supervisors"), json!({ "supervisors": [BOUND] })).await;

  assert_eq!(status, StatusCode::CONFLICT, "{answer}");

  let (status, answer) = post(&front, &format!("/rooms/{OWN}/supervisors"), seat).await;

  assert_eq!(status, StatusCode::OK, "{answer}");
  assert_eq!(rows_of(&scratch, numbered).await, 1);

  for statement in [
    r#"INSERT INTO "room_supervisors_off" ("chat_id", "supervisor") VALUES (-170, $1)"#,
    r#"INSERT INTO "room_windows" ("chat_id", "agent", "open_until") VALUES (-170, $1, 1)"#,
  ] {
    scratch.run(statement, vec![BOUND.into()]).await;
  }

  let watch = json!({ "chat": OWN, "person": "1", "asked": "a", "awaited": "b", "why": "c", "then": "d" });
  let (status, answer) = post(&front, &format!("/supervisors/{BOUND}/watches"), watch.clone()).await;

  assert_eq!(status, StatusCode::CREATED, "{answer}");

  let mut elsewhere = watch;
  elsewhere["chat"] = json!(OTHER);
  let (status, answer) = post(&front, &format!("/supervisors/{BOUND}/watches"), elsewhere).await;

  assert_eq!(status, StatusCode::CONFLICT, "{answer}");

  let (status, answer) = remove(&front, &format!("/supervisors/{BOUND}?forgetBrain=true&force=true")).await;

  assert_eq!(status, StatusCode::NO_CONTENT, "{answer}");

  for left in [
    r#"SELECT COUNT(*) FROM "room_supervisors" WHERE "supervisor" = $1"#,
    r#"SELECT COUNT(*) FROM "room_supervisors_off" WHERE "supervisor" = $1"#,
    r#"SELECT COUNT(*) FROM "room_windows" WHERE "agent" = $1"#,
    r#"SELECT COUNT(*) FROM "answer_watches" WHERE "agent" = $1"#,
  ] {
    assert_eq!(rows_of(&scratch, left).await, 0, "{left}");
  }
}

#[tokio::test]
async fn it_reads_its_own_room_and_that_rooms_folders_alone() {
  let scratch = Scratch::new().await;
  let front = bench(&scratch).await;

  // Its owner is a member of both rooms and an administrator, and neither opens the other room to it.
  for room in [OWN, OTHER] {
    bmo_receiver::accounts::let_in(scratch.db(), room, OWNERS_ACCOUNT, OWNERS_ACCOUNT)
      .await
      .unwrap();
  }

  let (status, acting) = get(&front, &format!("/acting-account?supervisor={BOUND}")).await;

  assert_eq!(status, StatusCode::OK, "{acting}");
  assert_eq!((&acting["room"], &acting["administrator"]), (&json!(OWN), &json!(false)));

  let folders = acting["folders"].as_array().unwrap();
  let own = OWN.to_string();

  assert!(!folders.is_empty(), "{acting}");
  assert!(
    folders.iter().all(|folder| folder.as_str().is_some_and(|path| path.contains(&own))),
    "{acting}"
  );

  let (_, ground) = get(&front, &format!("/acting-ground?supervisor={BOUND}")).await;

  assert_eq!(ground["folders"], acting["folders"]);

  let (status, answer) = get(&front, &format!("/supervisors/{BOUND}/rooms/{OTHER}/messages")).await;

  assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
}

#[tokio::test]
async fn a_call_naming_a_room_not_its_own_is_never_personal() {
  let scratch = Scratch::new().await;
  let front = bench(&scratch).await;
  let sender = 300;

  front.standing.web.linking(sender, OWNERS_ACCOUNT.to_string());

  for (room, personal) in [(OWN, true), (OTHER, false)] {
    front
      .standing
      .taken
      .carrying(Some(Answering::of(room).holding([sender])));

    let (status, answer) = get(&front, &format!("/acting-account?supervisor={BOUND}&room={room}")).await;

    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["personalRound"], json!(personal), "room {room}: {answer}");
  }
}

fn say(agent: &str, room: i64) -> Value {
  json!({
    "asker": { "agentName": agent, "room": room, "by": format!("chat:{room}"), "job": false },
    "tool": "say",
    "input": { "text": "hello" }
  })
}

#[tokio::test]
async fn words_go_neither_from_it_to_another_room_nor_back_to_one_that_asked() {
  let scratch = Scratch::new().await;
  let front = bench(&scratch).await;
  let (status, answer) = post(&front, "/sends", say(BOUND, OTHER)).await;

  assert_eq!(status, StatusCode::OK, "{answer}");
  assert!(answer["refusal"].as_str().is_some_and(|why| why.contains(BOUND)), "{answer}");

  post(&front, &format!("/rooms/{OWN}/supervisors"), json!({ "supervisor": BOUND })).await;

  let mut wanted = say(AGENT, OWN);
  wanted["asker"]["by"] = json!(format!("chat:{OTHER}"));
  wanted["asker"]["agentName"] = Value::Null;
  wanted["input"]["reply"] = json!(true);

  let (_, answer) = post(&front, "/sends", wanted).await;

  assert!(answer["refusal"].as_str().is_some_and(|why| why.contains(BOUND)), "{answer}");
  assert_eq!(scratch.count(r#"SELECT COUNT(*) FROM "instructions""#, vec![]).await, 0);
}

#[tokio::test]
async fn its_jobs_notice_stays_in_its_room_while_it_is_turned_off_there() {
  let scratch = Scratch::new().await;
  let front = bench(&scratch).await;

  post(&front, &format!("/rooms/{OWN}/supervisors"), json!({ "supervisor": BOUND })).await;
  scratch
    .run(
      r#"INSERT INTO "room_supervisors_off" ("chat_id", "supervisor") VALUES (-170, $1)"#,
      vec![BOUND.into()],
    )
    .await;

  let notice = json!({ "said": { "order": "done" }, "sort": "job", "agentName": BOUND, "room": OWN });
  let (status, answer) = post(&front, "/instructions", notice).await;

  assert_eq!(status, StatusCode::CREATED, "{answer}");
  assert_eq!(
    scratch
      .count(r#"SELECT COUNT(*) FROM "instructions" WHERE "chat_id" <> $1"#, vec![OWN.into()])
      .await,
    0
  );
}

#[tokio::test]
async fn one_made_a_moment_ago_is_seated_and_known_though_the_list_was_already_kept() {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let mut standing = standing(scratch.db(), DataRoot::new(data.path()), vec![]);

  standing.receiver = standing.receiver.clone().keeping_agents_for(Duration::from_secs(600));
  standing.agency.registering(vec![registration(AGENT, "Agent A", vec![], None)]);

  let front = front_of(data, standing);
  let receiver = front.receiver();

  scratch.message(OWN, 1, OWNER).await;
  agents::awake(&receiver).await.unwrap();
  front
    .standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", vec![], None), bound()]);

  let (status, answer) =
    post(&front, &format!("/rooms/{OWN}/supervisors"), json!({ "supervisor": BOUND })).await;

  assert_eq!(status, StatusCode::OK, "{answer}");

  let awake = agents::awake(&receiver).await.unwrap();
  let there = agents::named_among(scratch.db(), OWN, &awake).await.unwrap();

  assert_eq!(there.iter().map(|agent| agent.name.as_str()).collect::<Vec<_>>(), [BOUND]);
}

#[tokio::test]
async fn nothing_it_queues_or_is_told_goes_to_another_room() {
  let scratch = Scratch::new().await;
  let front = bench(&scratch).await;
  let told = |room: Option<i64>| json!({ "said": { "order": "news" }, "sort": "note", "agentName": BOUND, "room": room });
  let (status, answer) = post(&front, "/instructions", told(Some(OTHER))).await;

  assert_eq!((status, &answer["code"]), (StatusCode::CONFLICT, &json!("room-bound")), "{answer}");

  let (status, answer) = post(&front, "/instructions", told(None)).await;

  assert_eq!(status, StatusCode::CREATED, "{answer}");
  assert_eq!(
    scratch
      .count(r#"SELECT COUNT(*) FROM "instructions" WHERE "chat_id" <> $1"#, vec![OWN.into()])
      .await,
    0
  );
  assert_eq!(bmo_receiver::accounts::agents_private_room(&front.receiver(), BOUND).await, None);
}
