//! The place a message shares, as a chat service hands it over in its context's `place` (`docs/api.md`,
//! 「Messages」): kept beside the message's words, served with it, written again by an edit, none on a message that
//! shares none, and cleared with the words by a delete.

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::integration::common::helpers::{message_bench, message_path, shown_line};
use crate::integration::common::queue::{keyed, put};
use crate::integration::common::units::{OWNER, OWNERS_ACCOUNT};

const ROOM: i64 = -812;

fn handover(words: &str, place: Option<Value>, origin: &str) -> Value {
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

  if let Some(place) = place {
    handed["context"] = json!({ "place": place });
  }

  handed
}

#[tokio::test]
async fn a_shared_place_is_served_with_its_message_and_moves_with_an_edit() {
  let (_scratch, handovers, console) = message_bench(ROOM).await;
  let first = json!({ "latitude": 37.5, "longitude": 127.25, "live": true });
  let moved = json!({ "latitude": 37.75, "longitude": 127.5, "live": false });

  assert_eq!(
    put(&handovers, &message_path(ROOM, 1), handover("here", Some(first.clone()), "live"))
      .await
      .0,
    StatusCode::CREATED
  );

  let said = shown_line(&console, ROOM, 1).await;

  assert_eq!(said["place"], first);
  assert_eq!(said["kind"], Value::Null);

  assert_eq!(
    put(&handovers, &message_path(ROOM, 1), handover("there", Some(moved.clone()), "edit"))
      .await
      .0,
    StatusCode::OK
  );
  assert_eq!(shown_line(&console, ROOM, 1).await["place"], moved);
}

#[tokio::test]
async fn a_named_place_read_back_from_the_past_is_kept_until_the_message_is_deleted() {
  let (_scratch, handovers, console) = message_bench(ROOM).await;
  let venue = json!({
    "latitude": 37.5, "longitude": 127.25, "live": false, "title": "A cafe", "address": "1 Example Road",
  });

  assert_eq!(
    put(&handovers, &message_path(ROOM, 2), handover("a venue", Some(venue.clone()), "history"))
      .await
      .0,
    StatusCode::OK
  );
  assert_eq!(shown_line(&console, ROOM, 2).await["place"], venue);

  let (status, answer) =
    keyed(&console, OWNERS_ACCOUNT, "DELETE", &format!("/rooms/{ROOM}/messages/2"), None).await;

  assert_eq!(status, StatusCode::OK, "{answer}");
  assert_eq!(shown_line(&console, ROOM, 2).await["place"], Value::Null);
}

#[tokio::test]
async fn a_message_of_words_shares_no_place() {
  let (_scratch, handovers, console) = message_bench(ROOM).await;

  assert_eq!(
    put(&handovers, &message_path(ROOM, 3), handover("words", None, "live")).await.0,
    StatusCode::CREATED
  );
  assert_eq!(shown_line(&console, ROOM, 3).await["place"], Value::Null);
}
