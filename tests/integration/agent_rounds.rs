//! Every supervisor is alike (docs/wake.md, 「The room's queue and the round」; 「An agent's reset」): another
//! supervisor's round is the same round the default answerer's is, every event of it names the supervisor under its
//! own number, and its reset's cut-off lets go unread what waited for its sends, a push under way into its working
//! send among it.

use std::sync::Arc;
use std::time::Duration;

use bmo_receiver::chat::around::Around;
use bmo_receiver::chat::conversation::{Conversations, Saying};
use bmo_receiver::chat::cut_off::{self, CUT_OFF, CutOffs};
use bmo_receiver::chat::instructions::{Queued, queue};
use bmo_receiver::chat::runner::Runner;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::hearing::Hearing;
use bmo_receiver::receiver::Inbound;
use bmo_receiver::{now_ms, one, run};
use serde_json::json;
use tokio::sync::Notify;

use crate::integration::common::Scratch;
use crate::integration::common::helpers::{timings, unnamed_owners_room as owners_room, until};
use crate::integration::common::session::StandInSession;
use crate::integration::common::units::{
  ADDRESS, AGENT, OWNER, OWNERS_ACCOUNT, StandInChat, Standing, deployment, owned_by, registration, unrun,
  woken,
};

/// The agent added on the console whose rounds these are.
const ADDED: &str = "agent-c";

/// What the session's every send ends with, where it answers.
const ANSWER: &str = "Here is what was asked.";

/// The session the agent's rounds go on.
const SESSION: &str = "agent-c@room";

/// The second the room's words are said from: a message's moment is this and its number.
const SAID_FROM: i64 = 1_760_000_000;

const FIRST: &str = "the first words";
const LATER: &str = "words said after the first";
const WAITED: &str = "an instruction that waited";

/// How long a wait on what the rounds do stands before the test fails: what each waits on comes within
/// milliseconds even on a loaded machine, so a condition that never comes fails the test fast.
const BOUND: Duration = Duration::from_secs(3);

