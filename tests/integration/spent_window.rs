//! A usage limit told in the rooms (docs/voiced-notices.md, 「Rest and a run's fall」): in the administrator's private
//! room, and in each room where it kept an agent from answering a person, by that agent. A refused login is told
//! nowhere as a limit. A line is said once however often the limit lifts and falls again, a send that may have
//! arrived is not made again, one that surely did not is made again after a wait, and nothing else the service does
//! waits for a send. The lifting is told where the limit was, in the administrator's private room in the agent's
//! own voice.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bmo_chat_client::{ChatCapability, ChatModeStanding, ChatVoice, ErrorCode};
use bmo_receiver::chat::around::Around;
use bmo_receiver::chat::conversation::BoxFuture;
use bmo_receiver::chat::instructions::{Addressed, Destination, Rooms, deliver_pending};
use bmo_receiver::chat::reply::{Voiceless, ready_line_as};
use bmo_receiver::chat::restart::{lift_rest_if_due, resume_backlog_since};
use bmo_receiver::chat::runner::Runner;
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::hearing::Hearer;
use bmo_receiver::listings::{Asked, Spans};
use bmo_receiver::receiver::listening::{Standing as Held, listens};
use bmo_receiver::receiver::speech::NotSaid;
use bmo_receiver::receiver::wake::rest::{NOTICE, RESTING, Rests, held_since, note_held, pass};
use bmo_receiver::receiver::wake::{Waking, agents};
use bmo_receiver::receiver::{Context, Deployment, Inbound, Receiver, Room, rows};
use bmo_receiver::roads::Roads;
use bmo_receiver::roads::archived::{self, archived};
use bmo_receiver::roads::avatar;
use bmo_receiver::roads::providers::read_only;
use receiver_codes::FixedLine;
use receiver_policy::fixed_lines::FIXED_LINES;
use receiver_policy::rest::REST;
use receiver_ports::agency::{Agent, Event, Rest, RestKind};
use receiver_ports::chat::ChatServices;
use receiver_ports::gate::SituationEvent;
use serde_json::json;

use crate::integration::common::Scratch;
use crate::integration::common::helpers::{member, timings, until};
use crate::integration::common::session::{StandInSession, agent_says, no_stages};
use crate::integration::common::units::{
  ADDRESS, AGENT, OWNER, StandInChat, Standing, deployment, owned_by, registration, unrun, unrun_over,
};

/// An agent that is not the default answerer, and the account of the person who owns it.
const OTHER: &str = "agent-b";
const OTHERS_ACCOUNT: i64 = 96;

/// The administrator's private room, where every notice that concerns the deployment as a whole stands.
const ADMINISTRATOR: i64 = OWNER;

/// A group room, on the chat road.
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

/// The private room of the person who owns the other agent, who is no administrator.
const PERSONS: i64 = -188;

/// A group room on a second chat service, where a test stands one.
const ELSEWHERE: i64 = -189;

/// Every room of the test, each held by the chat road, so a room told nothing is told nothing for its own
/// reason and not for want of a road.
const ROOMS: [i64; 6] = [GROUP, RECORD_ONLY, UNLISTENED, ARCHIVED, READ_ONLY, INFRASTRUCTURE];

/// The moment the spent window resets, as the agency answers it.
const UNTIL: i64 = 4_102_444_800;

/// The moment the first pass of a test runs at, in epoch milliseconds, and a minute of its clock.
const NOW: i64 = 1_800_000_000_000;
const MINUTE: i64 = 60_000;

/// The answers that leave unknown whether a send went.
const UNKNOWN: [(u16, Option<ErrorCode>); 3] =
  [(500, Some(ErrorCode::Failed)), (502, Some(ErrorCode::UpstreamFailed)), (502, None)];

/// Longer than anything that waits for no send takes; only a test that fails waits it out.
const PATIENCE: Duration = Duration::from_secs(20);

