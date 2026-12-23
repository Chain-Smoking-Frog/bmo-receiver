//! A room's round carried whole (docs/wake.md, 「The room's queue and the round」; docs/bmo-window.md, 「Every
//! road into the agent」): the owner's words filed in his chat wake the default answerer's conversations, the round
//! composes its send and carries it into the agency's session, its answer goes back to the room, and words that
//! come into the room while the send works and that the send does not take wait, and the round's closing check
//! shows them before its message goes out. Words a send takes while it works move its round in the live picture on
//! and out of the queue, and each carries a verdict of what the round's marks made of it. A send and the words pushed
//! into it name the room's files they hand over.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::extract::Request;
use tower::ServiceExt;

use bmo_receiver::routes::routes;
use room_calls::sends::{Act, Asked, Asker, SayInput};

use bmo_receiver::chat::around::Around;
use bmo_receiver::chat::conversation::Timings;
use bmo_receiver::chat::instructions::{Pass, Queued, Rooms, queue};
use bmo_receiver::chat::runner::Runner;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::events::Events;
use bmo_receiver::receiver::{Context, Inbound, Room};
use bmo_receiver::roads::Road;
use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::fill_marks;
use receiver_ports::agency::{Agent, Said};
use serde_json::{Value, json};

use crate::integration::common::Scratch;
use crate::integration::common::helpers::{owner_said as said, owners_room, timings, until};
use crate::integration::common::queue::as_console;
use crate::integration::common::session::StandInSession;
use crate::integration::common::units::{
  ADDRESS, AGENT, BRAIN, OWNER, OWNERS_ACCOUNT, ROUND_RUN, StandInChat, Standing, deployment, owned_by,
  registration, unrun, woken,
};

/// What the session's every send ends with.
pub(crate) const ANSWER: &str = "Here is what was asked.";

/// The session the default answerer's rounds go on.
pub(crate) const SESSION: &str = "agent-a@room";

const TOKEN: &str = "the-token";

pub(crate) const FIRST: &str = "the first words";
const LATER: &str = "words said while the send works";

/// A round of the owner's chat, standing on the receiver's own conversations and the stand-in units, whose
/// session holds its first send working until words said meanwhile are waiting in the room.
pub(crate) struct Round {
  _scratch: Scratch,
  _data: tempfile::TempDir,
  pub(crate) standing: Standing,
  pub(crate) chat: Arc<StandInChat>,
  pub(crate) session: Arc<StandInSession>,
  pub(crate) runner: Runner,
}

impl Round {
  async fn said_meanwhile() -> Self {
    Round::timed(timings()).await
  }

  async fn timed(timings: Timings) -> Self {
    Round::meanwhile(timings, StandInSession::new(SESSION, ANSWER)).await
  }

  // A round whose first send is still working when the room says more, its session answering as `session` does.
  async fn meanwhile(timings: Timings, session: StandInSession) -> Self {
    let round = Round::stood(timings, session, None).await;

    round.hear(1, FIRST).await;
    until("the first send", || round.session.working()).await;
    round.hear(2, LATER).await;
    until("the words said meanwhile waiting", || round.runner.of(AGENT).buffered(OWNER) == [2]).await;
    // A look at the working send passes, and the stand-in agency takes nothing pushed into it.
    tokio::time::sleep(Duration::from_millis(50)).await;
    round.say(ANSWER).await;
    round.session.let_go();
    until("the rounds' end", || round.runner.idle() && !round.session.working()).await;

    round
  }

  // The round's standing before a word is heard, its session holding the first send working: its news the
  // receiver's own stream where `news` stands, else the recording hearer.
  pub(crate) async fn stood(timings: Timings, session: StandInSession, news: Option<Arc<Events>>) -> Self {
    let agent = registration(AGENT, "Agent A", vec![ADDRESS], None);

    Round::stood_on(timings, session, news, StandInChat::new("road-a").owners(OWNER), agent).await
  }

  // The same standing over the service and the agent's registration given.
  async fn stood_on(
    timings: Timings,
    session: StandInSession,
    news: Option<Arc<Events>>,
    chat: StandInChat,
    agent: Agent,
  ) -> Self {
    Round::stood_reopening(timings, session, news, chat, agent, None, true).await
  }

  // The same standing, its lane waiting `reopen` rather than the policy's repeat window before it opens itself
  // the next round of a room whose waiting words no row would open, and holding its first send working only
  // where `hold_first` says so.
  async fn stood_reopening(
    timings: Timings,
    session: StandInSession,
    news: Option<Arc<Events>>,
    chat: StandInChat,
    agent: Agent,
    reopen: Option<Duration>,
    hold_first: bool,
  ) -> Self {
    let scratch = Scratch::new().await;
    crate::integration::common::session::no_stages(scratch.db()).await;
    let data = tempfile::tempdir().unwrap();
    let chat = Arc::new(chat);

    let mut standing =
      woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat.clone()], deployment()));

    standing.receiver = standing.receiver.clone().sending_again_every(Duration::from_millis(1));

    if let Some(reopen) = reopen {
      standing.receiver = standing.receiver.reopening_after(reopen);
    }

    if let Some(news) = news {
      standing.receiver = standing.receiver.with_news(news);
    }

    let session = Arc::new(if hold_first { session.holding_the_first() } else { session });
    let receiver = standing.receiver.clone();
    let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), timings, AGENT);

    standing.agency.registering(vec![agent]);
    standing.agency.carrying_on(session.clone());
    receiver.hold_runner(Arc::new(runner.clone()));

    Round {
      _scratch: scratch,
      _data: data,
      standing,
      chat,
      session,
      runner,
    }
  }

  pub(crate) async fn hear(&self, message_id: i64, text: &str) {
    self
      .standing
      .receiver
      .message(&said(message_id, text), &Context::default(), owners_room())
      .await
      .unwrap();
  }

  // Words arriving in another room of the same lane, handed to the conversations directly.
  async fn enqueue_in(&self, room: i64, message_id: i64, text: &str) {
    self
      .runner
      .of(AGENT)
      .enqueue(
        Inbound {
          chat_id: room,
          ..said(message_id, text)
        },
        owners_room(),
        false,
      )
      .await;
  }

  fn pushes(&self) -> Vec<(String, String)> {
    self.standing.agency.pushes.lock().unwrap().clone()
  }

  // Every send handed to the room's chat service, as the words it carried.
  fn sent(&self) -> Vec<String> {
    self.chat.sent().iter().map(|send| serde_json::to_string(send).unwrap()).collect()
  }

  // A send the agent's own round asks into the room its send works in, as its tools ask it, and what the
  // receiver answered.
  pub(crate) async fn sends(&self, act: Act) -> Value {
    let asker = Asker {
      room: Some(OWNER),
      via: Some("road-a".to_owned()),
      agent_name: Some(AGENT.to_owned()),
      by: Some(format!("chat:{OWNER}")),
      ..Asker::default()
    };
    let request = Request::post("/sends")
      .header("authorization", format!("Bearer {TOKEN}"))
      .body(Body::from(serde_json::to_string(&Asked { asker, act }).unwrap()))
      .unwrap();
    let answer = routes(self.standing.receiver.clone(), TOKEN).oneshot(request).await.unwrap();

    assert_eq!(answer.status(), axum::http::StatusCode::OK);
    serde_json::from_slice(&to_bytes(answer.into_body(), usize::MAX).await.unwrap()).unwrap()
  }

  // The round's own `say` of `text` into the room, and what the receiver answered.
  async fn say(&self, text: &str) -> Value {
    self
      .sends(Act::Say(SayInput {
        chat: None,
        via: None,
        text: text.to_owned(),
        reply: false,
        reply_to: None,
        as_is: vec![],
      }))
      .await
  }
}

#[tokio::test]
async fn a_refused_push_of_another_rooms_words_opens_that_rooms_round_next() {
  const OTHER: i64 = OWNER + 1;
  let other_words = "words of the other room".to_owned();

  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), None).await;

  // The working send refuses the other room's words pushed into it, so they go back and wait their own round.
  *round.standing.agency.saying.lock().unwrap() = Some(Said::Refused);
  round.hear(1, FIRST).await;
  until("the first send", || round.session.working()).await;
  round.enqueue_in(OTHER, 3, &other_words).await;
  until("the other room waiting for the lane", || round.runner.of(AGENT).buffered(OTHER) == [3]).await;
  round.hear(2, LATER).await;
  until("the words said meanwhile waiting", || round.runner.of(AGENT).buffered(OWNER) == [2]).await;
  // A look at the working send passes, and the stand-in agency refuses what is pushed into it.
  tokio::time::sleep(Duration::from_millis(50)).await;
  round.session.let_go();
  until("the rounds' end", || round.runner.idle() && !round.session.working()).await;

  let prompts = round.session.prompts();

  assert_eq!(
    prompts.len(),
    3,
    "the room's send, the other room's, then the room's next: {prompts:#?}"
  );
  assert!(prompts[0].contains(FIRST) && !prompts[0].contains(LATER), "{}", prompts[0]);
  assert!(prompts[1].contains(&other_words), "the other room goes next: {}", prompts[1]);
  assert!(
    prompts[2].contains(LATER),
    "the words said meanwhile open the room's next round: {}",
    prompts[2]
  );
}

// An answer the delegation chain keeps from the chat service its room is answered on is not sent, whatever opened
// its send: the round ends as a silent one does (docs/wake.md, 「Who reaches the session」).
#[tokio::test]
async fn an_answer_the_chain_keeps_from_its_chat_service_is_not_sent_and_the_round_ends() {
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), None).await;
  let mut owned = registration(AGENT, "Agent A", vec![ADDRESS], None);

  owned.row.insert("ownerAccount".to_owned(), json!(91));
  round.standing.agency.registering(vec![owned]);
  round.hear(1, FIRST).await;
  until("the first send", || round.session.working()).await;

  // The account's chain narrows its chat services while the send works.
  round.standing.web.narrowing(91, Some(&["road-b"]));
  round.session.let_go();
  until("the round's end", || round.runner.idle() && !round.session.working()).await;

  assert!(round.sent().is_empty(), "{:?}", round.sent());
}

#[tokio::test]
async fn words_a_waiting_send_did_not_take_are_offered_again_and_go_into_it() {
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), None).await;

  *round.standing.agency.saying.lock().unwrap() = Some(Said::Waiting);
  round.hear(1, FIRST).await;
  until("the first send", || round.session.working()).await;
  round.hear(2, LATER).await;
  until("the words offered again while the send waits", || round.pushes().len() >= 2).await;

  // The wait on the person is over.
  *round.standing.agency.saying.lock().unwrap() = Some(Said::Delivered);
  until("the words taken", || round.runner.of(AGENT).buffered(OWNER).is_empty()).await;
  round.session.let_go();
  until("the rounds' end", || round.runner.idle() && !round.session.working()).await;

  let prompts = round.session.prompts();

  assert!(round.pushes().last().unwrap().1.contains(LATER), "{:?}", round.pushes());
  assert_eq!(prompts.len(), 1, "the words open no next round: {prompts:#?}");
}

