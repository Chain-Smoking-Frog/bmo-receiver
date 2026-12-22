//! What the receiver keeps for a moment (`docs/receiver.md`, 「What is kept for a moment」): a chat service's facts
//! of a room and the agency's list of agents are asked once within their span and again once it has passed, the
//! room list reads the agents once for all its rooms, a page of a room's line reads the room's facts kept, and a
//! service that answers nothing of itself is waited for the bound a reading names and asked again by the next.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::http::StatusCode;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::receiver::wake::agents;
use bmo_receiver::roads::Roads;
use receiver_ports::chat::{Chat, ChatServices};

use crate::integration::common::Scratch;
use crate::integration::common::queue::{get, stood_on};
use crate::integration::common::units::{AGENT, OWNER, StandInChat, registration, standing};

// The span the tests keep an answer for: long enough that a read straight after another falls inside it.
const SPAN: Duration = Duration::from_millis(300);

// The span a reading of a room is waited for, where the policy's three seconds are too long for a test to stand.
const ANSWER: Duration = Duration::from_millis(150);

// A room the chat service holds, and one it does not.
const HELD: i64 = -701;
const NOT_HELD: i64 = -702;

fn service() -> Arc<StandInChat> {
  Arc::new(StandInChat::new("chat-a").owners(HELD).agent_in(HELD, 7))
}

fn asked(chat: &StandInChat) -> usize {
  chat.rooms_asked.load(Ordering::SeqCst)
}

#[tokio::test]
async fn a_rooms_facts_are_asked_once_within_the_span_and_again_after_it() {
  let chat = service();
  let roads =
    Roads::keeping_for(ChatServices::of([("chat-a".to_owned(), chat.clone() as Arc<dyn Chat>)]), SPAN);

  roads.with_owner(OWNER);

  assert_eq!(roads.room_facts(HELD).await.unwrap().identity, Some(7));
  assert_eq!(roads.identity_in(HELD).await.unwrap(), Some(7));
  assert_eq!(roads.room_road(HELD).await.unwrap().as_deref(), Some("chat-a"));
  assert_eq!(asked(&chat), 1, "every fact of the room within the span is the one answer kept");

  assert_eq!(roads.room_road(NOT_HELD).await.unwrap(), None);
  assert_eq!(roads.identity_in(NOT_HELD).await.unwrap(), None);
  assert_eq!(asked(&chat), 2, "a room the service does not hold is kept as not held");

  roads.forget_room(HELD);
  assert_eq!(roads.identity_in(HELD).await.unwrap(), Some(7));
  assert_eq!(asked(&chat), 3, "a room let go is asked again");

  tokio::time::sleep(SPAN + Duration::from_millis(100)).await;

  assert_eq!(roads.identity_in(HELD).await.unwrap(), Some(7));
  assert_eq!(roads.identity_in(NOT_HELD).await.unwrap(), None);
  assert_eq!(asked(&chat), 5, "past the span each room is asked again");
}

// "A request that walks every room waits for a service that is slow or out of reach once, not once a room."
#[tokio::test]
async fn a_chat_service_that_does_not_answer_is_waited_for_once_and_passed_by_for_the_other_rooms() {
  let hung = Arc::new(StandInChat::new("chat-a").silent());
  let roads =
    Roads::keeping_for(ChatServices::of([("chat-a".to_owned(), hung.clone() as Arc<dyn Chat>)]), SPAN)
      .waiting_within(ANSWER);
  let began = std::time::Instant::now();

  for room in [HELD, NOT_HELD, -703, -704, -705] {
    assert_eq!(
      roads.identity_in(room).await.unwrap(),
      None,
      "a room its service does not answer for has no identity"
    );
  }

  assert_eq!(
    asked(&hung),
    1,
    "the service is asked of the first room and of no other while it is passed by"
  );
  assert!(
    began.elapsed() < 4 * ANSWER,
    "five rooms waited for the service once: {:?}",
    began.elapsed()
  );
}

