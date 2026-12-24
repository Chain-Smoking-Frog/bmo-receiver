//! A spent usage window told in every room the agent answers (docs/voiced-notices.md, 「Rest and a run's fall」):
//! the line goes into the administrator's private room and into every other room the rest silences, once for the
//! window spent, with no session opened, no send started and no row queued, and into no room the rest's lines are
//! kept from. The window opening again is told in the rooms that heard it and still hear such lines, the
//! administrator's private room hearing it in the agent's voice instead.

use std::sync::Arc;

use bmo_chat_client::ChatVoice;
use bmo_receiver::chat::restart::lift_rest_if_due;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::receiver::listening::{Standing as Held, listens};
use bmo_receiver::receiver::wake::rest::tell_spent_rooms;
use bmo_receiver::receiver::{Deployment, Receiver, rows};
use bmo_receiver::roads::archived::{self, archived};
use bmo_receiver::roads::providers::read_only;
use receiver_ports::agency::{Rest, RestKind};

use crate::integration::common::Scratch;
use crate::integration::common::session::{StandInSession, no_stages};
use crate::integration::common::units::{
  AGENT, OWNER, StandInChat, Standing, deployment, registration, unrun,
};

/// The administrator's private room, where every notice that concerns the deployment as a whole stands.
const ADMINISTRATOR: i64 = OWNER;

/// A room the agent answers, on the chat road: it hears the line.
const GROUP: i64 = -182;

/// A room added and denied, kept for its record alone, where no agent is woken: it hears nothing.
const RECORD_ONLY: i64 = -183;

/// A room the receiver keeps a record of and does not listen to: it hears nothing.
const UNLISTENED: i64 = -184;

/// A room the owner archived: it hears nothing.
const ARCHIVED: i64 = -185;

/// A read-only room, which its chat service reads in the owner's own account and answers in nobody's: nothing
/// can be sent there, so it hears nothing.
const READ_ONLY: i64 = -186;

/// The infrastructure room, listened to, which hears nothing of the agent's own state: it hears nothing.
const INFRASTRUCTURE: i64 = -187;

/// Every room of the test, each held by the chat road, so a room told nothing is told nothing for its own
/// reason and not for want of a road.
const ROOMS: [i64; 6] = [GROUP, RECORD_ONLY, UNLISTENED, ARCHIVED, READ_ONLY, INFRASTRUCTURE];

/// The moment the spent window resets, as the agency answers it.
const UNTIL: i64 = 4_102_444_800;

// The one chat road the rooms stand on: it holds every room of the test, the owner's private room among them by
// his own, and reads the read-only room in the owner's own account alone, which is what makes that room read-only
// (docs/receiver.md, 「A read-only room」).
fn chatting() -> Arc<StandInChat> {
  Arc::new(
    StandInChat::new("road-a")
      .owners(OWNER)
      .holding(&ROOMS)
      .room_moding(READ_ONLY, &[ChatVoice::HumanReader]),
  )
}

// The deployment, with the infrastructure room named.
fn with_infrastructure() -> Deployment {
  Deployment {
    infra_room: Some(INFRASTRUCTURE),
    ..deployment()
  }
}

/// The receiver over the stand-in units, every room of the test on the chat road, the agency resting for a usage
/// limit and no road of the agent's answering through it.
struct Spent {
  scratch: Scratch,
  _data: tempfile::TempDir,
  standing: Standing,
  session: Arc<StandInSession>,
}

impl Spent {
  async fn new() -> Self {
    let scratch = Scratch::new().await;

    no_stages(scratch.db()).await;

    let data = tempfile::tempdir().unwrap();

    let standing = unrun(scratch.db(), DataRoot::new(data.path()), vec![chatting()], with_infrastructure());
    let session = Arc::new(StandInSession::new("session-a", "Here."));

    standing.agency.registering(vec![registration(AGENT, "Agent A", vec![AGENT], None)]);
    standing.agency.carrying_on(session.clone());
    // The one road the rooms are answered on is closed by the rest: the agency answers that none takes a send.
    standing.agency.answering_on_their_roads(vec![]);
    standing.agency.at_rest(Rest {
      resting: true,
      until: Some(UNTIL),
      kind: Some(RestKind::Limit),
    });

    // The rooms the receiver listens to: the group by the owner's allowing, the archived and the read-only one
    // the same way. The record-only room is added and denied, so it is kept and never answered, and the unlistened
    // room has a record and nothing else.
    for chat_id in [GROUP, ARCHIVED, READ_ONLY, INFRASTRUCTURE] {
      rows::allow_chat(scratch.db(), chat_id).await.unwrap();
    }

    scratch
      .run(
        r#"INSERT INTO "added_rooms" ("chat_id", "added_at") VALUES ($1, 1)"#,
        vec![RECORD_ONLY.into()],
      )
      .await;
    rows::deny_chat(scratch.db(), RECORD_ONLY).await.unwrap();
    scratch
      .run(
        r#"INSERT INTO "room_archives" ("chat_id", "archived_at", "archived_by") VALUES ($1, 1, 'owner')"#,
        vec![ARCHIVED.into()],
      )
      .await;
    scratch.message(UNLISTENED, 1, OWNER).await;

    Spent {
      scratch,
      _data: data,
      standing,
      session,
    }
  }

