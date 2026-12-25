//! In-memory stand-ins for the units a receiver reaches, each answering its port as a test sets it and keeping
//! what it was asked: a chat service, the gate, the web unit, where the receiver's news is heard, and the wake.

mod agency;
mod brain;
mod chat;
mod gate;
mod job;
mod others;
mod voice;
mod web;

use crate::integration::common::session::StandInSession;
use bmo_chat_client::{
  AccountRoomsQuery, AlbumItem, AttachedQuery, AvatarsQuery, ChatAccountWay, ChatAttached, ChatAvatar,
  ChatAvatarKind, ChatCapability, ChatContact, ChatContactKind, ChatDeclaration, ChatDialectDeclaration,
  ChatDialectLimits, ChatHealth, ChatMediaRequest, ChatMember, ChatMembers, ChatMessengerAccount,
  ChatModeStanding, ChatNumberRanges, ChatNumberSpace, ChatNumbering, ChatPicture, ChatReach, ChatReadMode,
  ChatReceiver, ChatSend, ChatSendRequest, ChatSent, ChatStart, ChatStartRequest, ChatVerb, ChatVoice,
  ClientFailure, ContactsQuery, FileBody, MessageFile, Page, PeopleQuery, ProviderRoom, RoomQuery,
};
use bmo_receiver::chat::conversation::{Answering, HeardMessage};
use bmo_receiver::data_root::DataRoot;
use bmo_receiver::receiver::chain::Messengers;
use bmo_receiver::receiver::{
  Deployment, How, Inbound, News, NotReceived, Receiver, Room, Runner, Units, Wake,
};
use bmo_receiver::relations;
use bmo_receiver::roads::Roads;
use bmo_receiver::room_moves::elsewhere::{Elsewhere, HeldBy};
use futures_util::StreamExt;
use futures_util::future::BoxFuture;
use receiver_ports::agency::{
  Agency, Agent, Agents, Delivery, Event, Events, FieldRefusal, Forgotten, KeptEvents, Load, NewSupervisor,
  OpenBlock, OpenRun, Output, Passed, PersonGround, Removal, Repository, ResetPoint, Rest, RestKind, Role,
  RunGround, RunLine, RunningJob, Said, Scope, SendAsk, Session, SessionState, TypedLine, UnitGround,
};
use receiver_ports::brain::{BrainUnit, Joined, Signal};
use receiver_ports::chat::{Chat, ChatAnswer, ChatServices};
use receiver_ports::gate::{Audience, Gate, IndexGroup, Judgement, Reading};
use receiver_ports::hearing::{Heard as HearingHeard, Hearing};
use receiver_ports::holders::{Holders, Holding};
use receiver_ports::http::{Answer, PortFailure, WireError};
use receiver_ports::job::{Chosen, Job, Moved, OpenQuestion, Talked};
use receiver_ports::room_moves::{Followers, MovedRoom, MovedRows};
use receiver_ports::slots::{Filled, Filler};
use receiver_ports::speech::{Briefing, Conversion, NewBriefing, NewConversion, Print, SpeechEngine};
use receiver_ports::touch::{Target, Touch};
use receiver_ports::web::{
  Declined, Designed, EntryCheck, Offered, OrganisationUnit, Relation, Render, UserNode, Verdict, Web,
};
use sea_orm::DatabaseConnection;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub use agency::*;
pub use brain::*;
pub use chat::*;
pub use gate::*;
pub use job::*;
pub use others::*;
pub use voice::*;
pub use web::*;

/// The owner every receiver of the tests answers for.
pub const OWNER: i64 = 42;

/// The console account the owner's sender is linked to in every standing.
pub const OWNERS_ACCOUNT: i64 = 1;

/// The default answerer's registration name.
pub const AGENT: &str = "agent-a";

/// The number of a stand-in chat service's own account, the identity it answers each room it holds by where a test
/// names none, and the account the stand-in agency registers the default answerer as holding on it.
pub const SERVICE_ACCOUNT: i64 = 9_100;

