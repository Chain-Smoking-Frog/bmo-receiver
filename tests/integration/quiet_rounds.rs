//! A round no room's words opened (docs/bmo-window.md, 「Quiet instruction」): it answers its quiet instructions
//! alone, so the room's words that called nobody stay out of an ordinary round and wait unread for the next round
//! somebody's words open, a round that opens a session shows them as background only, its answer is pinned to none
//! of them, and a quiet round holding agent-only rows alone refuses a send into its room.

use std::sync::Arc;
use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::http::StatusCode;
use bmo_receiver::chat::around::Around;
use bmo_receiver::chat::conversation::Timings;
use bmo_receiver::chat::instructions::{Queued, Rooms, queue};
use bmo_receiver::chat::runner::Runner;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::receiver::{Context, Inbound, Room};
use bmo_receiver::routes::routes;
use receiver_codes::SendRefusal;
use room_calls::sends::{Act, Asked, Asker, ReactInput};
use serde_json::Value;
use tower::ServiceExt;

use crate::integration::common::Scratch;
use crate::integration::common::session::StandInSession;
use crate::integration::common::units::{
  ADDRESS, AGENT, OWNER, StandInChat, Standing, deployment, registration, unrun, woken,
};

const SESSION: &str = "agent-a@room";
const TOKEN: &str = "the-token";
const UNCALLED: &str = "words that called nobody";

fn owners_room() -> Room {
  Room {
    identity: Some(7),
    private_to: Some(OWNER),
    sealed: false,
  }
}

fn said(message_id: i64, text: &str) -> Inbound {
  Inbound {
    chat_id: OWNER,
    message_id,
    sender_id: Some(OWNER),
    sender_name: "tester".into(),
    sent_at: 1_760_000_000 + message_id,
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

fn timings() -> Timings {
  Timings {
    queue: Duration::from_millis(1),
    window: Some(Duration::from_secs(60)),
    look: Duration::from_millis(5),
  }
}

async fn until(what: &str, holds: impl Fn() -> bool) {
  let waited = tokio::time::timeout(Duration::from_secs(20), async {
    while !holds() {
      tokio::time::sleep(Duration::from_millis(5)).await;
    }
  })
  .await;

  assert!(waited.is_ok(), "{what} never came");
}

/// The owner's chat on the receiver's own conversations and the stand-in units.
struct OwnersChat {
  scratch: Scratch,
  _data: tempfile::TempDir,
  standing: Standing,
  chat: Arc<StandInChat>,
  session: Arc<StandInSession>,
  runner: Runner,
}

impl OwnersChat {
  async fn new(session: StandInSession) -> Self {
    let scratch = Scratch::new().await;

    crate::integration::common::session::no_stages(scratch.db()).await;
    let data = tempfile::tempdir().unwrap();
    let chat = Arc::new(StandInChat::new("road-a").owners(OWNER));

    let standing = woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat.clone()], deployment()));
    let session = Arc::new(session);
    let receiver = standing.receiver.clone();
    let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), timings(), AGENT);

    standing.agency.registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None)]);
    standing.agency.carrying_on(session.clone());
    receiver.hold_runner(Arc::new(runner.clone()));

    OwnersChat {
      scratch,
      _data: data,
      standing,
      chat,
      session,
      runner,
    }
  }

  async fn hear(&self, message_id: i64, text: &str) {
    self
      .standing
      .receiver
      .message(&said(message_id, text), &Context::default(), owners_room())
      .await
      .unwrap();
  }

  // A message the room's record keeps that no round was handed: words that called nobody.
  async fn uncalled(&self, message_id: i64) {
    self
      .scratch
      .run(
        r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
           VALUES ($1, $2, 31, 'member', $3, $4, 'road-a')"#,
        vec![OWNER.into(), message_id.into(), (1_760_000_000 + message_id).into(), UNCALLED.into()],
      )
      .await;
  }

  // A quiet instruction queued for the room and handed to its conversation as the pass hands it.
  async fn instruct(&self, text: &str, queued: &Queued<'_>) {
    let id = queue(self.scratch.db(), AGENT, OWNER, text, queued).await.unwrap();

    self.runner.instruct(AGENT, OWNER, text.to_owned(), id, None, vec![]).await;
  }

  async fn over(&self, prompts: usize) {
    until("the round's end", || {
      self.session.prompts().len() == prompts && self.runner.idle() && !self.session.working()
    })
    .await;
  }

  async fn read_mark(&self) -> Vec<String> {
    let last = bmo_receiver::receiver::rows::last_read(self.scratch.db(), OWNER).await.unwrap();

    last.into_iter().map(|id| id.to_string()).collect()
  }
}

