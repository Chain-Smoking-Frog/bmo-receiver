//! A spent usage window told in every room the agent answers (docs/voiced-notices.md, 「Rest and a run's fall」):
//! the line goes into the administrator's private room and into every other room the rest silences, once for the
//! window spent, with no session opened, no send started and no row queued, and into no room the rest's lines are
//! kept from. The window opening again is told in the rooms that heard it and still hear such lines, the
//! administrator's private room hearing it in the agent's voice instead.

use std::sync::Arc;

use bmo_chat_client::{ChatModeStanding, ChatVoice};
use bmo_receiver::chat::around::Around;
use bmo_receiver::chat::reply::{Voiceless, say_line_as};
use bmo_receiver::chat::restart::{lift_rest_if_due, resume_backlog_since};
use bmo_receiver::chat::runner::Runner;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::receiver::listening::{Standing as Held, listens};
use bmo_receiver::receiver::speech::NotSaid;
use bmo_receiver::receiver::wake::Waking;
use bmo_receiver::receiver::wake::rest::{held_since, tell_spent_rooms};
use bmo_receiver::receiver::{Context, Deployment, Inbound, Receiver, Room, rows};
use bmo_receiver::roads::archived::{self, archived};
use bmo_receiver::roads::avatar;
use bmo_receiver::roads::providers::read_only;
use receiver_codes::FixedLine;
use receiver_ports::agency::{Agent, Rest, RestKind};

use crate::integration::common::Scratch;
use crate::integration::common::helpers::{timings, until};
use crate::integration::common::session::{StandInSession, agent_says, no_stages};
use crate::integration::common::units::{
  ADDRESS, AGENT, OWNER, StandInChat, Standing, deployment, owned_by, registration, unrun,
};

/// An agent that is not the default answerer, and the account of the person who owns it.
const OTHER: &str = "agent-b";
const OTHERS_ACCOUNT: i64 = 96;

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

fn other() -> Agent {
  registration(OTHER, "Agent B", vec![OTHER], None)
}

fn room_of(chat_id: i64) -> Room {
  Room {
    identity: None,
    private_to: (chat_id == ADMINISTRATOR).then_some(OWNER),
    sealed: false,
  }
}

