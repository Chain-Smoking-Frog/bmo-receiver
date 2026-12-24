//! The helpers several test modules share.

use std::io::Cursor;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::http::StatusCode;
use bmo_chat_client::{ChatAccountWay, ChatMember, ChatMessengerAccount, ChatVoice, MessageFile};
use bmo_receiver::chat::conversation::Timings;
use bmo_receiver::chat::runner::Runner;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::receiver::{Inbound, Room};
use image::{ImageFormat, Rgb, RgbImage};
use sea_orm::{ConnectionTrait, DbBackend, Statement};
use serde_json::Value;
use tower::ServiceExt;

use crate::integration::common::Scratch;
use crate::integration::common::queue::{Front, TOKEN, get, read, stood_on};
use crate::integration::common::session::StandInSession;
use crate::integration::common::units::{OWNER, StandInChat, Standing, standing};

// The round's timings cut to what the tests can wait on: the queue handing over at once, the working send
// looked at often, and no window or wait running out while a test stands.
pub fn timings() -> Timings {
  Timings {
    queue: Duration::from_millis(1),
    window: Some(Duration::from_secs(60)),
    look: Duration::from_millis(5),
    ..Timings::of_policy()
  }
}

// Waits, bounded, until `holds` does.
pub async fn until(what: &str, holds: impl Fn() -> bool) {
  let waited = tokio::time::timeout(Duration::from_secs(20), async {
    while !holds() {
      tokio::time::sleep(Duration::from_millis(5)).await;
    }
  })
  .await;

  assert!(waited.is_ok(), "{what} never came");
}

// Waits, bounded, until something stands waiting for a lock on `table` that a test holds.
pub async fn waiting_on_lock(scratch: &Scratch, table: &str) {
  let asked = Statement::from_sql_and_values(
    DbBackend::Postgres,
    r#"SELECT 1 FROM pg_locks
       WHERE NOT "granted" AND "relation" = $1::text::regclass
         AND "database" = (SELECT "oid" FROM pg_database WHERE "datname" = current_database())"#,
    [table.into()],
  );
  let waited = tokio::time::timeout(Duration::from_secs(20), async {
    while scratch.db().query_one(asked.clone()).await.unwrap().is_none() {
      tokio::time::sleep(Duration::from_millis(5)).await;
    }
  })
  .await;

  assert!(waited.is_ok(), "nothing came to wait for {table}");
}

// The owner's private chat.
pub fn owners_room() -> Room {
  Room {
    identity: Some(7),
    private_to: Some(OWNER),
    sealed: false,
  }
}

// The owner's private chat, the room every round of these tests runs in.
pub fn unnamed_owners_room() -> Room {
  Room {
    identity: None,
    private_to: Some(OWNER),
    sealed: false,
  }
}

pub async fn message_bench(room: i64) -> (Scratch, Front, Front) {
  let scratch = Scratch::new().await;
  let chat = Arc::new(StandInChat::new("road-a").holding(&[room]));
  let handovers = stood_on(&scratch, OWNER, vec![chat.clone()]).await.handovers();
  let console = stood_on(&scratch, OWNER, vec![chat]).await;

  (scratch, handovers, console)
}

pub fn owner_said(message_id: i64, text: &str) -> Inbound {
  Inbound {
    chat_id: OWNER,
    message_id,
    sender_id: Some(OWNER),
    sender_name: "tester".into(),
    sent_at: 1_760_000_000 + message_id,
    text: text.into(),
    image_path: None,
    image_state: None,
    transcript: None,
    voice_seconds: None,
    voice_state: None,
    reply_to_message_id: None,
    quoted_passage: None,
    via: "road-a".into(),
    mode: Some("bot-account".into()),
    via_reader: None,
    agents_own: None,
    reader_account: None,
    album: None,
  }
}

pub fn said_in(chat_id: i64, message_id: i64, text: &str) -> Inbound {
  Inbound {
    chat_id,
    message_id,
    sender_id: Some(OWNER),
    sender_name: "tester".into(),
    sent_at: 1_760_000_000 + message_id,
    text: text.into(),
    image_path: None,
    image_state: None,
    transcript: None,
    voice_seconds: None,
    voice_state: None,
    reply_to_message_id: None,
    quoted_passage: None,
    via: "road-a".into(),
    mode: Some("bot-account".into()),
    via_reader: None,
    agents_own: None,
    reader_account: None,
    album: None,
  }
}

pub fn worded(message_id: i64, text: &str) -> Inbound {
  Inbound {
    chat_id: OWNER,
    message_id,
    sender_id: Some(OWNER),
    sender_name: "tester".into(),
    sent_at: 1_760_000_000_000 + message_id,
    text: text.into(),
    image_path: None,
    image_state: None,
    transcript: None,
    voice_seconds: None,
    voice_state: None,
    reply_to_message_id: None,
    quoted_passage: None,
    via: "road-a".into(),
    mode: Some("bot-account".into()),
    via_reader: None,
    agents_own: None,
    reader_account: None,
    album: None,
  }
}

