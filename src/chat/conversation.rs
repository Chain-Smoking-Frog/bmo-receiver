//! The conversations of one lane of a conversational agent, every room's in one but for the rooms keeping a program
//! of their own, each a lane of its own (docs/wake.md; docs/bmo-window.md; docs/unified-bmo.md, 「A room with a
//! program of its own」): what a room says joins its queue and is handed over together once the queue's delay is
//! up; the room's conversation wakes, or takes the words into the round it is running. A round reads what is
//! waiting, asks the session for its answer and sends that answer as the room's message, and the room's window keeps
//! it listening without being called while it stands.

use std::collections::{HashMap, HashSet};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::task::JoinHandle;

use bmo_chat_client::ChatSend;
use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::fill_marks;
use sea_orm::DatabaseConnection;
use serde_json::{Value, json};

use super::ask::Carry;
use super::health::{FailureOrders, RoomHealth};
use super::lane::Lane;
use super::mid_round::{Paragraph, Push};
use super::progress::{RunProgress, Told};
use super::prompt::{self, Round};
use super::reply::{OutgoingReply, Sender};
use super::talk::{TalkFailure, TalkRequest};
use super::touch::TouchAnswer;
use super::turnover::Noter;

use crate::Fault;
use crate::now_ms;
use crate::receiver::{Inbound, Receiver, Room, rows, wake};
use crate::roads::Road;
use crate::rounds;
use crate::verbs::sends::Sends;
use crate::{one, run};
use receiver_codes::SessionReason;
use receiver_ports::agency::Said;
use receiver_ports::gate::{Judgement, SituationEvent};

/// A hook's answer, which it may take its time over.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// How long the room queue gathers a room's words, how long the default answerer's window keeps a room listening
/// where its row says nothing else, and how often a working round is looked at for words that came for its room.
#[derive(Clone, Copy, Debug)]
pub struct Timings {
  pub queue: Duration,
  pub window: Option<Duration>,
  pub look: Duration,
}

impl Timings {
  /// The round policy's, the window the default answerer's row keeps.
  pub fn of_policy() -> Self {
    let held = &CHAT_ROUND.conversation;

    Self {
      queue: Duration::from_millis(held.queue_ms),
      window: None,
      look: Duration::from_millis(CHAT_ROUND.pushing.look_ms),
    }
  }
}

/// What a round asks of what stands around the conversations: the rows that ride a room's next round, and a room
/// shown typing.
pub trait Hooks: Send + Sync + 'static {
  fn riders(&self, agent: &str, chat_id: i64) -> BoxFuture<'_, ()>;
  fn typing(&self, agent: &str, chat_id: i64, on: bool) -> BoxFuture<'_, ()>;
}

/// Why a round's send did not answer: it was stopped, the road closed it for a limit or an outage, it failed
/// outright, or the session's engine ended it with an error, of the kind the engine named where it named one.
/// The agency carries the send and answers with its fault; the rest of the road's reason is the agency's to tell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
  Stopped,
  Limit,
  Outage,
  Transport(String),
  Failed(String),
  Engine {
    reason: String,
    kind: Option<String>,
  },
  /// The round was cut before it ended, not broken: the agency went away under it, or the rest closed its road. Its
  /// round is continued in its room (docs/bmo-window.md, 「Quiet instruction」).
  Cut {
    by: CutBy,
    why: String,
  },
}

/// What cut a round's send before it ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CutBy {
  /// The agency lost the round's send: it went away under it, answered nothing, or kept no end of it.
  Agency,
  /// The rest closed the agent's road while the round worked.
  Rest,
}

impl CutBy {
  /// The word the round's end and its continuation name the cause by.
  pub fn word(self) -> &'static str {
    match self {
      CutBy::Agency => "agency",
      CutBy::Rest => "rest",
    }
  }
}

impl Failure {
  /// Whether the failure counts against the rows and the words its round took: one the agency answered, or a step
  /// of the receiver's own; never one where the agency was unreachable, a rest, or a stop asked
  /// (docs/bmo-window.md, 「Quiet instruction」).
  pub fn counted(&self) -> bool {
    matches!(self, Failure::Failed(_) | Failure::Engine { .. })
  }

  /// The failure as the round's line says it.
  pub fn reason(&self) -> String {
    match self {
      Failure::Stopped => "stopped".to_owned(),
      Failure::Limit => "limit".to_owned(),
      Failure::Outage => "outage".to_owned(),
      Failure::Transport(why)
      | Failure::Failed(why)
      | Failure::Engine { reason: why, .. }
      | Failure::Cut { why, .. } => why.clone(),
    }
  }

  /// The failure as a person reading the journal or the round's record is told it: what the round's line says,
  /// and where a round ended with no reason named, the round log's own words for that, `none given`.
  pub fn said(&self) -> String {
    let said = self.reason();

    if said.trim().is_empty() { super::round_log::NO_REASON.to_owned() } else { said }
  }
}

/// A round's answer as the round reads it: its words, the mode it answered in, the session it went out on, what
/// the session now holds against the window it holds it in, the run whose log holds its calls and what the session
/// held as the round went out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply {
  pub text: String,
  pub mode: Option<String>,
  pub account: Option<String>,
  pub session: Option<String>,
  pub context_tokens: Option<i64>,
  pub context_window: Option<i64>,
  /// The share of the window the session folds at, its supervisor's compaction threshold as the agency
  /// gives it.
  pub fold_ratio: Option<f64>,
  /// Whether the session's program carries its own fold, as the agency says.
  pub folds_itself: bool,
  pub replaced: Vec<SessionReason>,
  pub run: Option<String>,
  /// What the session held as the round went out, which what a round read is counted from.
  pub before: super::round_log::Before,
}

impl Reply {
  /// The share of its window the session's context now fills, where the agency told both.
  pub fn context_ratio(&self) -> Option<f64> {
    match (self.context_tokens, self.context_window) {
      (Some(tokens), Some(window)) if window > 0 => Some(tokens as f64 / window as f64),
      _ => None,
    }
  }
}

/// What a conversation keeps of the session its room's rounds go on: the session it resumes, why it was replaced,
/// what it holds of its context and the message its rounds have read up to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
  /// The lane the session is kept for, by its key: the agent's name for its main lane, an own room's key for a room
  /// keeping a program of its own (docs/unified-bmo.md, 「A room with a program of its own」).
  pub lane: String,
  pub chat_id: i64,
  pub session: Option<String>,
  pub account: Option<String>,
  pub context_tokens: Option<i64>,
  pub replaced: Vec<SessionReason>,
  pub last_consumed_id: Option<i64>,
}

/// What a round hands the session: the composed prompt, the room its round answers in, the road it answers on,
/// the messages it answers and when it took them. The carrying fills what the session's own program needs
/// beside these — its room block — from the receiver's own parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asking {
  pub chat_id: i64,
  pub session: String,
  pub prompt: String,
  pub via: Option<String>,
  pub answers: Vec<i64>,
  pub began: i64,
  /// What the round was built with, each document by its source and its path, which the carrying writes down
  /// beside its run.
  pub context: Vec<(String, String)>,
  /// The round goes on the session as it stands, and no replacement is judged for it: a situation note is written
  /// by the session that answered in the room, whatever is about to become of that session.
  pub standing: bool,
  /// The send is tried once: one the agency does not take fails at once rather than being sent again, since a fold
  /// waits on it.
  pub once: bool,
  /// The round belongs to a handover of the session it goes into, which its send says.
  pub handoff: bool,
}

/// What carries a composed round into the agent's session and answers with what the session said. The agency
/// carries the round; its answer comes back as the round's end. Filled by the module that owns the carrying.
pub trait Carrying: Send + Sync {
  fn carry<'a>(
    &'a self,
    asking: &'a Asking,
    held: &'a Held,
    follower: &'a Follower,
  ) -> BoxFuture<'a, Result<Reply, Failure>>;
}

/// What sends the agent's own words into a room it answers, on the road the round answers on: the number of the
/// message it went out as and its words, or why nothing went out. Filled by the module that owns the send.
pub trait Sending: Send + Sync {
  fn send<'a>(
    &'a self,
    receiver: &'a Receiver,
    outgoing: &'a super::reply::OutgoingReply,
  ) -> BoxFuture<'a, Result<Sent, Unsent>>;
}

/// What writes a session's and its road's records as a round went out, and what folds a session past its window.
/// Filled by the modules that own the notes and the fold.
pub trait Noting: Send + Sync {
  fn note<'a>(
    &'a self,
    receiver: &'a Receiver,
    agent: &'a str,
    held: &'a Held,
    reply: &'a Reply,
    ms: i64,
  ) -> BoxFuture<'a, ()>;
  fn fold<'a>(
    &'a self,
    receiver: &'a Receiver,
    agent: &'a str,
    chat_id: i64,
    held: &'a Held,
    conversations: &'a Conversations,
  ) -> BoxFuture<'a, ()>;
}

/// The health of the rooms' sessions as the conversations read it: whether a room has fallen silent or the rest
/// closes the agent's road, the order a broken run raises, and the minute the failure orders are looked over on.
/// Filled by the module that owns the health.
pub trait Health: Send + Sync {
  fn silenced<'a>(&'a self, receiver: &'a Receiver, agent: &'a str, chat_id: i64) -> BoxFuture<'a, bool>;
  fn road_rests<'a>(&'a self, receiver: &'a Receiver, agent: &'a str) -> BoxFuture<'a, bool>;
  fn failed<'a>(
    &'a self,
    receiver: &'a Receiver,
    agent: &'a str,
    chat_id: i64,
    failure: &'a Failure,
  ) -> BoxFuture<'a, ()>;
  fn orders(&self, receiver: &Receiver);
}

/// What a round's answer went out as, where it went out: the number of its message and its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sent {
  pub message_id: i64,
  pub text: String,
}

/// Why an answer did not reach its room: the reason, and whether the send failed after it may have reached the
/// chat service, so the room may hold it though no number came back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsent {
  pub reason: String,
  pub may_have_gone: bool,
}

impl Unsent {
  /// A send that proved nothing reached the room.
  pub fn nothing_went(reason: impl Into<String>) -> Self {
    Unsent {
      reason: reason.into(),
      may_have_gone: false,
    }
  }
}

/// What a round of a console talk is asked with, and what it answers with (docs/unified-bmo.md, 「Console
/// conversation in the private chat」): the conversations take it as a round of the owner's private chat.
pub trait Talking: Send + Sync {
  fn talk<'a>(&'a self, request: &'a TalkRequest) -> BoxFuture<'a, Result<Option<String>, TalkFailure>>;
}

/// The touch of the quiet rooms' sessions, on the idle stretch the warmer names where it shortens it
/// (docs/bmo-window.md, 「The touch」): the conversations take it behind whatever round is running. The replacement
/// an agent's one session owes is made the same way, where the agent is quiet (docs/unified-bmo.md, 「Replacing the
/// session」).
pub trait Touching: Send + Sync {
  fn touch<'a>(
    &'a self,
    receiver: &'a Receiver,
    agent: &'a str,
    idle_override_ms: Option<i64>,
  ) -> BoxFuture<'a, Result<TouchAnswer, Fault>>;

  /// The replacement the agent's one session owes made now where the agent is quiet: true where one was made,
  /// false where none was owed or a round holds the lock, which makes it once it ends.
  fn settle_owed<'a>(&'a self, receiver: &'a Receiver, agent: &'a str) -> BoxFuture<'a, bool>;

  /// The agent's standing session asked for its handoff, or to close clean, ahead of a fresh session the agency
  /// opens, behind any round of the agent's: the file it wrote, none where it had no session to ask, wrote nothing
  /// or closed clean. `asked` names the room, and the cause and the asker the room's line names.
  fn hand_off<'a>(
    &'a self,
    receiver: &'a Receiver,
    agent: &'a str,
    asked: super::handoff::Request,
  ) -> BoxFuture<'a, Result<Option<super::handoff::Handoff>, Failure>>;
}

/// What the window hands a line a person typed into the agent's program (docs/bmo-window.md, 「A line typed into
/// the program」): the conversations compose it as a round of the owner's private chat.
pub trait Typing: Send + Sync {
  fn typed_line<'a>(
    &'a self,
    receiver: &'a Receiver,
    agent: &'a str,
    text: &'a str,
    session_id: &'a str,
    at_ms: i64,
  ) -> BoxFuture<'a, Result<String, Fault>>;
}

/// What the conversations' own clock looks over on the health policy's minute, for as long as the process stands
/// (docs/answer-checks.md). Filled by the module that owns the failure orders.
pub trait Orders: Send + Sync {
  fn check_failure_orders(&self, receiver: &Receiver, agent: &str);
}

// A conversation as it stands in a room.
struct Conv {
  room: Room,
  buffer: Vec<Inbound>,
  instructions: Vec<String>,
  instruction_ids: Vec<i64>,
  instruction_roads: Vec<String>,
  instruction_events: Vec<SituationEvent>,
  seen: HashSet<i64>,
  asked_at: Option<i64>,
  held: Held,
  first_call: bool,
  answered: bool,
  in_flight: bool,
  window_until: i64,
  timer: Option<JoinHandle<()>>,
  carried: Option<Carried>,
  // How often the words it opened on were given back by a round that failed.
  given_back: i64,
  // Whether the round working here put words in the room with its own `say` calls: such a round ends answered,
  // with no skip written and its window restarted by the send itself.
  said: bool,
  // The last line the working round sent into this room with its own `say`, and the road it went on: the line the
  // `brief` tool summarises during the round, or whose opening the round's end speaks when none did.
  last_line: Option<(Sent, String)>,
  // The round working here, as its own sends read it; none before its send is carried and none once it ends.
  working: Option<Working>,
}

/// The round working in a room, as the round's own `say` sends need it: its name, the moment it began, the road
/// it answers on, and whether it is a notice round whose line the voice briefing speaks.
#[derive(Clone, Debug, PartialEq)]
pub struct Working {
  pub round: String,
  pub began: i64,
  pub via: String,
  pub notice: bool,
}

/// What one `say` of the agent's own round puts into a room it answers: the words as they go out, the send as its
/// asker built it where it is no plain line, the message it answers where the call named one, the road it goes on
/// where the call named one, and how it is said aloud where `speak` asked it.
pub struct Saying {
  pub words: String,
  pub send: Option<ChatSend>,
  pub reply_to: Option<i64>,
  pub via: Option<String>,
  pub spoken: Option<super::spoken::Spoken>,
}

// The verb the road must perform for a send of the round's own words: the one its send speaks, a voice note where
// the words go out said aloud, a line otherwise.
fn send_verb(said: &Saying) -> &'static str {
  match (&said.send, &said.spoken) {
    (Some(ChatSend::Voice { .. }), _) | (None, Some(_)) => "voice",
    (Some(ChatSend::Album { .. }), _) => "album",
    (Some(ChatSend::Document { .. }), _) => "document",
    (Some(ChatSend::Photo { .. }), _) => "photo",
    _ => "text",
  }
}

// The words a round that failed left unread, waiting for the room's next round (docs/messages.md, 「Read
// marker」): the words, what their road said of the room, and how often they were given back.
struct GivenBack {
  words: Vec<Inbound>,
  room: Room,
  times: i64,
}

/// The send of a round that is working, as what is pushed into it grows it: whether this round takes quiet
/// instructions as well as the room's words, the room's messages pushed into it and waiting for the round's marks,
/// the instructions it took with their roads and rows, the paragraphs pushed and the instructions among them as the
/// session read them, whether it still takes more, and the room's messages its own send hands the session and owes
/// a read mark.
pub struct Carried {
  takes_instructions: bool,
  shown: Vec<Inbound>,
  roads: Vec<String>,
  settling: Vec<i64>,
  pushed: Vec<String>,
  pushed_instructions: Vec<String>,
  open: bool,
  pushing: bool,
  // What the push under way took out of the conversation, until the agency answers for it; a cut-off takes it
  // from here.
  taken: Option<Taken>,
  // The rows the round's own send holds in its prompt, and the session carrying the round now, as the agency
  // named its run.
  own: Vec<i64>,
  session: Option<String>,
  // A quiet round: no room's words opened it and it holds only agent-only rows, so nothing of it goes into the room
  // (docs/bmo-window.md, 「Quiet instruction」). Whatever a push puts in makes it a room's round again.
  quiet: bool,
  // The room's messages this round hands its session itself — its batch and the ones carried in as past
  // conversation — which the record marks read once the program is confirmed to have taken them
  // (docs/messages.md, 「Read counts」).
  marks: Vec<i64>,
}

impl Carried {
  /// A working send of a round opened to pushes (docs/bmo-window.md, 「The openings」, `push`): the room's words, and
  /// the quiet instructions too where `takes_instructions`; `roads` are the roads it was opened with.
  pub fn open(takes_instructions: bool, roads: Vec<String>) -> Self {
    Carried {
      takes_instructions,
      shown: vec![],
      roads,
      settling: vec![],
      pushed: vec![],
      pushed_instructions: vec![],
      open: true,
      pushing: false,
      taken: None,
      own: vec![],
      session: None,
      quiet: false,
      marks: vec![],
    }
  }

  /// The rows the round's own send holds in its prompt, written as carried by the session the agency names for it.
  pub fn holding(mut self, own: Vec<i64>) -> Self {
    self.own = own;
    self
  }