#[tokio::test]
async fn words_are_pushed_as_they_arrive_without_waiting_for_the_look() {
  let hourly = Timings {
    look: Duration::from_secs(3600),
    ..timings()
  };
  let round = Round::stood(hourly, StandInSession::new(SESSION, ANSWER), None).await;

  *round.standing.agency.saying.lock().unwrap() = Some(Said::Delivered);
  round
    .runner
    .of(AGENT)
    .instruct(OWNER, "a line of the system's".to_owned(), None, None, vec![])
    .await;
  until("the first send", || round.session.working()).await;
  round.hear(2, LATER).await;
  until("the words pushed", || round.pushes().iter().any(|(_, words)| words.contains(LATER))).await;
  round.session.let_go();
  until("the rounds' end", || round.runner.idle() && !round.session.working()).await;

  assert_eq!(round.session.prompts().len(), 1);
}

#[tokio::test]
async fn a_push_awaiting_its_answer_stops_no_look_and_settles_before_its_round_does() {
  let events = Arc::new(Events::new());
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), Some(events.clone())).await;
  let held = Arc::new(tokio::sync::Notify::new());

  *round.standing.agency.saying.lock().unwrap() = Some(Said::Delivered);
  *round.standing.agency.held_pushes.lock().unwrap() = Some(held.clone());
  round.hear(1, FIRST).await;
  until("the first send", || round.session.working()).await;
  until("the run named and its log read", || !told(&events, "run-progress").is_empty()).await;
  round.hear(2, LATER).await;
  until("the push under way", || round.pushes().len() == 1).await;

  thought(&round, 1, "the program is at work");
  until("the log read while the push is unanswered", || {
    !told(&events, "message-changed").is_empty()
  })
  .await;

  round.session.let_go();
  until("the send's end", || !round.session.working()).await;
  // The end is read while the push is still unanswered.
  tokio::time::sleep(Duration::from_millis(50)).await;
  held.notify_one();
  until("the round's end", || round.runner.idle()).await;

  assert_eq!(round.session.prompts().len(), 1, "the words the send took open no second round");
  assert_eq!(round.pushes().len(), 1);
}

async fn pushed_into(answer: &str) -> (Round, Arc<Events>, Value) {
  let events = Arc::new(Events::new());
  let round = Round::stood(timings(), StandInSession::new(SESSION, answer), Some(events.clone())).await;

  *round.standing.agency.saying.lock().unwrap() = Some(Said::Delivered);
  round.hear(1, FIRST).await;
  until("the first send", || round.session.working()).await;
  round.hear(2, LATER).await;
  until("the words said meanwhile pushed into the send", || {
    events.picture()["rounds"][0]["messageId"] == 2
  })
  .await;

  let during = events.picture();

  round.session.let_go();
  until("the rounds' end", || round.runner.idle() && !round.session.working()).await;
  // The conversation stands idle a moment before its round's send leaves the picture.
  until("the send's end in the picture", || events.picture()["rounds"] == json!([])).await;

  (round, events, during)
}

#[tokio::test]
async fn words_pushed_into_the_working_send_leave_the_queue_and_move_the_send_on_to_them() {
  let (round, events, during) = pushed_into(ANSWER).await;

  assert_eq!(round.pushes().len(), 1, "the words said meanwhile went into the working send");
  assert_eq!(during["queued"], json!([]), "the send read the pushed message: {during}");
  assert_eq!(during["rounds"][0]["messageIds"], json!([1, 2]), "{during}");

  let after = events.picture();

  assert_eq!((after["rounds"].clone(), after["queued"].clone()), (json!([]), json!([])), "{after}");
  assert!(
    round.sent().is_empty(),
    "the round's own text goes out as no message, and the pushed words open no round: {:?}",
    round.sent()
  );
}

// Words of another room on the same lane go into the working send's push with their own room tag, open no round of
// their own, and leave the working room's own push working.
#[tokio::test]
async fn another_rooms_waiting_words_go_into_the_working_sends_push_beside_its_own() {
  const OTHER: i64 = OWNER + 1;
  const ELSEWHERE: &str = "words of the other room";

  let events = Arc::new(Events::new());
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), Some(events.clone())).await;

  *round.standing.agency.saying.lock().unwrap() = Some(Said::Delivered);
  round.hear(1, FIRST).await;
  until("the first send", || round.session.working()).await;

  round.enqueue_in(OTHER, 3, ELSEWHERE).await;
  until("the other room's words pushed into the working send", || {
    round.pushes().iter().any(|(_, words)| words.contains(ELSEWHERE))
      && events.picture()["queued"] == json!([])
  })
  .await;

  let pushes = round.pushes();

  assert_eq!(pushes.len(), 1, "the other room's words made one push: {pushes:?}");
  assert!(
    pushes[0].1.contains(&format!("[chat:{OTHER}]")),
    "the pushed line keeps the other room's tag: {}",
    pushes[0].1
  );

  round.hear(2, LATER).await;
  until("the working room's own words pushed into the working send", || {
    round.pushes().iter().any(|(_, words)| words.contains(LATER)) && events.picture()["queued"] == json!([])
  })
  .await;

  let pushes = round.pushes();

  assert_eq!(pushes.len(), 2, "the working room's own push still works: {pushes:?}");
  assert!(
    pushes[1].1.contains(&format!("[chat:{OWNER}]")),
    "the working room's line keeps its room's tag: {}",
    pushes[1].1
  );

  round.session.let_go();
  until("the rounds' end", || round.runner.idle() && !round.session.working()).await;

  let prompts = round.session.prompts();

  assert_eq!(prompts.len(), 1, "the other room's words opened no second send: {prompts:#?}");
}

#[tokio::test]
async fn delivered_words_of_another_room_advance_its_read_mark_and_open_no_round() {
  const OTHER: i64 = OWNER + 1;
  const ELSEWHERE: &str = "words of the other room";

  let events = Arc::new(Events::new());
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), Some(events.clone())).await;

  *round.standing.agency.saying.lock().unwrap() = Some(Said::Delivered);
  round.hear(1, FIRST).await;
  until("the first send", || round.session.working()).await;
  round.enqueue_in(OTHER, 3, ELSEWHERE).await;
  until("the other room's words pushed into the working send", || {
    round.pushes().iter().any(|(_, words)| words.contains(ELSEWHERE))
      && events.picture()["queued"] == json!([])
  })
  .await;
  round.session.let_go();
  until("the rounds' end", || round.runner.idle() && !round.session.working()).await;

  assert_eq!(
    read_mark_in(&round, OTHER).await,
    ["3".to_owned()],
    "the delivered words advance the other room's read mark"
  );
  let prompts = round.session.prompts();

  assert_eq!(prompts.len(), 1, "the other room opened no round of its own: {prompts:#?}");
}

// The room's messages the record's own read mark stands on (docs/messages.md, 「Read counts」).
async fn marked_read(round: &Round, chat_id: i64) -> Vec<String> {
  round
    ._scratch
    .texts(&format!(
      r#"SELECT "message_id"::text FROM "message_read_counts" WHERE "chat_id" = {chat_id} AND "provider" = '{}' ORDER BY "message_id""#,
      Road::Record.key()
    ))
    .await
}

// The events of one type the stream was told, in order.
fn told(events: &Events, kind: &str) -> Vec<Value> {
  events.held().into_iter().filter(|event| event["type"] == kind).collect()
}

// The room and message each `message-changed` event names, in the order the stream told them.
fn changed_marks(events: &Events) -> Vec<(i64, i64)> {
  told(events, "message-changed")
    .iter()
    .map(|event| (event["chatId"].as_i64().unwrap(), event["messageId"].as_i64().unwrap()))
    .collect()
}

// A thinking block written into the working round's run log, as the agency files it.
fn thought(round: &Round, id: i64, text: &str) {
  let line = json!({ "id": id, "kind": "thinking", "text": text });

  round.session.logged.lock().unwrap().push(line.as_object().unwrap().clone());
}

#[tokio::test]
async fn a_message_pushed_into_the_working_send_stands_read_where_the_agency_says_it_went_in() {
  let events = Arc::new(Events::new());
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), Some(events.clone())).await;

  *round.standing.agency.saying.lock().unwrap() = Some(Said::Delivered);
  round.hear(1, FIRST).await;
  until("the first send", || round.session.working()).await;
  round.hear(2, LATER).await;
  until("the words said meanwhile marked read", || !told(&events, "message-changed").is_empty()).await;

  assert!(round.session.working(), "the mark came while the send still works");
  assert_eq!(marked_read(&round, OWNER).await, ["2"], "only the pushed message stands read so far");
  assert_eq!(changed_marks(&events), [(OWNER, 2)], "the room is told of the mark on the stream");

  round.session.let_go();
  until("the rounds' end", || round.runner.idle() && !round.session.working()).await;
}

#[tokio::test]
async fn words_a_refused_push_returned_stay_unread_while_that_round_works() {
  let events = Arc::new(Events::new());
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), Some(events.clone())).await;

  *round.standing.agency.saying.lock().unwrap() = Some(Said::Refused);
  round.hear(1, FIRST).await;
  until("the first send", || round.session.working()).await;
  round.hear(2, LATER).await;
  // Refused words are offered again at once, so more than one push may already stand.
  until("the words said meanwhile refused", || !round.pushes().is_empty()).await;
  // The refused words are back in the room, waiting their next round.
  until("the refused words waiting in the room", || {
    round.runner.of(AGENT).buffered(OWNER) == [2]
  })
  .await;

  assert!(round.session.working(), "the round whose push was refused still works");
  assert!(marked_read(&round, OWNER).await.is_empty(), "words that did not go in mark nothing");
  assert!(told(&events, "message-changed").is_empty(), "and the room hears of no mark");

  round.session.let_go();
  until("the rounds' end", || round.runner.idle() && !round.session.working()).await;
}

#[tokio::test]
async fn a_pushed_message_of_a_group_room_keeps_no_mark() {
  const OTHER: i64 = OWNER + 1;
  const ELSEWHERE: &str = "words of the other room";

  let events = Arc::new(Events::new());
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), Some(events.clone())).await;

  *round.standing.agency.saying.lock().unwrap() = Some(Said::Delivered);
  round.hear(1, FIRST).await;
  until("the first send", || round.session.working()).await;
  round.enqueue_in(OTHER, 3, ELSEWHERE).await;
  until("the other room's words pushed into the working send", || {
    round.pushes().iter().any(|(_, words)| words.contains(ELSEWHERE))
      && events.picture()["queued"] == json!([])
  })
  .await;
  round.session.let_go();
  until("the rounds' end", || round.runner.idle() && !round.session.working()).await;

  assert_eq!(
    marked_read(&round, OTHER).await,
    Vec::<String>::new(),
    "a room that is not one person and one supervisor keeps no mark of its own"
  );
  assert_eq!(marked_read(&round, OWNER).await, ["1"], "the working room's own message stands read");
}

