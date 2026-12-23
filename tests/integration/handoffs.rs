//! A handoff asked for ahead of a fresh session (docs/api.md, 「Handoffs」; docs/unified-bmo.md, 「Replacing the
//! session」): the route has the agent's standing session write its handoff file and keeps it, a second asking while
//! one runs waits in line for it unless it comes from inside that handoff's send waiting on the agency, an agent with no opened session writes nothing, and the next fresh session's first send
//! opens on the file, then the room's words, then the brain, and a supervisor no handoff was asked for keeps its
//! session. The asking never waits for a round that itself waits on the agency and never outlasts the service's stop, words said meanwhile and words a
//! failed round gave back are the fresh session's first send's new messages, and a round refused because the session is in
//! another send waits for it and fails nothing.

use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use bmo_receiver::chat::around::Around;
use bmo_receiver::chat::cache::{
  CacheState, Route, force_key, force_reset, owe_replacement, owed_replacement, set_active_route, state_key,
};
use bmo_receiver::chat::conversation::{Asking as RoundAsking, Held, Timings, Touching};
use bmo_receiver::chat::handoff::{Asking, pending_key};
use bmo_receiver::chat::runner::Runner;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::receiver::{Context, Inbound};
use bmo_receiver::routes::routes;
use bmo_receiver::store::settings;
use receiver_codes::SessionReason;
use receiver_ports::agency::SendAsk;
use sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait};
use serde_json::json;

use crate::integration::common::Scratch;
use crate::integration::common::helpers::{owners_room, timings, until_sends, worded};
use crate::integration::common::queue::{TOKEN, post, posted_to, stood};
use crate::integration::common::session::{StandInSession, handoff_path, writing_handoff};
use crate::integration::common::units::{
  ADDRESS, AGENT, OWNER, OWNERS_ACCOUNT, StandInChat, deployment, owned_by, registration, unrun, woken,
};

// The line a new session opens on, naming the handoff file it reads.
const NEW: &str = "]: new session, handoff ";
const NOTE: &str = "what the closing session was in the middle of";

#[tokio::test]
async fn the_route_has_the_standing_session_write_its_handoff_keeps_it_and_queues_a_second_asking() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  let session = Arc::new(
    StandInSession::new("agent-a@agent", "unused")
      .at_generation(3)
      .acting(writing_handoff(NOTE)),
  );
  let mut agent = registration(AGENT, "Agent A", vec![ADDRESS], None);

  agent.row.insert("sessionScope".to_owned(), json!("agent"));
  front.standing.agency.registering(vec![agent]);
  front.standing.agency.carrying_on(session.clone());

  let (status, body) = post(&front, "/handoffs/agent-a", json!({ "reason": "the agency restarted" })).await;

  assert_eq!(status, StatusCode::OK, "{body}");
  assert_eq!(body["bytes"], NOTE.len());

  let path = body["path"].as_str().unwrap().to_owned();

  assert_eq!(std::fs::read_to_string(&path).unwrap(), NOTE);
  assert_eq!(settings::get(scratch.db(), &pending_key(AGENT)).await.unwrap(), Some(path));
  // The handoff send answers the owner's private chat where the asking names no room, carrying its block.
  assert_eq!(session.rooms(), [Some(OWNER)]);

  // A handoff of the same agent under way holds the second asking in line until it ends, which is then answered
  // by the handoff kept.
  let under_way = Asking::begin(&front.standing.receiver, AGENT).await.expect("the line is free");
  let again = post(&front, "/handoffs/agent-a", json!({ "reason": "again" }));

  tokio::pin!(again);
  assert!(
    tokio::time::timeout(Duration::from_millis(200), &mut again).await.is_err(),
    "it waits in line"
  );
  drop(under_way);

  let (status, body) = again.await;

  assert_eq!(status, StatusCode::OK, "{body}");
  assert_eq!(body["bytes"], NOTE.len());

  // An asking made while the handoff under way waits on the agency comes from inside that handoff's own send, so
  // it is answered at once instead of waiting in line behind the very asking it answers.
  let under_way = Asking::begin(&front.standing.receiver, AGENT).await.expect("the line is free");
  let at_agency = front.standing.receiver.handoff_waits_on_agency(AGENT);
  let (status, body) = tokio::time::timeout(
    Duration::from_secs(5),
    post(&front, "/handoffs/agent-a", json!({ "reason": "from inside" })),
  )
  .await
  .expect("an asking from inside the handoff under way is answered at once");

  assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
  drop((at_agency, under_way));

  let (status, _) = post(&front, "/handoffs/agent-a", json!({ "reason": "" })).await;

  assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_standing_session_the_agency_names_no_generation_for_is_still_asked() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  // The agency lets its record of the session go before it asks, so its state names no generation while the
  // program still stands and can write the handoff.
  let session = Arc::new(StandInSession::new("agent-c@agent", "unused").acting(writing_handoff(NOTE)));
  let mut agent = owned_by(registration("agent-c", "Agent X", vec![ADDRESS], None), OWNERS_ACCOUNT);

  agent.row.insert("sessionScope".to_owned(), json!("agent"));
  front.standing.agency.registering(vec![agent]);
  front.standing.agency.carrying_on(session.clone());

  let (status, body) = post(&front, "/handoffs/agent-c", json!({ "reason": "a program stood anew" })).await;

  assert_eq!(status, StatusCode::OK, "{body}");
  assert_eq!(body["bytes"], NOTE.len());
  assert_eq!(std::fs::read_to_string(body["path"].as_str().unwrap()).unwrap(), NOTE);
  assert_eq!(session.rooms(), [Some(OWNER)], "the standing session was asked");
  assert_eq!(
    settings::get(scratch.db(), &pending_key("agent-c")).await.unwrap(),
    Some(body["path"].as_str().unwrap().to_owned())
  );
}

