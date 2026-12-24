//! The room's situation note written when the agent's one session leaves a room (docs/instruction.md, 「The situation
//! note」): no round writes it or waits on it; words in another room go on at once, leaving the rooms answered in owed, a handoff
//! and a keepalive touch write the note of every room answered in, and a session reads a room's note once.

use std::sync::Arc;
use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::extract::Request;
use bmo_receiver::chat::around::Around;
use bmo_receiver::chat::cache::force_reset;
use bmo_receiver::chat::conversation::Timings;
use bmo_receiver::chat::runner::Runner;
use bmo_receiver::chat::situation::{owe, owed, update_of, written};
use bmo_receiver::chat::touch::{TouchOutcome, touch};
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::receiver::{Context, Inbound, Room};
use bmo_receiver::routes::routes;
use receiver_codes::SessionReason;
use receiver_policy::keepalive::KEEPALIVE;
use receiver_ports::agency::Said;
use room_calls::sends::{Act, Asked, Asker, SayInput};
use serde_json::Value;
use tower::ServiceExt;

use crate::integration::common::Scratch;
use crate::integration::common::session::{StandInSession, handoff_path, session_words, writing_handoff};
use crate::integration::common::units::{
  ADDRESS, AGENT, OWNER, StandInChat, Standing, deployment, registration, unrun, woken,
};

/// The id the agent's one session goes by, the agent's name alone.
const SESSION: &str = AGENT;
const ROOM: i64 = -500;
const IDENTITY: i64 = 7;

const OWNERS_NOTE: &str = "The owner asked what the plan holds; nothing is open.";