#[tokio::test]
async fn a_room_of_one_person_and_one_supervisor_keeps_and_counts_the_mark_and_a_second_person_ends_it() {
  const ALONE: i64 = OWNER + 1;
  const CROWDED: i64 = OWNER + 2;

  let events = Arc::new(Events::new());
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), Some(events.clone())).await;

  for (room, accounts) in [(ALONE, vec![1_i64]), (CROWDED, vec![1, 2])] {
    round
      ._scratch
      .run(
        r#"INSERT INTO "provider_rooms" ("provider", "room_id", "chat_id", "title") VALUES ($1, $2, $3, 'own')"#,
        vec![Road::Record.key().into(), room.to_string().into(), room.into()],
      )
      .await;
    round
      ._scratch
      .run(
        r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2)"#,
        vec![room.into(), AGENT.into()],
      )
      .await;

    for account in accounts {
      round
        ._scratch
        .run(
          r#"INSERT INTO "room_accounts" ("chat_id", "account", "added_by", "added_at") VALUES ($1, $2, $2, 1)"#,
          vec![room.into(), account.into()],
        )
        .await;
    }

    round._scratch.message(room, 3, OWNER).await;
  }

  *round.standing.agency.saying.lock().unwrap() = Some(Said::Delivered);
  round.hear(1, FIRST).await;
  until("the first send", || round.session.working()).await;
  round.enqueue_in(ALONE, 3, "words of the one").await;
  round.enqueue_in(CROWDED, 3, "words of the crowd").await;
  until("both rooms' words pushed into the working send", || {
    round.pushes().iter().any(|(_, words)| words.contains("words of the one"))
      && round.pushes().iter().any(|(_, words)| words.contains("words of the crowd"))
      && events.picture()["queued"] == json!([])
  })
  .await;
  round.session.let_go();
  until("the rounds' end", || round.runner.idle() && !round.session.working()).await;

  let listed = asked(&round, "/rooms").await;

  for (room, alone, read) in [(ALONE, true, json!(1)), (CROWDED, false, Value::Null)] {
    let one = asked(&round, &format!("/rooms/{room}")).await;
    let in_list = listed["items"].as_array().unwrap().iter().find(|item| item["id"] == room).unwrap();
    let page = asked(&round, &format!("/rooms/{room}/messages")).await;
    let message = page["items"].as_array().unwrap().iter().find(|item| item["id"] == 3).unwrap();

    assert_eq!(one["personAndSupervisor"], json!(alone), "{one}");
    assert_eq!(in_list["personAndSupervisor"], json!(alone), "{in_list}");
    assert_eq!(message["readCount"], read, "{message}");
    assert_eq!(marked_read(&round, room).await.len(), usize::from(alone));
  }
}

// What a `GET` of the receiver's API answers.
async fn asked(round: &Round, path: &str) -> Value {
  let request = Request::get(path)
    .header("authorization", format!("Bearer {TOKEN}"))
    .body(Body::empty())
    .unwrap();
  let answer = routes(round.standing.receiver.clone(), TOKEN).oneshot(request).await.unwrap();

  assert_eq!(answer.status(), axum::http::StatusCode::OK, "{path}");
  serde_json::from_slice(&to_bytes(answer.into_body(), usize::MAX).await.unwrap()).unwrap()
}

#[tokio::test]
async fn a_round_marks_what_it_handed_only_where_the_program_is_seen_at_work() {
  let events = Arc::new(Events::new());
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), Some(events.clone())).await;

  round.hear(1, FIRST).await;
  until("the first send", || round.session.working()).await;
  until("the run named and its empty log read", || !told(&events, "run-progress").is_empty()).await;

  assert!(
    marked_read(&round, OWNER).await.is_empty(),
    "a named run whose log says nothing has shown no program at work"
  );

  thought(&round, 1, "the program is at work");
  until("the handed message marked read", || !told(&events, "message-changed").is_empty()).await;

  assert!(round.session.working(), "the mark came while the send still works");
  assert_eq!(marked_read(&round, OWNER).await, ["1"]);
  assert_eq!(changed_marks(&events), [(OWNER, 1)]);

  round.session.let_go();
  until("the rounds' end", || round.runner.idle() && !round.session.working()).await;
}

#[tokio::test]
async fn a_read_mark_stands_through_a_round_that_failed_after_the_program_showed() {
  let events = Arc::new(Events::new());
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), Some(events.clone())).await;

  round.session.end_as(Some(json!({ "outcome": "failed", "reason": "the program died" })));
  round.hear(1, FIRST).await;
  until("the first send", || round.session.working()).await;
  until("the run named and its log read", || !told(&events, "run-progress").is_empty()).await;

  thought(&round, 1, "the program was at work");
  until("the handed message marked read", || !told(&events, "message-changed").is_empty()).await;

  round.session.let_go();
  until("the failed round's end", || {
    !round.runner.of(AGENT).is_active(OWNER) && round.runner.idle()
  })
  .await;

  assert_eq!(marked_read(&round, OWNER).await, ["1"], "the message was delivered, and stays read");
  assert!(
    read_mark(&round).await.is_empty(),
    "the room's read marker stands back with the failed round"
  );
}

#[tokio::test]
async fn a_round_that_failed_before_the_program_showed_marks_nothing_till_the_next_round_delivers() {
  let events = Arc::new(Events::new());
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), Some(events.clone())).await;

  round.session.end_as(Some(json!({ "outcome": "failed", "reason": "the program died" })));
  round.hear(1, FIRST).await;
  until("the first send", || round.session.working()).await;
  until("the run named and its empty log read", || !told(&events, "run-progress").is_empty()).await;
  round.session.let_go();
  until("the failed round's end", || {
    !round.runner.of(AGENT).is_active(OWNER) && round.runner.idle()
  })
  .await;

  assert!(marked_read(&round, OWNER).await.is_empty(), "a round unseen failing marks nothing");

  // The word waits, and the next round that carries it delivers it: then it stands read.
  round.session.end_as(None);
  round
    .runner
    .of(AGENT)
    .instruct(OWNER, "a line of the system's".to_owned(), None, None, vec![])
    .await;
  until("the next round's end", || round.runner.idle() && !round.session.working()).await;

  assert_eq!(marked_read(&round, OWNER).await, ["1"]);
}

#[tokio::test]
async fn a_message_carried_into_the_prompt_as_past_conversation_stands_read_too() {
  let events = Arc::new(Events::new());
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), Some(events.clone())).await;

  // A word the room holds that no round ever handed the session: the opening round carries it into its prompt as
  // past conversation, and the record marks that read too once the program is seen at work.
  round._scratch.message(OWNER, 0, 55).await;
  round.hear(1, FIRST).await;
  until("the first send", || round.session.working()).await;
  until("the run named and its log read", || !told(&events, "run-progress").is_empty()).await;

  thought(&round, 1, "the program is at work");
  until("both handed messages marked read", || told(&events, "message-changed").len() == 2).await;

  assert_eq!(
    marked_read(&round, OWNER).await,
    ["0", "1"],
    "the carried-in word stands read beside the batch"
  );

  round.session.let_go();
  until("the rounds' end", || round.runner.idle() && !round.session.working()).await;
}

#[tokio::test]
async fn a_failed_working_send_returns_another_rooms_words_unread_to_their_room() {
  const OTHER: i64 = OWNER + 1;
  const ELSEWHERE: &str = "words of the other room";

  let session = StandInSession::new(SESSION, ANSWER).failing(FIRST).holding_sends(&[1, 2]);
  let events = Arc::new(Events::new());
  let round = Round::stood(timings(), session, Some(events.clone())).await;

  *round.standing.agency.saying.lock().unwrap() = Some(Said::Delivered);
  round.hear(1, FIRST).await;
  until("the first send", || round.session.working()).await;
  round.enqueue_in(OTHER, 3, ELSEWHERE).await;
  until("the other room's words pushed into the working send", || {
    round.pushes().iter().any(|(_, words)| words.contains(ELSEWHERE))
      && events.picture()["queued"] == json!([])
  })
  .await;

  // The working send fails; the other room's words go back to it unread and open its own next round.
  round.session.let_go();
  until("the other room's round", || {
    round.session.prompts().len() >= 2 && round.session.working()
  })
  .await;

  assert_eq!(
    read_mark_in(&round, OTHER).await,
    Vec::<String>::new(),
    "the failed send read nothing of the other room"
  );
  let prompts = round.session.prompts();

  assert!(prompts[1].contains(&format!("[chat:{OTHER}]")), "{}", prompts[1]);
  assert!(
    prompts[1].contains(ELSEWHERE),
    "the other room's words wait for its own round: {}",
    prompts[1]
  );

  round.session.let_go();
  until("the rounds' end", || round.runner.idle() && !round.session.working()).await;

  assert_eq!(
    read_mark_in(&round, OTHER).await,
    ["3".to_owned()],
    "the other room's own round read its words"
  );
}

#[tokio::test]
async fn a_cross_room_push_clears_the_other_rooms_queue_and_keeps_its_ids_off_the_working_send() {
  const OTHER: i64 = OWNER + 1;
  const ELSEWHERE: &str = "words of the other room";

  let events = Arc::new(Events::new());
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), Some(events.clone())).await;

  *round.standing.agency.saying.lock().unwrap() = Some(Said::Delivered);
  round.hear(1, FIRST).await;
  until("the first send", || round.session.working()).await;
  round.enqueue_in(OTHER, 3, ELSEWHERE).await;
  until("the cross-room push taken", || {
    !round.pushes().is_empty()
      && events.picture()["queued"] == json!([])
      && !events.picture()["rounds"].as_array().unwrap().is_empty()
  })
  .await;

  let during = events.picture();

  assert_eq!(during["queued"], json!([]), "the other room's queued mark cleared: {during}");
  assert_eq!(during["rounds"][0]["chatId"], json!(OWNER), "{during}");
  assert_eq!(
    during["rounds"][0]["messageIds"],
    json!([1]),
    "the other room's ids stay off the working send: {during}"
  );

  round.session.let_go();
  until("the rounds' end", || round.runner.idle() && !round.session.working()).await;
  until("the send's end in the picture", || events.picture()["rounds"] == json!([])).await;
}