#[tokio::test]
async fn a_session_whose_send_cannot_be_carried_hands_nothing_over() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  let session = Arc::new(
    StandInSession::new("agent-c@agent", "unused")
      .acting(writing_handoff(NOTE))
      .refusing("handoff to "),
  );
  let mut agent = owned_by(registration("agent-c", "Agent X", vec![ADDRESS], None), OWNERS_ACCOUNT);

  agent.row.insert("sessionScope".to_owned(), json!("agent"));
  front.standing.agency.registering(vec![agent]);
  front.standing.agency.carrying_on(session.clone());

  // What the receiver keeps of the session's answers stands in for the handoff it could not write.
  let transcript = "agent-c (room 1): the answer it gave";

  bmo_receiver::chat::cache::set_active_route(
    scratch.db(),
    "agent-c",
    &bmo_receiver::chat::cache::Route {
      transcript: Some(transcript.to_owned()),
      ..bmo_receiver::chat::cache::Route::default()
    },
  )
  .await
  .unwrap();

  let (status, _) = post(&front, "/handoffs/agent-c", json!({ "reason": "a program stood anew" })).await;

  assert_eq!(status, StatusCode::NO_CONTENT);
  assert!(session.prompts().is_empty(), "no handoff was written");
  assert_eq!(
    settings::get(scratch.db(), &bmo_receiver::chat::handoff::carried_key("agent-c"))
      .await
      .unwrap()
      .as_deref(),
    Some(transcript),
    "the fresh session's first send opens on the transcript instead"
  );
}

#[tokio::test]
async fn a_handoff_send_that_meets_the_session_in_a_send_waits_for_it_to_end() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  let session = Arc::new(
    StandInSession::new("agent-a@agent", "unused")
      .at_generation(3)
      .acting(writing_handoff(NOTE))
      .holding_the_first()
      .busy(),
  );
  let mut agent = registration(AGENT, "Agent A", vec![ADDRESS], None);

  agent.row.insert("sessionScope".to_owned(), json!("agent"));
  front.standing.agency.registering(vec![agent]);
  front.standing.agency.carrying_on(session.clone());

  // A send already stands working on the session, as the agency's own does while it asks for the handoff.
  let working = {
    let session = session.clone();

    tokio::spawn(async move {
      session
        .send(&SendAsk {
          session: "agent-a@agent".to_owned(),
          prompt: "a send already working".to_owned(),
          room: None,
          via: None,
          answers: vec![],
          began: None,
          round: None,
          files: vec![],
          key: None,
          handoff: false,
        })
        .await
    })
  };

  while !session.working() {
    tokio::time::sleep(Duration::from_millis(5)).await;
  }

  let asked = post(
    &front,
    "/handoffs/agent-a",
    json!({ "reason": "a fresh session replaces the one the agent had" }),
  );

  tokio::pin!(asked);
  assert!(
    tokio::time::timeout(Duration::from_millis(200), &mut asked).await.is_err(),
    "the asking waits for the send to end"
  );

  session.let_go();

  let (status, body) = asked.await;

  assert_eq!(status, StatusCode::OK, "{body}");
  assert_eq!(body["bytes"], NOTE.len());
  assert_eq!(std::fs::read_to_string(body["path"].as_str().unwrap()).unwrap(), NOTE);
  working.await.unwrap().unwrap();
}

