//! The room and message nouns (docs/verbs.md): each step asks the receiver's own route as the account the call acts
//! as, what the console judges before it calls is judged the same way, and a step the agent road cannot judge is
//! refused with who may do it and the next step, asking nothing.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use axum::Json;
use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use serde_json::{Map, Value, json};

use room_calls::reach::OUTSIDE;
use room_calls::verbs::{Actor, Noun, Receiver, Refusal, Request, Step};

const ROOM: i64 = -9_001;
const OTHER: i64 = 4_200;
const MEMBER: Actor = Actor {
  account: 7,
  room: None,
  administrator: false,
  folders: Vec::new(),
};
const ADMINISTRATOR: Actor = Actor {
  account: 1,
  room: None,
  administrator: true,
  folders: Vec::new(),
};

/// One request the stand-in took: its method and path, its query, its body and the `Owner-Key` it carried.
#[derive(Clone, Debug)]
struct Taken {
  route: String,
  query: String,
  body: Value,
  raw: String,
  kind: Option<String>,
  owner_key: Option<String>,
}

// A receiver stood in for on a loopback port: every request kept in order, each route answered as the test set it,
// and every other one answered with an empty object.
#[derive(Clone, Default)]
struct Book {
  taken: Arc<Mutex<Vec<Taken>>>,
  answers: Arc<Mutex<BTreeMap<String, (u16, Value)>>>,
}

impl Book {
  fn answer(&self, route: &str, status: u16, answer: Value) {
    self.answers.lock().unwrap().insert(route.to_owned(), (status, answer));
  }

  fn taken(&self) -> Vec<Taken> {
    self.taken.lock().unwrap().clone()
  }

  fn routes(&self) -> Vec<String> {
    self.taken().into_iter().map(|taken| taken.route).collect()
  }

  // The writes asked: every request but a read.
  fn writes(&self) -> Vec<Taken> {
    self.taken().into_iter().filter(|taken| !taken.route.starts_with("GET ")).collect()
  }
}

async fn stood(book: &Book) -> Receiver {
  async fn answered(
    State(book): State<Book>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
  ) -> (StatusCode, Json<Value>) {
    let route = format!("{method} {}", uri.path());
    let taken = Taken {
      route: route.clone(),
      query: uri.query().unwrap_or_default().to_owned(),
      body: serde_json::from_slice(&body).unwrap_or(Value::Null),
      raw: String::from_utf8_lossy(&body).into_owned(),
      kind: headers.get("content-type").and_then(|value| value.to_str().ok()).map(str::to_owned),
      owner_key: headers.get("owner-key").and_then(|value| value.to_str().ok()).map(str::to_owned),
    };

    book.taken.lock().unwrap().push(taken);
    let (status, answer) = book.answers.lock().unwrap().get(&route).cloned().unwrap_or((200, json!({})));

    (StatusCode::from_u16(status).unwrap(), Json(answer))
  }

  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  let served = Router::new().fallback(answered).with_state(book.clone());

  tokio::spawn(async move { axum::serve(listener, served).await.unwrap() });

  Receiver::new(&base, "quiet").unwrap()
}

// A book in which the member reads ROOM as a member, and ROOM is on the record alone.
fn member_reads(book: &Book) {
  book.answer("GET /accounts/7/rooms", 200, json!({ "rooms": [ROOM] }));
  book.answer("GET /accounts/1/rooms", 200, json!({ "rooms": [ROOM] }));
  book.answer(
    &format!("GET /rooms/{ROOM}/members"),
    409,
    json!({ "code": "record-only-room", "error": "the room stands on the record alone" }),
  );
}

fn request(step: Step) -> Request {
  Request {
    step,
    room: None,
    key: None,
    set: Map::new(),
    add: Map::new(),
    remove: Map::new(),
    filter: Map::new(),
    dry_run: None,
  }
}

fn keyed(step: Step, key: Value) -> Request {
  Request {
    key: Some(key),
    ..request(step)
  }
}

