//! The file, voice and fixed-line kinds of a send asked of the receiver (docs/api.md, 「Sends」;
//! docs/chat-mcp.md, 「Its entries」): a file or several as one album read off this machine with no caption, a
//! voice note said with its words, and no fixed line asked of a send at all.

use std::sync::Arc;

use axum::{
  Router,
  body::{Body, to_bytes},
  extract::Request,
  http::StatusCode,
};
use bmo_chat_client::{AlbumItem, ChatCapability, ChatSend, FileItem};
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;

use crate::integration::common::Scratch;
use crate::integration::common::units::{
  ADDRESS, AGENT, OWNER, SENDER, StandInChat, StandInGate, StandInWeb, registration, standing,
};
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::routes::routes;

const TOKEN: &str = "the-token";
// The account keeping the machine whole, which the web unit names its administrator.
const KEEPER: i64 = 1;
const ROOM: i64 = -100;

// The head of an OGG container, which is what a voice note is read as.
const OGG: &[u8] = &[0x4f, 0x67, 0x67, 0x53, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4];

// A receiver over a scratch database and a data root of the test's own, reaching one road that holds the room
// and declares the verbs given beside the three every road carries.
async fn stood(
  cans: &[ChatCapability],
) -> (Scratch, Router, Arc<StandInChat>, Arc<StandInWeb>, Arc<StandInGate>, TempDir) {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let road = Arc::new(StandInChat::new("road-a").holding(&[ROOM]).owners(OWNER).canning(cans));
  let standing = standing(scratch.db(), DataRoot::new(data.path()), [road.clone()].to_vec());
  let mut agent = registration(AGENT, SENDER, [ADDRESS].to_vec(), None);

  // The files these sends name stand wherever the test wrote them, so the agent acts as the account that keeps
  // the machine whole (docs/room-files.md, 「Tools that take a path」).
  agent.row.insert("role".to_owned(), serde_json::json!("chat"));
  agent.row.insert("ownerAccount".to_owned(), serde_json::json!(KEEPER));
  standing.agency.registering([agent].to_vec());
  standing.web.admin(KEEPER.to_string());
  standing.web.admin(KEEPER.to_string());

  let port = routes(standing.receiver.clone(), TOKEN);
  let web = standing.web.clone();
  let gate = standing.gate.clone();

  (scratch, port, road, web, gate, data)
}

async fn asked(port: &Router, body: Value) -> (StatusCode, Value) {
  let request = Request::post("/sends")
    .header("authorization", format!("Bearer {TOKEN}"))
    .body(Body::from(body.to_string()))
    .unwrap();
  let answer = port.clone().oneshot(request).await.unwrap();
  let status = answer.status();
  let written = to_bytes(answer.into_body(), usize::MAX).await.unwrap();

  (status, serde_json::from_slice(&written).unwrap_or(Value::Null))
}