  /// The room's messages this round hands its session itself, which the record marks read once the program is
  /// confirmed to have taken them.
  pub fn marks(mut self, message_ids: Vec<i64>) -> Self {
    self.marks = message_ids;
    self
  }

  /// The round marked quiet where `quiet` holds: no room's words opened it and every row it holds is agent-only.
  pub fn quiet(mut self, quiet: bool) -> Self {
    self.quiet = quiet;
    self
  }

  /// The room's messages the round took, shown to the round and settled by its marks (docs/instruction.md, 「What
  /// came in meanwhile」).
  pub fn into_shown(self) -> Vec<Inbound> {
    self.shown
  }
}

// The words and quiet instructions a push took out of the lane's conversations, held with the working round until
// the agency says what became of them.
struct Taken {
  messages: Vec<Inbound>,
  instructions: Vec<String>,
  ids: Vec<i64>,
  roads: Vec<String>,
  events: Vec<SituationEvent>,
}

/// What became of words pushed into a working round: the round took them, its program waits on a person, or they
/// did not go in. The carrying reads the agency's answer to the push and names one of these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AsideOutcome {
  Delivered,
  Waiting,
  Refused,
}

/// The words a working round is offered and the numbers of the room messages they carry, which the send answers
/// beside the ones it began with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
  pub words: String,
  pub answers: Vec<i64>,
}

/// What a working round is offered words through: the words that came for the lane's rooms, composed, where it
/// still takes some, and what became of them once the agency answered.
pub trait Aside: Send + Sync {
  fn offer(&self) -> BoxFuture<'_, Option<Offer>>;

  /// The room's stored files `words` name, which go with them (docs/room-files.md, 「Message files」); none where
  /// the round stands in no room.
  fn files<'a>(&'a self, _words: &'a str) -> BoxFuture<'a, Vec<String>> {
    Box::pin(async { vec![] })
  }

  fn settle(&self, outcome: AsideOutcome) -> BoxFuture<'_, ()>;
}

impl Aside for Follower {
  fn offer(&self) -> BoxFuture<'_, Option<Offer>> {
    Box::pin(Follower::offer(self))
  }

  fn files<'a>(&'a self, words: &'a str) -> BoxFuture<'a, Vec<String>> {
    Box::pin(async move {
      let receiver = self.conversations.receiver();
      let rooms = {
        let offered = self.offered();

        offered
          .as_ref()
          .map(|offered| offered.rooms.clone())
          .unwrap_or_else(|| vec![self.chat_id])
      };
      let mut files: Vec<String> = vec![];

      for room in rooms {
        match crate::receiver::files::named_in(receiver.db(), room, words).await {
          Ok(named) => {
            for path in named {
              if !files.contains(&path) {
                files.push(path);
              }
            }
          }
          Err(why) => {
            eprintln!("chat {room}: the files pushed words name were not read: {}", why.detail);
          }
        }
      }

      files
    })
  }

  fn settle(&self, outcome: AsideOutcome) -> BoxFuture<'_, ()> {
    Box::pin(Follower::settle(self, outcome))
  }
}

impl From<Said> for AsideOutcome {
  fn from(said: Said) -> Self {
    match said {
      Said::Delivered => Self::Delivered,
      Said::Waiting => Self::Waiting,
      Said::Refused => Self::Refused,
    }
  }
}

/// A quiet instruction with the row it came as and the events its delivery carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quiet {
  pub id: i64,
  pub text: String,
  pub events: Vec<SituationEvent>,
}

/// What came into a room while its round waited, taken now for the round that waited.
#[derive(Clone, Debug, Default)]
pub struct Waiting {
  pub words: Vec<Inbound>,
  pub quiet: Vec<Quiet>,
}

impl Conv {
  // When the earliest of the words it holds, those queued, was sent, in epoch milliseconds.
  fn earliest_held(&self) -> Option<i64> {
    self.buffer.iter().map(|message| message.sent_at).min()
  }

  // The numbers of the room's words it holds and no round has answered.
  fn words_held(&self) -> Vec<i64> {
    self.buffer.iter().map(|message| message.message_id).collect()
  }

  // Words a push took that the round did not, back at the front of what waits, in the order they came.
  fn give_back(
    &mut self,
    messages: Vec<Inbound>,
    instructions: Vec<String>,
    ids: Vec<i64>,
    roads: Vec<String>,
    events: Vec<SituationEvent>,
  ) {
    self.buffer.splice(0..0, messages);
    self.instructions.splice(0..0, instructions);
    self.instruction_ids.splice(0..0, ids);
    self.instruction_roads.splice(0..0, roads);
    self.instruction_events.splice(0..0, events);
  }

  // The words a failed round left for this conversation, at the front of what waits, under the room their road
  // spoke of.
  fn take_back(&mut self, back: GivenBack) {
    let words: Vec<Inbound> =
      back.words.into_iter().filter(|message| self.seen.insert(message.message_id)).collect();

    self.buffer.splice(0..0, words);
    self.room = back.room;
    self.given_back = back.times;
  }

  fn new(_chat_id: i64, room: Room, held: Held) -> Self {
    Self {
      room,
      buffer: vec![],
      instructions: vec![],
      instruction_ids: vec![],
      instruction_roads: vec![],
      instruction_events: vec![],
      seen: HashSet::new(),
      asked_at: None,
      held,
      first_call: true,
      answered: false,
      in_flight: false,
      window_until: 0,
      timer: None,
      carried: None,
      given_back: 0,
      said: false,
      last_line: None,
      working: None,
    }
  }
}

// How a room's conversation stood before a quiet round was opened in it.
struct Stood {
  opened: bool,
  in_flight: bool,
  said: bool,
  working: Option<Working>,
  carried: Option<Carried>,
}

// A round under way, counted until it is dropped.
struct UnderWay(Conversations);

impl Drop for UnderWay {
  fn drop(&mut self) {
    let mut state = self.0.state();

    state.rounds = state.rounds.saturating_sub(1);
  }
}

/// The round a supervisor carries now, as far as it is anyone's own: the room it answers in, the senders of the
/// people's words it holds, whether it holds words brought in from elsewhere — an answer relayed out of another
/// room, a line the record keeps under another agent's name, or a line whose agent that record could not be read
/// for — and whether it holds a people's word the record gives no sender number to, which stands for nobody the
/// receiver can ask about. The one thing it is read for is the route naming the account an agent's verbs act as,
/// which settles from these whether the round is one person's own, so a tool of that person's own data acts for him
/// and for nobody else (docs/api.md, 「Supervisors」). Nor are `in_round`, `busy`, `round_room` or what a send of
/// the round holds open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answering {
  pub room: i64,
  pub peoples: HashSet<i64>,
  pub brought_in: bool,
  pub unattributed: bool,
}

impl Answering {
  /// A round answering no person's words in the room `room`: a notice, a quiet instruction or an agent's line.
  pub fn of(room: i64) -> Self {
    Answering {
      room,
      peoples: HashSet::new(),
      brought_in: false,
      unattributed: false,
    }
  }

  /// The same round holding the words of `peoples`.
  pub fn holding(mut self, peoples: impl IntoIterator<Item = i64>) -> Self {
    self.peoples.extend(peoples);

    self
  }

  /// The same round holding words brought in from another room or another agent, or words whose agent the record
  /// could not be read for, which are nobody's own anywhere.
  pub fn brought_in(mut self) -> Self {
    self.brought_in = true;

    self
  }

  /// The same round holding a people's word the record gives no sender number to, which is somebody else's: nobody
  /// answers for it.
  pub fn unattributed(mut self) -> Self {
    self.unattributed = true;

    self
  }
}

/// The round a supervisor carries now, standing in its conversations for as long as this guard does. It is written
/// under the lane's round lock, which keeps one round of a supervisor's lane going at a time, and goes before that lock
/// is given back — on an error, a cancelled future or a reset the guard is dropped with the round's future, so no
/// round is ever left recorded after it ended.
pub struct AnsweringRound(Conversations);

impl Drop for AnsweringRound {
  fn drop(&mut self) {
    let mut state = self.0.state();

    state.answering = None;
    state.heard.clear();
  }
}

/// One person's message a round holds: its room, its number there and who said it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeardMessage {
  pub room: i64,
  pub message_id: i64,
  pub sender: i64,
}

/// Whose a set of messages is: the senders of its people's words, whether it holds a people's word the record
/// gives no sender number to, whether it holds words brought in from elsewhere, and which of its messages are
/// known to be a person's, each with its sender.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lines {
  pub peoples: Vec<i64>,
  pub unattributed: bool,
  pub brought_in: bool,
  pub messages: Vec<HeardMessage>,
}

impl Lines {
  /// The lines of `batch`, judged from what the record answered about each line's agent. A line the record keeps
  /// under another agent's name is one brought in, and a people's line it gives no sender number to is somebody
  /// else's: its speaker answers for nobody, so the round that holds it is not one person's own. Where the answer
  /// could not be read at all, no line is known to be an agent's and every one has to stand for a person's — in a
  /// room read through a person's own account the agent's words carry that person's number, so an unreadable read
  /// would hand another agent's words to one person's guard. Such a read is held to have brought words in from
  /// elsewhere, the way a relayed instruction is held to be one where its own row cannot be consulted.
  pub fn of(agent: &str, batch: &[Inbound], record: Result<HashMap<i64, String>, Fault>) -> Self {
    let (kept, unreadable) = match record {
      Ok(kept) => (kept, false),
      Err(_) => (HashMap::new(), true),
    };
    let said: Vec<&Inbound> = batch.iter().filter(|line| !kept.contains_key(&line.message_id)).collect();

    // A line that may be an agent's is left out: this list opens what a person may ask, where `peoples` closes it.
    let messages = said
      .iter()
      .filter(|_| !unreadable)
      .filter_map(|line| {
        Some(HeardMessage {
          room: line.chat_id,
          message_id: line.message_id,
          sender: line.sender_id?,
        })
      })
      .collect();

    Lines {
      messages,
      peoples: said.iter().filter_map(|line| line.sender_id).collect(),
      unattributed: said.iter().any(|line| line.sender_id.is_none()),
      brought_in: unreadable || kept.values().any(|named| named.trim() != agent.trim()),
    }
  }
}

#[derive(Default)]
struct State {
  active: HashMap<i64, Conv>,
  // The rounds under way, each from the moment it takes the round lock to the moment it gives it back, the
  // replacement it may make after its last round included.
  rounds: usize,
  // The round the agent carries now: whose words it answers, in which room, for as long as its guard stands.
  answering: Option<Answering>,
  // The people's messages that round holds, by which a message a call names is judged (`owner_order`).
  heard: Vec<HeardMessage>,
  // Each room's words the queue is gathering.
  queue: HashMap<i64, Vec<Inbound>>,
  // How many gathered batches have left the queue and not yet reached their conversation.
  delivering: usize,
  // The end of the window each call opened before its conversation stood, which that conversation takes over.
  called_windows: HashMap<i64, i64>,
  // Why each room's session was last replaced, which its next round is told.
  woken: HashMap<i64, String>,
  // Every fold running now, by room.
  folding: HashSet<i64>,
  // The sessions the journal was told carry their own fold, so it is told once for each.
  folds_itself: HashSet<String>,
  // The speaker each room's rounds are shown as: the agent's name and the number its words are filed under there.
  speakers: HashMap<i64, Value>,
  // The round each room stands as in the live picture while it runs, which the words it takes move on.
  pictured: HashMap<i64, u64>,
  // The agent's own runs going now, by name with the room each runs for, which a reset or a room's removal
  // stands its cancellation over.
  going: HashMap<String, i64>,
  // The messages of each room that reached the session on its open window alone, which the agent judges first.
  // The words a failed round left unread in each room, which the room's next conversation opens on.
  given_back: HashMap<i64, GivenBack>,
  // The rooms whose next round the lane has taken upon itself to open once the reopen wait has passed, so one
  // wait stands for a room however many rounds fail over it.
  reopening: HashSet<i64>,
}

impl State {
  // Words a push took, each room's back at the front of its own conversation's waiting words; the working room's
  // quiet instructions and their rows go back with its words.
  fn give_back(
    &mut self,
    working: i64,
    messages: Vec<Inbound>,
    instructions: Vec<String>,
    ids: Vec<i64>,
    roads: Vec<String>,
    events: Vec<SituationEvent>,
  ) {
    let mut working_messages = vec![];
    let mut others: Vec<(i64, Vec<Inbound>)> = vec![];

    for message in messages {
      if message.chat_id == working {
        working_messages.push(message);
      } else if let Some((_, waiting)) = others.iter_mut().find(|(room, _)| *room == message.chat_id) {
        waiting.push(message);
      } else {
        others.push((message.chat_id, vec![message]));
      }
    }

    for (room, waiting) in others {
      if let Some(conv) = self.active.get_mut(&room) {
        conv.give_back(waiting, vec![], vec![], vec![], vec![]);
      }
    }

    if let Some(conv) = self.active.get_mut(&working) {
      conv.give_back(working_messages, instructions, ids, roads, events);
    }
  }

  // What the working room's push under way took, back to each room that owns a part of it.
  fn give_back_taken(&mut self, working: i64) {
    let taken = self
      .active
      .get_mut(&working)
      .and_then(|conv| conv.carried.as_mut())
      .and_then(|carried| carried.taken.take());

    if let Some(taken) = taken {
      self.give_back(working, taken.messages, taken.instructions, taken.ids, taken.roads, taken.events);
    }
  }

  // What the working room's push under way takes out of the lane's conversations: the working room's quiet
  // instructions where the round takes them, and every room's waiting words, held with the working round until the
  // agency answers. Returns the instructions and row ids taken; none where there is nothing to push, with every word
  // back in its own room.
  fn take_push(&mut self, working: i64, messages: Vec<Inbound>) -> Option<(Vec<String>, Vec<i64>)> {
    let takes = self
      .active
      .get(&working)
      .and_then(|conv| conv.carried.as_ref())
      .map(|carried| carried.takes_instructions);

    let Some(takes) = takes else {
      self.give_back(working, messages, vec![], vec![], vec![], vec![]);

      return None;
    };

    let (instructions, ids, roads, events) = {
      let conv = self.active.get_mut(&working)?;

      if takes {
        (
          std::mem::take(&mut conv.instructions),
          std::mem::take(&mut conv.instruction_ids),
          std::mem::take(&mut conv.instruction_roads),
          std::mem::take(&mut conv.instruction_events),
        )
      } else {
        Default::default()
      }
    };

    if messages.is_empty() && instructions.is_empty() {
      if let Some(conv) = self.active.get_mut(&working) {
        conv.give_back(messages, instructions, ids, roads, events);

        if let Some(carried) = conv.carried.as_mut() {
          carried.pushing = false;
        }
      }

      return None;
    }

    let built = (instructions.clone(), ids.clone());

    if self.active.get(&working).and_then(|conv| conv.carried.as_ref()).is_none() {
      self.give_back(working, messages, instructions, ids, roads, events);

      return None;
    }

    let conv = self.active.get_mut(&working)?;
    let carried = conv.carried.as_mut()?;

    carried.taken = Some(Taken {
      messages,
      instructions,
      ids,
      roads,
      events,
    });

    Some(built)
  }
}

/// A run of an agent's own named as going until this is dropped.
pub struct Going {
  conversations: Conversations,
  run: String,
}

impl Drop for Going {
  fn drop(&mut self) {
    self.conversations.state().going.remove(&self.run);
  }
}

/// Every room's queue of an agent's conversations kept gathering until this is dropped.
pub struct QueueHold {
  _held: tokio::sync::OwnedRwLockWriteGuard<()>,
}

/// What a reset cut off of an agent's conversations: the rows of the quiet instructions let go unread, and the
/// runs of its own going then.
#[derive(Debug, Default)]
pub struct CutOff {
  pub instructions: Vec<i64>,
  pub going: Vec<String>,
}

// What a round of the pump keeps of itself: the rows it settles, and the words it took with the read mark as it
// stood, which a failure gives back.
#[derive(Default)]
pub struct Record {
  settling: Vec<i64>,
  // The words the round took, and where the read mark stood before it took them.
  took: Vec<Inbound>,
  read_before: Option<i64>,
}

struct Inner {
  /// The lane whose conversations these are: its agent, and the room it keeps a program of its own for where it
  /// is one room's own.
  lane: Lane,
  /// The lane's key, the id of its session at the agency.
  key: String,
  receiver: Receiver,
  hooks: Arc<dyn Hooks>,
  timings: Timings,
  state: Mutex<State>,
  round: tokio::sync::Mutex<()>,
  // Read by every room's queue as its delay is up, before it hands over what it gathered: whoever holds it
  // written keeps every queue gathering until it lets go.
  queue_hold: Arc<tokio::sync::RwLock<()>>,
  carrying: Arc<dyn Carrying>,
  sending: Arc<dyn Sending>,
  noting: Arc<dyn Noting>,
  health: Arc<dyn Health>,
  orders: Arc<dyn Orders>,
  // Rung as words or a quiet instruction come in.
  arrived: tokio::sync::Notify,
}

/// One lane of a conversational agent's conversations, every room's of the lane in one: cloned freely, every clone
/// the same.
#[derive(Clone)]
pub struct Conversations(Arc<Inner>);

