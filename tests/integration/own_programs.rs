//! A room that keeps a program of its own (docs/unified-bmo.md, 「A room with a program of its own」; docs/api.md,
//! 「Rooms」 and 「Handoffs」): the property and the room's brief set and read through the routes; a supervisor's send
//! in such a room going on the room's own lane and session, never waiting on a send the main lane holds, for both
//! session scopes; the agency's handoff asking by the own room's session id answered in that lane and room; each
//! supervisor's own choice over the room's, set through its route or as an agent room is added.

use std::sync::Arc;

use axum::{
  body::{Body, to_bytes},
  extract::Request,
  http::StatusCode,
};
use bmo_receiver::chat::around::Around;
use bmo_receiver::chat::conversation::Saying;
use bmo_receiver::chat::handoff::pending_key;
use bmo_receiver::chat::instructions::{Queued, deliver_pending, queue};
use bmo_receiver::chat::lane::Lane;
use bmo_receiver::chat::runner::Runner;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::now_ms;
use bmo_receiver::receiver::{Inbound, Room};
use bmo_receiver::relations;
use bmo_receiver::roads::{archived, held, listed, own_program, program_room};
use bmo_receiver::store::settings;
use receiver_ports::agency::Scope;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::integration::common::Scratch;
use crate::integration::common::helpers::{timings, until};
use crate::integration::common::queue::{Front, RECEIVER_TOKEN, TOKEN, added_room, get, post, put, stood};
use crate::integration::common::session::{StandInSession, writing_handoff};
use crate::integration::common::units::{
  ADDRESS, AGENT, OWNER, OWNERS_ACCOUNT, StandInChat, deployment, registration, unrun, woken,
};

// A group room that keeps a program of its own, and one that does not.
const OWN: i64 = -5;
const SHARED: i64 = -9;

const NOTE: &str = "what the own room's session was in the middle of";

fn room(chat_id: i64) -> Room {
  Room {
    identity: None,
    private_to: (chat_id == OWNER).then_some(OWNER),
    sealed: false,
  }
}

