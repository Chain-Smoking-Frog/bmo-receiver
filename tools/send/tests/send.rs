//! The send tool as the tool host calls it (docs/chat-mcp.md, 「How a call runs」): the manifest held to the
//! executable and every entry's schema file, each entry asked of the route it goes out on with the round it
//! is made in and the moment it began, the receiver's refusal of a round its agent's reset overtook passed
//! back, and the executable answering one request on its standard streams.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::Json;
use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{StatusCode, Uri};
use serde_json::{Value, json};
use tempfile::tempdir;

use room_calls::line::UNNAMED_ROOM;
use room_calls::sends::{
  AlertMark, BriefInput, FileInput, PhotoInput, PinInput, RandomDrawInput, ReactInput, SayInput,
  SpeakInput, StickerInput, TalkReportInput, VoiceClaimInput, VoiceInput,
};
use send_tool::{ENTRIES, call};
use tool_call::{Session, differences, input_schema};

const ROOM: i64 = -4_200;
const TOKEN: &str = "quiet";

// The schema file an entry names, as it stands beside the manifest.
fn schema_of(file: &str) -> Value {
  let at = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
  let read = std::fs::read_to_string(&at).unwrap_or_else(|why| panic!("{file}: {why}"));

  serde_json::from_str(&read).unwrap_or_else(|why| panic!("{file} does not read: {why}"))
}

// A unit stood in for on a loopback port: every request kept in order, each route answered as the test set it.
#[derive(Clone, Default)]
struct Book {
  taken: Arc<Mutex<Vec<(String, Value)>>>,
  answers: Arc<Mutex<BTreeMap<String, Value>>>,
}

async fn stood(book: Book) -> String {
  async fn answered(State(book): State<Book>, uri: Uri, body: Bytes) -> (StatusCode, Json<Value>) {
    let path = uri.path().to_owned();
    let said: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);

    book.taken.lock().unwrap().push((path.clone(), said));
    let answer = book
      .answers
      .lock()
      .unwrap()
      .get(&path)
      .cloned()
      .unwrap_or(json!({ "lines": ["sent"], "answered": true }));
    // An answer that carries a code is a route's refusal.
    let status = if answer.get("code").is_some() { StatusCode::NOT_FOUND } else { StatusCode::OK };

    (status, Json(answer))
  }

  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move {
    axum::serve(listener, Router::new().fallback(answered).with_state(book)).await.unwrap();
  });

  base
}

// Where a placed call finds the receiver, as its `tool-env` verb writes it under the data root.
fn write_env(root: &Path, base: String) {
  std::fs::create_dir_all(root.join("env")).unwrap();
  std::fs::write(
    root.join("env/receiver.env"),
    format!("RECEIVER_ADDRESS={base}\nRECEIVER_TOKEN={TOKEN}\n"),
  )
  .unwrap();
}

// The variables of a round made in a room, on a road, begun at a moment.
fn line_of(agent: &str, chat: i64, via: &str, began: i64) -> BTreeMap<String, String> {
  BTreeMap::from([
    ("BMO_RUN_AGENT".to_owned(), agent.to_owned()),
    ("BMO_RUN_CHAT".to_owned(), chat.to_string()),
    ("BMO_RUN_VIA".to_owned(), via.to_owned()),
    ("BMO_RUN_BEGAN".to_owned(), began.to_string()),
    ("BMO_RUN_MESSAGES".to_owned(), "7".to_owned()),
  ])
}

// A call's record: the data root naming the stood units, and the round the call is made in.
fn record(data_root: &Path, agent: &str, chat: i64, via: &str, began: i64) -> Session {
  Session {
    data_root: data_root.to_path_buf(),
    run_variables: line_of(agent, chat, via, began),
    ..Session::default()
  }
}

// The one route the last call went out on, and the body it was asked with.
fn asked_of(book: &Book) -> (String, Value) {
  let taken = book.taken.lock().unwrap();
  let (path, body) = taken.last().unwrap();

  (path.clone(), body.clone())
}

// Every route the calls went out on, in order.
fn routes_of(book: &Book) -> Vec<String> {
  let taken = book.taken.lock().unwrap();

  taken.iter().map(|(path, _)| path.clone()).collect()
}

#[test]
fn the_manifest_declares_each_entry_and_its_schema_as_the_executable_answers_it() {
  assert_eq!(differences(Path::new(env!("CARGO_MANIFEST_DIR")), ENTRIES), Vec::<String>::new());
}