fn in_room(step: Step, key: Option<Value>) -> Request {
  Request {
    room: Some(ROOM),
    key,
    ..request(step)
  }
}

fn object(value: Value) -> Map<String, Value> {
  value.as_object().cloned().unwrap()
}

async fn refused(noun: Noun, actor: Actor, asked: Request, book: &Book) -> Refusal {
  let receiver = stood(book).await;

  noun.run(&receiver, &actor, &asked).await.expect_err("the step is refused")
}

async fn worked(noun: Noun, actor: Actor, asked: Request, book: &Book) -> Value {
  let receiver = stood(book).await;

  noun.run(&receiver, &actor, &asked).await.unwrap_or_else(|why| panic!("refused: {why}"))
}

#[tokio::test]
async fn the_acting_account_is_asked_of_the_receiver_for_the_supervisor_of_the_round() {
  let book = Book::default();

  book.answer(
    "GET /acting-account",
    200,
    json!({ "supervisor": "agent-a", "account": 7, "administrator": false }),
  );

  let receiver = stood(&book).await;
  let actor = receiver.actor(Some("agent-a")).await.unwrap();

  assert_eq!(actor, MEMBER);
  assert_eq!(book.taken()[0].query, "supervisor=agent-a");
}

#[tokio::test]
async fn a_call_naming_no_agent_refuses_with_who_acts_and_the_next_step() {
  let book = Book::default();

  book.answer(
    "GET /acting-account",
    409,
    json!({ "code": "no-agent", "error": "a call naming no agent acts as no account" }),
  );

  let refusal = stood(&book).await.actor(None).await.unwrap_err();

  assert!(refusal.why.contains("409 no-agent"), "{refusal}");
  assert!(
    refusal.to_string().contains("Who may: an agent acts as its own owner account"),
    "{refusal}"
  );
  assert_eq!(book.taken()[0].query, "");
}

#[tokio::test]
async fn the_rooms_listed_are_those_the_account_reads_and_the_administrator_reads_the_platforms_own() {
  let book = Book::default();
  let rooms = json!({ "items": [
    { "id": ROOM, "privateOf": null, "sealed": false },
    { "id": OTHER, "privateOf": null, "sealed": false },
    { "id": 77, "privateOf": 9, "sealed": false },
  ], "more": false });

  book.answer("GET /rooms", 200, rooms);
  book.answer("GET /accounts/7/rooms", 200, json!({ "rooms": [ROOM] }));
  book.answer("GET /accounts/1/rooms", 200, json!({ "rooms": [] }));
  book.answer(&format!("GET /rooms/{ROOM}/leaders"), 200, json!({ "leaders": [7], "units": [] }));
  book.answer(&format!("GET /rooms/{OTHER}/leaders"), 200, json!({ "leaders": [], "units": [] }));

  let listed = worked(Noun::Room, MEMBER, request(Step::List), &book).await;
  let ids: Vec<i64> = listed["items"]
    .as_array()
    .unwrap()
    .iter()
    .map(|room| room["id"].as_i64().unwrap())
    .collect();

  assert_eq!(ids, vec![ROOM]);

  let listed = worked(Noun::Room, ADMINISTRATOR, request(Step::List), &book).await;
  let ids: Vec<i64> = listed["items"]
    .as_array()
    .unwrap()
    .iter()
    .map(|room| room["id"].as_i64().unwrap())
    .collect();

  assert_eq!(
    ids,
    vec![OTHER],
    "a room an account leads and another account's private room are not his"
  );
}

#[tokio::test]
async fn a_room_shown_carries_its_chat_services_for_the_administrator_alone() {
  let book = Book::default();

  member_reads(&book);

  let shown = worked(Noun::Room, MEMBER, keyed(Step::Show, json!(ROOM)), &book).await;

  assert!(shown["providers"].is_null());
  assert!(!book.routes().contains(&format!("GET /rooms/{ROOM}/providers")));

  let shown = worked(Noun::Room, ADMINISTRATOR, keyed(Step::Show, json!(ROOM)), &book).await;

  assert!(shown["providers"].is_object());
  assert!(book.routes().contains(&format!("GET /rooms/{ROOM}/archive")));
}