impl Conversations {
  /// An agent's conversations on the receiver's own parts of a round: its rounds carried into the agency's
  /// sessions, its answers made into messages by the instruction stages and sent on the road they answer on, its
  /// sessions noted and folded, and the health and failure orders of its rooms. The
  /// talk and the touch are the conversations' own, taken behind whatever round is running, and so is the typed
  /// line, composed at once.
  ///
  /// `lane` is the lane's key: the agent's name for its main lane, `<agent>@own-<room>` for a room keeping a
  /// program of its own (docs/unified-bmo.md, 「A room with a program of its own」).
  pub fn new(receiver: Receiver, hooks: Arc<dyn Hooks>, timings: Timings, lane: &str) -> Self {
    let lane = Lane::of_key(lane);

    Self(Arc::new(Inner {
      key: lane.key(),
      lane,
      carrying: Arc::new(Carry::looking_every(receiver.clone(), timings.look)),
      sending: Arc::new(Sender::new(receiver.clone())),
      noting: Arc::new(Noter::new(receiver.clone())),
      health: Arc::new(RoomHealth::new(receiver.clone())),
      orders: Arc::new(FailureOrders::new(receiver.clone())),
      receiver,
      hooks,
      timings,
      state: Mutex::new(State::default()),
      arrived: tokio::sync::Notify::new(),
      round: tokio::sync::Mutex::new(()),
      queue_hold: Arc::default(),
    }))
  }

  /// Holds every room's queue gathering past its delay until the hold is dropped, so what is said meanwhile joins
  /// the one batch the queue hands over once it is let go (docs/wake.md, 「The room's queue and the round」).
  pub async fn hold_queues(&self) -> QueueHold {
    QueueHold {
      _held: self.0.queue_hold.clone().write_owned().await,
    }
  }

  /// The agent whose conversations these are.
  pub fn agent(&self) -> &str {
    self.0.lane.agent()
  }

  /// The key of the lane whose conversations these are, the id of its session at the agency: the agent's name for
  /// its main lane. Everything the receiver keeps of the lane's session is kept under it.
  pub fn lane(&self) -> &str {
    &self.0.key
  }

  /// The room whose own lane these conversations are, none for the agent's main lane.
  pub fn own_room(&self) -> Option<i64> {
    self.0.lane.own_room()
  }

