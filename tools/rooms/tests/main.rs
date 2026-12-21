//! The rooms tool: its entries and the schemas its manifest names, one supervisor added to a room or taken off
//! it, the room added on the owner's word through the receiver's own route, the receiver's own refusals passed back,
//! the rooms and contacts listed by name so the owner picks, and an answer watch opened for the round's agent.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::Json;
use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, Uri};
use serde_json::{Value, json};
use tempfile::tempdir;

use room_calls::line::NO_ROOM;
use rooms_tool::{ENTRIES, call};
use tool_call::{Session, differences};

const ROOM: i64 = 4_200;
const TOKEN: &str = "quiet";

// A unit stood in for on a loopback port: every request kept in order, each path answered as the test set it.
#[derive(Clone, Default)]
struct Book {
  taken: Arc<Mutex<Vec<(String, Value)>>>,
  answers: Arc<Mutex<BTreeMap<String, (u16, Value)>>>,
}

// A room as `GET /rooms/{roomId}` reads it, which the receiver answers a room it added with.
fn room() -> Value {
  json!({
    "id": ROOM,
    "title": "a room",
    "messageCount": 0,
    "lastMessageAt": null,
    "pinned": false,
    "senders": [],
    "supervisors": [],
    "ownerRoom": false,
    "registered": true,
    "listened": false,
    "workRoom": ROOM,
    "added": true,
    "privateOf": null,
    "sealed": false,
  })
}

async fn stood(book: Book) -> String {
  async fn answered(State(book): State<Book>, uri: Uri, body: Bytes) -> (StatusCode, Json<Value>) {
    let path = uri.path().to_owned();
    let said: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);

    book.taken.lock().unwrap().push((path.clone(), said));
    let (status, answer) = book.answers.lock().unwrap().get(&path).cloned().unwrap_or_else(|| {
      // The account a call acts as, where the test names none: the administrator's.
      if path == "/acting-account" {
        (200, json!({ "supervisor": null, "account": 1, "administrator": true }))
      } else {
        (201, room())
      }
    });

    (StatusCode::from_u16(status).unwrap(), Json(answer))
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

// The variables of the round the call is made in.
fn line() -> BTreeMap<String, String> {
  BTreeMap::from([
    ("BMO_RUN_CHAT".to_owned(), ROOM.to_string()),
    ("BMO_RUN_MESSAGES".to_owned(), "7".to_owned()),
  ])
}

// A call's record: the data root naming the stood receiver, and the round the call is made in.
fn record(data_root: &Path) -> Session {
  Session {
    data_root: data_root.to_path_buf(),
    run_variables: line(),
    ..Session::default()
  }
}

fn taken(book: &Book) -> Vec<(String, Value)> {
  book.taken.lock().unwrap().clone()
}

#[test]
fn the_entries_the_manifest_names_are_answered_and_their_schemas_stand_beside() {
  for name in [
    "room_open",
    "room_list",
    "room_supervisor_add",
    "room_supervisor_remove",
    "room_add",
    "answer_watch_open",
    "answer_watch_list",
    "answer_watch_close",
  ] {
    assert!(ENTRIES.iter().any(|entry| entry.name == name), "{name} is answered");
  }

  for entry in ENTRIES {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(entry.input);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|why| panic!("{path:?}: {why}"));
    let schema: serde_json::Value =
      serde_json::from_str(&text).unwrap_or_else(|why| panic!("{path:?}: {why}"));

    assert_eq!(schema["type"], "object", "{path:?}");
    assert_eq!(schema["additionalProperties"], false, "{path:?}");
  }

  assert_eq!(differences(Path::new(env!("CARGO_MANIFEST_DIR")), ENTRIES), Vec::<String>::new());
  assert!(
    ENTRIES.iter().all(|entry| entry.name != "room_supervisors"),
    "no entry writes a room's whole list of supervisors"
  );
}

