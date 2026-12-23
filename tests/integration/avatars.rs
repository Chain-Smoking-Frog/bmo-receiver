//! A profile picture set from the console (docs/pictures.md, 「Profile pictures」): set on a room, a person or an
//! agent under every number it stands under, kept as a JPEG beside the picture a chat service hands over, the newer
//! of the two served and listed, the list naming which of the two stands and the set one standing where both were
//! taken at one moment, let go to the handed-over one, and refused for an unknown kind or no picture. An
//! agent's is kept under its name and worn under each number it takes later. Who sets one governs its subject, a
//! unit-owned agent's a head of the unit, the administrator what no account or unit owns, a call naming no account
//! is the platform's own, and a standing the web unit or the agency cannot answer sets nothing. A picture is read
//! whole past the framework's two mebibytes.

use axum::{
  body::{Body, to_bytes},
  extract::Request,
  http::StatusCode,
};
use bmo_receiver::receiver::agent_pictures::People;
use bmo_receiver::roads::record;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::integration::common::Scratch;
use crate::integration::common::queue::{Front, TOKEN, led_by, led_by_unit, stood};
use crate::integration::common::units::{OWNER, registration};
use bmo_receiver::relations;
use receiver_ports::web::Web as _;

// A small picture with transparency, as a PNG.
fn png() -> Vec<u8> {
  let picture = image::RgbaImage::from_pixel(4, 4, image::Rgba([10, 20, 30, 128]));
  let mut bytes = std::io::Cursor::new(Vec::new());

  picture.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
  bytes.into_inner()
}

// A form with the bytes under the field named.
fn form(field: &str, bytes: &[u8]) -> Vec<u8> {
  let mut body = format!(
    "--own\r\ncontent-type: image/png\r\ncontent-disposition: form-data; name=\"{field}\"; filename=\"p.png\"\r\n\r\n"
  )
  .into_bytes();

  body.extend_from_slice(bytes);
  body.extend_from_slice(b"\r\n--own--\r\n");
  body
}

async fn put(front: &Front, path: &str, body: Vec<u8>) -> (StatusCode, Value) {
  put_as(front, path, body, ADMINISTRATOR).await
}

// The console relay's caller: the signed-in login's user id and the role the relay says, which grants nothing.
const ADMINISTRATOR: (&str, &str) = ("1", "administrator");
const MEMBER: (&str, &str) = ("2", "member");
const PRETENDER: (&str, &str) = ("2", "administrator");
// An account that owns a supervisor and the person linked to it.
const LEADER: (&str, &str) = ("81", "member");

// The front, the relation store holding the administrator's user a platform administrator, and the senders the
// tests picture linked to his own account, so he governs those persons as anyone governs his own.
async fn front(scratch: &Scratch) -> Front {
  let front = stood(scratch, OWNER).await;

  front.standing.web.admin(ADMINISTRATOR.0.to_owned());

  // Every number a test sets a person's picture for is linked to the account that sets it; 88, a bot's number in
  // most tests, is linked where a test takes it as a person's.
  for sender in [55, 89, 91] {
    front.standing.web.linking(sender, ADMINISTRATOR.0.to_owned());
  }

  front
}

async fn put_as(front: &Front, path: &str, body: Vec<u8>, caller: (&str, &str)) -> (StatusCode, Value) {
  let asked = Request::put(path)
    .header("authorization", format!("Bearer {TOKEN}"))
    .header("owner-key", caller.0)
    .header("owner-role", caller.1)
    .header("content-type", "multipart/form-data; boundary=own")
    .body(Body::from(body))
    .unwrap();
  let answer = front.routes.clone().oneshot(asked).await.unwrap();
  let status = answer.status();
  let written = to_bytes(answer.into_body(), usize::MAX).await.unwrap();

  (status, serde_json::from_slice(&written).unwrap_or(Value::Null))
}

async fn bytes_of(front: &Front, path: &str) -> (StatusCode, Vec<u8>) {
  let asked = Request::get(path)
    .header("authorization", format!("Bearer {TOKEN}"))
    .body(Body::empty())
    .unwrap();
  let answer = front.routes.clone().oneshot(asked).await.unwrap();
  let status = answer.status();

  (status, to_bytes(answer.into_body(), usize::MAX).await.unwrap().to_vec())
}

