//! The chat receiver (docs/receiver.md): what becomes of a message whichever chat service handed it over. A
//! service hands one over with what it knows of the room, and this decides — is the room listened to, is it the
//! owner setting something, is it the agent's own — keeps it, and hands it to the wake, which decides whom it
//! wakes. Nothing here reads which service a message came from in order to decide anything.

pub mod agent_pictures;
pub mod avatars;
pub mod chain;
pub mod commands;
pub mod default_answerer;
pub mod figures;
pub mod file_fills;
pub mod files;
pub mod handover;
pub mod hearing;
pub mod incoming;
pub mod labels;
pub mod line_mends;
pub mod listening;
pub mod metadata;
pub mod notices;
pub mod ownership;
pub mod pictures;
pub mod pinned;
pub mod platform;
pub mod readers;
pub mod reads;
pub mod resends;
pub mod rows;
pub mod senders;
pub mod speech;
pub mod unnamed_rows;
pub mod wake;

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use axum::{body::Body, response::Response};
use futures_util::future::BoxFuture;
use receiver_codes::{RoomRemovalRefusal, SettingFact};
use receiver_policy::kept::KEPT;
use receiver_ports::agency::{Agency, Agents};
use receiver_ports::brain::BrainUnit;
use receiver_ports::gate::Gate;
use receiver_ports::hearing::Hearing;
use receiver_ports::holders::Holders;
use receiver_ports::http::{Answer, PortFailure};
use receiver_ports::job::Job;
use receiver_ports::room_moves::Followers;
use receiver_ports::slots::Filled;
use receiver_ports::speech::SpeechEngine;
use receiver_ports::touch::Touch;
use receiver_ports::web::Web;
use sea_orm::DatabaseConnection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Fault;
use crate::chat::conversation::{Talking, Touching, Typing};
use crate::chat::output_language::OutputLanguages;
use crate::chat::talk::Standing;
use crate::data_root::DataRoot;
use crate::now_ms;
use crate::roads::{Road, Roads};
use crate::room_moves::elsewhere::Elsewhere;
use crate::room_record::{Facing, RoomHolding, Says};
use commands::{CommandKind, OwnerCommand, parse_owner_command};
use speech::{NotSaid, Speech};

/// A message as the receiver keeps it and hands it on: the row the database keeps, the road it came in on and
/// the account that read it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Inbound {
  pub chat_id: i64,
  pub message_id: i64,
  pub sender_id: Option<i64>,
  pub sender_name: String,
  pub sent_at: i64,
  pub text: String,
  pub image_path: Option<String>,
  /// `stored` or `failed` for a picture the message carried, where its keeping was tried; none for no picture.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub image_state: Option<String>,
  /// What the listening tool heard in a voice note, once the recording stands.
  pub transcript: Option<String>,
  /// How long the recording ran, where the listening tool heard it.
  pub voice_seconds: Option<f64>,
  /// `heard` or `failed`, for a voice note whose recording was heard; none for a message that carries no voice.
  pub voice_state: Option<String>,
  pub reply_to_message_id: Option<i64>,
  /// The part of the answered message the reply quotes, where its sender chose it; none for a reply to the whole
  /// message and for a message that answers nothing.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub quoted_passage: Option<String>,
  /// The key of the road that took it in. Kept and handed on; never compared to a literal.
  pub via: String,
  /// The person's account whose messenger account carried it in, where a chat service read the room through one
  /// of its own rather than through its own account (`docs/receiver.md`, 「A room read through a person's
  /// account」). None for every line a service read through its own account.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub reader_account: Option<i64>,
  /// The read mode the road read it by.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub mode: Option<String>,
  /// Whether it was read through somebody else's account, once the wake has judged it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub via_reader: Option<bool>,
  /// Whether the record keeps this line as an agent's, under whichever number it stands, stamped off the row
  /// where the wake hands a line on (`docs/messages.md`, 「The archive」). None where nothing read the row.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub agents_own: Option<bool>,
  /// The send of several it went out in, named by the number of the send's first message; none for a message
  /// sent alone.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub album: Option<i64>,
}

/// What the platform said of a message beyond the row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Context {
  /// What the platform calls the room now.
  pub room_title: Option<String>,
  pub sender_username: Option<String>,
  /// Who wrote the message this one answers: whom an owner's mute aimed by answering names.
  pub reply_to_sender_id: Option<i64>,
  /// The words the person typed, where the row carries a placeholder for what they sent.
  pub spoken_text: Option<String>,
  pub carries_file: bool,
  /// Whether the chat service is still gathering the message's file, and hands it over later.
  pub gathering: bool,
  /// The line the platform said, its `code` and `fields`, where the message is one rather than anyone's words; the
  /// message is kept as a fixed line (docs/voiced-notices.md, 「Lines that stay fixed」).
  pub line: Option<Value>,
  /// The place the message shares, its coordinates and name, kept beside its words.
  pub place: Option<Value>,
}

/// What the road a message came in on says of its room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Room {
  /// Who the agent is in the room, where the road knows.
  pub identity: Option<i64>,
  /// Whose one-to-one with the agent the room is, by the person's sender number, where the road says it is one.
  pub private_to: Option<i64>,
  /// Whether the room is someone's private room whose person cannot be named now: no group, though no one is read
  /// as its one-to-one.
  pub sealed: bool,
}

impl Room {
  /// Whether the room is someone's one-to-one with the agent, named or sealed: no group.
  pub fn one_to_one(self) -> bool {
    self.private_to.is_some() || self.sealed
  }
}

/// Why a message could not be received.
#[derive(Debug, thiserror::Error)]
pub enum NotReceived {
  #[error(transparent)]
  Store(#[from] Fault),
  #[error(transparent)]
  Said(#[from] NotSaid),
  #[error(transparent)]
  Unit(#[from] PortFailure),
}

impl From<String> for NotReceived {
  fn from(detail: String) -> Self {
    Self::Store(Fault::new(detail))
  }
}

impl From<sea_orm::DbErr> for NotReceived {
  fn from(error: sea_orm::DbErr) -> Self {
    Self::Store(error.into())
  }
}

/// Where the room's screens hear the receiver's news, and where its live board reads what the process runs
/// (docs/receiver.md, 「The event stream」). The stream itself is the events module's; a hearer that stands
/// for it in a test answers the rest as nothing.
pub trait News: Send + Sync {
  fn message(&self, chat_id: i64, message_id: i64);

  fn window(&self, _chat_id: i64) {}

  fn window_closed(&self, _chat_id: i64, _agent: &str, _at: i64) {}

  fn room_removed(&self, _chat_id: i64) {}

  /// A room whose messages and files were cleared (docs/receiver.md, 「Clearing a room's record」).
  fn room_cleared(&self, _chat_id: i64) {}

  /// A room that is another one now (docs/receiver.md, 「A room given another number」).
  fn room_moved(&self, _from: i64, _to: i64) {}

  fn publish(&self, _event: &Value) {}

  /// An event published that also stands, in the slot `slot` names, for a screen that connects later, until another
  /// takes the slot or it is cleared.
  fn publish_standing(&self, _slot: u64, event: &Value) {
    self.publish(event)
  }

  fn clear_standing(&self, _slot: u64) {}

  /// An event of the present, a typing mark or a presence, told as it comes with no id and outside the ring, and
  /// standing under `key` for a screen that opens later (docs/receiver.md, 「Typing and presence」).
  fn tell_present(&self, _key: &str, _event: &Value) {}

  /// An event of the present told as it comes, and whatever stood under `key` let go.
  fn end_present(&self, _key: &str, _event: &Value) {}

  fn queue_message(&self, _chat_id: i64, _message_id: i64) {}

  fn drop_queued(&self, _chat_id: i64) {}

  fn begin_fold(&self, _chat_id: i64) {}

  fn end_fold(&self, _chat_id: i64) {}

  fn forget_room(&self, _chat_id: i64) {}

  fn begin_round(&self, _round: &Value) -> u64 {
    0
  }

  fn move_round(&self, _id: u64, _message_ids: &[i64]) {}

  fn end_round(&self, _id: u64) {}

  fn picture(&self) -> Value {
    json!({ "at": now_ms() / 1000, "rounds": [], "compacting": [], "queued": [] })
  }

  fn held(&self) -> Vec<Value> {
    vec![]
  }

  fn started(&self) -> i64 {
    0
  }

  fn listen(&self, _after: i64, _run: Option<&str>) -> Response {
    Response::new(Body::empty())
  }
}

/// News nobody hears, where nothing stands to hear it.
pub struct Unheard;

impl News for Unheard {
  fn message(&self, _chat_id: i64, _message_id: i64) {}
}

/// How a message came to the wake: words a room said, or an answer a process beside the receiver filed under an
/// agent's own number, which wakes no agent by its own words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
  Words,
  Filed,
}

/// Whom a kept message wakes, by the one rule (docs/wake.md).
pub trait Wake: Send + Sync {
  /// A message's words, with whether the owner said them.
  fn words<'a>(
    &'a self,
    receiver: &'a Receiver,
    inbound: &'a Inbound,
    room: Room,
    owner: bool,
    how: How,
  ) -> BoxFuture<'a, Result<(), NotReceived>>;

  /// A kept message's file, once its bytes stand, with the caption it came under.
  fn file<'a>(
    &'a self,
    receiver: &'a Receiver,
    inbound: &'a Inbound,
    room: Room,
    owner: bool,
    caption: &'a str,
  ) -> BoxFuture<'a, Result<(), NotReceived>>;
}