// Where each kept line's file stands, `-` where it says nothing.
async fn file_states(scratch: &Scratch) -> Vec<String> {
  scratch.texts(r#"SELECT COALESCE("file_state", '-') FROM "messages""#).await
}

fn send(tool: &str, input: Value) -> Value {
  json!({
    "asker": { "room": ROOM, "agentName": AGENT, "by": format!("chat:{ROOM}") },
    "tool": tool,
    "input": input,
  })
}

#[tokio::test]
async fn a_file_goes_as_a_document_and_several_go_as_one_album() {
  let (scratch, port, road, _web, _gate, data) =
    stood(&[ChatCapability::Document, ChatCapability::Album]).await;

  std::fs::write(data.path().join("report.txt"), b"#1337 inspection notes\n").unwrap();
  std::fs::write(data.path().join("notes.txt"), b"the notes\n").unwrap();

  let (status, answer) = asked(
    &port,
    send(
      "file",
      json!({ "files": [{ "path": data.path().join("report.txt").to_string_lossy() }] }),
    ),
  )
  .await;

  assert_eq!(status, StatusCode::OK, "{answer:?}");
  assert_eq!(answer["refusal"], Value::Null, "{answer:?}");
  assert_eq!(
    road.sent().iter().map(|held| held.send.clone()).collect::<Vec<ChatSend>>(),
    [ChatSend::Document {
      bytes: b"#1337 inspection notes\n".to_vec().into(),
      file_name: "report.txt".to_owned(),
    }]
    .to_vec(),
  );

  let (status, answer) = asked(
    &port,
    send(
      "file",
      json!({
        "files": [
          { "path": data.path().join("report.txt").to_string_lossy() },
          { "path": data.path().join("notes.txt").to_string_lossy() },
        ],
      }),
    ),
  )
  .await;

  assert_eq!(status, StatusCode::OK, "{answer:?}");
  assert_eq!(answer["refusal"], Value::Null, "{answer:?}");
  assert_eq!(
    road.sent().iter().map(|held| held.send.clone()).collect::<Vec<ChatSend>>(),
    [
      ChatSend::Document {
        bytes: b"#1337 inspection notes\n".to_vec().into(),
        file_name: "report.txt".to_owned(),
      },
      ChatSend::Album {
        items: [
          AlbumItem::File(FileItem {
            name: "report.txt".to_owned(),
            mime: "text/plain".to_owned(),
            bytes: b"#1337 inspection notes\n".to_vec().into(),
          }),
          AlbumItem::File(FileItem {
            name: "notes.txt".to_owned(),
            mime: "text/plain".to_owned(),
            bytes: b"the notes\n".to_vec().into(),
          }),
        ]
        .to_vec(),
        caption: None,
      },
    ]
    .to_vec(),
  );
  assert_eq!(
    road.streamed(),
    ["report.txt", "report.txt", "notes.txt"].map(|name| data.path().join(name)),
    "each file is handed over from the disk it stands on, never read whole first"
  );
  assert_eq!(file_states(&scratch).await, ["-", "-"], "no line waits on once its files are kept");
}

#[tokio::test]
async fn a_sent_file_that_could_not_be_kept_leaves_its_line_saying_so() {
  let (scratch, port, _road, _web, _gate, data) = stood(&[ChatCapability::Document]).await;
  let file = data.path().join("report.txt");

  std::fs::write(&file, b"notes\n").unwrap();
  // The store takes no row for a kept file, so the keeping fails after the line stands.
  scratch
    .run(
      "CREATE FUNCTION refuse() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'refused'; END $$",
      vec![],
    )
    .await;
  scratch
    .run(
      r#"CREATE TRIGGER refused BEFORE INSERT ON "collected_items" FOR EACH ROW EXECUTE FUNCTION refuse()"#,
      vec![],
    )
    .await;

  let (status, answer) =
    asked(&port, send("file", json!({ "files": [{ "path": file.to_string_lossy() }] }))).await;

  assert_eq!(status, StatusCode::OK, "{answer:?}");
  assert_eq!(file_states(&scratch).await, ["failed"]);
}

#[tokio::test]
async fn a_voice_note_with_its_words_is_said_and_never_refused_for_them() {
  let (_scratch, port, _road, _web, _gate, data) = stood(&[ChatCapability::Voice]).await;

  std::fs::write(data.path().join("note.ogg"), OGG).unwrap();

  let (status, answer) = asked(
    &port,
    send(
      "voice",
      json!({
        "path": data.path().join("note.ogg").to_string_lossy(),
        "caption": "the news",
        "transcript": "the whole of the news",
      }),
    ),
  )
  .await;

  assert_eq!(status, StatusCode::OK, "{answer:?}");
  assert_eq!(answer["lines"], json!(["Said to chat -100 as message 1."]), "{answer:?}");
  assert!(answer.get("refusal").is_none(), "{answer:?}");
}

#[tokio::test]
async fn a_fixed_line_is_no_send_an_agent_may_ask() {
  let (_scratch, port, road, _web, _gate, _data) = stood(&[]).await;

  let (status, answer) = asked(
    &port,
    send(
      "fixed_line",
      json!({ "code": "draw", "fields": { "label": "the word chain", "result": "apple" } }),
    ),
  )
  .await;

  assert_eq!(status, StatusCode::BAD_REQUEST, "{answer:?}");
  assert!(road.sent().is_empty(), "nothing was said");
}