async fn delete(front: &Front, path: &str) -> (StatusCode, Value) {
  delete_as(front, path, ADMINISTRATOR).await
}

async fn delete_as(front: &Front, path: &str, caller: (&str, &str)) -> (StatusCode, Value) {
  let asked = Request::delete(path)
    .header("authorization", format!("Bearer {TOKEN}"))
    .header("owner-key", caller.0)
    .header("owner-role", caller.1)
    .body(Body::empty())
    .unwrap();
  let answer = front.routes.clone().oneshot(asked).await.unwrap();
  let status = answer.status();
  let written = to_bytes(answer.into_body(), usize::MAX).await.unwrap();

  (status, serde_json::from_slice(&written).unwrap_or(Value::Null))
}

// The whole `GET /avatars` answer.
async fn picture_list(front: &Front) -> Value {
  let (status, written) = bytes_of(front, "/avatars").await;

  assert_eq!(status, StatusCode::OK, "the page of kept pictures is answered");
  serde_json::from_slice(&written).unwrap()
}

// The rows of one subject in a `GET /avatars` answer.
fn rows_of(page: &Value, kind: &str, id: i64) -> Vec<Value> {
  page["items"]
    .as_array()
    .unwrap()
    .iter()
    .filter(|item| item["kind"] == kind && item["id"] == id)
    .cloned()
    .collect()
}

// A picture a chat service handed over: filed under the data root and numbered as the taking path files one.
async fn handed_over(scratch: &Scratch, data: &std::path::Path, person: i64, taken_at: i64, bytes: &[u8]) {
  let folder = data.join("avatars").join("person");
  let file = folder.join(format!("{person}.jpg"));

  std::fs::create_dir_all(&folder).unwrap();
  std::fs::write(&file, bytes).unwrap();
  scratch
    .run(
      &format!(
        r#"INSERT INTO "avatars" ("kind", "subject_id", "photo_id", "path", "updated_at") VALUES ('person', {person}, 'p{person}', '{}', {taken_at})"#,
        file.display()
      ),
      vec![],
    )
    .await;
}

#[tokio::test]
async fn a_picture_set_on_a_room_a_person_or_an_agent_stands_beside_the_handed_over_one_the_newer_standing()
{
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;

  // A person and a room: each kept as a JPEG, served by the route every room reads.
  for (path, served) in [
    ("/avatars/person/55", "/people/55/avatar"),
    ("/avatars/room/-100", "/rooms/-100/avatar"),
  ] {
    let (status, answer) = put(&front, path, form("picture", &png())).await;

    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["items"].as_array().unwrap().len(), 1, "{answer}");

    let (status, bytes) = bytes_of(&front, served).await;

    assert_eq!(status, StatusCode::OK, "{served}");
    assert_eq!(&bytes[..3], &[0xff, 0xd8, 0xff], "the picture is kept as a JPEG");
  }

  // A chat service hands over a newer picture of the person: it stands, and the list names the person once.
  handed_over(&scratch, front.data.path(), 55, 9_999_999_999_999, b"handed over").await;

  assert_eq!(
    bytes_of(&front, "/people/55/avatar").await.1,
    b"handed over".to_vec(),
    "the newer one stands"
  );

  let page = picture_list(&front).await;
  let people = rows_of(&page, "person", 55);

  assert_eq!(people.len(), 1, "each subject is listed once: {page}");
  assert_eq!(people[0]["takenAt"], 9_999_999_999_999_i64);
  assert_eq!(people[0]["set"], false, "the row says the standing picture is the chat service's");

  let rooms = rows_of(&page, "room", -100);

  assert_eq!(rooms.len(), 1, "each subject is listed once: {page}");
  assert_eq!(rooms[0]["set"], true, "the row says the standing picture was set from the console");

  // The room's set picture let go: nothing of its own was handed over, so none stands and none is listed.
  let (status, gone) = delete(&front, "/avatars/room/-100").await;

  assert_eq!(status, StatusCode::OK, "{gone}");
  assert_eq!(bytes_of(&front, "/rooms/-100/avatar").await.0, StatusCode::NOT_FOUND);
  assert!(
    rows_of(&picture_list(&front).await, "room", -100).is_empty(),
    "a let-go picture leaves the list"
  );

  // An agent: under every number it stands under, a road's and the one its words are archived under.
  scratch
    .run(r#"INSERT INTO "provider_users" ("provider", "user_id", "sender_id") VALUES ('record', 'agent-x', -7)"#, vec![])
    .await;
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via", "agent_name")
         VALUES (-100, 1, 77, 'Agent X', 1, 'hello', 'road-a', 'agent-x')"#,
      vec![],
    )
    .await;

  let (status, answer) = put(&front, "/avatars/agent/agent-x", form("picture", &png())).await;
  let ids: Vec<i64> = answer["items"]
    .as_array()
    .unwrap()
    .iter()
    .filter_map(|item| item["id"].as_i64())
    .collect();

  assert_eq!(status, StatusCode::OK, "{answer}");
  assert_eq!(ids, vec![-7, 77]);
  assert_eq!(bytes_of(&front, "/people/77/avatar").await.0, StatusCode::OK);

  // Refusals: an unknown kind, no picture, not a picture.
  assert_eq!(put(&front, "/avatars/thing/1", form("picture", &png())).await.1["code"], "unknown-kind");
  assert_eq!(
    put(&front, "/avatars/person/55", form("other", &png())).await.1["code"],
    "no-picture-given"
  );
  assert_eq!(
    put(&front, "/avatars/person/55", form("picture", b"not a picture")).await.1["code"],
    "not-a-picture"
  );
}