pub fn inbound(chat_id: i64, message_id: i64, sender_id: i64, text: &str) -> Inbound {
  Inbound {
    chat_id,
    message_id,
    sender_id: Some(sender_id),
    sender_name: "tester".into(),
    sent_at: 1_760_000_000,
    text: text.into(),
    image_path: None,
    image_state: None,
    transcript: None,
    voice_seconds: None,
    voice_state: None,
    reply_to_message_id: None,
    quoted_passage: None,
    via: "road-a".into(),
    mode: Some("bot-account".into()),
    via_reader: None,
    agents_own: None,
    reader_account: None,
    album: None,
  }
}

pub fn agent_room() -> Room {
  Room {
    identity: Some(7),
    private_to: None,
    sealed: false,
  }
}

// Waits, bounded, until the session has carried `wanted` sends and the round that carried them has ended.
pub async fn until_sends(runner: &Runner, session: &StandInSession, wanted: usize) {
  let waited = tokio::time::timeout(Duration::from_secs(20), async {
    while session.prompts().len() < wanted || !runner.idle() || session.working() {
      tokio::time::sleep(Duration::from_millis(5)).await;
    }
  })
  .await;

  assert!(waited.is_ok(), "the round never ended");
}

pub fn png4() -> Vec<u8> {
  let mut bytes = Cursor::new(Vec::new());

  RgbImage::from_pixel(4, 4, Rgb([10, 20, 30]))
    .write_to(&mut bytes, ImageFormat::Png)
    .unwrap();

  bytes.into_inner()
}

pub fn png8() -> Vec<u8> {
  let mut out = Cursor::new(Vec::new());

  image::RgbImage::from_pixel(8, 8, image::Rgb([10, 200, 30]))
    .write_to(&mut out, image::ImageFormat::Png)
    .unwrap();
  out.into_inner()
}

pub fn attached(id: &str, name: &str, mime: &str, bytes: Vec<u8>) -> MessageFile {
  MessageFile {
    id: id.into(),
    name: name.into(),
    mime: mime.into(),
    bytes: bytes.into(),
    kind: None,
  }
}

pub fn screen_picture() -> MessageFile {
  MessageFile {
    id: "1".into(),
    name: "screen.jpg".into(),
    mime: "image/jpeg".into(),
    bytes: vec![0xff, 0xd8].into(),
    kind: None,
  }
}

pub fn member(person: i64, name: &str) -> ChatMember {
  ChatMember {
    person: Some(person),
    name: name.to_owned(),
    status_message: None,
  }
}

pub fn on_node(node: &str) -> ChatMessengerAccount {
  ChatMessengerAccount {
    mode: ChatAccountWay::Node,
    handle: None,
    node: Some(node.to_owned()),
  }
}

pub fn message_path(room: i64, message: i64) -> String {
  format!("/chat/rooms/{room}/messages/{message}")
}

// A message handed over on those routes; the status answered.
pub async fn hand_message(routes: &Router, room: i64, message: i64, body: Value) -> StatusCode {
  let asked = Request::put(format!("/chat/rooms/{room}/messages/{message}"))
    .header("authorization", format!("Bearer {TOKEN}"))
    .header("content-type", "application/json")
    .body(Body::from(body.to_string()))
    .unwrap();

  read(routes.clone().oneshot(asked).await.unwrap()).await.0
}

pub async fn shown_line(console: &Front, room: i64, message: i64) -> Value {
  let (status, read) = get(console, &format!("/rooms/{room}/messages/{message}")).await;

  assert_eq!(status, StatusCode::OK, "{read}");
  read
}

pub async fn stood_holding(room: i64) -> (Scratch, tempfile::TempDir, Standing) {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(StandInChat::new("road-a").holding(&[room]));
  let standing = standing(scratch.db(), DataRoot::new(data.path()), vec![chat]);

  (scratch, data, standing)
}

/// The bearer a port asked through `asked` stands under.
const PORT_TOKEN: &str = "the-token";

pub async fn asked(port: &Router, path: &str, body: Value) -> (StatusCode, Value) {
  let request = Request::post(path)
    .header("authorization", format!("Bearer {PORT_TOKEN}"))
    .body(Body::from(body.to_string()))
    .unwrap();
  let answer = port.clone().oneshot(request).await.unwrap();
  let status = answer.status();
  let written = to_bytes(answer.into_body(), usize::MAX).await.unwrap();

  (status, serde_json::from_slice(&written).unwrap_or(Value::Null))
}

// The voice of each send the service was handed, in order.
pub fn voices(road: &StandInChat) -> Vec<Option<ChatVoice>> {
  road.sent().iter().map(|sent| sent.mode).collect()
}

pub fn a_group() -> Room {
  Room {
    identity: None,
    private_to: None,
    sealed: false,
  }
}