/// The wake where none stands: a kept message wakes nobody.
pub struct Nobody;

impl Wake for Nobody {
  fn words<'a>(
    &'a self,
    _receiver: &'a Receiver,
    _inbound: &'a Inbound,
    _room: Room,
    _owner: bool,
    _how: How,
  ) -> BoxFuture<'a, Result<(), NotReceived>> {
    Box::pin(async { Ok(()) })
  }

  fn file<'a>(
    &'a self,
    _receiver: &'a Receiver,
    _inbound: &'a Inbound,
    _room: Room,
    _owner: bool,
    _caption: &'a str,
  ) -> BoxFuture<'a, Result<(), NotReceived>> {
    Box::pin(async { Ok(()) })
  }
}

/// The instruction pass: asked to hand a row over at once rather than at its next tick, and asked for the rows
/// of one agent riding a room's next round as that round starts.
pub trait Pass: Send + Sync {
  fn kick(&self);

  fn riders<'a>(&'a self, agent: &'a str, chat_id: i64) -> BoxFuture<'a, ()>;

  /// An agent's rows held until the agency answers again, for a round of its that failed with the agency
  /// unreachable.
  fn hold(&self, _agent: &str) {}
}

/// Where a woken agent's round goes: its conversations, which take the files leading up to the message ahead of
/// it and the message itself into the room's queue, opening the room's window where its ground does and marking
/// the message as admitted by the open window alone where that was its only ground; whether anything stood to
/// take it. And everything the agent keeps of a room, forgotten as the room's registration is removed.
/// The first launches a receiver has given: the rooms launched for, and the moment the last of them was given, in
/// epoch milliseconds.
#[derive(Debug, Default)]
pub struct Launches {
  pub rooms: std::collections::HashSet<i64>,
  pub last: i64,
}

pub trait Runner: Send + Sync {
  fn hand<'a>(
    &'a self,
    agent: &'a str,
    files: &'a [Inbound],
    message: &'a Inbound,
    room: Room,
    opens_window: bool,
    window_only: bool,
  ) -> BoxFuture<'a, bool>;

  fn forget(&self, chat_id: i64) -> BoxFuture<'_, ()>;

  /// A lane's conversations by its key, none where no conversations stand.
  fn lane(&self, _key: &str) -> Option<crate::chat::conversation::Conversations> {
    None
  }

  /// Words another lane of the agent's let go, queued on the lane its rounds in the room go on.
  fn hand_to<'a>(
    &'a self,
    _agent: &'a str,
    _chat_id: i64,
    _words: Vec<(Inbound, Room)>,
  ) -> BoxFuture<'a, ()> {
    Box::pin(async {})
  }

  /// Whether nothing of the room's is being answered or waits to be, by any agent: no round and no words on their
  /// way to one. A room nothing converses in is at rest.
  fn at_rest(&self, _chat_id: i64) -> bool {
    true
  }

  /// The situation notes the agent owes written by its session, each in one light round that judges no
  /// replacement (docs/instruction.md, 「The situation note」): asked before that session is asked for its handoff.
  /// Nothing is written where no conversations stand.
  fn owed_notes<'a>(&'a self, _agent: &'a str, _session: &'a str) -> BoxFuture<'a, ()> {
    Box::pin(async {})
  }

  /// Whether a round of the agent's is working in the room now, which is the one place a send of the agent's is
  /// carried rather than handed to the room's supervisor (docs/messages.md, 「Words handed to the room's
  /// supervisor」); none works where no conversations stand.
  fn in_round(&self, _agent: &str, _chat_id: i64) -> bool {
    false
  }

  /// Whether a round a call of the agent's was made in works in the room now: the round of the session the call
  /// names, and any round of the agent's where it names none.
  fn asking_round(&self, agent: &str, _session: Option<&str>, chat_id: i64) -> bool {
    self.in_round(agent, chat_id)
  }

  /// The conversations whose round of the agent's works in the room now, found for the `brief` tool's own reading
  /// of its last line; none where no such conversations stand.
  fn round_conversations(
    &self,
    _agent: &str,
    _session: Option<&str>,
    _chat_id: i64,
  ) -> Option<crate::chat::conversation::Conversations> {
    None
  }

  /// The rounds of the agent's that are being carried now, one to a lane, and whose words each answers. The route
  /// naming the account an agent's verbs act as reads them to say whether the round is one person's own
  /// (docs/api.md, 「Supervisors」).
  fn answering(&self, _agent: &str) -> Vec<crate::chat::conversation::Answering> {
    Vec::new()
  }

  /// The people's messages held by the agent's round that answers in `room`; none where no such round is carried.
  fn heard(
    &self,
    _agent: &str,
    _session: Option<&str>,
    _room: i64,
  ) -> Vec<crate::chat::conversation::HeardMessage> {
    Vec::new()
  }

  /// Each round being carried in `room`, of the named agent's or of every agent's where none is named: whose words
  /// it answers and the people's messages it holds.
  fn carried_in(
    &self,
    _agent: Option<&str>,
    _room: i64,
  ) -> Vec<(crate::chat::conversation::Answering, Vec<crate::chat::conversation::HeardMessage>)> {
    Vec::new()
  }

  /// Whether a lane of a room's own program carries a round of the agent now: a program apart from the one in its
  /// head pane, which a tool may be called from at the same time.
  fn room_lane_answering(&self, _agent: &str) -> bool {
    false
  }

  /// Whether a quiet round of the agent's is working in the room now: no room's words opened it and it holds only
  /// agent-only rows, so no send of the agent's into the room is carried (docs/bmo-window.md, 「Quiet
  /// instruction」); none is where no conversations stand.
  fn in_quiet_round(&self, _agent: &str, _session: Option<&str>, _chat_id: i64) -> bool {
    false
  }

  /// The words people said in `chat_id` that the program of the agent's round working in `round_chat` has not
  /// read, oldest first, which a send of the round into the room is held for; none where it may go, and none where
  /// no conversations stand.
  fn unread_words<'a>(
    &'a self,
    _agent: &'a str,
    _session: Option<&'a str>,
    _round_chat: i64,
    _chat_id: i64,
  ) -> BoxFuture<'a, Vec<Inbound>> {
    Box::pin(async { Vec::new() })
  }

  /// The agent's own round puts words into a room it answers: the room's gates, the send on the road the round
  /// answers on, and everything that follows the room's answer going out (docs/messages.md, 「What an agent can
  /// send back」). `round_chat` is the room the asking round works in and `chat_id` the room the words go into; the
  /// message they went out as, or the one sentence saying why nothing went. No round works where no conversations
  /// stand.
  fn say<'a>(
    &'a self,
    _agent: &'a str,
    _session: Option<&'a str>,
    _round_chat: i64,
    _chat_id: i64,
    _said: crate::chat::conversation::Saying,
  ) -> BoxFuture<'a, Result<crate::chat::conversation::Sent, String>> {
    Box::pin(async { Err("no conversations stand to say anything".to_owned()) })
  }
}

/// The deployment's names, as the configuration gives them (docs/boundary-api.md, 「Configuration」).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deployment {
  /// The owner, whose commands the receiver takes.
  pub owner_id: i64,
  /// The configured agent's registration name, which the default answerer setting is seeded with.
  pub agent: String,
  /// The name the configured agent's own words are filed under.
  pub sender_name: String,
  /// The words a room calls the configured agent by, left off the front of an owner's command.
  pub addresses: Vec<String>,
  /// The infrastructure room, where the configuration names one.
  pub infra_room: Option<i64>,
  /// The language the rooms are spoken in, which a fixed line is rendered in.
  pub language: String,
}