#[tokio::test]
async fn a_listed_picture_says_whether_it_was_set_and_letting_it_go_leaves_the_chat_service_one() {
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;

  // A person whose only picture a chat service handed over long ago.
  handed_over(&scratch, front.data.path(), 91, 1_000, b"handed over").await;

  let rows = rows_of(&picture_list(&front).await, "person", 91);

  assert_eq!(rows.len(), 1);
  assert_eq!(rows[0]["takenAt"], 1_000_i64);
  assert_eq!(rows[0]["set"], false, "the chat service's picture stands until one is set");

  // One set from the console, newer than the handed-over one: it stands, and the row says so.
  let (status, answer) = put(&front, "/avatars/person/91", form("picture", &png())).await;

  assert_eq!(status, StatusCode::OK, "{answer}");

  let rows = rows_of(&picture_list(&front).await, "person", 91);

  assert_eq!(rows.len(), 1, "the subject is still listed once");
  assert_eq!(rows[0]["set"], true, "the console-set picture stands");
  assert_ne!(rows[0]["takenAt"], 1_000_i64, "the moment is that of the picture standing");
  assert_eq!(
    &bytes_of(&front, "/people/91/avatar").await.1[..3],
    &[0xff, 0xd8, 0xff],
    "its bytes stand"
  );

  // Let go: the chat service's picture stands again, the moment and the mark with it.
  let (status, gone) = delete(&front, "/avatars/person/91").await;

  assert_eq!(status, StatusCode::OK, "{gone}");

  let rows = rows_of(&picture_list(&front).await, "person", 91);

  assert_eq!(rows.len(), 1);
  assert_eq!(rows[0]["takenAt"], 1_000_i64, "the handed-over picture's moment");
  assert_eq!(rows[0]["set"], false, "the row says the standing picture is the chat service's again");
  assert_eq!(bytes_of(&front, "/people/91/avatar").await.1, b"handed over".to_vec());
}

