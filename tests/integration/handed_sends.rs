//! Words handed to the room's supervisor (docs/messages.md, 「Words handed to the room's supervisor」): a send
//! holding words asked in its agent's own round goes straight into the room its round works in only; words for any
//! other room — even one the same agent answers — are handed to that room's supervisor, and a send holding no
//! words goes out in the round; every other — a command at a shell outside any round, an agent outside its round,
//! a job, a spoken talk — is queued as an order for the room's supervisor, and nothing reaches the room on that
//! call.

use std::sync::Arc;

use axum::{
  Router,
  body::{Body, to_bytes},
  extract::Request,
  http::StatusCode,
};
use sea_orm::ConnectionTrait;
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;

use crate::integration::common::Scratch;
use crate::integration::common::alone::alone;
use crate::integration::common::units::{
  ADDRESS, AGENT, OWNER, SENDER, StandInChat, Standing, registration, standing,
};
use bmo_receiver::chat::relays;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::routes::routes;
use bmo_receiver::verbs::asked_sends::shell_asker;
use room_calls::sends::{Act, Asked, SayInput};

const TOKEN: &str = "the-token";
const ROOM: i64 = -100;
const OTHER: i64 = -200;

// A receiver over a scratch database, its rounds standing as working everywhere, reaching one road that holds
// the room, with the default answerer registered. The default answerer answers `ROOM`, the owner's one-to-one;
// the road's other rooms are group rooms nobody answers.
async fn stood() -> (Scratch, Router, Arc<StandInChat>, Standing, TempDir) {
  stood_answering(&[]).await
}

// The same, with each room in `also_answered` the owner's one-to-one too, so the default answerer answers it.
async fn stood_answering(also_answered: &[i64]) -> (Scratch, Router, Arc<StandInChat>, Standing, TempDir) {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let mut road = StandInChat::new("road-a").holding(&[ROOM, OTHER]).owners(OWNER);

  for &room in also_answered {
    road = road.privating(room, OWNER);
  }

  let road = Arc::new(road);
  let standing = standing(scratch.db(), DataRoot::new(data.path()), [road.clone()].to_vec());
  let mut agent = registration(AGENT, SENDER, [ADDRESS].to_vec(), None);

  agent.row.insert("role".to_owned(), json!("chat"));
  standing.agency.registering([agent].to_vec());

  let port = routes(standing.receiver.clone(), TOKEN);

  (scratch, port, road, standing, data)
}

async fn asked(port: &Router, path: &str, body: Value) -> (StatusCode, Value) {
  let request = Request::post(path)
    .header("authorization", format!("Bearer {TOKEN}"))
    .body(Body::from(body.to_string()))
    .unwrap();
  let answer = port.clone().oneshot(request).await.unwrap();
  let status = answer.status();
  let written = to_bytes(answer.into_body(), usize::MAX).await.unwrap();

  (status, serde_json::from_slice(&written).unwrap_or(Value::Null))
}

fn say(asker: Value, text: &str) -> Value {
  json!({ "asker": asker, "tool": "say", "input": { "text": text } })
}

// The orders queued, each its agent, room, sort and words.
async fn orders(scratch: &Scratch) -> Vec<(String, i64, String, String)> {
  let rows = scratch
    .db()
    .query_all(sea_orm::Statement::from_string(
      sea_orm::DbBackend::Postgres,
      r#"SELECT "agent", "chat_id", "sort", "text" FROM "instructions" ORDER BY "id""#,
    ))
    .await
    .unwrap();

  rows
    .iter()
    .map(|row| {
      (
        row.try_get::<String>("", "agent").unwrap(),
        row.try_get::<i64>("", "chat_id").unwrap(),
        row.try_get::<Option<String>>("", "sort").unwrap().unwrap_or_default(),
        row.try_get::<String>("", "text").unwrap(),
      )
    })
    .collect()
}

#[tokio::test]
async fn a_say_a_command_asks_outside_any_round_becomes_an_order_for_the_rooms_supervisor() {
  let Some(_run) = alone(
    module_path!(),
    "a_say_a_command_asks_outside_any_round_becomes_an_order_for_the_rooms_supervisor",
  ) else {
    return;
  };

  // SAFETY: this process runs this one test alone, so no other thread reads the environment.
  unsafe {
    std::env::remove_var("BMO_AGENT_PLACE");
    std::env::remove_var("BMO_RUN_AGENT");
    std::env::remove_var("BMO_TASK_LOCKED");
  }

  let (scratch, port, road, _standing, _data) = stood().await;
  let asker = shell_asker(ROOM, None, None, "room say");

  assert_eq!(asker.agent_name, None, "the test runs outside any agent's round");

  let body = serde_json::to_value(Asked {
    asker,
    act: Act::Say(SayInput {
      chat: None,
      via: None,
      text: "The build is green.".to_owned(),
      reply: false,
      reply_to: None,
    }),
  })
  .unwrap();
  let (status, answer) = asked(&port, "/sends", body).await;

  assert_eq!(status, StatusCode::OK, "{answer:?}");
  assert_eq!(answer["refusal"], Value::Null, "{answer:?}");
  assert!(answer["handed"].as_i64().is_some(), "{answer:?}");
  assert!(
    answer["lines"][0]
      .as_str()
      .is_some_and(|line| line.starts_with(&format!("Handed to {AGENT}"))),
    "{answer:?}"
  );
  assert!(road.sent().is_empty(), "nothing reached the room");

  let orders = orders(&scratch).await;

  assert_eq!(orders.len(), 1, "{orders:?}");

  let (agent, room, sort, text) = &orders[0];

  assert_eq!((agent.as_str(), *room, sort.as_str()), (AGENT, ROOM, "handed"));
  assert_eq!(
    text,
    "a process outside any agent's round, through bmo room say: a line: The build is green."
  );
}