fn said(chat_id: i64, message_id: i64, text: &str) -> Inbound {
  Inbound {
    chat_id,
    message_id,
    sender_id: Some(OWNER),
    sender_name: "tester".into(),
    sent_at: (1_760_000_000 + message_id) * 1_000,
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

#[tokio::test]
async fn the_property_and_the_brief_are_set_and_read_through_the_room() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;
  let path = |tail: &str| format!("/rooms/{OWN}/{tail}");

  let (_, read) = get(&front, &format!("/rooms/{OWN}")).await;

  assert_eq!((read["ownProgram"].clone(), read["brief"].clone()), (json!(false), json!(null)));

  let (status, set) = put(&front, &path("own-program"), json!({ "ownProgram": true })).await;

  assert_eq!((status, set), (StatusCode::OK, json!({ "ownProgram": true })));
  assert_eq!(get(&front, &format!("/rooms/{OWN}")).await.1["ownProgram"], json!(true));
  assert_eq!(
    get(&front, &format!("/rooms/{SHARED}")).await.1["ownProgram"],
    json!(false),
    "the room's own"
  );

  let (status, _) = put(&front, &path("own-program"), json!({ "ownProgram": "yes" })).await;

  assert_eq!(status, StatusCode::BAD_REQUEST, "a property that is no boolean is refused");
  put(&front, &path("own-program"), json!({ "ownProgram": false })).await;
  assert_eq!(get(&front, &format!("/rooms/{OWN}")).await.1["ownProgram"], json!(false));

  let (status, set) = put(&front, &path("brief"), json!({ "brief": "  The room plans the trip.  " })).await;

  assert_eq!((status, set), (StatusCode::OK, json!({ "brief": "The room plans the trip." })));
  assert_eq!(
    get(&front, &format!("/rooms/{OWN}")).await.1["brief"],
    json!("The room plans the trip.")
  );
  assert_eq!(put(&front, &path("brief"), json!({ "brief": "   " })).await.1, json!({ "brief": null }));
  put(&front, &path("brief"), json!({ "brief": "again" })).await;
  assert_eq!(put(&front, &path("brief"), json!({ "brief": null })).await.1, json!({ "brief": null }));
  assert_eq!(get(&front, &format!("/rooms/{OWN}")).await.1["brief"], json!(null));
  assert_eq!(put(&front, &path("brief"), json!({ "brief": 3 })).await.0, StatusCode::BAD_REQUEST);
}

// The main lane's first send stands held in the owner's private chat while a word comes in the room keeping a
// program of its own: that room's send goes out on its own lane and session all the same.
async fn an_own_room_s_send_goes_on_beside_the_main_lane_s_held_send(scope: Option<&str>) {
  let scratch = Scratch::new().await;

  crate::integration::common::session::no_stages(scratch.db()).await;

  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(StandInChat::new("road-a").owners(OWNER).holding(&[OWN]));

  let standing = woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat.clone()], deployment()));
  let session =
    Arc::new(StandInSession::new("agent-a@main", "Answered.").holding_the_first().holding_send(3));
  let receiver = standing.receiver.clone();
  let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), timings(), AGENT);
  let mut agent = registration(AGENT, "Agent A", vec![ADDRESS], None);

  if let Some(scope) = scope {
    agent.row.insert("sessionScope".to_owned(), json!(scope));
  }

  standing.agency.registering(vec![agent]);
  standing.agency.carrying_on(session.clone());
  receiver.hold_runner(Arc::new(runner.clone()));
  own_program::set(receiver.db(), OWN, true, 1).await.unwrap();
  // Both rooms launched before, so no first launch is spaced from the other's.
  receiver.launches().lock().await.rooms.extend([OWNER, OWN]);

  let hand = |chat_id: i64, message_id: i64, text: &'static str| {
    let runner = runner.clone();

    async move {
      let message = said(chat_id, message_id, text);

      bmo_receiver::receiver::Runner::hand(&runner, AGENT, &[], &message, room(chat_id), false, false)
        .await;
    }
  };

  hand(OWNER, 1, "words in the private chat").await;
  until("the main lane's send", || session.working()).await;
  hand(OWN, 2, "words in the room of its own").await;
  until("the own room's send beside the held one", || session.rooms().contains(&Some(OWN))).await;

  assert_eq!(
    session.read(1).map(|output| output.running),
    Some(true),
    "the main lane's send still stands held"
  );
  assert_eq!(session.rooms()[0], Some(OWNER));
  assert!(
    session.starts.lock().unwrap().contains(&Scope::OwnRoom { room: OWN }),
    "the own room's session is started at its own scope: {:?}",
    session.starts.lock().unwrap()
  );
  assert!(
    session.started_for.lock().unwrap().iter().all(|named| named == AGENT),
    "every session is started under the supervisor's name"
  );
  assert!(
    runner.standing(&Lane::own(AGENT, OWN).key()).is_some(),
    "the own room has a lane of its own"
  );
  assert!(
    runner.standing(AGENT).is_some_and(|main| !main.is_active(OWN)),
    "the main lane holds nothing of the own room"
  );

  session.let_go();
  until("the rounds' end", || runner.idle() && !session.working()).await;

  // A room that turns its own program off goes on the main lane from its next round.
  own_program::set(receiver.db(), OWN, false, 2).await.unwrap();
  hand(OWN, 3, "words after the room let its program go").await;
  until("the round after", || {
    session.rooms().iter().filter(|one| **one == Some(OWN)).count() == 2
  })
  .await;

  // The room's own lane stands on, but the round working there now is the main lane's, and what is asked of the
  // room's round reaches that one.
  assert_eq!(
    runner.holding(AGENT, OWN).map(|holding| holding.lane().to_owned()),
    Some(AGENT.to_owned()),
    "the room's round after is held on the main lane"
  );
  assert!(
    bmo_receiver::receiver::Runner::say(
      &runner,
      AGENT,
      None,
      OWN,
      OWN,
      Saying {
        words: "said in the room of its own".to_owned(),
        send: None,
        reply_to: None,
        via: None,
        spoken: None,
      },
    )
    .await
    .is_ok(),
    "a say reaches the round working in the room"
  );

  session.let_go();
  until("the rounds' end", || runner.idle() && !session.working()).await;

  assert_eq!(
    session.starts.lock().unwrap().last(),
    Some(&match scope {
      Some("agent") => Scope::Agent,
      _ => Scope::Room { room: OWN },
    }),
    "the room's send after goes on the supervisor's own scope again"
  );
}

#[tokio::test]
async fn an_own_room_s_send_goes_on_beside_the_main_lane_of_a_supervisor_across_rooms() {
  an_own_room_s_send_goes_on_beside_the_main_lane_s_held_send(Some("agent")).await;
}