#[tokio::test]
async fn a_room_the_account_does_not_read_is_refused_before_anything_is_written() {
  let book = Book::default();

  book.answer("GET /accounts/7/rooms", 200, json!({ "rooms": [] }));

  let mut asked = keyed(Step::Set, json!(OTHER));

  asked.set = object(json!({ "title": "a new title" }));

  let refusal = refused(Noun::Room, MEMBER, asked, &book).await;

  assert!(refusal.why.contains("does not read room 4200"), "{refusal}");
  assert!(refusal.next.contains("room members screen"), "{refusal}");
  assert!(book.writes().is_empty());
}

#[tokio::test]
async fn a_telegram_group_the_linked_sender_spoke_in_is_read_and_a_room_it_never_spoke_in_refused() {
  const GROUP: i64 = -1_002_345_678;
  let book = Book::default();

  book.answer("GET /accounts/7/rooms", 200, json!({ "rooms": [] }));
  book.answer("GET /accounts/7/linked-rooms", 200, json!({ "rooms": [GROUP], "senders": [55_501] }));
  book.answer(
    "GET /rooms",
    200,
    json!({ "items": [
      { "id": GROUP, "privateOf": null, "sealed": false },
      { "id": OTHER, "privateOf": null, "sealed": false },
    ], "more": false }),
  );

  let listed = worked(Noun::Room, MEMBER, request(Step::List), &book).await;
  let ids: Vec<i64> = listed["items"]
    .as_array()
    .unwrap()
    .iter()
    .map(|room| room["id"].as_i64().unwrap())
    .collect();

  assert_eq!(ids, vec![GROUP]);

  worked(Noun::Room, MEMBER, keyed(Step::Show, json!(GROUP)), &book).await;

  let mut messages = in_room(Step::List, None);

  messages.room = Some(GROUP);
  worked(Noun::Message, MEMBER, messages, &book).await;

  assert!(book.routes().contains(&format!("GET /rooms/{GROUP}/archive")));
  assert!(book.routes().contains(&format!("GET /rooms/{GROUP}/messages")));

  let refusal = refused(Noun::Room, MEMBER, keyed(Step::Show, json!(OTHER)), &book).await;

  assert!(refusal.why.contains("does not read room 4200"), "{refusal}");
  assert!(!book.routes().contains(&format!("GET /rooms/{OTHER}")));
}

#[tokio::test]
async fn a_room_set_changes_only_the_fields_it_names_each_as_the_actor() {
  let book = Book::default();

  member_reads(&book);

  let mut asked = keyed(Step::Set, json!(ROOM));

  asked.set = object(json!({ "title": "a new title", "archived": true }));
  worked(Noun::Room, MEMBER, asked, &book).await;

  let writes = book.writes();

  assert_eq!(writes.len(), 2);
  assert_eq!(writes[0].route, format!("PUT /rooms/{ROOM}/title"));
  assert_eq!(writes[0].query, "account=7");
  assert_eq!(writes[0].body, json!({ "title": "a new title" }));
  assert_eq!(writes[1].route, format!("PUT /rooms/{ROOM}/archive"));
  assert_eq!(writes[1].query, "by=7");
  assert_eq!(writes[1].body, json!({ "archived": true }));
}