  fn state(&self) -> MutexGuard<'_, State> {
    self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
  }

  pub fn receiver(&self) -> Receiver {
    self.0.receiver.clone()
  }

  /// The owner as a sender.
  pub fn owner(&self) -> i64 {
    self.0.receiver.owner_id()
  }

  /// The private room of the account the conversations' agent belongs to, found afresh; none where it has none.
  pub async fn own_account_room(&self) -> Option<i64> {
    crate::accounts::agents_private_room(&self.0.receiver, self.agent()).await
  }

  /// Every event of a room goes out as the agent's own: under the speaker its rounds there are shown as.
  pub(crate) fn publish(&self, event: Value) {
    self.0.receiver.news().publish(&self.under_speaker(event));
  }

  // An event of a room's working round that also stands, in `slot`, for a screen that connects later.
  fn publish_standing(&self, slot: u64, event: Value) {
    self.0.receiver.news().publish_standing(slot, &self.under_speaker(event));
  }

  // An event as the room's speaker tells it.
  fn under_speaker(&self, event: Value) -> Value {
    let speaker = event
      .get("chatId")
      .and_then(Value::as_i64)
      .and_then(|chat_id| self.state().speakers.get(&chat_id).cloned());

    told_as(event, speaker)
  }

  // The room shown typing on its own road, or no longer, and the stream told the answerer's mark at the same moments
  // (docs/receiver.md, 「Typing and presence」).
  async fn shown_typing(&self, chat_id: i64, on: bool) {
    let speaker = self.state().speakers.get(&chat_id).cloned();

    crate::presence::taken::answerer(&self.0.receiver, chat_id, self.agent(), speaker, on);
    self.0.hooks.typing(self.agent(), chat_id, on).await;
  }

  // The speaker the agent's rounds in a room are shown as, read again as each round begins.
  async fn speaker_in(&self, chat_id: i64) -> Result<(), String> {
    let speaker = speaker(&self.0.receiver, self.agent(), chat_id).await?;

    self.state().speakers.insert(chat_id, speaker);

    Ok(())
  }

  /// What the room queue is gathering for a room and has not yet handed to its conversation.
  pub fn gathering(&self, chat_id: i64) -> Vec<Inbound> {
    self.state().queue.get(&chat_id).cloned().unwrap_or_default()
  }

  /// A run of the agent's own in a room named as going until what this answers is dropped
  /// (docs/wake.md, 「An agent's reset」).
  pub fn going(&self, run: &str, chat_id: i64) -> Going {
    self.state().going.insert(run.to_owned(), chat_id);

    Going {
      conversations: self.clone(),
      run: run.to_owned(),
    }
  }

  /// Everything waiting for the agent's rounds in every room let go unread, as its reset cuts it off: the words the
  /// queue gathers, those a conversation holds or waits on and those a push took for a working round the agency
  /// has not answered for, and its quiet instructions, among them a push's, whose rows it answers with the runs of
  /// its own going now (docs/wake.md, 「An agent's reset」).
  pub fn cut_off(&self) -> CutOff {
    let mut state = self.state();
    let mut rooms: Vec<i64> = state.queue.drain().map(|(chat_id, _)| chat_id).collect();
    let mut instructions = vec![];

    state.given_back.clear();
    state.reopening.clear();

    for (chat_id, conv) in &mut state.active {
      rooms.push(*chat_id);
      conv.buffer.clear();
      conv.instructions.clear();
      conv.instruction_roads.clear();
      conv.instruction_events.clear();
      instructions.append(&mut conv.instruction_ids);

      if let Some(taken) = conv.carried.as_mut().and_then(|carried| carried.taken.take()) {
        rooms.extend(taken.messages.iter().map(|message| message.chat_id));
        instructions.extend(taken.ids);
      }
    }

    let going = state.going.keys().cloned().collect();

    drop(state);

    for chat_id in rooms {
      self.0.receiver.news().drop_queued(chat_id);
    }

    CutOff {
      instructions,
      going,
    }
  }

  /// Everything the agent keeps of a room forgotten, as the room's registration is removed (docs/receiver.md,
  /// 「Removing a room's registration」): its conversation and timer, the words gathering for it, its window, why
  /// its session was replaced, its fold, its speaker and the fold failure it was told of. Nothing is written to the
  /// archive, whose rows the removal takes in its own write.
  pub async fn forget_room(&self, chat_id: i64) {
    let conv = {
      let mut state = self.state();

      state.queue.remove(&chat_id);
      state.given_back.remove(&chat_id);
      state.called_windows.remove(&chat_id);
      state.woken.remove(&chat_id);
      state.folding.remove(&chat_id);
      state.speakers.remove(&chat_id);
      state.active.remove(&chat_id)
    };

    if let Some(timer) = conv.and_then(|mut conv| conv.timer.take()) {
      timer.abort();
    }

    self.shown_typing(chat_id, false).await;
  }

  /// Whether a conversation stands in the room.
  pub fn is_active(&self, chat_id: i64) -> bool {
    self.state().active.contains_key(&chat_id)
  }

  /// Whether nothing is waiting or running: no words gathering or on their way to the conversation they wake,
  /// no round in flight, no wait holding words for a round still to come, nothing a conversation still has to
  /// read.
  pub fn idle(&self) -> bool {
    let state = self.state();

    state.rounds == 0
      && state.queue.is_empty()
      && state.delivering == 0
      && state.folding.is_empty()
      && state
        .active
        .values()
        .all(|conv| !conv.in_flight && conv.buffer.is_empty() && conv.instructions.is_empty())
  }

  /// Whether no words of any room wait for the agent: nothing gathering, on its way, or left unread for a round
  /// still to come.
  fn quiet(&self) -> bool {
    let state = self.state();

    state.queue.is_empty()
      && state.delivering == 0
      && state.active.values().all(|conv| conv.buffer.is_empty() && conv.instructions.is_empty())
  }

  /// The replacement the agent's one session owes made now where the agent is quiet, behind its round: true where
  /// one was made. A round holding the lock makes it once it ends.
  pub async fn settle_owed(&self) -> bool {
    let Ok(held) = self.0.round.try_lock() else {
      return false;
    };
    let settled = self.settle_owed_behind_round(None).await;

    drop(held);
    settled
  }

  // The owed replacement made by whoever holds the agent's round, where no words wait; words that arrive while
  // it is made wait for the fresh session, and words failed rounds gave back go to it. `behind` is the room of the
  // round that just ended, where a round's end makes it.
  async fn settle_owed_behind_round(&self, behind: Option<i64>) -> bool {
    if !self.quiet() {
      return false;
    }

    let replaced = super::ask::replace_owed(&self.0.receiver, self.lane(), behind).await;

    if replaced {
      self.hand_given_back(None).await;
    }

    replaced
  }

  /// The agent's standing session asked for its handoff ahead of a fresh session the agency opens
  /// (docs/unified-bmo.md, 「Replacing the session」), behind the agent's send as an owed replacement is: a round
  /// doing its own work between two of its sends is waited for, and words that arrive meanwhile wait for the
  /// fresh session. A round that itself waits on the agency is not waited for, since the send it waits on cannot
  /// end before the handoff is answered; it keeps the agent's send while the asking goes. Once it is asked, the
  /// words failed rounds gave back go to the fresh session's first send in their rooms. The room's line for it
  /// goes to the room `asked` names, else the room of the round it was asked behind, else the owner's private room.
  pub async fn hand_off(
    &self,
    asked: super::handoff::Request,
  ) -> Result<Option<super::handoff::Handoff>, Failure> {
    let held = tokio::select! {
      biased;
      guard = self.0.round.lock() => Some(guard),
      () = self.0.receiver.round_at_agency(self.lane()) => None,
    };
    let behind = self.round_room();
    let handed = Carry::new(self.0.receiver.clone()).hand_off(self.lane(), asked, behind).await;

    if handed.is_ok() {
      self.hand_given_back(None).await;
    }

    drop(held);
    handed
  }

  // The room of a round under way, where one is: the round an asking made meanwhile stands behind.
  fn round_room(&self) -> Option<i64> {
    let state = self.state();
    let mut rooms: Vec<i64> = state
      .active
      .iter()
      .filter(|(_, conv)| conv.in_flight)
      .map(|(chat_id, _)| *chat_id)
      .collect();

    rooms.sort_unstable();
    rooms.first().copied()
  }

  // The words failed rounds gave back while the agent's old session stood, each room's put at the front of what
  // waits for its next send and that send opened on them, so the fresh session's first send in the room holds
  // them as its new messages (docs/messages.md, 「Read marker」). The failures the old session counted on them are
  // cleared. `except` is a room whose words a round failed on the fresh session gave back, left as they stand.
  // Called by whoever holds the agent's round: the rounds it opens wait for it.
  async fn hand_given_back(&self, except: Option<i64>) {
    let backs: Vec<(i64, GivenBack)> = {
      let mut state = self.state();
      let rooms: Vec<i64> =
        state.given_back.keys().copied().filter(|chat_id| Some(*chat_id) != except).collect();

      rooms
        .into_iter()
        .filter_map(|chat_id| state.given_back.remove(&chat_id).map(|back| (chat_id, back)))
        .collect()
    };

    for (chat_id, back) in backs {
      let back = GivenBack { times: 0, ..back };
      let held = self.held_session(chat_id).await;
      let window = self.window_ms().await;
      let pumps = {
        let mut state = self.state();

        match state.active.entry(chat_id) {
          std::collections::hash_map::Entry::Occupied(mut standing) => {
            let conv = standing.get_mut();

            conv.take_back(back);
            !conv.in_flight
          }
          std::collections::hash_map::Entry::Vacant(vacant) => {
            let mut conv = Conv::new(chat_id, back.room, held);

            conv.take_back(back);
            self.set_deadline(&mut conv, chat_id, window);
            vacant.insert(conv);
            true
          }
        }
      };

      println!(
        "chat {chat_id}: the words a failed round gave back go to {}'s fresh session",
        self.agent()
      );

      if pumps {
        self.spawn_pump(chat_id);
      }
    }
  }

  // The fixed line telling a room its words wait for the fresh session, said as the agent.
  async fn say_tidying(&self, chat_id: i64) {
    let receiver = &self.0.receiver;
    let line = receiver_codes::FixedLine::MemoryTidying;

    if let Err(why) = receiver.speech().say_line(chat_id, &line).await {
      eprintln!("chat {chat_id}: the memory-tidying line was not said: {why}");
    }
  }

  // A round counted among those under way for as long as the guard stands.
  fn round_under_way(&self) -> UnderWay {
    self.state().rounds += 1;

    UnderWay(self.clone())
  }

  // The round this supervisor carries now, written down for as long as the guard this answers stands. The agent's
  // round lock keeps one round of it going at a time, so one record stands at most.
  fn begin_answering(&self, answering: Answering, heard: Vec<HeardMessage>) -> AnsweringRound {
    let mut state = self.state();

    state.answering = Some(answering);
    state.heard = heard;
    drop(state);

    AnsweringRound(self.clone())
  }

  // How long the agent's window runs, read as each window opens so a change to its row reaches the next.
  async fn window_ms(&self) -> i64 {
    if let Some(window) = self.0.timings.window {
      return window.as_millis() as i64;
    }

    let listed = self.0.receiver.agents().await.ok();
    let row = listed
      .as_ref()
      .and_then(|listed| listed.agents.iter().find(|one| one.name == self.agent()));
    // The policy's span stands wherever the agent's row names none, the row being found or not.
    let seconds = row
      .and_then(|row| row.row.get("windowSeconds").and_then(Value::as_i64))
      .unwrap_or(CHAT_ROUND.conversation.window_seconds);

    seconds * 1000
  }

  async fn window_until(&self, chat_id: i64) -> i64 {
    wake::agents::window_until(self.0.receiver.db(), chat_id, self.agent())
      .await
      .ok()
      .unwrap_or(0)
  }

  async fn set_window(&self, chat_id: i64, until: i64) {
    let written = wake::agents::set_window(self.0.receiver.db(), chat_id, self.agent(), until).await;

    if let Err(why) = written {
      eprintln!("chat {chat_id}: the window could not be written: {why}");
    } else if until > 0 {
      self.0.receiver.news().window(chat_id);
      wake::agents::watch_window(&self.0.receiver, chat_id, self.agent(), until);
    }
  }

  // The session the room's rounds go on: the one the agent's row keeps, resumed where one stands.
  pub async fn held_session(&self, chat_id: i64) -> Held {
    Held {
      lane: self.lane().to_owned(),
      chat_id,
      session: None,
      account: None,
      context_tokens: None,
      replaced: vec![],
      last_consumed_id: None,
    }
  }

  async fn remember_room(&self, chat_id: i64) {
    if !unified_session(&self.0.receiver, self.agent()).await {
      return;
    }

    if let Err(why) = run(
      self.0.receiver.db(),
      r#"INSERT INTO "bmo_rooms" VALUES ($1) ON CONFLICT DO NOTHING"#,
      vec![chat_id.into()],
    )
    .await
    {
      eprintln!("chat {chat_id}: the room could not be remembered: {}", why.detail);
    }
  }

  // The deadline the window stands until.
  fn set_deadline(&self, conv: &mut Conv, chat_id: i64, ms: i64) {
    if let Some(timer) = conv.timer.take() {
      timer.abort();
    }

    let this = self.clone();

    conv.timer = Some(tokio::spawn(async move {
      tokio::time::sleep(Duration::from_millis(ms.max(0) as u64)).await;
      Box::pin(this.on_deadline(chat_id)).await;
    }));
  }

  async fn restart_timer(&self, chat_id: i64) {
    let ms = self.window_ms().await;
    let mut state = self.state();

    if let Some(conv) = state.active.get_mut(&chat_id) {
      self.set_deadline(conv, chat_id, ms);
    }
  }

  async fn restart_window(&self, chat_id: i64) {
    self.restart_timer(chat_id).await;

    let until = now_ms() + self.window_ms().await;

    if let Some(conv) = self.state().active.get_mut(&chat_id) {
      conv.window_until = until;
    }

    self.set_window(chat_id, until).await;
  }

  async fn on_deadline(&self, chat_id: i64) {
    let closes = {
      let mut state = self.state();
      let Some(conv) = state.active.get_mut(&chat_id) else {
        return;
      };

      // The deadline has come: its timer is the task running this, which nothing is to abort now.
      drop(conv.timer.take());

      conv.answered && conv.buffer.is_empty() && conv.instructions.is_empty() && !conv.in_flight
    };

    if closes {
      self.close(chat_id).await;
      return;
    }

    let pumps = self.state().active.get(&chat_id).is_some_and(|conv| !conv.in_flight);

    // The round the deadline sets going is no part of the deadline's own task.
    if pumps {
      self.spawn_pump(chat_id);
    }
  }

  /// A room's message joins its queue rather than waking the session at once; a message that calls the agent opens
  /// the room's window now, so what the caller adds meanwhile is let in (docs/wake.md, 「The room's queue and the
  /// round」).
  pub async fn enqueue(&self, message: Inbound, room: Room, opens_window: bool) {
    let chat_id = message.chat_id;

    if opens_window {
      self.open_window(chat_id).await;
    }

    let mut state = self.state();

    // From here until a round takes it the message stands queued in the picture (docs/receiver.md, 「The event
    // stream」).
    if !state.active.get(&chat_id).is_some_and(|conv| conv.seen.contains(&message.message_id)) {
      self.0.receiver.news().queue_message(chat_id, message.message_id);
    }

    match state.queue.get_mut(&chat_id) {
      Some(gathering) => gathering.push(message),
      None => {
        let this = self.clone();
        let delay = self.0.timings.queue;

        state.queue.insert(chat_id, vec![message]);
        tokio::spawn(async move {
          tokio::time::sleep(delay).await;
          drop(this.0.queue_hold.read().await);

          // The batch counts as delivering from the moment it leaves the queue, under the same lock, so no moment
          // finds it in neither while its conversation is still being woken.
          let gathered = {
            let mut state = this.state();

            state.delivering += 1;
            state.queue.remove(&chat_id).unwrap_or_default()
          };

          Box::pin(this.deliver(chat_id, gathered, room)).await;
          this.state().delivering -= 1;
        });
      }
    }
  }

  // A call opens its room's window: a conversation already running takes it as its own; otherwise the window is
  // written down at once and the conversation the queue is about to wake takes it over.
  async fn open_window(&self, chat_id: i64) {
    if self.is_active(chat_id) {
      self.restart_window(chat_id).await;
      return;
    }

    let until = now_ms() + self.window_ms().await;

    if self.window_until(chat_id).await < until {
      self.set_window(chat_id, until).await;
    }

    self.state().called_windows.insert(chat_id, until);
  }

  async fn deliver(&self, chat_id: i64, batch: Vec<Inbound>, room: Room) {
    self.publish(json!({
      "type": "queued",
      "chatId": chat_id,
      "messageId": batch.last().map(|message| message.message_id),
      "detail": format!("{} message(s)", batch.len()),
    }));

    if self.is_active(chat_id) {
      self.state().called_windows.remove(&chat_id);

      for message in batch {
        self.forward(message).await;
      }

      return;
    }

    self.wake(batch, room).await;
  }

  /// A room's conversation woken by the words it was handed.
  pub async fn wake(&self, seed: Vec<Inbound>, room: Room) {
    let Some(first) = seed.first().cloned() else {
      return;
    };
    let chat_id = first.chat_id;

    if self.is_active(chat_id) {
      for message in seed {
        self.forward(message).await;
      }

      return;
    }

    self.remember_room(chat_id).await;

    let held = self.held_session(chat_id).await;
    let window = self.window_ms().await;
    let pumps = {
      let mut state = self.state();

      if state.active.contains_key(&chat_id) {
        false
      } else {
        let called = state.called_windows.remove(&chat_id).unwrap_or(0);
        let mut conv = Conv::new(chat_id, room, held);

        for message in seed {
          if conv.seen.insert(message.message_id) {
            conv.buffer.push(message);
          }
        }

        if let Some(back) = state.given_back.remove(&chat_id) {
          conv.take_back(back);
        }

        conv.window_until = called;
        self.set_deadline(&mut conv, chat_id, window);
        state.active.insert(chat_id, conv);
        self.ring();
        true
      }
    };

    if pumps {
      self.spawn_pump(chat_id);
    }
  }

  // Words or a quiet instruction have just come in: the working round's look pushes them without waiting for its
  // next tick. The permit is kept where no look waits yet.
  fn ring(&self) {
    self.0.arrived.notify_one();
  }

  async fn forward(&self, message: Inbound) {
    let chat_id = message.chat_id;
    let (restarts, pumps) = {
      let mut state = self.state();
      let Some(conv) = state.active.get_mut(&chat_id) else {
        return;
      };

      if !conv.seen.insert(message.message_id) {
        return;
      }

      conv.buffer.push(message);
      self.ring();

      // The conversation lives on while its room is let in, but the room speaking does not open the window.
      let restarts = conv.answered;

      if restarts {
        conv.answered = false;
      }

      (restarts, !conv.in_flight)
    };

    if restarts {
      self.restart_timer(chat_id).await;
    }

    if pumps {
      self.spawn_pump(chat_id);
    }
  }

  /// A quiet instruction joins the room's own session like a message, but consumes nothing and is never seen in
  /// the room; a row of the archive's is settled once the round that takes it has ended.
  pub async fn instruct(
    &self,
    chat_id: i64,
    text: String,
    id: Option<i64>,
    via: Option<String>,
    events: Vec<SituationEvent>,
  ) {
    self.remember_room(chat_id).await;
    println!("quiet instruction for chat {chat_id}: {}", text.split('\n').next().unwrap_or_default());

    let (exists, pumps) = {
      let mut state = self.state();

      match state.active.get_mut(&chat_id) {
        Some(conv) => {
          conv.instructions.push(text.clone());
          conv.instruction_ids.extend(id);
          conv.instruction_roads.extend(via.clone());
          conv.instruction_events.extend(events.clone());
          self.ring();
          (true, !conv.in_flight)
        }
        None => (false, false),
      }
    };

    if exists {
      if pumps {
        self.spawn_pump(chat_id);
      }

      return;
    }

    let room = Room {
      identity: None,
      private_to: None,
      sealed: false,
    };
    let held = self.held_session(chat_id).await;
    let window = self.window_ms().await;
    let pumps = {
      let mut state = self.state();

      // The words a failed round left unread open the conversation with the instruction.
      let back = if state.active.contains_key(&chat_id) {
        None
      } else {
        state.given_back.remove(&chat_id)
      };

      // A conversation another word opened meanwhile takes the instruction as its own.
      match state.active.entry(chat_id) {
        std::collections::hash_map::Entry::Occupied(mut standing) => {
          let conv = standing.get_mut();

          conv.instructions.push(text);
          conv.instruction_ids.extend(id);
          conv.instruction_roads.extend(via);
          conv.instruction_events.extend(events);
          !conv.in_flight
        }
        std::collections::hash_map::Entry::Vacant(vacant) => {
          let mut conv = Conv::new(chat_id, room, held);

          conv.instructions.push(text);
          conv.instruction_ids.extend(id);
          conv.instruction_roads.extend(via);
          conv.instruction_events.extend(events);

          if let Some(back) = back {
            conv.take_back(back);
          }

          self.set_deadline(&mut conv, chat_id, window);
          vacant.insert(conv);
          true
        }
      }
    };

    self.ring();

    if pumps {
      self.spawn_pump(chat_id);
    }
  }

  /// The lane's own opening of a room's next round (docs/messages.md, 「Read marker」): words a counted failure
  /// gave back with no row of the agent waiting in the room would else stand unread until a new word or a
  /// restart. The wait stands once for a room; the words' own failure count still caps the tries.
  fn schedule_reopen(&self, chat_id: i64) {
    if !self.state().reopening.insert(chat_id) {
      return;
    }

    let this = self.clone();
    let every = self.0.receiver.reopen_wait();

    tokio::spawn(async move {
      tokio::time::sleep(every).await;

      this.state().reopening.remove(&chat_id);
      Box::pin(this.reopen(chat_id)).await;
    });
  }

  /// The room's next round, opened by the lane itself on the words its last counted failure gave back, where
  /// they still wait, no conversation of the room stands, and no row of the agent waits to open it.
  async fn reopen(&self, chat_id: i64) {
    if self.is_active(chat_id) {
      return;
    }

    match super::instructions::waiting(self.0.receiver.db(), self.agent(), chat_id).await {
      Ok(true) => return,
      Ok(false) => {}
      Err(why) => {
        eprintln!(
          "chat {chat_id}: whether {agent} had a row waiting in the room could not be read: {}",
          why.detail,
          agent = self.agent()
        );

        return;
      }
    }

    let held = self.held_session(chat_id).await;
    let window = self.window_ms().await;
    let pumps = {
      let mut state = self.state();

      if state.active.contains_key(&chat_id) {
        return;
      }

      let Some(back) = state.given_back.remove(&chat_id) else { return };
      let mut conv = Conv::new(chat_id, back.room, held);

      conv.take_back(back);
      self.set_deadline(&mut conv, chat_id, window);
      state.active.insert(chat_id, conv);
      true
    };

    if pumps {
      println!(
        "chat {chat_id}: the lane opens the room's next round on the words its failed rounds gave back"
      );
      self.spawn_pump(chat_id);
    }
  }

  fn spawn_pump(&self, chat_id: i64) {
    let this = self.clone();

    tokio::spawn(async move { Box::pin(this.pump(chat_id)).await });
  }

  // Whatever arrived while a reply was in flight runs as soon as that reply is done.
  fn pump_pending(&self, chat_id: i64) {
    let pending = self
      .state()
      .active
      .get(&chat_id)
      .map(|conv| (!conv.instructions.is_empty() || !conv.buffer.is_empty()) && !conv.in_flight);

    if pending == Some(true) {
      self.spawn_pump(chat_id);
    }
  }

  /// Whether nothing of a room's stands to be answered now: no round in flight there and no words in its buffer,
  /// or no conversation in it at all.
  pub fn settled(&self, chat_id: i64) -> bool {
    self
      .state()
      .active
      .get(&chat_id)
      .is_none_or(|conv| !conv.in_flight && conv.buffer.is_empty())
  }

  /// Whether the room is settled with no words on their way to a conversation.
  pub fn at_rest(&self, chat_id: i64) -> bool {
    self.settled(chat_id) && !self.state().queue.contains_key(&chat_id)
  }

  /// Whether a round of the agent's stands in any room now.
  pub fn busy(&self) -> bool {
    self.state().active.values().any(|conv| conv.in_flight)
  }

  /// Whether a round of the agent's is working in the room now, from its first send until its answer goes out.
  pub fn in_round(&self, chat_id: i64) -> bool {
    self.state().active.get(&chat_id).is_some_and(|conv| conv.in_flight)
  }

  /// Whether the round working in the room now is a quiet one, which sends nothing into the room
  /// (docs/bmo-window.md, 「Quiet instruction」).
  pub fn in_quiet_round(&self, chat_id: i64) -> bool {
    self
      .state()
      .active
      .get(&chat_id)
      .is_some_and(|conv| conv.in_flight && conv.carried.as_ref().is_some_and(|carried| carried.quiet))
  }

  /// Words taken into the lane's round that is being carried join its record as they are taken, before any paragraph
  /// built from them reaches the round: their speakers, any word they give no sender to, and any brought in from
  /// elsewhere. Nothing leaves the record before its round ends, so a round that once held another's words is nobody's
  /// own to its end.
  pub fn join_answering(&self, room: i64, lines: &Lines, relayed: bool) {
    let mut state = self.state();
    let answering = state.answering.get_or_insert_with(|| Answering::of(room));

    answering.peoples.extend(lines.peoples.iter().copied());
    answering.brought_in |= lines.brought_in || relayed;
    answering.unattributed |= lines.unattributed;
    state.heard.extend_from_slice(&lines.messages);
  }

  /// The people's messages the round carried now holds, where it answers in `room`; none otherwise.
  pub fn heard(&self, room: i64) -> Vec<HeardMessage> {
    let state = self.state();

    if state.answering.as_ref().is_some_and(|answering| answering.room == room) {
      state.heard.clone()
    } else {
      Vec::new()
    }
  }

  /// The round the agent carries now, where one stands: whose words it answers, and in which room.
  pub fn answering(&self) -> Option<Answering> {
    self.state().answering.clone()
  }

  /// Whether a room has fallen silent for this agent: the rest closes its road and nothing else would answer it.
  pub async fn silenced(&self, chat_id: i64) -> bool {
    self.0.health.silenced(&self.0.receiver, self.agent(), chat_id).await
  }

  /// Why the delegation chain keeps this agent's answer from the chat service the room is answered on, so the round
  /// ends as a silent one does (docs/wake.md, 「Who reaches the session」); none where nothing keeps it.
  async fn withheld(
    &self,
    receiver: &Receiver,
    chat_id: i64,
    via: &str,
  ) -> Result<Option<String>, Failure> {
    let Some(road) = receiver.roads().answering(chat_id, Some(via)).await.map_err(Failure::Failed)? else {
      return Ok(None);
    };

    Ok(crate::receiver::chain::bars_agent(receiver, self.agent(), &road).await)
  }

  /// Whether the rest closes this agent's own road, in every room alike: no round on it could be taken now.
  pub async fn road_rests(&self) -> bool {
    self.0.health.road_rests(&self.0.receiver, self.agent()).await
  }

  /// The agent's own round puts words into a room it answers: the room's gates first — its silence, the chain's
  /// hold on the agent, the verb the road performs and the agent's standing to send there — then the send on the
  /// road the round answers on, tried the policy's number of times, then everything that follows the room's answer
  /// going out: the window, the situation note, the sent event, the hand to the receiver, the relays waiting on
  /// the round's orders (docs/messages.md, 「What an agent can send back」).
  /// `round_chat` is the room the asking round works in, whose conversations these are; `target` holds the room the
  /// words go into, `chat_id` — the same room wherever the call named none.
  pub async fn say(
    &self,
    target: &Conversations,
    round_chat: i64,
    chat_id: i64,
    said: Saying,
  ) -> Result<Sent, String> {
    let receiver = self.receiver();
    let agent = self.agent().to_owned();
    let working = self
      .state()
      .active
      .get(&round_chat)
      .filter(|conv| conv.in_flight)
      .and_then(|conv| conv.working.clone())
      .ok_or_else(|| format!("no round of {agent} is working to say this with"))?;
    let verb = send_verb(&said);
    let via = said.via.or_else(|| match working.via.as_str() {
      "" => None,
      road => Some(road.to_owned()),
    });

    // The room's gates, as the round's own answer stood before them: silence, and the chain keeping the agent's
    // words off the service the room is answered on.
    if target.silenced(chat_id).await {
      return Err(format!("chat {chat_id} has fallen silent for {agent}: nothing was sent there"));
    }

    let kept = target
      .withheld(&receiver, chat_id, via.as_deref().unwrap_or_default())
      .await
      .map_err(|failure| failure.reason())?;

    if let Some(why) = kept {
      println!("chat {chat_id}: the words of {agent} are withheld: {why}");

      return Err(why);
    }

    // The road performs the verb, the room stands open, and the agent sends there as its own name.
    let sends = Sends::new(receiver.clone(), Some(agent.clone()), via.clone());

    sends.road(chat_id, verb).await.map_err(|why| why.to_string())?;

    // The room is shown typing while the words are on their way (docs/messages.md, 「Typing」).
    target.shown_typing(chat_id, true).await;

    // The line answers the message the call names, and no message where it names none.
    let asked_at = target.state().active.get(&chat_id).and_then(|conv| conv.asked_at);
    let reply_to = said.reply_to;
    let speech_key = said
      .spoken
      .as_ref()
      .map(|_| format!("receiver:speech:{}:{:016x}", working.round, rand::random::<u64>()));
    let outgoing = OutgoingReply {
      agent: Some(agent.clone()),
      chat_id,
      text: said.words,
      reply_to,
      via: via.clone(),
      round_started_at: Some(working.began),
      round: Some(working.round.clone()),
      asked_at,
      spoken: said.spoken,
      speech_key,
      send: said.send,
    };
    let sent = target.send_tried(&outgoing).await;

    // The room is no longer shown typing once the send is over, whether the words went out or the send failed.
    target.shown_typing(chat_id, false).await;

    let sent = sent?;

    // Everything that follows the room's answer going out (docs/wake.md, 「The room's queue and the round」): the
    // room waits no longer, its window follows the agent's own words, and the round that said them is no silent
    // one.
    if let Some(conv) = target.state().active.get_mut(&chat_id) {
      conv.asked_at = None;
    }

    // The line stays for the round: the `brief` tool reads it during the round, and a notice round that ends
    // without a summary has its opening spoken.
    if let Some(conv) = self.state().active.get_mut(&round_chat) {
      conv.said = true;

      if chat_id == round_chat {
        conv.last_line = Some((sent.clone(), via.clone().unwrap_or_default()));
      }
    }

    target.restart_window(chat_id).await;

    if receiver.situation_updates() && unified_session(&receiver, target.agent()).await {
      super::situation::owe(receiver.db(), target.lane(), chat_id).await;
    }

    target.publish(json!({
      "type": "sent",
      "chatId": chat_id,
      "messageId": sent.message_id,
      "detail": sent.text,
      "round": working.round,
    }));

    let room = target.state().active.get(&chat_id).map_or(Room::default(), |conv| conv.room);
    target
      .hand_filed(chat_id, sent.message_id, via.as_deref().unwrap_or_default(), room)
      .await;
    target.relay_answer(chat_id, &sent.text).await;

    // A line handed here with an answer wanted back is out now, so the room's next answer goes back to the room
    // that asked; armed after this answer's own relay, so the line itself is never relayed.
    let ids = self
      .state()
      .active
      .get(&round_chat)
      .and_then(|conv| conv.carried.as_ref().map(|carried| carried.own.clone()))
      .unwrap_or_default();

    if let Err(why) = super::relays::arm(receiver.db(), chat_id, &ids).await {
      eprintln!("chat {chat_id}: the relays waiting on this round's orders were not armed: {why}");
    }

    Ok(sent)
  }

  // The round's own words put into the room, tried the round policy's number of times, its gap apart: the message
  // as it went out, or the one sentence saying why nothing went. A send that failed after it may have reached the
  // chat service is not tried again, so the room never reads it twice.
  async fn send_tried(&self, outgoing: &OutgoingReply) -> Result<Sent, String> {
    let tries = CHAT_ROUND.send.tries.max(1);
    let mut why = String::new();

    for tried in 1..=tries {
      match self.0.sending.send(&self.0.receiver, outgoing).await {
        Ok(sent) => return Ok(sent),
        Err(unsent) if unsent.may_have_gone => {
          return Err(format!(
            "the line may have reached the room though its send failed, so it was not sent again: {}",
            unsent.reason
          ));
        }
        Err(unsent) => why = unsent.reason,
      }

      if tried < tries {
        tokio::time::sleep(self.0.receiver.send_again_pace()).await;
      }
    }

    Err(format!("the line was not sent after {tries} tries: {why}"))
  }

  pub async fn close(&self, chat_id: i64) {
    let (conv, gathering) = {
      let mut state = self.state();

      (state.active.remove(&chat_id), state.queue.contains_key(&chat_id))
    };
    let Some(mut conv) = conv else { return };

    if let Some(timer) = conv.timer.take() {
      timer.abort();
    }

    // Whatever it had not read goes unread, but words the queue is still gathering wait for the next.
    if !gathering {
      self.0.receiver.news().drop_queued(chat_id);
    }

    self.persist(&conv.held).await;

    // Instructions no round took go back to the queue rather than out of memory with the talk.
    if !conv.instruction_ids.is_empty() {
      return_instructions(self.0.receiver.db(), conv.instruction_ids).await;
    }

    // A round closes the window it opened and never one it did not; one closed before its end is told closed now.
    let standing = self.window_until(chat_id).await;

    if standing <= conv.window_until {
      self.set_window(chat_id, 0).await;

      let now = now_ms();

      if standing > now {
        self.0.receiver.news().window_closed(chat_id, self.agent(), now);
      }
    }
  }

  async fn persist(&self, held: &Held) {
    if let Some(last) = held.last_consumed_id
      && let Err(why) = rows::set_last_read(self.0.receiver.db(), held.chat_id, last).await
    {
      eprintln!("chat {}: the read mark could not be written: {}", held.chat_id, why.detail);
    }
  }

  async fn pump(&self, chat_id: i64) {
    // Words that arrive while the agent's session is replaced wait for the fresh session; the room is told so once
    // (docs/unified-bmo.md, 「Replacing the session」).
    if self.0.receiver.replacing_untold(self.lane(), chat_id) {
      self.say_tidying(chat_id).await;
    }

    {
      let mut state = self.state();
      let Some(conv) = state.active.get_mut(&chat_id) else { return };

      if conv.in_flight {
        return;
      }

      conv.in_flight = true;
      // The round has said nothing yet, and stands by no name yet.
      conv.said = false;
      conv.last_line = None;
      conv.working = None;
    }

    // Every round is shown as its agent's, from whatever it comes to: the default answerer as the room's own voice,
    // any other agent under the number its words are filed under.
    if let Err(why) = self.speaker_in(chat_id).await {
      eprintln!("chat {chat_id}: {why}; the room's round does not begin");

      if let Some(conv) = self.state().active.get_mut(&chat_id) {
        conv.in_flight = false;
      }

      return;
    }

    if self.silenced(chat_id).await {
      let (message, held, earliest) = {
        let mut state = self.state();
        let Some(conv) = state.active.get_mut(&chat_id) else {
          return;
        };

        conv.in_flight = false;
        (conv.held.last_consumed_id, conv.words_held(), conv.earliest_held())
      };

      // The words it held go with it unanswered, said once (docs/wake.md, 「Who reaches the session」), and stay
      // unread for the backlog that serves them as the rest lifts.
      if let Some(earliest) = earliest {
        crate::receiver::wake::rest::note_held(&self.0.receiver, earliest).await;
      }

      unanswered(chat_id, &held, &format!("{}'s road is closed by the rest", self.agent()));
      self.close(chat_id).await;
      self.publish(waited(chat_id, message, None));
      return;
    }

    let round_lock = self.round_clear_of(|state| state.folding.contains(&chat_id)).await;
    let (messages, instructions, read, empty) = {
      let mut state = self.state();
      let Some(conv) = state.active.get_mut(&chat_id) else {
        drop(round_lock);
        return;
      };
      let read: Vec<i64> = conv.buffer.iter().map(|message| message.message_id).collect();

      if conv.buffer.is_empty() && conv.instructions.is_empty() {
        let close = !conv.answered && conv.buffer.is_empty() && conv.instructions.is_empty();

        conv.in_flight = false;
        conv.working = None;
        (0, 0, vec![], Some(close))
      } else {
        (conv.buffer.len(), conv.instructions.len(), read, None)
      }
    };

    // A conversation whose words went into another room's working round has nothing of its own to open a round on.
    if let Some(close) = empty {
      if close {
        self.close(chat_id).await;
      }

      drop(round_lock);
      return;
    }

    let handovers = self.0.receiver.handovers(self.lane());
    let under_way = self.round_under_way();
    let reading = read.last().copied();
    let mut picture = json!({
      "chatId": chat_id,
      "messageId": reading,
      "messageIds": read,
      "messages": messages,
      "instructions": instructions,
      "since": now_ms() / 1000,
    });

    if let Some(speaker) = self.state().speakers.get(&chat_id).cloned() {
      picture["speaker"] = speaker;
    }

    let pictured = self.0.receiver.news().begin_round(&picture);

    self.state().pictured.insert(chat_id, pictured);

    self.publish(json!({
      "type": "run-started",
      "chatId": chat_id,
      "messageId": reading,
      "detail": if instructions > 0 {
        format!("{messages} message(s), {instructions} instruction(s)")
      } else {
        format!("{messages} message(s)")
      },
    }));

    let round = rounds::new_name(chat_id);
    let mut record = Record::default();
    // A round's future holds the whole of its asking: it stands on the heap, not on a worker's stack.
    let ended = rounds::within(round.clone(), Box::pin(self.round(chat_id, &round, &mut record))).await;
    let ended = self.cut_or(ended).await;
    // A round that failed for anything but a stop asked of it gives back every row and word it took, the failure
    // counted only where the agency answered it; one where the agency was unreachable holds the agent's rows until
    // it answers again (docs/bmo-window.md, 「Quiet instruction」).
    let stopped = matches!(&ended, Err(Failure::Stopped));
    let failed = ended.is_err() && !stopped;
    let counted = matches!(&ended, Err(failure) if failure.counted());
    // What a round that failed says of itself: the journal says it with the rows the round gives back, and the
    // round log keeps it on the round whose run failed. A round that ended has nothing to say.
    let why = ended.as_ref().err().map(Failure::said).unwrap_or_default();

    if let Err(failure) = ended {
      if failed {
        self.leave_unread(chat_id, &record, counted);
      }

      if failed
        && !counted
        && let Some(pass) = self.0.receiver.pass()
      {
        pass.hold(self.agent());
      }

      self.fail_round(chat_id, failure).await;
    } else if let Some(conv) = self.state().active.get_mut(&chat_id) {
      // A round that ended has dealt with the words a failed one gave back.
      conv.given_back = 0;
    }

    let settling = record.settling.clone();

    // The rows the round took end with it: settled where a round carried them and the round ended with its message
    // or its skip, let go where a stop was asked of it, and back to pending otherwise. A write that failed leaves
    // them handed, for the reconcile or the next start to give back. Its round's mark goes with it.
    let db = self.0.receiver.db();
    let ending = if stopped {
      super::instructions::let_go(db, &settling, super::instructions::why::STOPPED, Some(&round))
        .await
        .map(|()| vec![])
    } else if failed {
      super::instructions::give_back(db, &round, &settling, counted, &why).await
    } else {
      super::instructions::settle(db, &round, &settling).await
    };

    match ending {
      Ok(given) if !given.is_empty() => {
        if let Some(pass) = self.0.receiver.pass() {
          pass.kick();
        }
      }
      Ok(_) => {}
      Err(why) => eprintln!("chat {chat_id}: the rows of round {round} were not settled: {}", why.detail),
    }

    self.state().pictured.remove(&chat_id);
    self.0.receiver.news().end_round(pictured);
    self.shown_typing(chat_id, false).await;

    // A session the round replaced ahead of its send leaves the words failed rounds gave back in other rooms to
    // the fresh session.
    if self.0.receiver.handovers(self.lane()) != handovers {
      self.hand_given_back(Some(chat_id)).await;
    }

    // A replacement the round found owed is made now that it has ended, where no words wait (docs/unified-bmo.md,
    // 「Replacing the session」).
    self.settle_owed_behind_round(Some(chat_id)).await;

    // Words a counted failure gave back with no row of the agent waiting in the room would stand unread until a
    // new word or a restart: the lane takes the room's next round upon itself once the reopen wait has passed
    // (docs/messages.md, 「Read marker」).
    if counted && self.state().given_back.contains_key(&chat_id) {
      match super::instructions::waiting(self.0.receiver.db(), self.agent(), chat_id).await {
        Ok(false) => self.schedule_reopen(chat_id),
        Ok(true) => {}
        Err(why) => eprintln!(
          "chat {chat_id}: whether {} had a row waiting in the room could not be read: {}",
          self.agent(),
          why.detail
        ),
      }
    }

    drop(under_way);
    drop(round_lock);
  }

  // The words of a round that failed for anything but a stop left unread (docs/messages.md, 「Read marker」): the
  // read mark back where it stood before the round, and the words it took, with those that came in while it
  // worked, kept for the room's next conversation. A failure the agency answered is counted on them, and words
  // whose count reaches the policy's `failure_limit` go with the round as read; one where the agency was
  // unreachable counts nothing.
  fn leave_unread(&self, chat_id: i64, record: &Record, counted: bool) {
    let mut state = self.state();
    let Some(conv) = state.active.get_mut(&chat_id) else { return };
    let times = conv.given_back + i64::from(counted);

    if times >= CHAT_ROUND.instructions.failure_limit {
      let held: Vec<i64> = record.took.iter().map(|message| message.message_id).collect();

      unanswered(chat_id, &held, &format!("its round failed {times} times, so they go with it as read"));

      // Words that came in while the doomed round worked never stood in a round of their own: they wait for the
      // room's next one, at a count below the limit so the next failure does not let them go unread with it.
      let mut kept: HashSet<i64> = held.into_iter().collect();
      let waiting: Vec<Inbound> =
        conv.buffer.drain(..).filter(|message| kept.insert(message.message_id)).collect();

      if !waiting.is_empty() {
        let room = conv.room;
        let named: Vec<i64> = waiting.iter().map(|message| message.message_id).collect();

        state.given_back.insert(
          chat_id,
          GivenBack {
            words: waiting,
            room,
            times: CHAT_ROUND.instructions.failure_limit - 1,
          },
        );
        left_waiting(chat_id, &named, "the round that held them failed to its limit");
      }

      return;
    }

    let mut kept = HashSet::new();
    let words: Vec<Inbound> = record
      .took
      .iter()
      .cloned()
      .chain(conv.buffer.drain(..))
      .filter(|message| kept.insert(message.message_id))
      .collect();

    if words.is_empty() {
      return;
    }

    conv.held.last_consumed_id = record.read_before;

    let room = conv.room;
    let named: Vec<i64> = words.iter().map(|message| message.message_id).collect();

    state.given_back.insert(chat_id, GivenBack { words, room, times });
    left_waiting(chat_id, &named, "its round failed");
  }

  // A round's failure read as a cut where the agency's going away or the rest explains it (docs/bmo-window.md,
  // 「Quiet instruction」): the agency answering nothing, holding no record or no end of the round, or cutting it
  // with no end it kept is a cut by the agency, and a failure the agency answered while the rest closes the agent's
  // road is a cut by the rest. Neither counts, and the round is continued rather than ordered.
  async fn cut_or(&self, ended: Result<(), Failure>) -> Result<(), Failure> {
    match ended {
      Err(Failure::Transport(why)) => Err(Failure::Cut {
        by: CutBy::Agency,
        why,
      }),
      Err(failure) if failure.counted() && self.road_rests().await => Err(Failure::Cut {
        by: CutBy::Rest,
        why: failure.reason(),
      }),
      other => other,
    }
  }

  // A round that failed, wherever in it the failure came from: it ends the conversation the way a failed run
  // does, a stop with nothing of the failure road, a limit or an outage with its rest, a cut with its
  // continuation, any other with its order.
  async fn fail_round(&self, chat_id: i64, failure: Failure) {
    self.shown_typing(chat_id, false).await;

    let message = {
      let mut state = self.state();
      let conv = state.active.get_mut(&chat_id);

      match conv {
        Some(conv) => {
          conv.in_flight = false;
          conv.held.last_consumed_id
        }
        None => None,
      }
    };

    self.close(chat_id).await;

    let stopped = matches!(failure, Failure::Stopped);
    let said = failure.reason();
    let mut ended = json!({
      "type": if stopped { "run-stopped" } else { "run-failed" },
      "chatId": chat_id,
      "messageId": message,
      "detail": said,
    });

    // A cut round ends as cut, naming what cut it, never as broken or as finished.
    if let Failure::Cut { by, .. } = &failure {
      ended["type"] = json!("run-cut");
      ended["cut"] = json!(by.word());
    }

    self.publish(ended);

    self.0.health.failed(&self.0.receiver, self.agent(), chat_id, &failure).await;
  }

  // The road this round's answer goes back on, as the roads its words came in on and its instructions were asked
  // on choose it.
  async fn road_of(&self, chat_id: i64, batch: &[Inbound], roads: &[String]) -> Result<String, Failure> {
    let came: Vec<&str> = batch.iter().map(|message| message.via.as_str()).collect();
    let asked: Vec<&str> = roads.iter().map(String::as_str).collect();

    Ok(
      self
        .0
        .receiver
        .roads()
        .round_road(chat_id, &came, &asked)
        .await
        .map_err(Failure::Failed)?
        .map(|road| road.key().to_owned())
        .unwrap_or_default(),
    )
  }

  // The read position moves to the newest message the round carries.
  async fn consume(&self, chat_id: i64, batch: &[Inbound]) {
    if batch.is_empty() {
      return;
    }

    let db = self.0.receiver.db();
    let mut consumed = self.state().active.get(&chat_id).and_then(|conv| conv.held.last_consumed_id);

    for message in batch {
      let earlier = match consumed {
        None => false,
        Some(consumed) => stands_at_or_before(db, chat_id, message.message_id, consumed).await,
      };

      if !earlier {
        consumed = Some(message.message_id);
      }
    }

    if let Some(conv) = self.state().active.get_mut(&chat_id) {
      conv.held.last_consumed_id = consumed;
    }
  }

  // Whether every instruction this round carries is an agent-only notice: a record the agent reads and no room
  // hears. A round of such rows alone sends no message (docs/bmo-window.md, 「Quiet instruction」).
  async fn agent_only_round(receiver: &Receiver, ids: &[i64]) -> bool {
    if ids.is_empty() {
      return false;
    }

    for id in ids {
      let row = match one(
        receiver.db(),
        r#"SELECT "agent_only" FROM "instructions" WHERE "id" = $1"#,
        vec![(*id).into()],
      )
      .await
      {
        Ok(Some(row)) => row,
        _ => return false,
      };

      if !row.try_get::<bool>("", "agent_only").unwrap_or(false) {
        return false;
      }
    }

    true
  }

  // One round, from what is waiting to whatever it ends in.
  async fn round(&self, chat_id: i64, round: &str, record: &mut Record) -> Result<(), Failure> {
    let receiver = self.receiver();

    // The round begins here: every judgement the gate writes of it comes after.
    let began = now_ms();

    // The rows waiting to ride this room's next round go in now, before the round takes what it carries.
    self.0.hooks.riders(self.agent(), chat_id).await;

    let taken = {
      let mut state = self.state();
      let Some(conv) = state.active.get_mut(&chat_id) else {
        return Ok(());
      };
      let batch = std::mem::take(&mut conv.buffer);

      let roads = std::mem::take(&mut conv.instruction_roads);

      if !batch.is_empty() && conv.asked_at.is_none() {
        conv.asked_at = batch.iter().map(|message| message.sent_at).min();
      }

      let instructions = std::mem::take(&mut conv.instructions);
      let ids = std::mem::take(&mut conv.instruction_ids);

      conv.instruction_events.clear();
      record.settling.extend(ids.iter().copied());
      record.took = batch.clone();
      record.read_before = conv.held.last_consumed_id;

      (batch, roads, instructions, ids, conv.first_call, conv.held.clone())
    };
    let (mut batch, roads, mut instructions, ids, first_call, mut held) = taken;
    let lines = self.lines_of(chat_id, &batch).await;

    // The round this supervisor carries now, written down for whoever asks whose account its verbs act as
    // (docs/api.md, 「Supervisors」). A word brought in from another room, a line kept under another agent's name
    // and a word the record gives no sender to are each said here once for the whole round, whether they came with
    // the round or into its working send.
    let mut answering = Answering::of(chat_id).holding(lines.peoples.iter().copied());

    if lines.brought_in || super::instructions::relayed(receiver.db(), &ids).await {
      answering = answering.brought_in();
    }

    if lines.unattributed {
      answering = answering.unattributed();
    }

    let _answering = self.begin_answering(answering, lines.messages);
    let mut via = self.road_of(chat_id, &batch, &roads).await?;

    // The note of this room as it stands is kept on the messages the round judges, for the console's record. No
    // round writes a note or waits on one: the rooms answered in stay owed theirs until a handoff or a keepalive
    // touch writes them (docs/instruction.md, 「The situation note」).
    if !batch.is_empty() && receiver.situation_updates() {
      self.note_judged(chat_id, &batch).await;
    }

    let pending: HashSet<i64> = self.pending(chat_id).into_iter().collect();
    let composed = prompt::compose(
      &receiver,
      &Round {
        agent: self.agent(),
        lane: self.lane(),
        chat_id,
        batch: &batch,
        instructions: &instructions,
        instruction_ids: &ids,
        first_call,
        session: held.session.as_deref(),
        pending: &pending,
      },
    )
    .await
    .map_err(|why| Failure::Failed(why.detail))?;
    let prompt = composed.prompt.clone();

    if let Some(conv) = self.state().active.get_mut(&chat_id) {
      conv.first_call = false;
    }

    self.consume(chat_id, &batch).await;
    held.last_consumed_id = self.state().active.get(&chat_id).and_then(|conv| conv.held.last_consumed_id);

    let follower = Follower::new(self, chat_id);
    let quiet = batch.is_empty() && Self::agent_only_round(&receiver, &record.settling).await;

    // The round's own send hands the session its batch and the messages carried in as past conversation: each is
    // owed a read mark once the program is confirmed to have taken them (docs/messages.md, 「Read counts」).
    let mut marks: Vec<i64> = batch.iter().map(|message| message.message_id).collect();

    marks.extend(composed.archived.iter().copied());

    self.carry_round(
      chat_id,
      Carried::open(true, roads.clone()).holding(ids.clone()).marks(marks).quiet(quiet),
    );

    let agents = rows::agent_message_ids(receiver.db(), chat_id, &batch).await.unwrap_or_default();
    let notice = !instructions.is_empty()
      && !super::briefing::somebody_spoke(&batch, &agents)
      && self.own_account_room().await == Some(chat_id);

    // The round stands for its own sends to read: its name, the moment it began, the road it answers on, and
    // whether it is a notice round.
    if let Some(conv) = self.state().active.get_mut(&chat_id) {
      conv.working = Some(Working {
        round: round.to_owned(),
        began,
        via: via.clone(),
        notice,
      });
    }

    let started = now_ms();
    let asking = Asking {
      chat_id,
      session: held.session.clone().unwrap_or_default(),
      prompt: prompt.clone(),
      via: match via.as_str() {
        "" => None,
        road => Some(road.to_owned()),
      },
      answers: batch.iter().map(|message| message.message_id).collect(),
      began: started,
      context: composed.context.clone(),
      standing: false,
      once: false,
      handoff: false,
    };

    let mut log = super::round_log::Log::new(&receiver, round, chat_id, self.agent());

    let asked = self.0.carrying.carry(&asking, &held, &follower).await;
    let carried = follower.finish();
    let mut pushed: Vec<Inbound> = vec![];
    let mut read_elsewhere = false;

    // The instructions the round took while it worked are the round's as much as those it froze, so the road the
    // answer goes back on reads the grown set. The room's messages it took are the round's own, shown to it as they
    // came.
    if let Some(carried) = carried {
      record.settling.extend(carried.settling.iter().copied());

      if carried.roads.len() > roads.len() {
        via = self.road_of(chat_id, &batch, &carried.roads).await?;

        if let Some(conv) = self.state().active.get_mut(&chat_id)
          && let Some(working) = conv.working.as_mut()
        {
          working.via = via.clone();
        }
      }

      instructions.extend(carried.pushed_instructions.iter().cloned());
      pushed = carried.into_shown();
    }

    // A round whose run failed showed nothing: what was pushed into it goes back to wait, and the round log keeps
    // the round's row with why the run failed.
    if let Err(failure) = &asked {
      self.give_back_words(chat_id, std::mem::take(&mut pushed));
      let why = failure.said();

      log
        .round(
          super::round_log::Kind::Round,
          super::round_log::MESSAGE,
          None,
          super::round_log::Answered::Failed,
          Some(&why),
          now_ms() - started,
        )
        .await;
    }

    let reply = asked?;
    let stripped = crate::form::strip_prompt_scaffolding(&reply.text);
    let ratio = reply.context_ratio();
    let fold_at = reply.fold_ratio;
    let folds_itself = reply.folds_itself;

    self.0.noting.note(&receiver, self.lane(), &held, &reply, now_ms() - started).await;
    held.context_tokens = reply.context_tokens.or(held.context_tokens);
    held.session = reply.session.clone().or(held.session);
    held.replaced = reply.replaced.clone();

    if let Some(reason) = held.replaced.last() {
      self.state().woken.insert(chat_id, reason.to_string());
    }

    self.keep_session(chat_id, &held);

    // The words pushed into the working round were shown to it, so they are read now and wait no longer.
    if !pushed.is_empty() {
      read_elsewhere = self.settle_pushed(chat_id, pushed, &mut batch, &mut held).await;
    }

    // An agent-only notice alone in a round is a quiet round: the agent reads it, and nothing goes into the room.
    if batch.is_empty()
      && !read_elsewhere
      && !instructions.is_empty()
      && Self::agent_only_round(&receiver, &record.settling).await
    {
      return self.silent_end(chat_id, &batch, &mut held, None).await;
    }

    // A round that says nothing sends nothing.
    if stripped.is_empty() {
      return self.silent_end(chat_id, &batch, &mut held, None).await;
    }

    let reply = Reply {
      text: stripped,
      ..reply.clone()
    };
    // The fold reads the context the process's last round left.
    let ratio = reply.context_ratio().or(ratio);
    let fold_at = reply.fold_ratio.or(fold_at);
    let folds_itself = reply.folds_itself || folds_itself;

    held.context_tokens = reply.context_tokens.or(held.context_tokens);

    let reads = super::round_log::reads(
      &receiver,
      self.agent(),
      chat_id,
      held.session.as_deref(),
      &reply.before,
      &reply.run.iter().cloned().collect::<Vec<_>>(),
    )
    .await;

    log
      .round(
        super::round_log::Kind::Round,
        super::round_log::MESSAGE,
        Some(&reply.text),
        super::round_log::Answered::Answered,
        None,
        now_ms() - started,
      )
      .await;

    self.keep_session(chat_id, &held);

    // The room is about to be answered, so a replacement is behind it.
    self.state().woken.remove(&chat_id);

    // The round's text never goes out: the round's words reach the room only as its own `say` calls put them there
    // (docs/messages.md, 「What an agent can send back」). The round log keeps the text, and the round ends as a
    // silent one does — its read mark kept and its room answered — its skip written only where the round said
    // nothing at all.
    self.silent_end(chat_id, &batch, &mut held, None).await?;

    log.end(self.agent(), now_ms() - began, &reads, held.session.as_deref()).await;

    self.maybe_fold(chat_id, held.session.as_deref(), ratio, fold_at, folds_itself).await;
    self.pump_pending(chat_id);

    Ok(())
  }

  // The words a send took while it worked, read where they belong: the working room's own join `batch`, and each
  // other room's are marked read and answered in that room alone. Whether any other room's were among them.
  async fn settle_pushed(
    &self,
    chat_id: i64,
    pushed: Vec<Inbound>,
    batch: &mut Vec<Inbound>,
    held: &mut Held,
  ) -> bool {
    let mut own: Vec<Inbound> = vec![];
    let mut others: Vec<(i64, Vec<Inbound>)> = vec![];
    let mut read_elsewhere = false;

    for message in pushed {
      if message.chat_id == chat_id {
        own.push(message);
      } else if let Some((_, waiting)) = others.iter_mut().find(|(room, _)| *room == message.chat_id) {
        waiting.push(message);
      } else {
        others.push((message.chat_id, vec![message]));
      }
    }

    if !own.is_empty() {
      batch.extend(own);
      self.consume(chat_id, batch).await;
      held.last_consumed_id = self.state().active.get(&chat_id).and_then(|conv| conv.held.last_consumed_id);
    }

    for (room, words) in others {
      read_elsewhere = true;
      self.consume(room, &words).await;
      self.answered_elsewhere(room).await;
    }

    read_elsewhere
  }

  // A room whose words a send of another room's, or of the session's own work, has taken: its read mark written,
  // the room answered, and its queued mark cleared where nothing more waits.
  async fn answered_elsewhere(&self, room: i64) {
    let mark = self.state().active.get(&room).map(|conv| conv.held.clone());

    if let Some(mark) = mark {
      self.persist(&mark).await;
    }

    let waiting = {
      let mut state = self.state();

      if let Some(conv) = state.active.get_mut(&room) {
        conv.answered = true;
        conv.asked_at = None;
      }

      state.queue.contains_key(&room) || state.active.get(&room).is_some_and(|conv| !conv.buffer.is_empty())
    };

    if !waiting {
      self.0.receiver.news().drop_queued(room);
    }
  }

  /// A send of the session's own work in the room `asking` names, carried as a quiet round of it: the words and
  /// quiet instructions that come while it works are pushed into it, the agent's `say` calls are answered, and what
  /// it took is settled in the rooms that own it. Nothing is opened where a round of the room already pushes into a
  /// run. The caller holds the agent's round.
  pub async fn carry_quietly(&self, asking: &Asking, held: &Held) -> Result<Reply, Failure> {
    let chat_id = asking.chat_id;
    let round = rounds::current().unwrap_or_else(|| rounds::new_name(chat_id));
    let standing_held = self.held_session(chat_id).await;
    let stood = {
      let mut state = self.state();
      let pushing = state
        .active
        .get(&chat_id)
        .and_then(|conv| conv.carried.as_ref())
        .is_some_and(|carried| carried.session.is_some());

      (!pushing).then(|| {
        let opened = !state.active.contains_key(&chat_id);
        let conv = state
          .active
          .entry(chat_id)
          .or_insert_with(|| Conv::new(chat_id, Room::default(), standing_held));
        let stood = Stood {
          opened,
          in_flight: conv.in_flight,
          said: conv.said,
          working: conv.working.take(),
          carried: conv.carried.take(),
        };

        conv.in_flight = true;
        conv.said = false;
        conv.working = Some(Working {
          round: round.clone(),
          began: asking.began,
          via: String::new(),
          notice: false,
        });
        conv.carried = Some(Carried::open(true, vec![]).quiet(true));

        stood
      })
    };
    let Some(stood) = stood else {
      let follower = Follower::new(self, chat_id);
      let carried = self.0.carrying.carry(asking, held, &follower).await;

      // What is pushed here stays the pushing round's to close: only this send's own picture goes.
      follower.offered().take();
      self.0.receiver.news().clear_standing(follower.slot);

      return carried;
    };
    // The record of whose words the send answers is opened by the words pushed into it, and goes with the send.
    let _answering = self.state().answering.is_none().then(|| AnsweringRound(self.clone()));
    let follower = Follower::new(self, chat_id);
    let asked = rounds::within(round.clone(), self.0.carrying.carry(asking, held, &follower)).await;
    let carried = follower.finish();

    if let Some(carried) = carried {
      self.settle_quiet(chat_id, &round, carried, asked.as_ref().err()).await;
    }

    self.stand_again(chat_id, stood).await;

    asked
  }

  // What a quiet round took, settled by how its send ended: read where its words belong and its rows done, or,
  // where the send failed, the words back in their rooms and the rows back in the queue.
  async fn settle_quiet(&self, chat_id: i64, round: &str, carried: Carried, failure: Option<&Failure>) {
    let ids = carried.settling.clone();
    let pushed = carried.into_shown();
    let db = self.0.receiver.db();
    let ending = match failure {
      None => {
        let own = pushed.iter().any(|message| message.chat_id == chat_id);
        let held = self.state().active.get(&chat_id).map(|conv| conv.held.clone());

        if let Some(mut held) = held {
          self.settle_pushed(chat_id, pushed, &mut vec![], &mut held).await;

          if own {
            self.answered_elsewhere(chat_id).await;
          }
        }

        super::instructions::settle(db, round, &ids).await
      }
      Some(failure) => {
        self.give_back_words(chat_id, pushed);

        if matches!(failure, Failure::Stopped) {
          super::instructions::let_go(db, &ids, super::instructions::why::STOPPED, Some(round))
            .await
            .map(|()| vec![])
        } else {
          super::instructions::give_back(db, round, &ids, failure.counted(), &failure.said()).await
        }
      }
    };

    match ending {
      Ok(given) if !given.is_empty() => {
        if let Some(pass) = self.0.receiver.pass() {
          pass.kick();
        }
      }
      Ok(_) => {}
      Err(why) => eprintln!("chat {chat_id}: the rows of round {round} were not settled: {}", why.detail),
    }
  }

  // The room's conversation as it stood before its quiet round: one the round opened closes unless something was
  // said or read in it, and what still waits opens the room's next round.
  async fn stand_again(&self, chat_id: i64, stood: Stood) {
    let window = self.window_ms().await;
    let closes = {
      let mut state = self.state();
      let Some(conv) = state.active.get_mut(&chat_id) else { return };
      let said = conv.said;

      conv.in_flight = stood.in_flight;
      conv.said = stood.said || (stood.in_flight && said);
      conv.working = stood.working;
      conv.carried = stood.carried;

      let waits = !conv.buffer.is_empty() || !conv.instructions.is_empty();
      let kept = conv.answered || said || waits;

      if stood.opened && kept {
        self.set_deadline(conv, chat_id, window);
      }

      stood.opened && !kept
    };

    if closes {
      self.close(chat_id).await;
    }

    self.pump_pending(chat_id);
  }

  // The agent's round lock, taken while no fold `blocked` names is under way: a fold consolidates its session under
  // this lock, so nobody waits for a fold while holding it.
  async fn round_clear_of(&self, blocked: impl Fn(&State) -> bool) -> tokio::sync::MutexGuard<'_, ()> {
    loop {
      let lock = self.0.round.lock().await;

      if !blocked(&self.state()) {
        return lock;
      }

      drop(lock);
      tokio::time::sleep(Duration::from_millis(50)).await;
    }
  }

  /// The session about to be folded asked to consolidate its brain, as a quiet round of the room it is folded in,
  /// behind whatever round is running.
  pub async fn consolidate(&self, session: &str, chat_id: i64) {
    let _lock = self.0.round.lock().await;
    let asking = Asking {
      chat_id,
      session: session.to_owned(),
      prompt: super::consolidation::instruction(),
      via: None,
      answers: vec![],
      began: now_ms(),
      context: vec![],
      standing: true,
      once: true,
      handoff: false,
    };
    let held = Held {
      lane: self.lane().to_owned(),
      chat_id,
      session: Some(session.to_owned()),
      account: None,
      context_tokens: None,
      replaced: vec![],
      last_consumed_id: None,
    };

    if let Err(why) = self.carry_quietly(&asking, &held).await {
      eprintln!(
        "bmo-receiver: {}'s consolidation before the fold of session {session} was skipped: {}",
        self.lane(),
        why.said()
      );
    }
  }

  // A round that ends in silence: its session kept, its read mark written and its room answered, the round over;
  // a round of the system's lines alone closes a conversation nothing keeps open. Where the round put words in the
  // room with its own `say` calls its skip is no part of its ending — the sends themselves are written down — and
  // where it said nothing its skip is written with why.
  async fn silent_end(
    &self,
    chat_id: i64,
    batch: &[Inbound],
    held: &mut Held,
    reason: Option<&str>,
  ) -> Result<(), Failure> {
    self.keep_session(chat_id, held);

    let (consumed, said, line) = {
      let mut state = self.state();
      let Some(conv) = state.active.get_mut(&chat_id) else {
        return Ok(());
      };

      conv.asked_at = None;
      (conv.held.last_consumed_id, conv.said, conv.last_line.take())
    };

    // A notice round that ended without a `brief` summary has the line's opening spoken here (docs/voiced-notices.md,
    // 「The summary of a notice round」).
    if let Some((sent, _)) = line
      && self.summary_owed(chat_id).await
    {
      super::briefing::speak_summary(
        &self.receiver(),
        self.agent(),
        chat_id,
        sent.message_id,
        &sent.text,
        None,
      )
      .await;
    }

    self.persist(held).await;

    if !said {
      self
        .record_skip(chat_id, (!batch.is_empty()).then_some(consumed).flatten(), reason)
        .await;
    }

    let close = {
      let mut state = self.state();
      let Some(conv) = state.active.get_mut(&chat_id) else {
        return Ok(());
      };

      conv.in_flight = false;
      conv.working = None;

      if batch.is_empty() {
        !conv.answered && conv.buffer.is_empty() && conv.instructions.is_empty()
      } else {
        conv.answered = true;
        false
      }
    };

    if close {
      self.close(chat_id).await;
      return Ok(());
    }

    self.pump_pending(chat_id);
    Ok(())
  }

  /// The situation notes the agent owes written, each by one round of its one session in the room the note
  /// is of: every room it answered in since that room's note was last updated. A round whose run failed leaves its
  /// room owed and the rest go on; a stop ends them. How many rounds went in.
  pub async fn owed_notes(&self, session: Option<&str>) -> Result<usize, Failure> {
    let receiver = self.receiver();
    let agent = self.lane();
    let left: Vec<i64> = super::situation::owed(receiver.db(), agent).await;

    if left.is_empty() || !receiver.situation_updates() || !unified_session(&receiver, agent).await {
      return Ok(0);
    }

    let mut written = 0;

    for room in left {
      match update_note(&receiver, self, agent, room, session).await {
        Err(Failure::Stopped) => return Err(Failure::Stopped),
        Err(why) => eprintln!("chat {room}: the situation note was not updated: {why:?}"),
        Ok(went) => written += usize::from(went),
      }
    }

    Ok(written)
  }

  // The room's note as it stands, kept on the messages a round judges, so the console's judgement record says
  // what the room's situation was as the round found it.
  async fn note_judged(&self, chat_id: i64, batch: &[Inbound]) {
    let receiver = self.receiver();
    let note = super::situation::read(receiver.db(), chat_id).await.unwrap_or(None);
    let judged: Vec<i64> = batch.iter().map(|message| message.message_id).collect();

    if let Err(why) =
      super::situation::attach(receiver.db(), chat_id, &judged, note.as_deref(), false).await
    {
      eprintln!("chat {chat_id}: the situation note was not kept on the judged messages: {}", why.detail);
    }
  }

  // Whether the round that ends is a notice round of a private room where the agent's owner account is reached and
  // the agent speaks: a notice round that is heard as well as read.
  async fn summary_owed(&self, chat_id: i64) -> bool {
    let receiver = self.receiver();
    let notice = self
      .state()
      .active
      .get(&chat_id)
      .and_then(|conv| conv.working.as_ref())
      .is_some_and(|working| working.notice);

    notice && super::briefing::speaks(&receiver, self.agent()).await
  }

  /// Whether the round working in the room is a notice round whose last line is `message_id`: the line the `brief`
  /// tool may summarise while the round works (docs/voiced-notices.md, 「The summary of a notice round」).
  pub fn notice_line(&self, chat_id: i64, message_id: i64) -> bool {
    self.state().active.get(&chat_id).is_some_and(|conv| {
      conv.in_flight
        && conv.working.as_ref().is_some_and(|working| working.notice)
        && conv.last_line.as_ref().is_some_and(|(sent, _)| sent.message_id == message_id)
    })
  }

  /// The line `message_id` of the room has been summarised by `brief`: its round's end speaks no opening in its
  /// place.
  pub fn briefed(&self, chat_id: i64, message_id: i64) {
    if let Some(conv) = self.state().active.get_mut(&chat_id)
      && conv.last_line.as_ref().is_some_and(|(sent, _)| sent.message_id == message_id)
    {
      conv.last_line = None;
    }
  }

  // An answer once filed reaches the receiver as every word filed in a room does, so another agent of the room
  // may be woken by it (docs/wake.md, 「Who is woken」).
  async fn hand_filed(&self, chat_id: i64, message_id: i64, via: &str, room: Room) {
    let identity = match self.0.receiver.roads().identity_in(chat_id).await {
      Ok(identity) => identity,
      Err(why) => {
        eprintln!("chat {chat_id}: the answer was not handed to the receiver: {why}");

        return;
      }
    };
    let declared = Room {
      identity: identity.or(room.identity),
      private_to: room.private_to,
      sealed: room.sealed,
    };

    if let Err(why) = self.0.receiver.filed(chat_id, message_id, via, declared).await {
      eprintln!("chat {chat_id}: the answer could not be handed to the receiver: {why}");
    }
  }

  /// The words waiting in every conversation of the lane, the working room's first, taken for the lane's working
  /// round, whatever their senders and rooms (docs/instruction.md, 「What came in meanwhile」): every waiting word
  /// joins the working round.
  pub async fn meanwhile(&self, chat_id: i64) -> Vec<Inbound> {
    let waiting: Vec<(i64, Vec<Inbound>)> = {
      let state = self.state();
      let mut rooms: Vec<i64> = state
        .active
        .iter()
        .filter(|(_, conv)| !conv.buffer.is_empty())
        .map(|(room, _)| *room)
        .collect();

      rooms.sort_unstable();

      if let Some(at) = rooms.iter().position(|room| *room == chat_id) {
        let working = rooms.remove(at);

        rooms.insert(0, working);
      }

      rooms
        .into_iter()
        .filter_map(|room| state.active.get(&room).map(|conv| (room, conv.buffer.clone())))
        .collect()
    };

    if waiting.is_empty() {
      return vec![];
    }

    // Exactly the words looked at go, each room's by its own numbers; any that came since wait for the next look.
    let mut state = self.state();
    let mut took = vec![];

    for (room, looked) in waiting {
      let Some(conv) = state.active.get_mut(&room) else {
        continue;
      };
      let ids: HashSet<i64> = looked.iter().map(|message| message.message_id).collect();
      let (taken, kept): (Vec<Inbound>, Vec<Inbound>) = std::mem::take(&mut conv.buffer)
        .into_iter()
        .partition(|message| ids.contains(&message.message_id));

      conv.buffer = kept;
      took.extend(taken);
    }

    took
  }

  /// The working room's round in the live picture moved on to its own messages its round took while it works, pushed
  /// into a round or shown under a question; each other room's queued mark clears where its words went into the
  /// working round instead (docs/receiver.md, 「The event stream」).
  pub fn took_meanwhile(&self, chat_id: i64, messages: &[Inbound]) {
    let own: Vec<i64> = messages
      .iter()
      .filter(|message| message.chat_id == chat_id)
      .map(|message| message.message_id)
      .collect();
    let mut others: Vec<i64> = vec![];

    for message in messages {
      if message.chat_id != chat_id && !others.contains(&message.chat_id) {
        others.push(message.chat_id);
      }
    }

    if !own.is_empty()
      && let Some(pictured) = self.state().pictured.get(&chat_id).copied()
    {
      self.0.receiver.news().move_round(pictured, &own);
    }

    for room in others {
      let waiting = {
        let state = self.state();

        state.queue.contains_key(&room)
          || state.active.get(&room).is_some_and(|conv| !conv.buffer.is_empty())
      };

      if !waiting {
        self.0.receiver.news().drop_queued(room);
      }
    }
  }

  /// Words the process showed and did not answer for, back at the front of what waits in each room that owns them,
  /// and each other room's pump let run where none stands.
  pub fn give_back_words(&self, chat_id: i64, words: Vec<Inbound>) {
    let mut pumps = vec![];
    {
      let mut state = self.state();
      let mut groups: Vec<(i64, Vec<Inbound>)> = vec![];

      for message in words {
        if let Some((_, waiting)) = groups.iter_mut().find(|(room, _)| *room == message.chat_id) {
          waiting.push(message);
        } else {
          groups.push((message.chat_id, vec![message]));
        }
      }

      for (room, waiting) in groups {
        if let Some(conv) = state.active.get_mut(&room) {
          conv.buffer.splice(0..0, waiting);

          if room != chat_id && !conv.in_flight {
            pumps.push(room);
          }
        }
      }
    }

    for room in pumps {
      self.spawn_pump(room);
    }
  }

  /// A send of the room's round about to go out opened to what is pushed into it while it works; its follower's
  /// finish closes it again.
  pub fn carry_round(&self, chat_id: i64, carried: Carried) {
    if let Some(conv) = self.state().active.get_mut(&chat_id) {
      conv.carried = Some(carried);
    }
  }

  // What the round's session keeps of the room: the read mark the conversation holds.
  fn keep_session(&self, chat_id: i64, kept: &Held) {
    if let Some(conv) = self.state().active.get_mut(&chat_id) {
      let consumed = conv.held.last_consumed_id;

      conv.held = Held {
        last_consumed_id: consumed,
        replaced: vec![],
        ..kept.clone()
      };
    }
  }

  // A round that ended in silence is written down as the ending it was, on the message it read, with why it sent
  // nothing where the round holds a reason (docs/wake.md, 「The names and the window」).
  async fn record_skip(&self, chat_id: i64, message_id: Option<i64>, reason: Option<&str>) {
    let judgement = Judgement {
      room_id: chat_id,
      message_id,
      gate_name: "skipped".to_owned(),
      verdict: "SKIP".to_owned(),
      detail: reason.map(str::to_owned),
      ms: None,
      round: rounds::current(),
    };

    if let Err(why) = self.0.receiver.units().gate.judge(&judgement).await {
      eprintln!("chat {chat_id}: the skip could not be written down: {why}");
    }

    self.publish(json!({
      "type": "skipped",
      "chatId": chat_id,
      "messageId": message_id,
      "verdict": "SKIP",
      "detail": reason,
    }));
  }

  // The answer a room asked for of this one, as a quiet instruction to the room that asked; a relay still waiting on
  // the order its line rides relays nothing.
  async fn relay_answer(&self, chat_id: i64, answer: &str) {
    let db = self.0.receiver.db();
    let now = now_ms();
    let row = one(
      db,
      r#"SELECT "id", "reply_to" FROM "say_relays"
         WHERE "chat_id" = $1 AND "delivered_at" IS NULL AND "order_id" IS NULL AND "expires_at" > $2
         ORDER BY "id" ASC LIMIT 1"#,
      vec![chat_id.into(), now.into()],
    )
    .await
    .ok()
    .flatten();
    let Some(row) = row else { return };
    let (Ok(id), Ok(reply_to)) = (row.try_get::<i64>("", "id"), row.try_get::<i64>("", "reply_to")) else {
      return;
    };

    let _ = run(
      db,
      r#"UPDATE "say_relays" SET "delivered_at" = $1 WHERE "id" = $2"#,
      vec![now.into(), id.into()],
    )
    .await;
    println!("answer from chat {chat_id} relayed to chat {reply_to}");

    let text = fill_marks(&CHAT_ROUND.relay.answer, &[("chat", &chat_id.to_string()), ("answer", answer)]);
    let queued = super::instructions::Queued {
      sort: Some(super::relays::RELAY_SORT),
      publisher: Some(&CHAT_ROUND.relay.tag),
      ..super::instructions::Queued::default()
    };

    if let Err(why) = super::instructions::queue(db, self.agent(), reply_to, &text, &queued).await {
      eprintln!("the relayed answer could not be queued: {}", why.detail);
    }
  }

  // The words a room still has waiting for a round: its buffer and what the queue is gathering.
  /// The messages waiting for a room's next round: those its conversation holds and those its queue gathers.
  /// The words a room's conversation holds for its next look, those the queue still gathers left out: what a
  /// round's next question or closing check takes.
  pub fn buffered(&self, chat_id: i64) -> Vec<i64> {
    self
      .state()
      .active
      .get(&chat_id)
      .map(|conv| conv.buffer.iter().map(|message| message.message_id).collect())
      .unwrap_or_default()
  }

  pub fn pending(&self, chat_id: i64) -> Vec<i64> {
    let state = self.state();
    let buffered = state.active.get(&chat_id).map(|conv| conv.buffer.clone()).unwrap_or_default();
    let gathering = state.queue.get(&chat_id).cloned().unwrap_or_default();
    let mut ids: Vec<i64> = vec![];

    for message in buffered.iter().chain(gathering.iter()) {
      if !ids.contains(&message.message_id) {
        ids.push(message.message_id);
      }
    }

    ids
  }

  // A session past its threshold folded, as work of its own after the round: the room marked folding while it
  // runs, so its next round waits and the touch of the quiet rooms skips it.
  async fn maybe_fold(
    &self,
    chat_id: i64,
    session: Option<&str>,
    ratio: Option<f64>,
    fold_at: Option<f64>,
    folds_itself: bool,
  ) {
    // A fold that is not made says why, unless the context is simply under the share (docs/wake.md).
    let Some(held) = session else {
      eprintln!("chat {chat_id}: no fold: the round holds no session");
      return;
    };

    // A session whose program carries its own fold is never folded here, and the journal says so once for it.
    if folds_itself {
      if self.state().folds_itself.insert(held.to_owned()) {
        eprintln!("chat {chat_id}: no fold of session {held}: the program carries its fold");
      }

      return;
    }
    let Some(carried) = ratio else {
      eprintln!("chat {chat_id}: no fold judged: the state of session {held} names no context");
      return;
    };

    if !super::fold::past_fold(session, ratio, fold_at) {
      return;
    }

    if self.state().folding.contains(&chat_id) {
      eprintln!(
        "chat {chat_id}: no fold of session {held} at {carried:.2}: a fold of the room is under way"
      );
      return;
    }

    // A session past its cache lifetime is not folded: the fold would pay its whole prefix again for nothing.
    match super::cache::expired(self.0.receiver.db(), self.lane()).await {
      Ok(false) => {}
      Ok(true) => {
        eprintln!(
          "chat {chat_id}: no fold of session {held} at {carried:.2}: it is past its cache lifetime"
        );
        return;
      }
      Err(why) => {
        eprintln!(
          "chat {chat_id}: no fold of session {held} at {carried:.2}: its cache lifetime did not read: {}",
          why.detail
        );
        return;
      }
    }

    eprintln!("chat {chat_id}: folding session {held} at {carried:.2} of its window");

    let this = self.clone();

    self.state().folding.insert(chat_id);
    self.0.receiver.news().begin_fold(chat_id);

    tokio::spawn(async move {
      let receiver = this.receiver();
      let held = this.state().active.get(&chat_id).map(|conv| conv.held.clone());

      match held {
        Some(held) => this.0.noting.fold(&receiver, this.lane(), chat_id, &held, &this).await,
        None => eprintln!("chat {chat_id}: no fold: the room's conversation ended before its fold began"),
      }

      this.state().folding.remove(&chat_id);
      this.0.receiver.news().end_fold(chat_id);
    });
  }

  // Whose the lines of a batch are, off the record's own read of the room's rows (`docs/messages.md`,
  // 「The archive」). A sender number settles nothing of whose a line is: in a room read through a person's account
  // the person's words and the agent's share one number. What the read says of each line is what the round's record
  // is judged from, and what it cannot say closes that round rather than leaving it open (`Lines::of`).
  async fn lines_of(&self, chat_id: i64, batch: &[Inbound]) -> Lines {
    let read = rows::agent_lines(self.0.receiver.db(), chat_id, batch).await;

    if let Err(why) = &read {
      eprintln!("chat {chat_id}: whose each line of the round is could not be read: {}", why.detail);
    }

    Lines::of(self.agent(), batch, read)
  }

  // Whose the lines of a push are, each room's read by its own numbers and the rooms' lines merged.
  async fn lines_of_any(&self, batch: &[Inbound]) -> Lines {
    let mut rooms: Vec<i64> = vec![];

    for message in batch {
      if !rooms.contains(&message.chat_id) {
        rooms.push(message.chat_id);
      }
    }

    let mut lines = Lines::default();

    for room in rooms {
      let room_batch: Vec<Inbound> =
        batch.iter().filter(|message| message.chat_id == room).cloned().collect();
      let room_lines = self.lines_of(room, &room_batch).await;

      lines.peoples.extend(room_lines.peoples);
      lines.messages.extend(room_lines.messages);
      lines.unattributed |= room_lines.unattributed;
      lines.brought_in |= room_lines.brought_in;
    }

    lines
  }

  /// The keepalive's touch of the quiet rooms' sessions, on the idle stretch the pass names where it shortens
  /// it.
  pub async fn touch(&self, idle_override_ms: Option<i64>) -> TouchAnswer {
    let lock = self.0.round.lock().await;

    // A replacement owed is made ahead of the touch: the agent is quiet, and the fresh session is what the touch
    // keeps warm (docs/unified-bmo.md, 「Replacing the session」).
    self.settle_owed_behind_round(None).await;

    let touched = super::touch::touch(&self.0.receiver, self, self.lane(), idle_override_ms).await;

    drop(lock);
    touched
  }

  /// What a line a person typed into the default answerer's program at `at_ms` goes with (docs/bmo-window.md,
  /// 「A line typed into the program」): the line itself as one of the system's own, under its tag. Nothing is asked
  /// and nothing waits behind a running round: the person's round is already under way in the program, and its
  /// answer is the program's.
  pub async fn typed_line(&self, text: &str, _session_id: &str, at_ms: i64) -> Result<String, Fault> {
    self
      .own_account_room()
      .await
      .ok_or_else(|| Fault::new("the account the agent belongs to has no private room"))?;

    Ok(super::typed::context(text, at_ms))
  }

  /// A round of a console talk (docs/unified-bmo.md, 「Console conversation in the private chat」): the owner
  /// speaking, so a round of his private chat on the session that chat resumes — his tools, his room's context,
  /// waiting its place behind whatever round is running or fold under way — whose answer is handed back rather
  /// than sent: no output gate reads it, no room sees it, and no room's window, read mark or typing moves for it.
  pub async fn talk(&self, request: &TalkRequest) -> Result<Option<String>, TalkFailure> {
    let _lock = self.round_clear_of(|state| !state.folding.is_empty()).await;

    // The talk is one person's words, his own, in his own room, so it is carried as his round: the speaker is the
    // one the room's words are his under, and his tools stand open to it for as long as it runs.
    let owners = self
      .own_account_room()
      .await
      .ok_or_else(|| TalkFailure::Other("the account the agent belongs to has no private room".into()))?;
    let _answering = self.begin_answering(Answering::of(owners).holding([self.owner()]), Vec::new());

    super::talk::answer(self, request).await
  }

  /// The conversations' own clock: the failure orders nobody took up looked over on the health policy's
  /// minute, for as long as the process stands.
  pub fn keep_clocks(&self) {
    let this = self.clone();
    let every = Duration::from_secs(receiver_policy::chat_health::CHAT_HEALTH.order.check_seconds);

    tokio::spawn(async move {
      loop {
        tokio::time::sleep(every).await;
        this.check_failure_orders().await;
      }
    });
  }

  /// The service's own line for every failure order the agent cannot answer, asked on the agent's own clock.
  pub async fn check_failure_orders(&self) {
    self.0.orders.check_failure_orders(&self.0.receiver, self.agent());
  }
}