#[tokio::test]
async fn one_supervisor_is_added_to_a_room_or_taken_off_it_and_no_whole_list_is_sent() {
  let book = Book::default();
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);
  let session = record(data.path());

  let added =
    call(&session, "room_supervisor_add", json!({ "roomId": ROOM, "supervisor": "agent-b" })).await;
  let removed =
    call(&session, "room_supervisor_remove", json!({ "roomId": ROOM, "supervisor": "agent-c" })).await;

  assert!(!added.is_error, "{}", added.plain());
  assert!(!removed.is_error, "{}", removed.plain());
  assert_eq!(
    taken(&book),
    vec![
      (format!("/rooms/{ROOM}/supervisors"), json!({ "supervisor": "agent-b" })),
      (format!("/rooms/{ROOM}/supervisors/agent-c"), Value::Null),
    ]
  );

  let blank = call(&session, "room_supervisor_remove", json!({ "roomId": ROOM, "supervisor": " " })).await;

  assert!(blank.is_error, "{}", blank.plain());
  assert!(blank.plain().contains("call again with supervisor"), "{}", blank.plain());
  assert_eq!(taken(&book).len(), 2, "a call naming no supervisor was asked of the receiver");
}

#[tokio::test]
async fn the_room_named_is_added_through_the_receivers_own_route() {
  let book = Book::default();
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);
  let session = record(data.path());

  let answered = call(&session, "room_add", json!({ "provider": "telegram", "roomId": 5 })).await;

  assert!(!answered.is_error, "{}", answered.plain());
  let asked = taken(&book);

  assert_eq!(asked.len(), 2, "{asked:?}");
  assert_eq!(asked[0].0, "/acting-account", "the account the call acts as is read first");
  assert_eq!(asked[1].0, "/rooms");
  assert_eq!(
    asked[1].1,
    json!({ "provider": "telegram", "roomId": 5, "accountId": 1 }),
    "the room is added through the acting account"
  );
}

#[tokio::test]
async fn a_room_added_already_is_refused_in_the_receivers_own_words() {
  let book = Book::default();
  book.answers.lock().unwrap().insert(
    "/rooms".to_owned(),
    (409, json!({ "code": "room-added", "error": "room 5 was added already" })),
  );
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);
  let session = record(data.path());

  let answered = call(&session, "room_add", json!({ "provider": "telegram", "roomId": 5 })).await;

  assert!(answered.is_error, "{}", answered.plain());
  assert!(answered.plain().contains("room 5 was added already"), "{}", answered.plain());
}

#[tokio::test]
async fn a_room_not_named_exactly_lists_the_providers_rooms_and_contacts_by_name() {
  let book = Book::default();
  {
    let mut answers = book.answers.lock().unwrap();

    answers.insert(
      "/providers".to_owned(),
      (
        200,
        json!({
          "items": [{
            "key": "telegram",
            "label": "Telegram",
            "listsRooms": true,
            "listsContacts": true,
            "startsChats": true,
            "startsGroups": true,
          }],
          "more": false,
        }),
      ),
    );
    answers.insert(
      "/providers/telegram/rooms".to_owned(),
      (
        200,
        json!({
          "items": [{
            "id": 1,
            "title": "Bongboss",
            "privateTo": 9,
            "held": false,
            "added": false,
          }],
          "more": false,
        }),
      ),
    );
    answers.insert(
      "/providers/telegram/contacts".to_owned(),
      (
        200,
        json!({
          "items": [{
            "id": 9,
            "name": "Bongboss",
            "kind": "bot",
            "roomId": 1,
            "held": false,
            "added": false,
          }],
          "more": false,
        }),
      ),
    );
  }
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);
  let session = record(data.path());

  let answered = call(&session, "room_add", json!({ "provider": "telegram" })).await;

  assert!(!answered.is_error, "{}", answered.plain());
  let said = answered.plain();

  assert!(said.contains("Bongboss"), "{said}");
  assert!(said.contains("- 1 \"Bongboss\", one-to-one with 9, not added"), "{said}");
  assert!(said.contains("- 9 Bongboss, bot, room 1, not added"), "{said}");
  assert!(
    taken(&book).iter().all(|(path, _)| path != "/rooms"),
    "a listing added a room: {:?}",
    taken(&book)
  );
}