#[tokio::test]
async fn a_room_lock_the_receiver_refuses_carries_who_governs_the_room() {
  let book = Book::default();

  member_reads(&book);
  book.answer(
    &format!("PUT /rooms/{ROOM}/archive"),
    403,
    json!({ "code": "not-room-leader", "error": "account 7 governs no part of the room" }),
  );

  let mut asked = keyed(Step::Set, json!(ROOM));

  asked.set = object(json!({ "archived": true }));

  let refusal = refused(Noun::Room, MEMBER, asked, &book).await;

  assert!(refusal.why.contains("403 not-room-leader"), "{refusal}");
  assert!(refusal.who.contains("the room's leader"), "{refusal}");
}

#[tokio::test]
async fn a_room_is_pinned_and_unpinned_by_the_administrator_alone() {
  let book = Book::default();

  member_reads(&book);

  let mut asked = keyed(Step::Set, json!(ROOM));

  asked.set = object(json!({ "pinned": true }));

  let refusal = refused(Noun::Room, MEMBER, asked.clone(), &book).await;

  assert!(refusal.why.contains("the platform administrator's alone"), "{refusal}");
  assert!(book.writes().is_empty());

  worked(Noun::Room, ADMINISTRATOR, asked, &book).await;

  let mut unpin = keyed(Step::Set, json!(ROOM));

  unpin.set = object(json!({ "pinned": false }));
  worked(Noun::Room, ADMINISTRATOR, unpin, &book).await;

  let writes = book.writes();

  assert_eq!(writes[0].route, "POST /pinned-rooms");
  assert_eq!(writes[0].body, json!({ "room": ROOM, "account": 1 }));
  assert_eq!(writes[1].route, format!("DELETE /pinned-rooms/{ROOM}"));
  assert_eq!(writes[1].query, "account=1");
}

#[tokio::test]
async fn a_set_naming_nothing_or_a_field_it_does_not_take_is_refused_asking_nothing() {
  let book = Book::default();

  let refusal = refused(Noun::Room, MEMBER, keyed(Step::Set, json!(ROOM)), &book).await;

  assert!(refusal.why.contains("names nothing to change"), "{refusal}");

  let mut asked = keyed(Step::Set, json!(ROOM));

  asked.set = object(json!({ "mode": "avatar" }));

  let refusal = refused(Noun::Room, MEMBER, asked, &book).await;

  assert!(refusal.why.contains("takes no field mode"), "{refusal}");
  assert!(book.taken().is_empty());
}

#[tokio::test]
async fn a_room_removal_previews_first_and_is_the_administrators_alone() {
  let book = Book::default();

  member_reads(&book);

  let refusal = refused(Noun::Room, MEMBER, keyed(Step::Remove, json!(ROOM)), &book).await;

  assert!(
    refusal.why.contains("a room's removal is the platform administrator's alone"),
    "{refusal}"
  );

  worked(Noun::Room, ADMINISTRATOR, keyed(Step::Remove, json!(ROOM)), &book).await;

  let mut confirmed = keyed(Step::Remove, json!(ROOM));

  confirmed.dry_run = Some(false);
  worked(Noun::Room, ADMINISTRATOR, confirmed, &book).await;

  let writes = book.writes();

  assert_eq!(writes[0].route, format!("DELETE /rooms/{ROOM}"));
  assert_eq!(writes[0].query, "by=1&account=1&dryRun=true");
  assert_eq!(writes[1].query, "by=1&account=1&dryRun=false");
}

#[tokio::test]
async fn a_room_is_not_added_on_this_noun() {
  let refusal = refused(Noun::Room, MEMBER, request(Step::Add), &Book::default()).await;

  assert!(refusal.next.contains("bmo/room_open"), "{refusal}");
}

#[tokio::test]
async fn a_member_is_let_in_once_the_entry_check_lets_the_actor() {
  let book = Book::default();

  member_reads(&book);
  book.answer(&format!("GET /rooms/{ROOM}/accounts/9/entry"), 200, json!({ "allowed": true }));

  worked(Noun::RoomMember, MEMBER, in_room(Step::Add, Some(json!(9))), &book).await;

  let entry = book.taken().into_iter().find(|taken| taken.route.ends_with("/entry")).unwrap();
  let writes = book.writes();

  assert_eq!(entry.query, "by=7&act=let-in");
  assert_eq!(writes.len(), 1);
  assert_eq!(writes[0].route, format!("PUT /rooms/{ROOM}/accounts/9"));
  assert_eq!(writes[0].body, json!({ "by": 7 }));
}