/// What the default answerer's own words are filed under.
pub const SENDER: &str = "Agent A";

/// The name a room calls the default answerer by.
pub const ADDRESS: &str = "agent-a";

/// The deployment every receiver of the tests answers for.
pub fn deployment() -> Deployment {
  Deployment {
    owner_id: OWNER,
    agent: AGENT.to_owned(),
    sender_name: SENDER.to_owned(),
    addresses: vec![ADDRESS.to_owned()],
    infra_room: None,
    language: "en".to_owned(),
  }
}

/// The newest run the stand-in agency answers every round's sends opened, the one before it beside it.
pub const ROUND_RUN: i64 = 77;

/// The length of window the stand-in conversations open when a round's ground does, in seconds.
pub const WINDOW: i64 = 60;

/// A receiver over a database and a data root, reaching the chat services given and the stand-in agency, gate,
/// web unit and bmo-job, its news, its wake and the conversations it hands kept for the test to read.
pub struct Standing {
  pub receiver: Receiver,
  pub heard: Arc<Heard>,
  pub waking: Arc<WakeStandIn>,
  pub gate: Arc<StandInGate>,
  pub agency: Arc<StandInAgency>,
  pub job: Arc<StandInJob>,
  pub taken: Arc<Taken>,
  pub web: Arc<StandInWeb>,
  pub touch: Arc<StandInTouch>,
  pub touch_slot: Arc<StandInSlot<dyn Touch>>,
  pub voice: Arc<StandInVoice>,
  pub speech_slot: Arc<StandInSlot<dyn SpeechEngine>>,
  pub hearing: Arc<StandInHearing>,
  pub brain: Arc<StandInBrain>,
  pub holders: Arc<StandInHolders>,
  pub followers: Arc<StandInFollowers>,
}

impl Standing {
  /// The owner's own messenger account set on the road, which declares the reader's voice, as anyone sets one: his
  /// words go out in it there, and his acts are carried there.
  pub async fn owner_speaking_on(&self, road: &StandInChat) {
    road.moding(ChatVoice::HumanReader, ChatModeStanding::Active);
    self.web.setting_messenger(
      OWNERS_ACCOUNT,
      &road.key,
      Some(ChatMessengerAccount {
        mode: ChatAccountWay::Node,
        handle: None,
        node: Some("node-a".to_owned()),
      }),
    );
    self.receiver.roads().with_messengers(Arc::new(Messengers::new(self.web.clone())));
    // The receiver reads the declaration afresh, as a service that changed it tells it.
    self.receiver.roads().declaration_now(&road.key).await;
  }
}

/// The same standing, with the receiver's own wake in place of the recording one: the rule every message is
/// judged by, so the rounds the wake hands are kept in `taken`.
pub fn woken(mut standing: Standing) -> Standing {
  standing.receiver = standing.receiver.with_wake(Arc::new(bmo_receiver::receiver::wake::Waking));

  standing
}

pub fn standing(db: &DatabaseConnection, data_root: DataRoot, chats: Vec<Arc<StandInChat>>) -> Standing {
  standing_on(db, data_root, chats, deployment())
}

/// The same standing, on a deployment of the test's own, for a test that stands the infrastructure room or
/// another owner.
pub fn standing_on(
  db: &DatabaseConnection,
  data_root: DataRoot,
  chats: Vec<Arc<StandInChat>>,
  given: Deployment,
) -> Standing {
  let standing = unrun(db, data_root, chats, given);

  standing.receiver.hold_runner(standing.taken.clone());
  standing
}

/// The same standing with no conversations held: the first runner a test holds takes the rounds the wake hands.
pub fn unrun(
  db: &DatabaseConnection,
  data_root: DataRoot,
  chats: Vec<Arc<StandInChat>>,
  given: Deployment,
) -> Standing {
  unrun_over(db, data_root, chats, given, Roads::new)
}

