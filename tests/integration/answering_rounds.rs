//! The record of the round a supervisor carries now (docs/api.md, 「Supervisors」): whose words its round answers
//! and in which room, whether a word came across from another room or another agent or stands under no sender at
//! all, what its working round took in since it began, and that nothing of the record stands once the round has
//! ended, however it ended. The route naming the account an agent's verbs act as reads this record; what it makes
//! of it is `tests/integration/acting_accounts.rs`. A send the receiver carries outside a round and outside a
//! console talk writes no record of its own, which is why a handoff answers false, and a consolidation, a touch
//! and a note do until words are pushed into them.

use std::sync::Arc;
use std::time::Duration;

use bmo_receiver::Fault;
use bmo_receiver::chat::around::Around;
use bmo_receiver::chat::conversation::{Answering, Conversations, HeardMessage, Lines, Timings};
use bmo_receiver::chat::instructions::{Queued, queue};
use bmo_receiver::chat::owner_order;
use bmo_receiver::chat::relays::RELAY_SORT;
use bmo_receiver::chat::runner::Runner;
use bmo_receiver::chat::talk::TalkRequest;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::receiver::{Inbound, Room};
use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::fill_marks;
use receiver_ports::agency::Said;
use room_calls::sends::Asker;
use serde_json::json;
use tokio::sync::Notify;

use crate::integration::common::Scratch;
use crate::integration::common::session::{StandInSession, no_stages};
use crate::integration::common::units::{
  ADDRESS, AGENT, OWNER, OWNERS_ACCOUNT, StandInChat, Standing, deployment, owned_by, registration, unrun,
  woken,
};

/// The supervisor whose rounds these are: another's than the default answerer's, for the record is every
/// supervisor's own.
const ADDED: &str = "agent-c";

/// The session the agent's rounds go on.
const SESSION: &str = "agent-c@room";

/// What every round ends with, where it answers.
const ANSWER: &str = "Here is what was asked.";

const SAID_FROM: i64 = 1_760_000_000;

/// A group room the chat service holds, and two of its members the owner among them is not linked to.
const GROUP: i64 = -700;
const MEMBER: i64 = 77;
const SECOND: i64 = 88;

/// How long a wait on what the rounds do stands before the test fails: what each waits on comes within
/// milliseconds even on a loaded machine, so a condition that never comes fails the test fast.
const BOUND: Duration = Duration::from_secs(3);

fn owners_room() -> Room {
  Room {
    identity: None,
    private_to: Some(OWNER),
    sealed: false,
  }
}

fn group_room() -> Room {
  Room {
    identity: None,
    private_to: None,
    sealed: false,
  }
}