// The slots followers' pictures stand in, one a follower.
static FOLLOWERS: AtomicU64 = AtomicU64::new(1);

// A paragraph offered to the working round, with the rooms its words and instructions came from, which the files it
// names are looked up in.
struct Offered {
  paragraph: Paragraph,
  rooms: Vec<i64>,
}

// What follows a round's send on its conversation's behalf: the round's picture published to the room's screens
// only where it changed, standing for a screen that connects later until the round ends, and what the rooms of the
// lane say meanwhile put into the round as they arrive.
pub struct Follower {
  conversations: Conversations,
  chat_id: i64,
  // The slot the round's picture stands in.
  slot: u64,
  told: Mutex<Told>,
  offered: Mutex<Option<Offered>>,
}

impl Follower {
  pub fn new(conversations: &Conversations, chat_id: i64) -> Self {
    Self {
      conversations: conversations.clone(),
      chat_id,
      slot: FOLLOWERS.fetch_add(1, Ordering::Relaxed),
      told: Mutex::new(Told::default()),
      offered: Mutex::new(None),
    }
  }

  fn offered(&self) -> MutexGuard<'_, Option<Offered>> {
    self.offered.lock().unwrap_or_else(PoisonError::into_inner)
  }

  /// Waits until words or a quiet instruction come into the lane.
  pub async fn arrived(&self) {
    self.conversations.0.arrived.notified().await;
  }

  // What came for the lane's rooms while the round works, taken where the round still takes it (docs/bmo-window.md,
  // 「The openings」, `push`): the rooms' words, as a question boundary takes them, and the working room's quiet
  // instructions delivered meanwhile where the round takes those too.
  pub async fn offer(&self) -> Option<Offer> {
    let chat_id = self.chat_id;
    let conversations = &self.conversations;
    {
      let mut state = conversations.state();
      let carried = state.active.get_mut(&chat_id)?.carried.as_mut()?;

      if !carried.open || carried.pushing {
        return None;
      }

      carried.pushing = true;
    }
    let messages = conversations.meanwhile(chat_id).await;
    // What the push takes stands with the round until the agency answers, where a cut-off reaches it; the paragraph
    // is built from a copy.
    let (instructions, ids) = ({
      let mut state = conversations.state();

      state.take_push(chat_id, messages.clone())
    })?;

    // Whose the words the round was given are, whether one came in relayed from another room and whether one stands
    // under no sender at all are written into its record here, before a paragraph built from them can reach it: a
    // round holding another person's words answers as nobody's own. A push that never goes in leaves the record
    // closed for that round (docs/api.md, 「Supervisors」).
    let lines = conversations.lines_of_any(&messages).await;
    let relayed = super::instructions::relayed(conversations.0.receiver.db(), &ids).await;

    conversations.join_answering(chat_id, &lines, relayed);

    let mut rooms = vec![chat_id];

    for message in &messages {
      if !rooms.contains(&message.chat_id) {
        rooms.push(message.chat_id);
      }
    }

    let built = super::mid_round::paragraph(&Push {
      receiver: &conversations.0.receiver,
      agent: conversations.agent(),
      messages: &messages,
      instructions: &instructions,
      instruction_ids: &ids,
    })
    .await;
    let mut state = conversations.state();
    // A cut-off heard while the paragraph was built let go what it carries, so it does not go out.
    let goes = state
      .active
      .get(&chat_id)
      .and_then(|conv| conv.carried.as_ref())
      .is_some_and(|carried| carried.open && carried.taken.is_some());

    match built {
      Ok(paragraph) if goes => {
        let words = paragraph.text.clone();
        let answers = messages.iter().map(|message| message.message_id).collect();

        *self.offered() = Some(Offered { paragraph, rooms });

        Some(Offer { words, answers })
      }
      built => {
        if let Err(why) = built {
          eprintln!("chat {chat_id}: words for the working send could not be put in: {}", why.detail);
        }

        state.give_back_taken(chat_id);

        if let Some(carried) = state.active.get_mut(&chat_id).and_then(|conv| conv.carried.as_mut()) {
          carried.pushing = false;
        }

        None
      }
    }
  }

  /// The session carrying the round now, as the agency named its run: the rows its prompt holds written as
  /// carried by it where no send carried them before, and every row pushed into it from now on.
  pub async fn carried_by(&self, session: &str) {
    let own = {
      let mut state = self.conversations.state();
      let Some(carried) = state.active.get_mut(&self.chat_id).and_then(|conv| conv.carried.as_mut()) else {
        return;
      };

      carried.session = Some(session.to_owned());
      carried.own.clone()
    };

    if let Err(why) =
      super::instructions::carried_by(self.conversations.0.receiver.db(), &own, session).await
    {
      eprintln!(
        "chat {}: the rows the working send carries were not written down: {}",
        self.chat_id, why.detail
      );
    }
  }

  /// The room's messages this round's own send handed its session are marked read in the record, where the program
  /// has been seen to take them (docs/messages.md, 「Read counts」): taken out of the round here, so no later look
  /// marks them again.
  pub async fn mark_handed(&self) {
    let marks = {
      let mut state = self.conversations.state();

      match state.active.get_mut(&self.chat_id).and_then(|conv| conv.carried.as_mut()) {
        Some(carried) => std::mem::take(&mut carried.marks),
        None => return,
      }
    };

    if marks.is_empty() {
      return;
    }

    let delivered: Vec<(i64, i64)> =
      marks.into_iter().map(|message_id| (self.chat_id, message_id)).collect();

    super::read_mark::mark(&self.conversations.receiver(), &delivered).await;
  }

  // What the send took joins the send: its messages shown to the send, waiting for the marks that settle them,
  // its instructions among the rows the send settles, carried by the send that took them. What it did not take,
  // refused or met by a wait on a person, goes back to the front of what waits. What a cut-off let go while the
  // push was out neither joins the send nor goes back.
  pub async fn settle(&self, outcome: AsideOutcome) {
    let chat_id = self.chat_id;
    let Some(offered) = self.offered().take() else { return };
    let Offered { paragraph, .. } = offered;
    let conversations = &self.conversations;
    let took = {
      let mut state = conversations.state();
      let (took, back) = {
        let Some(conv) = state.active.get_mut(&chat_id) else { return };
        let Some(carried) = conv.carried.as_mut() else { return };

        carried.pushing = false;

        let Some(taken) = carried.taken.take() else { return };

        if outcome == AsideOutcome::Delivered {
          let Taken {
            messages,
            instructions,
            ids,
            roads,
            ..
          } = taken;
          let took = (
            messages.len(),
            instructions.len(),
            messages.clone(),
            ids.clone(),
            carried.session.clone(),
          );

          carried.quiet = false;
          carried.shown.extend(messages);
          carried.roads.extend(roads);
          carried.settling.extend(ids);
          carried.pushed.push(paragraph.text);

          if !paragraph.instructions.is_empty() {
            carried.pushed_instructions.push(paragraph.instructions);
          }

          (Some(took), None)
        } else {
          (None, Some(taken))
        }
      };

      if let Some(taken) = back {
        state.give_back(chat_id, taken.messages, taken.instructions, taken.ids, taken.roads, taken.events);
      }

      took
    };
    let Some((messages, pushed, took, ids, session)) = took else { return };

    if let Some(session) = session
      && let Err(why) = super::instructions::carried_by(conversations.0.receiver.db(), &ids, &session).await
    {
      eprintln!(
        "chat {chat_id}: the rows pushed into the working send were not written down: {}",
        why.detail
      );
    }

    conversations.took_meanwhile(chat_id, &took);

    // The agency answered that the send took these words: each message the round accepted stands read in its own
    // room, where that room holds one person and one supervisor (docs/messages.md, 「Read counts」).
    let marks: Vec<(i64, i64)> = took.iter().map(|message| (message.chat_id, message.message_id)).collect();

    super::read_mark::mark(&conversations.receiver(), &marks).await;

    println!(
      "chat {chat_id}: {messages} message(s) and {pushed} instruction(s) went into the working send"
    );
  }

  // The working round is over: it takes no more, words offered and never answered for go back, and what the
  // pushes grew the round by is the round's to decide on.
  pub fn finish(&self) -> Option<Carried> {
    self.offered().take();
    self.conversations.0.receiver.news().clear_standing(self.slot);

    let mut state = self.conversations.state();

    state.give_back_taken(self.chat_id);

    let conv = state.active.get_mut(&self.chat_id)?;

    conv.carried.take()
  }

  // The round's picture, published to the room's screens where it changed (docs/receiver.md, 「The event stream」).
  pub fn progressed(&self, progress: &RunProgress) {
    let told = self.told.lock().unwrap_or_else(PoisonError::into_inner).tell(
      progress,
      now_ms(),
      CHAT_ROUND.progress.gap_ms as i64,
    );
    let Some(picture) = told else { return };

    let message = self
      .conversations
      .state()
      .active
      .get(&self.chat_id)
      .and_then(|conv| conv.held.last_consumed_id);

    self.conversations.publish_standing(
      self.slot,
      json!({ "type": "run-progress", "chatId": self.chat_id, "messageId": message, "progress": picture }),
    );
  }

  // The paragraphs pushed into the round's send so far, in the order they went in.
  pub fn pushed(&self) -> Vec<String> {
    self
      .conversations
      .state()
      .active
      .get(&self.chat_id)
      .and_then(|conv| conv.carried.as_ref())
      .map(|carried| carried.pushed.clone())
      .unwrap_or_default()
  }
}