/// The same standing over the roads `roads` makes of the chat services, for a test of how long an answer of theirs
/// is kept or waited for.
pub fn unrun_over(
  db: &DatabaseConnection,
  data_root: DataRoot,
  chats: Vec<Arc<StandInChat>>,
  given: Deployment,
  roads: impl FnOnce(ChatServices) -> Roads,
) -> Standing {
  let heard = Arc::new(Heard::default());
  let waking = Arc::new(WakeStandIn::default());
  let gate = Arc::new(StandInGate::default());
  let web = Arc::new(StandInWeb::new());
  let agency = Arc::new(StandInAgency::new());
  let job = Arc::new(StandInJob::new());
  let taken = Arc::new(Taken::new(db.clone()));
  let touch = Arc::new(StandInTouch::new());
  let touch_slot = Arc::new(StandInSlot::filled("toucher", touch.clone() as Arc<dyn Touch>));
  let voice = Arc::new(StandInVoice::new());
  let speech_slot = Arc::new(StandInSlot::filled("speaker", voice.clone() as Arc<dyn SpeechEngine>));
  let hearing = Arc::new(StandInHearing::new());
  let brain = Arc::new(StandInBrain::new());
  let holders = Arc::new(StandInHolders::default());
  let followers = Arc::new(StandInFollowers::default());
  let services = ChatServices::of(chats.into_iter().map(|chat| (chat.key.clone(), chat as Arc<dyn Chat>)));
  let units = Units {
    roads: roads(services),
    agency: agency.clone(),
    gate: gate.clone(),
    job: job.clone(),
    web: web.clone(),
    touch: touch_slot.clone(),
    speech: speech_slot.clone(),
    hearing: Some(hearing.clone()),
    brain: Some(brain.clone()),
    holders: holders.clone(),
    followers: followers.clone(),
    elsewhere: followers.clone(),
  };
  // The stand-in agency's registrations move as a test sets them, so the receiver asks it on every read; a test of
  // the kept list keeps it itself.
  let receiver = Receiver::new(db.clone(), data_root, given, units)
    .keeping_agents_for(Duration::ZERO)
    .with_news(heard.clone())
    .with_wake(waking.clone())
    .with_situation_updates(false)
    .stopping_voice_every(Duration::from_millis(2));

  // The relation store holds the owner's account a platform administrator, which his sender's words carry, so what
  // concerns every administrator reaches the private room of that account, found as anyone's is.
  web.admin(OWNERS_ACCOUNT.to_string());
  // And it holds his account the owner of his one-to-one, as the start's pass writes it for the room `Scratch::new`
  // keeps private to him; a room the record does not keep private is no one's private room for the tuple alone.
  web.relating(relations::tuple(
    relations::user(OWNERS_ACCOUNT),
    relations::OWNER,
    relations::room(OWNER),
  ));
  // The owner's sender is linked to his console account, as a deployment holds it, so his words name his account
  // and his one-to-one is his account's private chat.
  web.linking(OWNER, OWNERS_ACCOUNT.to_string());

  Standing {
    receiver,
    heard,
    waking,
    gate,
    agency,
    job,
    taken,
    web,
    touch,
    touch_slot,
    voice,
    speech_slot,
    hearing,
    brain,
    holders,
    followers,
  }
}

/// A slot as a test fills and empties it.
pub struct StandInSlot<P: ?Sized> {
  pub filler: Mutex<Option<Filler<P>>>,
}

impl<P: ?Sized> StandInSlot<P> {
  pub fn filled(at: &str, port: Arc<P>) -> Self {
    let slot = Self {
      filler: Mutex::default(),
    };
    slot.fill(at, port);

    slot
  }

  pub fn fill(&self, at: &str, port: Arc<P>) {
    *self.filler.lock().unwrap() = Some(Filler {
      at: at.to_owned(),
      port,
    });
  }

  pub fn empty(&self) {
    *self.filler.lock().unwrap() = None;
  }
}

impl<P: ?Sized + Send + Sync> Filled<P> for StandInSlot<P> {
  fn filler(&self) -> BoxFuture<'_, Option<Filler<P>>> {
    Box::pin(std::future::ready(self.filler.lock().unwrap().clone()))
  }
}