#[tokio::test]
async fn an_own_room_s_send_goes_on_beside_the_main_lane_of_a_supervisor_by_room() {
  an_own_room_s_send_goes_on_beside_the_main_lane_s_held_send(None).await;
}

#[tokio::test]
async fn the_handoff_asked_by_an_own_room_s_session_id_is_that_lane_s_and_answers_that_room() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  let session = Arc::new(
    StandInSession::new("agent-a@own--5", "unused")
      .at_generation(2)
      .acting(writing_handoff(NOTE)),
  );
  let mut agent = registration(AGENT, "Agent A", vec![ADDRESS], None);

  agent.row.insert("sessionScope".to_owned(), json!("agent"));
  front.standing.agency.registering(vec![agent]);
  front.standing.agency.carrying_on(session.clone());

  let (status, body) =
    post(&front, "/handoffs/agent-a@own--5", json!({ "reason": "the program stood anew" })).await;

  assert_eq!(status, StatusCode::OK, "{body}");
  assert_eq!(body["bytes"], NOTE.len());
  assert_eq!(
    session.rooms(),
    [Some(OWN)],
    "the handoff send answers the own room, never the private chat"
  );
  assert_eq!(*session.starts.lock().unwrap(), [Scope::OwnRoom { room: OWN }]);
  assert_eq!(*session.started_for.lock().unwrap(), [AGENT]);
  assert!(
    body["path"].as_str().unwrap().contains("agent-a@own--5"),
    "the lane's own handoff folder"
  );
  assert_eq!(
    settings::get(scratch.db(), &pending_key("agent-a@own--5")).await.unwrap(),
    Some(body["path"].as_str().unwrap().to_owned()),
    "the file is kept for the own room's fresh session"
  );
  assert_eq!(
    settings::get(scratch.db(), &pending_key(AGENT)).await.unwrap(),
    None,
    "nothing is kept for the main lane"
  );
}

const OTHER: &str = "agent-b";

#[tokio::test]
async fn a_supervisor_s_own_choice_holds_over_the_room_s() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let lanes = async |room| {
    (
      Lane::of_room(db, AGENT, room).await.unwrap(),
      Lane::of_room(db, OTHER, room).await.unwrap(),
    )
  };

  own_program::set_supervisor(db, SHARED, AGENT, true, 1).await.unwrap();
  assert_eq!(lanes(SHARED).await, (Lane::own(AGENT, SHARED), Lane::main(OTHER)));

  own_program::set(db, OWN, true, 1).await.unwrap();
  assert_eq!(lanes(OWN).await, (Lane::own(AGENT, OWN), Lane::own(OTHER, OWN)));

  own_program::set_supervisor(db, OWN, AGENT, false, 2).await.unwrap();
  own_program::set(db, OWN, true, 3).await.unwrap();
  assert_eq!(lanes(OWN).await, (Lane::main(AGENT), Lane::own(OTHER, OWN)));
}

// Each answerer of a room with whether it keeps a program of its own there.
async fn kept(front: &Front, room: i64) -> Vec<(String, bool)> {
  let (status, answerers) = get(front, &format!("/rooms/{room}/answerers")).await;

  assert_eq!(status, StatusCode::OK, "{answerers}");

  answerers["items"]
    .as_array()
    .unwrap()
    .iter()
    .map(|one| (one["agentName"].as_str().unwrap().to_owned(), one["ownProgram"].as_bool().unwrap()))
    .collect()
}

async fn two_agents(scratch: &Scratch) -> Front {
  let front = stood(scratch, OWNER).await;

  front.standing.agency.registering(vec![
    registration(AGENT, "Agent A", vec![ADDRESS], None),
    registration(OTHER, "Agent B", vec!["b"], None),
  ]);

  front
}

