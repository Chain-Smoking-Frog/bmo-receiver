//! What the receiver keeps for a moment (`docs/receiver.md`, 「What is kept for a moment」): a chat service's facts
//! of a room and the agency's list of agents are asked once within their span and again once it has passed, the
//! room list reads the agents once for all its rooms, a page of a room's line reads the room's facts kept, and a
//! service that answers nothing of itself is waited for the bound a reading names and asked again by the next. Roads
//! reading strictly tell a service that did not answer from one that answered no.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::http::StatusCode;
use bmo_chat_client::{ChatModeStanding, ChatVoice};
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::receiver::wake::agents;
use bmo_receiver::roads::{Road, Roads, added, providers};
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

// Roads over the services in the order given, passing a silent one by for `silent`.
fn roads_over(chats: &[&Arc<StandInChat>], silent: Duration) -> Roads {
  Roads::keeping_for(
    ChatServices::of(chats.iter().map(|chat| (chat.key.clone(), (*chat).clone() as Arc<dyn Chat>))),
    SPAN,
  )
  .waiting_within(ANSWER)
  .passing_by_for(silent)
}

// A message of a room handed over on the road `via`.
async fn came_on(scratch: &Scratch, room: i64, via: &str) {
  scratch.message(room, 1, OWNER).await;
  scratch
    .run(
      r#"UPDATE "messages" SET "via" = $2 WHERE "chat_id" = $1"#,
      vec![room.into(), via.into()],
    )
    .await;
}

#[tokio::test]
async fn a_service_that_does_not_answer_of_a_room_is_an_error_to_a_strict_reading_alone() {
  let hushed = service();
  let down = Arc::new(StandInChat::new("chat-a").down());

  hushed.hush();

  for chat in [&hushed, &down] {
    let roads = roads_over(&[chat], Duration::ZERO);
    let strict = roads.strictly();

    assert!(strict.room_facts(HELD).await.is_err(), "whose one-to-one it is was not read");
    assert!(strict.room_road(HELD).await.is_err(), "nor the road it is on");
    assert!(strict.said_private_to(HELD).await.is_err());

    assert_eq!(roads.room_facts(HELD).await.unwrap().private_to, None);
    assert_eq!(roads.room_road(HELD).await.unwrap(), None);
    assert_eq!(roads.said_private_to(HELD).await.unwrap(), None);
    assert_eq!(roads.room_of("chat-a", HELD).await.unwrap(), None);
  }

  hushed.unhush();

  let strict = roads_over(&[&hushed], Duration::ZERO).strictly();

  assert_eq!(
    strict.room_facts(HELD).await.unwrap().private_to,
    Some(OWNER),
    "once it answers it is read"
  );
  assert_eq!(
    strict.room_road(NOT_HELD).await.unwrap(),
    None,
    "a room it answers it does not hold is none"
  );
}

#[tokio::test]
async fn a_service_passed_by_is_an_error_to_a_strict_reading_without_being_asked() {
  let chat = service();
  let roads = roads_over(&[&chat], Duration::from_secs(60));

  roads.with_owner(OWNER);
  chat.hush();
  assert_eq!(roads.room_road(HELD).await.unwrap(), None);
  chat.unhush();

  let strict = roads.strictly();

  assert!(strict.room_facts(HELD).await.is_err());
  assert!(strict.reads_only("chat-a", HELD).await.is_err());
  assert!(added::reading_voice(&strict, "chat-a", HELD).await.is_err());
  assert!(added::speaks_in_its_own_account(&strict, "chat-a", HELD).await.is_err());
  assert!(strict.declaration_read("chat-a").await.is_err());
  assert!(strict.shown(HELD).await.is_err());
  assert!(strict.one_to_one_with(OWNER).await.is_err());
  assert_eq!(asked(&chat), 1, "only the reading that found it silent asked of the room");
  assert_eq!(chat.declarations_asked.load(Ordering::SeqCst), 0);
  assert_eq!(chat.private_rooms_asked.load(Ordering::SeqCst), 0);

  assert!(roads.declaration("chat-a").await.is_some());
  assert!(
    strict.declaration_read("chat-a").await.unwrap().is_some(),
    "a declaration kept answers while its service is passed by"
  );
}

#[tokio::test]
async fn a_silent_service_ends_no_strict_reading_of_a_room_another_holds_or_it_cannot_hold() {
  let scratch = Scratch::unseeded().await;
  let silent = Arc::new(StandInChat::new("chat-a").silent());
  let other = Arc::new(StandInChat::new("chat-b").privating(HELD, 77));
  let roads = roads_over(&[&silent, &other], Duration::from_secs(60));

  roads.with_store(scratch.db().clone());

  let strict = roads.strictly();

  assert_eq!(strict.room_road(HELD).await.unwrap().as_deref(), Some("chat-b"));
  assert_eq!(strict.room_facts(HELD).await.unwrap().private_to, Some(77));

  let (listed_there, listed_elsewhere, came_there, came_elsewhere, on_record) =
    (-711, -712, -713, -714, -715);
  let record = Road::Record.key();

  providers::choose(scratch.db(), listed_there, &["chat-a".to_owned()]).await.unwrap();
  providers::choose(scratch.db(), listed_elsewhere, &["chat-b".to_owned()]).await.unwrap();
  came_on(&scratch, listed_elsewhere, "chat-a").await;
  came_on(&scratch, came_there, "chat-a").await;
  came_on(&scratch, came_elsewhere, "chat-b").await;
  came_on(&scratch, on_record, record).await;

  for (room, may_hold) in [
    (listed_there, true),
    (listed_elsewhere, false),
    (came_there, true),
    (came_elsewhere, false),
    (on_record, true),
    (NOT_HELD, true),
  ] {
    assert_eq!(strict.room_road(room).await.is_err(), may_hold, "room {room}");
    assert_eq!(strict.room_facts(room).await.is_err(), may_hold, "room {room}");
    assert_eq!(added::speechless(&strict, room).await.is_err(), may_hold, "room {room}");
    assert_eq!(roads.room_road(room).await, Ok(None), "room {room}");
  }

  assert_eq!(
    roads.unasked(came_there).await.unwrap(),
    Some(Road::Record),
    "a reading that is not strict takes a room with messages for one on the record alone"
  );
  assert!(strict.unasked(came_there).await.is_err(), "and a strict one does not");
}

