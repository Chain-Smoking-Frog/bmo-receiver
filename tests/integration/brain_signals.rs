//! What the brain is told happened (`docs/receiver.md`, 「What the brain is told happened」), and an instruction
//! queued once for good (`docs/api.md`, 「Instructions」).

use std::sync::atomic::Ordering;

use axum::http::StatusCode;
use serde_json::{Value, json};

use bmo_receiver::brain_signals::pass;
use bmo_receiver::now_ms;
use bmo_receiver::receiver::rows::save_message;
use receiver_ports::brain::{Signal, SignalSubject};

use crate::integration::common::Scratch;
use crate::integration::common::helpers::inbound;
use crate::integration::common::queue::{Front, post, stood};
use crate::integration::common::units::{AGENT, OWNER, registration};

fn subject(kind: &'static str, key: &str) -> SignalSubject {
  SignalSubject {
    kind,
    key: key.to_owned(),
  }
}

async fn told(front: &Front) -> Vec<Signal> {
  pass(&front.standing.receiver, None).await.unwrap();
  std::mem::take(&mut *front.standing.brain.signals.lock().unwrap())
}

async fn queued(front: &Front, body: Value) -> i64 {
  let (status, answered) = post(front, "/instructions", body).await;

  assert_eq!(status, StatusCode::CREATED, "{answered}");
  answered["id"].as_i64().unwrap()
}

#[tokio::test]
async fn a_message_is_told_once_however_often_it_is_read_and_waits_while_the_brain_is_down() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;
  let first = inbound(7, 1, 55, "hello");

  save_message(scratch.db(), &first, None, None).await.unwrap();
  save_message(scratch.db(), &first, None, None).await.unwrap();
  save_message(scratch.db(), &inbound(7, 2, OWNER, "said by the agent"), Some(AGENT), None)
    .await
    .unwrap();

  front.standing.brain.down.store(true, Ordering::SeqCst);
  assert!(pass(&front.standing.receiver, None).await.is_err());
  front.standing.brain.down.store(false, Ordering::SeqCst);

  let signals = told(&front).await;
  let said: Vec<_> = signals.iter().map(|one| (one.subjects.clone(), one.agent.clone(), one.at)).collect();

  assert!(signals.iter().all(|one| one.event == "spoken"));
  assert_eq!(
    said,
    [
      (vec![subject("room", "7"), subject("person", "55")], None, first.sent_at),
      (
        vec![subject("room", "7"), subject("person", &OWNER.to_string())],
        Some(AGENT.to_owned()),
        inbound(7, 2, OWNER, "").sent_at
      ),
    ]
  );
  assert_eq!(told(&front).await, []);
}

#[tokio::test]
async fn a_jobs_end_and_a_calls_end_are_told_and_a_repeated_instruction_tells_nothing() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  front
    .standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", ["a"].to_vec(), None)]);

  let ended = json!({
    "said": { "order": "the job ended." }, "sort": "job", "kind": "job-ended:12",
    "events": ["job-ended:#12", "queue-changed"], "run": 31,
  });
  let finished = json!({ "said": { "fact": { "use": "u-1" } }, "sort": "use-ended" });

  queued(&front, ended.clone()).await;
  queued(&front, ended).await;
  queued(&front, finished).await;

  let signals = told(&front).await;
  let said: Vec<_> = signals
    .iter()
    .map(|one| (one.event.as_str(), one.subjects.clone(), one.agent.as_deref()))
    .collect();

  assert_eq!(
    said,
    [("job-ended", vec![subject("item", "12")], None), ("use-ended", vec![], Some(AGENT))]
  );
  assert_eq!(signals[0].id, "job-ended:12:31");
}

#[tokio::test]
async fn a_deployment_since_the_first_pass_is_told_once_under_its_repository() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;
  let roots = tempfile::tempdir().unwrap();
  let deploy = |unit: &str, at: i64| {
    let folder = roots.path().join(format!("bmo-{unit}"));

    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("deployed.json"), json!({ "at": at, "commit": "c" }).to_string()).unwrap();
  };
  let signals = || std::mem::take(&mut *front.standing.brain.signals.lock().unwrap());

  deploy("note", 1_000);
  pass(&front.standing.receiver, Some(roots.path())).await.unwrap();
  assert_eq!(signals(), [], "a deployment from before the first pass is no news");

  let at = now_ms() + 1;

  deploy("mail", at);
  pass(&front.standing.receiver, Some(roots.path())).await.unwrap();
  pass(&front.standing.receiver, Some(roots.path())).await.unwrap();

  assert_eq!(
    signals(),
    [Signal {
      id: format!("deployed:bmo-mail:{at}"),
      event: "deployed".to_owned(),
      subjects: vec![subject("repository", "bmo-mail")],
      at,
      agent: None,
    }]
  );
}

#[tokio::test]
async fn a_kind_queued_once_answers_its_first_row_delivered_or_not_and_in_a_removed_room_too() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  front
    .standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", ["a"].to_vec(), None)]);

  let due = |room: i64, words: &str| {
    json!({
      "room": room, "said": { "order": words }, "sort": "reminder", "publisher": "brain",
      "kind": format!("schedule:{room}:1:0"), "once": true,
    })
  };

  for room in [OWNER, 9] {
    let first = queued(&front, due(room, "late: a minute")).await;

    scratch
      .run(r#"UPDATE "instructions" SET "delivered_at" = 1 WHERE "id" = $1"#, vec![first.into()])
      .await;

    assert_eq!(queued(&front, due(room, "late: an hour")).await, first, "room {room}");
  }

  let (status, refused) = post(
    &front,
    "/instructions",
    json!({ "said": { "order": "no kind." }, "sort": "reminder", "publisher": "brain", "once": true }),
  )
  .await;

  assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
}
