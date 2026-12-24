//! A lane that stands still with words waiting is taken up again by the watch, and one working at the agency is
//! left alone.

use std::sync::Arc;
use std::time::Duration;

use bmo_receiver::chat::around::Around;
use bmo_receiver::chat::conversation::Conversations;
use bmo_receiver::chat::instructions::{Addressed, Queued, queue, take_back};
use bmo_receiver::chat::lane::Lane;
use bmo_receiver::chat::runner::Runner;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::now_ms;
use bmo_receiver::receiver::Room;
use bmo_receiver::roads::own_program;
use receiver_policy::chat_round::CHAT_ROUND;
use sea_orm::{ConnectionTrait, TransactionTrait};

use crate::integration::common::Scratch;
use crate::integration::common::helpers::{said_in, timings, until, waiting_on_lock};
use crate::integration::common::session::StandInSession;
use crate::integration::common::units::{
  ADDRESS, AGENT, OWNER, StandInChat, deployment, registration, unrun, woken,
};

// A group room that keeps a program of its own, so its lane is not the one the service's clocks started on.
const OWN: i64 = -5;

struct OwnRoom {
  scratch: Scratch,
  _data: tempfile::TempDir,
  session: Arc<StandInSession>,
  runner: Runner,
}

impl OwnRoom {
  async fn new(session: StandInSession) -> Self {
    let scratch = Scratch::new().await;

    crate::integration::common::session::no_stages(scratch.db()).await;

    let data = tempfile::tempdir().unwrap();
    let chat = Arc::new(StandInChat::new("road-a").owners(OWNER).holding(&[OWN]));
    let standing = woken(unrun(scratch.db(), DataRoot::new(data.path()), vec![chat], deployment()));
    let session = Arc::new(session);
    let receiver = standing.receiver.clone();
    let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), timings(), AGENT);

    standing.agency.registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None)]);
    standing.agency.carrying_on(session.clone());
    receiver.hold_runner(Arc::new(runner.clone()));
    own_program::set(receiver.db(), OWN, true, 1).await.unwrap();

    Self {
      scratch,
      _data: data,
      session,
      runner,
    }
  }

  fn lane(&self) -> Conversations {
    self.runner.of(&Lane::own(AGENT, OWN).key())
  }

  // A message of the room's handed over and out of its queue.
  async fn hear(&self, message_id: i64, text: &str) {
    let message = said_in(OWN, message_id, text);
    let room = Room {
      identity: None,
      private_to: None,
      sealed: false,
    };

    bmo_receiver::receiver::Runner::hand(&self.runner, AGENT, &[], &message, room, false, false).await;
    until("the queue handing over", || self.lane().gathering(OWN).is_empty()).await;
  }

  // The watch looking twice, as far apart as the policy lets words stand.
  async fn watched_past_the_span(&self) {
    let now = now_ms();

    self.runner.take_up_stalled(now).await;
    self.runner.take_up_stalled(now + CHAT_ROUND.conversation.stalled_seconds * 1000).await;
  }
}