#[tokio::test]
async fn a_handoff_asked_again_within_the_span_does_not_reach_the_session_and_answers_the_one_kept() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  let session = Arc::new(
    StandInSession::new("agent-b@agent", "unused")
      .at_generation(3)
      .acting(writing_handoff(NOTE)),
  );
  let mut agent = owned_by(registration("agent-b", "Agent X", vec![ADDRESS], None), OWNERS_ACCOUNT);

  agent.row.insert("sessionScope".to_owned(), json!("agent"));
  front.standing.agency.registering(vec![agent]);
  front.standing.agency.carrying_on(session.clone());

  let (status, first) = post(&front, "/handoffs/agent-b", json!({ "reason": "a fresh session" })).await;

  assert_eq!(status, StatusCode::OK, "{first}");

  let asked = session.prompts().len();

  // The road's program exits after each answer and the agency asks again, and again: the session is asked once.
  for _ in 0..3 {
    let (status, again) = post(&front, "/handoffs/agent-b", json!({ "reason": "a fresh session" })).await;

    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["path"], first["path"], "the one kept answers");
  }

  assert_eq!(session.prompts().len(), asked, "the standing session was asked once");
}

#[tokio::test]
async fn the_next_fresh_sessions_first_send_opens_on_the_kept_handoff_then_the_rooms_words() {
  const MISSED: &str = "words said while the handoff was under way";

  let scratch = Scratch::new().await;

  crate::integration::common::session::no_stages(scratch.db()).await;

  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(StandInChat::new("road-a").owners(OWNER));

  let standing = woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat], deployment()));
  // The fresh session the agency opened: its state says it was never opened.
  let session = Arc::new(StandInSession::new("agent-a@agent", "Here."));
  let receiver = standing.receiver.clone();
  let timings = Timings {
    queue: Duration::from_millis(1),
    window: Some(Duration::from_secs(60)),
    look: Duration::from_millis(5),
  };
  let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), timings, AGENT);
  let mut agent = registration(AGENT, "Agent A", vec![ADDRESS], None);
  let kept = data.path().join("kept-handoff.md");

  agent.row.insert("sessionScope".to_owned(), json!("agent"));
  standing.agency.registering(vec![agent]);
  standing.agency.carrying_on(session.clone());
  receiver.hold_runner(Arc::new(runner.clone()));
  std::fs::write(&kept, NOTE).unwrap();
  settings::set(scratch.db(), &pending_key(AGENT), &kept.to_string_lossy()).await.unwrap();
  scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
         VALUES ($1, 5, $1, 'tester', 1760000000000, $2, 'road-a')"#,
      vec![OWNER.into(), MISSED.into()],
    )
    .await;

  let message = Inbound {
    chat_id: OWNER,
    message_id: 6,
    sender_id: Some(OWNER),
    sender_name: "tester".into(),
    sent_at: 1_760_000_000_100,
    text: "what is new".into(),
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
  };

  receiver.message(&message, &Context::default(), owners_room()).await.unwrap();

  let waited = tokio::time::timeout(Duration::from_secs(20), async {
    while session.prompts().is_empty() || !runner.idle() || session.working() {
      tokio::time::sleep(Duration::from_millis(5)).await;
    }
  })
  .await;

  assert!(waited.is_ok(), "the round never ended");

  let prompt = &session.prompts()[0];
  let note = prompt.find(NEW).unwrap_or_else(|| panic!("the handoff is not carried: {prompt}"));
  let missed = prompt
    .find(MISSED)
    .unwrap_or_else(|| panic!("the words said meanwhile are not carried: {prompt}"));

  assert!(note < missed, "the handoff, then the words: {prompt}");
  assert_eq!(
    settings::get(scratch.db(), &pending_key(AGENT)).await.unwrap(),
    None,
    "the handoff is taken once"
  );
}