fn said(room: i64, message_id: i64, sender: i64, text: &str) -> Inbound {
  Inbound {
    chat_id: room,
    message_id,
    sender_id: Some(sender),
    sender_name: "someone".into(),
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

fn heard(room: i64, message_id: i64, sender: i64) -> HeardMessage {
  HeardMessage {
    room,
    message_id,
    sender,
  }
}

// A call the added agent's own round in `round` makes into `room`.
fn asker(round: i64, room: i64) -> Asker {
  Asker {
    agent_name: Some(ADDED.into()),
    by: Some(format!("chat:{round}")),
    room: Some(room),
    ..Asker::default()
  }
}

// The round's timings cut to what the tests can wait on: the queue handing over at once, the working round
// looked at often, and no window or wait running out while a test stands.
fn timings() -> Timings {
  Timings {
    queue: Duration::from_millis(1),
    window: Some(Duration::from_secs(60)),
    look: Duration::from_millis(5),
  }
}

// Waits, bounded, until `holds` does.
async fn until(what: &str, holds: impl Fn() -> bool) {
  let waited = tokio::time::timeout(BOUND, async {
    while !holds() {
      tokio::time::sleep(Duration::from_millis(5)).await;
    }
  })
  .await;

  assert!(waited.is_ok(), "{what} never came");
}

/// A supervisor's conversations on the receiver's own parts, over the stand-in units, every round going on
/// `session`, with the owner's private chat and one group room the chat service holds.
struct Rounds {
  _scratch: Scratch,
  _data: tempfile::TempDir,
  standing: Standing,
  session: Arc<StandInSession>,
  runner: Runner,
  added: Conversations,
}

impl Rounds {
  async fn on(session: StandInSession) -> Self {
    let scratch = Scratch::new().await;

    no_stages(scratch.db()).await;

    // The added agent answers in the owner's own account in both rooms, which takes their avatar switch on.
    for room in [OWNER, GROUP] {
      bmo_receiver::roads::avatar::set(scratch.db(), room, true, 0).await.unwrap();
    }

    let data = tempfile::tempdir().unwrap();
    let chat = Arc::new(StandInChat::new("road-a").owners(OWNER).holding(&[GROUP]));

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
      session,
      runner,
      added,
    }
  }

  fn db(&self) -> &sea_orm::DatabaseConnection {
    self.standing.receiver.db()
  }

  /// A person's words come into a room.
  async fn hear(&self, room: i64, message_id: i64, sender: i64, text: &str) {
    let room_record = if room == OWNER { owners_room() } else { group_room() };

    self.added.enqueue(said(room, message_id, sender, text), room_record, false).await;
  }

  /// A people's line the record gives no sender number to comes into a room.
  async fn hear_no_sender(&self, room: i64, message_id: i64, text: &str) {
    let room_record = if room == OWNER { owners_room() } else { group_room() };
    let line = Inbound {
      sender_id: None,
      ..said(room, message_id, MEMBER, text)
    };

    self.added.enqueue(line, room_record, false).await;
  }

  /// A line the record keeps under `agent`'s name: its row in the room, and the words handed to the round.
  async fn hear_an_agent(&self, room: i64, message_id: i64, agent: &str, text: &str) {
    self
      ._scratch
      .run(
        r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via", "agent_name")
           VALUES ($1, $2, $3, 'someone', $4, $5, 'road-a', $6)"#,
        vec![
          room.into(),
          message_id.into(),
          MEMBER.into(),
          ((SAID_FROM + message_id) * 1_000).into(),
          text.into(),
          agent.into(),
        ],
      )
      .await;

    let room_record = if room == OWNER { owners_room() } else { group_room() };

    self.added.enqueue(said(room, message_id, MEMBER, text), room_record, false).await;
  }

  /// A quiet instruction for the supervisor in the room, its row kept under `sort`.
  async fn instruct(&self, room: i64, text: &str, sort: Option<&str>) {
    let queued = Queued {
      sort,
      ..Queued::default()
    };
    let id = queue(self.db(), ADDED, room, text, &queued).await.unwrap();

    self.added.instruct(room, text.to_owned(), Some(id), None, vec![]).await;
  }

  /// The round the supervisor carries now.
  fn answering(&self) -> Option<Answering> {
    self.added.answering()
  }

  /// The people's messages recorded for the supervisor's round answering in `room`.
  fn heard(&self, room: i64) -> Vec<HeardMessage> {
    bmo_receiver::receiver::Runner::heard(&self.runner, ADDED, room)
  }

  async fn owners_word(&self, asker: &Asker, message: Option<i64>) -> bool {
    owner_order::owners(&self.standing.receiver, asker, message).await
  }

  /// The round is working: the session holds it, so the test can read what the round recorded.
  async fn working(&self) {
    until("the round", || self.session.working()).await;
  }

  async fn settled(&self) {
    until("the rounds' end", || self.runner.idle() && !self.session.working()).await;
  }

  /// Every push into a working round is taken, as a round that holds it answers for it.
  fn pushes_are_taken(&self) {
    *self.standing.agency.saying.lock().unwrap() = Some(Said::Delivered);
  }

  /// Every push into a working round is held there: the stand-in agency takes the words and answers nothing until
  /// the test lets it go, so the record can be read at the moment the words were handed to the round. Notifying the
  /// guard returned is what lets the held push go.
  fn pushes_are_held(&self) -> Arc<Notify> {
    let held = Arc::new(Notify::new());

    *self.standing.agency.held_pushes.lock().unwrap() = Some(held.clone());

    held
  }

  /// The words have gone to the working round, which has not answered for them yet.
  async fn handed_over(&self) {
    until("the push into the working round", || {
      !self.standing.agency.pushes.lock().unwrap().is_empty()
    })
    .await;
  }
}

#[tokio::test]
async fn a_round_of_the_owner_s_words_is_recorded_as_his_own() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;

  rounds.hear(OWNER, 1, OWNER, "the owner asks").await;
  rounds.working().await;

  assert_eq!(rounds.answering(), Some(Answering::of(OWNER).holding([OWNER])));

  rounds.session.let_go();
  rounds.settled().await;

  assert_eq!(rounds.answering(), None, "the record goes with the round that carried it");
}

