//! Where a phrase stands in the whole of a room (`docs/api.md`, 「Messages」): every message carrying it in its
//! words, its names, what was heard in it or its files' names, case set aside, answered by number and oldest first
//! however far back it stands; a deleted message's cleared row and a one-to-one's opening are none of them.

use std::sync::Arc;

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::integration::common::Scratch;
use crate::integration::common::queue::{Front, get, stood, stood_on};
use crate::integration::common::units::{OWNER, StandInChat};

const ROOM: i64 = -712;
const ONE_TO_ONE: i64 = 812;

// A message of `room` sent by the owner at second `at`.
async fn seeded(scratch: &Scratch, room: i64, message: i64, at: i64, name: &str, text: &str) {
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text")
         VALUES ($1, $2, $3, $4, $5, $6)"#,
      vec![
        room.into(),
        message.into(),
        OWNER.into(),
        name.into(),
        ((1_760_000_000_i64 + at) * 1_000).into(),
        text.into(),
      ],
    )
    .await;
}

async fn set(scratch: &Scratch, message: i64, columns: &str) {
  scratch
    .run(
      &format!(r#"UPDATE "messages" SET {columns} WHERE "chat_id" = $1 AND "message_id" = $2"#),
      vec![ROOM.into(), message.into()],
    )
    .await;
}

async fn hits(front: &Front, room: i64, phrase: &str) -> Value {
  let (status, answer) = get(front, &format!("/rooms/{room}/message-hits?q={phrase}")).await;

  assert_eq!(status, StatusCode::OK, "{phrase}: {answer}");

  answer["items"].clone()
}

#[tokio::test]
async fn a_hit_older_than_a_page_of_the_room_is_found() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  for message in 1..=150 {
    let text = if message == 1 || message == 150 { "a needle" } else { "hay" };
    seeded(&scratch, ROOM, message, message, "someone", text).await;
  }

  assert_eq!(hits(&front, ROOM, "needle").await, json!([1, 150]));
  assert_eq!(
    hits(&front, ROOM, "hay").await,
    json!((2..150).collect::<Vec<i64>>()),
    "no page, no bound"
  );
}

#[tokio::test]
async fn words_names_what_was_heard_and_file_names_are_searched_case_aside() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  seeded(&scratch, ROOM, 1, 1, "someone", "the Quarterly plan").await;
  seeded(&scratch, ROOM, 2, 2, "Marigold", "").await;
  seeded(&scratch, ROOM, 3, 3, "someone", "").await;
  seeded(&scratch, ROOM, 4, 4, "someone", "").await;
  seeded(&scratch, ROOM, 5, 5, "someone", "").await;
  set(&scratch, 3, r#""transcript" = 'We meet on THURSDAY'"#).await;
  set(&scratch, 5, r#""agent_name" = 'agent-b'"#).await;
  scratch
    .run(
      r#"INSERT INTO "collected_items" ("chat_id", "message_id", "sender_name", "kind", "source", "collected_at")
         VALUES ($1, 4, 'someone', 'document', 'Budget.PDF', 0)"#,
      vec![ROOM.into()],
    )
    .await;

  assert_eq!(hits(&front, ROOM, "qUARTERLY").await, json!([1]));
  assert_eq!(hits(&front, ROOM, "marigold").await, json!([2]));
  assert_eq!(hits(&front, ROOM, "thursday").await, json!([3]));
  assert_eq!(hits(&front, ROOM, "budget.pdf").await, json!([4]));
  assert_eq!(hits(&front, ROOM, "AGENT-B").await, json!([5]));
  assert_eq!(hits(&front, ROOM, "%20plan%20").await, json!([1]), "the space around it set aside");
  assert_eq!(hits(&front, ROOM, "%25").await, json!([]), "read as given, no pattern");
  assert_eq!(hits(&front, ROOM, "%20").await, json!([]), "a blank phrase");

  scratch
    .run(
      r#"INSERT INTO "people_names" ("sender_id", "name", "named_at") VALUES ($1, 'Juniper', 0)"#,
      vec![OWNER.into()],
    )
    .await;

  assert_eq!(
    hits(&front, ROOM, "juniper").await,
    json!([1, 2, 3, 4, 5]),
    "the name the person goes by"
  );
}

#[tokio::test]
async fn hits_stand_oldest_first_and_a_cleared_message_is_none() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  seeded(&scratch, ROOM, 1, 30, "Marigold", "third").await;
  seeded(&scratch, ROOM, 2, 10, "Marigold", "first").await;
  seeded(&scratch, ROOM, 3, 20, "Marigold", "second").await;
  seeded(&scratch, ROOM, 4, 40, "Marigold", "").await;
  seeded(&scratch, ROOM, 5, 50, "Marigold", "its words kept").await;
  set(&scratch, 4, r#""deleted_at" = 1"#).await;
  set(&scratch, 5, r#""deleted_at" = 1"#).await;

  assert_eq!(hits(&front, ROOM, "marigold").await, json!([2, 3, 1, 5]));
}

#[tokio::test]
async fn an_opening_is_left_out_of_a_one_to_one_alone() {
  let scratch = Scratch::new().await;
  let chat = Arc::new(StandInChat::new("telegram").privating(ONE_TO_ONE, OWNER));
  let front = stood_on(&scratch, OWNER, vec![chat]).await;

  for room in [ONE_TO_ONE, ROOM] {
    seeded(&scratch, room, 1, 1, "someone", "/start").await;
    seeded(&scratch, room, 2, 2, "someone", "start the plan").await;
  }

  assert_eq!(hits(&front, ONE_TO_ONE, "start").await, json!([2]));
  assert_eq!(hits(&front, ROOM, "start").await, json!([1, 2]));
}