// A receiver whose default answerer keeps one session across its rooms, stood with documents, a chat service
// holding the owner's chat, the agent registered, the session given, and a runner ready for its rounds and
// taking the handoffs asked of it, as the service holds it. No round updates the room's situation note first, so
// a round's own send is the first it sends, and no stage follows it.
async fn stood_handing(
  session: Arc<StandInSession>,
) -> (Scratch, tempfile::TempDir, crate::integration::common::units::Standing, Runner) {
  let scratch = Scratch::new().await;

  crate::integration::common::session::no_stages(scratch.db()).await;

  let data = tempfile::tempdir().unwrap();
  let chat = Arc::new(StandInChat::new("road-a").owners(OWNER));

  let mut standing = woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat], deployment()));

  standing.receiver = standing.receiver.with_situation_updates(false);

  let receiver = standing.receiver.clone();
  let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), timings(), AGENT);
  let mut agent = registration(AGENT, "Agent A", vec![ADDRESS], None);

  agent.row.insert("sessionScope".to_owned(), json!("agent"));
  standing.agency.registering(vec![agent]);
  standing.agency.carrying_on(session.clone());
  receiver.hold_runner(Arc::new(runner.clone()));
  receiver.clone().hold_touching(Arc::new(runner.clone()));

  (scratch, data, standing, runner)
}

// Waits, bounded, until `holds` says so.
async fn until_that(what: &str, holds: impl Fn() -> bool) {
  let waited = tokio::time::timeout(Duration::from_secs(20), async {
    while !holds() {
      tokio::time::sleep(Duration::from_millis(5)).await;
    }
  })
  .await;

  assert!(waited.is_ok(), "{what} never came");
}

// The agency's asking for the agent's handoff, sent to the receiver's routes apart from the test.
fn asked_handoff(
  standing: &crate::integration::common::units::Standing,
) -> tokio::task::JoinHandle<(StatusCode, serde_json::Value)> {
  let routes = routes(standing.receiver.clone(), TOKEN);

  tokio::spawn(async move {
    posted_to(
      routes,
      "/handoffs/agent-a",
      json!({ "reason": "a fresh session replaces the one the agent had" }),
    )
    .await
  })
}

#[tokio::test]
async fn a_handoff_asked_while_the_round_waits_on_the_agency_is_asked_without_waiting_for_the_round() {
  let session = Arc::new(
    StandInSession::new("agent-a@agent", "the answer")
      .holding_the_first()
      .acting(writing_handoff(NOTE)),
  );
  let (_scratch, _data, standing, runner) = stood_handing(session.clone()).await;

  standing
    .receiver
    .message(&worded(1, "what is new"), &Context::default(), owners_room())
    .await
    .unwrap();
  until_that("the round's send", || session.prompts().len() == 1 && session.working()).await;

  // The agency asks from the round's own send, which it holds until the asking is answered: the send stands
  // working for as long as the test holds it, so an asking that waited for the round would never be answered.
  let asked = tokio::time::timeout(Duration::from_secs(20), asked_handoff(&standing)).await;
  let (status, body) = asked.expect("the handoff waited for the round whose send waits on it").unwrap();

  assert_eq!(status, StatusCode::OK, "{body}");

  let prompts = session.prompts();

  assert_eq!(prompts.len(), 2, "the handoff was asked while the round's send stood: {prompts:#?}");
  assert!(
    handoff_path(&prompts[1]).is_some(),
    "the second send asked for the handoff: {prompts:#?}"
  );
  assert_eq!(body["bytes"], json!(NOTE.len()), "{body}");

  session.let_go();
  until_sends(&runner, &session, 2).await;
}

// A quiet round's asking in the owner's room, as a handoff's note asks one.
fn quiet_asking() -> (RoundAsking, Held) {
  let asking = RoundAsking {
    chat_id: OWNER,
    session: String::new(),
    prompt: "a note".to_owned(),
    via: None,
    answers: vec![],
    began: 0,
    context: vec![],
    standing: true,
    once: false,
    handoff: false,
  };
  let held = Held {
    lane: AGENT.to_owned(),
    chat_id: OWNER,
    session: None,
    account: None,
    context_tokens: None,
    replaced: vec![],
    last_consumed_id: None,
  };

  (asking, held)
}