/// The units a receiver reaches: the chat services through their roads, the gate, the web unit, the agency whose
/// sessions carry a woken round, bmo-job whose questions the owner answers in his chat, the cache keeper the
/// default answerer's one session prefix is kept warm through, and the units declared holders of a room's rows.
#[derive(Clone)]
pub struct Units {
  pub roads: Roads,
  pub agency: Arc<dyn Agency>,
  pub gate: Arc<dyn Gate>,
  pub job: Arc<dyn Job>,
  pub web: Arc<dyn Web>,
  /// Whoever fills `receiver/touch`, told of the chat's cache so it is kept warm.
  pub touch: Arc<dyn Filled<dyn Touch>>,
  /// Whoever fills `receiver/speech`: with nobody, no briefing is spoken.
  pub speech: Arc<dyn Filled<dyn SpeechEngine>>,
  /// The listening tool, where the tool host stands: a deployment without it hears no voice note.
  pub hearing: Option<Arc<dyn Hearing>>,
  /// The brain, where the deployment names it: a deployment without it
  /// reports no fold.
  pub brain: Option<Arc<dyn BrainUnit>>,
  /// The units declared holders of rows naming a room, each asked at the address its declaration names.
  pub holders: Arc<dyn Holders>,
  /// The units told of a room given another number, each holding rows that name it.
  pub followers: Arc<dyn Followers>,
  /// What the units told of none hold of a room.
  pub elsewhere: Arc<dyn Elsewhere>,
}

impl Units {
  /// The engine filling `receiver/speech` now.
  pub async fn speech_engine(&self) -> Option<Arc<dyn SpeechEngine>> {
    self.speech.filler().await.map(|filler| filler.port)
  }
}

/// The receiver: the database it keeps messages in, the deployment it answers for, the data root it keeps files
/// under, the units it reaches and the agency's list of agents kept for a moment, where its news is heard, whom a
/// message wakes, the instruction pass its acknowledgements are handed over by, and the conversations a woken
/// round goes into.
#[derive(Clone)]
pub struct Receiver {
  db: DatabaseConnection,
  data_root: DataRoot,
  deployment: Arc<Deployment>,
  default_answerer: default_answerer::DefaultAnswerer,
  units: Units,
  leaders: Arc<wake::agents::Leaders>,
  listings: Arc<crate::listings::Listings>,
  admin_senders: Arc<crate::relations::AdminSenders>,
  // How permissions are judged, read once as the service starts (`crate::platform_mode`).
  platform_mode: crate::platform_mode::PlatformMode,
  speech: Speech,
  news: Arc<dyn News>,
  wake: Arc<dyn Wake>,
  pass: Arc<OnceLock<Arc<dyn Pass>>>,
  runner: Arc<OnceLock<Arc<dyn Runner>>>,
  talking: Arc<Standing>,
  typing: Arc<OnceLock<Arc<dyn Typing>>>,
  touching: Arc<OnceLock<Arc<dyn Touching>>>,
  place: Arc<OnceLock<Arc<str>>>,
  // This server's part among the servers of a federated room, where it has an address for them.
  federation: Option<Arc<crate::federation::Federation>>,
  // The rooms this receiver has launched for and the moment the last first launch was given, by which a room's
  // first launch is spaced from another room's (docs/bmo-window.md, 「Quiet instruction」).
  launches: Arc<tokio::sync::Mutex<Launches>>,
  // What wakes the rest's telling, and its lines on their way to a room.
  rest_telling: Arc<wake::rest::RestTelling>,
  // The agents whose one session is being replaced now, each with the rooms told so during this replacement
  // (docs/unified-bmo.md, 「Replacing the session」).
  replacing: Arc<std::sync::Mutex<std::collections::HashMap<String, std::collections::HashSet<i64>>>>,
  // How many replacements and handoffs of each agent's session have ended since the service stood, by which a
  // round tells that its session was replaced while it went.
  handovers: Arc<std::sync::Mutex<std::collections::HashMap<String, u64>>>,
  // The output languages last read of each agent, held to while the agency answers nothing.
  output_languages: Arc<std::sync::Mutex<std::collections::HashMap<String, OutputLanguages>>>,
  // How many rounds of each agent wait on the agency now, their send gone out and not ended or refused and waited
  // out: a handoff the agency asks from such a send never waits for that round (docs/unified-bmo.md,
  // 「Replacing the session」).
  at_agency: Arc<tokio::sync::watch::Sender<std::collections::HashMap<String, usize>>>,
  // The agents whose handoff send waits on the agency now, counted as `at_agency` is.
  handing_at_agency: Arc<tokio::sync::watch::Sender<std::collections::HashMap<String, usize>>>,
  // The console messages' sends under way, which a stopping service waits for.
  sends: resends::InFlight,
  // Whether the service was told to stop: a request that waits without a bound ends on it.
  stop: Arc<tokio::sync::watch::Sender<bool>>,
  // Whether the agent's session writes the situation notes it owes, at a handoff and a keepalive touch, and a
  // round keeps the room's note on the messages it judges: on for the service, off where a test stands the receiver
  // without those rounds.
  situation_updates: bool,
  // Whether a round runs its instruction stages: on for the service, off where a test stands the receiver with the
  // message sent unchecked.
  // How long a round waits between two tries to re-attach to a cut round while the agency answers nothing.
  re_attach_pace: Duration,
  // How long one call to the agency made while a send is followed is waited on.
  answer_within: Duration,
  speech_within: Duration,
  // How often a carried send's run is read by the stall watch, and how long it may read as over.
  stall_watch: (Duration, Duration),
  // How long a round waits between two tries to put its message into its room.
  send_again_pace: Duration,
  say_rest_within: Duration,
  // How long a line handed over waits for the number of a send on its way, and between two looks.
  echo_wait: Duration,
  echo_pause: Duration,
  // How long the receiver waits before asking the voice engine again to stop its briefings, once a stop failed.
  voice_stop_pace: Duration,
  // How long a lane waits, after a counted failure leaves a room's words waiting with no row to open their next
  // round, before it opens that round itself (docs/messages.md, 「Read marker」).
  reopen_wait: Duration,
  // Who is writing in a room now and who is reachable now, held in memory alone (docs/receiver.md, 「Typing and
  // presence」).
  present: crate::presence::Present,
  // The sends under way by lane, told to the rooms their supervisors answer (docs/receiver.md, 「The event
  // stream」), and the clocks that telling goes by.
  loops: Arc<crate::chat::loops::Loops>,
  loop_pace: LoopPace,
  moves: Arc<crate::room_moves::Moves>,
  live_talks: crate::chat::live::Talks,
  // The talks answered apart, and how long one is held for a reconnect and may hear nothing.
  talk_lanes: crate::chat::talk_lane::Lanes,
  talk_pace: (Duration, Duration),
  note_wait: Duration,
  live_voices: crate::chat::voices::Voices,
}

// The infrastructure room the configuration names: the board for the machines, which hears none of the agent's own
// news.
fn infra_refusal<'a>(facing: &'a Facing<'a>) -> Says<'a, RoomRemovalRefusal> {
  Box::pin(async move {
    Ok(
      (facing.receiver.deployment().infra_room == Some(facing.room))
        .then_some(RoomRemovalRefusal::Infrastructure),
    )
  })
}

crate::room_holding!(RoomHolding::Refuses {
  what: "the board for the machines",
  refuses: infra_refusal,
});

// A supervisor's default one-to-one room, which goes with the supervisor: the room the agency's registration of
// that supervisor stood on the record road, while the supervisor is listed.
fn own_room_refusal<'a>(facing: &'a Facing<'a>) -> Says<'a, RoomRemovalRefusal> {
  Box::pin(async move {
    Ok(
      crate::private_rooms::default_room_of(facing.receiver, facing.room)
        .await?
        .map(|_| RoomRemovalRefusal::OwnRoom),
    )
  })
}

crate::room_holding!(RoomHolding::Refuses {
  what: "a supervisor's default one-to-one room",
  refuses: own_room_refusal,
});

// A room a unit holds, which that unit alone removes.
fn held_room_refusal<'a>(facing: &'a Facing<'a>) -> Says<'a, RoomRemovalRefusal> {
  Box::pin(async move {
    Ok(
      crate::roads::held::holder(facing.receiver.db(), facing.room)
        .await?
        .map(|_| RoomRemovalRefusal::HeldRoom),
    )
  })
}

crate::room_holding!(RoomHolding::Refuses {
  what: "a room a unit holds",
  refuses: held_room_refusal,
});

/// The clocks of the loops told to the rooms: the least gap between two tellings of a loop that moves, how often a
/// typed line is looked for, and how long its first sight is waited for.
#[derive(Clone, Copy, Debug)]
pub struct LoopPace {
  pub told_gap: Duration,
  /// How often a handoff's send is looked at for what its run does.
  pub look: Duration,
  pub typed_poll: Duration,
  pub typed_wait: Duration,
}

