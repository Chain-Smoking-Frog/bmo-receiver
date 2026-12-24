//! The room and message verbs against the receiver's own routes (docs/verbs.md): a step names its account where the
//! route reads who acts, so the receiver's own judgements stand for it as for the console: a title set, a picture
//! set by the room's leader through the verb's own form, a member let in once the entry check lets the actor, and a
//! message deleted by the account that said it and refused to one that did not.

use axum::http::StatusCode;
use serde_json::json;

use receiver_ports::web::{EntryAct, EntryCheck};
use room_calls::verbs::{Actor, Noun, Receiver, Request, Step};

use crate::integration::common::Scratch;
use crate::integration::common::queue::{Front, TOKEN, get, led_by, post, put, stood};
use crate::integration::common::units::{AGENT, OWNER, registration};

const LEADER: Actor = Actor {
  account: 7,
  room: None,
  administrator: false,
  folders: Vec::new(),
};
const STRANGER: Actor = Actor {
  account: 8,
  room: None,
  administrator: false,
  folders: Vec::new(),
};

// The front's routes served on a loopback port, as the running receiver serves them.
async fn served(front: &Front) -> Receiver {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  let routes = front.routes.clone();

  tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });

  Receiver::new(&base, TOKEN).unwrap()
}

fn asked(step: Step, room: Option<i64>, key: serde_json::Value) -> Request {
  Request {
    step,
    room,
    key: Some(key),
    set: serde_json::Map::new(),
    add: serde_json::Map::new(),
    remove: serde_json::Map::new(),
    filter: serde_json::Map::new(),
    dry_run: None,
  }
}

fn png() -> Vec<u8> {
  let picture = image::RgbaImage::from_pixel(4, 4, image::Rgba([10, 20, 30, 255]));
  let mut bytes = std::io::Cursor::new(Vec::new());

  picture.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
  bytes.into_inner()
}

#[tokio::test]
async fn the_verbs_meet_the_receivers_own_judgements() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  // An agent room on the record alone, opened by the account that leads it, its two members said a line each.
  front
    .standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", vec!["agent-a"], None)]);
  front.standing.receiver.forget_agents();

  let (status, opened) =
    post(&front, "/rooms", json!({ "title": "A room", "supervisors": [AGENT], "openedBy": 7 })).await;

  assert_eq!(status, StatusCode::CREATED, "{opened}");

  let room = opened["id"].as_i64().unwrap();

  led_by(&front, room, 7).await;
  scratch.message(room, 1, 500).await;
  scratch.message(room, 2, 501).await;
  front.standing.web.linking(500, "7".to_owned());

  let (status, answer) = put(&front, &format!("/rooms/{room}/accounts/8"), json!({ "by": 7 })).await;

  assert_eq!(status, StatusCode::OK, "{answer}");

  let receiver = served(&front).await;

  // A title set names the account, and the room stands under it.
  let mut retitled = asked(Step::Set, None, json!(room));

  retitled.set.insert("title".to_owned(), json!("Weekly notes"));
  Noun::Room.run(&receiver, &LEADER, &retitled).await.unwrap();
  assert_eq!(get(&front, &format!("/rooms/{room}/title")).await.1["title"], "Weekly notes");

  // The room's leader sets its picture through the verb's own form.
  let folder = tempfile::tempdir().unwrap();
  let picture = folder.path().join("room.png");

  std::fs::write(&picture, png()).unwrap();

  // The picture is read in the caller's own process, so the actor holds the folder it stands in.
  let leading = Actor {
    folders: vec![folder.path().to_path_buf()],
    ..LEADER
  };
  let mut pictured = asked(Step::Set, None, json!(format!("room/{room}")));

  pictured.set.insert("path".to_owned(), json!(picture.to_string_lossy()));

  let set = Noun::Avatar.run(&receiver, &leading, &pictured).await.unwrap();

  assert_eq!(set["items"].as_array().map(Vec::len), Some(1), "{set}");

  // A member is let in once the web unit's entry check lets the actor.
  front.standing.web.letting(EntryCheck {
    room,
    actor: "7".to_owned(),
    user: "9".to_owned(),
    act: EntryAct::LetIn,
  });
  Noun::RoomMember
    .run(&receiver, &LEADER, &asked(Step::Add, Some(room), json!(9)))
    .await
    .unwrap();

  let members = get(&front, &format!("/rooms/{room}/accounts")).await.1;

  assert!(
    members["accounts"].as_array().unwrap().iter().any(|member| member["account"] == 9),
    "{members}"
  );

  // A message is deleted by the account that said it, and refused to an account that neither said it nor governs.
  let refused = Noun::Message
    .run(&receiver, &STRANGER, &asked(Step::Remove, Some(room), json!(2)))
    .await;

  assert!(refused.as_ref().is_err_and(|why| why.why.contains("(403")), "{refused:?}");

  let deleted = Noun::Message
    .run(&receiver, &LEADER, &asked(Step::Remove, Some(room), json!(1)))
    .await
    .unwrap();

  assert!(deleted["deletedAt"].is_i64(), "{deleted}");
}