fn carried_quietly(runner: &Runner) -> tokio::task::JoinHandle<()> {
  let conversations = runner.of(AGENT);

  tokio::spawn(async move {
    let (asking, held) = quiet_asking();

    conversations.carry_quietly(&asking, &held).await.unwrap();
  })
}

#[tokio::test]
async fn a_quiet_round_opened_as_a_round_ends_leaves_no_round_standing_behind_it() {
  let session = Arc::new(StandInSession::new("agent-a@agent", "the answer").holding_send(2));
  let (scratch, _data, standing, runner) = stood_handing(session.clone()).await;
  let held_back = scratch.db().begin().await.unwrap();

  held_back
    .execute_unprepared(r#"LOCK TABLE "instruction_rounds" IN EXCLUSIVE MODE"#)
    .await
    .unwrap();
  standing
    .receiver
    .message(&worded(1, "what is new"), &Context::default(), owners_room())
    .await
    .unwrap();
  waiting_on_the_round_log(&scratch).await;

  let quiet = carried_quietly(&runner);

  until_that("the quiet round's send", || session.prompts().len() == 2 && session.working()).await;
  assert!(runner.of(AGENT).in_quiet_round(OWNER));
  held_back.rollback().await.unwrap();
  until_that("the first round's end", || runner.of(AGENT).answering().is_none()).await;
  session.let_go();
  quiet.await.unwrap();

  assert!(!runner.of(AGENT).in_round(OWNER), "a round stands with nothing working");

  standing
    .receiver
    .message(&worded(2, "and now"), &Context::default(), owners_room())
    .await
    .unwrap();
  until_sends(&runner, &session, 3).await;
}

// Waits, bounded, until a round stands at writing its log, behind the lock a test holds on it.
async fn waiting_on_the_round_log(scratch: &Scratch) {
  let waited = tokio::time::timeout(Duration::from_secs(20), async {
    let asked = Statement::from_string(
      DbBackend::Postgres,
      r#"SELECT 1 FROM pg_locks WHERE NOT "granted" AND "relation" = 'instruction_rounds'::regclass"#,
    );

    while scratch.db().query_one(asked.clone()).await.unwrap().is_none() {
      tokio::time::sleep(Duration::from_millis(5)).await;
    }
  })
  .await;

  assert!(waited.is_ok(), "the round never reached its log");
}

#[tokio::test]
async fn words_after_an_abandoned_quiet_round_open_a_round() {
  let session = Arc::new(StandInSession::new("agent-a@agent", "the answer").holding_send(1));
  let (_scratch, _data, standing, runner) = stood_handing(session.clone()).await;
  let quiet = carried_quietly(&runner);

  until_that("the quiet round's send", || session.working()).await;
  quiet.abort();
  assert!(quiet.await.unwrap_err().is_cancelled());

  standing
    .receiver
    .message(&worded(1, "what is new"), &Context::default(), owners_room())
    .await
    .unwrap();
  until_that("the message's send", || session.prompts().len() == 2).await;
}

#[tokio::test]
async fn an_asking_still_waiting_as_the_service_is_told_to_stop_is_answered_stopping() {
  let session = Arc::new(
    StandInSession::new("agent-a@agent", "unscripted")
      .holding_the_first()
      .acting(writing_handoff(NOTE)),
  );
  let (_scratch, _data, standing, _runner) = stood_handing(session.clone()).await;
  let asked = asked_handoff(&standing);

  // The handoff send stands working for as long as the test holds it, so the asking waits on it.
  until_that("the handoff send", || session.working()).await;
  standing.receiver.stop_told();

  let answered = tokio::time::timeout(Duration::from_secs(20), asked).await;
  let (status, body) = answered.expect("the asking outlasted the stop").unwrap();

  assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
  assert_eq!(body["code"], json!("stopping"), "{body}");
  session.let_go();
}

#[tokio::test]
async fn words_said_while_a_session_is_handed_off_are_the_fresh_sessions_first_sends_new_messages() {
  const MEANWHILE: &str = "words said while the handoff was asked";

  let session = Arc::new(
    StandInSession::new("agent-a@agent", "Here.")
      .holding_the_first()
      .busy()
      .acting(writing_handoff(NOTE)),
  );
  let (_scratch, _data, standing, runner) = stood_handing(session.clone()).await;
  let asked = asked_handoff(&standing);

  until_that("the handoff's send", || session.working()).await;
  standing
    .receiver
    .message(&worded(1, MEANWHILE), &Context::default(), owners_room())
    .await
    .unwrap();
  until_that("the words waiting for the agent's send", || {
    runner.of(AGENT).is_active(OWNER) && !runner.idle()
  })
  .await;
  session.let_go();

  let (status, body) = asked.await.unwrap();

  assert_eq!(status, StatusCode::OK, "{body}");
  until_sends(&runner, &session, 2).await;

  let first = &session.prompts()[1];
  let note = first.find(NEW).unwrap_or_else(|| panic!("the handoff is not carried: {first}"));
  let words = first.find(MEANWHILE).unwrap_or_else(|| panic!("the words are not carried: {first}"));

  assert!(note < words, "the handoff, then the words: {first}");
  assert!(first.contains("[message:1]"), "the send stands under the words: {first}");
  assert_eq!(session.refused(), 0, "the round waited behind the handoff");
}

#[tokio::test]
async fn words_a_failed_round_gave_back_go_to_the_fresh_sessions_first_send_once_the_handoff_ends() {
  const WAITING: &str = "words the old session never answered";

  let session = Arc::new(StandInSession::new("agent-a@agent", "Here.").acting(writing_handoff(NOTE)));
  let (_scratch, _data, standing, runner) = stood_handing(session.clone()).await;

  // The program dies under the round the words open, so the round fails and gives them back.
  session.end_as(Some(json!({ "outcome": "failed", "reason": "the program died" })));
  standing
    .receiver
    .message(&worded(1, WAITING), &Context::default(), owners_room())
    .await
    .unwrap();
  until_that("the failed round's end", || {
    session.prompts().len() == 1 && !runner.of(AGENT).is_active(OWNER) && runner.idle()
  })
  .await;
  session.end_as(None);

  let (status, body) = asked_handoff(&standing).await.unwrap();

  assert_eq!(status, StatusCode::OK, "{body}");
  until_sends(&runner, &session, 3).await;

  let first = &session.prompts()[2];
  let note = first.find(NEW).unwrap_or_else(|| panic!("the handoff is not carried: {first}"));
  let words = first.find(WAITING).unwrap_or_else(|| panic!("the words are not carried: {first}"));

  assert!(note < words, "the handoff, then the words: {first}");
  assert!(first.contains("[message:1]"), "the send stands under the words: {first}");
}

#[tokio::test]
async fn a_round_refused_because_the_session_is_in_another_send_waits_for_it_and_counts_no_failure() {
  const WORDS: &str = "words that meet the session working";

  let session = Arc::new(StandInSession::new("agent-a@agent", "Here.").holding_the_first().busy());
  let (_scratch, _data, standing, runner) = stood_handing(session.clone()).await;

  // A send the receiver did not send holds the session, as the agency's own does.
  let working = {
    let session = session.clone();

    tokio::spawn(async move {
      session
        .send(&SendAsk {
          session: "agent-a@agent".to_owned(),
          prompt: "a send of the agency's own".to_owned(),
          room: None,
          via: None,
          answers: vec![],
          began: None,
          round: None,
          files: vec![],
          key: None,
          handoff: false,
        })
        .await
    })
  };

  until_that("the other send", || session.working()).await;
  standing
    .receiver
    .message(&worded(1, WORDS), &Context::default(), owners_room())
    .await
    .unwrap();
  until_that("the round's send refused", || session.refused() > 0).await;
  session.let_go();
  working.await.unwrap().unwrap();
  until_sends(&runner, &session, 2).await;

  let sent = &session.prompts()[1];

  assert!(sent.contains(WORDS), "the round sent again once the other send ended: {sent}");
  assert!(sent.contains("[message:1]"), "{sent}");
}

#[tokio::test]
async fn a_supervisor_no_handoff_was_asked_for_keeps_the_session_its_next_send_resumes() {
  let session = Arc::new(StandInSession::new("agent-a@standing", "Here."));
  let (scratch, _data, standing, runner) = stood_handing(session.clone()).await;
  let receiver = standing.receiver.clone();

  receiver
    .message(&worded(1, "the first words"), &Context::default(), owners_room())
    .await
    .unwrap();
  until_sends(&runner, &session, 1).await;
  receiver
    .message(&worded(2, "the next words"), &Context::default(), owners_room())
    .await
    .unwrap();
  until_sends(&runner, &session, 2).await;

  assert_eq!(standing.agency.ended(), Vec::<String>::new(), "the session was not replaced");
  assert!(
    session.sends.lock().unwrap().iter().all(|send| send.session == "agent-a@standing"),
    "every send went on the standing session"
  );
  assert_eq!(
    settings::get(scratch.db(), &pending_key(AGENT)).await.unwrap(),
    None,
    "no handoff was asked for or kept"
  );
}

// A replacement of the agent's one session owed, with the owner's word to start it afresh.
async fn owing(scratch: &Scratch) {
  owe_replacement(scratch.db(), AGENT, SessionReason::Prefix).await.unwrap();
  force_reset(scratch.db(), AGENT, SessionReason::Asked).await.unwrap();
}

// How many lines of a session handed over the owner's room keeps.
async fn handover_lines(scratch: &Scratch) -> usize {
  let sql = format!(r#"SELECT "line" FROM "messages" WHERE "chat_id" = {OWNER} AND "kind" = 'fixed-line'"#);

  scratch
    .texts(&sql)
    .await
    .iter()
    .filter(|line| line.contains("session-handed-over"))
    .count()
}

async fn assert_nothing_owed(scratch: &Scratch) {
  assert_eq!(owed_replacement(scratch.db(), AGENT).await.unwrap(), None);
  assert_eq!(settings::get(scratch.db(), &force_key(AGENT)).await.unwrap(), None);
}

#[tokio::test]
async fn the_agencys_asking_stands_in_for_the_replacement_the_receiver_owes() {
  let session = Arc::new(StandInSession::new("agent-a@agent", "unused").acting(writing_handoff(NOTE)));
  let (scratch, _data, standing, runner) = stood_handing(session.clone()).await;
  let route = Route {
    session: Some("agent-a@agent".to_owned()),
    ..Route::default()
  };

  set_active_route(scratch.db(), AGENT, &route).await.unwrap();
  owing(&scratch).await;

  let (status, body) = asked_handoff(&standing).await.unwrap();

  assert_eq!(status, StatusCode::OK, "{body}");
  assert!(!runner.settle_owed(&standing.receiver, AGENT).await, "nothing is left to replace");
  assert_eq!(session.prompts().len(), 1, "one handoff: {:#?}", session.prompts());
  assert_eq!(handover_lines(&scratch).await, 1, "one line in the room");
  assert_nothing_owed(&scratch).await;
}

#[tokio::test]
async fn a_handover_the_agency_only_tells_settles_the_replacement_owed() {
  let scratch = Scratch::new().await;
  let front = stood(&scratch, OWNER).await;

  front
    .standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None)]);
  owing(&scratch).await;

  let (status, body) =
    post(&front, "/handoffs/agent-a", json!({ "reason": "a fresh session", "ask": false })).await;

  assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
  assert_nothing_owed(&scratch).await;
}

