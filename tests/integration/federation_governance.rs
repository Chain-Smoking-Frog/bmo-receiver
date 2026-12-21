//! A federated room's supervisors and governance (docs/federation.md): who comes in with whom and what it may
//! send, and each change its owner, admins and members make, with what it refuses and what it does on both sides.

use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::http::StatusCode;
use bmo_receiver::routes::routes;
use room_calls::sends::{Act, Asked, Asker, StickerInput};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::integration::common::federation::*;
use crate::integration::common::queue::{TOKEN, as_console};
use crate::integration::common::units::{Woken, owned_by, registration};

const HOSTS_AGENT: &str = "agent-a";
const GUESTS_AGENT: &str = "agent-b";

async fn pair() -> (Server, Server, i64, i64) {
  let (host, guest) = (server().await, server().await);
  for (on, name, account) in [(&host, HOSTS_AGENT, HOSTS), (&guest, GUESTS_AGENT, GUESTS)] {
    let own = owned_by(registration(name, name, vec![], None), account);
    on.standing.agency.registering(vec![own]);
  }
  let room = made(&host).await;
  let there = joined(&guest, &invited(&host, room).await).await;
  settled(&host, &guest).await;

  (host, guest, room, there)
}

// Both sides' waiting events sent.
async fn settled(host: &Server, guest: &Server) {
  for _ in 0..2 {
    guest.delivers().await;
    host.delivers().await;
  }
}

// A change under `/rooms/{room}/federation` by `account`, and the status and code it answers.
async fn changed(
  on: &Server,
  room: i64,
  account: i64,
  (method, path): (&str, &str),
  mut body: Value,
) -> (StatusCode, Value) {
  body["by"] = json!(account);
  let path = format!("/rooms/{room}/federation{path}?by={account}");
  let (status, answer) = asked(on, method, &path, "application/json", body.to_string()).await;

  (status, answer["code"].clone())
}

fn denied() -> (StatusCode, Value) {
  (StatusCode::FORBIDDEN, json!("federation-denied"))
}

fn made_it() -> (StatusCode, Value) {
  (StatusCode::NO_CONTENT, Value::Null)
}

async fn view(on: &Server, room: i64) -> Value {
  let path = format!("/rooms/{room}/federation");
  let (status, answer) = asked(on, "GET", &path, "application/json", String::new()).await;
  assert_eq!(status, StatusCode::OK, "{answer}");

  answer
}

fn member<'a>(view: &'a Value, user: &str) -> Option<&'a Value> {
  view["members"].as_array().unwrap().iter().find(|member| member["user"] == user)
}

// The guest's supervisor sends a sticker to the room from its own round there.
async fn sticker(guest: &Server, room: i64) -> Value {
  let asker = Asker {
    room: Some(room),
    agent_name: Some(GUESTS_AGENT.to_owned()),
    by: Some(format!("chat:{room}")),
    ..Asker::default()
  };
  let act = Act::Sticker(serde_json::from_value::<StickerInput>(json!({ "emoji": "👍" })).unwrap());
  let request = Request::post("/sends")
    .header("authorization", format!("Bearer {TOKEN}"))
    .body(Body::from(serde_json::to_string(&Asked { asker, act }).unwrap()))
    .unwrap();
  let answer = routes(guest.receiver.clone(), as_console(TOKEN)).oneshot(request).await.unwrap();
  let bytes = to_bytes(answer.into_body(), usize::MAX).await.unwrap();

  serde_json::from_slice(&bytes).unwrap()
}

fn woken_for(on: &Server, room: i64, message: i64) -> bool {
  on.standing.waking.woken().iter().any(|woken| {
    matches!(woken, Woken::Words { chat_id, message_id, .. } if (*chat_id, *message_id) == (room, message))
  })
}