#[tokio::test]
async fn a_noun_step_acts_as_the_rounds_agent_and_a_call_in_no_agents_round_is_refused() {
  let book = Book::default();

  book.answers.lock().unwrap().insert(
    "/acting-account".to_owned(),
    (200, json!({ "supervisor": "agent-a", "account": 7, "administrator": false })),
  );
  book
    .answers
    .lock()
    .unwrap()
    .insert("/default-answerer".to_owned(), (200, json!({ "supervisor": "agent-a" })));

  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);

  let mut session = record(data.path());
  let alone = call(&session, "default_answerer", json!({ "step": "show" })).await;

  assert!(alone.is_error, "{}", alone.plain());
  assert!(alone.plain().contains("stands in no agent's round"), "{}", alone.plain());
  assert!(taken(&book).is_empty(), "nothing is asked of the receiver");

  session.run_variables.insert("BMO_RUN_AGENT".to_owned(), "agent-a".to_owned());

  let shown = call(&session, "default_answerer", json!({ "step": "show" })).await;
  let paths: Vec<String> = taken(&book).into_iter().map(|(path, _)| path).collect();

  assert!(!shown.is_error, "{}", shown.plain());
  assert_eq!(paths, vec!["/acting-account", "/default-answerer"]);
}

// A receiver that takes the bearers named alone, every bearer a call carried kept in order.
async fn taking(bearers: &'static [&'static str], carried: Arc<Mutex<Vec<String>>>) -> String {
  let answered = move |headers: HeaderMap| {
    let carried = carried.clone();

    async move {
      let bearer = headers.get("authorization").and_then(|value| value.to_str().ok()).unwrap_or_default();
      let bearer = bearer.strip_prefix("Bearer ").unwrap_or_default().to_owned();
      let status = if bearers.contains(&bearer.as_str()) { StatusCode::OK } else { StatusCode::FORBIDDEN };

      carried.lock().unwrap().push(bearer);

      (status, Json(json!({})))
    }
  };
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move { axum::serve(listener, Router::new().fallback(answered)).await.unwrap() });

  base
}

#[tokio::test]
async fn a_call_goes_under_the_agencys_key_and_once_more_under_the_token_where_the_key_is_refused() {
  for (bearers, expected) in [
    (&["key-of-the-agency"] as &[&str], vec!["key-of-the-agency"]),
    (&[TOKEN], vec!["key-of-the-agency", TOKEN]),
  ] {
    let carried = Arc::new(Mutex::new(Vec::new()));
    let data = tempdir().unwrap();

    write_env(data.path(), taking(bearers, carried.clone()).await);
    std::fs::create_dir_all(data.path().join("env/identity")).unwrap();
    std::fs::write(data.path().join("env/identity/agency.token"), "key-of-the-agency\n").unwrap();

    let answer = call(
      &record(data.path()),
      "room_supervisor_add",
      json!({ "roomId": ROOM, "supervisor": "agent-a" }),
    )
    .await;

    assert_eq!(
      *carried.lock().unwrap(),
      expected,
      "{}",
      serde_json::to_string(&answer).unwrap_or_default()
    );
  }
}

#[tokio::test]
async fn an_answer_watch_is_opened_for_the_rounds_agent_in_its_room() {
  let book = Book::default();
  let base = stood(book.clone()).await;
  let data = tempdir().unwrap();
  write_env(data.path(), base);
  let asked = json!({ "person": "500", "asked": "a", "awaited": "b", "why": "c", "then": "d" });
  let mut session = record(data.path());

  let nobody = call(&session, "answer_watch_open", asked.clone()).await;

  assert!(nobody.is_error, "{}", nobody.plain());
  assert!(taken(&book).is_empty());

  session.run_variables.insert("BMO_RUN_AGENT".to_owned(), "agent-a".to_owned());
  let opened = call(&session, "answer_watch_open", asked.clone()).await;

  assert!(!opened.is_error, "{}", opened.plain());
  let mut sent = asked.clone();
  sent["chat"] = json!(ROOM);
  assert_eq!(taken(&book), vec![("/supervisors/agent-a/watches".to_owned(), sent)]);

  session.run_variables.remove("BMO_RUN_CHAT");
  let nowhere = call(&session, "answer_watch_open", asked).await;

  assert!(nowhere.is_error && nowhere.plain().contains(NO_ROOM), "{}", nowhere.plain());
}