impl Default for LoopPace {
  fn default() -> Self {
    let loops = &receiver_policy::chat_round::CHAT_ROUND.loops;

    Self {
      told_gap: Duration::from_millis(loops.told_gap_ms),
      look: Duration::from_millis(receiver_policy::chat_round::CHAT_ROUND.pushing.look_ms),
      typed_poll: Duration::from_millis(loops.typed_poll_ms.max(1)),
      typed_wait: Duration::from_millis(loops.typed_wait_ms),
    }
  }
}

/// The mark of a round waiting on the agency, taken away as it is dropped.
pub struct AtAgency {
  waiting: Arc<tokio::sync::watch::Sender<std::collections::HashMap<String, usize>>>,
  agent: String,
}

impl Drop for AtAgency {
  fn drop(&mut self) {
    self.waiting.send_modify(|waiting| {
      if let Some(rounds) = waiting.get_mut(&self.agent) {
        *rounds = rounds.saturating_sub(1);
      }
    });
  }
}

impl Receiver {
  /// A receiver on its database and data root, for its deployment, reaching its units; its news heard nowhere,
  /// its messages waking nobody and no conversations standing to take a round until a hearer, a wake and a
  /// runner are given.
  pub fn new(db: DatabaseConnection, data_root: DataRoot, deployment: Deployment, units: Units) -> Self {
    let deployment = Arc::new(deployment);
    let default_answerer = default_answerer::DefaultAnswerer::configured(&deployment.agent);
    let news: Arc<dyn News> = Arc::new(Unheard);

    units.roads.with_store(db.clone());

    units.roads.with_owner(deployment.owner_id);
    units.roads.with_messengers(Arc::new(chain::Messengers::new(units.web.clone())));

    let leaders = Self::leaders(&db, &units, Duration::from_secs(KEPT.agents_seconds));
    let listings = Arc::new(crate::listings::Listings::new(db.clone()));

    let sends = resends::InFlight::default();

    Self {
      speech: Speech::new(
        db.clone(),
        deployment.clone(),
        default_answerer.clone(),
        units.clone(),
        news.clone(),
        data_root.clone(),
        sends.clone(),
      ),
      db,
      data_root,
      deployment,
      default_answerer,
      units,
      leaders,
      listings,
      admin_senders: Arc::default(),
      platform_mode: crate::platform_mode::PlatformMode::default(),
      news,
      wake: Arc::new(Nobody),
      pass: Arc::default(),
      runner: Arc::default(),
      talking: Arc::default(),
      typing: Arc::default(),
      touching: Arc::default(),
      place: Arc::default(),
      federation: None,
      launches: Arc::default(),
      rest_telling: Arc::default(),
      replacing: Arc::default(),
      handovers: Arc::default(),
      output_languages: Arc::default(),
      at_agency: Arc::new(tokio::sync::watch::channel(Default::default()).0),
      handing_at_agency: Arc::new(tokio::sync::watch::channel(Default::default()).0),
      sends,
      stop: Arc::new(tokio::sync::watch::channel(false).0),
      situation_updates: true,
      re_attach_pace: Duration::from_millis(receiver_policy::chat_round::CHAT_ROUND.attach.pace_ms.max(1)),
      answer_within: Duration::from_millis(receiver_policy::chat_round::CHAT_ROUND.attach.answer_ms),
      speech_within: Duration::from_millis(
        receiver_policy::voice_briefing::VOICE_BRIEFING.speech_within_ms,
      ),
      stall_watch: (
        Duration::from_secs(
          receiver_policy::chat_round::CHAT_ROUND.conversation.stalled_look_seconds.max(1),
        ),
        Duration::from_secs(
          receiver_policy::chat_round::CHAT_ROUND.conversation.stalled_seconds.max(0) as u64
        ),
      ),
      send_again_pace: Duration::from_millis(receiver_policy::chat_round::CHAT_ROUND.send.gap_ms.max(1)),
      say_rest_within: Duration::from_secs(receiver_policy::rest::REST.say_within_seconds),
      echo_wait: Duration::from_millis(receiver_policy::roads::ROADS.echo.wait_ms),
      echo_pause: Duration::from_millis(receiver_policy::roads::ROADS.echo.pause_ms.max(1)),
      voice_stop_pace: Duration::from_millis(
        receiver_policy::voice_briefing::VOICE_BRIEFING.stop_again_ms.max(1),
      ),
      reopen_wait: Duration::from_millis(
        receiver_policy::chat_round::CHAT_ROUND.instructions.repeat_minutes.max(0) as u64 * 60_000,
      ),
      present: crate::presence::Present::new(
        Duration::from_secs(KEPT.link_seconds),
        Duration::from_secs(receiver_policy::presence::PRESENCE.provider_look_seconds),
      ),
      loops: Arc::default(),
      loop_pace: LoopPace::default(),
      moves: Arc::default(),
      live_talks: Default::default(),
      talk_lanes: Default::default(),
      note_wait: Duration::from_millis(receiver_policy::chat_round::CHAT_ROUND.situation.renew_wait_ms),
      talk_pace: (
        Duration::from_millis(receiver_policy::chat_round::CHAT_ROUND.live_lane.grace_ms),
        Duration::from_millis(receiver_policy::chat_round::CHAT_ROUND.live_lane.idle_ms),
      ),
      live_voices: Default::default(),
    }
  }

  /// The rooms this receiver has launched for and the moment the last first launch was given.
  pub fn launches(&self) -> &tokio::sync::Mutex<Launches> {
    &self.launches
  }

  /// What wakes the telling of the rest's lines in the rooms.
  pub fn rest_telling(&self) -> &wake::rest::RestTelling {
    &self.rest_telling
  }

  /// The agent's one session marked as being replaced now: a room whose words arrive meanwhile is told once.
  pub fn replacing_begins(&self, agent: &str) {
    self
      .replacing
      .lock()
      .unwrap_or_else(std::sync::PoisonError::into_inner)
      .insert(agent.to_owned(), Default::default());
  }

  /// The replacement over: the mark and the rooms told go, and the agent's count of handovers moves.
  pub fn replacing_ends(&self, agent: &str) {
    self.replacing.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(agent);
    *self
      .handovers
      .lock()
      .unwrap_or_else(std::sync::PoisonError::into_inner)
      .entry(agent.to_owned())
      .or_default() += 1;
  }

  /// The service told to stop: every request waiting on `stopped` ends.
  pub fn stop_told(&self) {
    self.stop.send_replace(true);
  }

  /// Whether the service was told to stop.
  pub fn stopping(&self) -> bool {
    *self.stop.borrow()
  }

  /// The console messages' sends under way.
  pub fn sends(&self) -> &resends::InFlight {
    &self.sends
  }

  /// Ends once the service is told to stop; never where it is not.
  pub async fn stopped(&self) {
    let mut told = self.stop.subscribe();

    if told.wait_for(|told| *told).await.is_err() {
      std::future::pending::<()>().await;
    }
  }

  /// The agent's output languages as last read.
  pub fn kept_output_languages(&self, agent: &str) -> Option<OutputLanguages> {
    let kept = self.output_languages.lock().unwrap_or_else(std::sync::PoisonError::into_inner);

    kept.get(agent).copied()
  }

  /// The agent's output languages kept as just read.
  pub fn keep_output_languages(&self, agent: &str, languages: OutputLanguages) {
    let mut kept = self.output_languages.lock().unwrap_or_else(std::sync::PoisonError::into_inner);

    kept.insert(agent.to_owned(), languages);
  }

  /// The holder of the agent's round marked as waiting on the agency, until the mark is dropped.
  pub fn waits_on_agency(&self, agent: &str) -> AtAgency {
    self.at_agency.send_modify(|waiting| *waiting.entry(agent.to_owned()).or_default() += 1);

    AtAgency {
      waiting: self.at_agency.clone(),
      agent: agent.to_owned(),
    }
  }

  /// How many holders of the agent's round wait on the agency now.
  pub fn at_agency_count(&self, agent: &str) -> usize {
    self.at_agency.borrow().get(agent).copied().unwrap_or_default()
  }

  /// The agent's handoff send marked as waiting on the agency, until the mark is dropped.
  pub fn handoff_waits_on_agency(&self, agent: &str) -> AtAgency {
    self
      .handing_at_agency
      .send_modify(|waiting| *waiting.entry(agent.to_owned()).or_default() += 1);

    AtAgency {
      waiting: self.handing_at_agency.clone(),
      agent: agent.to_owned(),
    }
  }

  /// Ends once the agent's handoff send waits on the agency; never where none comes to.
  pub async fn handoff_at_agency(&self, agent: &str) {
    Self::came(&self.handing_at_agency, agent).await;
  }