#[tokio::test]
async fn the_owners_words_go_into_a_working_round_a_quiet_instruction_opened() {
  let events = Arc::new(Events::new());
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), Some(events.clone())).await;

  *round.standing.agency.saying.lock().unwrap() = Some(Said::Delivered);
  round
    .runner
    .of(AGENT)
    .instruct(OWNER, "A job of the room ended.".to_owned(), None, None, vec![])
    .await;
  until("the instruction's send", || round.session.working()).await;
  round.hear(2, LATER).await;
  until("the owner's words pushed into the working send", || {
    events.picture()["rounds"][0]["messageId"] == 2
  })
  .await;

  let during = events.picture();

  assert_eq!(round.pushes().len(), 1, "the owner's words went into the working send");
  assert!(round.pushes()[0].1.contains(LATER), "{:?}", round.pushes());
  assert_eq!(during["queued"], json!([]), "the send read the pushed message: {during}");

  round.session.let_go();
  until("the round's end", || round.runner.idle() && !round.session.working()).await;

  let prompts = round.session.prompts();

  assert_eq!(prompts.len(), 1, "the words joined the working round and opened no other: {prompts:#?}");
}

async fn read_mark_in(round: &Round, chat_id: i64) -> Vec<String> {
  round
    ._scratch
    .texts(&format!(
      r#"SELECT "last_read_message_id"::text FROM "chat_reads" WHERE "chat_id" = {chat_id}"#
    ))
    .await
}

async fn read_mark(round: &Round) -> Vec<String> {
  read_mark_in(round, OWNER).await
}

#[tokio::test]
async fn the_words_of_a_round_that_failed_wait_unread_and_are_the_next_rounds_new_messages() {
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), None).await;

  // The program dies under the round the words open, so the round fails.
  round.session.end_as(Some(json!({ "outcome": "failed", "reason": "the program died" })));
  round.hear(1, FIRST).await;
  until("the round's send", || round.session.working()).await;
  round.session.let_go();
  until("the failed round's end", || {
    !round.runner.of(AGENT).is_active(OWNER) && round.runner.idle()
  })
  .await;

  assert!(round.sent().is_empty(), "nothing was answered");
  assert_ne!(read_mark(&round).await, ["1".to_owned()], "the words the round took stay unread");

  // Whatever opens the room's next round, the words are its new messages.
  round.session.end_as(None);
  round
    .runner
    .of(AGENT)
    .instruct(OWNER, "a line of the system's".to_owned(), None, None, vec![])
    .await;
  until("the next round's end", || round.runner.idle() && !round.session.working()).await;

  let sends = round.session.sends.lock().unwrap().clone();
  let next = &sends.last().unwrap().prompt;

  assert!(sends.len() > 1, "the next round carried a send of its own");
  assert!(next.contains("[message:1]"), "the send stands under the message: {next}");
  assert!(next.contains(FIRST), "{next}");
  assert_eq!(read_mark(&round).await, ["1".to_owned()], "the round that answered them read them");
}

// The standing the room of 12-11 fell into: the failure order reaches its own limit in the round a second word
// came into, the order is let go with it, and the word stands unread with no row to open its round. The lane
// opens that round itself once its wait has passed, and the word is answered.
#[tokio::test]
async fn the_lane_opens_the_next_round_itself_when_no_row_would_open_the_waiting_words() {
  let session = StandInSession::new(SESSION, ANSWER).holding_sends(&[4, 5]);
  let round = Round::stood_reopening(
    timings(),
    session,
    None,
    StandInChat::new("road-a").owners(OWNER),
    registration(AGENT, "Agent A", vec![ADDRESS], None),
    Some(Duration::from_millis(200)),
    false,
  )
  .await;

  // Every round fails the way a round on a broken road fails, until the test lets the session answer.
  round.session.end_as(Some(json!({ "outcome": "failed", "reason": "the program died" })));

  let rooms: Arc<dyn Rooms> = Arc::new(round.runner.clone());
  let pass = Pass::new(round.standing.receiver.clone(), rooms);

  round.standing.receiver.hold_pass(pass.clone());
  pass.keep();

  // The word's round fails, and the failure order the break raises opens two more, which fail the same way:
  // the first word goes read with the second of them, and the order is let go with the third.
  round.hear(1, FIRST).await;
  until("the order's last send", || {
    round.session.sends.lock().unwrap().len() >= 4 && round.session.working()
  })
  .await;

  // The second word comes in while the order's last round works, and waits in the room.
  round.hear(2, LATER).await;
  until("the word said meanwhile waiting", || round.runner.of(AGENT).buffered(OWNER) == [2]).await;
  round.session.let_go();
  until("the order's last round", || round.runner.idle() && !round.session.working()).await;

  assert_eq!(read_mark(&round).await, ["1".to_owned()], "the first word went read with its limit");
  assert!(round.sent().is_empty(), "nothing was answered yet");

  // The order stands let go, so no row would open the waiting word's round: the lane opens it itself, and the
  // word is answered.
  round.session.end_as(None);
  until("the lane's own send", || {
    round.session.sends.lock().unwrap().len() >= 5 && round.session.working()
  })
  .await;
  round.say(ANSWER).await;
  round.session.let_go();
  until("the lane's own round", || {
    round.runner.idle() && !round.session.working() && !round.sent().is_empty()
  })
  .await;

  let sends = round.session.sends.lock().unwrap().clone();

  assert_eq!(sends.len(), 5, "the lane opened the room's fifth round");
  assert!(
    sends[4].prompt.contains("[message:2]"),
    "the lane's round stands under the waiting word: {}",
    sends[4].prompt
  );
  assert!(sends[4].prompt.contains(LATER), "{}", sends[4].prompt);
  assert_eq!(read_mark(&round).await, ["2".to_owned()], "the round that answered the word read it");
}

// Words that came in while the round that reached the failure limit worked never stood in a round of their own:
// they wait for the room's next round at a count below the limit, and the order's next round answers them.
#[tokio::test]
async fn words_said_while_the_limiting_round_works_wait_for_the_next_round_and_are_answered() {
  let session = StandInSession::new(SESSION, ANSWER).holding_sends(&[3, 4]);
  let round = Round::stood_reopening(
    timings(),
    session,
    None,
    StandInChat::new("road-a").owners(OWNER),
    registration(AGENT, "Agent A", vec![ADDRESS], None),
    Some(Duration::from_millis(200)),
    false,
  )
  .await;

  round.session.end_as(Some(json!({ "outcome": "failed", "reason": "the program died" })));

  let rooms: Arc<dyn Rooms> = Arc::new(round.runner.clone());
  let pass = Pass::new(round.standing.receiver.clone(), rooms);

  round.standing.receiver.hold_pass(pass.clone());
  pass.keep();

  // The word's round and the order's first fail alike; the order's second reaches the word's limit while a
  // second word comes in.
  round.hear(1, FIRST).await;
  until("the limiting round's send", || {
    round.session.sends.lock().unwrap().len() >= 3 && round.session.working()
  })
  .await;
  round.hear(2, LATER).await;
  until("the word said meanwhile waiting", || round.runner.of(AGENT).buffered(OWNER) == [2]).await;
  round.session.let_go();
  // The order's next round is caught as its send is carried, before it ends: the first word has gone read with
  // its limit, and the second waits below the limit for this round to take it.
  until("the order's next send", || round.session.sends.lock().unwrap().len() >= 4).await;

  assert_eq!(read_mark(&round).await, ["1".to_owned()], "the first word went read with its limit");

  // The second word never stood in a round: it waits below the limit, and the order's next round — still
  // standing, so the lane opens nothing of its own — carries it and answers it.
  round.session.end_as(None);
  until("the order's next send working", || round.session.working()).await;
  round.say(ANSWER).await;
  round.session.let_go();
  until("the order's next round", || {
    round.runner.idle() && !round.session.working() && !round.sent().is_empty()
  })
  .await;

  let sends = round.session.sends.lock().unwrap().clone();

  assert_eq!(sends.len(), 4, "the order's round answered, and the lane opened none of its own");
  assert!(
    sends[3].prompt.contains("[message:2]"),
    "the order's round stands under the waiting word: {}",
    sends[3].prompt
  );
  assert!(sends[3].prompt.contains(LATER), "{}", sends[3].prompt);
  assert_eq!(read_mark(&round).await, ["2".to_owned()], "the round that answered the word read it");
}

// The lane's own round and a row written meanwhile open the waiting words' round once, not twice: the words
// ride the row's round, and the lane finds nothing left to open.
#[tokio::test]
async fn the_lane_and_a_row_written_meanwhile_open_the_waiting_words_round_once() {
  let session = StandInSession::new(SESSION, ANSWER).holding_sends(&[4, 5]);
  let round = Round::stood_reopening(
    timings(),
    session,
    None,
    StandInChat::new("road-a").owners(OWNER),
    registration(AGENT, "Agent A", vec![ADDRESS], None),
    Some(Duration::from_millis(300)),
    false,
  )
  .await;

  round.session.end_as(Some(json!({ "outcome": "failed", "reason": "the program died" })));

  let rooms: Arc<dyn Rooms> = Arc::new(round.runner.clone());
  let pass = Pass::new(round.standing.receiver.clone(), rooms);

  round.standing.receiver.hold_pass(pass.clone());
  pass.keep();

  round.hear(1, FIRST).await;
  until("the order's last send", || {
    round.session.sends.lock().unwrap().len() >= 4 && round.session.working()
  })
  .await;
  round.hear(2, LATER).await;
  until("the word said meanwhile waiting", || round.runner.of(AGENT).buffered(OWNER) == [2]).await;
  round.session.let_go();
  until("the order's last round", || round.runner.idle() && !round.session.working()).await;

  // The order is let go and the lane's wait stands; a row written now opens the words' round, and the lane
  // finds the words gone when its wait is up.
  queue(round._scratch.db(), AGENT, OWNER, "a line of the system's", &Queued::default())
    .await
    .unwrap();
  round.session.end_as(None);
  until("the row's send", || {
    round.session.sends.lock().unwrap().len() >= 5 && round.session.working()
  })
  .await;
  round.say(ANSWER).await;
  round.session.let_go();
  until("the row's round", || {
    round.runner.idle() && !round.session.working() && !round.sent().is_empty()
  })
  .await;

  tokio::time::sleep(Duration::from_millis(400)).await;

  let sends = round.session.sends.lock().unwrap().clone();

  assert_eq!(sends.len(), 5, "the row's round answered, and the lane opened no second one");
  assert_eq!(
    sends.iter().filter(|send| send.prompt.contains(LATER)).count(),
    1,
    "the waiting words ride one round alone"
  );
  assert_eq!(read_mark(&round).await, ["2".to_owned()], "the round that answered the word read it");
}

