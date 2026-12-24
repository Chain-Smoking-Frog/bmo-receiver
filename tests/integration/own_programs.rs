//! A room that keeps a program of its own (docs/unified-bmo.md, 「A room with a program of its own」; docs/api.md,
//! 「Rooms」 and 「Handoffs」): the property and the room's brief set and read through the routes; a supervisor's send
//! in such a room going on the room's own lane and session, never waiting on a send the main lane holds, for both
//! session scopes; the agency's handoff asking by the own room's session id answered in that lane and room; each
//! supervisor's own choice over the room's, set through its route or as an agent room is added.

use std::sync::Arc;

use axum::http::StatusCode;
use bmo_receiver::chat::around::Around;
use bmo_receiver::chat::conversation::Saying;
use bmo_receiver::chat::handoff::pending_key;
use bmo_receiver::chat::lane::Lane;
use bmo_receiver::chat::runner::Runner;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::receiver::{Inbound, Room};
use bmo_receiver::roads::own_program;
use bmo_receiver::store::settings;
use receiver_ports::agency::Scope;
use serde_json::json;

use crate::integration::common::Scratch;
use crate::integration::common::helpers::{timings, until};
use crate::integration::common::queue::{Front, get, post, put, stood};
use crate::integration::common::session::{StandInSession, writing_handoff};
use crate::integration::common::units::{
  ADDRESS, AGENT, OWNER, StandInChat, deployment, registration, unrun, woken,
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