  /// Ends once a holder of the agent's round waits on the agency; never where none comes to.
  pub async fn round_at_agency(&self, agent: &str) {
    Self::came(&self.at_agency, agent).await;
  }

  // Ends once the count of `agent` in `marks` stands above none; never where it does not come to that.
  async fn came(marks: &tokio::sync::watch::Sender<std::collections::HashMap<String, usize>>, agent: &str) {
    let mut waiting = marks.subscribe();

    if waiting
      .wait_for(|waiting| waiting.get(agent).is_some_and(|rounds| *rounds > 0))
      .await
      .is_err()
    {
      std::future::pending::<()>().await;
    }
  }

  /// How many replacements and handoffs of the agent's session have ended since the service stood.
  pub fn handovers(&self, agent: &str) -> u64 {
    self
      .handovers
      .lock()
      .unwrap_or_else(std::sync::PoisonError::into_inner)
      .get(agent)
      .copied()
      .unwrap_or(0)
  }

  /// Whether the agent's session is being replaced now and this room has not yet been told; telling it is the
  /// caller's, and the room counts as told from here on.
  pub fn replacing_untold(&self, agent: &str, chat_id: i64) -> bool {
    let mut held = self.replacing.lock().unwrap_or_else(std::sync::PoisonError::into_inner);

    match held.get_mut(agent) {
      Some(told) => told.insert(chat_id),
      None => false,
    }
  }

  /// The same receiver, judging permissions in the platform mode given (`crate::platform_mode`) rather than as
  /// console mode.
  pub fn in_platform_mode(mut self, mode: crate::platform_mode::PlatformMode) -> Self {
    self.platform_mode = mode;
    self.admin_senders = Arc::new(crate::relations::AdminSenders::new(mode));
    self
  }

  /// The same receiver, reaching and answering other servers as `federation` sets out.
  pub fn in_federation(mut self, federation: crate::federation::Federation) -> Self {
    let federation = Arc::new(federation);
    self.units.roads.with_federation(Arc::new(crate::federation::outgoing::Outgoing {
      db: self.db.clone(),
      federation: federation.clone(),
    }));
    self.federation = Some(federation);
    self
  }

  pub fn federation(&self) -> Option<&Arc<crate::federation::Federation>> {
    self.federation.as_ref()
  }

  /// How the receiver judges permissions.
  pub fn platform_mode(&self) -> crate::platform_mode::PlatformMode {
    self.platform_mode
  }

  /// The same receiver, with the situation update on or off.
  pub fn with_situation_updates(mut self, on: bool) -> Self {
    self.situation_updates = on;
    self
  }

  /// Whether a round with words first updates the room's situation note.
  pub fn situation_updates(&self) -> bool {
    self.situation_updates
  }

  /// The same receiver, waiting `pace` between two tries to re-attach to a cut round rather than the policy's.
  pub fn re_attaching_every(mut self, pace: Duration) -> Self {
    self.re_attach_pace = pace.max(Duration::from_millis(1));
    self
  }

  /// How long a round waits between two tries to re-attach to a cut round while the agency answers nothing.
  pub fn re_attach_pace(&self) -> Duration {
    self.re_attach_pace
  }

  /// The same receiver, waiting `bound` for the agency to answer a call made while a send is followed rather than
  /// the policy's.
  pub fn answering_within(mut self, bound: Duration) -> Self {
    self.answer_within = bound;
    self
  }

  /// How long a call to the agency made while a send is followed is waited on.
  pub fn answer_within(&self) -> Duration {
    self.answer_within
  }

  /// The same receiver, reading a carried send's run every `look` and cutting a round whose run has read as over
  /// for `span`, rather than at the policy's.
  pub fn watching_stalls(mut self, look: Duration, span: Duration) -> Self {
    self.stall_watch = (look.max(Duration::from_millis(1)), span);
    self
  }

  /// How often a carried send's run is read by the stall watch, and how long it may read as over.
  pub fn stall_watch(&self) -> (Duration, Duration) {
    self.stall_watch
  }

  /// The same receiver, waiting `pace` between two tries to put a round's message into its room rather than the
  /// policy's.
  pub fn sending_again_every(mut self, pace: Duration) -> Self {
    self.send_again_pace = pace.max(Duration::from_millis(1));
    self
  }

  /// The same receiver, its telling of a rest waiting `span` for one line's send rather than the policy's.
  pub fn saying_rest_within(mut self, span: Duration) -> Self {
    self.say_rest_within = span;
    self
  }

  /// How long the telling of a rest waits for one line's send; the send itself goes on past it.
  pub fn say_rest_within(&self) -> Duration {
    self.say_rest_within
  }

  /// How long a round waits between two tries to put its message into its room.
  pub fn send_again_pace(&self) -> Duration {
    self.send_again_pace
  }

  /// The same receiver, waiting `wait` for the number of a send on its way rather than the policy's.
  pub fn waiting_for_echoes(mut self, wait: Duration) -> Self {
    self.echo_wait = wait;
    self
  }

  /// How long a line handed over waits for the number of a send on its way.
  pub fn echo_wait(&self) -> Duration {
    self.echo_wait
  }

  /// The wait between two looks for that number.
  pub fn echo_pause(&self) -> Duration {
    self.echo_pause
  }

  /// The same receiver, waiting `pace` before a lane opens itself the next round of a room whose waiting words
  /// no row would open, rather than the policy's repeat window.
  pub fn reopening_after(mut self, pace: Duration) -> Self {
    self.reopen_wait = pace;
    self
  }

  /// The same receiver, waiting `bound` on a speech before its words go out written rather than the policy's.
  pub fn speaking_within(mut self, bound: Duration) -> Self {
    self.speech_within = bound;
    self
  }

  pub fn speech_within(&self) -> Duration {
    self.speech_within
  }

  /// The same receiver, holding a talk its web let go for `grace` and one that hears nothing for `idle` rather than
  /// the policy's.
  pub fn keeping_talks_for(mut self, grace: Duration, idle: Duration) -> Self {
    self.talk_pace = (grace, idle);
    self
  }

  /// The same receiver, renewing a room's note for live talks `wait` after a round rather than the policy's.
  pub fn renewing_notes_after(mut self, wait: Duration) -> Self {
    self.note_wait = wait;
    self
  }

  /// How long after a round a room's note for live talks is renewed, so rounds close together share one note.
  pub fn note_wait(&self) -> Duration {
    self.note_wait
  }

  /// How long a live talk answered apart is held for a reconnect, and how long it may hear nothing.
  pub fn talk_pace(&self) -> (Duration, Duration) {
    self.talk_pace
  }

  /// The live talks answered apart.
  pub fn talk_lanes(&self) -> &crate::chat::talk_lane::Lanes {
    &self.talk_lanes
  }

  /// How long a lane waits, after a counted failure leaves a room's words waiting with no row to open their next
  /// round, before it opens that round itself.
  pub fn reopen_wait(&self) -> Duration {
    self.reopen_wait
  }

  /// The same receiver, waiting `pace` before asking the voice engine again to stop its briefings rather than the
  /// policy's.
  pub fn stopping_voice_every(mut self, pace: Duration) -> Self {
    self.voice_stop_pace = pace.max(Duration::from_millis(1));
    self
  }

  /// How long the receiver waits before asking the voice engine again to stop its briefings, once a stop failed.
  pub fn voice_stop_pace(&self) -> Duration {
    self.voice_stop_pace
  }

  /// The same receiver, asking a chat service whose typing marks or presence stand whether it is ready every
  /// `look` rather than on the policy's, and keeping a person's link to an account for `link_span`; what stands of
  /// the present is let go.
  pub fn looking_at_providers_every(mut self, look: Duration, link_span: Duration) -> Self {
    self.present = crate::presence::Present::new(link_span, look);
    self
  }

  /// The same receiver, telling its loops and watching a typed line by `pace` rather than the policy's.
  pub fn pacing_loops(mut self, pace: LoopPace) -> Self {
    self.loop_pace = pace;
    self
  }

  pub fn loop_pace(&self) -> LoopPace {
    self.loop_pace
  }

  /// The sends under way by lane, as the rooms are told of them.
  pub fn loops(&self) -> &Arc<crate::chat::loops::Loops> {
    &self.loops
  }

  /// Who is writing in a room now and who is reachable now.
  pub fn present(&self) -> &crate::presence::Present {
    &self.present
  }

  /// The conversations that answer a line typed into the default answerer's program, and that take the keeper's touch
  /// of a quiet room's session; the first given stands, for every clone alike.
  pub fn hold_typing(self, typing: Arc<dyn Typing>) {
    let _ = self.typing.set(typing);
  }

