//! What a chat service hands over beside a message as its context's `metadata` (`docs/api.md`, 「Messages」): kept
//! as it arrived by each hand-over that carries a message — a message, one carrying a file, an edit — replaced by
//! an edit that carries its own and left by one that carries none, kept for no message the record does not hold,
//! and read back unread beside the message.

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::integration::common::helpers::{message_bench, message_path};
use crate::integration::common::queue::{Front, get, put};
use crate::integration::common::units::OWNER;

const ROOM: i64 = -811;

// A payload as a platform writes one: the words, their marks, and a file's shape.
fn payload(words: &str) -> Value {
  json!({
    "text": words,
    "entities": [{ "type": "custom_emoji", "offset": 0, "length": 2, "custom_emoji_id": "5000" }],
    "video": { "width": 640, "height": 360, "duration": 4 },
  })
}

fn handover(_message: i64, words: &str, metadata: Option<Value>, origin: &str) -> Value {
  let mut handed = json!({
    "origin": origin,
    "senderId": OWNER,
    "senderName": "someone",
    "sentAt": 1_000,
    "text": words,
    "replyToMessageId": null,
    "via": "road-a",
    "album": null,
    "mode": "bot-account",
  });

  if let Some(metadata) = metadata {
    handed["context"] = json!({ "metadata": metadata });
  }

  handed
}

async fn read_back(console: &Front, room: i64, message: i64) -> Value {
  let (status, answer) = get(console, &format!("/rooms/{room}/messages/{message}/metadata")).await;

  assert_eq!(status, StatusCode::OK, "{answer}");
  answer["metadata"].clone()
}

#[tokio::test]
async fn a_message_and_one_carrying_a_file_keep_what_arrived_beside_them() {
  let (scratch, handovers, console) = message_bench(ROOM).await;

  assert_eq!(
    put(&handovers, &message_path(ROOM, 1), handover(1, "said", Some(payload("said")), "live"))
      .await
      .0,
    StatusCode::CREATED
  );
  let mut carried = handover(2, "a file", Some(payload("a file")), "live");

  carried["files"] = json!([{ "id": "1", "name": "a.txt", "mime": "text/plain", "bytes": "aGk=" }]);
  assert_eq!(put(&handovers, &message_path(ROOM, 2), carried).await.0, StatusCode::CREATED);
  assert_eq!(
    put(&handovers, &message_path(ROOM, 3), handover(3, "plain", None, "live")).await.0,
    StatusCode::CREATED
  );

  assert_eq!(
    scratch
      .count(r#"SELECT count(*) FROM "messages" WHERE "chat_id" = $1"#, vec![ROOM.into()])
      .await,
    3,
    "the hand-overs were kept as messages"
  );
  assert_eq!(read_back(&console, ROOM, 1).await, payload("said"));
  assert_eq!(read_back(&console, ROOM, 2).await, payload("a file"));
  assert_eq!(read_back(&console, ROOM, 3).await, Value::Null, "a hand-over carrying none keeps none");
  assert_eq!(read_back(&console, ROOM, 99).await, Value::Null);
}

#[tokio::test]
async fn an_edit_replaces_what_was_kept_and_one_carrying_none_leaves_it() {
  let (_scratch, handovers, console) = message_bench(ROOM).await;

  assert_eq!(
    put(&handovers, &message_path(ROOM, 1), handover(1, "said", Some(payload("said")), "live"))
      .await
      .0,
    StatusCode::CREATED
  );
  assert_eq!(
    put(
      &handovers,
      &message_path(ROOM, 1),
      handover(1, "said again", Some(payload("said again")), "edit")
    )
    .await
    .0,
    StatusCode::OK,
  );
  assert_eq!(read_back(&console, ROOM, 1).await, payload("said again"));

  assert_eq!(
    put(&handovers, &message_path(ROOM, 1), handover(1, "said once more", None, "edit"))
      .await
      .0,
    StatusCode::OK
  );
  assert_eq!(read_back(&console, ROOM, 1).await, payload("said again"));
}

#[tokio::test]
async fn a_message_the_record_does_not_hold_keeps_nothing() {
  let (scratch, handovers, console) = message_bench(ROOM).await;

  assert_eq!(
    put(
      &handovers,
      &message_path(ROOM, 5),
      handover(5, "never said", Some(payload("never said")), "edit")
    )
    .await
    .0,
    StatusCode::OK,
  );
  assert_eq!(read_back(&console, ROOM, 5).await, Value::Null);
  assert_eq!(scratch.count(r#"SELECT count(*) FROM "message_metadata""#, vec![]).await, 0);
}