#[tokio::test]
async fn where_a_set_and_a_handed_over_picture_were_taken_at_one_moment_the_set_one_is_listed_and_served() {
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;
  let kept = front.data.path().join("avatars").join("set").join("person");

  handed_over(&scratch, front.data.path(), 92, 5_000, b"handed over").await;
  std::fs::create_dir_all(&kept).unwrap();
  std::fs::write(kept.join("92.jpg"), b"set from the console").unwrap();
  scratch
    .run(
      &format!(
        r#"INSERT INTO "avatar_sets" ("kind", "subject_id", "path", "set_at") VALUES ('person', 92, '{}', 5000)"#,
        kept.join("92.jpg").display()
      ),
      vec![],
    )
    .await;

  let rows = rows_of(&picture_list(&front).await, "person", 92);

  assert_eq!(rows.len(), 1, "the subject is listed once: {rows:?}");
  assert_eq!(rows[0]["set"], true, "the set one stands at an equal moment");
  assert_eq!(
    bytes_of(&front, "/people/92/avatar").await.1,
    b"set from the console".to_vec(),
    "the bytes route serves the picture the list names"
  );
}

// A line the agent says in a room, kept on the record under its number.
async fn said_by(front: &Front, agent: &str, number: i64) {
  said_in(front, -100, agent, number, None).await;
}

// A line kept in `room` under `number`: the agent's where one is named, a person's otherwise.
async fn said_in(front: &Front, room: i64, agent: &str, number: i64, voice: Option<&str>) {
  kept_line(front, room, Some(agent), number, voice).await;
}

async fn kept_line(front: &Front, room: i64, agent: Option<&str>, number: i64, voice: Option<&str>) {
  let receiver = &front.standing.receiver;
  let line = record::Kept {
    chat_id: room,
    number: None,
    text: "hello",
    reply_to: None,
    via: "record",
    sender_id: Some(number),
    name: "Agent",
    agent,
    voice,
    line: None,
    files_follow: false,
  };

  record::keep(receiver.db(), receiver.news(), &People::of(receiver), line).await.unwrap();
}

async fn worn_path(scratch: &Scratch, number: i64) -> Vec<String> {
  scratch
    .texts(&format!(
      r#"SELECT "path" FROM "avatar_sets" WHERE "kind" = 'person' AND "subject_id" = {number}"#
    ))
    .await
}

#[tokio::test]
async fn an_agents_answer_under_a_persons_number_leaves_the_person_their_face_while_a_bot_number_wears_the_agents()
 {
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;
  // A room read through the owner's own account, and one through another person's account whom nothing links.
  let through_owner = -201;
  let through_member = -202;
  let member = 77;
  let bot_room = -203;
  let bot = 88;

  // The owner's own picture, set before the agent's.
  assert_eq!(
    put(&front, &format!("/avatars/person/{OWNER}"), form("picture", &png())).await.0,
    StatusCode::OK
  );
  let owners_own = worn_path(&scratch, OWNER).await;

  assert_eq!(put(&front, "/avatars/agent/agent-a", form("picture", &png())).await.0, StatusCode::OK);

  // The agent answers through each person's account, under that person's number; the member's own line came first.
  said_in(&front, through_owner, "agent-a", OWNER, Some("human-avatar")).await;
  kept_line(&front, through_member, None, member, None).await;
  said_in(&front, through_member, "agent-a", member, Some("human-avatar")).await;
  // And in a group under the bot's own number.
  said_in(&front, bot_room, "agent-a", bot, Some("bot-account")).await;

  assert_eq!(worn_path(&scratch, OWNER).await, owners_own, "the owner keeps his own picture");
  assert!(
    worn_path(&scratch, member).await.is_empty(),
    "the member's number wears no agent picture"
  );
  assert_eq!(worn_path(&scratch, bot).await.len(), 1, "the bot's number wears the agent's picture");
  assert!(worn_path(&scratch, bot).await[0].contains("/set/agent/"), "and it is the agent's file");

  // Set again, the agent's picture goes on its own numbers alone.
  let (status, answer) = put(&front, "/avatars/agent/agent-a", form("picture", &png())).await;

  assert_eq!(status, StatusCode::OK, "{answer}");
  let worn: Vec<i64> = answer["items"]
    .as_array()
    .unwrap()
    .iter()
    .filter_map(|item| item["id"].as_i64())
    .collect();

  assert_eq!(worn, [bot], "worn under the bot's number alone: {answer}");
  assert_eq!(worn_path(&scratch, OWNER).await, owners_own);

  // Let go, it takes the agent's file off the bot's number and leaves the owner's own picture where it stands.
  assert_eq!(delete(&front, "/avatars/agent/agent-a").await.0, StatusCode::OK);
  assert_eq!(worn_path(&scratch, OWNER).await, owners_own, "the owner's own picture stays");
  assert!(worn_path(&scratch, bot).await.is_empty());
}