#[tokio::test]
async fn words_waiting_behind_a_round_that_never_ends_are_sent() {
  let room = OwnRoom::new(StandInSession::new("agent-a@room", "Answered.")).await;
  let held_back = room.scratch.db().begin().await.unwrap();

  held_back
    .execute_unprepared(r#"LOCK TABLE "instruction_rounds" IN EXCLUSIVE MODE"#)
    .await
    .unwrap();
  room.hear(1, "the first words").await;
  waiting_on_lock(&room.scratch, "instruction_rounds").await;
  room.hear(2, "the second words").await;
  assert_eq!(room.session.prompts().len(), 1);

  room.watched_past_the_span().await;

  until("the second words' send", || room.session.prompts().len() == 2).await;
  assert_eq!(room.session.answered(), vec![vec![1], vec![2]], "the first words are not asked again");
  held_back.rollback().await.unwrap();
  until("the rounds' end", || room.runner.idle()).await;
}

#[tokio::test]
async fn words_of_a_round_that_stalls_on_its_own_failure_are_asked_again() {
  let room =
    OwnRoom::new(StandInSession::new("agent-a@room", "Answered.").failing("the first words")).await;
  let held_back = room.scratch.db().begin().await.unwrap();

  held_back
    .execute_unprepared(r#"LOCK TABLE "instruction_rounds" IN EXCLUSIVE MODE"#)
    .await
    .unwrap();
  room.hear(1, "the first words").await;
  waiting_on_lock(&room.scratch, "instruction_rounds").await;

  room.watched_past_the_span().await;

  until("the words asked again", || room.session.prompts().len() == 2).await;
  assert_eq!(room.session.answered(), vec![vec![1], vec![1]]);
  held_back.rollback().await.unwrap();
  until("the rounds' end", || room.runner.idle()).await;
}

#[tokio::test]
async fn words_a_stalled_round_took_and_never_sent_are_sent_once() {
  let room = OwnRoom::new(StandInSession::new("agent-a@room", "Answered.")).await;
  let held_back = room.scratch.db().begin().await.unwrap();

  held_back
    .execute_unprepared(r#"LOCK TABLE "messages" IN ACCESS EXCLUSIVE MODE"#)
    .await
    .unwrap();
  room.hear(1, "the first words").await;
  waiting_on_lock(&room.scratch, "messages").await;

  room.watched_past_the_span().await;
  held_back.rollback().await.unwrap();

  until("the words' send", || !room.session.prompts().is_empty()).await;
  until("the rounds' end", || room.runner.idle()).await;
  assert_eq!(room.session.answered(), vec![vec![1]]);
}

// A round stands for good after its send, with nothing waiting behind it and its instruction carried.
#[tokio::test]
async fn a_round_standing_with_nothing_waiting_is_taken_up_and_its_carried_row_is_pending_again() {
  let room = OwnRoom::new(StandInSession::new("agent-a@room", "Answered.").holding_the_first()).await;
  let db = room.scratch.db();
  let id = queue(db, AGENT, OWN, "a check", &Queued::default()).await.unwrap();

  // Marked as handed, as the instruction pass marks the row it hands.
  db.execute_unprepared(&format!(r#"UPDATE "instructions" SET "handed_at" = 1 WHERE "id" = {id}"#))
    .await
    .unwrap();
  room.lane().instruct(OWN, "a check".to_owned(), Some(id), None, vec![]).await;
  until("the send", || room.session.working()).await;

  let held_back = db.begin().await.unwrap();

  held_back
    .execute_unprepared(r#"LOCK TABLE "instruction_rounds" IN EXCLUSIVE MODE"#)
    .await
    .unwrap();
  room.session.let_go();
  waiting_on_lock(&room.scratch, "instruction_rounds").await;

  room.watched_past_the_span().await;

  let pending = format!(
    r#"SELECT "restarts"::text FROM "instructions"
       WHERE "id" = {id} AND "handed_at" IS NULL AND "session" IS NULL AND "attempts" IS NULL"#
  );
  let waited = tokio::time::timeout(Duration::from_secs(20), async {
    while room.scratch.texts(&pending).await != ["1"] {
      tokio::time::sleep(Duration::from_millis(5)).await;
    }
  })
  .await;

  assert!(waited.is_ok(), "the carried row is not pending again");
  until("the round's end", || room.runner.idle()).await;
  held_back.rollback().await.unwrap();
}

// A live talk and the room's rounds share the agent and the room, and each may be working while the other stalls.
#[tokio::test]
async fn a_stalled_lane_takes_back_no_row_the_other_lane_was_handed() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let own = queue(db, AGENT, OWN, "a check", &Queued::default()).await.unwrap();
  let live = Queued {
    lane: Addressed::Live,
    ..Queued::default()
  };
  let talk = queue(db, AGENT, OWN, "said in the talk", &live).await.unwrap();

  db.execute_unprepared(r#"UPDATE "instructions" SET "handed_at" = 1"#).await.unwrap();

  assert_eq!(take_back(db, AGENT, Addressed::Room, OWN, &[], 1).await.unwrap(), [own]);
  assert_eq!(take_back(db, AGENT, Addressed::Live, OWN, &[], 1).await.unwrap(), [talk]);
}

#[tokio::test]
async fn a_send_working_at_the_agency_is_never_cut_and_its_words_are_answered_once() {
  let room = OwnRoom::new(StandInSession::new("agent-a@room", "Answered.").holding_the_first()).await;

  room.hear(1, "the first words").await;
  until("the send", || room.session.working()).await;
  room.hear(2, "the second words").await;

  room.watched_past_the_span().await;

  assert!(room.session.working());
  assert!(room.lane().in_round(OWN), "the working round was stopped");
  room.session.let_go();
  until("the rounds' end", || room.runner.idle() && !room.session.working()).await;

  let asked = room.session.prompts().join("\n");

  assert_eq!(asked.matches("the first words").count(), 1, "{asked}");
}