#[tokio::test]
async fn a_round_of_another_person_s_words_is_recorded_as_theirs() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;

  rounds.hear(GROUP, 1, MEMBER, "a member asks").await;
  rounds.working().await;

  assert_eq!(rounds.answering(), Some(Answering::of(GROUP).holding([MEMBER])));

  rounds.session.let_go();
}

#[tokio::test]
async fn a_round_of_no_person_s_words_is_recorded_by_its_room_alone() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;

  rounds.instruct(GROUP, "a notice the room never hears", None).await;
  rounds.working().await;

  assert_eq!(rounds.answering(), Some(Answering::of(GROUP)));

  rounds.session.let_go();
}

#[tokio::test]
async fn a_round_holding_a_relayed_answer_is_recorded_as_nobody_s_own() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;

  // The room is the owner's own, and the word in it came out of another room: the room settles nothing. The row is
  // queued as an answer relayed out of a room, the way the answer's own relay queues one.
  rounds
    .instruct(
      OWNER,
      &fill_marks(
        &CHAT_ROUND.relay.answer,
        &[("chat", &GROUP.to_string()), ("answer", "what that room said")],
      ),
      Some(RELAY_SORT),
    )
    .await;
  rounds.working().await;

  assert_eq!(rounds.answering(), Some(Answering::of(OWNER).brought_in()));

  rounds.session.let_go();
}

#[tokio::test]
async fn a_round_holding_another_agent_s_line_is_recorded_as_nobody_s_own() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;

  rounds
    .hear_an_agent(OWNER, 5, "agent-d", "another BMO speaks in the owner's room")
    .await;
  rounds.working().await;

  assert_eq!(rounds.answering(), Some(Answering::of(OWNER).brought_in()));

  rounds.session.let_go();
}

#[tokio::test]
async fn a_round_holding_its_own_agent_s_line_is_not_recorded_as_nobody_s_own() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;

  rounds
    .hear_an_agent(OWNER, 5, ADDED, "the supervisor's own answer comes back to its room")
    .await;
  rounds.working().await;

  assert_eq!(rounds.answering(), Some(Answering::of(OWNER)));

  rounds.session.let_go();
}

#[tokio::test]
async fn a_round_holding_a_word_no_sender_names_is_recorded_as_somebody_elses() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;

  // The queue is held so the owner's word and the line come to the round together, as one batch.
  let gathering = rounds.added.hold_queues().await;

  rounds.hear(GROUP, 1, OWNER, "the owner asks").await;
  rounds.hear_no_sender(GROUP, 2, "a line the service filed in its own room").await;

  drop(gathering);
  rounds.working().await;

  assert_eq!(
    rounds.answering(),
    Some(Answering::of(GROUP).holding([OWNER]).unattributed()),
    "a word no sender is named on answers for nobody, beside the owner's own"
  );

  rounds.session.let_go();
}

#[tokio::test]
async fn a_word_taken_into_the_working_round_with_no_sender_closes_the_record() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;

  rounds.pushes_are_taken();
  rounds.hear(GROUP, 1, OWNER, "the owner asks").await;
  rounds.working().await;

  assert_eq!(rounds.answering(), Some(Answering::of(GROUP).holding([OWNER])));

  rounds.hear_no_sender(GROUP, 2, "a line the service filed in its own room").await;
  until("the push into the working round", || {
    !rounds.standing.agency.pushes.lock().unwrap().is_empty()
  })
  .await;

  assert_eq!(
    rounds.answering(),
    Some(Answering::of(GROUP).holding([OWNER]).unattributed()),
    "a word with no sender taken in while the round works closes it, and nothing reopens it"
  );

  rounds.session.let_go();
}

#[test]
fn a_round_whose_agent_lines_cannot_be_read_holds_words_brought_in() {
  let batch = [said(GROUP, 1, OWNER, "the owner asks"), said(GROUP, 2, MEMBER, "a member adds")];
  let lines = Lines::of(ADDED, &batch, Err(Fault::new("the record would not answer")));

  assert!(
    lines.brought_in,
    "a read of whose each line is that could not be made leaves the round holding words brought in from elsewhere"
  );
  assert_eq!(
    lines.peoples,
    vec![OWNER, MEMBER],
    "the unreadable read is marked and nothing else about the batch is rejudged"
  );
  assert!(
    lines.messages.is_empty(),
    "no line that may be an agent's is kept as a person's message"
  );
}