#[tokio::test]
async fn words_asked_in_the_agents_own_round_into_its_room_go_straight_there_and_are_handed_to_none() {
  let (scratch, port, road, standing, _data) = stood().await;
  let round = json!({ "room": ROOM, "agentName": AGENT, "by": format!("chat:{ROOM}") });

  let (status, answer) = asked(&port, "/sends", say(round, "Checking the card now.")).await;

  assert_eq!(status, StatusCode::OK, "{answer:?}");
  assert_eq!(answer["handed"], Value::Null, "{answer:?}");
  assert_eq!(answer["refusal"], Value::Null, "the round's own room takes its words: {answer:?}");
  assert!(road.sent().is_empty(), "the stand-in conversations carry the round, not the road");
  assert!(orders(&scratch).await.is_empty(), "nothing was handed");

  let says = standing.taken.says();

  assert_eq!(says.len(), 1, "{says:?}");
  assert_eq!((says[0].agent.as_str(), says[0].round_chat, says[0].chat_id), (AGENT, ROOM, ROOM));
  assert_eq!(says[0].words, "Checking the card now.", "{says:?}");
}

#[tokio::test]
async fn words_asked_in_a_round_into_another_room_are_handed_to_that_rooms_supervisor_and_nothing_goes_out()
{
  let (scratch, port, road, _standing, _data) = stood().await;
  let round = json!({ "room": OTHER, "agentName": AGENT, "by": format!("chat:{ROOM}") });

  let (status, answer) = asked(&port, "/sends", say(round, "The plan for Saturday stands.")).await;

  assert_eq!(status, StatusCode::OK, "{answer:?}");
  assert_eq!(answer["refusal"], Value::Null, "{answer:?}");
  assert!(answer["handed"].as_i64().is_some(), "{answer:?}");
  assert!(road.sent().is_empty(), "the other room's round writes and reviews the words");

  let orders = orders(&scratch).await;

  assert_eq!(orders.len(), 1, "{orders:?}");
  assert_eq!((orders[0].1, orders[0].2.as_str()), (OTHER, "handed"), "{orders:?}");
  assert!(orders[0].3.contains("a line: The plan for Saturday stands."), "{orders:?}");
}

#[tokio::test]
async fn words_asked_in_a_round_for_another_room_the_same_agent_answers_are_handed_to_its_own_session() {
  let (scratch, port, road, standing, _data) = stood_answering(&[OTHER]).await;
  let round = json!({ "room": OTHER, "agentName": AGENT, "by": format!("chat:{ROOM}") });

  let (status, answer) = asked(&port, "/sends", say(round, "Take the Saturday plan and tell him.")).await;

  assert_eq!(status, StatusCode::OK, "{answer:?}");
  assert_eq!(answer["refusal"], Value::Null, "{answer:?}");
  assert!(
    answer["handed"].as_i64().is_some(),
    "the same agent answering both rooms sends nothing straight: {answer:?}"
  );
  assert!(road.sent().is_empty(), "nothing went out on the road");
  assert!(standing.taken.says().is_empty(), "the words did not go straight into the other room");

  let orders = orders(&scratch).await;

  assert_eq!(orders.len(), 1, "{orders:?}");

  let (agent, room, sort, text) = &orders[0];

  assert_eq!((agent.as_str(), *room, sort.as_str()), (AGENT, OTHER, "handed"), "{orders:?}");
  assert!(
    text.contains(&format!("{AGENT}, from its round in chat {ROOM}")),
    "the order names the room the round worked in: {text}"
  );
  assert!(text.contains("a line: Take the Saturday plan and tell him."), "{text}");
}