#[tokio::test]
async fn an_instruction_round_leaves_out_words_that_called_nobody_and_the_next_called_round_shows_them() {
  let room = OwnersChat::new(StandInSession::new(SESSION, "Here.").at_generation(3)).await;

  room.hear(1, "the first words").await;
  room.over(1).await;
  // The conversation closes, so the next round is its first asking, which carries what no round was handed.
  room.runner.of(AGENT).close(OWNER).await;
  room.uncalled(2).await;

  room.instruct("A job of the room ended.", &Queued::default()).await;
  room.over(2).await;

  let quiet = &room.session.prompts()[1];

  assert!(quiet.contains("A job of the room ended."), "{quiet}");
  assert!(
    !quiet.contains(UNCALLED),
    "no word that called nobody rides the instruction's round: {quiet}"
  );
  assert_eq!(room.read_mark().await, ["1"], "the read mark stands before the words no round answered");

  room.runner.of(AGENT).close(OWNER).await;
  room.hear(3, "the owner speaks again").await;
  room.over(3).await;

  let called = &room.session.prompts()[2];

  let lines: Vec<&str> = called.lines().collect();

  assert_eq!(lines.len(), 2, "the catch-up line, then the round's own: {called}");
  assert!(
    lines[0].starts_with("[chat:") && lines[0].contains("[message:2]") && lines[0].ends_with(UNCALLED)
  );
  assert!(
    lines[1].contains("[message:3]") && lines[1].ends_with("the owner speaks again"),
    "{called}"
  );
}

#[tokio::test]
async fn an_instruction_round_opening_the_session_is_its_instruction_line_alone() {
  let room = OwnersChat::new(StandInSession::new(SESSION, "Here.")).await;

  room.uncalled(1).await;
  room.instruct("A job of the room ended.", &Queued::default()).await;
  room.over(1).await;

  let opening = &room.session.prompts()[0];

  let line = opening.lines().last().unwrap_or_default();

  assert!(
    line.starts_with("[system][time:") && line.ends_with("]: A job of the room ended."),
    "{opening}"
  );
  assert!(!opening.contains(UNCALLED), "{opening}");
}

// A send the agent's session asks into the owner's chat from its round there, and what the receiver answered.
async fn react(room: &OwnersChat) -> Value {
  let asker = Asker {
    room: Some(OWNER),
    via: Some("road-a".to_owned()),
    agent_name: Some(AGENT.to_owned()),
    by: Some(format!("chat:{OWNER}")),
    ..Asker::default()
  };
  let act = Act::React(ReactInput {
    chat: None,
    via: None,
    message: 1,
    emoji: "+1".to_owned(),
  });
  let request = Request::post("/sends")
    .header("authorization", format!("Bearer {TOKEN}"))
    .body(Body::from(serde_json::to_string(&Asked { asker, act }).unwrap()))
    .unwrap();
  let answer = routes(room.standing.receiver.clone(), TOKEN).oneshot(request).await.unwrap();

  assert_eq!(answer.status(), StatusCode::OK);
  serde_json::from_slice(&to_bytes(answer.into_body(), usize::MAX).await.unwrap()).unwrap()
}

fn quiet_refusal() -> Value {
  Value::String(
    SendRefusal::Quiet {
      agent: AGENT.to_owned(),
      room: OWNER,
    }
    .to_string(),
  )
}

#[tokio::test]
async fn a_send_into_the_room_from_a_quiet_round_is_refused_and_one_after_it_is_not() {
  let room =
    OwnersChat::new(StandInSession::new(SESSION, "unused").answering(&["Here.", ""]).holding_send(2)).await;

  room.hear(1, "the first words").await;
  room.over(1).await;

  room
    .instruct(
      "A tool list's change.",
      &Queued {
        agent_only: true,
        ..Queued::default()
      },
    )
    .await;
  until("the quiet round working", || {
    room.session.prompts().len() == 2 && room.session.working()
  })
  .await;

  let quiet = react(&room).await;

  assert_eq!(quiet["refusal"], quiet_refusal(), "{quiet}");
  assert_eq!(quiet["lines"], serde_json::json!([]));

  room.session.let_go();
  room.over(2).await;
  assert!(room.chat.sent().is_empty(), "the quiet round sent nothing into the room");

  let after = react(&room).await;

  assert_ne!(
    after["refusal"],
    quiet_refusal(),
    "a send outside a quiet round is judged as any send is: {after}"
  );
}