#[tokio::test]
async fn an_agents_picture_set_before_it_ever_spoke_is_worn_from_its_first_line_under_each_number_it_takes()
{
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;

  // Set while the agent stands under no number: kept under its name, worn nowhere yet.
  let (status, answer) = put(&front, "/avatars/agent/agent-new", form("picture", &png())).await;

  assert_eq!(status, StatusCode::OK, "{answer}");
  assert_eq!(answer["items"], json!([]));
  assert_eq!(bytes_of(&front, "/people/88/avatar").await.0, StatusCode::NOT_FOUND);

  // Its first line wears it under the number it was said under, listed for the console.
  said_by(&front, "agent-new", 88).await;

  let (status, bytes) = bytes_of(&front, "/people/88/avatar").await;

  assert_eq!(status, StatusCode::OK);
  assert_eq!(&bytes[..3], &[0xff, 0xd8, 0xff], "the agent's picture is served");

  let (_, listed) = bytes_of(&front, "/avatars").await;
  let listed: Value = serde_json::from_slice(&listed).unwrap();

  assert!(
    listed["items"]
      .as_array()
      .unwrap()
      .iter()
      .any(|item| item["kind"] == "person" && item["id"] == 88),
    "{listed}"
  );

  // A number whose own picture was set after the agent's keeps its own once the agent speaks under it.
  assert_eq!(put(&front, "/avatars/person/89", form("picture", &png())).await.0, StatusCode::OK);
  said_by(&front, "agent-new", 89).await;

  let own = scratch
    .texts(r#"SELECT "path" FROM "avatar_sets" WHERE "kind" = 'person' AND "subject_id" = 89"#)
    .await;

  assert!(own[0].ends_with("89.jpg"), "{own:?}");

  // A number's picture let go by the person it is linked to leaves the agent's file for the next number the agent
  // takes.
  front.standing.web.linking(88, ADMINISTRATOR.0.to_owned());
  assert_eq!(delete(&front, "/avatars/person/88").await.0, StatusCode::OK);
  said_by(&front, "agent-new", 90).await;
  assert_eq!(bytes_of(&front, "/people/90/avatar").await.0, StatusCode::OK);

  // The agent's picture let go under every number it was worn under or the agent stands under, and under its name.
  let (status, gone) = delete(&front, "/avatars/agent/agent-new").await;

  assert_eq!(status, StatusCode::OK, "{gone}");
  assert_eq!(bytes_of(&front, "/people/90/avatar").await.0, StatusCode::NOT_FOUND);
  said_by(&front, "agent-new", 91).await;
  assert_eq!(bytes_of(&front, "/people/91/avatar").await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_member_sets_his_own_picture_alone_whatever_role_the_relay_says_and_a_call_naming_no_one_is_the_platforms()
 {
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;

  // The member's own sender, as the account model links it to his user.
  front.standing.web.linking(55, MEMBER.0.to_owned());

  assert_eq!(
    put_as(&front, "/avatars/person/55", form("picture", &png()), MEMBER).await.0,
    StatusCode::OK
  );

  // The administrator's role in the relay's header is no standing: the web unit says he is a member.
  for path in ["/avatars/person/56", "/avatars/room/-100", "/avatars/agent/agent-x"] {
    let (status, answer) = put_as(&front, path, form("picture", &png()), PRETENDER).await;

    assert_eq!(
      (status, answer["code"].as_str()),
      (StatusCode::FORBIDDEN, Some("picture-forbidden")),
      "{path}"
    );
  }

  // A call naming no account is the deployment's own platform grant.
  assert_eq!(
    put_as(&front, "/avatars/room/-100", form("picture", &png()), ("", "")).await.0,
    StatusCode::OK,
    "no caller named"
  );
}

#[tokio::test]
async fn a_member_sets_and_lets_go_his_own_supervisors_picture_and_not_another_accounts() {
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;

  // Two supervisors the agency registers and writes the owner tuples of: the member's and the leader's.
  front.standing.agency.registering(vec![
    registration("agent-m", "Agent M", vec!["agent-m"], None),
    registration("agent-l", "Agent L", vec!["agent-l"], None),
  ]);
  front.standing.receiver.forget_agents();

  for (owner, supervisor) in [(MEMBER.0, "agent-m"), (LEADER.0, "agent-l")] {
    front.standing.web.relating(relations::tuple(
      relations::user(owner),
      relations::OWNER,
      relations::supervisor(supervisor),
    ));
  }

  // The member's own, under his real role.
  let own = "/avatars/agent/agent-m";

  assert_eq!(put_as(&front, own, form("picture", &png()), MEMBER).await.0, StatusCode::OK);
  assert_eq!(delete_as(&front, own, MEMBER).await.0, StatusCode::OK);

  // Another account's is refused, the administrator's role in the relay's header granting nothing.
  let other = "/avatars/agent/agent-l";

  for caller in [MEMBER, PRETENDER] {
    let (status, answer) = put_as(&front, other, form("picture", &png()), caller).await;

    assert_eq!((status, answer["code"].as_str()), (StatusCode::FORBIDDEN, Some("picture-forbidden")));

    let (status, answer) = delete_as(&front, other, caller).await;

    assert_eq!((status, answer["code"].as_str()), (StatusCode::FORBIDDEN, Some("picture-forbidden")));
  }
}

#[tokio::test]
async fn an_agents_picture_is_its_editors_who_govern_nothing_and_not_a_strangers() {
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;

  front.standing.agency.registering(vec![
    registration("agent-e", "Agent E", vec!["agent-e"], None),
    registration("agent-o", "Agent O", vec!["agent-o"], None),
  ]);
  front.standing.receiver.forget_agents();
  front.standing.web.owners_governing_nothing();

  // The leader owns the other supervisor, which is no governing of it, and sets and lets go its picture.
  front.standing.web.relating(relations::tuple(
    relations::user(LEADER.0),
    relations::OWNER,
    relations::supervisor("agent-o"),
  ));
  assert_eq!(
    put_as(&front, "/avatars/agent/agent-o", form("picture", &png()), LEADER).await.0,
    StatusCode::OK
  );
  assert_eq!(delete_as(&front, "/avatars/agent/agent-o", LEADER).await.0, StatusCode::OK);

  // The member edits the supervisor and holds no `admin` on it: editing is the standing a picture asks.
  front.standing.web.relating(relations::tuple(
    relations::user(MEMBER.0),
    relations::EDITOR,
    relations::supervisor("agent-e"),
  ));

  let path = "/avatars/agent/agent-e";

  assert!(
    !front
      .standing
      .web
      .relation_allowed(&relations::tuple(
        relations::user(MEMBER.0),
        relations::ADMIN,
        relations::supervisor("agent-e")
      ))
      .await
      .unwrap()
  );
  assert_eq!(put_as(&front, path, form("picture", &png()), MEMBER).await.0, StatusCode::OK);
  assert_eq!(delete_as(&front, path, MEMBER).await.0, StatusCode::OK);

  // An account holding nothing on it is refused.
  let (status, answer) = put_as(&front, path, form("picture", &png()), LEADER).await;

  assert_eq!((status, answer["code"].as_str()), (StatusCode::FORBIDDEN, Some("picture-forbidden")));
}

#[tokio::test]
async fn a_member_sets_and_lets_go_his_own_picture_by_editing_himself_and_a_stranger_is_refused() {
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;

  // As the store answers: the member owns and so edits the person he is, and governs it not.
  front.standing.web.owners_governing_nothing();
  front.standing.web.linking(57, MEMBER.0.to_owned());

  let path = "/avatars/person/57";

  assert_eq!(put_as(&front, path, form("picture", &png()), MEMBER).await.0, StatusCode::OK);
  assert!(
    !front
      .standing
      .web
      .relation_allowed(&relations::tuple(
        relations::user(MEMBER.0),
        relations::ADMIN,
        relations::person(MEMBER.0)
      ))
      .await
      .unwrap()
  );
  assert_eq!(delete_as(&front, path, MEMBER).await.0, StatusCode::OK);

  // Another account, holding nothing on the person, is refused both ways.
  let (status, answer) = put_as(&front, path, form("picture", &png()), LEADER).await;

  assert_eq!((status, answer["code"].as_str()), (StatusCode::FORBIDDEN, Some("picture-forbidden")));

  let (status, answer) = delete_as(&front, path, LEADER).await;

  assert_eq!((status, answer["code"].as_str()), (StatusCode::FORBIDDEN, Some("picture-forbidden")));
}

#[tokio::test]
async fn what_an_account_owns_is_the_administrators_to_picture_only_where_he_heads_that_accounts_unit() {
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;

  // Account 81 leads the room, owns its supervisor and is linked to the person 81.
  led_by(&front, -100, 81).await;
  front.standing.web.linking(81, LEADER.0.to_owned());

  let subjects = ["/avatars/room/-100", "/avatars/agent/agent-l", "/avatars/person/81"];

  for path in subjects {
    let (status, answer) = put_as(&front, path, form("picture", &png()), ADMINISTRATOR).await;

    assert_eq!(
      (status, answer["code"].as_str()),
      (StatusCode::FORBIDDEN, Some("picture-forbidden")),
      "{path}"
    );
    assert_eq!(put_as(&front, path, form("picture", &png()), LEADER).await.0, StatusCode::OK, "{path}");
  }

  front
    .standing
    .web
    .heads
    .lock()
    .unwrap()
    .insert((ADMINISTRATOR.0.to_owned(), LEADER.0.to_owned()));

  for path in subjects {
    assert_eq!(
      put_as(&front, path, form("picture", &png()), ADMINISTRATOR).await.0,
      StatusCode::OK,
      "{path}"
    );
  }
}

#[tokio::test]
async fn a_unit_owned_agents_picture_is_a_head_of_the_units_and_not_the_administrators() {
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;
  let path = "/avatars/agent/agent-l";

  led_by_unit(&front, -100, 7).await;

  let (status, answer) = put_as(&front, path, form("picture", &png()), ADMINISTRATOR).await;

  assert_eq!((status, answer["code"].as_str()), (StatusCode::FORBIDDEN, Some("picture-forbidden")));

  front.standing.web.unit_heads.lock().unwrap().insert((MEMBER.0.to_owned(), 7));

  assert_eq!(put_as(&front, path, form("picture", &png()), MEMBER).await.0, StatusCode::OK);
}

#[tokio::test]
async fn a_picture_whose_standing_cannot_be_read_is_refused_as_a_call_that_did_not_reach() {
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;

  // The agency answers no agent's owner.
  front.standing.agency.going_down();
  front.standing.receiver.forget_agents();

  let (status, answer) = put(&front, "/avatars/agent/agent-x", form("picture", &png())).await;

  assert_eq!(
    (status, answer["code"].as_str()),
    (StatusCode::BAD_GATEWAY, Some("upstream-failed")),
    "{answer}"
  );

  // The web unit answers no person's account.
  front.standing.web.going_down();

  let (status, answer) = put(&front, "/avatars/person/55", form("picture", &png())).await;

  assert_eq!(
    (status, answer["code"].as_str()),
    (StatusCode::BAD_GATEWAY, Some("upstream-failed")),
    "{answer}"
  );
  assert_eq!(bytes_of(&front, "/people/55/avatar").await.0, StatusCode::NOT_FOUND, "nothing was set");
}

#[tokio::test]
async fn a_picture_past_the_frameworks_two_mebibytes_is_set() {
  let scratch = Scratch::new().await;
  let front = front(&scratch).await;
  // A picture of three mebibytes: the small PNG with bytes past its end, which a reader of it leaves alone.
  let mut large = png();

  large.resize(3 * 1024 * 1024, 0);

  let (status, answer) = put(&front, "/avatars/person/55", form("picture", &large)).await;

  assert_eq!(status, StatusCode::OK, "{answer}");
}