#[tokio::test]
async fn a_service_that_declares_nothing_is_an_error_where_a_strict_reading_turns_on_its_modes() {
  let chat = Arc::new(
    StandInChat::new("chat-a")
      .holding(&[HELD, -703])
      .room_moding(-703, &[ChatVoice::HumanReader]),
  );
  let roads = roads_over(&[&chat], Duration::ZERO);
  let strict = roads.strictly();

  chat.moding(ChatVoice::HumanAvatar, ChatModeStanding::Active);
  chat.hush_declaration(true);

  assert!(strict.reads_only("chat-a", HELD).await.is_err());
  assert!(added::reading_voice(&strict, "chat-a", HELD).await.is_err());
  assert!(added::speaks_in_its_own_account(&strict, "chat-a", HELD).await.is_err());
  assert!(added::speechless(&strict, HELD).await.is_err());
  assert!(
    strict.reads_only("chat-a", -703).await.unwrap(),
    "a room stating its modes needs no declaration"
  );

  assert!(!roads.reads_only("chat-a", HELD).await.unwrap());
  assert_eq!(added::reading_voice(&roads, "chat-a", HELD).await.unwrap(), None);
  assert!(!added::speechless(&roads, HELD).await.unwrap());

  chat.hush_declaration(false);

  assert_eq!(
    added::reading_voice(&strict, "chat-a", HELD).await.unwrap(),
    Some(ChatVoice::HumanAvatar)
  );
  assert!(added::speechless(&strict, HELD).await.unwrap());
}

#[tokio::test]
async fn one_service_that_can_speak_in_a_room_settles_that_it_is_not_read_only() {
  let scratch = Scratch::unseeded().await;
  let silent = Arc::new(StandInChat::new("chat-a").silent());
  let (speaking, reading) = (-721, -722);
  let other = Arc::new(
    StandInChat::new("chat-b")
      .holding(&[speaking, reading])
      .room_moding(speaking, &[ChatVoice::BotAccount])
      .room_moding(reading, &[ChatVoice::HumanReader]),
  );
  let roads = roads_over(&[&silent, &other], Duration::from_secs(60));

  roads.with_store(scratch.db().clone());

  for room in [speaking, reading] {
    providers::choose(scratch.db(), room, &["chat-a".to_owned(), "chat-b".to_owned()])
      .await
      .unwrap();
  }

  let strict = roads.strictly();

  assert!(!providers::read_only(scratch.db(), &strict, speaking).await.unwrap());
  assert!(!added::speechless(&strict, speaking).await.unwrap());
  assert!(providers::read_only(scratch.db(), &strict, reading).await.is_err());
  assert!(added::speechless(&strict, reading).await.is_err());

  assert!(!providers::read_only(scratch.db(), &roads, reading).await.unwrap());
  assert!(added::speechless(&roads, reading).await.unwrap());
}

#[tokio::test]
async fn a_strict_reading_of_where_a_room_is_shown_turns_on_every_service_until_one_shows_it() {
  let silent = Arc::new(StandInChat::new("chat-a"));
  let other = Arc::new(StandInChat::new("chat-b").holding(&[HELD]));
  let showing = Arc::new(StandInChat::new("chat-c").showing(OWNER).holding(&[HELD]));

  silent.hush_declaration(true);

  let unshown = roads_over(&[&silent, &other], Duration::ZERO);
  let strict = unshown.strictly();

  assert!(strict.shown(HELD).await.is_err());
  assert!(!unshown.shown(HELD).await.unwrap());
  assert_eq!(
    strict.unasked(HELD).await.unwrap(),
    Some(Road::Service("chat-b".to_owned())),
    "the room's own road still answers"
  );
  assert!(roads_over(&[&silent, &showing], Duration::ZERO).strictly().shown(HELD).await.unwrap());

  let shown = roads_over(&[&showing], Duration::ZERO);

  shown.with_owner(OWNER);
  showing.hush_private_rooms(true);
  assert!(
    shown.strictly().shown(NOT_HELD).await.is_err(),
    "the owner's room it reaches was not read"
  );
  assert!(!shown.shown(NOT_HELD).await.unwrap());
}

#[tokio::test]
async fn a_persons_one_to_one_is_the_one_a_service_names_and_an_error_where_none_does_and_one_is_silent() {
  let silent = Arc::new(StandInChat::new("chat-a").privating(HELD, 77));
  let other = Arc::new(StandInChat::new("chat-b").privating(NOT_HELD, 78));
  let roads = roads_over(&[&silent, &other], Duration::ZERO);
  let strict = roads.strictly();

  silent.hush_private_rooms(true);

  assert_eq!(strict.one_to_one_with(78).await.unwrap(), Some(NOT_HELD));
  assert!(strict.one_to_one_with(77).await.is_err());
  assert_eq!(roads.one_to_one_with(77).await.unwrap(), None);

  silent.hush_private_rooms(false);

  assert_eq!(strict.one_to_one_with(77).await.unwrap(), Some(HELD));
  assert_eq!(strict.one_to_one_with(79).await.unwrap(), None);
}