// A round left on a way that never finished it lets its picture go all the same.
impl Drop for Follower {
  fn drop(&mut self) {
    self.conversations.0.receiver.news().clear_standing(self.slot);
  }
}

/// The one journal line a conversation says for the room's words it lets go unanswered, naming them, where it held
/// any (docs/wake.md, 「Who reaches the session」).
pub fn unanswered(chat_id: i64, messages: &[i64], why: &str) {
  if messages.is_empty() {
    return;
  }

  let named = messages.iter().map(i64::to_string).collect::<Vec<_>>().join(", ");

  println!("chat {chat_id}: message(s) {named} go unanswered: {why}");
}

/// The one journal line a conversation says when the room's words start waiting for its next round, naming them
/// and why they wait (docs/messages.md, 「Read marker」).
fn left_waiting(chat_id: i64, messages: &[i64], why: &str) {
  if messages.is_empty() {
    return;
  }

  let named = messages.iter().map(i64::to_string).collect::<Vec<_>>().join(", ");

  println!("chat {chat_id}: message(s) {named} wait for the room's next round: {why}");
}

/// Every event of a room goes out as the agent's own: under the speaker its rounds there are shown as, unless the
/// event already names its own.
pub fn told_as(mut event: Value, speaker: Option<Value>) -> Value {
  if event.get("speaker").is_none()
    && let Some(speaker) = speaker
  {
    event["speaker"] = speaker;
  }

  event
}