#[tokio::test]
async fn each_account_brings_its_supervisor_which_is_held_to_the_rooms_limits() {
  let (host, guest, room, there) = pair().await;
  let guests = guest.account(GUESTS).to_string();
  let supervisor = format!("@{GUESTS_AGENT}-agent:{}", guest.name);
  let seen = view(&host, room).await;
  assert_eq!(member(&seen, &supervisor).unwrap()["sponsor"], json!(guests), "{seen}");
  let named = format!(r#"SELECT count(*) AS "n" FROM "room_supervisors" WHERE "chat_id" = {there}"#);
  assert_eq!(counted(&guest, named).await, 1);

  // An invite grants no tools.
  let refused = sticker(&guest, there).await;
  assert!(refused["refusal"].as_str().is_some_and(|why| why.contains("not permit")), "{refused}");
  let grants = format!("/grants/{guests}");
  let permissions = json!({ "permissions": ["read", "write", "bring_supervisor", "supervisor_tools"] });
  assert_eq!(changed(&host, room, HOSTS, ("PUT", &grants), permissions).await, made_it());
  settled(&host, &guest).await;

  // Another server's supervisor wakes nobody until the room's supervisors answer each other.
  let said = sticker(&guest, there).await;
  assert!(said["refusal"].is_null(), "{said}");
  settled(&host, &guest).await;
  let heard = lines(&host, room).await.last().unwrap().0;
  assert_eq!(texts(&host, room).await, ["👍"]);
  assert!(!woken_for(&host, room, heard), "{:?}", host.standing.waking.woken());
  let settings = json!({ "supervisors_answer_each_other": true });
  assert_eq!(changed(&host, room, HOSTS, ("PUT", "/settings"), settings).await, made_it());
  settled(&host, &guest).await;
  sticker(&guest, there).await;
  settled(&host, &guest).await;
  let heard = lines(&host, room).await.last().unwrap().0;
  assert!(woken_for(&host, room, heard), "{:?}", host.standing.waking.woken());

  // Past the room's limit its words stay where they were written.
  let settings = json!({ "supervisor_messages_per_10min": 2 });
  assert_eq!(changed(&host, room, HOSTS, ("PUT", "/settings"), settings).await, made_it());
  settled(&host, &guest).await;
  sticker(&guest, there).await;
  settled(&host, &guest).await;
  assert_eq!(texts(&host, room).await.len(), 2);
  let undelivered = r#"SELECT count(*) AS "n" FROM "message_undelivered"
    WHERE "code" = 'federation-supervisor-limit'"#;
  assert_eq!(counted(&guest, undelivered.to_owned()).await, 1);
}

#[tokio::test]
async fn a_change_is_made_by_those_who_may_and_reaches_both_sides() {
  let (host, guest, room, there) = pair().await;
  let (hosts, guests) = (host.account(HOSTS).to_string(), guest.account(GUESTS).to_string());
  let admin = format!("/admins/{guests}");

  let invites = format!("/rooms/{room}/federation/invites?by={HOSTS}");
  let body = json!({ "by": HOSTS }).to_string();
  let (_, unspent) = asked(&host, "POST", &invites, "application/json", body).await;
  let unspent = format!("/invites/{}", unspent["tokenId"].as_str().unwrap());

  // A member changes nothing of the room.
  for change in [
    (("DELETE", unspent.as_str()), json!({})),
    (("PUT", "/settings"), json!({ "title": "Mine" })),
    (("PUT", admin.as_str()), json!({})),
    (("DELETE", admin.as_str()), json!({})),
    (("PUT", &format!("/grants/{hosts}")), json!({ "permissions": [] })),
    (("POST", "/kicks"), json!({ "user": hosts })),
    (("POST", "/ownership"), json!({ "to": guests })),
    (("POST", "/ownership/accept"), json!({})),
    (("POST", "/votes"), json!({ "candidate": guests })),
  ] {
    assert_eq!(changed(&guest, there, GUESTS, change.0, change.1).await, denied(), "{}", change.0.1);
  }
  // The owner neither leaves nor is taken out.
  assert_eq!(changed(&host, room, HOSTS, ("POST", "/leave"), json!({})).await, denied());
  let path = format!("/rooms/{room}/accounts/{HOSTS}?by={HOSTS}");
  let (status, _) = asked(&host, "DELETE", &path, "application/json", String::new()).await;
  assert_eq!(status, StatusCode::FORBIDDEN);

  assert_eq!(
    changed(&host, room, HOSTS, ("PUT", "/settings"), json!({ "title": "Renamed" })).await,
    made_it()
  );
  assert_eq!(changed(&host, room, HOSTS, ("PUT", &admin), json!({})).await, made_it());
  settled(&host, &guest).await;
  assert_eq!(view(&guest, there).await["admins"], json!([guests]));
  let title = format!(
    r#"SELECT count(*) AS "n" FROM "chat_titles" WHERE "chat_id" = {there} AND "title" = 'Renamed'"#
  );
  assert_eq!(counted(&guest, title).await, 1);
  assert_eq!(changed(&host, room, HOSTS, ("DELETE", &admin), json!({})).await, made_it());
  settled(&host, &guest).await;
  assert_eq!(view(&guest, there).await["admins"], json!([]));

  // A code taken back lets nobody in.
  let path = format!("/rooms/{room}/federation/invites?by={HOSTS}");
  let body = json!({ "by": HOSTS }).to_string();
  let (_, invite) = asked(&host, "POST", &path, "application/json", body).await;
  let token = format!("/invites/{}", invite["tokenId"].as_str().unwrap());
  assert_eq!(changed(&host, room, HOSTS, ("DELETE", &token), json!({})).await, made_it());
  settled(&host, &guest).await;
  let other = server().await;
  let body = json!({ "account": GUESTS, "code": invite["code"] }).to_string();
  let path = format!("/federation/joins?by={GUESTS}");
  let (status, _) = asked(&other, "POST", &path, "application/json", body).await;
  assert_eq!(status, StatusCode::BAD_GATEWAY);

  // The ownership handed over and taken up, then back.
  assert_eq!(
    changed(&host, room, HOSTS, ("POST", "/ownership"), json!({ "to": guests })).await,
    made_it()
  );
  settled(&host, &guest).await;
  assert_eq!(view(&guest, there).await["transfer"]["to"], json!(guests));
  assert_eq!(
    changed(&guest, there, GUESTS, ("POST", "/ownership/accept"), json!({})).await,
    made_it()
  );
  settled(&host, &guest).await;
  assert_eq!(view(&host, room).await["owner"], json!(guests));

  // Put out by the new owner, the old one's account and supervisor leave the room as it is kept there.
  assert_eq!(
    changed(&guest, there, GUESTS, ("POST", "/kicks"), json!({ "user": hosts })).await,
    made_it()
  );
  settled(&host, &guest).await;
  let standing = format!(
    r#"SELECT count(*) AS "n" FROM "room_accounts" WHERE "chat_id" = {room} AND "left_at" IS NULL"#
  );
  assert_eq!(counted(&host, standing).await, 0);
  let named = format!(r#"SELECT count(*) AS "n" FROM "room_supervisors" WHERE "chat_id" = {room}"#);
  assert_eq!(counted(&host, named).await, 0);
}

#[tokio::test]
async fn a_member_takes_back_the_invite_it_issued() {
  let (host, guest, room, there) = pair().await;
  let guests = guest.account(GUESTS).to_string();
  let grants = format!("/grants/{guests}");
  let permissions = json!({ "permissions": ["read", "write", "invite"] });
  assert_eq!(changed(&host, room, HOSTS, ("PUT", &grants), permissions).await, made_it());
  settled(&host, &guest).await;

  let path = format!("/rooms/{there}/federation/invites?by={GUESTS}");
  let body = json!({ "by": GUESTS, "grants": ["read"] }).to_string();
  let (status, invite) = asked(&guest, "POST", &path, "application/json", body).await;
  assert!(status.is_success(), "{status} {invite}");
  let token = format!("/invites/{}", invite["tokenId"].as_str().unwrap());

  assert_eq!(changed(&guest, there, GUESTS, ("DELETE", &token), json!({})).await, made_it());
}

#[tokio::test]
async fn a_member_who_leaves_is_gone_from_both_sides() {
  let (host, guest, room, there) = pair().await;
  let guests = guest.account(GUESTS).to_string();

  assert_eq!(changed(&guest, there, GUESTS, ("POST", "/leave"), json!({})).await, made_it());
  settled(&host, &guest).await;

  let seen = view(&host, room).await;
  assert!(member(&seen, &guests).is_none(), "{seen}");
  assert_eq!(seen["servers"], json!([host.name]));
}

#[tokio::test]
async fn an_account_taken_out_of_the_room_leaves_it_for_every_server() {
  let (host, guest, room, there) = pair().await;
  let guests = guest.account(GUESTS).to_string();

  let path = format!("/rooms/{there}/accounts/{GUESTS}?by={GUESTS}");
  let (status, answer) = asked(&guest, "DELETE", &path, "application/json", String::new()).await;
  assert_eq!(status, StatusCode::NO_CONTENT, "{answer}");
  settled(&host, &guest).await;

  let seen = view(&host, room).await;
  assert!(member(&seen, &guests).is_none(), "{seen}");
  assert_eq!(seen["servers"], json!([host.name]));
  let named = format!(r#"SELECT count(*) AS "n" FROM "room_supervisors" WHERE "chat_id" = {there}"#);
  assert_eq!(counted(&guest, named).await, 0);
}