#[tokio::test]
async fn an_agent_room_is_added_with_the_chosen_supervisors_on_programs_of_their_own() {
  let scratch = Scratch::new().await;
  let front = two_agents(&scratch).await;
  let room = |own: &[&str]| json!({ "title": "A room", "supervisors": [AGENT, OTHER], "ownPrograms": own });

  let (status, added) = post(&front, "/rooms", room(&[OTHER])).await;

  assert_eq!(status, StatusCode::CREATED, "{added}");

  let id = added["id"].as_i64().unwrap();

  assert_eq!(kept(&front, id).await, [(AGENT.to_owned(), false), (OTHER.to_owned(), true)]);

  let (status, set) = put(
    &front,
    &format!("/rooms/{id}/supervisors/{AGENT}/own-program"),
    json!({ "ownProgram": true }),
  )
  .await;

  assert_eq!((status, set), (StatusCode::OK, json!({ "agentName": AGENT, "ownProgram": true })));
  assert_eq!(kept(&front, id).await, [(AGENT.to_owned(), true), (OTHER.to_owned(), true)]);

  let (status, _) = put(
    &front,
    &format!("/rooms/{id}/supervisors/agent-z/own-program"),
    json!({ "ownProgram": true }),
  )
  .await;

  assert_eq!(status, StatusCode::NOT_FOUND, "a name the agency does not register");

  for refused in [room(&["agent-z"]), json!({ "provider": "road-a", "roomId": 1, "ownPrograms": [AGENT] })]
  {
    let (status, body) = post(&front, "/rooms", refused).await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body.to_string().contains("ownPrograms"), "{body}");
  }
}

// A word in a room linked to a room with a program of its own goes on that room's session, naming the room it is in.
async fn a_linked_room_s_send_goes_on_its_home_s_lane(scope: Option<&str>) {
  let scratch = Scratch::new().await;

  crate::integration::common::session::no_stages(scratch.db()).await;

  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(StandInChat::new("road-a").owners(OWNER).holding(&[OWN, SHARED]));
  let standing = woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat.clone()], deployment()));
  let session = Arc::new(StandInSession::new("agent-a@main", "Answered.").holding_the_first());
  let receiver = standing.receiver.clone();
  let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), timings(), AGENT);
  let mut agent = registration(AGENT, "Agent A", vec![ADDRESS], None);

  if let Some(scope) = scope {
    agent.row.insert("sessionScope".to_owned(), json!(scope));
  }

  standing.agency.registering(vec![agent]);
  standing.agency.carrying_on(session.clone());
  receiver.hold_runner(Arc::new(runner.clone()));
  own_program::set(receiver.db(), OWN, true, 1).await.unwrap();
  assert!(
    program_room::set(receiver.db(), SHARED, OWN, Some("The linked brief."), 1)
      .await
      .unwrap()
  );
  receiver.launches().lock().await.rooms.extend([OWN, SHARED]);

  let hand = |chat_id: i64, message_id: i64| {
    let runner = runner.clone();

    async move {
      let message = said(chat_id, message_id, "words");

      bmo_receiver::receiver::Runner::hand(&runner, AGENT, &[], &message, room(chat_id), false, false)
        .await;
    }
  };
  let own = Lane::own(AGENT, OWN).key();

  hand(SHARED, 1).await;
  until("the linked room's send", || session.working()).await;
  assert_eq!(session.rooms(), [Some(SHARED)], "the answer goes out in the room spoken in");
  assert!(
    session
      .starts
      .lock()
      .unwrap()
      .iter()
      .all(|scope| *scope == Scope::OwnRoom { room: OWN }),
    "the home's session alone is started"
  );
  assert!(session.prompts()[0].contains("The linked brief."), "{}", session.prompts()[0]);
  assert_eq!(
    runner.holding(AGENT, SHARED).map(|holding| holding.lane().to_owned()),
    Some(own.clone()),
    "the linked room's round is held on its home's lane"
  );
  assert!(
    bmo_receiver::receiver::Runner::say(
      &runner,
      AGENT,
      None,
      SHARED,
      SHARED,
      Saying {
        words: "said in the linked room".to_owned(),
        send: None,
        reply_to: None,
        via: None,
        spoken: None,
      },
    )
    .await
    .is_ok(),
    "a say reaches the round working in the linked room"
  );

  session.let_go();
  until("the round's end", || runner.idle() && !session.working()).await;

  hand(OWN, 2).await;
  until("the home's send", || session.rooms().last() == Some(&Some(OWN))).await;
  until("the home's end", || runner.idle() && !session.working()).await;
  assert_eq!(session.starts.lock().unwrap().last(), Some(&Scope::OwnRoom { room: OWN }));

  program_room::unset(receiver.db(), SHARED).await.unwrap();
  hand(SHARED, 3).await;
  until("the unlinked room's send", || session.rooms().last() == Some(&Some(SHARED))).await;
  until("its end", || runner.idle() && !session.working()).await;
  assert_eq!(
    session.starts.lock().unwrap().last(),
    Some(&match scope {
      Some("agent") => Scope::Agent,
      _ => Scope::Room { room: SHARED },
    }),
    "an unlinked room is back on its own lane"
  );
}