#[tokio::test]
async fn the_messages_a_round_holds_are_kept_until_it_ends() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;

  rounds.pushes_are_taken();
  rounds.hear(OWNER, 1, OWNER, "the owner asks").await;
  rounds.working().await;

  assert_eq!(rounds.heard(OWNER), vec![heard(OWNER, 1, OWNER)]);

  rounds.hear(GROUP, 2, MEMBER, "a member adds").await;
  rounds.handed_over().await;

  assert_eq!(rounds.heard(OWNER), vec![heard(OWNER, 1, OWNER), heard(GROUP, 2, MEMBER)]);
  assert_eq!(rounds.heard(GROUP), vec![], "the round answers in the owner's room, not the group");

  rounds.session.let_go();
  rounds.settled().await;

  assert_eq!(rounds.heard(OWNER), vec![]);
}

#[tokio::test]
async fn an_agent_s_line_is_no_person_s_message() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;
  let gathering = rounds.added.hold_queues().await;

  rounds.hear(GROUP, 1, OWNER, "the owner asks").await;
  rounds.hear_an_agent(GROUP, 2, ADDED, "the supervisor's own answer comes back").await;
  rounds.hear_no_sender(GROUP, 3, "a line the service filed in its own room").await;

  drop(gathering);
  rounds.working().await;

  assert_eq!(rounds.heard(GROUP), vec![heard(GROUP, 1, OWNER)]);

  rounds.session.let_go();
}

#[tokio::test]
async fn only_the_owner_s_message_in_the_round_is_the_owner_s_word() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;
  let gathering = rounds.added.hold_queues().await;

  rounds.hear(GROUP, 1, OWNER, "the owner asks").await;
  rounds.hear(GROUP, 2, MEMBER, "a member asks").await;

  drop(gathering);
  rounds.working().await;

  let own = asker(GROUP, GROUP);

  assert!(rounds.owners_word(&own, Some(1)).await);
  assert!(rounds.owners_word(&asker(GROUP, OWNER), Some(1)).await, "into another room as well");
  assert!(!rounds.owners_word(&own, Some(2)).await, "a member's message");
  assert!(!rounds.owners_word(&own, Some(3)).await, "a message the round does not hold");
  assert!(!rounds.owners_word(&own, None).await);
  assert!(!rounds.owners_word(&Asker { job: true, ..own }, Some(1)).await);

  rounds.session.let_go();
}

#[tokio::test]
async fn a_number_both_rooms_hold_is_the_owner_s_word_only_where_both_are_his() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;

  rounds.pushes_are_taken();
  rounds.hear(OWNER, 1, OWNER, "the owner asks").await;
  rounds.working().await;
  rounds.hear(GROUP, 1, MEMBER, "a member adds").await;
  rounds.handed_over().await;

  assert!(rounds.owners_word(&asker(OWNER, OWNER), Some(1)).await);
  assert!(!rounds.owners_word(&asker(OWNER, GROUP), Some(1)).await);

  rounds.session.let_go();
}

#[tokio::test]
async fn words_the_working_round_took_join_the_record() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;

  rounds.pushes_are_taken();
  rounds.hear(GROUP, 1, MEMBER, "a member asks").await;
  rounds.working().await;

  assert_eq!(rounds.answering(), Some(Answering::of(GROUP).holding([MEMBER])));

  // A second member's words join the round that is working.
  rounds.hear(GROUP, 2, SECOND, "another member adds").await;
  until("the push into the working round", || {
    !rounds.standing.agency.pushes.lock().unwrap().is_empty()
  })
  .await;

  assert_eq!(rounds.answering(), Some(Answering::of(GROUP).holding([MEMBER, SECOND])));

  rounds.session.let_go();
}

#[tokio::test]
async fn another_rooms_senders_line_joins_the_working_rounds_record() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;

  rounds.pushes_are_taken();
  rounds.hear(OWNER, 1, OWNER, "the owner asks").await;
  rounds.working().await;

  assert_eq!(rounds.answering(), Some(Answering::of(OWNER).holding([OWNER])));

  rounds.hear(GROUP, 2, MEMBER, "a member adds").await;
  rounds.handed_over().await;

  assert_eq!(
    rounds.answering(),
    Some(Answering::of(OWNER).holding([OWNER, MEMBER])),
    "the other room's sender joins the working round's record as his words are handed to it"
  );

  rounds.session.let_go();
  rounds.settled().await;
}

#[tokio::test]
async fn another_person_s_words_are_recorded_as_they_are_handed_to_the_working_round() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;
  let held = rounds.pushes_are_held();

  rounds.pushes_are_taken();
  rounds.hear(GROUP, 1, MEMBER, "a member asks").await;
  rounds.working().await;

  rounds.hear(GROUP, 2, SECOND, "another member adds").await;
  rounds.handed_over().await;

  assert_eq!(
    rounds.answering(),
    Some(Answering::of(GROUP).holding([MEMBER, SECOND])),
    "the second member stands in the record the moment his words go to the round, while its push still waits"
  );

  held.notify_one();
  rounds.session.let_go();
}