#[tokio::test]
async fn several_members_are_let_in_by_one_call() {
  let book = Book::default();

  member_reads(&book);
  book.answer(&format!("GET /rooms/{ROOM}/accounts/9/entry"), 200, json!({ "allowed": true }));
  book.answer(&format!("GET /rooms/{ROOM}/accounts/10/entry"), 200, json!({ "allowed": true }));

  worked(Noun::RoomMember, MEMBER, in_room(Step::Add, Some(json!([9, 10]))), &book).await;

  let writes = book.writes();

  assert_eq!(writes[0].route, format!("POST /rooms/{ROOM}/accounts"));
  assert_eq!(writes[0].body, json!({ "accounts": [9, 10], "by": 7 }));
}

#[tokio::test]
async fn a_member_the_entry_check_refuses_is_not_let_in() {
  let book = Book::default();

  member_reads(&book);
  book.answer(&format!("GET /rooms/{ROOM}/accounts/9/entry"), 200, json!({ "allowed": false }));

  let refusal = refused(Noun::RoomMember, MEMBER, in_room(Step::Add, Some(json!(9))), &book).await;

  assert!(
    refusal.why.contains("does not let account 7 let account 9 into room -9001"),
    "{refusal}"
  );
  assert!(refusal.who.contains("granted the right"), "{refusal}");
  assert!(book.writes().is_empty());
}

#[tokio::test]
async fn no_one_is_let_into_a_room_a_chat_service_carries_nor_a_unit_on_this_road() {
  let book = Book::default();

  book.answer("GET /accounts/7/rooms", 200, json!({ "rooms": [ROOM] }));
  book.answer(&format!("GET /rooms/{ROOM}/members"), 200, json!({ "members": [] }));

  let refusal = refused(Noun::RoomMember, MEMBER, in_room(Step::Add, Some(json!(9))), &book).await;

  assert!(refusal.why.contains("carried by a chat service"), "{refusal}");

  let mut unit = in_room(Step::Add, None);

  unit.set = object(json!({ "unit": 3 }));

  let refusal = refused(Noun::RoomMember, MEMBER, unit, &book).await;

  assert!(refusal.who.contains("the console's room members screen"), "{refusal}");
  assert!(book.writes().is_empty());
}

#[tokio::test]
async fn a_member_is_taken_out_after_the_entry_check_and_leaves_without_one() {
  let book = Book::default();

  member_reads(&book);
  book.answer(&format!("GET /rooms/{ROOM}/accounts/9/entry"), 200, json!({ "allowed": true }));

  worked(Noun::RoomMember, MEMBER, in_room(Step::Remove, Some(json!(9))), &book).await;
  worked(Noun::RoomMember, MEMBER, in_room(Step::Remove, Some(json!(7))), &book).await;

  let entries: Vec<String> = book
    .taken()
    .into_iter()
    .filter(|taken| taken.route.ends_with("/entry"))
    .map(|taken| taken.query)
    .collect();
  let writes = book.writes();

  assert_eq!(entries, vec!["by=7&act=take-out"]);
  assert_eq!(writes[0].route, format!("DELETE /rooms/{ROOM}/accounts/9"));
  assert_eq!(writes[1].route, format!("DELETE /rooms/{ROOM}/accounts/7"));
  assert_eq!(writes[1].query, "by=7");
}