fn said(chat_id: i64, sender: i64, message_id: i64, text: &str) -> Inbound {
  Inbound {
    chat_id,
    message_id,
    sender_id: Some(sender),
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

// Which of the sends the session carried were marked as a handover's.
fn marked(session: &StandInSession) -> Vec<bool> {
  session.sends.lock().unwrap().iter().map(|send| send.handoff).collect()
}

async fn until(what: &str, holds: impl Fn() -> bool) {
  let waited = tokio::time::timeout(Duration::from_secs(60), async {
    while !holds() {
      tokio::time::sleep(Duration::from_millis(5)).await;
    }
  })
  .await;

  assert!(waited.is_ok(), "{what} never came");
}

/// An agent on its one session across two rooms, the owner's chat and a group, with the note's updates on.
struct Two {
  scratch: Scratch,
  _data: tempfile::TempDir,
  standing: Standing,
  session: Arc<StandInSession>,
  runner: Runner,
}

impl Two {
  async fn on(session: StandInSession) -> Self {
    let scratch = Scratch::new().await;

    crate::integration::common::session::no_stages(scratch.db()).await;

    let data = tempfile::tempdir().unwrap();
    let chat = Arc::new(StandInChat::new("road-a").owners(OWNER).holding(&[ROOM]).agent_in(ROOM, IDENTITY));

    let mut standing = woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat], deployment()));

    standing.receiver = standing.receiver.with_situation_updates(true);

    let session = Arc::new(session.showing_situations());
    let receiver = standing.receiver.clone();

    session.says_through(receiver.clone(), AGENT, "road-a");
    let timings = Timings {
      queue: Duration::from_millis(1),
      window: Some(Duration::from_secs(60)),
      look: Duration::from_millis(5),
      ..Timings::of_policy()
    };
    let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), timings, AGENT);
    let mut agent = registration(AGENT, "Agent A", vec![ADDRESS], None);

    agent.row.insert("sessionScope".to_owned(), serde_json::json!("agent"));
    standing.agency.registering(vec![agent]);
    standing.agency.carrying_on(session.clone());
    receiver.hold_runner(Arc::new(runner.clone()));

    Two {
      scratch,
      _data: data,
      standing,
      session,
      runner,
    }
  }

  // The owner's words in his own chat, and the round they open run to its end.
  async fn owner(&self, message_id: i64, text: &str, sends: usize) {
    let room = Room {
      identity: Some(IDENTITY),
      private_to: Some(OWNER),
      sealed: false,
    };

    self
      .standing
      .receiver
      .message(&said(OWNER, OWNER, message_id, text), &Context::default(), room)
      .await
      .unwrap();
    self.over(sends).await;
  }

  // A member's call in the group, naming the agent, and the round it opens run to its end.
  async fn group(&self, message_id: i64, text: &str, sends: usize) {
    let room = Room {
      identity: Some(IDENTITY),
      private_to: None,
      sealed: false,
    };

    self.runner.of(AGENT).enqueue(said(ROOM, 31, message_id, text), room, false).await;
    self.over(sends).await;
  }

  async fn over(&self, sends: usize) {
    until("the round's end", || {
      self.session.prompts().len() >= sends && self.runner.idle() && !self.session.working()
    })
    .await;
    // The round's last writes land after its send ends.
    tokio::time::sleep(Duration::from_millis(100)).await;
  }

  // A `say` into the owner's chat as the agent's session asks it, and what the receiver answered.
  async fn say(&self, text: &str) -> Value {
    let asker = Asker {
      room: Some(OWNER),
      via: Some("road-a".to_owned()),
      agent_name: Some(AGENT.to_owned()),
      by: Some(format!("chat:{OWNER}")),
      ..Asker::default()
    };
    let act = Act::Say(SayInput {
      chat: None,
      via: None,
      text: text.to_owned(),
      reply: false,
      reply_to: None,
      as_is: vec![],
    });
    let request = Request::post("/sends")
      .header("authorization", "Bearer the-token")
      .body(Body::from(serde_json::to_string(&Asked { asker, act }).unwrap()))
      .unwrap();
    let answer = routes(self.standing.receiver.clone(), "the-token").oneshot(request).await.unwrap();

    serde_json::from_slice(&to_bytes(answer.into_body(), usize::MAX).await.unwrap()).unwrap()
  }

  async fn note_of(&self, chat_id: i64) -> Vec<String> {
    self
      .scratch
      .texts(&format!(r#"SELECT "text" FROM "room_situations" WHERE "chat_id" = {chat_id}"#))
      .await
  }
}

fn is_note_send(prompt: &str) -> bool {
  prompt.contains("]: situation note, room ")
}

#[tokio::test]
async fn words_in_another_room_go_on_at_once_and_leave_the_rooms_answered_in_owed() {
  let two = Two::on(StandInSession::new(SESSION, "unused").answering(&[
    "answer one",
    "answer two",
    "answer in the group",
    "answer three",
  ]))
  .await;
  let db = two.scratch.db();

  two.owner(1, "what does the plan hold", 1).await;
  two.owner(2, "and what after that", 2).await;

  assert!(two.note_of(OWNER).await.is_empty());
  assert_eq!(owed(db, AGENT).await, [OWNER], "the room answered in is owed its note");

  // Words in another room go on at once: no note's send stands before their round.
  two.group(3, "agent-a are you there", 3).await;

  let prompts = two.session.prompts();
  let rooms = two.session.rooms();

  assert_eq!(prompts.len(), 3, "{prompts:#?}");
  assert!(
    !prompts.iter().any(|prompt| is_note_send(prompt)),
    "no round writes a note or waits on one: {prompts:#?}"
  );
  assert_eq!(rooms[2], Some(ROOM));
  assert!(prompts[2].contains("agent-a are you there"), "{}", prompts[2]);
  assert!(two.note_of(OWNER).await.is_empty());
  assert_eq!(
    owed(db, AGENT).await,
    [OWNER, ROOM],
    "both rooms answered in stay owed, the room last answered in last"
  );

  // Back in the first room, nothing stands before the round either.
  two.owner(4, "back to the plan", 4).await;

  let prompts = two.session.prompts();

  assert_eq!(prompts.len(), 4, "{prompts:#?}");
  assert!(!is_note_send(&prompts[3]) && prompts[3].contains("back to the plan"), "{}", prompts[3]);
  assert_eq!(owed(db, AGENT).await, [ROOM, OWNER]);
}

const HANDOFF: &str = "In the middle of the owner's question about the plan.";

#[tokio::test]
async fn a_handoff_writes_the_notes_owed_first_and_the_fresh_session_reads_them_once() {
  let two = Two::on(
    StandInSession::new(SESSION, "unused")
      .answering(&["answer one", "answer two", OWNERS_NOTE, "", "answer three", "answer four"])
      .acting(writing_handoff(HANDOFF)),
  )
  .await;
  let db = two.scratch.db();

  two.owner(1, "what does the plan hold", 1).await;
  force_reset(db, AGENT, SessionReason::Asked).await.unwrap();
  // The round that finds the word goes on in the session as it stands; the replacement is made once it has
  // ended, the note owed written first (docs/unified-bmo.md, 「Replacing the session」).
  two.owner(2, "and what after that", 4).await;

  let prompts = two.session.prompts();

  assert_eq!(prompts.len(), 4, "{prompts:#?}");
  assert!(
    prompts[1].contains("and what after that") && !is_note_send(&prompts[1]),
    "the round goes on in the session as it stands: {}",
    prompts[1]
  );
  assert!(
    is_note_send(&prompts[2]),
    "the session about to end writes the note it owes first: {}",
    prompts[2]
  );
  assert!(handoff_path(&prompts[3]).is_some(), "then it is asked for its handoff: {}", prompts[3]);
  assert_eq!(
    marked(&two.session),
    [false, false, true, true],
    "the note and the handoff are marked as the handover's, the rounds are not"
  );
  assert_eq!(two.standing.agency.ended(), [SESSION]);
  assert_eq!(two.note_of(OWNER).await, [OWNERS_NOTE]);

  two.owner(3, "one more thing", 5).await;

  let prompts = two.session.prompts();

  assert!(
    session_words(&prompts[4]).is_some_and(|words| words.starts_with("new session, handoff ")),
    "the fresh session opens on the handoff: {}",
    prompts[4]
  );
  assert!(
    !prompts[4].contains(OWNERS_NOTE),
    "no round carries the room's note, which is the console's and the note send's own: {}",
    prompts[4]
  );

  two.owner(4, "yet another thing", 6).await;

  let prompts = two.session.prompts();

  assert!(
    !prompts[5].contains(OWNERS_NOTE),
    "the fresh session reads the note once: {}",
    prompts[5]
  );
}

#[tokio::test]
async fn a_touch_writes_the_notes_owed_and_the_keepalive_prompt_goes_in_only_where_none_is() {
  let two = Two::on(StandInSession::new(SESSION, "unused").on_provider("claude-code").answering(&[
    "answer one",
    OWNERS_NOTE,
    "nothing",
  ]))
  .await;
  let db = two.scratch.db();
  let receiver = two.standing.receiver.clone();

  two.owner(1, "what does the plan hold", 1).await;
  assert_eq!(owed(db, AGENT).await, [OWNER]);

  let touched = touch(&receiver, &two.runner.of(AGENT), AGENT, Some(0)).await;
  let prompts = two.session.prompts();

  assert_eq!(touched.outcome, TouchOutcome::Warmed, "{touched:?}");
  assert_eq!(prompts.len(), 2, "{prompts:#?}");
  assert!(
    is_note_send(&prompts[1]) && !prompts[1].contains(&format!("]: {}", KEEPALIVE.prompt)),
    "the note's send is the touch: {}",
    prompts[1]
  );
  assert_eq!(two.note_of(OWNER).await, [OWNERS_NOTE]);
  assert!(owed(db, AGENT).await.is_empty(), "the touch wrote every note owed");

  let again = touch(&receiver, &two.runner.of(AGENT), AGENT, Some(0)).await;
  let prompts = two.session.prompts();

  assert_eq!(again.outcome, TouchOutcome::Warmed, "{again:?}");
  assert_eq!(prompts.len(), 3, "{prompts:#?}");
  assert!(
    prompts[2].contains(&KEEPALIVE.prompt) && !is_note_send(&prompts[2]),
    "with no note owed the keepalive prompt goes in: {}",
    prompts[2]
  );
  assert_eq!(marked(&two.session), [false; 3], "a note written outside a handover is not marked");
}

#[tokio::test]
async fn a_room_whose_record_holds_nothing_past_its_note_is_owed_none_and_asked_no_send() {
  let two = Two::on(StandInSession::new(SESSION, "unused")).await;
  let db = two.scratch.db();

  owe(db, AGENT, ROOM).await;
  owe(db, AGENT, OWNER).await;
  owe(db, AGENT, ROOM).await;
  assert_eq!(owed(db, AGENT).await, [OWNER, ROOM], "the rooms stand in the order of the last answer");

  let written = two.runner.of(AGENT).owed_notes(None).await.unwrap();

  assert_eq!(written, 0, "an empty record is updated by no send");
  assert!(two.session.prompts().is_empty());
  assert!(owed(db, AGENT).await.is_empty(), "a room with nothing past its note is owed none");
}

#[tokio::test]
async fn a_note_far_behind_its_room_reads_the_newest_messages_and_moves_its_mark() {
  let two = Two::on(StandInSession::new(SESSION, "unused")).await;
  let db = two.scratch.db();

  // One message the note has read, then a gap longer than the policy's bound behind it.
  for id in 1..=202i64 {
    two
      .scratch
      .run(
        r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text")
           VALUES (42, $1, 42, 'tester', $2, $3)"#,
        vec![id.into(), (1000 + id).into(), format!("m-{id:03}").into()],
      )
      .await;
  }

  let row_of = |id: i64| {
    format!(r#"SELECT "rowid"::text FROM "messages" WHERE "chat_id" = 42 AND "message_id" = {id}"#)
  };
  let read_to: i64 = two.scratch.texts(&row_of(1)).await.remove(0).parse().unwrap();

  two
    .scratch
    .run(
      r#"INSERT INTO "room_situations" ("chat_id", "text", "updated_at", "read_through")
         VALUES (42, 'a standing note', 0, $1)"#,
      vec![read_to.into()],
    )
    .await;

  let update = update_of(&two.standing.receiver, OWNER).await.unwrap().expect("the record moved");

  let read = update.lines.join("\n");

  assert!(
    !read.contains("m-001") && !read.contains("m-002"),
    "a gap longer than the bound is not read whole: {read}"
  );
  assert!(read.contains("m-003") && read.contains("m-202"), "{read}");
  assert_eq!(update.old.as_deref(), Some("a standing note"));

  written(db, &update, "").await.unwrap();

  assert_eq!(
    two.note_of(OWNER).await,
    ["a standing note"],
    "a skip leaves the note's words as they stood"
  );
  assert_eq!(
    two
      .scratch
      .texts(r#"SELECT "read_through"::text FROM "room_situations" WHERE "chat_id" = 42"#)
      .await,
    two.scratch.texts(&row_of(202)).await,
    "the mark moves to the newest message read"
  );
  assert!(
    update_of(&two.standing.receiver, OWNER).await.unwrap().is_none(),
    "nothing is left to read"
  );
}

#[tokio::test]
async fn words_that_come_while_the_touch_works_go_into_it_and_open_no_round() {
  let two = Two::on(
    StandInSession::new(SESSION, "unused")
      .on_provider("claude-code")
      .answering(&["answer one", OWNERS_NOTE, "nothing"])
      .holding_send(3),
  )
  .await;
  let receiver = two.standing.receiver.clone();

  two.owner(1, "what does the plan hold", 1).await;
  touch(&receiver, &two.runner.of(AGENT), AGENT, Some(0)).await;
  *two.standing.agency.saying.lock().unwrap() = Some(Said::Delivered);

  let conversations = two.runner.of(AGENT);
  let touching = tokio::spawn({
    let receiver = receiver.clone();
    let conversations = conversations.clone();

    async move { touch(&receiver, &conversations, AGENT, Some(0)).await }
  });

  until("the touch's send", || two.session.prompts().len() == 3 && two.session.working()).await;

  let early = two.say("too early").await;

  assert!(early["refusal"].is_string(), "a quiet send says nothing into its room: {early}");

  let room = Room {
    identity: Some(IDENTITY),
    private_to: Some(OWNER),
    sealed: false,
  };

  receiver
    .message(&said(OWNER, OWNER, 2, "said during the touch"), &Context::default(), room)
    .await
    .unwrap();
  until("the words pushed into the touch", || {
    two
      .standing
      .agency
      .pushes
      .lock()
      .unwrap()
      .iter()
      .any(|(_, words)| words.contains("said during the touch"))
      && conversations.buffered(OWNER).is_empty()
  })
  .await;

  // The agent's own words go out of the send the person's words went into, once the agency's answer is settled.
  tokio::time::timeout(Duration::from_secs(20), async {
    while two.say("answered in the touch").await["refusal"].is_string() {
      tokio::time::sleep(Duration::from_millis(5)).await;
    }
  })
  .await
  .expect("the agent's words never went out");

  two.session.let_go();

  assert_eq!(touching.await.unwrap().outcome, TouchOutcome::Warmed);
  until("the lane at rest", || conversations.idle()).await;

  assert_eq!(two.session.prompts().len(), 3, "the words open no round: {:#?}", two.session.prompts());
  let read = format!(r#"SELECT "last_read_message_id"::text FROM "chat_reads" WHERE "chat_id" = {OWNER}"#);

  assert_eq!(two.scratch.texts(&read).await, ["2"], "the words the touch took stand read");
}