fn said(message_id: i64, text: &str) -> Inbound {
  Inbound {
    chat_id: OWNER,
    message_id,
    sender_id: Some(OWNER),
    sender_name: "tester".into(),
    sent_at: (SAID_FROM + message_id) * 1_000,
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

/// A supervisor's rounds in the owner's chat, other than the default answerer's, standing on the receiver's own conversations and the stand-in
/// units, every send going on `session`.
struct Rounds {
  _scratch: Scratch,
  _data: tempfile::TempDir,
  standing: Standing,
  chat: Arc<StandInChat>,
  session: Arc<StandInSession>,
  runner: Runner,
  added: Conversations,
}

impl Rounds {
  async fn on(session: StandInSession) -> Self {
    let scratch = Scratch::new().await;

    crate::integration::common::session::no_stages(scratch.db()).await;
    // The added agent answers in the owner's own account in his chat, which takes the room's avatar switch on.
    bmo_receiver::roads::avatar::set(scratch.db(), OWNER, true, 0).await.unwrap();

    let data = tempfile::tempdir().unwrap();
    let chat = Arc::new(StandInChat::new("road-a").owners(OWNER));

    let standing = woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat.clone()], deployment()));
    let session = Arc::new(session);
    let receiver = standing.receiver.clone();
    let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), timings(), AGENT);
    let mut added = owned_by(registration(ADDED, "Agent C", vec!["agent-c"], None), OWNERS_ACCOUNT);

    added.row.insert("promptShape".to_owned(), json!("pieces"));
    standing
      .agency
      .registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None), added]);
    standing.agency.carrying_on(session.clone());
    receiver.hold_runner(Arc::new(runner.clone()));

    let added = runner.of(ADDED);

    Rounds {
      _scratch: scratch,
      _data: data,
      standing,
      chat,
      session,
      runner,
      added,
    }
  }

  async fn hear(&self, message_id: i64, text: &str) {
    self.added.enqueue(said(message_id, text), owners_room(), false).await;
  }

  // A quiet instruction for the supervisor in the room, its row handing back `run` where it names one.
  async fn instruct(&self, text: &str, run: Option<i64>) -> i64 {
    let queued = Queued {
      run_id: run,
      ..Queued::default()
    };
    let id = queue(self.standing.receiver.db(), ADDED, OWNER, text, &queued).await.unwrap();

    self.added.instruct(OWNER, text.to_owned(), Some(id), None, vec![]).await;
    id
  }

  // A quiet instruction whose row names its kind, so the send names the kind's first word as its publisher.
  async fn instruct_under(&self, text: &str, kind: &str) -> i64 {
    let queued = Queued {
      kind: Some(kind),
      ..Queued::default()
    };
    let id = queue(self.standing.receiver.db(), ADDED, OWNER, text, &queued).await.unwrap();

    self.added.instruct(OWNER, text.to_owned(), Some(id), None, vec![]).await;
    id
  }

  async fn settled(&self) {
    until("the rounds' end", || self.runner.idle() && !self.session.working()).await;
  }

  // Every send handed to the room's chat service, as the words it carried.
  fn sent(&self) -> Vec<String> {
    self.chat.sent().iter().map(|send| serde_json::to_string(send).unwrap()).collect()
  }

  // Waits, bounded, until the instruction's row is settled.
  async fn until_delivered(&self, id: i64) {
    let waited = tokio::time::timeout(BOUND, async {
      while !self.delivered(id).await {
        tokio::time::sleep(Duration::from_millis(5)).await;
      }
    })
    .await;

    assert!(waited.is_ok(), "the instruction that waited is settled by the cut-off");
  }

  // The cut-off heard on the session's stream, as the service hears it.
  async fn hearing_cut_offs(&self) {
    Hearing::new(vec![Arc::new(CutOffs::new(self.standing.receiver.clone(), self.runner.clone()))])
      .keep(self.standing.agency.clone());
    until("the cut-off heard", || self.session.listeners() == 1).await;
  }

  async fn delivered(&self, id: i64) -> bool {
    let row = one(
      self.standing.receiver.db(),
      r#"SELECT "delivered_at" FROM "instructions" WHERE "id" = $1"#,
      vec![id.into()],
    )
    .await
    .unwrap()
    .unwrap();

    row.try_get::<Option<i64>>("", "delivered_at").unwrap().is_some()
  }
}

#[tokio::test]
async fn another_supervisors_round_is_the_default_answerers_round() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER)).await;

  rounds.hear(1, FIRST).await;
  until("the send", || !rounds.session.prompts().is_empty()).await;
  rounds.settled().await;

  let prompt = &rounds.session.prompts()[0];

  let line = prompt.lines().last().unwrap_or_default();

  assert!(
    line.starts_with(&format!("[chat:{OWNER}][user:{OWNER}][message:1][time:")) && line.ends_with(FIRST),
    "the round is composed as every agent's is, one tagged line: {prompt}"
  );
  assert!(
    rounds.sent().iter().all(|send| !send.contains(ANSWER)),
    "the round's own text goes out as no message: {:?}",
    rounds.sent()
  );
}

#[tokio::test]
async fn a_room_is_talked_in_with_nothing_filling_the_touch_and_speech_slots() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER)).await;

  rounds.standing.touch_slot.empty();
  rounds.standing.speech_slot.empty();
  rounds.hear(1, FIRST).await;
  until("the send", || !rounds.session.prompts().is_empty()).await;
  rounds.settled().await;

  assert!(rounds.session.prompts()[0].ends_with(FIRST), "the owner's words reach the agent");
  assert!(rounds.standing.touch.registered.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_round_s_quiet_block_names_the_unit_that_published_the_row() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER)).await;
  const NOTE: &str = "the research unit has waited twenty minutes for its card";

  rounds.instruct_under(NOTE, "research-restore:flash-next").await;
  rounds.settled().await;

  let prompts = rounds.session.prompts();
  let prompt = prompts.first().expect("the instruction opens a send");

  let line = prompt
    .lines()
    .find(|line| line.contains(NOTE))
    .expect("the notice stands on a line of its own");

  assert!(line.starts_with("[research]"), "the published unit is its tag: {prompt}");
  assert!(line.ends_with(&format!("]: {NOTE}")) && line.contains("[time:"), "{line}");
}

