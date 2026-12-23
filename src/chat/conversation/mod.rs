//! The conversations of one lane of a conversational agent, every room's in one but for the rooms keeping a program
//! of their own, each a lane of its own (docs/wake.md; docs/bmo-window.md; docs/unified-bmo.md, 「A room with a
//! program of its own」): what a room says joins its queue and is handed over together once the queue's delay is
//! up; the room's conversation wakes, or takes the words into the round it is running. A round reads what is
//! waiting, asks the session for its answer and sends that answer as the room's message, and the room's window keeps
//! it listening without being called while it stands.

mod answering;
mod follower;
mod queue;
mod quiet;
mod round;
mod round_lock;
mod seams;
mod stalled;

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
use bmo_chat_client::ChatSend;
use receiver_codes::SessionReason;
use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::fill_marks;
use receiver_ports::agency::Said;
use receiver_ports::gate::{Judgement, SituationEvent};
use sea_orm::DatabaseConnection;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::task::{AbortHandle, JoinHandle};

pub use answering::{Answering, AnsweringRound, HeardMessage, Lines};
use follower::left_waiting;
pub use follower::{Follower, told_as, unanswered};
use quiet::{QuietMark, Stood};
use round_lock::{RoundGuard, RoundLock};
pub use seams::{
  Aside, AsideOutcome, Asking, Carrying, CutBy, Failure, Health, Held, Hooks, Noting, Offer, Orders, Reply,
  Sending, Sent, Talking, Touching, Typing, Unsent,
};
use stalled::{Delivery, Took, Waiting};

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
  // The name of the quiet round working in the room, apart from the pump's own round.
  quiet: Option<String>,
  took: Took,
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