#[tokio::test]
async fn a_said_line_whose_send_was_cut_goes_out_on_a_later_try() {
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), None).await;

  round.chat.failing_sends(usize::try_from(CHAT_ROUND.send.tries - 1).unwrap());
  round.hear(1, FIRST).await;
  until("the round's send", || round.session.working()).await;
  let answer = round.say(ANSWER).await;

  assert!(answer.get("refusal").is_none(), "{answer}");
  round.session.let_go();
  until("the round's end", || round.runner.idle() && !round.session.working()).await;

  assert_eq!(round.sent().len(), 1, "the last try put the line in, once");
  assert_eq!(read_mark(&round).await, ["1".to_owned()], "the round that said it read its words");
}

#[tokio::test]
async fn a_said_line_no_send_put_in_is_refused_and_the_round_ends_having_read_its_words() {
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), None).await;

  round.chat.failing_sends(usize::try_from(CHAT_ROUND.send.tries).unwrap());
  round.hear(1, FIRST).await;
  until("the round's send", || round.session.working()).await;
  let answer = round.say(ANSWER).await;

  assert!(answer["refusal"].as_str().unwrap().contains("was not sent"), "{answer}");
  round.session.let_go();
  until("the round's end", || round.runner.idle() && !round.session.working()).await;

  assert!(round.sent().is_empty(), "no try put the line in");
  assert_eq!(
    read_mark(&round).await,
    ["1".to_owned()],
    "the round read the words it opened on whatever its say came to"
  );
}

#[tokio::test]
async fn a_said_line_the_agents_own_account_is_refused_stays_unsent_and_its_refusal_says_why() {
  // The agent holds an account of its own on the service, not the service's own, and is owned by a person
  // besides: the service turns the account down, and the line goes in no person's account instead.
  let mut agent = owned_by(registration(AGENT, "Agent A", vec![ADDRESS], None), OWNERS_ACCOUNT);

  agent.row.insert(
    "accounts".to_owned(),
    json!([{ "service": "road-a", "number": "555", "secret": "an-account" }]),
  );
  let chat = StandInChat::new("road-a").owners(OWNER).speaking_for(&[]);
  let round = Round::stood_on(timings(), StandInSession::new(SESSION, ANSWER), None, chat, agent).await;

  round.hear(1, FIRST).await;
  until("the round's send", || round.session.working()).await;
  let answer = round.say(ANSWER).await;

  assert!(answer["refusal"].as_str().unwrap().contains("own account was turned down"), "{answer}");
  round.session.let_go();
  until("the round's end", || round.runner.idle() && !round.session.working()).await;

  assert!(round.sent().is_empty(), "nothing went in another account: {:?}", round.sent());
}

#[tokio::test]
async fn a_said_line_that_may_have_reached_the_room_is_not_sent_again() {
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), None).await;

  round.chat.cutting_sends(1);
  round.hear(1, FIRST).await;
  until("the round's send", || round.session.working()).await;
  let answer = round.say(ANSWER).await;

  assert!(answer["refusal"].as_str().unwrap().contains("may have reached"), "{answer}");
  round.session.let_go();
  until("the round's end", || round.runner.idle() && !round.session.working()).await;

  assert_eq!(
    round.chat.sends_offered.load(Ordering::SeqCst),
    1,
    "the send is offered once, never again"
  );
  assert_eq!(
    read_mark(&round).await,
    ["1".to_owned()],
    "the round read its words whatever the say came to"
  );
}

#[tokio::test]
async fn a_said_line_the_road_carried_with_no_number_counts_as_sent_and_is_kept() {
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), None).await;

  *round.chat.answer.lock().unwrap() = Some(bmo_chat_client::ChatSent {
    message_id: None,
    missed: vec![],
  });
  round.hear(1, FIRST).await;
  until("the round's send", || round.session.working()).await;
  let answer = round.say(ANSWER).await;

  assert!(answer.get("refusal").is_none(), "{answer}");
  round.session.let_go();
  until("the round's end", || round.runner.idle() && !round.session.working()).await;

  assert_eq!(round.sent().len(), 1, "the line went out once");
  assert_eq!(read_mark(&round).await, ["1".to_owned()], "the round that said it read its words");
  assert_eq!(
    round
      ._scratch
      .texts(&format!(
        r#"SELECT "text" FROM "messages" WHERE "chat_id" = {OWNER} AND "message_id" < 0 AND "agent_name" IS NOT NULL"#
      ))
      .await,
    [ANSWER.to_owned()],
    "the room keeps the line under its own number"
  );
}

#[tokio::test]
async fn a_send_names_its_round_and_the_line_it_said_is_attached_to_the_rounds_newest_run() {
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), None).await;

  round.hear(1, FIRST).await;
  until("the first send", || round.session.working()).await;
  let answer = round.say(ANSWER).await;

  assert!(answer.get("refusal").is_none(), "{answer}");
  round.session.let_go();
  until("the round's end", || round.runner.idle() && !round.session.working()).await;
  let sends = round.session.sends.lock().unwrap().clone();
  let named = sends[0].round.clone().expect("the send names its round");
  let kept = round
    ._scratch
    .texts(&format!(
      r#"SELECT "message_id"::text FROM "messages" WHERE "chat_id" = {OWNER} AND "round" = '{named}'"#
    ))
    .await;

  assert_eq!(kept.len(), 1, "the line the round said is kept under the round the send named");
  assert_eq!(*round.standing.agency.rounds_asked.lock().unwrap(), [named]);
  assert_eq!(
    *round.standing.agency.attached.lock().unwrap(),
    [(ROUND_RUN, kept[0].parse::<i64>().unwrap())],
    "the answer, as the room keeps it, is attached to the newest run the round opened",
  );
}

#[tokio::test]
async fn a_send_hands_the_agency_no_base_persona_even_where_the_deployment_keeps_one() {
  const BASE: &str = "the deployment's base persona";

  let scratch = Scratch::new().await;

  crate::integration::common::session::no_stages(scratch.db()).await;
  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(StandInChat::new("road-a").owners(OWNER));
  let persona = data.path().join("prompts").join("persona");

  std::fs::create_dir_all(&persona).unwrap();
  std::fs::write(persona.join("base.md"), BASE).unwrap();

  let standing = woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat.clone()], deployment()));
  let session = Arc::new(StandInSession::new(SESSION, ANSWER));
  let receiver = standing.receiver.clone();
  let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), timings(), AGENT);

  standing.agency.registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None)]);
  standing.agency.carrying_on(session.clone());
  receiver.hold_runner(Arc::new(runner.clone()));
  receiver.message(&said(1, FIRST), &Context::default(), owners_room()).await.unwrap();
  until("the round's end", || {
    !session.prompts().is_empty() && runner.idle() && !session.working()
  })
  .await;

  let body = serde_json::to_value(&session.sends.lock().unwrap()[0]).unwrap();

  assert!(body.get("basePersona").is_none(), "the send's body names no base persona");
  assert!(
    !body.to_string().contains(BASE),
    "the deployment's base persona file goes nowhere in the send"
  );
}

#[tokio::test]
async fn a_rounds_judgements_are_attached_from_its_start_under_the_line_it_said() {
  let before = bmo_receiver::now_ms();
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), None).await;

  round.hear(1, FIRST).await;
  until("the first send", || round.session.working()).await;
  let answer = round.say(ANSWER).await;

  assert!(answer.get("refusal").is_none(), "{answer}");
  round.session.let_go();
  until("the round's end", || round.runner.idle() && !round.session.working()).await;
  let attached = round.standing.gate.attached.lock().unwrap().clone();
  let kept: Vec<i64> = round
    ._scratch
    .texts(r#"SELECT "message_id"::text FROM "messages" WHERE "chat_id" = 42 AND "agent_name" IS NOT NULL"#)
    .await
    .iter()
    .map(|number| number.parse().unwrap())
    .collect();

  assert_eq!(
    kept,
    [900],
    "the record keeps the answer the road carried under the number the road gave it"
  );
  assert_eq!(
    attached.len(),
    1,
    "the round's judgements are attached once its answer went out: {attached:?}"
  );

  let (room, message, since) = attached[0];

  assert_eq!((room, message), (OWNER, kept[0]), "they stand under the answer as the room keeps it");
  // Epoch milliseconds near the round's start: the wall clock a virtual machine keeps is stepped back and forth as
  // its host sets it, so the moment is held to a span around the round rather than ordered against it.
  let around = 60_000;

  assert!(
    since >= before - around && since <= bmo_receiver::now_ms() + around,
    "they are the ones written since the round began, in epoch milliseconds: {since}"
  );

  let sent = round.standing.heard.events("judgement");

  assert!(
    sent
      .iter()
      .any(|event| event["stage"] == "send" && event["verdict"] == "SENT" && event["messageId"] == kept[0]),
    "the send's own verdict is heard on the stream under the answer: {sent:?}"
  );
}

#[tokio::test]
async fn the_answerer_is_told_writing_while_its_answer_is_on_its_way() {
  let round = Round::said_meanwhile().await;
  let typing = round.standing.heard.events("typing");
  let ons: Vec<bool> = typing.iter().map(|event| event["on"] == true).collect();

  assert!(!ons.is_empty() && ons.len().is_multiple_of(2), "{typing:?}");
  assert!(
    ons.chunks(2).all(|pair| pair == [true, false]),
    "each answer on while its send runs, then off as the send ends: {ons:?}"
  );
  assert!(
    typing.iter().all(|event| event["who"] == json!({ "kind": "answerer" })
      && event["speaker"]["name"] == AGENT
      && event["lastsMs"].is_null()),
    "the answerer's mark, under the speaker its sends are told under, standing until told off: {typing:?}"
  );
}

#[tokio::test]
async fn an_answer_puts_its_typing_out_as_soon_as_the_send_ends_with_the_turn_still_working() {
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), None).await;

  round.hear(1, FIRST).await;
  until("the first turn", || round.session.working()).await;
  let answer = round.say(ANSWER).await;

  assert!(answer.get("refusal").is_none(), "{answer}");
  assert!(round.session.working(), "the turn is still working after its answer went out");
  let typing = round.standing.heard.events("typing");
  let ons: Vec<bool> = typing.iter().map(|event| event["on"] == true).collect();

  assert_eq!(ons, [true, false], "on while the send runs, off once it ends: {typing:?}");
  assert!(
    round.standing.receiver.present().writing_in(OWNER).is_empty(),
    "no typing mark stands once the send ends, though the turn has not ended: {:?}",
    round.standing.receiver.present().writing_in(OWNER)
  );

  round.session.let_go();
  until("the round's end", || round.runner.idle() && !round.session.working()).await;
}