#[tokio::test]
async fn members_are_listed_and_one_shown_with_its_rights() {
  let book = Book::default();

  member_reads(&book);

  worked(Noun::RoomMember, MEMBER, in_room(Step::List, None), &book).await;
  worked(Noun::RoomMember, MEMBER, in_room(Step::Show, Some(json!(9))), &book).await;

  let routes = book.routes();
  let grants = book.taken().into_iter().find(|taken| taken.route.ends_with("/grants")).unwrap();

  assert!(routes.contains(&format!("GET /rooms/{ROOM}/accounts")));
  assert_eq!(grants.query, "by=7");
}

#[tokio::test]
async fn a_members_rights_change_one_at_a_time() {
  let book = Book::default();

  member_reads(&book);

  let mut asked = in_room(Step::Set, Some(json!(9)));

  asked.add = object(json!({ "rights": "let-in" }));
  asked.remove = object(json!({ "rights": ["take-out"] }));
  worked(Noun::RoomMember, MEMBER, asked, &book).await;

  let writes = book.writes();

  assert_eq!(writes[0].route, format!("PUT /rooms/{ROOM}/accounts/9/grants"));
  assert_eq!(writes[0].body, json!({ "by": 7, "right": "let-in" }));
  assert_eq!(writes[1].route, format!("DELETE /rooms/{ROOM}/accounts/9/grants"));
  assert_eq!(writes[1].query, "by=7&right=take-out");

  let mut wrong = in_room(Step::Set, Some(json!(9)));

  wrong.add = object(json!({ "rights": "own" }));

  let refusal = refused(Noun::RoomMember, MEMBER, wrong, &book).await;

  assert!(refusal.why.contains("no right a member holds"), "{refusal}");
}

#[tokio::test]
async fn a_supervisor_is_turned_off_in_a_room_by_the_administrator_alone() {
  let book = Book::default();

  member_reads(&book);

  let mut asked = in_room(Step::Set, Some(json!("agent-a")));

  asked.set = object(json!({ "on": false }));

  let refusal = refused(Noun::RoomAnswerer, MEMBER, asked.clone(), &book).await;

  assert!(refusal.why.contains("the platform administrator's alone"), "{refusal}");

  worked(Noun::RoomAnswerer, ADMINISTRATOR, asked, &book).await;
  worked(Noun::RoomAnswerer, MEMBER, in_room(Step::List, None), &book).await;

  let writes = book.writes();

  assert_eq!(writes.len(), 1);
  assert_eq!(writes[0].route, format!("PUT /rooms/{ROOM}/supervisors/agent-a/answering"));
  assert_eq!(writes[0].query, "account=1");
  assert_eq!(writes[0].body, json!({ "on": false }));
  assert!(book.routes().contains(&format!("GET /rooms/{ROOM}/answerers")));
}

