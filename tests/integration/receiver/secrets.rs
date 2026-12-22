//! Words that read as a secret stand as written (docs/messages.md, 「The archive」): a message a chat service hands
//! over is kept as it came and carried to the room's other providers as it came, the payload kept beside it with
//! its strings as they arrived, an edit's new words the same, and the owner's words from the console kept and
//! carried as posted. Each secret-shaped value is assembled at run time (docs/PERSONAL-DATA.md).

use std::sync::Arc;

use axum::http::StatusCode;
use bmo_chat_client::ChatSend;
use serde_json::json;

use crate::integration::common::Scratch;
use crate::integration::common::helpers::hand_message;
use crate::integration::common::queue::{Front, TOKEN, get, post, put, stood_on};
use crate::integration::common::units::{OWNER, OWNERS_ACCOUNT, StandInChat};

const ROOM: i64 = -120;

// A key of the `sk-` shape, put together here.
fn key() -> String {
  format!("{}{}", "sk", "-abcdefghijklmnopqrstuvwx")
}

// A platform token of sixty-four hexadecimal digits.
fn token() -> String {
  "0123456789abcdef".repeat(4)
}

// A front reaching two chat services that both hold the room, the room on both of them.
async fn front(scratch: &Scratch) -> (Front, Arc<StandInChat>, Arc<StandInChat>) {
  let a = Arc::new(StandInChat::new("road-a").holding(&[ROOM]).owners(OWNER));
  let b = Arc::new(StandInChat::new("road-b").holding(&[ROOM]));
  let front = stood_on(scratch, OWNER, vec![a.clone(), b.clone()]).await;

  scratch
    .run(r#"INSERT INTO "chat_titles" ("chat_id", "title") VALUES (-120, 'Alpha Room')"#, vec![])
    .await;
  put(&front, "/rooms/-120/providers", json!({ "providers": ["road-a", "road-b"] })).await;

  (front, a, b)
}

// The words each send to a road carried.
fn sent_words(road: &StandInChat) -> Vec<String> {
  road
    .sent()
    .into_iter()
    .filter_map(|one| match one.send {
      ChatSend::Text { text, .. } => Some(text),
      _ => None,
    })
    .collect()
}

#[tokio::test]
async fn a_secret_shaped_value_a_chat_service_hands_over_stands_as_written() {
  let scratch = Scratch::new().await;
  let (front, _a, b) = front(&scratch).await;
  let routes = bmo_receiver::receiver::handover::routes(front.receiver(), TOKEN);
  let words = format!("the key is {} and the token {}", key(), token());
  let handed = json!({
    "origin": "live",
    "senderId": 55,
    "senderName": "tester",
    "sentAt": 1_760_000_000_000_i64,
    "text": words,
    "replyToMessageId": null,
    "via": "road-a",
    "album": null,
    "mode": "bot-account",
    "context": { "metadata": { "text": words, "id": 7 } },
    "room": {},
  });

  assert_eq!(hand_message(&routes, ROOM, 5, handed).await, StatusCode::CREATED);
  assert_eq!(
    scratch
      .texts(r#"SELECT "text" FROM "messages" WHERE "chat_id" = -120 AND "message_id" = 5"#)
      .await,
    [words.as_str()]
  );
  assert_eq!(sent_words(&b), [words.as_str()], "the other provider is handed the words as they came");

  let (status, metadata) = get(&front, "/rooms/-120/messages/5/metadata").await;

  assert_eq!(status, StatusCode::OK, "{metadata}");
  assert_eq!(metadata["metadata"], json!({ "text": words, "id": 7 }));

  // An edit's new words stand as written the same way.
  let now = format!("now it is {}", key());
  let edit = json!({
    "origin": "edit",
    "senderId": 55,
    "senderName": "tester",
    "sentAt": 1_760_000_000_000_i64,
    "text": now.clone(),
    "replyToMessageId": null,
    "via": "road-a",
    "album": null,
    "mode": "bot-account",
    "room": {},
  });

  hand_message(&routes, ROOM, 5, edit).await;
  assert_eq!(
    scratch
      .texts(r#"SELECT "text" FROM "messages" WHERE "chat_id" = -120 AND "message_id" = 5"#)
      .await,
    [now.as_str()]
  );
}

#[tokio::test]
async fn the_owners_words_from_the_console_stand_as_written() {
  let scratch = Scratch::new().await;
  let (front, a, b) = front(&scratch).await;

  front.standing.owner_speaking_on(&a).await;
  front.standing.owner_speaking_on(&b).await;
  let posted = format!("{}={}", "OPENAI_API_KEY", key());
  let (status, answer) = post(
    &front,
    &format!("/rooms/{ROOM}/words"),
    json!({ "account": OWNERS_ACCOUNT, "name": "owner-a", "text": posted.clone() }),
  )
  .await;

  assert_eq!(status.as_u16(), 201, "{answer}");

  assert_eq!(
    scratch.texts(r#"SELECT "text" FROM "messages" WHERE "chat_id" = -120"#).await,
    [posted.as_str()]
  );
  assert_eq!(sent_words(&a), [posted.as_str()]);
  assert_eq!(sent_words(&b), [posted]);
}