/// Who an agent's rounds in a room are shown as (docs/api.md, 「Events and the live board」): `{id, name}`, its
/// registration name and the number its words are filed under there — the room's own identity for the default
/// answerer, the number the room's road or else the record gave any other agent — or a null number where the room
/// gives it none.
pub async fn speaker(receiver: &Receiver, agent: &str, chat_id: i64) -> Result<Value, String> {
  let roads = receiver.roads();
  let identity = roads.identity_in(chat_id).await?;
  let designated = designated(receiver, agent).await;
  let tried = roads.room_road(chat_id).await?.into_iter().chain([Road::Record.key().to_owned()]);
  let mut id = None;

  for road in tried {
    id = wake::agents::own_number(receiver, &designated, &road, identity).await.ok().flatten();

    if id.is_some() {
      break;
    }
  }

  Ok(json!({ "id": id, "name": agent }))
}

// The agent as the wake judges it: the default answerer known as such whether or not the agency registers it, and
// where the agency does not answer, the agent by its name alone.
async fn designated(receiver: &Receiver, agent: &str) -> wake::agents::Designated {
  if let Ok(default) = wake::agents::default_designated(receiver).await
    && default.name == agent
  {
    return default;
  }

  match wake::agents::registered(receiver, agent).await {
    Ok(Some(designated)) => designated,
    _ => wake::agents::Designated {
      name_tag: wake::agents::default_name_tag(agent),
      accounts: Vec::new(),
      name: agent.to_owned(),
      call_names: Vec::new(),
      window_seconds: None,
      owner_account: None,
      owner_unit: None,
      default_answerer: agent == receiver.default_answerer(),
    },
  }
}