#[tokio::test]
async fn a_caption_in_the_agents_own_round_goes_straight_there_and_what_holds_no_words_is_carried() {
  let (scratch, port, road, standing, _data) = stood().await;
  let round = json!({ "room": ROOM, "agentName": AGENT, "by": format!("chat:{ROOM}") });
  let photo = json!({
    "asker": round,
    "tool": "photo",
    "input": { "pictures": [{ "url": "https://example.com/a.png" }], "caption": "Here is the chart." },
  });

  let (status, answer) = asked(&port, "/sends", photo).await;

  assert_eq!(status, StatusCode::OK, "{answer:?}");
  assert_eq!(
    answer["refusal"],
    Value::Null,
    "the round's own caption goes with its picture: {answer:?}"
  );
  assert!(road.sent().is_empty(), "the stand-in conversations carry the round, not the road");

  let says = standing.taken.says();

  assert_eq!(says.len(), 1, "{says:?}");
  assert_eq!(says[0].words, "Here is the chart.", "the caption is the words the round said");

  let sticker = json!({ "asker": round, "tool": "sticker", "input": { "emoji": "👍" } });
  let (status, answer) = asked(&port, "/sends", sticker).await;

  assert_eq!(status, StatusCode::OK, "{answer:?}");
  assert_eq!(answer["handed"], Value::Null, "{answer:?}");
  assert!(orders(&scratch).await.is_empty(), "nothing was handed");
  assert!(
    road.sent().iter().all(|sent| sent.room_id == ROOM),
    "a send of no words is carried in its round"
  );
}

#[tokio::test]
async fn a_line_handed_with_an_answer_wanted_relays_nothing_until_its_round_sends() {
  let (scratch, port, _road, _standing, _data) = stood().await;
  let round = json!({ "room": OTHER, "agentName": AGENT, "by": format!("chat:{ROOM}") });
  let body =
    json!({ "asker": round, "tool": "say", "input": { "text": "Is Saturday still on?", "reply": true } });

  let (status, answer) = asked(&port, "/sends", body).await;

  assert_eq!(status, StatusCode::OK, "{answer:?}");

  let order = answer["handed"].as_i64().unwrap();
  let waiting = |scratch: &Scratch| {
    let db = scratch.db().clone();

    async move {
      db.query_all(sea_orm::Statement::from_string(
        sea_orm::DbBackend::Postgres,
        format!(r#"SELECT "reply_to", "order_id" FROM "say_relays" WHERE "chat_id" = {OTHER}"#),
      ))
      .await
      .unwrap()
      .iter()
      .map(|row| {
        (
          row.try_get::<i64>("", "reply_to").unwrap(),
          row.try_get::<Option<i64>>("", "order_id").unwrap(),
        )
      })
      .collect::<Vec<_>>()
    }
  };

  assert_eq!(waiting(&scratch).await, [(ROOM, Some(order))].to_vec(), "the relay waits on the order");

  relays::arm(scratch.db(), OTHER, &[order]).await.unwrap();

  assert_eq!(
    waiting(&scratch).await,
    [(ROOM, None)].to_vec(),
    "the round that sent it armed the relay"
  );
}

#[tokio::test]
async fn a_jobs_send_is_handed_even_while_the_round_works() {
  let (scratch, port, road, _standing, _data) = stood().await;
  let job = json!({ "room": ROOM, "agentName": AGENT, "by": format!("chat:{ROOM}"), "job": true, "from": "bmo pin" });
  let body = json!({ "asker": job, "tool": "pin", "input": { "message": 7 } });

  let (status, answer) = asked(&port, "/sends", body).await;

  assert_eq!(status, StatusCode::OK, "{answer:?}");
  assert!(answer["handed"].as_i64().is_some(), "{answer:?}");
  assert!(road.sent().is_empty(), "nothing reached the room");

  let text = &orders(&scratch).await[0].3;

  assert!(text.contains("a job's run, through bmo pin"), "{text}");
  assert!(text.contains("the send tool's pin entry, asked with:"), "{text}");
  assert!(text.contains("\"message\":7"), "{text}");
}

#[tokio::test]
async fn a_spoken_talk_is_handed_as_its_words_wherever_it_is_asked() {
  let (scratch, port, road, standing, _data) = stood().await;
  let speak = |asker: Value| {
    json!({
      "asker": asker,
      "tool": "talk",
      "input": { "voice": "voice-a", "text": "Three items closed.", "spoken": "Three items closed, spoken." },
    })
  };
  let round = json!({ "room": ROOM, "agentName": AGENT, "by": format!("chat:{ROOM}") });

  let (status, answer) = asked(&port, "/sends", speak(round)).await;

  assert_eq!(status, StatusCode::OK, "{answer:?}");
  assert!(
    answer["handed"].as_i64().is_some(),
    "a spoken talk is asked by its words alone and goes to the room's supervisor: {answer:?}"
  );

  standing.taken.standing_idle();

  let (status, answer) = asked(&port, "/sends", speak(json!({ "room": ROOM, "from": "bmo talk" }))).await;

  assert_eq!(status, StatusCode::OK, "{answer:?}");
  assert!(answer["handed"].as_i64().is_some(), "{answer:?}");
  assert!(road.sent().is_empty(), "nothing was synthesised or sent");

  let text = &orders(&scratch).await[0].3;

  assert!(text.contains("a voice note in the voice voice-a"), "{text}");
  assert!(text.contains("Its written words, what the room reads: Three items closed."), "{text}");
  assert!(
    text.contains("Its spoken words, what the voice says: Three items closed, spoken."),
    "{text}"
  );
}