  pub fn hold_touching(self, touching: Arc<dyn Touching>) {
    let _ = self.touching.set(touching);
  }

  /// The conversations that answer the typed-line hook, where any stand.
  pub fn typing(&self) -> Option<Arc<dyn Typing>> {
    self.typing.get().cloned()
  }

  /// The conversations that take the keeper's touch, where any stand.
  pub fn touching(&self) -> Option<Arc<dyn Touching>> {
    self.touching.get().cloned()
  }

  /// Where the receiver's talks stand: no talk begun, and nothing taking their rounds until a taker is held.
  pub fn talking(&self) -> &Standing {
    &self.talking
  }

  /// The conversations that take a talk's rounds from now on; the first given stands, for every clone alike.
  pub fn hold_talks(self, taker: Arc<dyn Talking>) -> Self {
    self.talking.hold(taker);
    self
  }

  /// What takes a talk's rounds, where any stand.
  pub fn talks(&self) -> Option<Arc<dyn Talking>> {
    self.talking.taker()
  }

  /// The receiver telling its news to this hearer, its own lines' too.
  pub fn with_news(mut self, news: Arc<dyn News>) -> Self {
    self.speech = Speech::new(
      self.db.clone(),
      self.deployment.clone(),
      self.default_answerer.clone(),
      self.units.clone(),
      news.clone(),
      self.data_root.clone(),
      self.sends.clone(),
    );
    self.news = news;
    self
  }

  /// The receiver handing what it kept to this wake.
  pub fn with_wake(mut self, wake: Arc<dyn Wake>) -> Self {
    self.wake = wake;
    self
  }

  /// The receiver kicking this pass as it queues a row; the first given stands, for every clone alike.
  pub fn hold_pass(&self, pass: Arc<dyn Pass>) {
    let _ = self.pass.set(pass);
  }

  /// The receiver handing a woken round to these conversations; the first given stands, for every clone alike.
  pub fn hold_runner(&self, runner: Arc<dyn Runner>) {
    let _ = self.runner.set(runner);
  }

  /// The conversations a woken round goes into, where any stand.
  pub fn runner(&self) -> Option<Arc<dyn Runner>> {
    self.runner.get().cloned()
  }

  /// The instruction pass the receiver's acknowledgements are queued for, where one stands.
  pub fn pass(&self) -> Option<Arc<dyn Pass>> {
    self.pass.get().cloned()
  }

  /// The database's place, as the configuration gives it: a room's record is read and taken through the any
  /// driver, which opens a database by place rather than through the pool.
  pub fn hold_place(&self, place: Arc<str>) {
    let _ = self.place.set(place);
  }

  pub fn place(&self) -> Option<Arc<str>> {
    self.place.get().cloned()
  }

  /// Where the rooms given another number stand.
  pub fn moves(&self) -> &Arc<crate::room_moves::Moves> {
    &self.moves
  }

  pub fn db(&self) -> &DatabaseConnection {
    &self.db
  }

  pub fn data_root(&self) -> &DataRoot {
    &self.data_root
  }

  pub fn deployment(&self) -> &Deployment {
    &self.deployment
  }

  /// The supervisor the default answerer setting names now: the one that answers every room naming none
  /// (docs/api.md, 「Supervisors」).
  pub fn default_answerer(&self) -> String {
    self.default_answerer.name()
  }

  /// The default answerer setting as the store holds it, read into the process.
  pub async fn load_default_answerer(&self) -> Result<(), Fault> {
    self.default_answerer.load(&self.db).await
  }

  /// The owner as a sender: his number on each road. A room is never read off it.
  pub fn owner_id(&self) -> i64 {
    self.deployment.owner_id
  }

  /// The senders whose words carry a platform administrator's standing, as last read (`crate::relations`).
  pub fn admin_senders(&self) -> &crate::relations::AdminSenders {
    &self.admin_senders
  }

  /// Whether the sender's words carry a platform administrator's standing, as last read.
  pub fn speaks_as_admin(&self, sender: Option<i64>) -> bool {
    sender.is_some_and(|sender| self.admin_senders.holds(sender))
  }

  /// The private rooms of every account the relation store names a platform administrator, each found afresh the
  /// way anyone's is ([`crate::accounts::private_room_found`]), in the order of the accounts' keys; none while the
  /// store names none (docs/receiver.md, 「Who may do what」). No room is marked an administrator's: what reaches
  /// them is read off the store each time.
  pub async fn administrators_private_rooms(&self) -> Vec<i64> {
    let mut accounts = match crate::relations::platform_admins(self).await {
      Ok(accounts) => accounts,
      Err(why) => {
        println!(
          "bmo-receiver: the platform administrators were not read, so their private rooms are not found: {why}"
        );
        return Vec::new();
      }
    };

    accounts.sort_unstable();
    accounts.dedup();

    let mut rooms = Vec::new();

    for account in accounts {
      match crate::accounts::private_room_found(self, account).await {
        Ok(Some(room)) if !rooms.contains(&room) => rooms.push(room),
        Ok(_) => {}
        Err(why) => println!("bmo-receiver: the private room of account {account} was not read: {why}"),
      }
    }

    rooms
  }

  /// The name the owner goes by in a room: the one the room's own service last showed him by there, never one
  /// his console rows carry; else his registered name, the user the account model links his number to; and his
  /// number where neither stands (docs/unified-bmo.md, 「The cases」).
  pub async fn owner_name(&self, chat_id: i64) -> String {
    let owner = self.owner_id();

    if let Some(shown) = rows::shown_name(&self.db, chat_id, owner, Road::Record.key()).await.ok().flatten()
    {
      return shown;
    }

    let registered = self.units.web.user_of_sender(owner).await.ok().flatten();

    registered.filter(|name| !name.trim().is_empty()).unwrap_or_else(|| owner.to_string())
  }

  pub fn roads(&self) -> &Roads {
    &self.units.roads
  }

  /// The same receiver, its own reading and its speech's alike over roads to which a chat service that did not
  /// answer is an error rather than a no (`Roads::strictly`): for a caller that ends something on the answer.
  pub fn strictly(&self) -> Self {
    let mut strict = self.clone();

    strict.units.roads = self.units.roads.strictly();
    strict.speech = self.speech.strictly();
    strict
  }

  pub fn units(&self) -> &Units {
    &self.units
  }

  /// The receiver keeping the agency's list of agents for `span` rather than the span the policy sets; a span of
  /// zero asks the agency on every read.
  pub fn keeping_agents_for(mut self, span: Duration) -> Self {
    self.leaders = Self::leaders(&self.db, &self.units, span);
    self
  }

  /// The receiver keeping what each chat service lists for `spans` rather than the spans the policy sets.
  pub fn keeping_listings_for(mut self, spans: crate::listings::Spans) -> Self {
    self.listings = Arc::new(crate::listings::Listings::keeping_for(self.db.clone(), spans));
    self
  }

  /// What each chat service lists, kept in the store and read beside the call that needs it (docs/receiver.md,
  /// 「A listing is read beside the call」).
  pub fn listings(&self) -> &crate::listings::Listings {
    &self.listings
  }

  // The agency's list of agents kept for `span`, which the roads read a room's leaders from as well, so the account
  // each send goes out in is read over the same list.
  fn leaders(db: &DatabaseConnection, units: &Units, span: Duration) -> Arc<wake::agents::Leaders> {
    let leaders = Arc::new(wake::agents::Leaders::new(db.clone(), units.agency.clone(), span));

    units.roads.with_accounts(leaders.clone());
    units.roads.with_privacy(leaders.clone());
    leaders
  }

  /// Every agent the agency registers, awake or not, as the agency last answered within the span, and asked of it
  /// where it has not (docs/receiver.md, 「What is kept for a moment」).
  pub async fn agents(&self) -> Answer<Agents> {
    self.leaders.agents().await
  }

  /// The kept list of agents let go, so the next read asks the agency: a registration the receiver changed itself.
  pub fn forget_agents(&self) {
    self.leaders.forget();
  }

  /// The lines the receiver says itself in a room.
  pub fn speech(&self) -> &Speech {
    &self.speech
  }

  /// What the voices of the latest live talks said to their agents.
  pub fn live_voices(&self) -> &crate::chat::voices::Voices {
    &self.live_voices
  }

  /// The live talks held open.
  pub fn live_talks(&self) -> &crate::chat::live::Talks {
    &self.live_talks
  }

  /// Where the receiver's news is heard.
  pub fn news(&self) -> &dyn News {
    self.news.as_ref()
  }

  /// Where the receiver's news is heard, for what tells it later.
  pub fn news_shared(&self) -> Arc<dyn News> {
    self.news.clone()
  }