// The one chat road the rooms stand on: it holds every room of the test, the owner's private room among them by
// his own, and reads the read-only room in the owner's own account alone, which is what makes that room read-only
// (docs/receiver.md, 「A read-only room」).
fn chatting() -> Arc<StandInChat> {
  Arc::new(
    StandInChat::new("road-a")
      .owners(OWNER)
      .holding(&ROOMS)
      .privating(PERSONS, OTHERS_ACCOUNT)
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

// Roads that ask a chat service anew each time, wait a moment for it, and pass one that is silent by for `silent`.
fn anew(chats: ChatServices, silent: Duration) -> Roads {
  Roads::keeping_for(chats, Duration::ZERO)
    .waiting_within(Duration::from_millis(50))
    .passing_by_for(silent)
}

fn other() -> Agent {
  registration(OTHER, "Agent B", vec![OTHER], None)
}

// The agent holding an account of its own on the chat road.
fn with_account(mut agent: Agent, number: i64) -> Agent {
  agent
    .row
    .insert("accounts".to_owned(), json!([{ "service": "road-a", "number": number.to_string() }]));
  agent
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

// A line made ready and said as an agent, as the telling does.
async fn say_line_as(
  receiver: &Receiver,
  agent: &str,
  chat_id: i64,
  line: &FixedLine,
) -> Result<Option<i64>, NotSaid> {
  match ready_line_as(&receiver.strictly(), agent, chat_id, line).await? {
    Some(ready) => ready.say(receiver).await,
    None => Ok(None),
  }
}

// The record of a room an agent was kept from answering a person in.
fn held(chat_id: i64, agent: &str) -> String {
  format!(r#"{chat_id}:{agent}={{"stage":"held","tries":0}}"#)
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
    Self::beside(session, vec![]).await
  }

  // The same with further chat services standing beside the one that holds the rooms.
  async fn beside(session: StandInSession, others: Vec<Arc<StandInChat>>) -> Self {
    Self::over(session, others, Roads::new).await
  }

  // The same with every answer of a chat service asked anew, and one that does not come passed by for `silent`.
  async fn asking_anew(others: Vec<Arc<StandInChat>>, silent: Duration) -> Self {
    Self::over(StandInSession::new("session-a", "Here."), others, move |chats| anew(chats, silent)).await
  }

  async fn over(
    session: StandInSession,
    others: Vec<Arc<StandInChat>>,
    roads: impl FnOnce(ChatServices) -> Roads,
  ) -> Self {
    let scratch = Scratch::new().await;

    no_stages(scratch.db()).await;

    let data = tempfile::tempdir().unwrap();

    let chat = chatting();
    let chats = [vec![chat.clone()], others].concat();
    let standing =
      unrun_over(scratch.db(), DataRoot::new(data.path()), chats, with_infrastructure(), roads);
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

    let mut spent = Spent {
      scratch,
      _data: data,
      standing,
      chat,
      session,
    };

    spent.waiting_each_out();
    spent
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

  // A message a chat service hands over, its room as the service answers of it at that moment.
  async fn hears_as_read(&self, message: Inbound) {
    let receiver = &self.standing.receiver;
    let room = receiver.roads().room_facts(message.chat_id).await.unwrap();

    receiver.message(&message, &Context::default(), room).await.unwrap();
  }

  // The room naming these agents and no other.
  async fn naming(&self, room: i64, agents: &[&str]) {
    self
      .scratch
      .run(r#"DELETE FROM "room_supervisors" WHERE "chat_id" = $1"#, vec![room.into()])
      .await;

    for agent in agents {
      self
        .scratch
        .run(
          r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2)"#,
          vec![room.into(), (*agent).into()],
        )
        .await;
    }
  }

  // Each listing of a room's members asked anew.
  fn keeping_no_listing(&mut self) {
    let span = Duration::from_millis(1);

    self.standing.receiver = self.standing.receiver.clone().keeping_listings_for(Spans {
      members: span,
      pages: span,
      ask: Duration::from_secs(5),
      wait: Duration::from_secs(5),
      first: Duration::from_secs(5),
      failed: span,
      stale: Duration::from_secs(600),
    });
  }

  // The room's members listed as these.
  async fn lists(&self, room: i64, members: &[i64]) {
    tokio::time::timeout(PATIENCE, async {
      while !agents::room_members(&self.standing.receiver, room, Asked::By("the test"))
        .await
        .unwrap()
        .is_some_and(|(_, listed)| listed == members)
      {
        tokio::time::sleep(Duration::from_millis(5)).await;
      }
    })
    .await
    .unwrap_or_else(|_| panic!("the members were never listed as {members:?}"));
  }

  // The lines of the limit and its lifting said in the room, as `agent|code`, in the order said.
  async fn lines_in(&self, room: i64) -> Vec<String> {
    let room = format!("{room}|");

    self
      .lines()
      .await
      .iter()
      .filter_map(|line| line.strip_prefix(&room).map(str::to_owned))
      .collect()
  }

  // The limit lifted from `now` on, its lifting due ten minutes later: that moment.
  async fn lifts(&self, now: i64) -> i64 {
    self.opens();
    self.pass(now).await;

    now + 10 * MINUTE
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

  // The receiver waiting a moment alone for one line's send.
  fn waiting_a_moment(&mut self) {
    self.standing.receiver = self.standing.receiver.clone().saying_rest_within(Duration::from_millis(20));
  }

  // The receiver waiting for each line's send as long as a test may take.
  fn waiting_each_out(&mut self) {
    self.standing.receiver = self.standing.receiver.clone().saying_rest_within(PATIENCE);
  }

  // The records of the rooms told, read until they are the ones given.
  async fn comes_to(&self, records: &[String]) {
    tokio::time::timeout(PATIENCE, async {
      while self.unanswered().await != records {
        tokio::time::sleep(Duration::from_millis(5)).await;
      }
    })
    .await
    .unwrap_or_else(|_| panic!("the records never came to {records:?}"));
  }

  // One pass of the telling at the moment given.
  async fn pass(&self, now: i64) {
    pass(&self.standing.receiver, now).await.unwrap();
  }

  // The agency's word of a rest, heard as its stream hands it: it returns once the next word could be handed.
  async fn hears_of(&self, kind: &str, until: i64) {
    let event = Event {
      kind: RESTING.to_owned(),
      data: json!({ "account": "account-a", "kind": kind, "until": until, "notice": "resting" }),
      ..Event::default()
    };

    tokio::time::timeout(PATIENCE, Rests::new(self.standing.receiver.clone()).hear(&event))
      .await
      .expect("the next event waits for no send");
  }

  // The deployment resting for a usage limit, which the agency publishes.
  async fn spends(&self) {
    self.rests();
    self.hears_of("limit", UNTIL).await;
  }

  // The deployment resting for what the agency answers as a limit, which it does for a refused login too.
  fn rests(&self) {
    self.standing.agency.at_rest(Rest {
      resting: true,
      until: Some(UNTIL),
      kind: Some(RestKind::Limit),
    });
    self.standing.agency.answering_on_their_roads(vec![]);
  }

  // A pass run beside the test, for the ones a send holds.
  fn passing(&self, now: i64) -> tokio::task::JoinHandle<()> {
    let receiver = self.standing.receiver.clone();

    tokio::spawn(async move { pass(&receiver, now).await.unwrap() })
  }

  // The line of the limit or its lifting that the other agent said in the group, by code, in the order said.
  async fn group_lines(&self) -> Vec<String> {
    let group = format!("{GROUP}|{OTHER}|");

    self
      .lines()
      .await
      .iter()
      .filter_map(|line| line.strip_prefix(&group).map(str::to_owned))
      .collect()
  }

  // Every notice waiting for an agent's session, as `room|agent|kind`.
  async fn notices(&self) -> Vec<String> {
    self
      .scratch
      .texts(r#"SELECT "chat_id" || '|' || "agent" || '|' || "kind" FROM "instructions" ORDER BY "id""#)
      .await
  }

  fn sends_offered(&self) -> usize {
    self.chat.sends_offered.load(Ordering::SeqCst)
  }

  // The agency answering again, as the window opens.
  fn opens(&self) {
    self.standing.agency.at_rest(Rest {
      resting: false,
      until: None,
      kind: None,
    });
    self.standing.agency.answering_on_their_roads(vec![AGENT.to_owned(), OTHER.to_owned()]);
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

  // The same over the same chat service, asked anew each time, both agents registered and their roads open.
  fn restarted_asking_anew(&self) -> Standing {
    let standing = unrun_over(
      self.scratch.db(),
      DataRoot::new(self._data.path()),
      vec![self.chat.clone()],
      with_infrastructure(),
      |chats| anew(chats, Duration::ZERO),
    );

    standing.agency.registering(vec![
      registration(AGENT, "Agent A", vec![ADDRESS], None),
      owned_by(other(), OTHERS_ACCOUNT),
    ]);
    standing.agency.answering_on_their_roads(vec![AGENT.to_owned(), OTHER.to_owned()]);
    standing.agency.at_rest(self.standing.agency.rest.lock().unwrap().clone());

    standing
  }

  // What the group's chat service was sent for it.
  fn sent_to_the_group(&self) -> usize {
    self.chat.sent().iter().filter(|sent| sent.room_id == GROUP).count()
  }

  // The road each line of the group went out on.
  async fn group_roads(&self) -> Vec<String> {
    self
      .scratch
      .texts(&format!(
        r#"SELECT "via" FROM "messages" WHERE "kind" = 'fixed-line' AND "chat_id" = {GROUP} ORDER BY "rowid""#
      ))
      .await
  }

  // The record of the other agent in the group.
  async fn record_of_the_group(&self) -> Option<String> {
    let group = format!("{GROUP}:{OTHER}=");

    self
      .unanswered()
      .await
      .iter()
      .find_map(|record| record.strip_prefix(&group).map(str::to_owned))
  }

  // A pass each minute from `at` for forty minutes, the chain of the other agent's account unread, then read again: the
  // group's record stands as it was throughout, and the chain is asked for the line at growing waits.
  async fn pass_with_the_chain_unread(&self, at: i64) {
    let owed = self.record_of_the_group().await;
    let told = self.group_lines().await;
    let mut asked_at = vec![];

    self.standing.web.narrowing(OTHERS_ACCOUNT, None);

    for minute in 0..40 {
      let before = self.standing.web.chains_asked.load(Ordering::SeqCst);

      self.pass(at + minute * MINUTE).await;
      assert_eq!(self.record_of_the_group().await, owed, "after {minute} minutes");

      if self.standing.web.chains_asked.load(Ordering::SeqCst) > before {
        asked_at.push(minute);
      }
    }

    assert_eq!(asked_at, [0, 1, 3, 7, 15, 31]);
    assert_eq!(self.group_lines().await, told);
    self.standing.web.narrowing(OTHERS_ACCOUNT, Some(&["road-a"]));
  }

  // The group's line due from `at`, its service silent for longer than the policy tries a send and then falling silent
  // at each further question of the room, until a pass sends the line: the record stands as it was up to there. The
  // moment of that pass.
  async fn says_once_read(&self, at: i64) -> i64 {
    let owed = self.record_of_the_group().await;
    let (told, sent) = (self.group_lines().await, self.sent_to_the_group());
    let mut now = at;

    self.chat.hush();

    for _ in 0..=REST.say_tries {
      self.pass(now).await;
      assert_eq!(self.record_of_the_group().await, owed);
      now += 16 * MINUTE;
    }

    for questions in 0..100 {
      self.chat.unhush();
      self.chat.hush_after(GROUP, questions);
      self.pass(now).await;

      let said = self.group_lines().await.len() - told.len();

      assert!(
        self.group_roads().await.iter().all(|road| road == "road-a"),
        "the line stands on the record alone, the service silent after {questions} questions"
      );

      if said > 0 {
        self.chat.unhush();
        self.pass(now + 16 * MINUTE).await;
        assert_eq!(self.sent_to_the_group() - sent, 1);

        return now;
      }

      assert_eq!(self.record_of_the_group().await, owed, "silent after {questions} questions");
      now += 16 * MINUTE;
    }

    panic!("the line never went out");
  }

  // Every fixed line the record holds, as `room|agent|code`, room by room in the order they were said.
  async fn lines(&self) -> Vec<String> {
    self
      .scratch
      .texts(
        r#"SELECT "chat_id" || '|' || "agent_name" || '|' || ("line"::json->>'code') FROM "messages"
           WHERE "kind" = 'fixed-line' ORDER BY "chat_id", "rowid""#,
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

// A line of the administrator's private room and one of the group, as `lines` answers them.
fn in_private(agent: &str, code: &str) -> String {
  format!("{ADMINISTRATOR}|{agent}|{code}")
}

fn in_group(agent: &str, code: &str) -> String {
  format!("{GROUP}|{agent}|{code}")
}

// The limit is told in the administrator's private room whether or not anyone spoke there, and in no room where
// nobody spoke, by asking no model.
#[tokio::test]
async fn a_limit_is_told_the_administrator_and_no_room_nobody_spoke_in() {
  let spent = Spent::new().await;

  spent.spends().await;
  spent.pass(NOW).await;

  assert_eq!(spent.lines().await, [in_private(AGENT, "rest-begins")]);
  spent.no_model_asked().await;
}

// A person's words in a room no agent answers leave nobody waiting, so that room is told nothing.
#[tokio::test]
async fn a_room_no_agent_answers_is_told_nothing_whoever_speaks_there() {
  let mut spent = Spent::new().await;

  spent.waking().await;
  rows::allow_chat(spent.scratch.db(), UNLISTENED).await.unwrap();
  spent.spends().await;
  spent.hears(said(UNLISTENED, 2, "agent-a, are you there")).await;
  spent.pass(NOW).await;

  assert_eq!(spent.lines().await, [in_private(AGENT, "rest-begins")]);
}

// A room that left a person unanswered and may hear no such line by the time it is told: kept for its record
// alone, archived, read-only, or the infrastructure room.
#[tokio::test]
async fn a_room_the_rests_lines_are_kept_from_is_told_nothing() {
  let spent = Spent::new().await;

  for chat_id in [RECORD_ONLY, UNLISTENED, ARCHIVED, READ_ONLY, INFRASTRUCTURE] {
    note_held(&spent.standing.receiver, AGENT, chat_id, &[said(chat_id, 2, "are you there")]).await;
  }

  assert_eq!(spent.unanswered().await.len(), 5);
  spent.spends().await;
  spent.pass(NOW).await;

  assert_eq!(spent.lines().await, [in_private(AGENT, "rest-begins")]);
  spent.each_untold_room_for_its_own_reason().await;
}

// Of two agents in a room, the one a person called and the rest kept from answering says so, in its own name.
#[tokio::test]
async fn the_agent_kept_from_answering_says_so_and_not_the_other() {
  let mut spent = Spent::new().await;

  spent.waking().await;
  spent.spends().await;
  spent.hears(said(GROUP, 1, "agent-b, are you there")).await;
  spent.pass(NOW).await;

  assert_eq!(spent.lines().await, [in_group(OTHER, "rest-begins"), in_private(AGENT, "rest-begins")]);
}

// The agent a person called answers on a road the rest does not close, so the room is told nothing of the one it
// does.
#[tokio::test]
async fn a_room_whose_called_agent_answers_is_told_nothing() {
  let mut spent = Spent::new().await;
  let runner = spent.waking().await;

  spent.spends().await;
  spent.standing.agency.answering_on_their_roads(vec![OTHER.to_owned()]);
  spent.hears(said(GROUP, 1, "agent-b, are you there")).await;
  until("the round's end", || runner.idle() && !spent.session.prompts().is_empty()).await;
  spent.pass(NOW).await;

  assert_eq!(spent.lines().await, [in_private(AGENT, "rest-begins")]);
}

// A person's own agent, called by name into a room that does not name it, says that it cannot answer there.
#[tokio::test]
async fn an_agent_called_into_a_room_that_does_not_name_it_says_so() {
  let mut spent = Spent::new().await;

  spent.waking().await;
  spent.standing.web.linking(OTHERS_ACCOUNT, OTHERS_ACCOUNT.to_string());
  spent
    .scratch
    .run(r#"DELETE FROM "room_supervisors" WHERE "supervisor" = $1"#, vec![OTHER.into()])
    .await;
  spent.spends().await;
  spent
    .hears(Inbound {
      sender_id: Some(OTHERS_ACCOUNT),
      ..said(GROUP, 1, "agent-b, are you there")
    })
    .await;
  spent.pass(NOW).await;

  assert!(
    spent.lines().await.contains(&in_group(OTHER, "rest-begins")),
    "{:?}",
    spent.lines().await
  );
}

// An agent called by name into a room and bound to another before it was told says nothing where it was called, and
// its record goes.
#[tokio::test]
async fn an_agent_bound_to_another_room_after_it_was_called_says_nothing_there() {
  let mut spent = Spent::new().await;

  spent.waking().await;
  spent.standing.web.linking(OTHERS_ACCOUNT, OTHERS_ACCOUNT.to_string());
  spent
    .scratch
    .run(r#"DELETE FROM "room_supervisors" WHERE "supervisor" = $1"#, vec![OTHER.into()])
    .await;
  spent.spends().await;
  spent
    .hears(Inbound {
      sender_id: Some(OTHERS_ACCOUNT),
      ..said(GROUP, 1, "agent-b, are you there")
    })
    .await;
  assert_eq!(
    spent.unanswered().await.len(),
    1,
    "the call was recorded: {:?}",
    spent.unanswered().await
  );

  let mut bound = owned_by(other(), OTHERS_ACCOUNT);

  bound.row.insert("boundRoom".to_owned(), json!(UNLISTENED));
  spent
    .standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None), bound]);
  spent.pass(NOW).await;

  assert_eq!(spent.lines().await, [in_private(AGENT, "rest-begins")]);
  assert!(
    !spent.unanswered().await.iter().any(|record| record.starts_with(&GROUP.to_string())),
    "{:?}",
    spent.unanswered().await
  );
}

// An agent taken out of the room before it was told speaks there no more, and its record goes.
#[tokio::test]
async fn an_agent_that_answers_the_room_no_more_says_nothing_there() {
  let mut spent = Spent::new().await;

  spent.waking().await;
  spent.spends().await;
  spent.hears(said(GROUP, 1, "agent-b, are you there")).await;
  spent
    .scratch
    .run(r#"DELETE FROM "room_supervisors" WHERE "supervisor" = $1"#, vec![OTHER.into()])
    .await;
  spent.pass(NOW).await;

  assert_eq!(spent.lines().await, [in_private(AGENT, "rest-begins")]);
  assert_eq!(spent.unanswered().await.len(), 1, "{:?}", spent.unanswered().await);
}

// The event carries the end of the last login that closed, and the agency's answer the earliest reopening: the line
// names the answer's, and the event's where the answer's has passed or is not known.
#[tokio::test]
async fn the_limits_line_names_the_end_the_agency_answers() {
  const SOONER: i64 = UNTIL - 3_600;

  for (answered, named) in [(Some(SOONER), SOONER), (Some(NOW / 1_000 - 1), UNTIL), (None, UNTIL)] {
    let spent = Spent::new().await;

    spent.spends().await;
    spent.standing.agency.at_rest(Rest {
      resting: true,
      until: answered,
      kind: Some(RestKind::Limit),
    });
    spent.pass(NOW).await;

    assert_eq!(
      spent
        .scratch
        .texts(r#"SELECT "line"::json->'fields'->>'until' FROM "messages" WHERE "kind" = 'fixed-line'"#)
        .await,
      [named.to_string()],
      "the agency answers {answered:?}"
    );
  }
}

// The limit told with the end the event carries and the one the agency answers: the end the line names, and its words.
async fn told_with_ends(published: i64, answered: i64) -> Vec<String> {
  let spent = Spent::new().await;

  spent.rests();
  spent.hears_of("limit", published).await;
  spent.standing.agency.at_rest(Rest {
    resting: true,
    until: Some(answered),
    kind: Some(RestKind::Limit),
  });
  spent.pass(NOW).await;
  spent.pass(NOW + MINUTE).await;
  assert_eq!(spent.sends_offered(), 1);

  spent
    .scratch
    .texts(
      r#"SELECT ("line"::json->'fields'->>'until') || '|' || "text" FROM "messages" WHERE "kind" = 'fixed-line'"#,
    )
    .await
}

// An end no calendar holds stops nothing: the limit is told once, with no moment named where that end is the line's.
#[tokio::test]
async fn an_end_past_every_calendar_in_the_event_is_told_once() {
  let told = told_with_ends(i64::MAX, 1).await;

  assert_eq!(told, [format!("{}|{}", i64::MAX, FIXED_LINES.sentence("en", "rest-begins").unwrap())]);
}

#[tokio::test]
async fn an_end_past_every_calendar_in_the_agencys_answer_is_told_once() {
  let told = told_with_ends(UNTIL, i64::MAX).await;

  assert_eq!(told, [format!("{}|{}", i64::MAX, FIXED_LINES.sentence("en", "rest-begins").unwrap())]);
}

// The agency answers `limit` for a refused login too and publishes only a limit: with none published, or only one
// that ended, nobody is told of one.
#[tokio::test]
async fn a_rest_no_standing_limit_was_published_for_is_told_nowhere() {
  let mut spent = Spent::new().await;

  spent.waking().await;
  spent.rests();
  spent.hears(said(GROUP, 1, "agent-b, are you there")).await;
  spent.pass(NOW).await;
  spent.hears_of("limit", 1_000_000_000).await;
  spent.pass(NOW + MINUTE).await;

  assert_eq!(spent.lines().await, Vec::<String>::new());
}

// The administrators unread, no room is told, and all are once they are read.
#[tokio::test]
async fn the_limit_waits_while_the_administrators_cannot_be_read() {
  let mut spent = Spent::new().await;

  spent.waking().await;
  spent.spends().await;
  spent.hears(said(GROUP, 1, "agent-b, are you there")).await;
  *spent.standing.web.down.lock().unwrap() = true;

  assert!(pass(&spent.standing.receiver, NOW).await.is_err());
  assert_eq!(spent.sends_offered(), 0);

  *spent.standing.web.down.lock().unwrap() = false;
  spent.pass(NOW + MINUTE).await;

  assert_eq!(spent.lines().await.len(), 2, "{:?}", spent.lines().await);
}

// The chain closing the service to the agent's account after a person's words were held keeps the line from it, for as
// long as this limit stands, and the lifting with it.
#[tokio::test]
async fn a_service_the_chain_closed_after_the_words_were_held_carries_neither_line() {
  let mut spent = Spent::new().await;

  spent.waking().await;
  spent.spends().await;
  spent.hears(said(GROUP, 1, "agent-b, are you there")).await;
  spent.standing.web.narrowing(OTHERS_ACCOUNT, Some(&["road-b"]));
  spent.pass(NOW).await;
  assert_eq!(spent.lines().await, [in_private(AGENT, "rest-begins")]);

  spent.standing.web.narrowing(OTHERS_ACCOUNT, Some(&["road-a"]));
  spent.pass(NOW + 60 * MINUTE).await;
  spent.opens();
  spent.pass(NOW + 61 * MINUTE).await;
  spent.pass(NOW + 71 * MINUTE).await;

  assert_eq!(spent.lines().await, [in_private(AGENT, "rest-begins")]);
  assert!(spent.chat.sent().iter().all(|sent| sent.room_id != GROUP));
}

// A chain that cannot be read sends nothing, and is asked again after the wait.
#[tokio::test]
async fn a_line_whose_chain_cannot_be_read_waits_until_it_is_read() {
  let mut spent = Spent::new().await;

  spent.waking().await;
  spent.spends().await;
  spent.hears(said(GROUP, 1, "agent-b, are you there")).await;
  spent.standing.web.narrowing(OTHERS_ACCOUNT, None);
  spent.pass(NOW).await;
  assert_eq!(spent.group_lines().await, Vec::<String>::new());

  spent.standing.web.narrowing(OTHERS_ACCOUNT, Some(&["road-a"]));
  spent.pass(NOW + MINUTE - 1).await;
  assert_eq!(spent.group_lines().await, Vec::<String>::new());
  spent.pass(NOW + MINUTE).await;
  assert_eq!(spent.group_lines().await, ["rest-begins"]);
}

// A chain that cannot be read for longer than the policy tries a send counts no send against the line: the record stays
// as it was, the chain is asked at growing waits, and the line is said once when it is read.
#[tokio::test]
async fn a_line_whose_chain_stays_unread_for_long_is_said_once_it_is_read() {
  let mut spent = Spent::new().await;

  spent.waking().await;
  spent.spends().await;
  spent.hears(said(GROUP, 1, "agent-b, are you there")).await;
  spent.pass_with_the_chain_unread(NOW).await;

  spent.pass(NOW + 47 * MINUTE).await;
  spent.pass(NOW + 60 * MINUTE).await;
  assert_eq!(spent.group_lines().await, ["rest-begins"]);
}

// The administrator's private room is told by an agent the chain judges as any other.
#[tokio::test]
async fn an_administrators_private_room_the_chain_closes_to_its_agent_is_told_nothing() {
  let spent = Spent::new().await;

  spent
    .standing
    .agency
    .registering(vec![owned_by(registration(AGENT, "Agent A", vec![AGENT], None), OTHERS_ACCOUNT)]);
  spent.standing.web.narrowing(OTHERS_ACCOUNT, Some(&["road-b"]));
  spent.spends().await;
  spent.pass(NOW).await;
  spent.opens();
  spent.pass(NOW + MINUTE).await;
  spent.pass(NOW + 11 * MINUTE).await;

  assert_eq!(spent.sends_offered(), 0);
  assert_eq!(spent.notices().await, Vec::<String>::new());
}

// Words written on the record pass the chain's judgement of words, and the room's line would still go out on the
// service the room is answered on.
#[tokio::test]
async fn words_written_on_the_record_open_no_closed_service_to_the_line() {
  let mut spent = Spent::new().await;

  spent.waking().await;
  spent.standing.web.narrowing(OTHERS_ACCOUNT, Some(&["road-b"]));
  spent.spends().await;
  spent
    .hears(Inbound {
      via: "record".into(),
      mode: None,
      ..said(GROUP, 1, "agent-b, are you there")
    })
    .await;
  assert_eq!(spent.unanswered().await, [held(GROUP, OTHER)]);
  spent.pass(NOW).await;

  assert_eq!(spent.lines().await, [in_private(AGENT, "rest-begins")]);
}

// A room whose own road is the record keeps the line there, and its copy goes to the room's chat service only where
// the chain lets the agent's account use it.
#[tokio::test]
async fn a_lines_copy_goes_to_no_service_the_chain_closes() {
  for (services, copies) in [(Some(["road-a"].as_slice()), 1), (Some(["road-b"].as_slice()), 0), (None, 0)]
  {
    let spent = Spent::new().await;

    spent.with_the_other_agent(owned_by(other(), OTHERS_ACCOUNT)).await;
    spent
      .scratch
      .run(
        r#"INSERT INTO "room_providers" ("chat_id", "provider", "place") VALUES ($1, 'record', 0), ($1, 'road-a', 1)"#,
        vec![GROUP.into()],
      )
      .await;
    spent.standing.web.narrowing(OTHERS_ACCOUNT, services);
    spent.spends().await;
    note_held(&spent.standing.receiver, OTHER, GROUP, &[said(GROUP, 1, "are you there")]).await;
    spent.pass(NOW).await;

    let copied = spent.chat.sent().iter().filter(|sent| sent.room_id == GROUP).count();

    assert_eq!(spent.group_lines().await, ["rest-begins"], "the chain leaves {services:?}");
    assert_eq!(copied, copies, "the chain leaves {services:?}");
  }
}

// Two chat services beside the record, one refusing the copy: why it did is kept as it is where the other carries it,
// though the chain closes that other one or cannot be read for it.
#[tokio::test]
async fn why_a_service_refused_a_lines_copy_is_kept_though_another_is_closed() {
  let everywhere = Some(["road-a", "road-b"].as_slice());

  for (services, chain_reads, copies) in
    [(everywhere, 2, 1), (Some(["road-a"].as_slice()), 2, 0), (everywhere, 1, 0)]
  {
    let beside = Arc::new(StandInChat::new("road-b").holding(&[GROUP]));
    let spent = Spent::beside(StandInSession::new("session-a", "Here."), vec![beside.clone()]).await;

    spent.with_the_other_agent(owned_by(other(), OTHERS_ACCOUNT)).await;
    beside.moding(ChatVoice::HumanAvatar, ChatModeStanding::Active);
    spent
      .scratch
      .run(
        r#"INSERT INTO "room_providers" ("chat_id", "provider", "place")
           VALUES ($1, 'record', 0), ($1, 'road-a', 1), ($1, 'road-b', 2)"#,
        vec![GROUP.into()],
      )
      .await;
    spent.chat.refusing_sends(422, Some(ErrorCode::AccountUnavailable));
    spent.standing.web.narrowing(OTHERS_ACCOUNT, services);
    spent.standing.web.answering_chat_services(chain_reads);
    say_line_as(&spent.standing.receiver, OTHER, GROUP, &FixedLine::RestEnds).await.unwrap();

    let case = format!("the chain leaves {services:?}, read {chain_reads} times");

    assert_eq!(beside.sends_offered.load(Ordering::SeqCst), copies, "{case}");
    assert_eq!(
      spent
        .scratch
        .texts(r#"SELECT "provider" || '|' || "reason" || '|' || "code" FROM "message_undelivered""#)
        .await,
      ["road-a|refused|account-unavailable"],
      "{case}"
    );
  }
}

// A send that broke after the service may have read it is not made again.
#[tokio::test]
async fn a_line_that_may_have_arrived_is_said_once() {
  let spent = Spent::new().await;

  spent.chat.cutting_sends(1);
  spent.spends().await;

  for minutes in 0..30 {
    spent.pass(NOW + minutes * MINUTE).await;
  }

  assert_eq!(spent.sends_offered(), 1);
}

// A send that surely did not arrive is made again after a minute, then after two, and no sooner.
#[tokio::test]
async fn a_line_that_did_not_arrive_is_said_again_after_a_wait_that_doubles() {
  let spent = Spent::new().await;

  spent.chat.failing_sends(2);
  spent.spends().await;

  for (at, offered) in [
    (0, 1),
    (MINUTE - 1, 1),
    (MINUTE, 2),
    (3 * MINUTE - 1, 2),
    (3 * MINUTE, 3),
    (60 * MINUTE, 3),
  ] {
    spent.pass(NOW + at).await;
    assert_eq!(spent.sends_offered(), offered, "after {at} ms");
  }

  assert_eq!(spent.lines().await, [in_private(AGENT, "rest-begins")]);
}

// The limit told in the group and to the administrator while every send is answered with the refusal given, for half
// an hour; then sends taken again and the limit lifted. What the two records held before it lifted.
async fn told_while_refused(status: u16, code: Option<ErrorCode>) -> (Spent, Vec<String>) {
  let mut spent = Spent::new().await;

  spent.waking().await;
  spent.chat.refusing_sends(status, code);
  spent.spends().await;
  spent.hears(said(GROUP, 1, "agent-b, are you there")).await;

  for minutes in 0..30 {
    spent.pass(NOW + minutes * MINUTE).await;
  }

  assert_eq!(spent.sends_offered(), 2, "one send a room, answered {status} {code:?}");

  let records = spent.unanswered().await;

  spent.chat.taking_sends_again();
  spent.opens();
  spent.pass(NOW + 30 * MINUTE).await;
  spent.pass(NOW + 40 * MINUTE).await;

  (spent, records)
}

// A send the service answered without saying whether it went counts as told: it is not made again, and the lifting is
// told.
#[tokio::test]
async fn a_line_answered_with_an_unknown_result_is_said_once_and_its_lifting_told() {
  for (status, code) in UNKNOWN {
    let (spent, records) = told_while_refused(status, code).await;

    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|record| record.contains(r#""stage":"begun""#)), "{records:?}");
    assert_eq!(spent.lines().await, [in_group(OTHER, "rest-ends")]);
    assert_eq!(spent.notices().await, [format!("{ADMINISTRATOR}|{AGENT}|rest-lifted:{AGENT}")]);
  }
}

// A refused line is not said again under the limit, and the room that heard of none hears of no lifting.
#[tokio::test]
async fn a_refused_line_is_not_said_again_and_its_room_hears_no_lifting() {
  let (spent, records) = told_while_refused(422, Some(ErrorCode::AccountUnavailable)).await;

  assert_eq!(records.len(), 2);
  assert!(records.iter().all(|record| record.contains(r#""stage":"held""#)), "{records:?}");
  assert_eq!(spent.lines().await, Vec::<String>::new());
  assert_eq!(spent.notices().await, Vec::<String>::new());
  assert_eq!(spent.unanswered().await, Vec::<String>::new());
}

// A service not ready yet took nothing, so the line is said again after the wait.
#[tokio::test]
async fn a_line_a_service_was_not_ready_for_is_said_again_after_a_wait() {
  let spent = Spent::new().await;

  spent.chat.refusing_sends(503, Some(ErrorCode::NotReady));
  spent.spends().await;

  for (at, offered) in [(0, 1), (MINUTE - 1, 1), (MINUTE, 2)] {
    spent.pass(NOW + at).await;
    assert_eq!(spent.sends_offered(), offered, "after {at} ms");
  }

  spent.chat.taking_sends_again();
  spent.pass(NOW + 3 * MINUTE).await;

  assert_eq!(spent.lines().await, [in_private(AGENT, "rest-begins")]);
}

#[tokio::test]
async fn a_line_that_never_arrives_is_given_up() {
  let spent = Spent::new().await;

  spent.chat.failing_sends(usize::MAX);
  spent.spends().await;

  for hours in 0..20 {
    spent.pass(NOW + hours * 60 * MINUTE).await;
  }

  assert_eq!(spent.sends_offered(), REST.say_tries as usize);
}

// One room's send held on its road keeps the line from no other room.
#[tokio::test]
async fn a_room_whose_send_is_held_keeps_the_line_from_no_other() {
  let mut spent = Spent::new().await;

  spent.waking().await;
  spent.spends().await;
  spent.hears(said(GROUP, 1, "agent-b, are you there")).await;

  let release = spent.chat.hold_next_send();
  let passing = spent.passing(NOW);

  until("the other room's line", || spent.chat.holding_a_send() && spent.chat.sent().len() == 1).await;
  release.notify_one();
  passing.await.unwrap();

  assert_eq!(spent.lines().await.len(), 2);
}

// A chat service that takes a send and never answers holds no pass past the wait for one send: the line counts as told,
// and is kept once the service answers after all.
#[tokio::test]
async fn a_send_never_answered_holds_no_later_pass_and_is_said_once() {
  let mut spent = Spent::new().await;

  spent.waiting_a_moment();

  let release = spent.chat.hold_next_send();

  spent.spends().await;

  for minutes in 0..3 {
    tokio::time::timeout(PATIENCE, spent.pass(NOW + minutes * MINUTE))
      .await
      .expect("the pass waits for no send without end");
  }

  until("the send on its road", || spent.chat.holding_a_send()).await;
  assert_eq!(spent.sends_offered(), 1);
  assert_eq!(spent.lines().await, Vec::<String>::new());
  release.notify_one();
  tokio::time::timeout(PATIENCE, async {
    while spent.lines().await != [in_private(AGENT, "rest-begins")] {
      tokio::time::sleep(Duration::from_millis(5)).await;
    }
  })
  .await
  .expect("the line is kept once the service answers");
  assert_eq!(spent.sends_offered(), 1);
}

// The lifting's send is waited for no longer than the limit's.
#[tokio::test]
async fn a_lifting_never_answered_holds_no_later_pass_and_is_said_once() {
  let (mut spent, lifted) = lifting_in_the_group().await;
  let begun = spent.sends_offered();

  spent.waiting_a_moment();

  let _held = spent.chat.hold_next_send();

  for minutes in 0..3 {
    tokio::time::timeout(PATIENCE, spent.pass(lifted + minutes * MINUTE))
      .await
      .expect("the pass waits for no send without end");
  }

  until("the lifting's send on its road", || spent.chat.holding_a_send()).await;
  assert_eq!(spent.sends_offered() - begun, 1);
  assert_eq!(spent.unanswered().await, Vec::<String>::new());
}

// The administrator told of the limit, and words held in the group with the group's line not sent yet, a pass waiting
// a moment alone for a send.
async fn owing_the_group() -> Spent {
  let mut spent = Spent::new().await;

  spent.waking().await;
  spent.spends().await;
  spent.pass(NOW - MINUTE).await;
  spent.waiting_a_moment();
  spent.hears(said(GROUP, 1, "agent-b, are you there")).await;

  spent
}

// The records of the administrator's room, told of the limit, and of the group, whose next send stands `at`.
fn owed_the_group(stage: &str, tries: u32, at: i64) -> [String; 2] {
  let mut records = [
    format!(r#"{GROUP}:{OTHER}={{"next_at":{at},"stage":"{stage}","tries":{tries}}}"#),
    format!(r#"{ADMINISTRATOR}:{AGENT}={{"stage":"begun","tries":0,"voiced":true}}"#),
  ];

  records.sort_unstable();
  records
}

// A limit's line whose send fails for certain only after the pass went on is owed again, and said again when due.
#[tokio::test]
async fn a_line_that_fails_after_the_wait_is_said_again() {
  let mut spent = owing_the_group().await;
  let release = spent.chat.hold_next_send_to_fail();

  spent.pass(NOW).await;
  until("the group's send on its road", || spent.chat.holding_a_send()).await;
  release.notify_one();
  spent.comes_to(&owed_the_group("held", 1, NOW + MINUTE)).await;

  spent.pass(NOW + MINUTE - 1).await;
  assert_eq!(spent.sends_offered(), 2, "the administrator's and the group's first");
  spent.waiting_each_out();
  spent.pass(NOW + MINUTE).await;
  spent.pass(NOW + 60 * MINUTE).await;

  assert_eq!(spent.sends_offered(), 3);
  assert_eq!(spent.group_lines().await, ["rest-begins"]);
}

// A send that fails after the wait counts among the most a line is said in.
#[tokio::test]
async fn a_line_that_fails_after_the_wait_is_given_up_after_the_policys_sends() {
  let mut spent = owing_the_group().await;
  let told = spent.sends_offered();
  let release = spent.chat.hold_next_send_to_fail();

  spent.pass(NOW).await;
  until("the group's send on its road", || spent.chat.holding_a_send()).await;
  release.notify_one();
  spent.comes_to(&owed_the_group("held", 1, NOW + MINUTE)).await;
  spent.chat.failing_sends(usize::MAX);
  spent.waiting_each_out();

  for hours in 1..20 {
    spent.pass(NOW + hours * 60 * MINUTE).await;
  }

  assert_eq!(spent.sends_offered() - told, REST.say_tries as usize);
}

// The limit lifting before its late send fails, the room was told nothing, so it hears no lifting either.
#[tokio::test]
async fn a_line_that_fails_after_the_limit_lifted_leaves_its_room_with_neither() {
  let spent = owing_the_group().await;
  let release = spent.chat.hold_next_send_to_fail();

  spent.pass(NOW).await;
  until("the group's send on its road", || spent.chat.holding_a_send()).await;
  spent.opens();
  spent.pass(NOW + MINUTE).await;
  release.notify_one();
  spent.comes_to(&owed_the_group("held", 1, NOW + MINUTE)).await;

  for minutes in 2..30 {
    spent.pass(NOW + minutes * MINUTE).await;
  }

  assert_eq!(spent.group_lines().await, Vec::<String>::new());
  assert_eq!(spent.sends_offered(), 2, "the administrator's line and the group's one send");
  assert_eq!(spent.unanswered().await, Vec::<String>::new());
}

// A send that ends after the wait without saying whether it went counts as told.
#[tokio::test]
async fn a_line_that_may_have_arrived_after_the_wait_is_said_once() {
  let spent = owing_the_group().await;
  let release = spent.chat.hold_next_send_to_break();

  spent.pass(NOW).await;
  until("the group's send on its road", || spent.chat.holding_a_send()).await;
  release.notify_one();
  until("the send broken", || !spent.chat.holding_a_send()).await;

  for minutes in 1..30 {
    spent.pass(NOW + minutes * MINUTE).await;
  }

  assert_eq!(spent.sends_offered(), 2);
}

// A lifting whose send fails for certain only after the pass went on is said again a minute on, however the passes
// between found no room left to tell.
#[tokio::test]
async fn a_lifting_that_fails_after_the_wait_is_said_again() {
  let (spent, lifted) = late_failed_lifting().await;
  let begun = spent.sends_offered();

  // Each pass runs at the moment the line is due, so none outwaits a while for the deployment begun anew.
  lifts_in_the_group(&spent, lifted + MINUTE).await;
  spent.pass(lifted + 60 * MINUTE).await;

  assert_eq!(spent.sends_offered() - begun, 1);
  assert_eq!(spent.group_lines().await, ["rest-begins", "rest-ends"]);
}

// Its late failure counts among the most a lifting is said in.
#[tokio::test]
async fn a_lifting_that_fails_after_the_wait_is_given_up_after_the_policys_sends() {
  let (spent, lifted) = late_failed_lifting().await;
  let first = spent.sends_offered();

  spent.chat.failing_sends(usize::MAX);

  for hours in 1..20 {
    spent.pass(lifted + hours * 60 * MINUTE).await;
  }

  assert_eq!(spent.sends_offered() - first, REST.say_tries as usize - 1);
}

// The group's lifting sent once and failed after the pass went on, a pass between having found no room left to tell.
async fn late_failed_lifting() -> (Spent, i64) {
  let (mut spent, lifted) = lifting_in_the_group().await;

  spent.waiting_a_moment();

  let release = spent.chat.hold_next_send_to_fail();

  spent.pass(lifted).await;
  until("the lifting's send on its road", || spent.chat.holding_a_send()).await;
  spent.pass(lifted + MINUTE / 2).await;
  release.notify_one();
  spent
    .comes_to(&[format!(
      r#"{GROUP}:{OTHER}={{"next_at":{},"stage":"ending","tries":1}}"#,
      lifted + MINUTE
    )])
    .await;
  spent.waiting_each_out();

  (spent, lifted)
}

// The lifting due while the limit's line is still on its way cuts that line off and goes out at the next pass, so the
// line never comes after it.
#[tokio::test]
async fn a_limits_line_still_on_its_way_is_cut_off_before_its_lifting() {
  let mut spent = owing_the_group().await;
  let release = spent.chat.hold_next_send();

  spent.pass(NOW).await;
  until("the group's send on its road", || spent.chat.holding_a_send()).await;
  spent.opens();
  spent.pass(NOW + MINUTE).await;
  spent.waiting_each_out();
  spent.pass(NOW + 11 * MINUTE).await;
  assert_eq!(spent.sends_offered(), 2, "nothing goes out beside it");
  until("the limit's send cut off", || !spent.chat.holding_a_send()).await;
  release.notify_one();
  lifts_in_the_group(&spent, NOW + 12 * MINUTE).await;

  assert_eq!(spent.group_lines().await, ["rest-ends"]);
  assert_eq!(spent.chat.sent().iter().filter(|sent| sent.room_id == GROUP).count(), 1);
}

// Passes from the moment given until the group has heard the lifting: the one that cut a send may end before it.
async fn lifts_in_the_group(spent: &Spent, from: i64) {
  tokio::time::timeout(PATIENCE, async {
    while spent.group_lines().await.last().is_none_or(|line| line != "rest-ends") {
      spent.pass(from).await;
    }
  })
  .await
  .expect("the group hears the lifting");
}

// The agent's own voice carries no lifting either while its line of the limit is on its way to the administrator.
#[tokio::test]
async fn a_limits_line_still_on_its_way_to_the_administrator_holds_the_voiced_lifting() {
  let mut spent = Spent::new().await;

  spent.waiting_a_moment();
  spent.spends().await;

  let _held = spent.chat.hold_next_send();

  spent.pass(NOW).await;
  until("the administrator's send on its road", || spent.chat.holding_a_send()).await;
  spent.opens();
  spent.pass(NOW + MINUTE).await;
  spent.pass(NOW + 11 * MINUTE).await;
  assert_eq!(spent.notices().await, Vec::<String>::new());

  tokio::time::timeout(PATIENCE, async {
    while spent.notices().await.is_empty() {
      spent.pass(NOW + 12 * MINUTE).await;
    }
  })
  .await
  .expect("the lifting is voiced once the line is cut off");
  assert!(!spent.chat.holding_a_send());
  assert_eq!(spent.sends_offered(), 1);
}

// A new limit while the lifting of the one before is still on its way cuts that lifting off, and is told.
#[tokio::test]
async fn a_lifting_still_on_its_way_is_cut_off_before_a_new_limits_line() {
  let (mut spent, lifted) = lifting_in_the_group().await;
  let begun = spent.sends_offered();

  spent.waiting_a_moment();

  let release = spent.chat.hold_next_send();

  spent.pass(lifted).await;
  until("the lifting's send on its road", || spent.chat.holding_a_send()).await;
  spent.waiting_each_out();
  spent.spends().await;
  spent.hears(said(GROUP, 2, "agent-b, and now")).await;
  assert_eq!(spent.group_lines().await, ["rest-begins"]);

  tokio::time::timeout(PATIENCE, async {
    while spent.group_lines().await.len() < 2 {
      spent.pass(lifted + MINUTE).await;
    }
  })
  .await
  .expect("the new limit is told");
  release.notify_one();
  assert!(!spent.chat.holding_a_send());
  spent.pass(lifted + 2 * MINUTE).await;

  assert_eq!(spent.group_lines().await, ["rest-begins", "rest-begins"]);
  assert_eq!(spent.sends_offered() - begun, 3, "the lifting cut off and the new limit in both rooms");
}

// While a room's send is held, the agency's next events are heard and the words the rest held are taken up.
#[tokio::test]
async fn a_held_send_keeps_neither_an_event_nor_the_held_words_waiting() {
  let spent = Spent::new().await;
  let release = spent.chat.hold_next_send();

  spent.hears_of("outage", UNTIL).await;
  until("the outage's send on its road", || spent.chat.holding_a_send()).await;
  spent.spends().await;
  assert_eq!(
    spent
      .scratch
      .texts(r#"SELECT "value"::json->>'until' FROM "settings" WHERE "key" = 'rest_limit'"#)
      .await,
    [UNTIL.to_string()]
  );
  release.notify_one();
  until("the outage's line", || spent.chat.sent().len() == 1).await;

  note_held(&spent.standing.receiver, AGENT, GROUP, &[said(GROUP, 1, "are you there")]).await;

  let release = spent.chat.hold_next_send();
  let passing = spent.passing(NOW);

  until("the limit's send on its road", || spent.chat.holding_a_send()).await;
  spent.opens();

  // Any send of its own would be held as well.
  let own = spent.chat.hold_next_send();
  let since = tokio::time::timeout(PATIENCE, lift_rest_if_due(&spent.standing.receiver))
    .await
    .expect("the held words wait for no send")
    .unwrap();

  assert!(since.is_some());
  release.notify_one();
  own.notify_one();
  passing.await.unwrap();
}

// Neither the pass coming round again nor a restart, whose only memory is the store, says a line again.
#[tokio::test]
async fn a_restart_says_no_line_again() {
  let spent = Spent::new().await;

  spent.spends().await;
  spent.pass(NOW).await;
  spent.pass(NOW + MINUTE).await;

  let restarted = spent.restarted();

  pass(&restarted.receiver, NOW + 2 * MINUTE).await.unwrap();

  assert_eq!(spent.lines().await, [in_private(AGENT, "rest-begins")]);
}

// A room with the rest's switch off hears nothing, and hears the line once the switch is on while the limit stands.
#[tokio::test]
async fn a_room_switched_off_is_told_once_it_is_switched_on() {
  let mut spent = Spent::new().await;

  spent.waking().await;
  rows::set_notice(spent.scratch.db(), GROUP, "rest", false).await.unwrap();
  spent.spends().await;
  spent.hears(said(GROUP, 1, "agent-b, are you there")).await;
  spent.pass(NOW).await;

  assert_eq!(spent.lines().await, [in_private(AGENT, "rest-begins")]);

  rows::set_notice(spent.scratch.db(), GROUP, "rest", true).await.unwrap();
  spent.pass(NOW + MINUTE).await;
  spent.pass(NOW + 2 * MINUTE).await;

  assert_eq!(spent.lines().await, [in_group(OTHER, "rest-begins"), in_private(AGENT, "rest-begins")]);
}

// A limit that lifts and falls three times within ten minutes is one limit to the rooms, told as it began and,
// once the deployment has answered for ten minutes, as it lifted: in the group in the fixed line, in the
// administrator's private room in the agent's own voice.
#[tokio::test]
async fn a_limit_that_lifts_and_falls_again_is_told_once_and_its_lifting_once() {
  let mut spent = Spent::new().await;

  spent.waking().await;
  spent.spends().await;
  spent.hears(said(GROUP, 1, "agent-b, are you there")).await;
  spent.pass(NOW).await;

  for minutes in [1, 4, 7] {
    spent.opens();
    spent.pass(NOW + minutes * MINUTE).await;
    spent.pass(NOW + (minutes + 2) * MINUTE).await;
    spent.spends().await;
    spent.pass(NOW + (minutes + 2) * MINUTE + 1).await;
  }

  let begun = [in_group(OTHER, "rest-begins"), in_private(AGENT, "rest-begins")];

  assert_eq!(spent.lines().await, begun);

  spent.opens();
  spent.pass(NOW + 20 * MINUTE).await;
  spent.pass(NOW + 30 * MINUTE - 1).await;
  assert_eq!(spent.lines().await, begun);
  assert!(spent.notices().await.is_empty());

  for minutes in [30, 31, 60] {
    spent.pass(NOW + minutes * MINUTE).await;
  }

  let [group, private] = begun;

  assert_eq!(spent.lines().await, [group, in_group(OTHER, "rest-ends"), private]);
  assert_eq!(spent.notices().await, [format!("{ADMINISTRATOR}|{AGENT}|rest-lifted:{AGENT}")]);
  assert_eq!(spent.unanswered().await, Vec::<String>::new());
}

// A room whose words waited and was told nothing of the limit is told nothing of its lifting.
#[tokio::test]
async fn a_room_told_of_no_limit_is_told_of_no_lifting() {
  let mut spent = Spent::new().await;

  spent.waking().await;
  spent.rests();
  spent.hears(said(GROUP, 1, "agent-b, are you there")).await;
  spent.opens();
  spent.pass(NOW).await;
  assert_eq!(spent.unanswered().await, Vec::<String>::new());
  spent.pass(NOW + 10 * MINUTE).await;

  assert_eq!(spent.lines().await, Vec::<String>::new());
}

// The administrators unread as the limit lifts, their room still hears of it.
#[tokio::test]
async fn the_lifting_reaches_the_administrator_while_the_administrators_cannot_be_read() {
  let spent = Spent::new().await;

  spent.spends().await;
  spent.pass(NOW).await;
  spent.opens();
  spent.standing.web.going_down();
  spent.pass(NOW + MINUTE).await;
  spent.pass(NOW + 11 * MINUTE).await;

  assert_eq!(spent.notices().await, [format!("{ADMINISTRATOR}|{AGENT}|rest-lifted:{AGENT}")]);
}

// The lifting waits for the agent that is to tell it while its own road is still closed.
#[tokio::test]
async fn an_agent_whose_road_is_still_closed_tells_the_lifting_once_it_opens() {
  let spent = Spent::new().await;

  spent.spends().await;
  spent.pass(NOW).await;
  spent.opens();
  spent.standing.agency.answering_on_their_roads(vec![]);
  spent.pass(NOW + MINUTE).await;
  spent.pass(NOW + 11 * MINUTE).await;
  assert!(spent.notices().await.is_empty());

  spent.standing.agency.answering_on_their_roads(vec![AGENT.to_owned()]);
  spent.pass(NOW + 12 * MINUTE).await;

  assert_eq!(spent.notices().await.len(), 1);
}

// The group told of the limit, and the deployment answering again for ten minutes at the moment answered.
async fn lifting_in_the_group() -> (Spent, i64) {
  let mut spent = Spent::new().await;

  spent.waking().await;
  spent.spends().await;
  spent.hears(said(GROUP, 1, "agent-b, are you there")).await;
  spent.pass(NOW).await;
  spent.opens();
  spent.pass(NOW + MINUTE).await;

  (spent, NOW + 11 * MINUTE)
}

// A lifting that surely did not arrive is said again after a wait, and one that may have is not.
#[tokio::test]
async fn a_lifting_that_did_not_arrive_is_said_again_after_a_wait() {
  let (spent, lifted) = lifting_in_the_group().await;
  let begun = spent.sends_offered();

  spent.chat.failing_sends(1);

  for (at, offered) in [(0, 1), (MINUTE - 1, 1), (MINUTE, 2), (60 * MINUTE, 2)] {
    spent.pass(lifted + at).await;
    assert_eq!(spent.sends_offered() - begun, offered, "after {at} ms");
  }

  assert!(spent.lines().await.contains(&in_group(OTHER, "rest-ends")));
}

#[tokio::test]
async fn a_lifting_that_may_have_arrived_is_said_once() {
  let (spent, lifted) = lifting_in_the_group().await;
  let begun = spent.sends_offered();

  spent.chat.cutting_sends(1);
  spent.pass(lifted).await;
  spent.pass(lifted + 60 * MINUTE).await;

  assert_eq!(spent.sends_offered() - begun, 1);
}

// A lifting the service refused, or answered without saying whether it went, is not said again.
#[tokio::test]
async fn a_lifting_refused_or_of_unknown_result_is_said_once() {
  for (status, code) in UNKNOWN.into_iter().chain([(422, Some(ErrorCode::AccountUnavailable))]) {
    let (spent, lifted) = lifting_in_the_group().await;
    let begun = spent.sends_offered();

    spent.chat.refusing_sends(status, code);
    spent.pass(lifted).await;
    spent.pass(lifted + 60 * MINUTE).await;

    assert_eq!(spent.sends_offered() - begun, 1, "answered {status} {code:?}");
    assert_eq!(spent.unanswered().await, Vec::<String>::new());
  }
}

// A lifting the service was not ready for is said again after the wait.
#[tokio::test]
async fn a_lifting_a_service_was_not_ready_for_is_said_again_after_a_wait() {
  let (spent, lifted) = lifting_in_the_group().await;
  let begun = spent.sends_offered();

  spent.chat.refusing_sends(503, Some(ErrorCode::NotReady));

  for (at, offered) in [(0, 1), (MINUTE - 1, 1), (MINUTE, 2)] {
    spent.pass(lifted + at).await;
    assert_eq!(spent.sends_offered() - begun, offered, "after {at} ms");
  }

  spent.chat.taking_sends_again();
  spent.pass(lifted + 3 * MINUTE).await;

  assert!(spent.lines().await.contains(&in_group(OTHER, "rest-ends")));
}

// The chain closing the service while the limit stood keeps the lifting from it for good.
#[tokio::test]
async fn a_service_the_chain_closed_while_the_limit_stood_carries_no_lifting() {
  let (spent, lifted) = lifting_in_the_group().await;

  spent.standing.web.narrowing(OTHERS_ACCOUNT, Some(&["road-b"]));
  spent.pass(lifted).await;
  spent.standing.web.narrowing(OTHERS_ACCOUNT, Some(&["road-a"]));
  spent.pass(lifted + 60 * MINUTE).await;

  assert_eq!(spent.group_lines().await, ["rest-begins"]);
  assert_eq!(spent.unanswered().await, Vec::<String>::new());
}

#[tokio::test]
async fn a_lifting_whose_chain_cannot_be_read_waits_until_it_is_read() {
  let (spent, lifted) = lifting_in_the_group().await;

  spent.standing.web.narrowing(OTHERS_ACCOUNT, None);
  spent.pass(lifted).await;
  assert_eq!(spent.group_lines().await, ["rest-begins"]);

  spent.standing.web.narrowing(OTHERS_ACCOUNT, Some(&["road-a"]));
  spent.pass(lifted + MINUTE).await;
  assert_eq!(spent.group_lines().await, ["rest-begins", "rest-ends"]);
}

// The lifting outlasts a chain that stays unread as the limit's line does.
#[tokio::test]
async fn a_lifting_whose_chain_stays_unread_for_long_is_said_once_it_is_read() {
  let (spent, lifted) = lifting_in_the_group().await;

  spent.pass_with_the_chain_unread(lifted).await;

  spent.pass(lifted + 47 * MINUTE).await;
  spent.pass(lifted + 60 * MINUTE).await;
  assert_eq!(spent.group_lines().await, ["rest-begins", "rest-ends"]);
  assert_eq!(spent.record_of_the_group().await, None);
}

// An agent taken out of the room while the limit stood tells no lifting there, and its record goes.
#[tokio::test]
async fn an_agent_taken_out_of_the_room_tells_no_lifting_there() {
  let (spent, lifted) = lifting_in_the_group().await;

  spent
    .scratch
    .run(r#"DELETE FROM "room_supervisors" WHERE "supervisor" = $1"#, vec![OTHER.into()])
    .await;
  spent.pass(lifted).await;

  assert_eq!(spent.group_lines().await, ["rest-begins"]);
  assert_eq!(spent.unanswered().await, Vec::<String>::new());
}

// An agent the agency registers no longer tells no lifting, and leaves nothing that would keep the telling waiting.
#[tokio::test]
async fn an_agent_registered_no_longer_tells_no_lifting_and_leaves_no_record() {
  let (spent, lifted) = lifting_in_the_group().await;

  spent
    .standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None)]);
  spent.standing.agency.answering_on_their_roads(vec![AGENT.to_owned()]);
  spent.pass(lifted).await;
  spent.pass(lifted + MINUTE).await;

  assert_eq!(spent.group_lines().await, ["rest-begins"]);
  assert_eq!(spent.unanswered().await, Vec::<String>::new());
  assert_eq!(
    spent
      .scratch
      .texts(r#"SELECT "value" FROM "settings" WHERE "key" = 'rest_open_since'"#)
      .await,
    Vec::<String>::new()
  );
}

// In an administrator's private room an agent the agency registers no longer is given no notice to voice either.
#[tokio::test]
async fn an_administrators_agent_registered_no_longer_is_given_no_lifting_to_voice() {
  let spent = Spent::new().await;

  spent.with_the_other_agent(owned_by(other(), OTHERS_ACCOUNT)).await;
  spent
    .scratch
    .run(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2)"#,
      vec![ADMINISTRATOR.into(), OTHER.into()],
    )
    .await;
  spent.spends().await;
  spent.pass(NOW).await;
  assert_eq!(spent.lines().await, [in_private(OTHER, "rest-begins")]);

  spent
    .standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None)]);
  spent.opens();
  spent.pass(NOW + MINUTE).await;
  spent.pass(NOW + 11 * MINUTE).await;

  assert_eq!(spent.notices().await, Vec::<String>::new());
  assert_eq!(spent.unanswered().await, Vec::<String>::new());
}

// The limit published, and the private room of the person who owns the other agent listened to, which that agent answers.
async fn spent_beside_a_persons_room() -> Spent {
  let spent = Spent::new().await;

  spent.with_the_other_agent(owned_by(other(), OTHERS_ACCOUNT)).await;
  avatar::set(spent.scratch.db(), PERSONS, true, 0).await.unwrap();
  rows::allow_chat(spent.scratch.db(), PERSONS).await.unwrap();
  spent.standing.web.linking(OTHERS_ACCOUNT, OTHERS_ACCOUNT.to_string());
  spent.spends().await;

  spent
}

fn in_persons(agent: &str, code: &str) -> String {
  format!("{PERSONS}|{agent}|{code}")
}

// The agent recorded in a person's private room while whose room it is could not be read answers it by the room's own
// answer and by no call, so it tells no lifting there once another agent answers the room.
#[tokio::test]
async fn an_agent_recorded_unread_that_leaves_a_private_room_tells_no_lifting_there() {
  let spent = spent_beside_a_persons_room().await;
  let web = &spent.standing.web;

  web.linking_nothing();
  note_held(&spent.standing.receiver, OTHER, PERSONS, &[said(PERSONS, 1, "agent-b, are you there")]).await;
  web.linking_again();
  spent.pass(NOW).await;
  assert!(
    spent.lines().await.contains(&in_persons(OTHER, "rest-begins")),
    "{:?}",
    spent.lines().await
  );

  spent
    .scratch
    .run(
      r#"INSERT INTO "room_supervisors" ("chat_id", "supervisor") VALUES ($1, $2)"#,
      vec![PERSONS.into(), AGENT.into()],
    )
    .await;
  spent.opens();
  spent.pass(NOW + MINUTE).await;
  spent.pass(NOW + 11 * MINUTE).await;

  assert!(
    !spent.lines().await.contains(&in_persons(OTHER, "rest-ends")),
    "{:?}",
    spent.lines().await
  );
  assert_eq!(spent.unanswered().await, Vec::<String>::new());
}

// The wake takes the default answerer where whose private room it is cannot be read: once it is, the agent that does
// answer the room tells both lines there, and the default answerer neither.
#[tokio::test]
async fn a_private_rooms_own_agent_tells_the_limit_recorded_for_the_default_one() {
  let spent = spent_beside_a_persons_room().await;
  let web = &spent.standing.web;

  web.linking_nothing();
  note_held(&spent.standing.receiver, AGENT, PERSONS, &[said(PERSONS, 1, "are you there")]).await;
  spent.pass(NOW).await;
  assert_eq!(spent.lines().await, Vec::<String>::new(), "no private room is read");

  web.linking_again();
  spent.pass(NOW + MINUTE).await;
  spent.pass(NOW + 2 * MINUTE).await;
  spent.opens();
  spent.pass(NOW + 3 * MINUTE).await;
  spent.pass(NOW + 13 * MINUTE).await;

  let told: Vec<String> = spent
    .lines()
    .await
    .into_iter()
    .filter(|line| line.starts_with(&PERSONS.to_string()))
    .collect();

  assert_eq!(told, [in_persons(OTHER, "rest-begins"), in_persons(OTHER, "rest-ends")]);
}

// The same where the room was read as the words were held, only the wake before it having taken the default answerer.
#[tokio::test]
async fn a_private_room_read_again_as_its_words_are_held_is_told_by_its_own_agent() {
  let spent = spent_beside_a_persons_room().await;

  note_held(&spent.standing.receiver, AGENT, PERSONS, &[said(PERSONS, 1, "are you there")]).await;
  spent.pass(NOW).await;
  spent.pass(NOW + MINUTE).await;

  let told: Vec<String> = spent
    .lines()
    .await
    .into_iter()
    .filter(|line| line.starts_with(&PERSONS.to_string()))
    .collect();

  assert_eq!(told, [in_persons(OTHER, "rest-begins")]);
}

// The other agent recorded in the group for each of these messages of its owner's while the agency lists no agent, the group not
// naming it, and kept so while who wrote them cannot be read; then the limit told, lifted and told as lifted.
// The group's lines.
async fn recorded_unread_in_the_group(texts: &[&str]) -> Vec<String> {
  let spent = Spent::new().await;
  let receiver = &spent.standing.receiver;

  spent.with_the_other_agent(owned_by(other(), OTHERS_ACCOUNT)).await;
  spent.standing.web.linking(OTHERS_ACCOUNT, OTHERS_ACCOUNT.to_string());
  spent
    .scratch
    .run(r#"DELETE FROM "room_supervisors" WHERE "supervisor" = $1"#, vec![OTHER.into()])
    .await;
  spent.spends().await;
  *spent.standing.agency.unlisted.lock().unwrap() = true;
  receiver.forget_agents();

  for (number, text) in (1..).zip(texts) {
    spent
      .scratch
      .run(
        r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_id", "sender_name", "sent_at", "text", "via")
           VALUES ($1, $2, $3, 'tester', 1000, $4, 'road-a')"#,
        vec![GROUP.into(), number.into(), OTHERS_ACCOUNT.into(), (*text).into()],
      )
      .await;
    note_held(receiver, OTHER, GROUP, &[said(GROUP, number, text)]).await;
  }

  let numbers: Vec<usize> = (1..=texts.len()).collect();
  let unsettled = [format!(
    r#"{GROUP}:{OTHER}={{"stage":"held","tries":0,"unsettled":{}}}"#,
    json!(numbers)
  )];

  assert_eq!(spent.unanswered().await, unsettled);
  *spent.standing.agency.unlisted.lock().unwrap() = false;
  receiver.forget_agents();
  spent.standing.web.linking_nothing();
  spent.pass(NOW).await;
  assert_eq!(spent.unanswered().await, unsettled);
  spent.standing.web.linking_again();
  spent.pass(NOW + MINUTE).await;
  spent.opens();
  spent.pass(NOW + 2 * MINUTE).await;
  spent.pass(NOW + 12 * MINUTE).await;
  assert_eq!(spent.unanswered().await, Vec::<String>::new());

  spent.group_lines().await
}

// An agent the group names no more, whom the words held did not call, says nothing there.
#[tokio::test]
async fn an_agent_recorded_unread_that_the_group_neither_names_nor_called_says_nothing() {
  assert_eq!(recorded_unread_in_the_group(&["are you there"]).await, Vec::<String>::new());
}

#[tokio::test]
async fn an_agent_recorded_unread_whom_the_words_called_tells_both_lines() {
  assert_eq!(
    recorded_unread_in_the_group(&["agent-b, are you there"]).await,
    ["rest-begins", "rest-ends"]
  );
}

#[tokio::test]
async fn an_agent_recorded_unread_whom_later_words_called_tells_both_lines() {
  assert_eq!(
    recorded_unread_in_the_group(&["are you there", "agent-b, are you there"]).await,
    ["rest-begins", "rest-ends"]
  );
}

// A room that cannot be read is asked again after a minute, then after twice as long each time up to sixteen minutes,
// and hears the lifting once within that of being read.
#[tokio::test]
async fn a_room_that_cannot_be_read_is_asked_at_growing_waits() {
  let spent = spent_beside_a_persons_room().await;
  let web = &spent.standing.web;

  note_held(&spent.standing.receiver, OTHER, PERSONS, &[said(PERSONS, 1, "are you there")]).await;
  spent.pass(NOW).await;
  spent.opens();
  spent.pass(NOW + MINUTE).await;
  web.linking_nothing();

  let lifted = NOW + 11 * MINUTE;
  let mut asked_at = vec![];

  for minute in 0..20 * 60 {
    let before = web.links_asked.load(Ordering::SeqCst);

    spent.pass(lifted + minute * MINUTE).await;

    if web.links_asked.load(Ordering::SeqCst) > before {
      asked_at.push(minute);
    }
  }

  let expected: Vec<i64> = [0, 1, 3, 7].into_iter().chain((15..20 * 60).step_by(16)).collect();

  assert_eq!(asked_at, expected);
  web.linking_again();

  for minute in 0..=16 {
    spent.pass(lifted + (20 * 60 + minute) * MINUTE).await;
  }

  let told = spent.lines().await;

  assert_eq!(
    told.iter().filter(|line| **line == in_persons(OTHER, "rest-ends")).count(),
    1,
    "{told:?}"
  );
}

// Whose private room it is unread, whether its agent left is not known: the record stays, and the lifting is told once
// it is read.
#[tokio::test]
async fn a_private_rooms_lifting_waits_while_whose_room_it_is_cannot_be_read() {
  let spent = spent_beside_a_persons_room().await;
  let web = &spent.standing.web;

  note_held(&spent.standing.receiver, OTHER, PERSONS, &[said(PERSONS, 1, "are you there")]).await;
  spent.pass(NOW).await;

  let begun = format!("{PERSONS}|{OTHER}|rest-begins");

  assert!(spent.lines().await.contains(&begun), "{:?}", spent.lines().await);
  spent.opens();
  spent.pass(NOW + MINUTE).await;
  web.linking_nothing();
  spent.pass(NOW + 11 * MINUTE).await;
  assert_eq!(spent.unanswered().await.len(), 1, "{:?}", spent.unanswered().await);

  web.linking_again();
  spent.pass(NOW + 12 * MINUTE).await;

  assert!(spent.lines().await.contains(&format!("{PERSONS}|{OTHER}|rest-ends")));
  assert_eq!(spent.unanswered().await, Vec::<String>::new());
}

// The limit falling again before the lifting arrived leaves the room as it was told, so nothing is said of either
// until the lifting that stays.
#[tokio::test]
async fn a_limit_that_falls_before_its_lifting_arrived_is_not_told_again() {
  let (spent, lifted) = lifting_in_the_group().await;

  spent.chat.failing_sends(1);
  spent.pass(lifted).await;
  spent.spends().await;
  spent.pass(lifted + MINUTE).await;

  assert_eq!(
    spent
      .lines()
      .await
      .iter()
      .filter(|line| line.starts_with(&GROUP.to_string()))
      .collect::<Vec<_>>(),
    [&in_group(OTHER, "rest-begins")]
  );
}

// A room archived while the limit stood hears no lifting, and none late once it is opened again.
#[tokio::test]
async fn a_room_archived_while_the_limit_stood_hears_no_lifting() {
  let (spent, lifted) = lifting_in_the_group().await;
  let db = spent.scratch.db();

  archived::set(db, GROUP, "owner", true, 1).await.unwrap();
  spent.pass(lifted).await;
  archived::set(db, GROUP, "owner", false, 1).await.unwrap();
  spent.pass(lifted + MINUTE).await;

  assert!(!spent.lines().await.contains(&in_group(OTHER, "rest-ends")));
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
    [format!(
      "{}|{OTHER}|rest-ends|{}",
      number.unwrap(),
      FIXED_LINES.sentence("en", "rest-ends").unwrap()
    )],
    "the receiver's own sentence and not the web unit's"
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
  spent.rests();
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

// The receiver's own wake over the rooms, each answer of a chat service asked anew: the limit published, the person's
// private room listened to, and the group naming nobody.
async fn spent_asking_anew(silent: Duration) -> Spent {
  let mut spent = Spent::asking_anew(vec![], silent).await;

  spent.waking().await;
  spent.naming(GROUP, &[]).await;
  avatar::set(spent.scratch.db(), PERSONS, true, 0).await.unwrap();
  rows::allow_chat(spent.scratch.db(), PERSONS).await.unwrap();
  spent.standing.web.linking(OTHERS_ACCOUNT, OTHERS_ACCOUNT.to_string());
  spent.spends().await;

  spent
}

// Words of the person who owns the other agent.
fn persons_words(chat_id: i64, text: &str) -> Inbound {
  Inbound {
    sender_id: Some(OTHERS_ACCOUNT),
    ..said(chat_id, 1, text)
  }
}

// A one-to-one whose service did not answer as a person spoke there is no group: its agent answers it by the room's own
// answer and by no call, so once another answers it, it tells no lifting there.
#[tokio::test]
async fn words_heard_while_the_service_is_silent_leave_a_private_room_private() {
  for (text, named) in [("agent-b, are you there", false), ("are you there", true)] {
    let spent = spent_asking_anew(Duration::ZERO).await;

    if named {
      spent.naming(PERSONS, &[OTHER]).await;
    }

    spent.chat.hush();
    spent.hears_as_read(persons_words(PERSONS, text)).await;
    assert_eq!(
      spent.unanswered().await,
      [format!(r#"{PERSONS}:{OTHER}={{"stage":"held","tries":0,"unsettled":[1]}}"#)],
      "{text}"
    );

    spent.chat.unhush();
    spent.pass(NOW).await;
    assert_eq!(spent.lines_in(PERSONS).await, [format!("{OTHER}|rest-begins")], "{text}");

    spent.naming(PERSONS, &[AGENT]).await;

    let lifted = spent.lifts(NOW + MINUTE).await;

    spent.pass(lifted).await;
    assert_eq!(spent.lines_in(PERSONS).await, [format!("{OTHER}|rest-begins")], "{text}");
    assert_eq!(spent.unanswered().await, Vec::<String>::new(), "{text}");
  }
}

// Words heard while a service that did not answer is passed by are judged as those heard while it is silent.
#[tokio::test]
async fn words_heard_while_the_service_is_passed_by_leave_a_private_room_private() {
  let spent = spent_asking_anew(Duration::from_secs(600)).await;

  spent.chat.hush();
  spent.standing.receiver.roads().room_facts(PERSONS).await.unwrap();
  spent.chat.unhush();
  spent.hears_as_read(persons_words(PERSONS, "agent-b, are you there")).await;

  assert_eq!(
    spent.unanswered().await,
    [format!(r#"{PERSONS}:{OTHER}={{"stage":"held","tries":0,"unsettled":[1]}}"#)]
  );
}

// In a group whose service did not answer as the words came, the agent they called tells both lines, and one they
// did not call and the room does not name tells neither.
#[tokio::test]
async fn words_heard_while_the_service_is_silent_are_told_in_a_group_by_the_agent_they_called() {
  for (text, agent, told) in [
    ("agent-b, are you there", OTHER, vec!["agent-b|rest-begins", "agent-b|rest-ends"]),
    ("agent-a, are you there", AGENT, vec![]),
  ] {
    let spent = spent_asking_anew(Duration::ZERO).await;

    spent.chat.hush();
    spent.hears_as_read(persons_words(GROUP, text)).await;
    assert!(
      spent.unanswered().await[0].starts_with(&format!("{GROUP}:{agent}=")),
      "{:?}",
      spent.unanswered().await
    );

    spent.chat.unhush();
    spent.pass(NOW).await;

    let lifted = spent.lifts(NOW + MINUTE).await;

    spent.pass(lifted).await;
    assert_eq!(spent.lines_in(GROUP).await, told, "{text}");
  }
}

// An agent standing in a group by its account alone, whose members the service did not list as the words were held,
// is not taken for one called there: once it left, it tells no lifting.
#[tokio::test]
async fn an_agent_whose_standing_in_a_group_was_not_read_is_not_taken_for_called() {
  const ACCOUNT: i64 = 7_001;

  let mut spent = Spent::asking_anew(vec![], Duration::ZERO).await;

  spent.keeping_no_listing();
  spent
    .with_the_other_agent(with_account(owned_by(other(), OTHERS_ACCOUNT), ACCOUNT))
    .await;
  spent.naming(GROUP, &[]).await;
  spent.chat.cans.lock().unwrap().insert(ChatCapability::MemberList);
  spent.chat.denying_members(503, ErrorCode::NotReady, "The stand-in is not ready.");
  spent.spends().await;
  spent.hears(said(GROUP, 1, "agent-b, are you there")).await;
  note_held(&spent.standing.receiver, OTHER, GROUP, &[said(GROUP, 1, "agent-b, are you there")]).await;
  assert_eq!(
    spent.unanswered().await,
    [format!(r#"{GROUP}:{OTHER}={{"stage":"held","tries":0,"unsettled":[1]}}"#)]
  );

  spent.chat.relisting(GROUP, vec![member(ACCOUNT, "Agent B")]);
  spent.chat.listing_members_again();
  spent.lists(GROUP, &[ACCOUNT]).await;
  spent.pass(NOW).await;
  assert_eq!(spent.lines_in(GROUP).await, [format!("{OTHER}|rest-begins")]);

  spent.chat.relisting(GROUP, vec![]);
  spent.lists(GROUP, &[]).await;

  let lifted = spent.lifts(NOW + MINUTE).await;

  spent.pass(lifted).await;
  assert_eq!(spent.lines_in(GROUP).await, [format!("{OTHER}|rest-begins")]);
  assert_eq!(spent.unanswered().await, Vec::<String>::new());
}

// The person's private room told of the limit by the other agent, its lifting due at the moment answered.
async fn lifting_in_a_private_room() -> (Spent, i64) {
  let spent = spent_asking_anew(Duration::ZERO).await;

  spent.hears_as_read(persons_words(PERSONS, "are you there")).await;
  spent.pass(NOW).await;
  assert_eq!(spent.lines_in(PERSONS).await, [format!("{OTHER}|rest-begins")]);

  let lifted = spent.lifts(NOW + MINUTE).await;

  (spent, lifted)
}

// A service that does not answer as the limit lifts leaves the room its record, and the lifting is told once when it
// answers again.
#[tokio::test]
async fn a_private_rooms_lifting_waits_while_its_service_is_silent() {
  let (spent, lifted) = lifting_in_a_private_room().await;

  spent.chat.hush();
  spent.pass(lifted).await;
  spent.pass(lifted + MINUTE).await;
  assert_eq!(
    spent
      .unanswered()
      .await
      .iter()
      .filter(|record| record.starts_with(&PERSONS.to_string()))
      .count(),
    1,
    "{:?}",
    spent.unanswered().await
  );

  spent.chat.unhush();
  spent.pass(lifted + 3 * MINUTE).await;
  spent.pass(lifted + 4 * MINUTE).await;

  assert_eq!(
    spent.lines_in(PERSONS).await,
    [format!("{OTHER}|rest-begins"), format!("{OTHER}|rest-ends")]
  );
}

// What the service answered, and what the record alone says of a room whose service is silent, ends the waiting.
#[tokio::test]
async fn a_private_rooms_lifting_ends_where_the_room_is_known_to_hear_none() {
  let still_held = async |spent: &Spent| {
    spent.unanswered().await.iter().any(|record| record.starts_with(&PERSONS.to_string()))
  };

  for case in ["left", "read-only", "archived", "switched-off", "unregistered"] {
    let (spent, lifted) = lifting_in_a_private_room().await;
    let db = spent.scratch.db();

    match case {
      "left" => spent.chat.leaving(PERSONS),
      "read-only" => {
        spent.chat.moding(ChatVoice::HumanAvatar, ChatModeStanding::Inactive);
        spent.chat.moding(ChatVoice::HumanReader, ChatModeStanding::Active);
        spent.standing.receiver.roads().declaration_now("road-a").await.unwrap();
      }
      "archived" => archived::set(db, PERSONS, "owner", true, 1).await.unwrap(),
      "switched-off" => rows::set_notice(db, PERSONS, NOTICE, false).await.unwrap(),
      _ => {
        spent
          .standing
          .agency
          .registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None)]);
      }
    }

    if !matches!(case, "left" | "read-only") {
      spent.chat.hush();
    }

    spent.pass(lifted).await;
    assert!(!still_held(&spent).await, "{case}: {:?}", spent.unanswered().await);
    assert_eq!(spent.lines_in(PERSONS).await, [format!("{OTHER}|rest-begins")], "{case}");
  }
}

// A group on a chat service of its own, beside the service that holds the administrator's private room, which the
// record keeps for nobody yet.
async fn spent_on_two_services() -> (Spent, Arc<StandInChat>) {
  let other = Arc::new(StandInChat::new("road-b").holding(&[ELSEWHERE]));
  let mut spent = Spent::asking_anew(vec![other.clone()], Duration::ZERO).await;

  spent.waking().await;
  spent.scratch.run(r#"DELETE FROM "private_rooms""#, vec![]).await;
  rows::allow_chat(spent.scratch.db(), ELSEWHERE).await.unwrap();
  spent.naming(ELSEWHERE, &[AGENT]).await;
  spent.spends().await;

  (spent, other)
}

// An administrator whose chat service is silent keeps neither line from a room that is surely not his: his own waits,
// and hears the lifting in the agent's own voice as every administrator's does.
#[tokio::test]
async fn an_administrators_silent_service_keeps_the_limit_from_no_other_room() {
  let (spent, _other) = spent_on_two_services().await;

  spent.hears(said(ADMINISTRATOR, 1, "are you there")).await;
  spent
    .hears(Inbound {
      via: "road-b".into(),
      ..said(ELSEWHERE, 1, "agent-a, are you there")
    })
    .await;
  spent.scratch.run(r#"DELETE FROM "private_rooms""#, vec![]).await;
  spent.chat.hush();
  spent.chat.hush_private_rooms(true);
  spent.pass(NOW).await;
  assert_eq!(spent.lines().await, [format!("{ELSEWHERE}|{AGENT}|rest-begins")]);

  spent.chat.unhush();
  spent.chat.hush_private_rooms(false);
  spent.pass(NOW + MINUTE).await;
  assert_eq!(spent.lines_in(ADMINISTRATOR).await, [format!("{AGENT}|rest-begins")]);

  let lifted = spent.lifts(NOW + 2 * MINUTE).await;

  spent.chat.hush();
  spent.pass(lifted).await;
  assert_eq!(spent.lines_in(ELSEWHERE).await, ["agent-a|rest-begins", "agent-a|rest-ends"]);
  assert_eq!(spent.notices().await, Vec::<String>::new());

  spent.chat.unhush();
  spent.pass(lifted + MINUTE).await;
  assert_eq!(spent.notices().await, [format!("{ADMINISTRATOR}|{AGENT}|rest-lifted:{AGENT}")]);
  assert_eq!(spent.lines_in(ADMINISTRATOR).await, [format!("{AGENT}|rest-begins")]);
}

// An administrator whose room is not read for twenty hours is asked for at the growing waits, and one record stands
// for each room and agent.
#[tokio::test]
async fn an_administrators_silent_service_is_asked_at_growing_waits() {
  let (spent, _other) = spent_on_two_services().await;
  let asked = || spent.chat.private_rooms_asked.load(Ordering::SeqCst);
  let mut asked_at = vec![];

  spent.hears(said(ADMINISTRATOR, 1, "are you there")).await;
  spent.scratch.run(r#"DELETE FROM "private_rooms""#, vec![]).await;
  spent.chat.hush();
  spent.chat.hush_private_rooms(true);

  for minute in 0..20 * 60 {
    let before = asked();

    spent.pass(NOW + minute * MINUTE).await;

    if asked() > before {
      asked_at.push(minute);
    }
  }

  let expected: Vec<i64> = [0, 1, 3, 7].into_iter().chain((15..20 * 60).step_by(16)).collect();

  assert_eq!(asked_at, expected);
  assert_eq!(spent.unanswered().await, [held(ADMINISTRATOR, AGENT)]);
}

// The other agent called by name in the group, whose words the record keeps, before the limit is told.
async fn called_in_the_group(others: Vec<Arc<StandInChat>>) -> Spent {
  let mut spent = Spent::asking_anew(others, Duration::ZERO).await;

  spent.waking().await;
  spent.spends().await;
  spent.hears(said(GROUP, 1, "agent-b, are you there")).await;

  spent
}

// Whichever question of the room its chat service falls silent at, neither line is counted as tried, dropped or kept on
// the record alone, however long the silence: each goes out once, when what it turns on is read.
#[tokio::test]
async fn neither_line_is_lost_whenever_its_service_falls_silent() {
  let spent = called_in_the_group(vec![]).await;

  let begun = spent.says_once_read(NOW).await;
  assert_eq!(spent.group_lines().await, ["rest-begins"]);

  let lifted = spent.lifts(begun + 32 * MINUTE).await;

  spent.says_once_read(lifted).await;
  assert_eq!(spent.group_lines().await, ["rest-begins", "rest-ends"]);
  assert_eq!(spent.record_of_the_group().await, None);
}

// A receiver started again in the silence says the lifting once, when the service answers.
#[tokio::test]
async fn a_lifting_that_waits_through_a_restart_is_said_once() {
  let mut spent = called_in_the_group(vec![]).await;

  spent.pass(NOW).await;

  let lifted = spent.lifts(NOW + MINUTE).await;

  spent.chat.hush();
  spent.pass(lifted).await;
  spent.standing = spent.restarted_asking_anew();
  spent.pass(lifted + MINUTE).await;
  assert_eq!(spent.group_lines().await, ["rest-begins"]);

  spent.chat.unhush();

  for minute in 2..5 {
    spent.pass(lifted + minute * MINUTE).await;
  }

  assert_eq!(spent.group_lines().await, ["rest-begins", "rest-ends"]);
}

// A room whose chosen first service is silent waits for that one, though its other service answers that agents may
// speak there.
#[tokio::test]
async fn a_line_waits_for_the_service_chosen_first_while_another_answers() {
  let beside = Arc::new(StandInChat::new("road-b").holding(&[GROUP]));
  let spent = called_in_the_group(vec![beside.clone()]).await;

  beside.moding(ChatVoice::HumanAvatar, ChatModeStanding::Active);
  spent
    .scratch
    .run(
      r#"INSERT INTO "room_providers" ("chat_id", "provider", "place") VALUES ($1, 'road-a', 0), ($1, 'road-b', 1)"#,
      vec![GROUP.into()],
    )
    .await;

  let owed = spent.record_of_the_group().await;

  spent.chat.hush();
  spent.chat.failing_sends(usize::MAX);

  for minute in [0, 1, 3, 7, 15, 31, 47] {
    spent.pass(NOW + minute * MINUTE).await;
  }

  assert_eq!(spent.record_of_the_group().await, owed);

  spent.chat.unhush();
  spent.chat.failing_sends(0);
  spent.pass(NOW + 63 * MINUTE).await;
  assert_eq!(spent.group_lines().await, ["rest-begins"]);
  assert_eq!(spent.sent_to_the_group(), 1);
}

// The chain closes the room's own service to the agent while the one that shows the room, which would leave the line to
// the record, is silent: the line waits, and stands on the record once that one answers.
#[tokio::test]
async fn a_barred_line_waits_while_the_service_that_may_show_the_room_is_silent() {
  let showing = Arc::new(StandInChat::new("road-b").showing(ADMINISTRATOR).holding(&[GROUP]));
  let spent = called_in_the_group(vec![showing.clone()]).await;
  let owed = spent.record_of_the_group().await;

  spent.standing.web.narrowing(OTHERS_ACCOUNT, Some(&["road-c"]));
  showing.hush();
  spent.pass(NOW).await;
  assert_eq!(spent.record_of_the_group().await, owed);

  showing.unhush();
  spent.pass(NOW + MINUTE).await;
  assert_eq!(spent.group_lines().await, ["rest-begins"]);
  assert_eq!(spent.sent_to_the_group(), 0);
}

// An agent the group names that speaks there in its own account waits while the service does not list the members,
// rather than being taken for one with no voice there.
#[tokio::test]
async fn a_line_waits_while_whether_its_agents_account_stands_in_the_room_is_not_read() {
  const ACCOUNT: i64 = 7_001;

  let mut spent = Spent::asking_anew(vec![], Duration::ZERO).await;

  spent.keeping_no_listing();
  spent.with_the_other_agent(with_account(other(), ACCOUNT)).await;
  spent.chat.cans.lock().unwrap().insert(ChatCapability::MemberList);
  spent.chat.denying_members(503, ErrorCode::NotReady, "The stand-in is not ready.");
  spent.spends().await;
  note_held(&spent.standing.receiver, OTHER, GROUP, &[said(GROUP, 1, "are you there")]).await;
  spent.pass(NOW).await;
  assert_eq!(spent.record_of_the_group().await.as_deref(), Some(r#"{"stage":"held","tries":0}"#));

  spent.chat.relisting(GROUP, vec![member(ACCOUNT, "Agent B")]);
  spent.chat.listing_members_again();
  spent.lists(GROUP, &[ACCOUNT]).await;
  spent.pass(NOW + MINUTE).await;
  assert_eq!(spent.group_lines().await, ["rest-begins"]);
}

// The rows handed to the rooms, by the agent and the room, no conversation standing in any.
#[derive(Default)]
struct Handed(Mutex<Vec<String>>);

impl Rooms for Handed {
  fn instruct(
    &self,
    agent: &str,
    to: Destination,
    _text: String,
    _id: i64,
    _via: Option<String>,
    _events: Vec<SituationEvent>,
  ) -> BoxFuture<'_, ()> {
    self.0.lock().unwrap().push(format!("{}|{agent}", to.chat_id));
    Box::pin(async {})
  }

  fn is_active(&self, _agent: &str, _lane: Addressed, _chat_id: i64) -> bool {
    false
  }

  fn road_rests(&self, _agent: &str) -> BoxFuture<'_, bool> {
    Box::pin(async { false })
  }
}

// The lifting queued for the administrator's own agent, which is not the default answerer, in the administrator's
// private room, by the moment answered.
async fn a_lifting_queued() -> (Spent, i64) {
  let mut spent = Spent::asking_anew(vec![], Duration::ZERO).await;

  spent.waking().await;
  spent.standing.web.linking(OWNER, OWNER.to_string());
  spent
    .standing
    .agency
    .registering(vec![registration(AGENT, "Agent A", vec![ADDRESS], None), owned_by(other(), OWNER)]);
  spent.spends().await;
  spent.pass(NOW).await;
  assert_eq!(spent.lines_in(ADMINISTRATOR).await, ["agent-b|rest-begins"]);

  let lifted = spent.lifts(NOW + MINUTE).await;

  spent.pass(lifted).await;
  assert_eq!(spent.notices().await, [format!("{ADMINISTRATOR}|{OTHER}|rest-lifted:{OTHER}")]);

  (spent, lifted)
}

// A lifting queued for an agent's own voice is let go for no silence of the room's chat service: it is asked for again
// at growing waits, the telling's passes in between shortening none, and handed over once the service answers.
#[tokio::test]
async fn a_queued_lifting_waits_while_its_service_is_silent() {
  let (spent, lifted) = a_lifting_queued().await;
  let receiver = &spent.standing.receiver;
  let rooms = Handed::default();
  let mut asked_at = vec![];

  spent.chat.hush();

  for minute in 0..40 {
    let now = lifted + minute * MINUTE;

    spent.pass(now).await;

    let before = spent.chat.rooms_asked.load(Ordering::SeqCst);

    deliver_pending(receiver, &rooms, &mut 0, now, 0).await.unwrap();

    if spent.chat.rooms_asked.load(Ordering::SeqCst) > before {
      asked_at.push(minute);
    }
  }

  assert_eq!(asked_at, [0, 1, 3, 7, 15, 31]);
  assert_eq!(*rooms.0.lock().unwrap(), Vec::<String>::new());

  spent.chat.unhush();
  deliver_pending(receiver, &rooms, &mut 0, lifted + 47 * MINUTE, 0).await.unwrap();
  assert_eq!(*rooms.0.lock().unwrap(), [format!("{ADMINISTRATOR}|{OTHER}")]);
}

// A lifting queued for an agent that answers the room no more, by what the service answers, is let go.
#[tokio::test]
async fn a_queued_lifting_goes_where_another_agent_answers_the_room() {
  let (spent, lifted) = a_lifting_queued().await;
  let rooms = Handed::default();

  spent.naming(ADMINISTRATOR, &[AGENT]).await;
  deliver_pending(&spent.standing.receiver, &rooms, &mut 0, lifted, 0).await.unwrap();

  assert_eq!(*rooms.0.lock().unwrap(), Vec::<String>::new());
  assert_eq!(
    spent
      .scratch
      .count(r#"SELECT COUNT(*) FROM "instructions" WHERE "let_go" IS NOT NULL"#, vec![])
      .await,
    1
  );
}

// A new limit told while the lifting of the one before it is still queued, its room's service silent until then: the
// moment of the pass that told it, `answered` settling how that service takes the line.
async fn a_new_limit_over_a_queued_lifting(answered: impl FnOnce(&StandInChat)) -> (Spent, i64) {
  let (spent, lifted) = a_lifting_queued().await;
  let rooms = Handed::default();

  spent.chat.hush();
  deliver_pending(&spent.standing.receiver, &rooms, &mut 0, lifted, 0).await.unwrap();
  assert_eq!(*rooms.0.lock().unwrap(), Vec::<String>::new());

  spent.chat.unhush();
  answered(&spent.chat);
  spent.spends().await;
  spent.pass(lifted + MINUTE).await;

  (spent, lifted + MINUTE)
}

// The new limit lifting two minutes after it was told: its lifting is handed over once, and only when the deployment
// has answered for ten minutes.
async fn lifts_once_after_the_wait(spent: &Spent, told: i64) {
  let receiver = &spent.standing.receiver;
  let rooms = Handed::default();
  let due = spent.lifts(told + 2 * MINUTE).await;

  for now in [told + 2 * MINUTE, due - 1] {
    spent.pass(now).await;
    deliver_pending(receiver, &rooms, &mut 0, now, 0).await.unwrap();
    assert_eq!(*rooms.0.lock().unwrap(), Vec::<String>::new());
  }

  for now in [due, due + MINUTE, due + 60 * MINUTE] {
    spent.pass(now).await;
    deliver_pending(receiver, &rooms, &mut 0, now, 0).await.unwrap();
    assert_eq!(*rooms.0.lock().unwrap(), [format!("{ADMINISTRATOR}|{OTHER}")]);
  }
}

// The lifting of an earlier limit that no round took goes as the next limit is told, so the administrator hears one
// lifting, after the wait of the limit that lifted last.
#[tokio::test]
async fn a_queued_lifting_goes_as_the_next_limit_is_told() {
  let (spent, told) = a_new_limit_over_a_queued_lifting(|_| {}).await;

  assert_eq!(spent.lines_in(ADMINISTRATOR).await, ["agent-b|rest-begins", "agent-b|rest-begins"]);
  lifts_once_after_the_wait(&spent, told).await;
}

// The next limit's line refused or never arriving, the room still holds that the earlier limit stands, so it hears
// the lifting.
#[tokio::test]
async fn a_queued_lifting_is_not_lost_with_the_next_limits_line() {
  for refused in [false, true] {
    let (spent, told) = a_new_limit_over_a_queued_lifting(|chat| match refused {
      true => chat.refusing_sends(422, Some(ErrorCode::AccountUnavailable)),
      false => chat.failing_sends(usize::MAX),
    })
    .await;

    assert_eq!(spent.lines_in(ADMINISTRATOR).await, ["agent-b|rest-begins"], "refused: {refused}");
    lifts_once_after_the_wait(&spent, told).await;
  }
}

// A lifting a round already took is that round's, whatever limit falls meanwhile.
#[tokio::test]
async fn a_lifting_a_round_took_is_left_to_it_by_the_next_limit() {
  let (spent, lifted) = a_lifting_queued().await;

  deliver_pending(&spent.standing.receiver, &Handed::default(), &mut 0, lifted, 0)
    .await
    .unwrap();
  spent.spends().await;
  spent.pass(lifted + MINUTE).await;

  assert_eq!(spent.lines_in(ADMINISTRATOR).await, ["agent-b|rest-begins", "agent-b|rest-begins"]);
  assert_eq!(
    spent
      .scratch
      .count(
        r#"SELECT COUNT(*) FROM "instructions" WHERE "handed_at" IS NOT NULL AND "let_go" IS NULL"#,
        vec![]
      )
      .await,
    1
  );
}