  // The rest's pass, as its loop runs it on the rest policy's clock.
  async fn pass(&self) {
    self.pass_for(&self.standing.receiver).await;
  }

  async fn pass_for(&self, receiver: &Receiver) {
    lift_rest_if_due(receiver).await.unwrap();
  }

  // The agency answering again, as the window opens.
  fn opens(&self) {
    self.standing.agency.at_rest(Rest {
      resting: false,
      until: None,
      kind: None,
    });
  }

  // The receiver a restart stands up again over the same store, its only memory of what was told.
  fn restarted(&self) -> Standing {
    let standing = unrun(
      self.scratch.db(),
      DataRoot::new(self._data.path()),
      vec![chatting()],
      with_infrastructure(),
    );

    standing.agency.registering(vec![registration(AGENT, "Agent A", vec![AGENT], None)]);
    standing.agency.carrying_on(self.session.clone());
    standing.agency.answering_on_their_roads(vec![]);
    standing.agency.at_rest(self.standing.agency.rest.lock().unwrap().clone());

    standing
  }

  // Every fixed line the record holds, as `room|code|text`, in the order they were said.
  async fn lines(&self) -> Vec<String> {
    self
      .scratch
      .texts(
        r#"SELECT "chat_id" || '|' || ("line"::json->>'code') || '|' || "text" FROM "messages"
           WHERE "kind" = 'fixed-line' ORDER BY "rowid""#,
      )
      .await
  }

  // Each room told nothing is told nothing for its own reason, read off the receiver's own judgements rather
  // than taken from its silence.
  async fn each_untold_room_for_its_own_reason(&self) {
    let db = self.scratch.db();

    let record_only = Held::of(db, RECORD_ONLY).await.unwrap();

    assert!(
      record_only.added && record_only.denied,
      "the record-only room is added and denied, kept for its record alone, so no agent is woken there"
    );
    assert!(!listens(db, UNLISTENED).await.unwrap(), "the unlistened room is not listened to");
    assert!(archived(db, ARCHIVED).await.unwrap().is_some(), "the archived room is archived");
    assert!(
      read_only(db, self.standing.receiver.roads(), READ_ONLY).await.unwrap(),
      "the read-only room is read-only, so nothing can be sent into it"
    );
  }