  // Where a message is written down and the room's screen told of it, which every road's message passes through
  // alike. `own` is the one decision's verdict on the line (`ownership::is_agents_own`), which the caller has
  // already read for the wake; `handed` is whether files came with it that the caller has yet to file.
  async fn keep(
    &self,
    inbound: &Inbound,
    context: &Context,
    own: bool,
    handed: bool,
  ) -> Result<(), NotReceived> {
    if let Some(title) = &context.room_title {
      rows::retitle(&self.db, inbound.chat_id, title).await?;
    }

    if own {
      // A line the decision judges the agent's is kept as its send would be kept, whatever name the platform
      // shows its number by (docs/messages.md, 「The archive」).
      let (agent, text) = self.agents_line(inbound, context).await?;
      let line = Inbound {
        sender_name: self.speech.name_of(&agent).await,
        text,
        ..inbound.clone()
      };

      rows::save_message(&self.db, &line, Some(&agent), inbound.mode.as_deref()).await?;

      if let Some(number) = inbound.sender_id {
        let people = agent_pictures::People::of(self);

        agent_pictures::worn_by(
          &self.db,
          self.news.as_ref(),
          &people,
          &agent,
          Some(line.chat_id),
          &[number],
        )
        .await;
      }
    } else {
      rows::save_message(&self.db, inbound, None, None).await?;

      // A sticker comes unmarked as a file, its picture still being gathered.
      if context.carries_file || context.gathering {
        let typed = context.spoken_text.as_deref().unwrap_or_default();

        rows::save_caption(&self.db, inbound.chat_id, inbound.message_id, typed).await?;
      }

      // Until its file is filed, a screen reading the row is told one is on its way.
      if context.gathering || handed {
        rows::set_file_state(&self.db, inbound.chat_id, inbound.message_id, Some("gathering")).await?;
      }
    }

    if let Some(line) = &context.line {
      crate::roads::record::mark_fixed_line(&self.db, inbound.chat_id, inbound.message_id, line).await?;
    }

    if let Some(place) = &context.place {
      crate::roads::record::keep_place(&self.db, inbound.chat_id, inbound.message_id, place).await?;
    }

    self.told_kept(inbound);

    Ok(())
  }

  // Which agent a line the decision has judged the agent's belongs to, and its words as the record keeps them:
  // the agent whose name tag its typed words begin with, the tag taken off them and off the message's words, else
  // the agent the record already keeps on that line, else the agent this road files its words under its number,
  // else the default answerer, the words as they stand (docs/messages.md, 「The archive」).
  async fn agents_line(
    &self,
    inbound: &Inbound,
    context: &Context,
  ) -> Result<(String, String), NotReceived> {
    let tags = wake::agents::name_tags(self).await;
    let typed = context.spoken_text.as_deref().unwrap_or(&inbound.text);

    if let Some((agent, tag)) = wake::agents::tag_beginning(&tags, typed) {
      return Ok((agent.clone(), wake::agents::words_untagged(tag, typed, &inbound.text)));
    }

    if let Some(kept) = rows::kept_agent(&self.db, inbound.chat_id, inbound.message_id).await? {
      return Ok((kept, inbound.text.clone()));
    }

    // A room with several answerers files each under the number its own account has there, and only the voice the
    // road itself speaks in stands under the room's identity: the number says which of them a line without a tag
    // is whose.
    let named = match inbound.sender_id {
      Some(sender) => ownership::agent_of_number(self, &inbound.via, sender).await?,
      None => None,
    };

    Ok((named.unwrap_or_else(|| self.default_answerer()), inbound.text.clone()))
  }

  /// The room's screen told of a message kept or written again.
  pub fn told_kept(&self, inbound: &Inbound) {
    self.news.message(inbound.chat_id, inbound.message_id);
  }

  // Whether the room's messages are kept: every room whose number the database holds whole, listened to or not
  // (docs/wake.md, 「Who reaches the session」).
  fn keeps(chat_id: i64) -> bool {
    rows::is_numbered_whole(chat_id)
  }

  /// Whether the receiver listens to a room: one the console's room list holds (docs/wake.md, 「Who reaches the
  /// session」).
  pub async fn listens(&self, chat_id: i64) -> Result<bool, Fault> {
    listening::listens(&self.db, chat_id).await
  }

  /// Whether what a chat service hands over for a room is not kept (docs/receiver.md, 「Keeping a room never
  /// added」): a room nothing of the record holds and no supervisor's own one-to-one,
  /// on a service road, whose keeping choice says not to keep it: the room's own, else the choice of the person
  /// whose account `reader` read it through, else the service's. The record's own road keeps everything.
  pub async fn unkept(&self, chat_id: i64, via: &str, reader: Option<i64>) -> Result<bool, Fault> {
    let crate::roads::Road::Service(service) = crate::roads::Road::of(via) else {
      return Ok(false);
    };

    if listening::Standing::of(&self.db, chat_id).await?.held()
      || crate::roads::keeping::keeps(&self.db, &service, reader, chat_id).await?
    {
      return Ok(false);
    }

    Ok(!wake::own_one_to_one(self, chat_id).await?)
  }

  /// Whether words handed over are one of the owner's commands, which a room whose messages are not kept still
  /// takes (docs/receiver.md, 「Keeping a room never added」).
  pub fn owner_command(&self, inbound: &Inbound, carries_file: bool) -> bool {
    self.speaks_as_admin(inbound.sender_id)
      && !carries_file
      && parse_owner_command(&inbound.text, &self.deployment.addresses).is_some()
  }

  /// Words that arrived in a room: kept, and the agents they call for woken.
  pub async fn message(&self, inbound: &Inbound, context: &Context, room: Room) -> Result<(), NotReceived> {
    if self.message_kept(inbound, context, room).await? {
      return self.message_woken(inbound, room).await;
    }

    Ok(())
  }

  /// Words that arrived in a room, kept as `message` keeps them, with the owner's setting command among them
  /// settled: whether the agents they call for are still to be woken, which is false where the room does not keep
  /// them, where they are the agent's own or already read, and where they were a setting command.
  pub async fn message_kept(
    &self,
    inbound: &Inbound,
    context: &Context,
    room: Room,
  ) -> Result<bool, NotReceived> {
    let chat_id = inbound.chat_id;
    let said = context.spoken_text.as_deref().unwrap_or(&inbound.text);

    // Whose words carry the platform administrators' standing is read afresh as each room's words arrive.
    self.admin_senders.read(self).await;

    let is_owner = self.speaks_as_admin(inbound.sender_id);
    // A command is words the owner typed and nothing else; a caption under a file the owner sent is not one.
    let command = if is_owner && !context.carries_file {
      parse_owner_command(said, &self.deployment.addresses)
    } else {
      None
    };

    if command.is_some_and(|command| command.kind == CommandKind::Allow) {
      rows::allow_chat(&self.db, chat_id).await?;
      self.acknowledge(chat_id, SettingFact::ChatAllowed).await?;

      return Ok(false);
    }

    if !Self::keeps(chat_id) {
      println!(
        "bmo-receiver: a message from the room {chat_id}, whose number the record cannot hold whole, was not kept"
      );

      return Ok(false);
    }

    if command.is_some_and(|command| command.kind == CommandKind::Deny) {
      rows::deny_chat(&self.db, chat_id).await?;
      // Said as fixed: the room is being shut, and its session is not woken to say so.
      self.speech.denied(chat_id).await?;

      return Ok(false);
    }

    let own = ownership::is_agents_own(self, inbound, context, room).await?;
    self.keep(inbound, context, own, false).await?;
    crate::presence::taken::spoke(self, inbound, own).await;

    // The agent's own words go no further, whichever road handed them over: a road that let one through to the
    // wake would have the agent woken by itself (docs/wake.md, 「Who reaches the session」).
    if own || rows::is_read(&self.db, chat_id, inbound.message_id).await? {
      return Ok(false);
    }

    if is_owner && let Some(command) = command {
      // A setting is acknowledged by the room's own session, which a room not listened to never starts.
      if self.listens(chat_id).await? {
        self.command(inbound, context, room, command).await?;
      }

      return Ok(false);
    }

    Ok(true)
  }

  /// The agents words `message_kept` kept call for, woken.
  pub async fn message_woken(&self, inbound: &Inbound, room: Room) -> Result<(), NotReceived> {
    let is_owner = self.speaks_as_admin(inbound.sender_id);

    self.wake.words(self, inbound, room, is_owner, How::Words).await
  }