#[tokio::test]
async fn a_linked_room_goes_on_its_home_s_lane_of_a_supervisor_across_rooms() {
  a_linked_room_s_send_goes_on_its_home_s_lane(Some("agent")).await;
}

#[tokio::test]
async fn a_linked_room_goes_on_its_home_s_lane_of_a_supervisor_by_room() {
  a_linked_room_s_send_goes_on_its_home_s_lane(None).await;
}

#[tokio::test]
async fn a_link_is_in_effect_while_its_home_stands_and_takes_the_supervisor() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let lane = async |agent, room| Lane::of_room(db, agent, room).await.unwrap();

  own_program::set(db, OWN, true, 1).await.unwrap();
  assert!(program_room::set(db, SHARED, OWN, None, 1).await.unwrap());
  assert_eq!(lane(AGENT, SHARED).await, Lane::own(AGENT, OWN));

  bmo_receiver::receiver::rows::add_supervisor(db, OWN, AGENT).await.unwrap();
  assert_eq!(lane(AGENT, SHARED).await, Lane::own(AGENT, OWN));
  assert_eq!(lane(OTHER, SHARED).await, Lane::main(OTHER), "the home names another supervisor");

  archived::set(db, OWN, "90", true, 2).await.unwrap();
  assert_eq!(lane(AGENT, SHARED).await, Lane::main(AGENT), "the home is archived");
  archived::set(db, OWN, "90", false, 3).await.unwrap();
  assert_eq!(lane(AGENT, SHARED).await, Lane::own(AGENT, OWN));

  // A link of the home's own is not followed, and none is made to a linked home.
  assert!(!program_room::set(db, -11, SHARED, None, 4).await.unwrap());
  assert!(program_room::set(db, OWN, -13, None, 4).await.unwrap());
  assert_eq!(lane(AGENT, SHARED).await, Lane::own(AGENT, OWN));
}

// A key of a unit, and the unit it belongs to.
const KEY: &str = "key-of-project";
const UNIT: &str = "project";

