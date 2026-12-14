//! The place a message shares, as a chat service hands it over in its context's `place` (`docs/api.md`,
//! 「Messages」): kept beside the message's words, served with it, written again by an edit, none on a message that
//! shares none, and cleared with the words by a delete.

use std::sync::Arc;

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::integration::common::Scratch;
use crate::integration::common::queue::{Front, get, keyed, put, stood_on};
use crate::integration::common::units::{OWNER, OWNERS_ACCOUNT, StandInChat};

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

async fn bench() -> (Scratch, Front, Front) {
  let scratch = Scratch::new().await;
  let chat = Arc::new(StandInChat::new("road-a").holding(&[ROOM]));
  let handovers = stood_on(&scratch, OWNER, vec![chat.clone()]).await.handovers();
  let console = stood_on(&scratch, OWNER, vec![chat]).await;

  (scratch, handovers, console)
}

fn path(message: i64) -> String {
  format!("/chat/rooms/{ROOM}/messages/{message}")
}

async fn shown(console: &Front, message: i64) -> Value {
  let (status, read) = get(console, &format!("/rooms/{ROOM}/messages/{message}")).await;

  assert_eq!(status, StatusCode::OK, "{read}");
  read
}

#[tokio::test]
async fn a_shared_place_is_served_with_its_message_and_moves_with_an_edit() {
  let (_scratch, handovers, console) = bench().await;
  let first = json!({ "latitude": 37.5, "longitude": 127.25, "live": true });
  let moved = json!({ "latitude": 37.75, "longitude": 127.5, "live": false });

  assert_eq!(
    put(&handovers, &path(1), handover("here", Some(first.clone()), "live")).await.0,
    StatusCode::CREATED
  );

  let said = shown(&console, 1).await;

  assert_eq!(said["place"], first);
  assert_eq!(said["kind"], Value::Null);

  assert_eq!(
    put(&handovers, &path(1), handover("there", Some(moved.clone()), "edit")).await.0,
    StatusCode::OK
  );
  assert_eq!(shown(&console, 1).await["place"], moved);
}

#[tokio::test]
async fn a_named_place_read_back_from_the_past_is_kept_until_the_message_is_deleted() {
  let (_scratch, handovers, console) = bench().await;
  let venue = json!({
    "latitude": 37.5, "longitude": 127.25, "live": false, "title": "A cafe", "address": "1 Example Road",
  });

  assert_eq!(
    put(&handovers, &path(2), handover("a venue", Some(venue.clone()), "history")).await.0,
    StatusCode::OK
  );
  assert_eq!(shown(&console, 2).await["place"], venue);

  let (status, answer) =
    keyed(&console, OWNERS_ACCOUNT, "DELETE", &format!("/rooms/{ROOM}/messages/2"), None).await;

  assert_eq!(status, StatusCode::OK, "{answer}");
  assert_eq!(shown(&console, 2).await["place"], Value::Null);
}

#[tokio::test]
async fn a_message_of_words_shares_no_place() {
  let (_scratch, handovers, console) = bench().await;

  assert_eq!(put(&handovers, &path(3), handover("words", None, "live")).await.0, StatusCode::CREATED);
  assert_eq!(shown(&console, 3).await["place"], Value::Null);
}