#[tokio::test]
async fn say_is_asked_of_the_receivers_sends_route_with_the_line_as_its_asker() {
  let book = Book::default();
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);
  let session = record(data.path(), "agent-a", ROOM, "road-a", 1_000);

  let answered = call(&session, "say", json!({ "chat": ROOM, "text": "hello there" })).await;

  assert_eq!(schema_of("say.json"), input_schema::<SayInput>());
  assert!(!answered.is_error, "{}", answered.plain());
  let (route, body) = asked_of(&book);

  assert_eq!(route.as_str(), "/sends");
  assert_eq!(
    body,
    json!({
      "asker": { "room": ROOM, "via": "road-a", "agentName": "agent-a", "began": 1_000, "by": format!("chat:{ROOM}") },
      "tool": "say",
      "input": { "chat": ROOM, "text": "hello there" },
    }),
  );
}

#[tokio::test]
async fn a_send_carries_the_reply_target_the_tool_names() {
  let book = Book::default();
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);
  let session = record(data.path(), "agent-a", ROOM, "road-a", 1_000);

  let answered =
    call(&session, "say", json!({ "chat": ROOM, "text": "hello there", "replyTo": 20620 })).await;

  assert!(!answered.is_error, "{}", answered.plain());
  let (_, body) = asked_of(&book);

  assert_eq!(body["input"]["replyTo"], 20620);
}

#[tokio::test]
async fn a_reply_target_written_as_a_string_arrives_with_every_digit() {
  let book = Book::default();
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);
  let session = record(data.path(), "agent-a", ROOM, "road-a", 1_000);

  let answered = call(
    &session,
    "say",
    json!({ "chat": ROOM, "text": "hello there", "replyTo": "3995234153169031169" }),
  )
  .await;

  assert!(!answered.is_error, "{}", answered.plain());
  let (_, body) = asked_of(&book);

  assert_eq!(body["input"]["replyTo"], 3_995_234_153_169_031_169_i64);
}

#[tokio::test]
async fn photo_is_asked_as_its_pictures_and_caption_with_the_room_the_call_names() {
  let book = Book::default();
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);
  let session = record(data.path(), "agent-a", ROOM, "road-a", 1_000);

  let answered = call(
    &session,
    "photo",
    json!({
      "chat": -700,
      "pictures": [{ "url": "https://example.org/a.png", "label": "first" }],
      "caption": "the two of them",
    }),
  )
  .await;

  assert_eq!(schema_of("photo.json"), input_schema::<PhotoInput>());
  assert!(!answered.is_error, "{}", answered.plain());
  let (route, body) = asked_of(&book);

  assert_eq!(route.as_str(), "/sends");
  assert_eq!(
    body,
    json!({
      "asker": { "room": -700, "agentName": "agent-a", "began": 1_000, "by": format!("chat:{ROOM}") },
      "tool": "photo",
      "input": {
        "chat": -700,
        "pictures": [{ "url": "https://example.org/a.png", "label": "first" }],
        "caption": "the two of them",
      },
    }),
  );
}

#[tokio::test]
async fn file_is_asked_as_its_files_and_caption_with_the_room_the_call_names() {
  let book = Book::default();
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);
  let session = record(data.path(), "agent-a", ROOM, "road-a", 1_000);

  let answered = call(
    &session,
    "file",
    json!({
      "chat": -700,
      "files": [{ "path": "/tmp/notes.txt" }, { "path": "/tmp/report.pdf", "name": "report.pdf" }],
      "caption": "the two of them",
    }),
  )
  .await;

  assert_eq!(schema_of("file.json"), input_schema::<FileInput>());
  assert!(!answered.is_error, "{}", answered.plain());
  let (route, body) = asked_of(&book);

  assert_eq!(route.as_str(), "/sends");
  assert_eq!(
    body,
    json!({
      "asker": { "room": -700, "agentName": "agent-a", "began": 1_000, "by": format!("chat:{ROOM}") },
      "tool": "file",
      "input": {
        "chat": -700,
        "files": [{ "path": "/tmp/notes.txt" }, { "path": "/tmp/report.pdf", "name": "report.pdf" }],
        "caption": "the two of them",
      },
    }),
  );
}