// "and for what it declares of itself and the owner's room it names, which the next reading asks again rather than
// passes by."
#[tokio::test]
async fn a_service_that_answers_nothing_of_itself_is_waited_for_a_span_and_asked_again() {
  let hung = Arc::new(StandInChat::new("chat-a").silent_about_itself().holding(&[HELD]));
  let roads =
    Roads::keeping_for(ChatServices::of([("chat-a".to_owned(), hung.clone() as Arc<dyn Chat>)]), SPAN)
      .waiting_within(ANSWER);

  roads.with_owner(OWNER);

  let asked = || {
    (
      hung.declarations_asked.load(Ordering::SeqCst),
      hung.private_rooms_asked.load(Ordering::SeqCst),
    )
  };

  let began = std::time::Instant::now();

  assert_eq!(
    roads.declaration("chat-a").await,
    None,
    "a service that answers nothing of itself declares nothing"
  );
  assert_eq!(
    roads.answering(NOT_HELD, Some("chat-a")).await.unwrap(),
    None,
    "and a room it neither holds nor says it reaches answers no road"
  );

  assert!(
    began.elapsed() < 2 * ANSWER + Duration::from_millis(100),
    "both readings waited the bound they name, not the service: {:?}",
    began.elapsed()
  );
  assert_eq!(asked(), (1, 1), "each question of itself was asked once");

  assert_eq!(roads.declaration("chat-a").await, None);
  assert_eq!(roads.answering(NOT_HELD, Some("chat-a")).await.unwrap(), None);
  assert_eq!(
    asked(),
    (2, 2),
    "a service that answered nothing of itself is asked again by the next reading, not passed by for a span"
  );
}

#[tokio::test]
async fn the_agents_are_asked_once_within_the_span_and_again_after_it() {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let standing = standing(scratch.db(), DataRoot::new(data.path()), vec![]);
  let receiver = standing.receiver.clone().keeping_agents_for(SPAN);
  let asked = || standing.agency.agents_asked.load(Ordering::SeqCst);

  standing.agency.registering(vec![registration(AGENT, "Agent A", vec![], None)]);

  assert!(agents::registered(&receiver, AGENT).await.unwrap().is_some());
  assert_eq!(agents::default_designated(&receiver).await.unwrap().name, AGENT);
  assert!(receiver.agents().await.is_ok());
  assert_eq!(asked(), 1, "every read within the span is the one list kept");

  receiver.forget_agents();
  assert!(agents::registered(&receiver, AGENT).await.unwrap().is_some());
  assert_eq!(asked(), 2, "a list let go is asked again");

  tokio::time::sleep(SPAN + Duration::from_millis(100)).await;

  assert!(agents::registered(&receiver, AGENT).await.unwrap().is_some());
  assert_eq!(asked(), 3, "past the span the agency is asked again");
}

#[tokio::test]
async fn the_room_list_reads_no_agents_and_a_page_reads_the_rooms_facts_kept() {
  let scratch = Scratch::unseeded().await;
  let chat = service();
  let front = stood_on(&scratch, OWNER, vec![chat.clone()]).await;
  let agency = front.standing.agency.clone();

  for (room, message) in [(HELD, 1), (HELD, 2), (NOT_HELD, 1)] {
    scratch.message(room, message, OWNER).await;
  }

  let (status, listed) = get(&front, "/rooms").await;

  assert_eq!(status, StatusCode::OK, "{listed}");
  assert_eq!(listed["items"].as_array().unwrap().len(), 2);
  assert_eq!(
    agency.agents_asked.load(Ordering::SeqCst),
    0,
    "a room's supervisors and whose private room it is are its own rows, so the agents are never read for the list"
  );
  assert_eq!(asked(&chat), 2, "each room's facts asked once");

  assert_eq!(get(&front, "/rooms").await.0, StatusCode::OK);
  assert_eq!(asked(&chat), 2, "the second list reads the facts kept");

  for path in [
    format!("/rooms/{HELD}/messages?limit=1"),
    format!("/rooms/{NOT_HELD}/messages?limit=100"),
  ] {
    let (status, page) = get(&front, &path).await;

    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["items"].as_array().unwrap().len(), 1, "{path}: {page}");
  }

  assert_eq!(asked(&chat), 2, "a page reads the room's facts kept");
}