  // Whether no model was asked anywhere on the road: no session opened, no send started, no row queued for an
  // agent's session, and no round run.
  async fn no_model_asked(&self) {
    assert!(
      self.session.starts.lock().unwrap().is_empty(),
      "no session was opened: {:?}",
      self.session.starts.lock().unwrap()
    );
    assert!(
      self.session.sends.lock().unwrap().is_empty(),
      "no send was started on a session: {} sends",
      self.session.sends.lock().unwrap().len()
    );
    assert!(self.session.prompts().is_empty(), "no prompt was written");
    assert_eq!(self.session.rooms(), Vec::<Option<i64>>::new(), "no round answered in a room");
    assert_eq!(
      self.scratch.count(r#"SELECT COUNT(*) FROM "instructions""#, vec![]).await,
      0,
      "no instruction row was queued, so no supervisor was woken"
    );
    assert!(self.standing.agency.pushes.lock().unwrap().is_empty(), "nothing was pushed into a send");
    assert!(self.standing.waking.woken().is_empty(), "nobody was woken");
  }
}

// The line goes into the administrator's private room and into every other room the rest silences, from the code
// and the language pack's words, and nowhere else; and the whole road asks no model: no session is opened, no send
// is started, no row is queued and nobody is woken.
#[tokio::test]
async fn a_spent_window_is_told_in_every_room_the_agent_answers_with_no_model_asked() {
  let spent = Spent::new().await;

  spent.pass().await;

  assert_eq!(
    spent.lines().await,
    [
      format!("{ADMINISTRATOR}|rest-begins|rest-begins in en"),
      format!("{GROUP}|rest-begins|rest-begins in en"),
    ],
    "the administrator's private room and the room the agent answers, and none of the room kept for its record \
     alone, the room the receiver does not listen to, the archived room, the read-only room and the \
     infrastructure room"
  );
  spent.each_untold_room_for_its_own_reason().await;
  spent.no_model_asked().await;
}

// The line is said once for one spent window: the pass coming round again, and a restart whose only memory is
// the store, tell no room a second time, and a room switched off is told nothing at all.
#[tokio::test]
async fn one_spent_window_is_told_once_however_often_the_pass_runs_or_the_service_restarts() {
  let spent = Spent::new().await;

  rows::set_notice(spent.scratch.db(), GROUP, "rest", false).await.unwrap();
  spent.pass().await;

  assert_eq!(spent.lines().await, [format!("{ADMINISTRATOR}|rest-begins|rest-begins in en")]);

  spent.pass().await;

  let restarted = spent.restarted();

  spent.pass_for(&restarted.receiver).await;

  assert_eq!(
    spent.lines().await,
    [format!("{ADMINISTRATOR}|rest-begins|rest-begins in en")],
    "the administrator's room was told once, and the room switched off not at all"
  );
  // The room switched off is marked nothing, so throwing the switch on has the next pass tell it, once.
  rows::set_notice(spent.scratch.db(), GROUP, "rest", true).await.unwrap();
  spent.pass().await;
  spent.pass().await;

  assert_eq!(
    spent.lines().await,
    [
      format!("{ADMINISTRATOR}|rest-begins|rest-begins in en"),
      format!("{GROUP}|rest-begins|rest-begins in en"),
    ]
  );
  spent.no_model_asked().await;
}

// The window opening again is told in the rooms that heard it spent and in no other: the fixed line in each of
// them, and in the administrator's private room the agent's own voice, the one round the lifting costs. A second pass
// tells nobody again.
#[tokio::test]
async fn the_window_opening_again_is_told_where_it_was_spent_and_voiced_in_the_administrators_room() {
  let spent = Spent::new().await;

  spent.pass().await;
  spent.opens();
  spent.pass().await;

  assert_eq!(
    spent.lines().await,
    [
      format!("{ADMINISTRATOR}|rest-begins|rest-begins in en"),
      format!("{GROUP}|rest-begins|rest-begins in en"),
      format!("{GROUP}|rest-ends|rest-ends in en"),
    ],
    "the room that heard the limit hears its lifting, and the administrator's room hears no fixed line"
  );
  assert_eq!(
    spent
      .scratch
      .texts(r#"SELECT "chat_id" || '|' || "kind" FROM "instructions" ORDER BY "id""#)
      .await,
    [format!("{ADMINISTRATOR}|rest-lifted")],
    "the administrator's room owes one voiced notice, and no other room owes any"
  );

  spent.pass().await;

  assert_eq!(spent.lines().await.len(), 3, "nothing is told again once the marks are gone");
  assert_eq!(
    spent.scratch.count(r#"SELECT COUNT(*) FROM "instructions""#, vec![]).await,
    1,
    "and no second notice is queued"
  );
}

// The agency's event and the rest's pass come together: each room still hears the line once.
#[tokio::test]
async fn an_event_heard_while_the_pass_runs_tells_no_room_twice() {
  let spent = Spent::new().await;

  let (_, heard) = tokio::join!(spent.pass(), tell_spent_rooms(&spent.standing.receiver));

  heard.unwrap();
  assert_eq!(
    spent.lines().await,
    [
      format!("{ADMINISTRATOR}|rest-begins|rest-begins in en"),
      format!("{GROUP}|rest-begins|rest-begins in en"),
    ]
  );
}

// A room that heard the limit and was archived or denied while it stood hears no lifting, and its mark goes with
// the others, so opening the room again later brings no late line.
#[tokio::test]
async fn a_room_archived_or_denied_while_the_window_was_spent_hears_no_lifting() {
  let spent = Spent::new().await;
  let db = spent.scratch.db();

  rows::allow_chat(db, UNLISTENED).await.unwrap();
  spent.pass().await;
  assert_eq!(
    spent.lines().await.len(),
    3,
    "the administrator's room and both rooms listened to are told"
  );

  archived::set(db, GROUP, "owner", true, 1).await.unwrap();
  rows::deny_chat(db, UNLISTENED).await.unwrap();
  spent.opens();
  spent.pass().await;
  archived::set(db, GROUP, "owner", false, 1).await.unwrap();
  rows::allow_chat(db, UNLISTENED).await.unwrap();
  spent.pass().await;

  assert!(
    spent.lines().await.iter().all(|line| line.contains("|rest-begins|")),
    "no room hears the lifting's line"
  );
}