  // One of the owner's setting commands, answered by the room's own session once the setting has changed.
  // Allowing and shutting a room are settled before the room's words are kept.
  async fn command(
    &self,
    inbound: &Inbound,
    context: &Context,
    room: Room,
    command: OwnerCommand,
  ) -> Result<(), NotReceived> {
    let chat_id = inbound.chat_id;
    let db = &self.db;
    let fact = match command.kind {
      CommandKind::Allow | CommandKind::Deny => return Ok(()),
      // Looking at pictures is switched on for one room at a time, because what it costs falls on the room that
      // has the pictures.
      CommandKind::PhotosOn | CommandKind::PhotosOff => {
        let on = command.kind == CommandKind::PhotosOn;

        rows::set_photo_look(db, chat_id, on).await?;
        SettingFact::PhotosSwitched { on }
      }
      CommandKind::NoticeRestartOn | CommandKind::NoticeRestartOff => {
        let on = command.kind == CommandKind::NoticeRestartOn;

        rows::set_notice(db, chat_id, "restart", on).await?;
        SettingFact::RestartNoticeSwitched { on }
      }
      CommandKind::NoticeRestOn | CommandKind::NoticeRestOff => {
        let on = command.kind == CommandKind::NoticeRestOn;

        rows::set_notice(db, chat_id, wake::rest::NOTICE, on).await?;
        SettingFact::RestNoticeSwitched { on }
      }
      CommandKind::Mute | CommandKind::Unmute => {
        let mute = command.kind == CommandKind::Mute;
        let target = context.reply_to_sender_id.or(command.explicit_target_id);

        match target {
          Some(target)
            if !mute || (!self.speaks_as_admin(Some(target)) && Some(target) != room.identity) =>
          {
            rows::set_muted(db, chat_id, target, mute).await?;
            SettingFact::MemberMuted { muted: mute }
          }
          _ => SettingFact::MuteTargetMissing,
        }
      }
    };

    self.acknowledge(chat_id, fact).await
  }

  // The setting's new state, told to the room's own session to say in its own voice.
  async fn acknowledge(&self, chat_id: i64, fact: SettingFact) -> Result<(), NotReceived> {
    notices::queue(&self.db, &self.default_answerer(), chat_id, &fact).await?;

    // The acknowledgement goes out at once rather than at the pass's next tick.
    if let Some(pass) = self.pass.get() {
      pass.kick();
    }

    Ok(())
  }

  /// A past message read back from a room, kept for every room whose number the record holds whole and waking
  /// nobody.
  pub async fn history(&self, inbound: &Inbound, context: &Context, room: Room) -> Result<(), NotReceived> {
    if !Self::keeps(inbound.chat_id) {
      return Ok(());
    }

    let own = ownership::is_agents_own(self, inbound, context, room).await?;

    self.keep(inbound, context, own, false).await
  }

  /// A message carrying a file, kept: the files it came with kept beside it and woken on, unless it is the
  /// agent's own; a file the chat service is still gathering is woken on once it is handed over.
  pub async fn attachment(
    &self,
    inbound: &Inbound,
    context: &Context,
    room: Room,
    handed: &[impl files::Handed],
  ) -> Result<(), NotReceived> {
    match self.attachment_kept(inbound, context, room, handed).await? {
      Some(kept) => self.attachment_woken(&kept, context, room).await,
      None => Ok(()),
    }
  }

  /// A message carrying a file, kept with the files it came with and their hearing, as `attachment` keeps it:
  /// the row to wake on, or none where nobody is to be woken, the message being the agent's own, one the room
  /// does not keep, or one whose file the chat service is still gathering.
  pub async fn attachment_kept(
    &self,
    inbound: &Inbound,
    context: &Context,
    room: Room,
    handed: &[impl files::Handed],
  ) -> Result<Option<Inbound>, NotReceived> {
    if !Self::keeps(inbound.chat_id) {
      return Ok(None);
    }

    let own = ownership::is_agents_own(self, inbound, context, room).await?;
    self.keep(inbound, context, own, !handed.is_empty()).await?;
    crate::presence::taken::spoke(self, inbound, own).await;

    // The agent's own file is no file to keep or hear and wakes nobody, whoever its sender stands under.
    if own {
      return Ok(None);
    }

    files::keep(&self.db, &self.data_root, inbound, handed).await?;

    // The screen drew the row before its files were filed: it reads it again.
    if !handed.is_empty() {
      rows::set_file_state(&self.db, inbound.chat_id, inbound.message_id, None).await?;
      self.told_kept(inbound);
    }

    hearing::hear(self, inbound, handed).await?;

    // The files and the hearing have written their paths and their transcript onto the row: the round reads that
    // row, not the hand-over that came before either.
    let kept = rows::message(&self.db, inbound.chat_id, inbound.message_id, &inbound.via)
      .await?
      .unwrap_or_else(|| inbound.clone());

    if context.gathering && handed.is_empty() {
      return Ok(None);
    }

    Ok(Some(kept))
  }

  /// The agents a kept message carrying a file calls for, woken on the row `attachment_kept` answered.
  pub async fn attachment_woken(
    &self,
    kept: &Inbound,
    context: &Context,
    room: Room,
  ) -> Result<(), NotReceived> {
    let caption = context.spoken_text.as_deref().unwrap_or_default();

    self.admin_senders.read(self).await;
    self.wake.file(self, kept, room, self.speaks_as_admin(kept.sender_id), caption).await
  }

  /// A kept message's file gathered: whose file it is decides whether anybody is woken. A message the room does
  /// not hold wakes nobody.
  pub async fn gathered(
    &self,
    chat_id: i64,
    message_id: i64,
    via: &str,
    patch: &bmo_chat_client::GatheredPatch,
  ) -> Result<(), NotReceived> {
    let Some(inbound) = rows::message(&self.db, chat_id, message_id, via).await? else {
      return Ok(());
    };

    if let Some(reason) = &patch.gather_failure {
      eprintln!("bmo-receiver: the file of message {message_id} in room {chat_id} was not kept: {reason}");
      rows::set_file_state(&self.db, chat_id, message_id, Some("failed")).await?;
    } else {
      files::keep(&self.db, &self.data_root, &inbound, &patch.files).await?;
      rows::set_file_state(&self.db, chat_id, message_id, None).await?;
    }

    // The screen drew the row while its file was on its way, a sticker not yet marked as one: it reads it again
    // (docs/room-files.md, 「Message files」).
    self.told_kept(&inbound);

    // Whose the line is, the kept row says: the row was written by the one decision when the message came.
    if rows::kept_agent(&self.db, chat_id, message_id).await?.is_some() {
      return Ok(());
    }

    let room = self.roads().room_facts(chat_id).await?;

    hearing::hear(self, &inbound, &patch.files).await?;

    // The kept file and its hearing stand on the row: the round reads that row, not the message as it came.
    let kept = rows::message(&self.db, chat_id, message_id, via)
      .await?
      .unwrap_or_else(|| inbound.clone());
    self.admin_senders.read(self).await;
    let owner = self.speaks_as_admin(kept.sender_id);

    let words = rows::wake_words(&self.db, chat_id, message_id, &kept.text).await?;

    self.wake.file(self, &kept, room, owner, &words).await
  }

  /// An answer a process beside the receiver filed in a room under an agent's own number: it wakes no agent by its
  /// own words, and any other agent of the room by the rule every message is judged by. A row that names no road
  /// of its own is read as having come in on `via`.
  pub async fn filed(
    &self,
    chat_id: i64,
    message_id: i64,
    via: &str,
    room: Room,
  ) -> Result<(), NotReceived> {
    let Some(filed) = rows::message(&self.db, chat_id, message_id, via).await? else {
      return Ok(());
    };
    self.admin_senders.read(self).await;
    let owner = self.speaks_as_admin(filed.sender_id);

    self.wake.words(self, &filed, room, owner, How::Filed).await
  }

  /// A message already kept, said again with other words: an agent's line without the name tag it begins with, as
  /// it was kept (docs/messages.md, 「The archive」). It wakes nobody; a screen showing the room reads the row again.
  pub async fn edited(&self, inbound: &Inbound, context: &Context, room: Room) -> Result<(), NotReceived> {
    let text = if ownership::is_agents_own(self, inbound, context, room).await? {
      let tags = wake::agents::name_tags(self).await;
      let typed = context.spoken_text.as_deref().unwrap_or(&inbound.text);

      match wake::agents::tag_beginning(&tags, typed) {
        Some((_, tag)) => wake::agents::words_untagged(tag, typed, &inbound.text),
        None => inbound.text.clone(),
      }
    } else {
      inbound.text.clone()
    };

    if rows::update_message_text(&self.db, inbound.chat_id, inbound.message_id, &text).await? {
      if let Some(place) = &context.place {
        crate::roads::record::keep_place(&self.db, inbound.chat_id, inbound.message_id, place).await?;
      }

      self.told_kept(inbound);
    }

    Ok(())
  }
}