#[tokio::test]
async fn voice_is_asked_with_its_path_its_caption_and_what_it_says() {
  let book = Book::default();
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);
  let session = record(data.path(), "agent-a", ROOM, "road-a", 1_000);

  let answered = call(
    &session,
    "voice",
    json!({
      "chat": ROOM,
      "path": "/tmp/note.ogg",
      "caption": "the news",
      "said": "today's news",
      "transcript": "the whole of the news",
    }),
  )
  .await;

  assert_eq!(schema_of("voice.json"), input_schema::<VoiceInput>());
  assert!(!answered.is_error, "{}", answered.plain());
  let (route, body) = asked_of(&book);

  assert_eq!(route.as_str(), "/sends");
  assert_eq!(
    body,
    json!({
      "asker": { "room": ROOM, "via": "road-a", "agentName": "agent-a", "began": 1_000, "by": format!("chat:{ROOM}") },
      "tool": "voice",
      "input": {
      "chat": ROOM,
        "path": "/tmp/note.ogg",
        "caption": "the news",
        "said": "today's news",
        "transcript": "the whole of the news",
      },
    }),
  );
}

// "speak is asked of the sends route for the round's own room alone, with the emotion it names"
#[tokio::test]
async fn speak_is_asked_for_the_lines_own_room_with_its_emotion() {
  let book = Book::default();
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);
  let session = record(data.path(), "agent-a", ROOM, "road-a", 1_000);

  let answered =
    call(&session, "speak", json!({ "chat": ROOM, "text": "the news", "emotion": "calm" })).await;

  assert_eq!(schema_of("speak.json"), input_schema::<SpeakInput>());
  assert!(!answered.is_error, "{}", answered.plain());
  let (route, body) = asked_of(&book);

  assert_eq!(route.as_str(), "/sends");
  assert_eq!(
    body,
    json!({
      "asker": { "room": ROOM, "via": "road-a", "agentName": "agent-a", "began": 1_000, "by": format!("chat:{ROOM}") },
      "tool": "speak",
      "input": { "chat": ROOM, "text": "the news", "emotion": "calm" },
    }),
  );
}

// An agent is shown an entry's fields by their own descriptions, and nothing of what `$defs` holds.
#[test]
fn speak_s_alerts_field_tells_by_itself_how_a_sound_is_marked() {
  let schema = schema_of("speak.json");
  let told = schema["properties"]["alerts"]["description"].as_str().expect("a description");

  for word in ["trouble", "question", "done", "general", "sound", "before"] {
    assert!(told.contains(&format!("`{word}`")), "{word}: {told}");
  }

  let example = told.split('`').find(|quoted| quoted.starts_with('{')).expect("a mark as it is written");

  serde_json::from_str::<AlertMark>(example).expect("the example is a mark");
}

// The manual is read by every agent, and most of them use no notification sounds.
#[test]
fn speak_s_manual_leaves_alerts_to_the_agents_told_to_use_them_in_two_lines() {
  let manual = include_str!("../speak.md");
  let (_, from) = manual.split_once("\n- `alerts`:").expect("the entry");
  let (entry, _) = from.split_once("\n- ").expect("an entry after it");

  assert!(entry.lines().count() <= 2, "{entry}");

  for sound in ["trouble", "question", "done", "general"] {
    assert!(!entry.contains(&format!("`{sound}`")), "{entry}");
  }
}

#[tokio::test]
async fn brief_is_asked_of_the_sends_route_for_the_turns_own_room_with_its_kind_message_and_script() {
  let book = Book::default();
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);
  let session = record(data.path(), "agent-a", ROOM, "road-a", 1_000);

  let answered = call(
    &session,
    "brief",
    json!({
      "chat": ROOM,
      "kind": "summary",
      "message": "900",
      "text": "The backup finished.",
      "title": "Backup done",
      "emotion": "happy",
    }),
  )
  .await;

  assert_eq!(schema_of("brief.json"), input_schema::<BriefInput>());
  assert!(!answered.is_error, "{}", answered.plain());
  let (route, body) = asked_of(&book);

  assert_eq!(route.as_str(), "/sends");
  assert_eq!(
    body,
    json!({
      "asker": { "room": ROOM, "via": "road-a", "agentName": "agent-a", "began": 1_000, "by": format!("chat:{ROOM}") },
      "tool": "brief",
      "input": {
      "chat": ROOM,
        "kind": "summary",
        "message": 900,
        "text": "The backup finished.",
        "title": "Backup done",
        "emotion": "happy",
      },
    }),
  );
}

#[tokio::test]
async fn react_is_asked_on_the_message_it_acts_on_with_the_emoji_it_clears_with() {
  let book = Book::default();
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);
  let session = record(data.path(), "agent-a", ROOM, "road-a", 1_000);

  let answered = call(&session, "react", json!({ "chat": ROOM, "message": 900, "emoji": "" })).await;

  assert_eq!(schema_of("react.json"), input_schema::<ReactInput>());
  assert!(!answered.is_error, "{}", answered.plain());
  let (route, body) = asked_of(&book);

  assert_eq!(route.as_str(), "/sends");
  assert_eq!(
    body,
    json!({
      "asker": { "room": ROOM, "via": "road-a", "agentName": "agent-a", "began": 1_000, "by": format!("chat:{ROOM}") },
      "tool": "react",
      "input": { "chat": ROOM, "message": 900, "emoji": "" },
    }),
  );
}