#[tokio::test]
async fn an_answer_opens_the_window_for_the_policy_span_where_the_agents_row_names_none() {
  // No window is cut for the test: the span is the one the agent's row, which names none, leaves to the policy.
  let round = Round::timed(Timings {
    window: None,
    ..timings()
  })
  .await;

  tokio::time::sleep(Duration::from_millis(200)).await;

  assert!(!round.sent().is_empty(), "the round answered");
  assert!(
    round.standing.heard.events("window-closed").is_empty(),
    "no close follows the opening while the span runs"
  );

  let until: i64 = round
    ._scratch
    .texts(&format!(r#"SELECT "open_until"::text FROM "room_windows" WHERE "chat_id" = {OWNER}"#))
    .await
    .first()
    .and_then(|until| until.parse().ok())
    .unwrap_or(0);
  let span = CHAT_ROUND.conversation.window_seconds * 1000;

  assert!(
    until > bmo_receiver::now_ms() + span - 30_000,
    "the window stands open for the policy's span: {until}"
  );
}

#[tokio::test]
async fn a_conversation_closing_its_window_before_the_end_tells_the_window_closed() {
  let round = Round::said_meanwhile().await;

  assert!(round.standing.heard.events("window-closed").is_empty(), "the window still runs");

  round.runner.of(AGENT).close(OWNER).await;

  let closed = round.standing.heard.events("window-closed");

  assert_eq!(closed.len(), 1, "{closed:?}");
  assert_eq!(closed[0]["chatId"], OWNER);
  assert_eq!(closed[0]["agent"], AGENT);
  assert!(closed[0]["closedAt"].as_i64().is_some_and(|at| at <= bmo_receiver::now_ms()));
}

#[tokio::test]
async fn a_replaced_sessions_first_send_carries_the_archived_messages_behind_the_note() {
  const NOTE: &str = "the note the replaced session left";
  const MISSED: &str = "words said around the handover";
  const STATE: &str = "the room's state the old session held";
  const OWN: &str = "words the agent itself said before the handover";

  let scratch = Scratch::new().await;

  crate::integration::common::session::no_stages(scratch.db()).await;
  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(StandInChat::new("road-a").owners(OWNER));

  let standing = woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat.clone()], deployment()));
  let session = Arc::new(
    StandInSession::new(SESSION, ANSWER)
      .at_generation(3)
      .acting(crate::integration::common::session::writing_handoff(NOTE)),
  );
  let receiver = standing.receiver.clone();
  let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), timings(), AGENT);
  let mut agent = registration(AGENT, "Agent A", vec![ADDRESS], None);

  agent.row.insert("sessionScope".to_owned(), serde_json::json!("agent"));
  standing.agency.registering(vec![agent]);
  standing.agency.carrying_on(session.clone());
  receiver.hold_runner(Arc::new(runner.clone()));
  bmo_receiver::chat::cache::force_reset(
    scratch.db(),
    AGENT,
    receiver_codes::SessionReason::DowngradeForced,
  )
  .await
  .unwrap();
  // The standing session has answered in this room before; the send is a handover all the same, and the
  // messages behind the note ride it.
  scratch
    .run(
      r#"INSERT INTO "bmo_session_rooms" ("session_id", "chat_id") VALUES ($1, $2)"#,
      vec![SESSION.into(), OWNER.into()],
    )
    .await;
  // The old session had read this room's state note; the replacement carries it whole again.
  scratch
    .run(
      r#"INSERT INTO "room_situations" ("chat_id", "text", "updated_at") VALUES ($1, $2, 0)"#,
      vec![OWNER.into(), STATE.into()],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
         VALUES ($1, 5, $1, 'tester', 1760000000000, $2, 'road-a')"#,
      vec![OWNER.into(), MISSED.into()],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via",
           "agent_name") VALUES ($1, 4, $1, 'tester', 1759999999000, $2, 'road-a', $3)"#,
      vec![OWNER.into(), OWN.into(), AGENT.into()],
    )
    .await;

  receiver.message(&said(6, FIRST), &Context::default(), owners_room()).await.unwrap();
  until("the round's end", || session.prompts().len() > 1 && runner.idle() && !session.working()).await;

  // The old session was asked for its handoff first; the new one's first send is the round's.
  let prompt = &session.prompts()[1];

  assert!(
    prompt.contains("]: new session, handoff "),
    "the note rides at the head of the new session's first send: {prompt}"
  );
  assert!(!prompt.contains(STATE), "no send carries the room's state note: {prompt}");
  assert!(prompt.contains(MISSED), "what the agent never read reaches the new session: {prompt}");
  assert!(!prompt.contains(OWN), "the agent's own line is not handed back to it: {prompt}");
  assert!(
    prompt.find("]: new session, handoff ") < prompt.find(MISSED),
    "the note stands ahead of the words"
  );

  let lines: Vec<&str> = prompt.lines().collect();
  let at = lines.iter().position(|line| line.contains(MISSED)).expect("the catch-up line");

  assert!(lines[at].starts_with("[chat:") && lines[at].contains("[message:5]"), "{prompt}");
  assert!(lines[at + 1].contains("[message:6]") && lines[at + 1].ends_with(FIRST), "{prompt}");
  assert_eq!(lines.len(), at + 2, "the round's own line closes the send: {prompt}");
}

#[tokio::test]
async fn a_window_opening_again_hands_back_no_line_of_the_agents_own() {
  const OWN: &str = "words the agent itself said while the window was off";
  const ANOTHER: &str = "words another agent said meanwhile";
  const MISSED: &str = "words a person said meanwhile";

  let scratch = Scratch::new().await;
  crate::integration::common::session::no_stages(scratch.db()).await;
  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(StandInChat::new("road-a").owners(OWNER));

  let standing = woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat.clone()], deployment()));
  let session = Arc::new(StandInSession::new(SESSION, ANSWER).at_generation(1));
  let receiver = standing.receiver.clone();
  let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), timings(), AGENT);

  standing.agency.registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None)]);
  standing.agency.carrying_on(session.clone());
  receiver.hold_runner(Arc::new(runner.clone()));

  receiver
    .message(&said(1, "the room's first word"), &Context::default(), owners_room())
    .await
    .unwrap();
  until("the first round's end", || {
    session.prompts().len() == 1 && runner.idle() && !session.working()
  })
  .await;
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via",
           "agent_name")
         VALUES ($1, 2, $1, 'tester', 1760000002000, $2, 'road-a', $5),
                ($1, 3, $1, 'tester', 1760000003000, $3, 'road-a', 'agent-b'),
                ($1, 4, $1, 'tester', 1760000004000, $4, 'road-a', NULL)"#,
      vec![OWNER.into(), OWN.into(), ANOTHER.into(), MISSED.into(), AGENT.into()],
    )
    .await;
  bmo_receiver::receiver::rows::set_last_read(scratch.db(), OWNER, 1).await.unwrap();
  runner.of(AGENT).close(OWNER).await;

  receiver.message(&said(5, FIRST), &Context::default(), owners_room()).await.unwrap();
  until("the round's end", || {
    session.prompts().len() == 2 && runner.idle() && !session.working()
  })
  .await;

  let prompt = &session.prompts()[1];

  assert!(!prompt.contains(OWN), "the agent's own line is not handed back to it: {prompt}");
  assert!(
    prompt.contains(ANOTHER) && prompt.contains(MISSED),
    "others' lines are carried: {prompt}"
  );
}

#[tokio::test]
async fn a_send_carries_the_newest_unread_messages_up_to_the_cap_and_counts_the_rest() {
  let scratch = Scratch::new().await;
  crate::integration::common::session::no_stages(scratch.db()).await;
  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(StandInChat::new("road-a").owners(OWNER));

  let standing = woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat.clone()], deployment()));
  // A session the agency resumed, so the round the next word opens is the room's window opening again on a session
  // that knows the room, not a fresh one reading the room's recent messages.
  let session = Arc::new(StandInSession::new(SESSION, ANSWER).at_generation(1));
  let receiver = standing.receiver.clone();
  let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), timings(), AGENT);
  let cap = CHAT_ROUND.archived_messages as i64;
  let unread = cap + 3;

  standing.agency.registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None)]);
  standing.agency.carrying_on(session.clone());
  receiver.hold_runner(Arc::new(runner.clone()));

  // The session first stands in the room, so the round that reads the unread is no session's opening.
  receiver
    .message(&said(1, "the room's first word"), &Context::default(), owners_room())
    .await
    .unwrap();
  until("the first round's end", || {
    session.prompts().len() == 1 && runner.idle() && !session.working()
  })
  .await;
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
         SELECT $1, "n", $1, 'tester', 1760000000 + "n", 'unread words ' || lpad("n"::text, 3, '0'), 'road-a'
         FROM generate_series(2, $2) AS "n""#,
      vec![OWNER.into(), (unread + 1).into()],
    )
    .await;
  bmo_receiver::receiver::rows::set_last_read(scratch.db(), OWNER, 1).await.unwrap();
  // The conversation closes, so the round the next word opens is the room's window opening again.
  runner.of(AGENT).close(OWNER).await;

  receiver
    .message(&said(unread + 1, FIRST), &Context::default(), owners_room())
    .await
    .unwrap();
  until("the round's end", || {
    session.prompts().len() == 2 && runner.idle() && !session.working()
  })
  .await;

  let prompt = &session.prompts()[1];
  let words = |n: i64| format!("unread words {n:03}");

  let chat_lines = prompt.lines().filter(|line| line.starts_with("[chat:")).count();

  assert_eq!(
    chat_lines,
    usize::try_from(cap).unwrap() + 1,
    "the newest unread up to the cap, then the round's own line: {prompt}"
  );
  assert!(!prompt.contains("older unread messages"), "no line counts what was left out: {prompt}");
  assert!(!prompt.contains(&words(3)), "the oldest unread are left in the archive: {prompt}");
  assert!(prompt.contains(&words(4)) && prompt.contains(&words(unread)), "{prompt}");
  assert!(
    prompt.find(&words(4)) < prompt.find(&words(unread))
      && prompt.find(&words(unread)) < prompt.find(FIRST),
    "the carried stand in their order, the round's own words after them"
  );
}

// What a round on a session past every fold share came to: the folds asked of it, the folds reported to the agent's
// brain, the consolidation sends the session took, and how many folds had been asked when the first of them ran.
struct Folded {
  asked: Vec<String>,
  reported: Vec<(i64, String)>,
  consolidations: usize,
  folds_before: Option<usize>,
}