// A person's words as the chat road hands them.
fn said(chat_id: i64, message_id: i64, text: &str) -> Inbound {
  Inbound {
    chat_id,
    message_id,
    sender_id: Some(OWNER),
    sender_name: "tester".into(),
    sent_at: (1_760_000_000 + message_id) * 1_000,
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

// The record of a room an agent was kept from answering a person in.
fn held(chat_id: i64, agent: &str) -> String {
  format!(r#"{chat_id}:{agent}={{"stage":"held"}}"#)
}

/// The receiver over the stand-in units, every room of the test on the chat road, the agency resting for a usage
/// limit and no road of the agent's answering through it.
struct Spent {
  scratch: Scratch,
  _data: tempfile::TempDir,
  standing: Standing,
  chat: Arc<StandInChat>,
  session: Arc<StandInSession>,
}

impl Spent {
  async fn new() -> Self {
    Self::on(StandInSession::new("session-a", "Here.")).await
  }

  async fn on(session: StandInSession) -> Self {
    let scratch = Scratch::new().await;

    no_stages(scratch.db()).await;

    let data = tempfile::tempdir().unwrap();

    let chat = chatting();
    let standing =
      unrun(scratch.db(), DataRoot::new(data.path()), vec![chat.clone()], with_infrastructure());
    let session = Arc::new(session);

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
      chat,
      session,
    }
  }

  // The receiver's own wake and conversations over the rooms, the group naming the other agent beside the default
  // answerer.
  async fn waking(&mut self) -> Runner {
    self.standing.receiver = self.standing.receiver.clone().with_wake(Arc::new(Waking));

    let receiver = self.standing.receiver.clone();
    let runner = Runner::new(receiver.clone(), Arc::new(Around::new(receiver.clone())), timings(), AGENT);

    receiver.hold_runner(Arc::new(runner.clone()));
    // Each room's first launch is paced behind the last on the real clock; these rooms count as launched.
    receiver.launches().lock().await.rooms.extend([ADMINISTRATOR, GROUP]);
    self.with_the_other_agent(owned_by(other(), OTHERS_ACCOUNT)).await;

    runner
  }

  // The other agent registered as given and named beside the default answerer in the group, and the voice of the
  // person who owns an agent taken in both rooms.
  async fn with_the_other_agent(&self, other: Agent) {
    self.chat.moding(ChatVoice::HumanAvatar, ChatModeStanding::Active);

    for chat_id in [ADMINISTRATOR, GROUP] {
      avatar::set(self.scratch.db(), chat_id, true, 0).await.unwrap();
    }

    self
      .standing
      .agency
      .registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None), other]);
    self
      .scratch
      .run(
        r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2), ($1, $3)"#,
        vec![GROUP.into(), AGENT.into(), OTHER.into()],
      )
      .await;
  }

  async fn hears(&self, message: Inbound) {
    let room = room_of(message.chat_id);

    self.standing.receiver.message(&message, &Context::default(), room).await.unwrap();
  }

  // Every room and agent recorded as kept from answering, as `room:agent=record`.
  async fn unanswered(&self) -> Vec<String> {
    self
      .scratch
      .texts(
        r#"SELECT substr("key", 11) || '=' || "value" FROM "settings"
           WHERE "key" LIKE 'rest\_room:%' ESCAPE '\' ORDER BY "key""#,
      )
      .await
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

// A fixed line said as an agent other than the default answerer goes out in that agent's voice behind its name tag,
// and the room keeps it as that agent's.
#[tokio::test]
async fn a_line_said_as_an_agent_goes_out_and_is_kept_as_that_agents() {
  let spent = Spent::new().await;

  spent.with_the_other_agent(owned_by(other(), OTHERS_ACCOUNT)).await;

  let number = say_line_as(&spent.standing.receiver, OTHER, GROUP, &FixedLine::RestEnds).await.unwrap();
  let sent = spent.chat.sent();

  assert_eq!(sent.len(), 1, "{sent:?}");
  assert_eq!(
    (sent[0].mode, sent[0].account_id),
    (Some(ChatVoice::HumanAvatar), Some(OTHERS_ACCOUNT)),
    "the line goes in the account the agent speaks in"
  );
  assert!(
    sent[0].prefix.as_deref().is_some_and(|tag| tag.contains("Agent B")),
    "{:?}",
    sent[0].prefix
  );
  assert_eq!(
    spent
      .scratch
      .texts(
        r#"SELECT "message_id" || '|' || "agent_name" || '|' || ("line"::json->>'code') || '|' || "text"
           FROM "messages" WHERE "kind" = 'fixed-line'"#
      )
      .await,
    [format!("{}|{OTHER}|rest-ends|rest-ends in en", number.unwrap())]
  );
}

// An agent with no voice in the room says nothing there, in nobody else's account either.
#[tokio::test]
async fn a_line_said_as_an_agent_with_no_voice_in_the_room_is_not_said() {
  let spent = Spent::new().await;

  spent.with_the_other_agent(other()).await;

  let refused = say_line_as(&spent.standing.receiver, OTHER, GROUP, &FixedLine::RestEnds).await;

  assert!(
    matches!(
      refused,
      Err(NotSaid::Voiceless {
        why: Voiceless::NoOwner,
        ..
      })
    ),
    "{refused:?}"
  );
  assert!(spent.chat.sent().is_empty());
  assert!(spent.lines().await.is_empty());
}

// A line the road carried and the record could not keep was said: an error would have its caller say it again.
#[tokio::test]
async fn a_line_carried_and_not_kept_reads_as_said() {
  let spent = Spent::new().await;

  spent.with_the_other_agent(owned_by(other(), OTHERS_ACCOUNT)).await;

  let release = spent.chat.hold_next_send();
  let receiver = spent.standing.receiver.clone();
  let saying =
    tokio::spawn(async move { say_line_as(&receiver, OTHER, GROUP, &FixedLine::RestEnds).await });

  until("the send on its road", || spent.chat.holding_a_send()).await;
  spent.scratch.run(r#"ALTER TABLE "messages" RENAME TO "messages_away""#, vec![]).await;
  release.notify_one();

  let said = saying.await.unwrap();

  assert!(matches!(said, Ok(Some(_))), "{said:?}");
  assert_eq!(spent.chat.sent().len(), 1);
}

// The words that woke an agent whose road the rest closes record that room and that agent, and no other agent of
// the room.
#[tokio::test]
async fn a_persons_words_the_rest_holds_from_an_agent_record_that_room_and_agent() {
  let mut spent = Spent::new().await;

  spent.waking().await;
  spent.hears(said(GROUP, 1, "agent-b, are you there")).await;

  assert_eq!(spent.unanswered().await, [held(GROUP, OTHER)]);
  assert_eq!(held_since(&spent.standing.receiver).await.unwrap(), Some(said(GROUP, 1, "").sent_at));
}

// Another agent's words that call one the rest closes hold the backlog's moment, and record no room: no person
// waits there.
#[tokio::test]
async fn an_agents_words_the_rest_holds_from_another_record_no_room() {
  let mut spent = Spent::new().await;

  spent.waking().await;
  spent
    .scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via", "agent_name")
         VALUES ($1, 1, 7, 'Agent A', 1760000001000, 'agent-b, take this over', 'road-a', $2)"#,
      vec![GROUP.into(), AGENT.into()],
    )
    .await;
  spent.standing.receiver.filed(GROUP, 1, "road-a", room_of(GROUP)).await.unwrap();

  assert_eq!(
    held_since(&spent.standing.receiver).await.unwrap(),
    Some(1_760_000_001_000),
    "the words reached the rest's gate"
  );
  assert_eq!(spent.unanswered().await, Vec::<String>::new());
}

// A conversation the rest silences before its round records its room for the words it held, and not for a quiet
// instruction alone.
#[tokio::test]
async fn a_conversation_the_rest_silences_records_its_room_for_words_and_not_for_an_instruction() {
  let mut spent = Spent::new().await;
  let runner = spent.waking().await;
  let conversations = runner.of(AGENT);

  conversations
    .instruct(ADMINISTRATOR, "a quiet check".to_owned(), None, None, vec![])
    .await;
  until("the instruction's conversation closed", || runner.idle()).await;
  assert_eq!(spent.unanswered().await, Vec::<String>::new());

  conversations.wake(vec![said(GROUP, 1, "agent-a, are you there")], room_of(GROUP)).await;
  until("the words' conversation closed", || runner.idle()).await;
  assert_eq!(spent.unanswered().await, [held(GROUP, AGENT)]);
}

// Words that came while the receiver was down, under a rest that still stands as it starts, record their room.
#[tokio::test]
async fn words_a_restart_finds_unread_while_the_rest_stands_record_their_room() {
  let mut spent = Spent::new().await;
  let runner = spent.waking().await;

  spent
    .scratch
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
         VALUES ($1, 2, $2, 'tester', 1760000002000, 'agent-b, are you there', 'road-a')"#,
      vec![GROUP.into(), OWNER.into()],
    )
    .await;
  rows::set_last_read(spent.scratch.db(), GROUP, 1).await.unwrap();
  resume_backlog_since(&spent.standing.receiver, &runner, 0).await.unwrap();

  assert_eq!(spent.unanswered().await, [held(GROUP, OTHER)]);
}