// The room's screens told that its conversation is waiting on what it read, and nothing more has come.
fn waited(chat_id: i64, message_id: Option<i64>, verdict: Option<&str>) -> Value {
  json!({
    "type": "waited",
    "chatId": chat_id,
    "messageId": message_id,
    "verdict": verdict,
  })
}

// Whether one message of a room stands at or before another, by the moment it was sent and the order it was
// filed in rather than by its number, since a room's numbers come from the service and are not its own.
async fn stands_at_or_before(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
  other_id: i64,
) -> bool {
  let row = one(
    db,
    r#"SELECT (m."sent_at", m."rowid") <= (r."sent_at", r."rowid") AS "earlier"
       FROM "messages" m, "messages" r
       WHERE m."chat_id" = $1 AND m."message_id" = $2 AND r."chat_id" = $1 AND r."message_id" = $3"#,
    vec![chat_id.into(), message_id.into(), other_id.into()],
  )
  .await
  .ok()
  .flatten();

  match row {
    None => message_id <= other_id,
    Some(row) => row.try_get::<bool>("", "earlier").unwrap_or(message_id <= other_id),
  }
}

// The rows of the quiet instructions no round took, back in the queue.
async fn return_instructions(db: &DatabaseConnection, ids: Vec<i64>) {
  let placeholders = (1..=ids.len()).map(|at| format!("${at}")).collect::<Vec<_>>().join(", ");

  let query = format!(
    r#"UPDATE "instructions" SET "handed_at" = NULL WHERE "id" IN ({placeholders}) AND "delivered_at" IS NULL"#
  );

  if let Err(why) = run(db, &query, ids.iter().map(|id| (*id).into()).collect()).await {
    eprintln!("instructions could not be returned: {}", why.detail);
  }
}

/// Whether the agent's rounds go on one session across its rooms, as its registration says.
/// One room's situation note updated by one round of the agent's one session, in that room (docs/instruction.md,
/// 「The situation note」): the note as it stands and what the room's record holds past it go in, the answer is the
/// note, and the room is owed none from then on. A room whose record holds nothing the note has not read is
/// settled with no round. A round whose run failed leaves the room owed. The round goes on the session as it stands:
/// the session that answered in the room writes its note, whatever is about to become of it. Whether a round went in.
async fn update_note(
  receiver: &Receiver,
  conversations: &Conversations,
  agent: &str,
  chat_id: i64,
  session: Option<&str>,
) -> Result<bool, Failure> {
  let db = receiver.db();
  let update = super::situation::update_of(receiver, chat_id)
    .await
    .map_err(|why| Failure::Failed(why.detail))?;
  let Some(update) = update else {
    super::situation::settle(db, agent, chat_id).await;

    return Ok(false);
  };
  let asking = Asking {
    chat_id,
    session: session.unwrap_or_default().to_owned(),
    prompt: update.prompt.clone(),
    via: None,
    answers: vec![],
    began: now_ms(),
    context: vec![],
    standing: true,
    once: false,
    // A session is named for the notes written ahead of its handover alone.
    handoff: session.is_some(),
  };
  let held = Held {
    lane: agent.to_owned(),
    chat_id,
    session: session.map(str::to_owned),
    account: None,
    context_tokens: None,
    replaced: vec![],
    last_consumed_id: None,
  };
  let reply = conversations.carry_quietly(&asking, &held).await?;

  if let Err(why) = super::situation::written(db, &update, &reply.text).await {
    eprintln!("chat {chat_id}: the situation note was not kept: {}", why.detail);
  }

  super::situation::settle(db, agent, chat_id).await;

  Ok(true)
}

pub async fn unified_session(receiver: &Receiver, agent: &str) -> bool {
  // A lane keeps its supervisor's scope, so a lane's key is read as the supervisor it names.
  let agent = super::lane::agent_of(agent);
  let listed = receiver.agents().await.ok();

  listed
    .as_ref()
    .and_then(|listed| listed.agents.iter().find(|one| one.name == agent))
    .and_then(|found| found.row.get("sessionScope").and_then(Value::as_str))
    .is_some_and(|scope| scope == "agent")
}