impl Conv {
  // Whether a round stands in the room, the pump's or a quiet one.
  fn has_round(&self) -> bool {
    self.in_flight || self.quiet.is_some()
  }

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
      quiet: None,
      took: Took::default(),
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

// A round under way, counted until it is dropped.
struct UnderWay(Conversations);

impl Drop for UnderWay {
  fn drop(&mut self) {
    let mut state = self.0.state();

    state.rounds = state.rounds.saturating_sub(1);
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
  // The words that left the queue, or a stalled line, and have not yet reached their conversation.
  delivering: HashMap<u64, Delivery>,
  // How many deliveries were written down, which numbers the next.
  deliveries: u64,
  // The tasks pumping each room's rounds.
  pumps: HashMap<i64, Vec<AbortHandle>>,
  // The rooms the watch found waiting while nothing worked.
  stalled: HashMap<i64, Waiting>,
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

/// Every room's queue of an agent's conversations kept gathering until this is dropped.
pub struct QueueHold {
  _held: tokio::sync::OwnedRwLockWriteGuard<()>,
}

/// What a reset cut off of an agent's conversations: the rows of the quiet instructions let go unread.
#[derive(Debug, Default)]
pub struct CutOff {
  pub instructions: Vec<i64>,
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
  round: RoundLock,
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
      round: RoundLock::default(),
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

  /// The room whose own lane these conversations are, none for any other lane.
  pub fn own_room(&self) -> Option<i64> {
    self.0.lane.own_room()
  }

  /// The room whose live talk these conversations answer, none for any other lane.
  pub fn live_room(&self) -> Option<i64> {
    self.0.lane.live_room()
  }

  /// Every word of a room's waiting in this lane taken out of it, oldest first, each with what its road said of
  /// the room, and the room's conversation closed.
  pub async fn drain(&self, chat_id: i64) -> Vec<(Inbound, Room)> {
    // What a word no conversation holds is handed on with; a room that cannot be read is taken as sealed.
    let facts = self.0.receiver.roads().room_facts(chat_id).await.unwrap_or_else(|why| {
      eprintln!("chat {chat_id}: the room's facts were not read: {why}");

      Room {
        sealed: true,
        ..Room::default()
      }
    });
    let words = {
      let mut state = self.state();
      let mut words: Vec<(Inbound, Room)> = Vec::new();

      if let Some(back) = state.given_back.remove(&chat_id) {
        words.extend(back.words.into_iter().map(|word| (word, back.room)));
      }

      if let Some(conv) = state.active.get_mut(&chat_id) {
        let room = conv.room;
        let taken = conv.carried.as_mut().and_then(|carried| carried.taken.take());

        words.extend(taken.map(|taken| taken.messages).unwrap_or_default().into_iter().map(|word| (word, room)));
        words.extend(conv.buffer.drain(..).map(|word| (word, room)));
      }

      for delivery in state.drop_deliveries(|room| room == chat_id) {
        words.extend(delivery.words.into_iter().map(|word| (word, delivery.room)));
      }

      let gathered = state.queue.remove(&chat_id).unwrap_or_default();

      let room = state.active.get(&chat_id).map_or(facts, |conv| conv.room);

      words.extend(gathered.into_iter().map(|word| (word, room)));
      words
    };

    self.close(chat_id).await;

    let mut seen = HashSet::new();
    let mut words: Vec<(Inbound, Room)> =
      words.into_iter().filter(|(word, _)| word.chat_id == chat_id && seen.insert(word.message_id)).collect();

    words.sort_by_key(|(word, _)| word.message_id);
    words
  }

  /// The talk's session asked for its summary, as a quiet round of the room behind whatever round is running;
  /// none where it wrote none.
  pub async fn talk_summary(&self, chat_id: i64, prompt: &str) -> Option<String> {
    let _lock = self.0.round.take("a talk's summary").await;
    let asking = Asking {
      chat_id,
      session: String::new(),
      prompt: prompt.to_owned(),
      via: None,
      answers: vec![],
      began: now_ms(),
      context: Default::default(),
      standing: true,
      once: true,
      handoff: false,
    };
    let held = self.held_session(chat_id).await;
    let asked = self.carry_quietly(&asking, &held).await;

    // Cleared under the round's lock, so no send before the summary is told the talk is on again.
    self.0.receiver.talk_lanes().untold(chat_id);

    self.close_idle(chat_id).await;

    match asked {
      Ok(reply) => Some(crate::form::strip_prompt_scaffolding(&reply.text)).filter(|text| !text.is_empty()),
      Err(failure) => {
        eprintln!("chat {chat_id}: the talk's session wrote no summary: {}", failure.said());

        None
      }
    }
  }

  // A conversation a quiet round opened and left with nothing to do is closed.
  async fn close_idle(&self, chat_id: i64) {
    let idle = self
      .state()
      .active
      .get(&chat_id)
      .is_some_and(|conv| !conv.has_round() && conv.buffer.is_empty() && conv.instructions.is_empty());

    if idle {
      self.close(chat_id).await;
    }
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

  /// Everything waiting for the agent's rounds in every room let go unread, as its reset cuts it off: the words the
  /// queue gathers, those a conversation holds or waits on and those a push took for a working round the agency
  /// has not answered for, and its quiet instructions, among them a push's, whose rows it answers with
  /// for the reset to settle (docs/wake.md, 「An agent's reset」).
  pub fn cut_off(&self) -> CutOff {
    let mut state = self.state();
    let mut rooms: Vec<i64> = state.queue.drain().map(|(chat_id, _)| chat_id).collect();
    let mut instructions = vec![];

    state.given_back.clear();
    state.reopening.clear();

    for delivery in state.drop_deliveries(|_| true) {
      rooms.push(delivery.chat_id);
      instructions.extend(delivery.rows);
    }

    for (chat_id, conv) in &mut state.active {
      rooms.push(*chat_id);
      conv.buffer.clear();
      conv.took = Took::default();
      conv.instructions.clear();
      conv.instruction_roads.clear();
      conv.instruction_events.clear();
      instructions.append(&mut conv.instruction_ids);

      if let Some(taken) = conv.carried.as_mut().and_then(|carried| carried.taken.take()) {
        rooms.extend(taken.messages.iter().map(|message| message.chat_id));
        instructions.extend(taken.ids);
      }
    }

    drop(state);

    for chat_id in rooms {
      self.0.receiver.news().drop_queued(chat_id);
    }

    CutOff { instructions }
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
      state.stalled.remove(&chat_id);
      state.drop_deliveries(|room| room == chat_id);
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
      && state.delivering.is_empty()
      && state.folding.is_empty()
      && state
        .active
        .values()
        .all(|conv| !conv.has_round() && conv.buffer.is_empty() && conv.instructions.is_empty())
  }

  /// Whether no words of any room wait for the agent: nothing gathering, on its way, or left unread for a round
  /// still to come.
  fn quiet(&self) -> bool {
    let state = self.state();

    state.queue.is_empty()
      && state.delivering.is_empty()
      && state.active.values().all(|conv| conv.buffer.is_empty() && conv.instructions.is_empty())
  }

  /// The replacement the agent's one session owes made now where the agent is quiet, behind its round: true where
  /// one was made. A round holding the lock makes it once it ends.
  pub async fn settle_owed(&self) -> bool {
    let Some(held) = self.0.round.try_take("an owed replacement") else {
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
      guard = self.0.round.take("a handoff") => Some(guard),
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
      .filter(|(_, conv)| conv.has_round())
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
            !conv.has_round()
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

  /// Whether nothing of a room's stands to be answered now: no round in flight there and no words in its buffer,
  /// or no conversation in it at all.
  pub fn settled(&self, chat_id: i64) -> bool {
    self
      .state()
      .active
      .get(&chat_id)
      .is_none_or(|conv| !conv.has_round() && conv.buffer.is_empty())
  }

  /// Whether the room is settled with no words on their way to a conversation.
  pub fn at_rest(&self, chat_id: i64) -> bool {
    self.settled(chat_id) && !self.state().queue.contains_key(&chat_id)
  }

  /// Whether a round of the agent's stands in any room now.
  pub fn busy(&self) -> bool {
    self.state().active.values().any(|conv| conv.has_round())
  }

  /// Whether a round of the agent's is working in the room now, from its first send until its answer goes out.
  pub fn in_round(&self, chat_id: i64) -> bool {
    self.state().active.get(&chat_id).is_some_and(Conv::has_round)
  }

  /// Whether the round working in the room now is a quiet one, which sends nothing into the room
  /// (docs/bmo-window.md, 「Quiet instruction」).
  pub fn in_quiet_round(&self, chat_id: i64) -> bool {
    self
      .state()
      .active
      .get(&chat_id)
      .is_some_and(|conv| conv.has_round() && conv.carried.as_ref().is_some_and(|carried| carried.quiet))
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
  /// hold on the agent, the verb the road performs and the agent's standing to send there — then the send, on the
  /// road the round answers on in its own room and on the other room's own road in any other, tried the policy's number of times, then everything that follows the room's answer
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
      .filter(|conv| conv.has_round())
      .and_then(|conv| conv.working.clone())
      .ok_or_else(|| format!("no round of {agent} is working to say this with"))?;
    let verb = send_verb(&said);
    // The round's road is its own room's alone: any other room is spoken to on that room's own road.
    let mut via = match said.via {
      Some(named) => Some(named),
      None if chat_id == round_chat => Some(working.via.clone()).filter(|road| !road.is_empty()),
      None => receiver.roads().answering(chat_id, None).await?.map(|road| road.key().to_owned()),
    };

    // Words said aloud into a room whose own road is the record go out on it, whichever road the round was read on:
    // the record alone takes a message before its sound.
    if said.spoken.is_some() && receiver.roads().answering(chat_id, None).await? == Some(Road::Record) {
      via = Some(Road::Record.key().to_owned());
    }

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

    // A talk's session writes no note: the room's note is the working session's.
    if receiver.situation_updates()
      && target.live_room().is_none()
      && unified_session(&receiver, target.agent()).await
    {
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
      conv.has_round()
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
  // may be woken by it (docs/wake.md, 「Who reaches the session」).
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

          if room != chat_id && !conv.has_round() {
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
    let folding = self.begin_fold(chat_id);

    tokio::spawn(async move {
      let _folding = folding;
      let receiver = this.receiver();
      let held = this.state().active.get(&chat_id).map(|conv| conv.held.clone());

      match held {
        Some(held) => this.0.noting.fold(&receiver, this.lane(), chat_id, &held, &this).await,
        None => eprintln!("chat {chat_id}: no fold: the room's conversation ended before its fold began"),
      }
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
    let lock = self.0.round.take("a touch").await;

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
    let _lock = self.round_clear_of("a talk", |state| !state.folding.is_empty()).await;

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