#[tokio::test]
async fn the_fresh_session_the_agency_opens_is_not_judged_against_the_head_the_old_one_stood_on() {
  let session = Arc::new(StandInSession::new("agent-a@agent", "the answer").acting(writing_handoff(NOTE)));
  let (scratch, _data, standing, runner) = stood_handing(session.clone()).await;
  let route = Route {
    provider: "provider-a".to_owned(),
    model: "model-a".to_owned(),
    session: Some("agent-a@agent".to_owned()),
    transcript: None,
  };
  let held = CacheState {
    head: "the head of an earlier deployment".to_owned(),
    ..CacheState::default()
  };
  let key = state_key(AGENT, "agent-a@agent");

  set_active_route(scratch.db(), AGENT, &route).await.unwrap();
  settings::set(scratch.db(), &key, &serde_json::to_string(&held).unwrap()).await.unwrap();

  let (status, body) = asked_handoff(&standing).await.unwrap();

  assert_eq!(status, StatusCode::OK, "{body}");

  standing
    .receiver
    .message(&worded(1, "what is new"), &Context::default(), owners_room())
    .await
    .unwrap();
  until_sends(&runner, &session, 2).await;

  assert!(!runner.settle_owed(&standing.receiver, AGENT).await, "nothing is left to replace");
  assert_eq!(session.prompts().len(), 2, "one handoff, one round: {:#?}", session.prompts());
  assert_eq!(handover_lines(&scratch).await, 1, "one line in the room");
  assert_eq!(owed_replacement(scratch.db(), AGENT).await.unwrap(), None);
}