async fn asked(front: &Front, bearer: &str, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
  let request = Request::builder()
    .method(method)
    .uri(path)
    .header("authorization", format!("Bearer {bearer}"))
    .header("content-type", "application/json")
    .body(Body::from(body.to_string()))
    .unwrap();
  let answer = front.routes.clone().oneshot(request).await.unwrap();
  let status = answer.status();
  let bytes = to_bytes(answer.into_body(), usize::MAX).await.unwrap();

  (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

async fn agent_room(front: &Front, title: &str) -> i64 {
  let (status, added) = added_room(front, json!({ "title": title, "supervisors": [AGENT] })).await;

  assert_eq!(status, StatusCode::CREATED, "{added}");

  added["id"].as_i64().unwrap()
}

fn refusal((status, body): (StatusCode, Value)) -> (StatusCode, String) {
  (status, body["code"].as_str().unwrap_or_default().to_owned())
}

#[tokio::test]
async fn a_link_is_made_and_taken_away_through_the_routes_by_who_may() {
  let scratch = Scratch::new().await;
  let front = two_agents(&scratch).await;
  let web = &front.standing.web;

  web.keying(KEY, UNIT);
  web.granting(UNIT, "editor", "receiver/room:*");
  web.granting(UNIT, "act_for", "receiver/user:*");
  // Each account owns its own record; 77 governs neither room.
  for account in [OWNERS_ACCOUNT, 77] {
    web.relating(relations::tuple(relations::user(account), relations::OWNER, relations::person(account)));
  }

  let room = agent_room(&front, "A group").await;
  let home = agent_room(&front, "A project").await;
  let second = agent_room(&front, "Another project").await;
  let path = |room: i64| format!("/rooms/{room}/program-room");
  let link = |home: i64, by: i64| json!({ "programRoom": home, "brief": "Linked.", "by": by });
  let forbidden = (StatusCode::FORBIDDEN, "forbidden".to_owned());

  for bearer in [KEY, TOKEN, RECEIVER_TOKEN] {
    let answer = asked(&front, bearer, "PUT", &path(room), link(home, OWNERS_ACCOUNT)).await;

    assert_eq!(refusal(answer), forbidden, "no relation on links: {bearer}");
  }

  web.granting(UNIT, "editor", "receiver/program-room:*");

  let put_link = async |room, home, by| asked(&front, KEY, "PUT", &path(room), link(home, by)).await;

  assert_eq!(
    refusal(put_link(room, home, 77).await),
    (StatusCode::FORBIDDEN, "not-room-leader".to_owned())
  );
  assert_eq!(
    refusal(put_link(room, room, OWNERS_ACCOUNT).await),
    (StatusCode::CONFLICT, "same-room".to_owned())
  );
  assert_eq!(
    put_link(room, home, OWNERS_ACCOUNT).await,
    (StatusCode::OK, json!({ "programRoom": home, "shared": true }))
  );
  assert_eq!(
    refusal(put_link(room, second, OWNERS_ACCOUNT).await),
    (StatusCode::CONFLICT, "room-linked".to_owned())
  );
  assert_eq!(
    refusal(put_link(second, room, OWNERS_ACCOUNT).await),
    (StatusCode::CONFLICT, "program-room-linked".to_owned())
  );

  assert_eq!(get(&front, &path(home)).await.1, json!({ "programRoom": null, "shared": true }));
  assert_eq!(get(&front, &format!("/rooms/{room}")).await.1["programRoom"], json!(home));
  assert_eq!(
    get(&front, &format!("/rooms/{home}/program-rooms")).await.1,
    json!({ "items": [{ "id": room, "title": "A group" }], "more": false })
  );

  let unlink = async |query: String| {
    asked(&front, TOKEN, "DELETE", &format!("{}{query}", path(room)), json!({})).await
  };

  assert_eq!(
    refusal(unlink(String::new()).await),
    (StatusCode::BAD_REQUEST, "bad-request".to_owned())
  );
  assert_eq!(
    refusal(unlink(format!("?programRoom={second}")).await),
    (StatusCode::CONFLICT, "program-room-differs".to_owned())
  );
  assert_eq!(
    refusal(unlink("?by=77".to_owned()).await),
    (StatusCode::FORBIDDEN, "not-room-leader".to_owned())
  );

  scratch
    .run(r#"INSERT INTO "bmo_session_rooms" VALUES ('agent-a@main', $1)"#, vec![room.into()])
    .await;
  assert_eq!(
    unlink(format!("?by={OWNERS_ACCOUNT}")).await,
    (StatusCode::OK, json!({ "programRoom": null, "shared": false }))
  );
  assert!(
    !bmo_receiver::receiver::rows::session_saw(scratch.db(), "agent-a@main", room)
      .await
      .unwrap(),
    "the session answering next reads the room afresh"
  );

  put_link(room, home, OWNERS_ACCOUNT).await;
  assert_eq!(unlink(format!("?programRoom={home}")).await.0, StatusCode::OK);

  put(&front, &format!("/rooms/{room}/holder"), json!({ "holder": "work" })).await;
  assert_eq!(
    refusal(put_link(room, home, OWNERS_ACCOUNT).await),
    (StatusCode::CONFLICT, "room-held".to_owned())
  );

  archived::set(scratch.db(), second, "90", true, 1).await.unwrap();
  assert_eq!(
    refusal(put_link(second, home, OWNERS_ACCOUNT).await),
    (StatusCode::CONFLICT, "linked-room-archived".to_owned())
  );
}

// An instruction for a linked room, as the brain queues one when a promise is due, goes to the lane that answers it.
#[tokio::test]
async fn a_due_promise_of_a_linked_room_wakes_its_home_s_session_once_and_its_own_after_unlinking() {
  a_due_promise_follows_the_link(true).await;
}

// A chat service's group room naming nobody takes nothing queued but while it is linked.
#[tokio::test]
async fn a_due_promise_of_a_linked_group_naming_nobody_goes_while_it_is_linked_alone() {
  a_due_promise_follows_the_link(false).await;
}

async fn a_due_promise_follows_the_link(named: bool) {
  let scratch = Scratch::new().await;

  crate::integration::common::session::no_stages(scratch.db()).await;

  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(StandInChat::new("road-a").owners(OWNER).holding(&[OWN, SHARED]));
  let standing = woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat.clone()], deployment()));
  let session = Arc::new(StandInSession::new("agent-a@main", "Answered."));
  let receiver = standing.receiver.clone();
  let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), timings(), AGENT);

  standing.agency.registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None)]);
  standing.agency.carrying_on(session.clone());
  receiver.hold_runner(Arc::new(runner.clone()));
  own_program::set(receiver.db(), OWN, true, 1).await.unwrap();
  assert!(program_room::set(receiver.db(), SHARED, OWN, None, 1).await.unwrap());
  receiver.launches().lock().await.rooms.extend([OWN, SHARED]);

  if named {
    bmo_receiver::receiver::rows::add_supervisor(receiver.db(), SHARED, AGENT)
      .await
      .unwrap();
  }

  let due = async |kind: &'static str| {
    let queued = Queued {
      kind: Some(kind),
      sort: Some("reminder"),
      publisher: Some("brain"),
      once: true,
      ..Queued::default()
    };

    queue(receiver.db(), AGENT, SHARED, "the promise is due", &queued).await.unwrap();

    let mut last = 0;

    deliver_pending(&receiver, &runner, &mut last, now_ms(), 0).await.unwrap();
  };

  due("schedule:1").await;
  until("the promise's send", || !session.rooms().is_empty()).await;
  until("its end", || runner.idle() && !session.working()).await;
  due("schedule:1").await;
  assert_eq!(session.rooms(), [Some(SHARED)], "once, answered in the linked room");
  assert!(
    session
      .starts
      .lock()
      .unwrap()
      .iter()
      .all(|scope| *scope == Scope::OwnRoom { room: OWN }),
    "{:?}",
    session.starts.lock().unwrap()
  );

  program_room::unset(receiver.db(), SHARED).await.unwrap();
  due("schedule:2").await;

  if !named {
    assert_eq!(session.rooms().len(), 1, "unlinked, the room's promise is let go");

    return;
  }

  until("the next promise's send", || session.rooms().len() == 2).await;
  until("its end", || runner.idle() && !session.working()).await;
  assert_eq!(session.rooms()[1], Some(SHARED));
  assert_eq!(session.starts.lock().unwrap().last(), Some(&Scope::Room { room: SHARED }));
}