#[tokio::test]
async fn a_cut_off_lets_go_unread_what_waited_for_the_agents_sends() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;

  rounds.hearing_cut_offs().await;
  rounds.hear(1, FIRST).await;
  until("the send", || rounds.session.working()).await;
  // What comes while the agent's send works waits for the round after it.
  rounds.hear(2, LATER).await;

  let waiting = rounds.instruct(WAITED, None).await;
  let point = now_ms();

  rounds.session.told(CUT_OFF, json!({ "agent": ADDED, "point": point }));
  rounds.until_delivered(waiting).await;
  assert_eq!(
    cut_off::point(rounds.standing.receiver.db(), ADDED).await.unwrap(),
    Some(point),
    "the cut-off's point is kept as the agent's reset point"
  );

  rounds.session.let_go();
  rounds.settled().await;

  assert_eq!(rounds.session.prompts().len(), 1, "what waited calls no send");
  assert!(
    !rounds.session.prompts()[0].contains(LATER),
    "the words the cut-off let go reach no send"
  );
}

#[tokio::test]
async fn a_cut_off_lets_go_unread_what_a_push_holds_for_the_working_send() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;
  let push = Arc::new(Notify::new());

  *rounds.standing.agency.held_pushes.lock().unwrap() = Some(push.clone());
  rounds.hearing_cut_offs().await;
  rounds.hear(1, FIRST).await;
  until("the send", || rounds.session.working()).await;

  let pushed = rounds.instruct(WAITED, None).await;

  until("the push into the working send", || {
    rounds
      .standing
      .agency
      .pushes
      .lock()
      .unwrap()
      .iter()
      .any(|(_, words)| words.contains(WAITED))
  })
  .await;
  // The cut-off comes while the agency has not yet answered the push.
  rounds.session.told(CUT_OFF, json!({ "agent": ADDED, "point": now_ms() }));
  rounds.until_delivered(pushed).await;
  // The agency refuses the push, which gives nothing back to wait.
  push.notify_one();
  rounds.session.let_go();
  rounds.settled().await;

  assert_eq!(rounds.session.prompts().len(), 1, "what the push held calls no send");
}

#[tokio::test]
async fn every_event_of_another_supervisors_round_names_it_under_its_own_number() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER)).await;

  rounds.session.says_through(rounds.standing.receiver.clone(), ADDED, "road-a");
  bmo_receiver::run(
    rounds.standing.receiver.db(),
    r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2)"#,
    vec![OWNER.into(), ADDED.into()],
  )
  .await
  .unwrap();

  bmo_receiver::run(
    rounds.standing.receiver.db(),
    r#"INSERT INTO "provider_users" ("provider", "user_id", "sender_id") VALUES ('road-a', $1, 31)"#,
    vec![ADDED.into()],
  )
  .await
  .unwrap();
  rounds.hear(1, FIRST).await;
  until("the send", || !rounds.session.prompts().is_empty()).await;
  rounds.settled().await;

  let speaker = json!({ "id": 31, "name": ADDED });

  for kind in ["run-started", "sent"] {
    let events = rounds.standing.heard.events(kind);

    assert!(!events.is_empty(), "the round tells {kind}");

    for event in events {
      assert_eq!(event["speaker"], speaker, "{kind} names the agent by its name and its own number");
    }
  }
}

