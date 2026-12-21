//! A federated room as its people use it (docs/federation.md): made on one server, come into on another with a
//! code, talked in from both, with each side's words, files, names and deletions reaching the other.

use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::http::StatusCode;
use bmo_receiver::federation::{intake, store};
use bmo_receiver::routes::routes;
use federation::events::{JoinContent, Kind};
use federation::ids::UserId;
use room_calls::sends::{Act, Asked, Asker, StickerInput};
use sea_orm::ConnectionTrait;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::integration::common::federation::{Server, server};
use crate::integration::common::queue::{TOKEN, as_console};
use crate::integration::common::units::{AGENT, Woken, registration};

const HOSTS: i64 = 2;
const GUESTS: i64 = 3;

// One request to a server's routes under the console relay's credential, for the account `by` where one is named.
async fn asked(on: &Server, method: &str, path: &str, kind: &str, body: String) -> (StatusCode, Value) {
  let by = path.split_once("?by=").map(|(_, by)| by).unwrap_or_default();
  let request = Request::builder()
    .method(method)
    .uri(path)
    .header("authorization", format!("Bearer {TOKEN}"))
    .header("content-type", kind)
    .header("owner-key", by)
    .body(Body::from(body))
    .unwrap();
  let answer = routes(on.receiver.clone(), as_console(TOKEN)).oneshot(request).await.unwrap();
  let status = answer.status();
  let bytes = to_bytes(answer.into_body(), usize::MAX).await.unwrap();

  (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

// Acting for the account the body names, as the relay's `Owner-Key` says.
async fn post(on: &Server, path: &str, body: Value) -> (StatusCode, Value) {
  let by = body["account"].as_i64().or_else(|| body["by"].as_i64());
  let path = by.map_or_else(|| path.to_owned(), |by| format!("{path}?by={by}"));

  asked(on, "POST", &path, "application/json", body.to_string()).await
}

async fn made(host: &Server) -> i64 {
  let (status, answer) =
    post(host, "/federation/rooms", json!({ "account": HOSTS, "title": "Shared" })).await;
  assert_eq!(status, StatusCode::CREATED, "{answer}");

  answer["room"].as_i64().unwrap()
}

async fn invited(host: &Server, room: i64) -> String {
  let path = format!("/rooms/{room}/federation/invites");
  let (status, answer) = post(host, &path, json!({ "by": HOSTS })).await;
  assert_eq!(status, StatusCode::CREATED, "{answer}");

  answer["code"].as_str().unwrap().to_owned()
}

async fn joined(guest: &Server, code: &str) -> i64 {
  let (status, answer) = post(guest, "/federation/joins", json!({ "account": GUESTS, "code": code })).await;
  assert_eq!(status, StatusCode::CREATED, "{answer}");

  answer["room"].as_i64().unwrap()
}

async fn says(on: &Server, room: i64, account: i64, text: &str) -> i64 {
  let path = format!("/rooms/{room}/words");
  let body = json!({ "account": account, "name": format!("Person {account}"), "text": text });
  let (status, answer) = post(on, &path, body).await;
  assert_eq!(status, StatusCode::CREATED, "{answer}");
  on.delivers().await;

  answer["id"].as_i64().unwrap()
}

// The room's standing messages, oldest first: each its number, its sender's number and its words.
async fn lines(on: &Server, room: i64) -> Vec<(i64, i64, String)> {
  let sql = format!(
    r#"SELECT "message_id", "sender_id", "text" FROM "messages"
       WHERE "chat_id" = {room} AND "deleted_at" IS NULL ORDER BY "rowid""#
  );
  bmo_receiver::store::all(on.receiver.db(), &sql, vec![])
    .await
    .unwrap()
    .into_iter()
    .map(|row| {
      (
        row.try_get("", "message_id").unwrap(),
        row.try_get("", "sender_id").unwrap(),
        row.try_get("", "text").unwrap(),
      )
    })
    .collect()
}

async fn texts(on: &Server, room: i64) -> Vec<String> {
  lines(on, room).await.into_iter().map(|line| line.2).collect()
}

async fn counted(on: &Server, sql: String) -> i64 {
  let row = bmo_receiver::store::one(on.receiver.db(), &sql, vec![]).await.unwrap();

  row.unwrap().try_get("", "n").unwrap()
}

#[tokio::test]
async fn a_guest_comes_in_with_a_code_and_reads_what_was_said_before() {
  let (host, guest) = (server().await, server().await);
  let room = made(&host).await;
  says(&host, room, HOSTS, "before you came").await;
  says(&host, room, HOSTS, "and this").await;

  let there = joined(&guest, &invited(&host, room).await).await;
  assert_eq!(texts(&guest, there).await, ["before you came", "and this"]);
  let (status, rooms) =
    asked(&guest, "GET", &format!("/accounts/{GUESTS}/rooms"), "application/json", String::new()).await;
  assert_eq!(status, StatusCode::OK);
  assert!(rooms.to_string().contains(&there.to_string()), "{rooms}");
  let title = format!(
    r#"SELECT count(*) AS "n" FROM "chat_titles" WHERE "chat_id" = {there} AND "title" = 'Shared'"#
  );
  assert_eq!(counted(&guest, title).await, 1);

  // The other server's person stands under a number of their own, by the name they offered.
  let remote = lines(&guest, there).await[0].1;
  says(&guest, there, GUESTS, "hello").await;
  assert_ne!(remote, lines(&guest, there).await[2].1);
  assert_eq!(texts(&host, room).await, ["before you came", "and this", "hello"]);
  let named = format!(r#"SELECT count(*) AS "n" FROM "people_names" WHERE "sender_id" = {remote}"#);
  assert_eq!(counted(&guest, named).await, 1);

  // An account names no other as the one to make a room for.
  let body = json!({ "account": HOSTS, "title": "Theirs" }).to_string();
  let path = format!("/federation/rooms?by={GUESTS}");
  let (status, _) = asked(&guest, "POST", &path, "application/json", body).await;
  assert_eq!(status, StatusCode::FORBIDDEN);

  // Removed here, the room stays one this server is in, and a code shows it again.
  let path = format!("/rooms/{there}?by={HOSTS}");
  asked(&guest, "DELETE", &path, "application/json", String::new()).await;
  let kept = r#"SELECT count(*) AS "n" FROM "federation_rooms""#.to_owned();
  assert_eq!(counted(&guest, kept).await, 1);

  // A second join on the same code changes nothing; a member with no right to invite is refused.
  assert_eq!(joined(&guest, &invited(&host, room).await).await, there);
  let path = format!("/rooms/{there}/federation/invites");
  let (status, answer) = post(&guest, &path, json!({ "by": GUESTS })).await;
  assert_eq!((status, &answer["code"]), (StatusCode::FORBIDDEN, &json!("federation-denied")));
  let (status, _) = post(&guest, "/federation/joins", json!({ "account": GUESTS, "code": "none" })).await;
  assert_eq!(status, StatusCode::BAD_REQUEST);
  let path = format!("/rooms/{there}/providers");
  let body = json!({ "providers": ["record"] }).to_string();
  let (status, answer) = asked(&guest, "PUT", &path, "application/json", body).await;
  assert_eq!(answer["code"], "providers-fixed", "{status}");
}

#[tokio::test]
async fn words_wake_the_hosts_supervisor_and_its_answer_reaches_the_guest() {
  let (host, guest) = (server().await, server().await);
  host.standing.agency.registering(vec![registration(AGENT, "Agent A", vec![], None)]);
  let room = made(&host).await;
  let there = joined(&guest, &invited(&host, room).await).await;

  // The supervisor's own coming in is put in by hand: the room has it as its person's.
  let federated = store::room_of(host.receiver.db(), room).await.unwrap().unwrap();
  let supervisor = UserId::supervisor(AGENT, host.name.clone()).unwrap();
  let content = JoinContent {
    keys: host.federation().keys().unwrap().current().public(),
    token: None,
    owner: Some(host.account(HOSTS)),
  };
  let content = serde_json::to_value(content).unwrap();
  intake::emit(host.receiver.db(), host.federation(), federated, supervisor, Kind::Join, content)
    .await
    .unwrap();
  let designated =
    format!(r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ({room}, '{AGENT}')"#);
  host.receiver.db().execute_unprepared(&designated).await.unwrap();
  host.delivers().await;

  says(&guest, there, GUESTS, "are you there").await;
  let heard = lines(&host, room).await.last().unwrap().0;
  let woken = host.standing.waking.woken();
  assert!(
    woken.iter().any(|woken| matches!(woken, Woken::Words { chat_id, message_id, .. } if (*chat_id, *message_id) == (room, heard))),
    "{woken:?}"
  );

  let asker = Asker {
    room: Some(room),
    agent_name: Some(AGENT.to_owned()),
    by: Some(format!("chat:{room}")),
    ..Asker::default()
  };
  // A sticker is kept in the record by the receiver itself; a round's words go through a runner, stood in here.
  let act = Act::Sticker(serde_json::from_value::<StickerInput>(json!({ "emoji": "👍" })).unwrap());
  let request = Request::post("/sends")
    .header("authorization", format!("Bearer {TOKEN}"))
    .body(Body::from(serde_json::to_string(&Asked { asker, act }).unwrap()))
    .unwrap();
  let answer = routes(host.receiver.clone(), as_console(TOKEN)).oneshot(request).await.unwrap();
  let status = answer.status();
  let said = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
  assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&said));
  host.delivers().await;
  assert!(
    texts(&guest, there).await.iter().any(|text| text == "👍"),
    "{}",
    String::from_utf8_lossy(&said)
  );
}

#[tokio::test]
async fn files_names_and_deletions_reach_the_other_server_and_the_room_reads_external() {
  let (host, guest) = (server().await, server().await);
  let room = made(&host).await;
  let there = joined(&guest, &invited(&host, room).await).await;
  // The guest's own profile reaches the host.
  guest.delivers().await;

  let form = format!(
    "--own\r\ncontent-disposition: form-data; name=\"account\"\r\n\r\n{HOSTS}\r\n\
     --own\r\ncontent-disposition: form-data; name=\"name\"\r\n\r\nHost\r\n\
     --own\r\ncontent-type: text/plain\r\ncontent-disposition: form-data; name=\"file\"; filename=\"notes.txt\"\r\n\r\n\
     what the file says\r\n--own--\r\n"
  );
  let path = format!("/rooms/{room}/word-files");
  let (status, answer) = asked(&host, "POST", &path, "multipart/form-data; boundary=own", form).await;
  assert_eq!(status, StatusCode::OK, "{answer}");
  host.delivers().await;
  let filed = format!(
    r#"SELECT count(*) AS "n" FROM "collected_items" WHERE "chat_id" = {there} AND "stored_path" LIKE '%notes%'"#
  );
  assert_eq!(counted(&guest, filed).await, 1);
  let sealed = std::fs::read_dir(host.data.path().join("federation/media"))
    .unwrap()
    .next()
    .unwrap()
    .unwrap();
  let blob = std::fs::read(sealed.path()).unwrap();
  assert!(
    !String::from_utf8_lossy(&blob).contains("what the file says"),
    "served as it was written"
  );

  let named = asked(
    &host,
    "PUT",
    &format!("/accounts/{HOSTS}/identity"),
    "application/json",
    json!({ "name": "Renamed" }).to_string(),
  )
  .await;
  assert_eq!(named.0, StatusCode::OK);
  host.delivers().await;
  let renamed = r#"SELECT count(*) AS "n" FROM "people_names" WHERE "name" = 'Renamed'"#.to_owned();
  assert_eq!(counted(&guest, renamed).await, 1);

  let said = says(&guest, there, GUESTS, "take this back").await;
  assert!(texts(&host, room).await.contains(&"take this back".to_owned()));
  let sender = lines(&guest, there).await.last().unwrap().1;
  guest.standing.web.linking(sender, GUESTS.to_string());
  let path = format!("/rooms/{there}/messages/{said}?by={GUESTS}");
  let (status, answer) = asked(&guest, "DELETE", &path, "application/json", String::new()).await;
  assert_eq!(status, StatusCode::OK, "{answer}");
  assert!(answer["notCarried"].is_null(), "{answer}");
  guest.delivers().await;
  assert!(!texts(&host, room).await.contains(&"take this back".to_owned()));

  let audience = bmo_receiver::audience::audience(&host.receiver, room, AGENT).await;
  assert_eq!(audience, receiver_ports::gate::Audience::External);
}