#[tokio::test]
async fn the_rooms_offered_for_a_link_are_those_the_account_may_link() {
  let scratch = Scratch::new().await;
  let front = two_agents(&scratch).await;
  let web = &front.standing.web;
  let db = scratch.db();

  web.keying(KEY, UNIT);
  web.granting(UNIT, "viewer", "receiver/room:*");
  web.granting(UNIT, "act_for", "receiver/user:*");
  for account in [OWNERS_ACCOUNT, 77] {
    web.relating(relations::tuple(relations::user(account), relations::OWNER, relations::person(account)));
  }

  let free = agent_room(&front, "Free").await;
  let held_room = agent_room(&front, "Held").await;
  let archived_room = agent_room(&front, "Archived").await;
  let linked = agent_room(&front, "Linked").await;
  let unlisted = agent_room(&front, "Unlisted").await;
  let others = agent_room(&front, "Another account's own").await;

  held::set(db, held_room, "unit-a", 1).await.unwrap();
  archived::set(db, archived_room, "90", true, 1).await.unwrap();
  listed::set(db, unlisted, false, 1).await.unwrap();
  crate::integration::common::kept_private_to(&front.standing.receiver, others, 77).await;
  assert!(program_room::set(db, linked, free, None, 1).await.unwrap());

  let offered =
    async |query: String| asked(&front, KEY, "GET", &format!("/program-rooms{query}"), Value::Null).await;
  let (status, answer) = offered(format!("?by={OWNERS_ACCOUNT}")).await;

  assert_eq!(status, StatusCode::OK, "{answer}");
  assert_eq!(answer, json!({ "items": [{ "id": free, "title": "Free" }], "more": false }));
  assert_eq!(
    offered("?by=77".to_owned()).await.1["items"],
    json!([{ "id": others, "title": "Another account's own" }]),
    "77 governs its own private room alone"
  );
  assert_eq!(
    refusal(offered(String::new()).await),
    (StatusCode::BAD_REQUEST, "bad-request".to_owned())
  );

  let request = Request::get("/program-rooms?by=77")
    .header("authorization", format!("Bearer {KEY}"))
    .header("owner-key", OWNERS_ACCOUNT.to_string())
    .body(Body::empty())
    .unwrap();
  let status = front.routes.clone().oneshot(request).await.unwrap().status();

  assert_eq!(status, StatusCode::BAD_REQUEST, "another account's rooms under the caller's own name");
}