#[tokio::test]
async fn a_relayed_line_is_recorded_as_it_is_handed_to_the_working_round() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;
  let held = rounds.pushes_are_held();

  rounds.pushes_are_taken();
  rounds.hear(OWNER, 1, OWNER, "the owner asks").await;
  rounds.working().await;

  assert_eq!(rounds.answering(), Some(Answering::of(OWNER).holding([OWNER])));

  // The word pushed in came out of another room, the way an answer's own relay queues one.
  rounds
    .instruct(
      OWNER,
      &fill_marks(
        &CHAT_ROUND.relay.answer,
        &[("chat", &GROUP.to_string()), ("answer", "what that room said")],
      ),
      Some(RELAY_SORT),
    )
    .await;
  rounds.handed_over().await;

  assert_eq!(
    rounds.answering(),
    Some(Answering::of(OWNER).holding([OWNER]).brought_in()),
    "the relayed line closes the round's record the moment it goes to the round, while its push still waits"
  );

  held.notify_one();
  rounds.session.let_go();
}

#[tokio::test]
async fn a_line_standing_under_no_sender_is_recorded_as_it_is_handed_to_the_working_round() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;
  let held = rounds.pushes_are_held();

  rounds.pushes_are_taken();
  rounds.hear(GROUP, 1, OWNER, "the owner asks").await;
  rounds.working().await;

  rounds.hear_no_sender(GROUP, 2, "a line the service filed in its own room").await;
  rounds.handed_over().await;

  assert_eq!(
    rounds.answering(),
    Some(Answering::of(GROUP).holding([OWNER]).unattributed()),
    "a word standing under no sender closes the round's record the moment it goes to the round, while its push \
     still waits"
  );

  held.notify_one();
  rounds.session.let_go();
}

#[tokio::test]
async fn words_a_working_round_refused_are_recorded_and_call_a_round_of_their_own() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;
  let held = rounds.pushes_are_held();

  // The round takes no push at all: every one of them comes back refused.
  *rounds.standing.agency.saying.lock().unwrap() = Some(Said::Refused);
  rounds.hear(GROUP, 1, MEMBER, "a member asks").await;
  rounds.working().await;

  rounds.hear(GROUP, 2, SECOND, "another member adds").await;
  rounds.handed_over().await;

  assert_eq!(
    rounds.answering(),
    Some(Answering::of(GROUP).holding([MEMBER, SECOND])),
    "the words stand in the record while they are handed to a round that is about to refuse them"
  );

  // Refused words are offered again at once, and an offer after the first is held by nothing.
  *rounds.standing.agency.held_pushes.lock().unwrap() = None;
  held.notify_one();
  rounds.session.let_go();
  until("the round the refused words open", || rounds.session.prompts().len() > 1).await;

  assert!(
    rounds.session.prompts()[1].contains("another member adds"),
    "a round that refused the words lost nothing of them: they go back and call a round of their own"
  );
}

#[tokio::test]
async fn a_round_that_failed_leaves_no_record() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).failing("the owner asks")).await;

  rounds.hear(OWNER, 1, OWNER, "the owner asks").await;
  until("the round's end", || rounds.runner.idle()).await;

  assert_eq!(rounds.answering(), None, "a round that ended failed recorded nothing after itself");
}

#[tokio::test]
async fn a_console_talk_is_recorded_as_the_speaker_s_own_words() {
  let rounds = Rounds::on(StandInSession::new(SESSION, ANSWER).holding_the_first()).await;
  let runner = rounds.runner.clone();
  let talk = tokio::spawn(async move {
    runner
      .default_answerer()
      .talk(&TalkRequest {
        head: vec![],
        messages: vec![],
        said: "what does this say".into(),
      })
      .await
  });

  rounds.working().await;

  assert_eq!(
    rounds.runner.default_answerer().answering(),
    Some(
      Answering::of(
        rounds.standing.receiver.administrators_private_rooms().await.first().copied().unwrap()
      )
      .holding([OWNER])
    ),
    "the talk is one person's own words in his own room"
  );

  rounds.session.let_go();
  talk.await.unwrap().unwrap();

  assert_eq!(rounds.runner.default_answerer().answering(), None);
}