// The round of a person's words, begun before the limit and working still.
async fn a_working_round() -> Spent {
  let session = StandInSession::new("session-a", "Here.").holding_the_first().failing("are you there");
  let mut spent = Spent::on(session).await;

  spent.waking().await;
  spent.opens();
  spent.hears(said(ADMINISTRATOR, 1, "are you there")).await;
  until("the round's send", || spent.session.working()).await;

  spent
}

// The limit reached while the round works, which ends it.
async fn cut_by_the_limit(spent: &Spent) {
  spent.standing.agency.at_rest(Rest {
    resting: true,
    until: Some(UNTIL),
    kind: Some(RestKind::Limit),
  });
  spent.session.let_go();
  until("the round's cut", || !spent.standing.heard.events("run-cut").is_empty()).await;
  assert_eq!(spent.standing.heard.events("run-cut")[0]["cut"], "rest");
}

#[tokio::test]
async fn a_round_the_limit_cut_before_it_spoke_records_its_room_and_holds_no_backlog_moment() {
  let spent = a_working_round().await;

  cut_by_the_limit(&spent).await;

  assert_eq!(spent.unanswered().await, [held(ADMINISTRATOR, AGENT)]);
  assert_eq!(held_since(&spent.standing.receiver).await.unwrap(), None);
}

#[tokio::test]
async fn a_round_the_limit_cut_after_it_spoke_records_no_room() {
  let spent = a_working_round().await;

  agent_says(&spent.standing.receiver, AGENT, ADMINISTRATOR, "road-a", "Here.").await;
  cut_by_the_limit(&spent).await;

  assert_eq!(spent.chat.sent().len(), 1, "the round answered in the room");
  assert_eq!(spent.unanswered().await, Vec::<String>::new());
}