// A round on a session past every fold share, its program carrying its own fold or not, the session refusing the
// consolidation send or not.
async fn folds_after_a_round(folds_itself: bool, refuses: bool) -> Folded {
  let scratch = Scratch::new().await;

  crate::integration::common::session::no_stages(scratch.db()).await;
  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(StandInChat::new("road-a").owners(OWNER));

  let standing = woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat.clone()], deployment()));
  let consolidate = bmo_receiver::chat::consolidation::instruction();
  let folds_before = Arc::new(std::sync::Mutex::new(None));
  let seen = folds_before.clone();
  let agency = standing.agency.clone();
  let asked = consolidate.clone();
  let mut session = StandInSession::new(SESSION, ANSWER).full(folds_itself).acting(move |send| {
    if send.prompt.contains(&asked) {
      seen.lock().unwrap().get_or_insert(agency.folds.lock().unwrap().len());
    }
  });

  if refuses {
    session = session.refusing(&consolidate);
  }

  let session = Arc::new(session);
  let receiver = standing.receiver.clone();
  let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), timings(), AGENT);

  standing.agency.registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None)]);
  standing.agency.carrying_on(session.clone());
  receiver.hold_runner(Arc::new(runner.clone()));
  receiver.message(&said(1, FIRST), &Context::default(), owners_room()).await.unwrap();
  until("the round's end", || {
    !session.prompts().is_empty() && runner.idle() && !session.working()
  })
  .await;

  if !folds_itself {
    until("the fold reported", || !standing.brain.folds().is_empty()).await;
  } else {
    tokio::time::sleep(Duration::from_millis(100)).await;
  }

  let consolidations = session.prompts().iter().filter(|prompt| prompt.contains(&consolidate)).count();
  let folds_before = *folds_before.lock().unwrap();

  Folded {
    asked: standing.agency.folds.lock().unwrap().clone(),
    reported: standing.brain.folds(),
    consolidations,
    folds_before,
  }
}

#[tokio::test]
async fn a_session_whose_program_carries_its_own_fold_is_never_folded_by_the_receiver() {
  let folded = folds_after_a_round(false, false).await;

  assert_eq!(folded.asked, vec![SESSION.to_owned()], "a full session is folded");
  assert_eq!(folded.consolidations, 1, "the session is asked one consolidation send");
  assert_eq!(folded.folds_before, Some(0), "the consolidation send runs before the fold");
  assert_eq!(
    folded.reported,
    vec![(BRAIN, SESSION.to_owned())],
    "the fold is reported to the agent's brain under the session's id"
  );

  let folded = folds_after_a_round(true, false).await;

  assert!(folded.asked.is_empty(), "the program's own fold stands: none is asked");
  assert_eq!(folded.consolidations, 0, "nor is a consolidation send");
  assert!(folded.reported.is_empty(), "a fold the receiver did not ask is reported by nobody here");
}

#[tokio::test]
async fn a_refused_consolidation_send_never_holds_the_fold() {
  let folded = folds_after_a_round(false, true).await;

  assert_eq!(folded.consolidations, 0, "the refused send was not taken");
  assert_eq!(folded.asked, vec![SESSION.to_owned()], "the fold goes ahead");
  assert_eq!(folded.reported, vec![(BRAIN, SESSION.to_owned())]);
}

// Words that come while the consolidation before a fold works are pushed into it; where the agency takes none, they
// wait for the fold and then open their round, which holds no lock the consolidation needs.
#[tokio::test]
async fn words_that_come_while_the_consolidation_works_go_into_it_or_wait_for_the_fold() {
  for (said_of_push, sends) in [(Said::Delivered, 2), (Said::Refused, 4)] {
    let folds_at_round = Arc::new(std::sync::Mutex::new(None));
    let agency =
      Arc::new(std::sync::OnceLock::<Arc<crate::integration::common::units::StandInAgency>>::new());
    let (seen, asked) = (folds_at_round.clone(), agency.clone());
    let session = StandInSession::new(SESSION, ANSWER).full(false).holding_send(2).acting(move |send| {
      if send.prompt.contains(LATER)
        && let Some(agency) = asked.get()
      {
        seen.lock().unwrap().get_or_insert(agency.folds.lock().unwrap().len());
      }
    });
    let round = Round::stood_reopening(
      timings(),
      session,
      None,
      StandInChat::new("road-a").owners(OWNER),
      registration(AGENT, "Agent A", vec![ADDRESS], None),
      None,
      false,
    )
    .await;

    let _ = agency.set(round.standing.agency.clone());
    *round.standing.agency.saying.lock().unwrap() = Some(said_of_push);
    round.hear(1, FIRST).await;
    until("the consolidation send", || {
      round.session.prompts().len() == 2 && round.session.working()
    })
    .await;
    round.hear(2, LATER).await;
    until("the words pushed at the consolidation", || {
      round.pushes().iter().any(|(_, words)| words.contains(LATER))
    })
    .await;
    round.session.let_go();
    until("the rounds' end", || {
      round.session.prompts().len() == sends && round.runner.idle() && !round.session.working()
    })
    .await;

    let prompts = round.session.prompts();

    assert_eq!(round.standing.agency.folds.lock().unwrap().first().map(String::as_str), Some(SESSION));
    assert_eq!(prompts[1], bmo_receiver::chat::consolidation::instruction(), "{prompts:#?}");

    // The words the push did not take open their round once the fold was asked.
    if said_of_push == Said::Refused {
      assert!(prompts[2].contains(LATER), "{prompts:#?}");
      assert_eq!(folds_at_round.lock().unwrap().unwrap(), 1, "{prompts:#?}");
    }
  }
}

// The first prompt of a round of the owner's words.
async fn first_prompt() -> String {
  let scratch = Scratch::new().await;

  crate::integration::common::session::no_stages(scratch.db()).await;
  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(StandInChat::new("road-a").owners(OWNER));

  let standing = woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat.clone()], deployment()));
  let session = Arc::new(StandInSession::new(SESSION, ANSWER));
  let receiver = standing.receiver.clone();
  let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), timings(), AGENT);

  standing.agency.registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None)]);
  standing.agency.carrying_on(session.clone());
  receiver.hold_runner(Arc::new(runner.clone()));
  receiver.message(&said(1, FIRST), &Context::default(), owners_room()).await.unwrap();
  until("the round's end", || {
    !session.prompts().is_empty() && runner.idle() && !session.working()
  })
  .await;

  session.prompts()[0].clone()
}

#[tokio::test]
async fn a_sends_prompt_opens_on_its_first_tagged_line_and_carries_nothing_of_its_room_before_it() {
  let prompt = first_prompt().await;

  assert!(prompt.starts_with("[chat:"), "{prompt}");
  assert_eq!(prompt.lines().count(), 1, "{prompt}");
  assert!(prompt.ends_with(FIRST), "{prompt}");
}

// The owner's words in a room that is not his private room, as the road hands them over.
fn owners_words_in(room: i64, message_id: i64, text: &str) -> Inbound {
  Inbound {
    chat_id: room,
    ..said(message_id, text)
  }
}

#[tokio::test]
async fn an_agents_line_beside_the_owners_words_in_one_round_goes_in_with_them() {
  const LAB: i64 = -9_000_000_000_003;
  const AGENT_LINE: &str = "a supervisor's answer in the room";

  let scratch = Scratch::new().await;

  crate::integration::common::session::no_stages(scratch.db()).await;
  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(StandInChat::new("road-a").holding(&[LAB]).owners(OWNER));

  let standing = woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat.clone()], deployment()));
  // The rooms stand on the console's room list, so the receiver listens to them (docs/wake.md).
  bmo_receiver::receiver::rows::allow_chat(scratch.db(), LAB).await.unwrap();
  // The room names the agent, since a chat service's group room naming nobody is answered by nobody.
  scratch
    .run(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2) ON CONFLICT DO NOTHING"#,
      vec![LAB.into(), AGENT.into()],
    )
    .await;
  let session = Arc::new(StandInSession::new(SESSION, ANSWER));
  let receiver = standing.receiver.clone();
  let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), timings(), AGENT);
  let lab = Room {
    identity: Some(7),
    private_to: None,
    sealed: false,
  };

  standing.agency.registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None)]);
  standing.agency.carrying_on(session.clone());
  receiver.hold_runner(Arc::new(runner.clone()));

  // The owner opens the room's conversation, and its round answers.
  receiver
    .message(
      &owners_words_in(LAB, 1, &format!("{ADDRESS}, are you there?")),
      &Context::default(),
      lab,
    )
    .await
    .unwrap();
  until("the first round", || {
    session.prompts().len() == 1 && runner.idle() && !session.working()
  })
  .await;

  // While it stands, a supervisor's answer is filed in the room and the owner speaks again: one round takes both.
  // The queue is held so the two come to it together, as they did live.
  let gathering = runner.of(AGENT).hold_queues().await;
  let line = receiver.speech().kept(LAB, AGENT_LINE, None, Some("agent-b"), None).await.unwrap();

  receiver.filed(LAB, line, "record", lab).await.unwrap();
  receiver
    .message(
      &owners_words_in(LAB, 3, &format!("{ADDRESS}, file this as an item.")),
      &Context::default(),
      lab,
    )
    .await
    .unwrap();
  drop(gathering);
  until("the owner's round", || {
    session.prompts().iter().any(|prompt| prompt.contains("file this as an item"))
      && runner.idle()
      && !session.working()
  })
  .await;

  let sends = session.sends.lock().unwrap().clone();
  let owners = sends.iter().find(|send| send.prompt.contains("file this as an item")).unwrap();

  assert!(
    owners.prompt.contains(AGENT_LINE),
    "the round took the agent's line with the owner's words"
  );
}

// "a screen that connects later is handed the send's present picture on connect" while the send works, and none
// once it ended.
#[tokio::test]
async fn a_screen_connecting_while_a_send_works_is_handed_its_picture_and_none_once_it_ended() {
  let events = Arc::new(Events::new());
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), Some(events.clone())).await;
  let fresh = || events.frames(0, None).0;

  round.hear(1, FIRST).await;
  until("the working send's picture", || {
    events.held().iter().any(|event| event["type"] == "run-progress")
  })
  .await;

  let working = fresh();
  let live = working.find("event: live").unwrap();

  assert!(working[live..].contains("\"type\":\"run-progress\""), "{working}");

  round.session.let_go();
  until("the round's end", || round.runner.idle() && !round.session.working()).await;

  assert!(!fresh().contains("run-progress"), "a send that ended leaves no picture standing");
}

// A message of the owner's carrying one document, kept as the chat service hands it over.
async fn handed(round: &Round, message_id: i64, name: &str) {
  let file = bmo_chat_client::MessageFile {
    id: "1".into(),
    name: name.into(),
    mime: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".into(),
    bytes: b"sheet".to_vec().into(),
    kind: None,
  };
  let carrying = Context {
    carries_file: true,
    ..Context::default()
  };

  round
    .standing
    .receiver
    .attachment(&said(message_id, "[file]"), &carrying, owners_room(), &[file])
    .await
    .unwrap();
}