#[tokio::test]
async fn a_picture_is_set_from_a_file_and_removed_as_the_actor() {
  let book = Book::default();
  let folder = tempfile::tempdir().unwrap();
  let picture = folder.path().join("face.png");

  std::fs::write(&picture, b"a picture").unwrap();
  member_reads(&book);

  // The picture is read in this process, so the actor holds the folder it stands in.
  let holding = Actor {
    folders: vec![folder.path().to_path_buf()],
    ..MEMBER
  };
  let mut asked = keyed(Step::Set, json!(format!("room/{ROOM}")));

  asked.set = object(json!({ "path": picture.to_string_lossy() }));
  worked(Noun::Avatar, holding, asked, &book).await;
  worked(Noun::Avatar, MEMBER, keyed(Step::Remove, json!("agent/agent-a")), &book).await;

  let writes = book.writes();

  assert_eq!(writes[0].route, format!("PUT /avatars/room/{ROOM}"));
  assert_eq!(writes[0].owner_key.as_deref(), Some("7"));
  assert_eq!(writes[0].query, "account=7");
  assert!(
    writes[0]
      .kind
      .as_deref()
      .is_some_and(|kind| kind.starts_with("multipart/form-data; boundary="))
  );
  assert!(writes[0].raw.contains(r#"name="picture"; filename="face.png""#), "{}", writes[0].raw);
  assert!(writes[0].raw.contains("\r\n\r\na picture\r\n--"), "{}", writes[0].raw);
  assert_eq!(writes[1].route, "DELETE /avatars/agent/agent-a");

  let refusal = refused(Noun::Avatar, MEMBER, keyed(Step::Remove, json!("sticker/1")), &book).await;

  assert!(refusal.why.contains("not <kind>/<subject>"), "{refusal}");
}

// A picture beyond the folders the caller holds is refused in the one sentence, whether it stands or not, and
// nothing of it is read or written.
#[tokio::test]
async fn a_picture_beyond_the_callers_own_folders_is_refused_without_saying_whether_it_stands() {
  let book = Book::default();
  let folder = tempfile::tempdir().unwrap();
  let held = folder.path().join("face.png");
  let absent = folder.path().join("absent.png");

  std::fs::write(&held, b"the owner's picture").unwrap();
  member_reads(&book);

  let holding = Actor {
    folders: vec![folder.path().join("mine")],
    ..MEMBER
  };

  for named in [held, absent] {
    let mut asked = keyed(Step::Set, json!(format!("room/{ROOM}")));

    asked.set = object(json!({ "path": named.to_string_lossy() }));

    let refusal = refused(Noun::Avatar, holding.clone(), asked, &book).await;

    assert_eq!(refusal.why, format!("path-outside: {OUTSIDE}"), "{refusal}");
  }

  assert!(book.writes().is_empty(), "no picture was handed over");
}

#[tokio::test]
async fn the_notice_switches_are_the_acting_accounts_own() {
  let book = Book::default();

  worked(Noun::NoticeSwitch, MEMBER, request(Step::List), &book).await;

  assert_eq!(book.taken()[0].owner_key.as_deref(), Some("7"), "listed for the acting account");

  let mut asked = keyed(Step::Set, json!("rest"));

  asked.set = object(json!({ "on": false }));
  worked(Noun::NoticeSwitch, MEMBER, asked, &book).await;

  let writes = book.writes();

  assert_eq!(writes[0].route, "PUT /notice-switches/rest");
  assert_eq!(writes[0].body, json!({ "on": false }));
  assert_eq!(
    writes[0].owner_key.as_deref(),
    Some("7"),
    "set in the acting account's own private room"
  );
}

#[tokio::test]
async fn the_default_answerer_is_read_by_anyone_and_set_by_nobody() {
  let book = Book::default();

  worked(Noun::DefaultAnswerer, MEMBER, request(Step::Show), &book).await;

  let mut asked = request(Step::Set);

  asked.set = object(json!({ "supervisor": "agent-b" }));

  // The platform's own BMO is the receiver's configured agent, which no call changes.
  for actor in [MEMBER, ADMINISTRATOR] {
    let refusal = refused(Noun::DefaultAnswerer, actor, asked.clone(), &book).await;

    assert!(refusal.to_string().contains("configured agent"), "{refusal}");
  }

  assert!(book.writes().is_empty());
}

#[tokio::test]
async fn messages_are_listed_searched_and_narrowed_to_the_pinned_ones() {
  let book = Book::default();

  member_reads(&book);

  let mut searched = in_room(Step::List, None);

  searched.filter = object(json!({ "q": "lunch", "limit": 5 }));
  worked(Noun::Message, MEMBER, searched, &book).await;

  let mut pinned = in_room(Step::List, None);

  pinned.filter = object(json!({ "pinned": true }));
  worked(Noun::Message, MEMBER, pinned, &book).await;
  worked(Noun::Message, MEMBER, in_room(Step::Show, Some(json!(12))), &book).await;

  let taken = book.taken();
  let listed = taken.iter().find(|taken| taken.route == format!("GET /rooms/{ROOM}/messages")).unwrap();

  assert_eq!(listed.query, "limit=5&q=lunch");
  assert!(book.routes().contains(&format!("GET /rooms/{ROOM}/pins")));
  assert!(book.routes().contains(&format!("GET /rooms/{ROOM}/messages/12")));

  let mut wrong = in_room(Step::List, None);

  wrong.filter = object(json!({ "sender": 3 }));

  let refusal = refused(Noun::Message, MEMBER, wrong, &book).await;

  assert!(refusal.why.contains("narrowed by no sender"), "{refusal}");
}

#[tokio::test]
async fn a_message_is_removed_naming_the_actor_as_the_relay_does() {
  let book = Book::default();

  member_reads(&book);
  worked(Noun::Message, MEMBER, in_room(Step::Remove, Some(json!(12))), &book).await;

  let writes = book.writes();

  assert_eq!(writes[0].route, format!("DELETE /rooms/{ROOM}/messages/12"));
  assert_eq!(writes[0].owner_key.as_deref(), Some("7"));
  assert_eq!(writes[0].query, "account=7");
}

#[tokio::test]
async fn an_edit_a_read_mark_a_forward_and_new_words_are_refused_with_where_they_are_done() {
  let book = Book::default();

  let mut edit = in_room(Step::Set, Some(json!(12)));

  edit.set = object(json!({ "text": "other words" }));

  let refusal = refused(Noun::Message, ADMINISTRATOR, edit, &book).await;

  assert!(refusal.who.contains("the person who said it"), "{refusal}");

  let mut read = in_room(Step::Set, Some(json!(12)));

  read.set = object(json!({ "read": true }));

  let refusal = refused(Noun::Message, ADMINISTRATOR, read, &book).await;

  assert!(refusal.why.contains("a person's own"), "{refusal}");

  let refusal = refused(Noun::Message, ADMINISTRATOR, in_room(Step::Add, None), &book).await;

  assert!(refusal.next.contains("bmo/say") && refusal.next.contains("forward"), "{refusal}");
  assert!(book.taken().is_empty(), "nothing is asked of the receiver");
}

#[tokio::test]
async fn a_leaders_answer_that_does_not_read_is_refused_never_read_as_the_platforms_room() {
  let book = Book::default();

  book.answer(
    "GET /rooms",
    200,
    json!({ "items": [{ "id": OTHER, "privateOf": null, "sealed": false }] }),
  );
  book.answer("GET /accounts/1/rooms", 200, json!({ "rooms": [] }));
  book.answer(&format!("GET /rooms/{OTHER}/leaders"), 200, json!({ "accounts": [] }));

  let refusal = refused(Noun::Room, ADMINISTRATOR, request(Step::List), &book).await;

  assert!(refusal.why.contains("do not read as accounts and units"), "{refusal}");
}

#[tokio::test]
async fn an_agent_held_to_one_room_reads_that_room_of_the_accounts_alone() {
  let book = Book::default();

  book.answer("GET /accounts/7/rooms", 200, json!({ "rooms": [ROOM, OTHER] }));
  book.answer("GET /accounts/7/linked-rooms", 200, json!({ "rooms": [], "senders": [] }));
  book.answer(&format!("GET /rooms/{ROOM}/messages"), 200, json!({ "items": [], "more": false }));

  let held = Actor {
    room: Some(ROOM),
    ..MEMBER
  };
  let elsewhere = Request {
    room: Some(OTHER),
    ..request(Step::List)
  };

  worked(Noun::Message, held.clone(), in_room(Step::List, None), &book).await;

  let refusal = refused(Noun::Message, held, elsewhere, &book).await;

  assert!(refusal.why.contains(&format!("does not read room {OTHER}")), "{refusal}");
}

#[tokio::test]
async fn a_held_room_that_is_no_number_refuses_the_call() {
  let book = Book::default();

  book.answer("GET /acting-account", 200, json!({ "account": 7, "room": "nine" }));

  let refusal = stood(&book).await.actor(Some("agent-a")).await.unwrap_err();

  assert!(refusal.why.contains("no room number"), "{refusal}");
}