#[tokio::test]
async fn pin_is_asked_on_its_message_or_unpinned_there() {
  let book = Book::default();
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);
  let session = record(data.path(), "agent-a", ROOM, "road-a", 1_000);

  let answered = call(&session, "pin", json!({ "chat": ROOM, "message": 900, "unpin": true })).await;

  assert_eq!(schema_of("pin.json"), input_schema::<PinInput>());
  assert!(!answered.is_error, "{}", answered.plain());
  let (route, body) = asked_of(&book);

  assert_eq!(route.as_str(), "/sends");
  assert_eq!(
    body,
    json!({
      "asker": { "room": ROOM, "via": "road-a", "agentName": "agent-a", "began": 1_000, "by": format!("chat:{ROOM}") },
      "tool": "pin",
      "input": { "chat": ROOM, "message": 900, "unpin": true },
    }),
  );
}

#[tokio::test]
async fn sticker_is_asked_by_its_emoji_alone() {
  let book = Book::default();
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);
  let session = record(data.path(), "agent-a", ROOM, "road-a", 1_000);

  let answered = call(&session, "sticker", json!({ "chat": ROOM, "emoji": ":+1:" })).await;

  assert_eq!(schema_of("sticker.json"), input_schema::<StickerInput>());
  assert!(!answered.is_error, "{}", answered.plain());
  let (route, body) = asked_of(&book);

  assert_eq!(route.as_str(), "/sends");
  assert_eq!(
    body,
    json!({
      "asker": { "room": ROOM, "via": "road-a", "agentName": "agent-a", "began": 1_000, "by": format!("chat:{ROOM}") },
      "tool": "sticker",
      "input": { "chat": ROOM, "emoji": ":+1:" },
    }),
  );
}

#[tokio::test]
async fn a_draw_is_asked_with_its_shape_and_its_label() {
  let book = Book::default();
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);
  let session = record(data.path(), "agent-a", ROOM, "road-a", 1_000);

  let answered = call(
    &session,
    "random_draw",
    json!({
      "chat": ROOM,
      "shape": "dice",
      "count": 2,
      "sides": 6,
      "modifier": 1,
      "label": "who goes first",
    }),
  )
  .await;

  assert_eq!(schema_of("random_draw.json"), input_schema::<RandomDrawInput>());
  assert!(!answered.is_error, "{}", answered.plain());
  let (route, body) = asked_of(&book);

  assert_eq!(route.as_str(), "/sends");
  assert_eq!(
    body,
    json!({
      "asker": { "room": ROOM, "via": "road-a", "agentName": "agent-a", "began": 1_000, "by": format!("chat:{ROOM}") },
      "tool": "random_draw",
      "input": {
      "chat": ROOM,
        "shape": "dice",
        "count": 2,
        "sides": 6,
        "modifier": 1,
        "label": "who goes first",
      },
    }),
  );
}

#[tokio::test]
async fn a_round_its_agent_reset_after_it_began_comes_back_refused_by_the_receiver() {
  let book = Book::default();
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);
  let session = record(data.path(), "agent-a", ROOM, "road-a", 1_000);

  book.answers.lock().unwrap().insert(
    "/sends".to_string(),
    json!({ "lines": [], "refusal": "agent-a was reset after this round began, so nothing the round does is kept any more" }),
  );

  let answered = call(&session, "say", json!({ "chat": ROOM, "text": "late" })).await;
  let (_, body) = asked_of(&book);

  assert!(answered.is_error);
  assert!(answered.plain().contains("reset after this round began"));
  assert_eq!(body["asker"]["began"], 1_000, "the moment goes with the send");
  assert_eq!(routes_of(&book), Vec::from(["/sends"]), "no other unit is asked");
}