#[tokio::test]
async fn a_send_and_the_words_pushed_into_it_name_the_room_files_they_hand_over() {
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), None).await;
  let kept = |message_id: i64, name: &str| {
    round
      ._data
      .path()
      .join(format!("collected/{OWNER}/{message_id}-{name}"))
      .display()
      .to_string()
  };

  *round.standing.agency.saying.lock().unwrap() = Some(Said::Delivered);
  handed(&round, 1, "plan one.xlsx").await;
  until("the first send", || round.session.working()).await;
  handed(&round, 2, "plan two.xlsm").await;
  until("the words said meanwhile pushed into the send", || !round.pushes().is_empty()).await;
  round.session.let_go();
  until("the rounds' end", || round.runner.idle() && !round.session.working()).await;

  assert_eq!(round.session.sends.lock().unwrap()[0].files, [kept(1, "plan one.xlsx")]);
  assert_eq!(*round.standing.agency.pushed_files.lock().unwrap(), [vec![kept(2, "plan two.xlsm")]]);
  assert_eq!(*round.standing.agency.pushed_answers.lock().unwrap(), [vec![2]]);
}

#[tokio::test]
async fn a_cross_room_pushed_file_reaches_the_agencys_push_files() {
  const OTHER: i64 = OWNER + 1;

  let events = Arc::new(Events::new());
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), Some(events.clone())).await;
  let path = round._data.path().join(format!("collected/{OTHER}/3-plan.xlsx"));

  std::fs::create_dir_all(path.parent().unwrap()).unwrap();
  std::fs::write(&path, b"sheet").unwrap();
  let stored = path.display().to_string();

  round
    ._scratch
    .run(
      r#"INSERT INTO "collected_items" ("chat_id", "message_id", "sender_name", "kind", "source", "stored_path", "collected_at")
         VALUES ($1, $2, 'tester', 'document', 'plan.xlsx', $3, 1)"#,
      vec![OTHER.into(), 3i64.into(), stored.clone().into()],
    )
    .await;

  *round.standing.agency.saying.lock().unwrap() = Some(Said::Delivered);
  round.hear(1, FIRST).await;
  until("the first send", || round.session.working()).await;
  round.enqueue_in(OTHER, 3, "[file]").await;
  until("the other room's words pushed into the working send", || {
    round.pushes().iter().any(|(_, words)| words.contains(&stored))
      && events.picture()["queued"] == json!([])
  })
  .await;
  round.session.let_go();
  until("the rounds' end", || round.runner.idle() && !round.session.working()).await;

  assert_eq!(*round.standing.agency.pushed_files.lock().unwrap(), [vec![stored]]);
  assert_eq!(*round.standing.agency.pushed_answers.lock().unwrap(), [vec![3]]);
}

// What a round on a session whose send's end says its program compacted the session inside it, or not, left of the
// session's record: the loads it holds, whether they were let go, and the folds reported to the agent's brain.
async fn held_after_a_round(compacted: bool) -> (Option<usize>, bool, Vec<(i64, String)>) {
  let scratch = Scratch::new().await;

  crate::integration::common::session::no_stages(scratch.db()).await;
  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(StandInChat::new("road-a").owners(OWNER));

  let standing = woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat.clone()], deployment()));
  let session = Arc::new(StandInSession::new(SESSION, ANSWER).ending_with(json!({
    "outcome": "answered",
    "answer": ANSWER,
    "compacted": compacted,
  })));
  let receiver = standing.receiver.clone();
  let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), timings(), AGENT);

  standing.agency.registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None)]);
  standing.agency.carrying_on(session.clone());
  receiver.hold_runner(Arc::new(runner.clone()));
  receiver.message(&said(1, FIRST), &Context::default(), owners_room()).await.unwrap();
  until("the round's end", || {
    !session.prompts().is_empty() && runner.idle() && !session.working()
  })
  .await;

  if compacted {
    until("the compaction reported", || !standing.brain.folds().is_empty()).await;
  }

  let held = standing.agency.loads.lock().unwrap().get(SESSION).map(Vec::len);
  let forgotten = standing.agency.loads_forgotten.lock().unwrap().iter().any(|one| one == SESSION);

  (held, forgotten, standing.brain.folds())
}

#[tokio::test]
async fn a_send_whose_program_compacted_the_session_lets_go_of_what_the_session_held() {
  let (held, forgotten, reported) = held_after_a_round(false).await;

  assert_eq!(held, None, "a send keeps no room block as held");
  assert!(!forgotten, "nothing is let go after an ordinary send");
  assert!(reported.is_empty(), "nor is a fold reported");

  let (held, forgotten, reported) = held_after_a_round(true).await;

  assert_eq!(held, None, "a compacted session holds nothing on record");
  assert!(forgotten, "its loads are let go");
  assert_eq!(reported, vec![(BRAIN, SESSION.to_owned())], "the compaction is reported as a fold");
}

// The round's own text goes into no room: it stands only in the round log, the read mark moves and the room is
// answered, and the window stays as it was until the agent's own say speaks (docs/messages.md, 「What an agent
// can send back」).
#[tokio::test]
async fn a_rounds_own_text_goes_out_as_no_message_and_is_kept_in_the_round_log_alone() {
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), None).await;

  round.hear(1, FIRST).await;
  until("the round's send", || round.session.working()).await;
  round.session.let_go();
  until("the round's end", || round.runner.idle() && !round.session.working()).await;

  assert!(round.sent().is_empty(), "the send's text sent nothing: {:?}", round.sent());
  assert_eq!(read_mark(&round).await, ["1".to_owned()], "the round read the words it opened on");
  let kept = round
    ._scratch
    .texts(r#"SELECT "answer" FROM "instruction_rounds" WHERE "kind" = 'round' AND "answer" IS NOT NULL"#)
    .await;

  assert_eq!(kept, [ANSWER.to_owned()], "the round log keeps the text the room never heard");
  assert_eq!(
    round
      ._scratch
      .count(
        &format!(r#"SELECT COUNT(*) FROM "room_windows" WHERE "chat_id" = {OWNER} AND "agent" = '{AGENT}' AND "open_until" > 0"#),
        vec![]
      )
      .await,
    0,
    "a round that said nothing leaves the window closed"
  );
}

// A `say` of the working round goes straight into the room it answers, pinned to the message the call names and,
// where it names none, to no message; the room's window follows it (docs/messages.md,
// 「What an agent can send back」).
#[tokio::test]
async fn a_say_of_the_working_round_goes_into_the_room_keeping_its_reply_to() {
  const SAID: &str = "said from inside the send";

  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), None).await;

  round.hear(1, FIRST).await;
  until("the round's send", || round.session.working()).await;

  let named = round
    .sends(Act::Say(SayInput {
      chat: None,
      via: None,
      text: SAID.to_owned(),
      reply: false,
      reply_to: Some(7),
      as_is: vec![],
    }))
    .await;

  assert!(named.get("refusal").is_none(), "{named}");
  assert_eq!(
    named["lines"],
    json!([fill_marks(&CHAT_ROUND.said.line, &[("room", &OWNER.to_string()), ("id", "900")])])
  );

  let sent = round.chat.sent();

  assert_eq!(sent.len(), 1, "the line went out once: {sent:?}");
  assert_eq!(sent[0].reply_to_message_id, Some(7), "the message the call named is answered");
  assert_eq!(
    round
      ._scratch
      .texts(&format!(
        r#"SELECT "agent_name" FROM "messages" WHERE "chat_id" = {OWNER} AND "message_id" = 900"#
      ))
      .await,
    [AGENT.to_owned()],
    "the line stands as the agent's own"
  );

  let plain = round.say("and this one names no message").await;

  assert!(plain.get("refusal").is_none(), "{plain}");
  let sent = round.chat.sent();

  assert_eq!(sent.len(), 2);
  assert_eq!(sent[1].reply_to_message_id, None, "with none named, the line answers no message");

  round.session.let_go();
  until("the round's end", || round.runner.idle() && !round.session.working()).await;

  assert_eq!(
    round
      ._scratch
      .count(
        &format!(r#"SELECT COUNT(*) FROM "room_windows" WHERE "chat_id" = {OWNER} AND "agent" = '{AGENT}' AND "open_until" > 0"#),
        vec![]
      )
      .await,
    1,
    "the room's window follows the agent's own words"
  );
  let kept = round
    ._scratch
    .texts(r#"SELECT "answer" FROM "instruction_rounds" WHERE "kind" = 'round' AND "answer" IS NOT NULL"#)
    .await;

  assert_eq!(kept, [ANSWER.to_owned()], "the send's text stayed out of the room all the same");
}

#[tokio::test]
async fn live_parts_said_while_the_send_works_are_pushed_in_order_once_each_to_be_read_at_once() {
  const PARTS: [&str; 2] = ["the first part", "the second part"];
  let round = Round::stood(timings(), StandInSession::new(SESSION, ANSWER), None).await;

  *round.standing.agency.saying.lock().unwrap() = Some(Said::Delivered);
  round.hear(1, FIRST).await;
  until("the first send", || round.session.working()).await;
  round.hear(2, LATER).await;
  until("the typed words pushed", || round.pushes().len() == 1).await;

  let routes = routes(round.standing.receiver.clone(), as_console(TOKEN));
  let posted = async |uri: String, kind: &str, body: String| {
    let request = Request::post(uri)
      .header("authorization", format!("Bearer {TOKEN}"))
      .header("content-type", kind)
      .body(Body::from(body))
      .unwrap();
    let answer = routes.clone().oneshot(request).await.unwrap();
    let status = answer.status();
    let body = to_bytes(answer.into_body(), usize::MAX).await.unwrap();

    assert!(status.is_success(), "{status} {}", String::from_utf8_lossy(&body));
  };
  let talk = json!({ "account": OWNERS_ACCOUNT, "name": "Someone", "since": 0 }).to_string();

  posted(format!("/rooms/{OWNER}/live-talks"), "application/json", talk).await;

  for (at, text) in PARTS.iter().enumerate() {
    let heard = json!({ "text": text, "from": 0, "to": 16_000, "more": false });
    let part = |name: &str, value: &str| {
      format!("--line\r\ncontent-disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
    };
    let body = format!(
      "{}{}--line\r\ncontent-disposition: form-data; name=\"file\"; filename=\"{at}.wav\"\r\n\
       content-type: audio/wav\r\n\r\nRIFF-sound\r\n--line--\r\n",
      part("talk", &format!("{OWNER}-0")),
      part("part", &heard.to_string()),
    );

    // The send is still working, so the part is answered with no answer of the agent's waited on.
    posted(format!("/rooms/{OWNER}/live-parts"), "multipart/form-data; boundary=line", body).await;
    until("the part pushed", || round.pushes().iter().any(|(_, words)| words.contains(text))).await;
  }

  let words: String = round.pushes().into_iter().map(|(_, words)| words).collect::<Vec<_>>().join("\n");
  let at: Vec<usize> = PARTS.iter().map(|text| words.find(text).unwrap()).collect();

  assert!(at[0] < at[1], "{words}");
  assert!(PARTS.iter().all(|text| words.matches(text).count() == 1), "{words}");
  assert_eq!(*round.standing.agency.pushed_now.lock().unwrap(), [false, true, true]);

  round.session.let_go();
  until("the rounds' end", || round.runner.idle() && !round.session.working()).await;
}