// A quiet instruction for a supervisor the receiver has not woken since it started is handed all the same: its row
// makes the supervisor's conversations, never let go for their lack (docs/bmo-window.md, 「Quiet instruction」).
#[tokio::test]
async fn a_quiet_instruction_for_a_supervisor_not_woken_yet_is_handed() {
  const IDLE: &str = "agent-d";
  const ROOM_OF_IDLE: i64 = -177;
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER)).await;
  let receiver = rounds.standing.receiver.clone();
  let mut added = owned_by(registration(ADDED, "Agent C", vec!["agent-c"], None), OWNERS_ACCOUNT);

  added.row.insert("promptShape".to_owned(), json!("pieces"));
  rounds.standing.agency.registering(vec![
    registration(AGENT, "Agent A", vec![ADDRESS], None),
    added,
    registration(IDLE, "Agent D", vec![IDLE], None),
  ]);

  assert!(rounds.runner.standing(IDLE).is_none(), "nothing woke the supervisor yet");
  rounds
    ._scratch
    .run(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2)"#,
      vec![ROOM_OF_IDLE.into(), IDLE.into()],
    )
    .await;

  let queued = Queued::default();
  let id = queue(receiver.db(), IDLE, ROOM_OF_IDLE, "a job ended", &queued).await.unwrap();
  let mut last = 0;

  bmo_receiver::chat::instructions::deliver_pending(&receiver, &rounds.runner, &mut last, now_ms(), 0)
    .await
    .unwrap();

  let row = one(
    receiver.db(),
    r#"SELECT "handed_at", "let_go" FROM "instructions" WHERE "id" = $1"#,
    vec![id.into()],
  )
  .await
  .unwrap()
  .unwrap();

  assert_eq!(row.try_get::<Option<String>>("", "let_go").unwrap(), None);
  assert!(row.try_get::<Option<i64>>("", "handed_at").unwrap().is_some(), "the row was handed");
  assert!(
    rounds.runner.standing(AGENT).is_some(),
    "handing it made the supervisor's conversations"
  );
}

// The rooms that were queued the answer the added agent said in the owner's chat, where another room waits for it.
async fn answer_relayed_to(bound: bool) -> i64 {
  const ASKING: i64 = -900;
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;
  let db = rounds.standing.receiver.db();
  let mut agents = rounds.standing.agency.agents();

  if bound {
    agents[1].row.insert("boundRoom".to_owned(), serde_json::json!(OWNER));
  }

  rounds.standing.agency.registering(agents);
  bmo_receiver::receiver::rows::add_supervisor(db, OWNER, ADDED).await.unwrap();
  rounds.hear(1, FIRST).await;
  until("the send", || rounds.session.working()).await;
  run(
    db,
    r#"INSERT INTO "say_relays" ("chat_id", "reply_to", "opening", "created_at", "expires_at")
       VALUES ($1, $2, 'asked', 0, 4102444800000)"#,
    vec![OWNER.into(), ASKING.into()],
  )
  .await
  .unwrap();

  let said = Saying {
    words: ANSWER.to_owned(),
    send: None,
    reply_to: None,
    via: None,
    spoken: None,
  };

  bmo_receiver::receiver::Runner::say(&rounds.runner, ADDED, None, OWNER, OWNER, said)
    .await
    .unwrap();
  rounds.session.let_go();
  rounds.settled().await;

  one(
    db,
    r#"SELECT COUNT(*) AS "n" FROM "instructions" WHERE "chat_id" = $1"#,
    vec![ASKING.into()],
  )
  .await
  .unwrap()
  .unwrap()
  .try_get("", "n")
  .unwrap()
}

#[tokio::test]
async fn a_supervisor_of_one_rooms_answer_is_never_relayed_to_the_room_that_asked() {
  assert_eq!(answer_relayed_to(false).await, 1, "any other supervisor's answer is relayed");
  assert_eq!(answer_relayed_to(true).await, 0);
}