#[tokio::test]
async fn a_send_naming_no_room_is_refused_without_asking_even_in_a_rooms_own_round() {
  let book = Book::default();
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);
  let session = record(data.path(), "agent-a", ROOM, "road-a", 1_000);
  let sends = [
    ("say", json!({ "text": "hello" })),
    ("photo", json!({ "pictures": [{ "url": "https://example.org/a.png" }] })),
    ("file", json!({ "files": [{ "path": "/tmp/notes.txt" }] })),
    ("voice", json!({ "path": "/tmp/note.ogg" })),
    ("speak", json!({ "text": "the news" })),
    ("brief", json!({ "kind": "summary", "message": "900", "text": "The backup finished." })),
    ("react", json!({ "message": 900, "emoji": "" })),
    ("pin", json!({ "message": 900 })),
    ("sticker", json!({ "emoji": ":+1:" })),
    ("random_draw", json!({ "shape": "dice" })),
  ];

  // Every entry but the claim and the talk's report, which act in the round's own room where they name none.
  assert_eq!(sends.len(), ENTRIES.len() - 2);

  for (name, arguments) in sends {
    let answered = call(&session, name, arguments).await;

    assert!(
      answered.is_error && answered.plain().contains(UNNAMED_ROOM),
      "{name}: {}",
      answered.plain()
    );
  }

  assert!(book.taken.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_executable_answers_one_request_on_its_standard_streams() {
  let book = Book::default();
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);

  let request = json!({
    "protocol": 1,
    "kind": "call",
    "entry": "bmo/sticker",
    "arguments": { "chat": ROOM, "emoji": ":+1:" },
    "session": {
      "dataRoot": data.path(),
      "runVariables": line_of("agent-a", ROOM, "road-a", 1_000),
    },
  });
  let mut child = tokio::process::Command::new(env!("CARGO_BIN_EXE_send-tool"))
    .env_remove("RECEIVER_ADDRESS")
    .env_remove("RECEIVER_TOKEN")
    .stdin(std::process::Stdio::piped())
    .stdout(std::process::Stdio::piped())
    .spawn()
    .unwrap();

  {
    use tokio::io::AsyncWriteExt;

    let mut input = child.stdin.take().unwrap();

    input.write_all(request.to_string().as_bytes()).await.unwrap();
  }

  let done = child.wait_with_output().await.unwrap();

  assert!(done.status.success());
  assert_eq!(
    serde_json::from_slice::<Value>(&done.stdout).unwrap(),
    json!({ "content": [{ "type": "text", "text": "sent" }], "isError": false }),
  );
  assert_eq!(routes_of(&book), Vec::from(["/sends"]));
}

#[tokio::test]
async fn a_voice_is_claimed_on_the_parts_route_in_the_rounds_own_room_where_none_is_named() {
  let book = Book::default();
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);
  let session = record(data.path(), "agent-a", ROOM, "road-a", 1_000);
  let route = format!("/rooms/{ROOM}/live-parts/900/claim");

  book.answers.lock().unwrap().insert(route.clone(), json!({}));

  let answered = call(&session, "voice_claim", json!({ "message": "900", "name": "Jun" })).await;

  assert_eq!(schema_of("voice_claim.json"), input_schema::<VoiceClaimInput>());
  assert!(!answered.is_error, "{}", answered.plain());
  let (asked, body) = asked_of(&book);

  assert_eq!(asked, route);
  assert_eq!(
    body,
    json!({
      "asker": { "room": ROOM, "via": "road-a", "agentName": "agent-a", "began": 1_000, "by": format!("chat:{ROOM}") },
      "name": "Jun",
    }),
  );
  let gone = "No part of a live talk is held under that message";

  book.answers.lock().unwrap().insert(route, json!({ "code": "no-part", "error": gone }));

  let refused = call(&session, "voice_claim", json!({ "message": "900" })).await;

  assert!(refused.is_error && refused.plain().contains(gone), "{}", refused.plain());
}

#[tokio::test]
async fn a_talk_s_report_goes_to_the_reports_route_of_the_rounds_own_room() {
  let book = Book::default();
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);
  let session = record(data.path(), "agent-a", ROOM, "road-a", 1_000);
  let route = format!("/rooms/{ROOM}/talk-reports");
  let arguments = json!({ "kind": "cancel", "content": "the backup" });

  book.answers.lock().unwrap().insert(route.clone(), json!({}));

  let answered = call(&session, "talk_report", arguments.clone()).await;

  assert_eq!(schema_of("talk_report.json"), input_schema::<TalkReportInput>());
  assert!(!answered.is_error, "{}", answered.plain());

  let (asked, body) = asked_of(&book);

  assert_eq!(asked, route);
  assert_eq!((body["kind"].as_str(), body["content"].as_str()), (Some("cancel"), Some("the backup")));

  let gone = "Only a live talk's own session hands words over";

  book
    .answers
    .lock()
    .unwrap()
    .insert(route, json!({ "code": "not-talk-session", "error": gone }));

  let refused = call(&session, "talk_report", arguments).await;

  assert!(refused.is_error && refused.plain().contains(gone), "{}", refused.plain());
}
