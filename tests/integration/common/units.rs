//! In-memory stand-ins for the units a receiver reaches, each answering its port as a test sets it and keeping
//! what it was asked: a chat service, the gate, the web unit, where the receiver's news is heard, and the wake.

use std::collections::VecDeque;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;

use bmo_chat_client::{
  AccountRoomsQuery, AlbumItem, AttachedQuery, AvatarsQuery, ChatAccountWay, ChatAttached, ChatAvatar,
  ChatAvatarKind, ChatCapability, ChatContact, ChatContactKind, ChatDeclaration, ChatDialectDeclaration,
  ChatDialectLimits, ChatHealth, ChatMediaRequest, ChatMember, ChatMembers, ChatMessengerAccount,
  ChatModeStanding, ChatNumberRanges, ChatNumberSpace, ChatNumbering, ChatPicture, ChatReach, ChatReadMode,
  ChatReceiver, ChatSend, ChatSendRequest, ChatSent, ChatStart, ChatStartRequest, ChatVerb, ChatVoice,
  ClientFailure, ContactsQuery, DialectChecked, DialectReading, FileBody, MessageFile, Page, PeopleQuery,
  ProviderRoom, RoomQuery,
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
  Agency, Agent, Agents, Delivery, Event, Events, FieldRefusal, Forgotten, KeptEvents, LiveAsk, LiveEvent,
  LiveEvents, Load, NewSupervisor, OpenRun, Output, Passed, PersonGround, Removal, Repository, ResetPoint,
  Rest, RestKind, Role, Run, RunGround, RunLine, RunningJob, Said, Scope, SendAsk, Session, SessionState,
  Switches, TypedLine, UnitGround,
};
use receiver_ports::brain::{BrainUnit, Joined, Known};
use receiver_ports::chat::{Chat, ChatAnswer, ChatServices};
use receiver_ports::gate::{Audience, Entry, Envelope, Gate, IndexGroup, Judgement};
use receiver_ports::hearing::{Heard as HearingHeard, Hearing};
use receiver_ports::holders::{Holders, Holding};
use receiver_ports::http::{Answer, PortFailure, WireError};
use receiver_ports::job::{Chosen, ItemRow, Job, Moved, OpenQuestion, RoomHolding, Talked};
use receiver_ports::room_moves::{Followers, MovedRoom, MovedRows};
use receiver_ports::voice::{Briefing, Conversion, NewBriefing, NewConversion, Print, VoiceEngine};
use receiver_ports::warmer::{Target, Used, Warmer};
use receiver_ports::web::{
  Declined, Designed, EntryCheck, Offered, OrganisationUnit, Relation, Render, User, UserNode, Verdict, Web,
};
use sea_orm::DatabaseConnection;
use serde_json::{Value, json};

use crate::integration::common::session::StandInSession;

/// The owner every receiver of the tests answers for.
pub const OWNER: i64 = 42;
/// The console account the owner's sender is linked to in every standing.
pub const OWNERS_ACCOUNT: i64 = 1;
/// The default answerer's registration name.
pub const AGENT: &str = "agent-a";
/// The number of a stand-in chat service's own account, the identity it answers each room it holds by where a test
/// names none, and the account the stand-in agency registers the default answerer as holding on it.
pub const SERVICE_ACCOUNT: i64 = 9_100;
/// The keys of the stand-in chat services the tests stand, on each of which the default answerer holds the
/// service's own account.
pub const STAND_IN_ROADS: &[&str] =
  &["road-a", "road-b", "road-c", "road-d", "road-down", "chat-a", "kakaotalk"];
/// What the default answerer's own words are filed under.
pub const SENDER: &str = "Agent A";
/// The name a room calls the default answerer by.
pub const ADDRESS: &str = "agent-a";

/// A chat service: the rooms it holds and what it says of each, what it declares, and every send it was handed.
#[derive(Default)]
pub struct StandInChat {
  pub key: String,
  pub shows: Option<String>,
  pub owns: BTreeSet<i64>,
  pub identities: BTreeMap<i64, i64>,
  /// Whether a room it holds that names no identity of its own is answered by none rather than its own account.
  pub no_own_identity: bool,
  pub private: BTreeMap<i64, i64>,
  pub reaches_owner: Option<i64>,
  pub titles: BTreeMap<i64, String>,
  /// The voices each room says it is read by and may be sent in; a room not here says none.
  pub room_modes: BTreeMap<i64, Vec<ChatVoice>>,
  /// How often it was asked what it says of a room.
  pub rooms_asked: AtomicUsize,
  /// Whether it takes the question of what it declares and of whose room it owns and answers neither, as a service
  /// still reading both off a busy node does.
  pub self_silent: bool,
  /// How often it was asked what it declares, and whose room it says it owns.
  pub declarations_asked: AtomicUsize,
  pub private_rooms_asked: AtomicUsize,
  /// Whether nothing listens at its address, and how often it was offered a request while nothing did.
  pub down: bool,
  /// Whether it takes a question of a room, or a listing of members, rooms or contacts, and never answers it, as
  /// a service that hangs does.
  pub silent: bool,
  pub refused: AtomicUsize,
  /// Whether it answers its health as not ready, as a service whose road stopped does.
  pub unready: std::sync::atomic::AtomicBool,
  pub cans: Mutex<BTreeSet<ChatCapability>>,
  /// The read modes it declares, each by its voice and where it stands.
  pub modes: Mutex<Vec<(ChatVoice, ChatModeStanding)>>,
  pub sends: Mutex<Vec<ChatSendRequest>>,
  /// Where each file it was handed from the receiver's disk stood, rather than in memory, in the order sent.
  pub streamed: Mutex<Vec<PathBuf>>,
  /// The kinds of send each voice refuses, as a platform refuses what an account cannot do; a refused send is
  /// not among the sends carried through.
  pub voice_refusals: Vec<(ChatVoice, ChatVerb)>,
  /// How often a send was turned down for the voice it was asked in.
  pub turn_downs: AtomicUsize,
  /// How many of the sends to come fail as a connection that drops does, before one goes through.
  pub failing_sends: AtomicUsize,
  /// How many of the sends to come break after they may have been read, before one goes through.
  pub cutting_sends: AtomicUsize,
  /// How many sends it was offered, carried or not.
  pub sends_offered: AtomicUsize,
  /// The contacts of its account, every listing of them it was asked for, and every conversation it was asked
  /// to start.
  pub contacts: Vec<ChatContact>,
  /// The members of each room it has read, by the room's number; a room not here holds none it has read.
  pub members: BTreeMap<i64, Vec<ChatMember>>,
  /// Every room it was asked to list the members of, in the order it was asked.
  pub members_asked: Mutex<Vec<i64>>,
  /// Every page of an account's rooms it was asked for, in the order it was asked.
  pub room_pages: Mutex<Vec<AccountRoomsQuery>>,
  /// A refusal every later listing of a room's members is answered with, where a test turned the road away: the
  /// status it answers with, the code and its sentence.
  members_denied: Mutex<Option<(u16, bmo_chat_client::ErrorCode, &'static str)>>,
  /// How long every listing of a room's members waits before it answers, in milliseconds, where a test holds the
  /// road open.
  members_after: std::sync::atomic::AtomicU64,
  /// The members of a room as they stand now, over what it was built with, for a test that moves a member.
  pub listed: Mutex<BTreeMap<i64, Vec<ChatMember>>>,
  /// Whether it went quiet after it was built, as a road that stops answering does while its service runs.
  pub hushed: std::sync::atomic::AtomicBool,
  /// Whether it takes every listing it is asked for, a room's members, an account's rooms and contacts, and
  /// answers none of them, while it still answers what it says of a room.
  pub listings_hushed: bool,
  /// Whether it was built before the protocol carried the members route, so no route answers there.
  pub routeless_members: bool,
  pub contacts_asked: Mutex<Vec<ContactsQuery>>,
  /// The people its platform offers beyond the contacts, found by a part of their name, and every search for them
  /// it was asked for.
  pub people: Vec<ChatContact>,
  pub people_asked: Mutex<Vec<PeopleQuery>>,
  pub starts: Mutex<Vec<ChatStartRequest>>,
  /// The person number every messenger account attaches as, where it tells one, and every asking of it.
  pub attaches_as: Option<i64>,
  pub attached_asked: Mutex<Vec<AttachedQuery>>,
  /// What each send is answered with; where none is set, each send is numbered anew, the first 900, as a
  /// platform numbers the messages of a room.
  pub answer: Mutex<Option<ChatSent>>,
  /// What each message's files are answered with when asked again, by the message's number.
  pub files: BTreeMap<i64, FilesAnswer>,
  /// What each message's files are answered with, in the order it is asked, the last answer standing for every
  /// later ask; it answers before `files` where a test sets one.
  pub file_script: Mutex<BTreeMap<i64, Vec<FilesAnswer>>>,
  /// Every message whose files were asked again, in the order asked, with the sent time the ask named.
  pub files_asked: Mutex<Vec<(i64, Option<i64>)>>,
  /// The profile pictures it keeps, by kind and number.
  pub pictures: Mutex<BTreeMap<(ChatAvatarKind, i64), StandInPicture>>,
  /// Whether it declares `speakers`, and the speakers it holds an identity for; any other a send names is refused
  /// `speaker-unnumbered`.
  pub speakers: bool,
  pub speaks_for: BTreeSet<String>,
  /// The largest file it declares it takes, where it declares one.
  pub file_bytes: Option<u64>,
  numbered: AtomicI64,
  // The next send, held until the test lets it go, and whether one stands held now.
  held_send: Mutex<Option<Arc<tokio::sync::Notify>>>,
  holding_send: Mutex<bool>,
  // The receiving side it asks about a room before it answers what it says of that room, where one is given.
  asking_back: Mutex<Option<Arc<dyn ChatReceiver>>>,
}

/// How many questions about a room a service asking back asks the receiver at most, so a receiver that asked it
/// again each time ends rather than asking for ever.
const ASKED_BACK_AT_MOST: usize = 8;

impl StandInChat {
  pub fn new(key: &str) -> Self {
    Self {
      key: key.to_owned(),
      ..Self::default()
    }
  }

  /// Asks `receiver` about a room each time it is asked what it says of that room, before it answers, as a
  /// service that reads a room in the owner's account asks whether the receiver reads it.
  pub fn asks_back(&self, receiver: Arc<dyn ChatReceiver>) {
    *self.asking_back.lock().unwrap() = Some(receiver);
  }

  /// A service that declares `speakers` and holds an identity for the speakers named alone.
  pub fn speaking_for(mut self, speakers: &[&str]) -> Self {
    self.speakers = true;
    self.speaks_for = speakers.iter().map(|speaker| (*speaker).to_owned()).collect();
    self
  }

  /// A service that declares it takes no file past `bytes`.
  pub fn taking_files_up_to(mut self, bytes: u64) -> Self {
    self.file_bytes = Some(bytes);
    self
  }

  /// A service nothing listens for: every question of its declaration, a room or the owner's room is refused as
  /// a connection is, and counted.
  pub fn down(mut self) -> Self {
    self.down = true;
    self
  }

  pub fn holding(mut self, rooms: &[i64]) -> Self {
    self.owns.extend(rooms);
    self
  }

  /// From now on it takes every question of a room, and every listing, and answers none of them.
  pub fn hush(&self) {
    self.hushed.store(true, Ordering::SeqCst);
  }

  /// The members of a room as it lists them now, over what it was built listing.
  pub fn relisting(&self, room: i64, members: Vec<ChatMember>) {
    self.listed.lock().unwrap().insert(room, members);
  }

  /// From now on every listing of a room's members is answered with this refusal, as a service whose account no
  /// longer stands in the room refuses one, or one that cannot answer right now does.
  pub fn denying_members(&self, status: u16, code: bmo_chat_client::ErrorCode, error: &'static str) {
    *self.members_denied.lock().unwrap() = Some((status, code, error));
  }

  /// From now on it lists a room's members again, as a service whose account was let back into the room does after
  /// it refused to list them.
  pub fn listing_members_again(&self) {
    *self.members_denied.lock().unwrap() = None;
  }

  /// Every listing of a room's members waits `span` before it answers, as a road reading a room through a busy
  /// node does.
  pub fn listing_members_after(&self, span: Duration) {
    self
      .members_after
      .store(u64::try_from(span.as_millis()).unwrap_or(u64::MAX), Ordering::SeqCst);
  }

  /// A service that takes every listing it is asked for and answers none of it.
  pub fn listing_silent(mut self) -> Self {
    self.listings_hushed = true;
    self
  }

  /// A service that takes what it declares of itself and whose room it owns, and answers neither.
  pub fn silent_about_itself(mut self) -> Self {
    self.self_silent = true;
    self
  }

  // Whether this service answers nothing at all, from the start or from a test quieting it.
  fn answers_nothing(&self) -> bool {
    self.silent || self.hushed.load(Ordering::SeqCst)
  }

  // Whether it answers no listing: nothing at all, or nothing of a listing, from the start or from a test quieting
  // it. A service that answers nothing answers no listing either.
  fn hangs(&self) -> bool {
    self.answers_nothing() || self.listings_hushed
  }

  /// A service that takes every question of a room and answers none of them.
  pub fn silent(mut self) -> Self {
    self.silent = true;
    self
  }

  /// The service's own room that is the owner's private chat: private to his sender.
  pub fn owners(mut self, room: i64) -> Self {
    self.owns.insert(room);
    self.private.insert(room, OWNER);
    self.reaches_owner = Some(room);
    self
  }

  /// A service whose screen shows the whole of the rooms it reaches, the owner's among them.
  pub fn showing(mut self, reaches_owner: i64) -> Self {
    self.shows = Some("its screen shows the whole room".to_owned());
    self.reaches_owner = Some(reaches_owner);
    self
  }

  /// A service holding no account of its own: a room that names no identity is answered by none.
  pub fn without_own_identity(mut self) -> Self {
    self.no_own_identity = true;
    self
  }

  // The identity it answers a room by: the one a test named, else its own account's.
  fn identity_of(&self, chat_id: i64) -> Option<i64> {
    self
      .identities
      .get(&chat_id)
      .copied()
      .or((!self.no_own_identity).then_some(SERVICE_ACCOUNT))
  }

  pub fn agent_in(mut self, room: i64, identity: i64) -> Self {
    self.identities.insert(room, identity);
    self
  }

  /// The voices one of its rooms says it is read by and may be sent in.
  pub fn room_moding(mut self, room: i64, voices: &[ChatVoice]) -> Self {
    self.room_modes.insert(room, voices.to_vec());
    self
  }

  /// The send verbs the service declares beside the three every road carries.
  pub fn canning(mut self, verbs: &[ChatCapability]) -> Self {
    self.cans.get_mut().unwrap().extend(verbs.iter().copied());
    self
  }

  /// A service that tells every messenger account it is asked of attaches as `person`.
  pub fn attaching_as(mut self, person: i64) -> Self {
    self.attaches_as = Some(person);
    self
  }

  /// The kinds of send a voice refuses with the platform's own reason.
  pub fn refusing_in(mut self, voice: ChatVoice, verbs: &[ChatVerb]) -> Self {
    self.voice_refusals.extend(verbs.iter().map(|verb| (voice, *verb)));
    self
  }

  /// The next `count` sends fail as a connection that drops does, and carry nothing.
  pub fn failing_sends(&self, count: usize) {
    self.failing_sends.store(count, Ordering::SeqCst);
  }

  /// The next `count` sends break after the service may have read them.
  pub fn cutting_sends(&self, count: usize) {
    self.cutting_sends.store(count, Ordering::SeqCst);
  }

  /// A service built before the protocol carried the members route: asking it answers that no route stands there.
  pub fn routeless_members(mut self) -> Self {
    self.routeless_members = true;
    self
  }

  /// The members it has read of a room.
  pub fn membering(mut self, room: i64, members: Vec<ChatMember>) -> Self {
    self.members.insert(room, members);
    self
  }

  /// A contact of its account, a person, with the one-to-one the account has with it where it has one.
  pub fn contacting(mut self, id: i64, name: &str, room_id: Option<i64>) -> Self {
    self.contacts.push(ChatContact {
      id,
      name: name.to_owned(),
      kind: ChatContactKind::Person,
      room_id,
    });
    self
  }

  /// A person its platform offers beyond the contacts of its account, found by name.
  pub fn offering(mut self, id: i64, name: &str, room_id: Option<i64>) -> Self {
    self.people.push(ChatContact {
      id,
      name: name.to_owned(),
      kind: ChatContactKind::Person,
      room_id,
    });
    self
  }

  /// Every conversation it was asked to start, in order.
  pub fn started(&self) -> Vec<ChatStartRequest> {
    self.starts.lock().unwrap().clone()
  }

  /// What the service calls one of its rooms.
  pub fn titling(mut self, room: i64, title: &str) -> Self {
    self.titles.insert(room, title.to_owned());
    self
  }

  /// A read mode the service declares, by its voice and where it stands; it may be set again while it runs.
  pub fn moding(&self, voice: ChatVoice, standing: ChatModeStanding) {
    let mut modes = self.modes.lock().unwrap();

    modes.retain(|(held, _)| *held != voice);
    modes.push((voice, standing));
  }

  /// A room of the service's own that is one person's private chat with the default answerer.
  pub fn privating(mut self, room: i64, person: i64) -> Self {
    self.owns.insert(room);
    self.private.insert(room, person);
    self
  }

  /// The service declares `voice`: it sends a voice note.
  pub fn voicing(self) -> Self {
    self.cans.lock().unwrap().insert(ChatCapability::Voice);
    self
  }

  /// Every send carried through so far, in order.
  /// The service answers a message's files as given when they are asked again, and declares `fetchMedia`.
  pub fn filing(mut self, message: i64, answer: FilesAnswer) -> Self {
    self.cans.get_mut().unwrap().insert(ChatCapability::FetchMedia);
    self.files.insert(message, answer);
    self
  }

  /// The messages whose files were asked again, in the order asked.
  pub fn asked_files(&self) -> Vec<i64> {
    self.files_asked.lock().unwrap().iter().map(|(message, _)| *message).collect()
  }

  /// Every asking of a message's files, in the order asked: the message and the second the ask named, where it
  /// named one.
  pub fn asked_files_with_stamps(&self) -> Vec<(i64, Option<i64>)> {
    self.files_asked.lock().unwrap().clone()
  }

  /// A service that answers one message's files differently across the askings of them, in the order given; the
  /// last answer stands for every asking past the script.
  pub fn filing_in_order(self, message: i64, answers: Vec<FilesAnswer>) -> Self {
    self.file_script.lock().unwrap().insert(message, answers);
    self
  }

  // What answers this asking of one message's files: the next scripted answer where the test scripted any, else
  // the answer it filed.
  fn answering_files(&self, message: i64) -> Option<FilesAnswer> {
    let asked = self.files_asked.lock().unwrap().iter().filter(|(one, _)| *one == message).count();

    if let Some(script) = self.file_script.lock().unwrap().get(&message) {
      return script.get(asked).or_else(|| script.last()).cloned();
    }

    self.files.get(&message).cloned()
  }

  pub fn sent(&self) -> Vec<ChatSendRequest> {
    self.sends.lock().unwrap().clone()
  }

  /// Where each file a send handed over from the disk stood, in the order sent.
  pub fn streamed(&self) -> Vec<PathBuf> {
    self.streamed.lock().unwrap().clone()
  }

  /// How often a send was turned down for the voice it was asked in, each voice refusal counted once.
  pub fn turned_down(&self) -> usize {
    self.turn_downs.load(Ordering::SeqCst)
  }

  /// The next send stands held, unsent, until what this answers is notified.
  pub fn holding_the_next_send(&self) -> Arc<tokio::sync::Notify> {
    let release = Arc::new(tokio::sync::Notify::new());

    *self.held_send.lock().unwrap() = Some(release.clone());
    release
  }

  /// Whether a send stands held now.
  pub fn send_held(&self) -> bool {
    *self.holding_send.lock().unwrap()
  }

  /// A profile picture it keeps for a room or a person, taken at `taken_at`, on its own list where `listed`, as a
  /// service whose list leaves out a picture its picture route still serves.
  pub fn picturing(
    self,
    kind: ChatAvatarKind,
    id: i64,
    taken_at: i64,
    bytes: Vec<u8>,
    listed: bool,
  ) -> Self {
    self.pictures.lock().unwrap().insert(
      (kind, id),
      StandInPicture {
        taken_at,
        bytes,
        listed,
      },
    );
    self
  }

  /// A profile picture it no longer keeps.
  pub fn unpicturing(&self, kind: ChatAvatarKind, id: i64) {
    self.pictures.lock().unwrap().remove(&(kind, id));
  }
}

/// A profile picture a chat stand-in keeps: when it was taken, its bytes, and whether its list names it.
#[derive(Clone, Debug)]
pub struct StandInPicture {
  pub taken_at: i64,
  pub bytes: Vec<u8>,
  pub listed: bool,
}

// A refusal of the stand-in in the error shape, as bmo-chat-client reads one.
fn answered_with(status: u16, code: bmo_chat_client::ErrorCode, error: &str) -> ClientFailure {
  ClientFailure::Answered {
    url: "the stand-in chat service".to_owned(),
    status,
    answer: Some(bmo_chat_client::WireError::new(code, error)),
  }
}

/// What a stand-in service answers when a message's files are asked again.
#[derive(Clone, Debug)]
pub enum FilesAnswer {
  Files(Vec<MessageFile>),
  Refused(u16, bmo_chat_client::ErrorCode, &'static str),
  Unreachable,
}

fn not_asked<T>(what: &str) -> BoxFuture<'_, ChatAnswer<T>> {
  panic!("a stand-in chat service was asked {what}, which no test sets")
}

impl StandInChat {
  // What a service nothing listens for answers, where it is down; nothing where it stands.
  fn refusing<T: Send + 'static>(&self, path: &str) -> Option<BoxFuture<'static, ChatAnswer<T>>> {
    if !self.down {
      return None;
    }

    self.refused.fetch_add(1, Ordering::SeqCst);

    let url = format!("http://{}.invalid/{path}", self.key);

    Some(Box::pin(async move {
      Err(ClientFailure::Unreachable {
        url,
        waited: Duration::ZERO,
        why: "connection refused".to_owned(),
      })
    }))
  }
}

impl Chat for StandInChat {
  fn declaration(&self) -> BoxFuture<'_, ChatAnswer<ChatDeclaration>> {
    if let Some(refused) = self.refusing("declaration") {
      return refused;
    }

    self.declarations_asked.fetch_add(1, Ordering::SeqCst);

    if self.self_silent {
      return Box::pin(std::future::pending());
    }

    let mut can = BTreeSet::from([ChatCapability::Text, ChatCapability::Delete, ChatCapability::Pin]);

    can.extend(self.cans.lock().unwrap().iter().copied());

    let modes = self
      .modes
      .lock()
      .unwrap()
      .iter()
      .map(|(voice, standing)| ChatReadMode {
        voice: *voice,
        reach: ChatReach::AllMessages,
        standing: *standing,
        reason: None,
        can_reply_to: true,
      })
      .collect();
    let declared = ChatDeclaration {
      key: self.key.clone(),
      label: format!("the {} road", self.key),
      configured: None,
      modes,
      can,
      dialect: ChatDialectDeclaration {
        name: "plain".to_owned(),
        limits: ChatDialectLimits {
          text: None,
          caption: None,
          album_photos: None,
          file_bytes: self.file_bytes,
        },
        writing: "plain text".to_owned(),
        foldable: false,
      },
      shows: self.shows.clone(),
      numbering: ChatNumbering {
        rooms: ChatNumberSpace::Native,
        people: ChatNumberSpace::Native,
        messages: ChatNumberSpace::Native,
        ranges: ChatNumberRanges::default(),
      },
      speakers: self.speakers,
      registration: None,
      node_probe: None,
      sign_in: None,
      account_ways: Vec::new(),
    };

    Box::pin(async move { Ok(declared) })
  }

  fn health(&self) -> BoxFuture<'_, ChatAnswer<ChatHealth>> {
    let unready = self.unready.load(Ordering::SeqCst);

    Box::pin(async move {
      Ok(if unready {
        ChatHealth::not_ready("0.1.0", "its road stopped")
      } else {
        ChatHealth::ready("0.1.0")
      })
    })
  }

  fn send<'a>(&'a self, request: &'a ChatSendRequest) -> BoxFuture<'a, ChatAnswer<ChatSent>> {
    let voice = request.mode.unwrap_or(ChatVoice::BotAccount);

    if self.voice_refusals.contains(&(voice, request.send.kind())) {
      self.turn_downs.fetch_add(1, Ordering::SeqCst);

      return Box::pin(async {
        Err(answered_with(
          422,
          bmo_chat_client::ErrorCode::Platform,
          "The stand-in's account does not send that kind in this voice.",
        ))
      });
    }

    if let Some(speaker) = &request.speaker
      && self.speakers
      && !self.speaks_for.contains(speaker)
    {
      self.turn_downs.fetch_add(1, Ordering::SeqCst);

      return Box::pin(async {
        Err(answered_with(
          422,
          bmo_chat_client::ErrorCode::SpeakerUnnumbered,
          "The stand-in has no number for that speaker.",
        ))
      });
    }

    self.sends_offered.fetch_add(1, Ordering::SeqCst);

    if self
      .cutting_sends
      .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |left| left.checked_sub(1))
      .is_ok()
    {
      let url = format!("http://{}.invalid/send", self.key);

      return Box::pin(async move {
        Err(ClientFailure::Transport {
          url,
          why: "connection closed before message completed".to_owned(),
        })
      });
    }

    if self
      .failing_sends
      .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |left| left.checked_sub(1))
      .is_ok()
    {
      let url = format!("http://{}.invalid/send", self.key);

      return Box::pin(async move {
        Err(ClientFailure::Unreachable {
          url,
          waited: Duration::ZERO,
          why: "connection closed before message completed".to_owned(),
        })
      });
    }

    let held = self.held_send.lock().unwrap().take();
    let answer = self.answer.lock().unwrap().clone().unwrap_or_else(|| ChatSent {
      message_id: Some(900 + self.numbered.fetch_add(1, Ordering::SeqCst)),
      missed: vec![],
    });

    Box::pin(async move {
      if let Some(release) = held {
        *self.holding_send.lock().unwrap() = true;
        release.notified().await;
        *self.holding_send.lock().unwrap() = false;
      }

      let crossed = crossed(request, &self.streamed).await;

      self.sends.lock().unwrap().push(crossed);

      Ok(answer)
    })
  }

  fn message_files<'a>(
    &'a self,
    request: &'a ChatMediaRequest,
  ) -> BoxFuture<'a, ChatAnswer<Page<MessageFile>>> {
    let Some(answer) = self.answering_files(request.message_id) else {
      return not_asked("for the files of a message no test sets");
    };

    self.files_asked.lock().unwrap().push((request.message_id, request.sent_at));

    Box::pin(async move {
      match answer {
        FilesAnswer::Files(items) => Ok(Page { items, more: false }),
        FilesAnswer::Refused(status, code, error) => Err(answered_with(status, code, error)),
        FilesAnswer::Unreachable => Err(ClientFailure::Unreachable {
          url: "http://the-stand-in.invalid/files".to_owned(),
          waited: Duration::ZERO,
          why: "connection refused".to_owned(),
        }),
      }
    })
  }

  fn dialect_read<'a>(&'a self, _text: &'a str) -> BoxFuture<'a, ChatAnswer<DialectReading>> {
    not_asked("to read its dialect")
  }

  fn dialect_check<'a>(&'a self, _markup: &'a str) -> BoxFuture<'a, ChatAnswer<DialectChecked>> {
    not_asked("to check its dialect")
  }

  fn room(&self, chat_id: i64) -> BoxFuture<'_, ChatAnswer<ProviderRoom>> {
    self.rooms_asked.fetch_add(1, Ordering::SeqCst);

    if self.answers_nothing() {
      return Box::pin(std::future::pending());
    }

    if let Some(refused) = self.refusing(&format!("rooms/{chat_id}")) {
      return refused;
    }

    let owns = self.owns.contains(&chat_id);
    let identity = self.identity_of(chat_id);
    let private_to = self.private.get(&chat_id).copied();
    let title = self.titles.get(&chat_id).cloned();
    let modes = self.room_modes.get(&chat_id).cloned();
    let asking_back = (self.rooms_asked.load(Ordering::SeqCst) <= ASKED_BACK_AT_MOST)
      .then(|| self.asking_back.lock().unwrap().clone())
      .flatten();
    let via = self.key.clone();

    Box::pin(async move {
      if let Some(receiver) = asking_back {
        let _ = receiver.room(chat_id, RoomQuery { via }).await;
      }

      if !owns {
        return Err(ClientFailure::Answered {
          url: "the stand-in chat service".to_owned(),
          status: 404,
          answer: None,
        });
      }

      Ok(ProviderRoom {
        id: chat_id,
        owns,
        identity,
        private_to,
        title,
        modes,
      })
    })
  }

  fn account_rooms<'a>(
    &'a self,
    query: &'a AccountRoomsQuery,
  ) -> BoxFuture<'a, ChatAnswer<Page<ProviderRoom>>> {
    if self.hangs() {
      return Box::pin(std::future::pending());
    }

    Box::pin(async move {
      self.room_pages.lock().unwrap().push(query.clone());

      if !self.cans.lock().unwrap().contains(&ChatCapability::RoomList) {
        return Err(ClientFailure::Answered {
          url: "the stand-in chat service".to_owned(),
          status: 422,
          answer: Some(bmo_chat_client::WireError::new(
            bmo_chat_client::ErrorCode::UnsupportedCapability,
            "The stand-in cannot list the rooms of its account.",
          )),
        });
      }

      let mut listed = vec![];

      for room in self.owns.iter().filter(|room| query.after.is_none_or(|after| **room > after)) {
        listed.push(self.room(*room).await?);
      }

      let limit = query.limit.map_or(usize::MAX, |limit| usize::try_from(limit).unwrap_or(usize::MAX));
      let more = listed.len() > limit;

      listed.truncate(limit);

      Ok(Page {
        items: listed,
        more,
      })
    })
  }

  fn members(&self, chat_id: i64) -> BoxFuture<'_, ChatAnswer<ChatMembers>> {
    self.members_asked.lock().unwrap().push(chat_id);

    if self.hangs() {
      return Box::pin(std::future::pending());
    }

    if let Some(refused) = self.refusing(&format!("rooms/{chat_id}/members")) {
      return refused;
    }

    Box::pin(async move {
      let waiting = self.members_after.load(Ordering::SeqCst);

      if waiting > 0 {
        tokio::time::sleep(Duration::from_millis(waiting)).await;
      }

      // A road that has turned away from listing the room is answered so, whatever it listed before.
      let denied = *self.members_denied.lock().unwrap();

      if let Some((status, code, error)) = denied {
        return Err(answered_with(status, code, error));
      }

      if self.routeless_members {
        return Err(answered_with(
          404,
          bmo_chat_client::ErrorCode::NoRoute,
          &format!("There is no route at GET /rooms/{chat_id}/members."),
        ));
      }

      if !self.cans.lock().unwrap().contains(&ChatCapability::MemberList) {
        return Err(answered_with(
          422,
          bmo_chat_client::ErrorCode::UnsupportedCapability,
          "The stand-in cannot list the members of a room.",
        ));
      }

      match self.listed.lock().unwrap().get(&chat_id).or_else(|| self.members.get(&chat_id)) {
        Some(members) => Ok(ChatMembers {
          members: members.clone(),
        }),
        None => Err(answered_with(
          404,
          bmo_chat_client::ErrorCode::NotFound,
          &format!("The stand-in has read no members of room {chat_id}."),
        )),
      }
    })
  }

  fn attached_person<'a>(&'a self, query: &'a AttachedQuery) -> BoxFuture<'a, ChatAnswer<ChatAttached>> {
    self.attached_asked.lock().unwrap().push(query.clone());

    let person_id = self.attaches_as;

    Box::pin(async move { Ok(ChatAttached { person_id }) })
  }

  fn contacts<'a>(&'a self, query: &'a ContactsQuery) -> BoxFuture<'a, ChatAnswer<Page<ChatContact>>> {
    if self.hangs() {
      return Box::pin(std::future::pending());
    }

    Box::pin(async move {
      self.contacts_asked.lock().unwrap().push(query.clone());

      if !self.cans.lock().unwrap().contains(&ChatCapability::ContactList) {
        return Err(answered_with(
          422,
          bmo_chat_client::ErrorCode::UnsupportedCapability,
          "The stand-in cannot list the contacts of its account.",
        ));
      }

      let mut listed: Vec<ChatContact> = self
        .contacts
        .iter()
        .filter(|contact| query.after.is_none_or(|after| contact.id > after))
        .cloned()
        .collect();

      listed.sort_by_key(|contact| contact.id);

      let limit = query.limit.map_or(usize::MAX, |limit| usize::try_from(limit).unwrap_or(usize::MAX));
      let more = listed.len() > limit;

      listed.truncate(limit);

      Ok(Page {
        items: listed,
        more,
      })
    })
  }

  /// The people offered whose name holds the one searched for, whatever its case; refused where it does not declare
  /// that it finds people.
  fn people<'a>(&'a self, query: &'a PeopleQuery) -> BoxFuture<'a, ChatAnswer<Page<ChatContact>>> {
    Box::pin(async move {
      self.people_asked.lock().unwrap().push(query.clone());

      if !self.cans.lock().unwrap().contains(&ChatCapability::FindPeople) {
        return Err(answered_with(
          422,
          bmo_chat_client::ErrorCode::UnsupportedCapability,
          "The stand-in cannot find people by name.",
        ));
      }

      let name = query.name.to_lowercase();
      let items = self
        .people
        .iter()
        .filter(|person| person.name.to_lowercase().contains(&name))
        .cloned()
        .collect();

      Ok(Page { items, more: false })
    })
  }

  /// A one-to-one comes to the contact's room, or to a room numbered by the contact, read-only; a group to room
  /// -700, read as any room of the service's; a group titled "Refused" is refused by the platform.
  fn start_chat<'a>(&'a self, request: &'a ChatStartRequest) -> BoxFuture<'a, ChatAnswer<ProviderRoom>> {
    Box::pin(async move {
      self.starts.lock().unwrap().push(request.clone());

      let contact = |id: i64| self.contacts.iter().find(|contact| contact.id == id);
      let unknown = || answered_with(404, bmo_chat_client::ErrorCode::NotFound, "No such contact.");

      match &request.start {
        ChatStart::OneToOne { contact_id } => {
          // A person a search found is a contact a one-to-one start takes, as the protocol numbers them.
          let found = self.people.iter().find(|person| person.id == *contact_id);
          let contact = contact(*contact_id).or(found).ok_or_else(unknown)?;

          Ok(ProviderRoom {
            id: contact.room_id.unwrap_or(contact.id),
            owns: true,
            identity: None,
            private_to: Some(contact.id),
            title: Some(contact.name.clone()),
            modes: Some(vec![ChatVoice::HumanReader]),
          })
        }
        ChatStart::Group { title, contact_ids } => {
          if contact_ids.iter().any(|id| contact(*id).is_none()) {
            return Err(unknown());
          }

          if title == "Refused" {
            return Err(answered_with(
              422,
              bmo_chat_client::ErrorCode::Platform,
              "The stand-in: that group cannot be made.",
            ));
          }

          Ok(ProviderRoom {
            id: -700,
            owns: true,
            identity: None,
            private_to: None,
            title: Some(title.clone()),
            modes: None,
          })
        }
      }
    })
  }

  fn room_owns(&self, chat_id: i64) -> BoxFuture<'_, ChatAnswer<bool>> {
    let owns = self.owns.contains(&chat_id);

    Box::pin(async move { Ok(owns) })
  }

  fn room_identity(&self, chat_id: i64) -> BoxFuture<'_, ChatAnswer<Option<i64>>> {
    let identity = self.identity_of(chat_id);

    Box::pin(async move { Ok(identity) })
  }

  fn room_private_of(&self, chat_id: i64) -> BoxFuture<'_, ChatAnswer<Option<i64>>> {
    let person = self.private.get(&chat_id).copied();

    Box::pin(async move { Ok(person) })
  }

  fn room_title(&self, _chat_id: i64) -> BoxFuture<'_, ChatAnswer<Option<String>>> {
    Box::pin(async { Ok(None) })
  }

  fn private_room(&self, person: i64) -> BoxFuture<'_, ChatAnswer<Option<i64>>> {
    if let Some(refused) = self.refusing(&format!("people/{person}/private-room")) {
      return refused;
    }

    self.private_rooms_asked.fetch_add(1, Ordering::SeqCst);

    if self.self_silent {
      return Box::pin(std::future::pending());
    }

    let reaches = match person {
      OWNER => self.reaches_owner,
      _ => self.private.iter().find(|(_, to)| **to == person).map(|(room, _)| *room),
    };

    Box::pin(async move { Ok(reaches) })
  }

  fn avatars<'a>(&'a self, query: &'a AvatarsQuery) -> BoxFuture<'a, ChatAnswer<Page<ChatAvatar>>> {
    if let Some(refused) = self.refusing("avatars") {
      return refused;
    }

    let mut items: Vec<ChatAvatar> = self
      .pictures
      .lock()
      .unwrap()
      .iter()
      .filter(|(_, picture)| picture.listed && query.after.is_none_or(|after| picture.taken_at > after))
      .map(|((kind, id), picture)| ChatAvatar {
        kind: *kind,
        id: *id,
        taken_at: picture.taken_at,
      })
      .collect();

    items.sort_by_key(|listed| listed.taken_at);

    Box::pin(async move { Ok(Page { items, more: false }) })
  }

  fn avatar(&self, kind: ChatAvatarKind, id: i64) -> BoxFuture<'_, ChatAnswer<Option<ChatPicture>>> {
    if let Some(refused) = self.refusing("avatar") {
      return refused;
    }

    let kept = self.pictures.lock().unwrap().get(&(kind, id)).map(|picture| ChatPicture {
      mime: "image/png".to_owned(),
      bytes: picture.bytes.clone(),
    });

    Box::pin(async move { Ok(kept) })
  }
}

/// One index asked of the gate: the room, the session and agent it was asked for, and the room's audience.
pub type IndexAsked = (i64, Option<String>, Option<String>, Audience);

/// The gate: every judgement written is kept, every attach of a round's judgements asked is kept, each the room,
/// the message and the round's start, and every copy of gate options asked is kept, each the agent it is for and
/// the agent copied from.
#[derive(Default)]
pub struct StandInGate {
  /// The entries the reference selection answers, and how many times it was asked.
  pub entries: Mutex<Vec<Entry>>,
  pub referred: Mutex<usize>,
  /// Every envelope the reference selection was handed, in order.
  pub envelopes: Mutex<Vec<Envelope>>,
  pub judged: Mutex<Vec<Judgement>>,
  pub attached: Mutex<Vec<(i64, i64, i64)>>,
  pub copied: Mutex<Vec<(String, String)>>,
  /// The index the gate serves, by room, and the session and agent each was asked for; none served where empty.
  pub index: Mutex<BTreeMap<i64, Vec<IndexGroup>>>,
  pub indexed: Mutex<Vec<IndexAsked>>,
}

impl Gate for StandInGate {
  fn index<'a>(
    &'a self,
    room: i64,
    session: Option<&'a str>,
    agent: Option<&'a str>,
    audience: Audience,
  ) -> BoxFuture<'a, Answer<Option<Vec<IndexGroup>>>> {
    Box::pin(async move {
      let index = self.index.lock().unwrap();

      if index.is_empty() {
        return Ok(None);
      }

      self.indexed.lock().unwrap().push((
        room,
        session.map(str::to_owned),
        agent.map(str::to_owned),
        audience,
      ));

      Ok(Some(index.get(&room).cloned().unwrap_or_default()))
    })
  }

  fn reference<'a>(&'a self, envelope: &'a Envelope) -> BoxFuture<'a, Answer<Vec<Entry>>> {
    *self.referred.lock().unwrap() += 1;
    self.envelopes.lock().unwrap().push(envelope.clone());

    let entries = self.entries.lock().unwrap().clone();

    Box::pin(async move { Ok(entries) })
  }

  fn judge<'a>(&'a self, judgement: &'a Judgement) -> BoxFuture<'a, Answer<()>> {
    self.judged.lock().unwrap().push(judgement.clone());

    Box::pin(async { Ok(()) })
  }

  fn attach<'a>(&'a self, chat: i64, message: i64, since: i64) -> BoxFuture<'a, Answer<()>> {
    self.attached.lock().unwrap().push((chat, message, since));

    Box::pin(async { Ok(()) })
  }

  fn copy_options<'a>(&'a self, agent: &'a str, from: &'a str) -> BoxFuture<'a, Answer<()>> {
    self.copied.lock().unwrap().push((agent.to_owned(), from.to_owned()));

    Box::pin(async { Ok(()) })
  }
}

/// The web unit: the account model's links a test gives it, whether that model stands in force at
/// all, and a fixed line rendered as its code and the language asked; nothing else is asked.
pub struct StandInWeb {
  pub users: Mutex<BTreeMap<i64, String>>,
  pub model: Mutex<bool>,
  // The names the web unit says are the administrator's.
  pub admins: Mutex<BTreeSet<String>>,
  // The relation tuples its relation store holds, exactly as written.
  pub relations: Mutex<BTreeSet<Relation>>,
  // Whether it serves no relation route yet, answering each 404 as a web unit before them does.
  pub relations_unserved: Mutex<bool>,
  pub watched: Mutex<Vec<i64>>,
  // The machine each user's account is bound to, and whether it is attached.
  pub nodes: Mutex<BTreeMap<String, UserNode>>,
  // The users whose machine standing it does not answer.
  pub unread_nodes: Mutex<BTreeSet<String>>,
  // Each (head, user) where the head heads the user's unit.
  pub heads: Mutex<BTreeSet<(String, String)>>,
  // Each (head, unit) where the head heads the organisation unit.
  pub unit_heads: Mutex<BTreeSet<(String, i64)>>,
  // Whether it answers no sender's user, no user's standing and no unit check, as a web unit restarting does.
  pub down: Mutex<bool>,
  // The organisation units it holds, by number.
  pub organisation: Mutex<BTreeMap<i64, OrganisationUnit>>,
  // The company each user stands in, by the user.
  pub companies: Mutex<BTreeMap<String, i64>>,
  // Each entry its entry check lets through.
  pub entries: Mutex<Vec<EntryCheck>>,
  // The chat services the delegation chain leaves each account a link narrows them for; none for an account whose
  // chain it cannot read.
  pub chat_services: Mutex<BTreeMap<i64, Option<Vec<String>>>>,
  // The messenger account each account set on each chat service, by account and service; none for one whose
  // chain it cannot read.
  pub messenger_accounts: Mutex<BTreeMap<(i64, String), Option<ChatMessengerAccount>>>,
  // Each sender linked to a user, with the user, and word of each link.
  pub linked: Mutex<Vec<(String, i64)>>,
  pub link_heard: tokio::sync::Notify,
  // Whether it answers no sender's user while every other read of it stands.
  pub links_down: std::sync::atomic::AtomicBool,
  // Whether an owner itself holds no `admin` on what it owns, as the web unit's store answers; off, the stand-in
  // lets an owner govern what it owns.
  pub owners_ungoverning: std::sync::atomic::AtomicBool,
  // The keys it knows, each the unit it belongs to.
  pub keys: Mutex<BTreeMap<String, String>>,
  // Every list of relations a unit declared to it, and the status it refuses the next declaration with, where it
  // refuses one.
  pub declared: Mutex<Vec<Vec<Designed>>>,
  pub declaration_refused: Mutex<Option<u16>>,
}

impl StandInWeb {
  pub fn new() -> Self {
    StandInWeb {
      users: Mutex::default(),
      model: Mutex::default(),
      admins: Mutex::default(),
      relations: Mutex::default(),
      relations_unserved: Mutex::default(),
      watched: Mutex::default(),
      nodes: Mutex::default(),
      unread_nodes: Mutex::default(),
      heads: Mutex::default(),
      unit_heads: Mutex::default(),
      down: Mutex::default(),
      organisation: Mutex::default(),
      companies: Mutex::default(),
      entries: Mutex::default(),
      chat_services: Mutex::default(),
      messenger_accounts: Mutex::default(),
      linked: Mutex::default(),
      link_heard: tokio::sync::Notify::new(),
      links_down: std::sync::atomic::AtomicBool::new(false),
      owners_ungoverning: std::sync::atomic::AtomicBool::new(false),
      keys: Mutex::default(),
      declared: Mutex::default(),
      declaration_refused: Mutex::default(),
    }
  }

  /// A key it knows from now on, belonging to the unit named.
  pub fn keying(&self, key: &str, unit: &str) {
    self.keys.lock().unwrap().insert(key.to_owned(), unit.to_owned());
  }

  /// A unit given a relation on an object from now on: `service:<unit>` holds it, as a declaration gives it.
  pub fn granting(&self, unit: &str, relation: &str, object: &str) {
    self.relating(relations::tuple(format!("service:{unit}"), relation, object));
  }

  // Whether a subject holds a relation on an object as the store reads it: the tuple itself or on the object standing
  // for its kind, a relation implying the weaker (`owner` and `editor` for `viewer`, `owner` for `editor`).
  fn holds_as_written(&self, subject: &str, relation: &str, object: &str) -> bool {
    let wide = object.rsplit_once(':').map(|(kind, _)| format!("{kind}:*"));
    let implied: &[&str] = match relation {
      "viewer" => &["viewer", "editor", "owner"],
      "editor" => &["editor", "owner"],
      other => &[other],
    };

    self.relations.lock().unwrap().iter().any(|held| {
      held.subject == subject
        && implied.contains(&held.relation.as_str())
        && (held.object == object || wide.as_deref() == Some(held.object.as_str()))
    })
  }

  /// An owner governs nothing it owns from now on, as the web unit's store answers: `admin` on what it owns is held
  /// only by whoever governs the owner, while the owner holds `owner` and `editor`.
  pub fn owners_governing_nothing(&self) {
    self.owners_ungoverning.store(true, Ordering::SeqCst);
  }

  /// The messenger account an account set on a chat service from now on, or none where its chain cannot be read.
  pub fn setting_messenger(&self, account: i64, service: &str, set: Option<ChatMessengerAccount>) {
    self.messenger_accounts.lock().unwrap().insert((account, service.to_owned()), set);
  }

  /// The chat services the delegation chain leaves an account from now on, or none where its chain cannot be read.
  pub fn narrowing(&self, account: i64, services: Option<&[&str]>) {
    let services = services.map(|keys| keys.iter().map(|key| (*key).to_owned()).collect());

    self.chat_services.lock().unwrap().insert(account, services);
  }

  /// One entry its entry check lets through from now on.
  pub fn letting(&self, entry: EntryCheck) {
    self.entries.lock().unwrap().push(entry);
  }

  /// A user placed in a company from now on.
  pub fn placing(&self, user: &str, company: i64) {
    self.companies.lock().unwrap().insert(user.to_owned(), company);
  }

  /// An organisation unit it holds from now on, with the people standing in it.
  pub fn organising(&self, unit: i64, name: &str, people: &[i64]) {
    let held = OrganisationUnit {
      id: unit,
      name: name.to_owned(),
      people: people.to_vec(),
    };

    self.organisation.lock().unwrap().insert(unit, held);
  }

  /// Answering no sender's user, no user's standing and no unit check from now on.
  pub fn going_down(&self) {
    *self.down.lock().unwrap() = true;
  }

  /// Reading no sender's user from now on, while every other read of it answers.
  pub fn linking_nothing(&self) {
    self.links_down.store(true, Ordering::SeqCst);
  }

  /// The rooms the console has open, as the web unit answers.
  pub fn watching(&self, rooms: &[i64]) {
    *self.watched.lock().unwrap() = rooms.to_vec();
  }

  /// The name the web unit answers for as the administrator's, and its relation store holds as a platform
  /// administrator.
  pub fn admin(&self, name: String) {
    self.relations.lock().unwrap().insert(relations::tuple(
      relations::user(&name),
      relations::ADMIN,
      relations::PLATFORM,
    ));
    self.admins.lock().unwrap().insert(name);
  }

  /// One relation its relation store holds from now on.
  pub fn relating(&self, relation: Relation) {
    self.relations.lock().unwrap().insert(relation);
  }

  // The rules the web unit holds for what the receiver and the agency name (a room, a person, a supervisor, an
  // agent): `admin` on it is held by its owners unless they govern nothing ([`Self::owners_governing_nothing`]), by a
  // head of an owner's unit or of an owning unit, and, on what no one owns, by a platform administrator; `editor` by
  // its written owners and editors and by whoever holds `admin`.
  fn derived(&self, asked: &Relation) -> bool {
    if asked.relation == relations::EDITOR && asked.object != relations::PLATFORM {
      let written = self.relations.lock().unwrap().iter().any(|held| {
        held.subject == asked.subject
          && held.object == asked.object
          && (held.relation == relations::OWNER || held.relation == relations::EDITOR)
      });

      return written
        || self.derived(&relations::tuple(
          asked.subject.as_str(),
          relations::ADMIN,
          asked.object.as_str(),
        ));
    }

    if asked.relation != relations::ADMIN || asked.object == relations::PLATFORM {
      return false;
    }

    let Some(account) = asked.subject.strip_prefix("user:") else {
      return false;
    };
    let held = self.relations.lock().unwrap();
    let platform = relations::tuple(asked.subject.as_str(), relations::ADMIN, relations::PLATFORM);
    let owned = held
      .iter()
      .any(|owned| owned.relation == relations::OWNER && owned.object == asked.object);

    if !owned {
      return held.contains(&platform);
    }

    let heads = self.heads.lock().unwrap();
    let unit_heads = self.unit_heads.lock().unwrap();

    held
      .iter()
      .filter(|owned| owned.relation == relations::OWNER && owned.object == asked.object)
      .any(|owned| {
        if let Some(owner) = owned.subject.strip_prefix("user:") {
          (owner == account && !self.owners_ungoverning.load(Ordering::SeqCst))
            || heads.contains(&(account.to_owned(), owner.to_owned()))
        } else if let Some(unit) = owned.subject.strip_prefix("unit:") {
          unit.parse().is_ok_and(|unit: i64| unit_heads.contains(&(account.to_owned(), unit)))
        } else {
          false
        }
      })
  }

  /// The account model stands in force: a user's own thread is followed.
  pub fn modelling(&self) {
    *self.model.lock().unwrap() = true;
  }

  pub fn linking(&self, sender: i64, user: String) {
    self.users.lock().unwrap().insert(sender, user.to_owned());
  }

  /// No account is linked to the sender.
  pub fn unlinking(&self, sender: i64) {
    self.users.lock().unwrap().remove(&sender);
  }
}

impl StandInWeb {
  /// A user's account bound to a machine, attached or not.
  pub fn binding(&self, user: &str, attached: bool) {
    self.nodes.lock().unwrap().insert(
      user.to_owned(),
      UserNode {
        agent: Some(format!("u{user}")),
        attached,
        left: false,
      },
    );
  }

  /// A user's account marked left, bound to no machine.
  pub fn leaving(&self, user: &str) {
    let left = UserNode {
      left: true,
      ..UserNode::default()
    };

    self.nodes.lock().unwrap().insert(user.to_owned(), left);
  }

  /// A user whose machine standing it answers no more.
  pub fn not_answering_node_of(&self, user: &str) {
    self.unread_nodes.lock().unwrap().insert(user.to_owned());
  }
}

// What a web unit that is down answers a call on the path.
fn unserved(path: &str) -> PortFailure {
  PortFailure::Answered {
    url: format!("http://web.invalid/{path}"),
    status: 404,
    answer: None,
  }
}

fn unanswered(path: &str) -> PortFailure {
  PortFailure::Answered {
    url: format!("http://web.invalid/{path}"),
    status: 503,
    answer: None,
  }
}

impl Web for StandInWeb {
  fn model_in_force(&self) -> BoxFuture<'_, Answer<bool>> {
    let in_force = *self.model.lock().unwrap();

    Box::pin(async move { Ok(in_force) })
  }

  fn user_of_sender(&self, sender: i64) -> BoxFuture<'_, Answer<Option<String>>> {
    if *self.down.lock().unwrap() || self.links_down.load(Ordering::SeqCst) {
      return Box::pin(async move { Err(unanswered(&format!("senders/{sender}/user"))) });
    }

    let user = self.users.lock().unwrap().get(&sender).cloned();

    Box::pin(async move { Ok(user) })
  }

  fn user<'a>(&'a self, user: &'a str) -> BoxFuture<'a, Answer<User>> {
    if *self.down.lock().unwrap() {
      return Box::pin(async move { Err(unanswered(&format!("users/{user}"))) });
    }

    let known = self.admins.lock().unwrap().contains(user);

    Box::pin(async move {
      Ok(User {
        user: user.to_owned(),
        administrator: known,
      })
    })
  }

  fn relation_allowed<'a>(&'a self, relation: &'a Relation) -> BoxFuture<'a, Answer<bool>> {
    if *self.down.lock().unwrap() {
      return Box::pin(async move { Err(unanswered("relations/check")) });
    }

    if *self.relations_unserved.lock().unwrap() {
      return Box::pin(async move { Err(unserved("relations/check")) });
    }

    let direct = self.relations.lock().unwrap().contains(relation);
    let held = direct || self.derived(relation);

    Box::pin(async move { Ok(held) })
  }

  fn relation_holders<'a>(
    &'a self,
    relation: &'a str,
    object: &'a str,
  ) -> BoxFuture<'a, Answer<Vec<String>>> {
    if *self.down.lock().unwrap() {
      return Box::pin(async move { Err(unanswered("relations/subjects")) });
    }

    if *self.relations_unserved.lock().unwrap() {
      return Box::pin(async move { Err(unserved("relations/subjects")) });
    }

    let held = self
      .relations
      .lock()
      .unwrap()
      .iter()
      .filter(|held| held.relation == relation && held.object == object)
      .map(|held| held.subject.clone())
      .collect();

    Box::pin(async move { Ok(held) })
  }

  fn relation_written<'a>(&'a self, relation: &'a Relation) -> BoxFuture<'a, Answer<()>> {
    self.relations.lock().unwrap().insert(relation.clone());

    Box::pin(async { Ok(()) })
  }

  fn relation_removed<'a>(&'a self, relation: &'a Relation) -> BoxFuture<'a, Answer<()>> {
    self.relations.lock().unwrap().remove(relation);

    Box::pin(async { Ok(()) })
  }

  fn caller_verdict<'a>(
    &'a self,
    key: &'a str,
    relation: &'a str,
    object: &'a str,
    acting_for: Option<&'a str>,
  ) -> BoxFuture<'a, Answer<Verdict>> {
    if *self.down.lock().unwrap() {
      return Box::pin(async move { Err(unanswered("callers/check")) });
    }

    let caller = self.keys.lock().unwrap().get(key).cloned();
    let holds = caller.as_ref().is_some_and(|caller| {
      let service = format!("service:{caller}");

      match acting_for {
        None => self.holds_as_written(&service, relation, object),
        Some(person) => {
          let id = person.strip_prefix("user:").unwrap_or_default();
          let acts = self.holds_as_written(&service, "act_for", &format!("receiver/user:{id}"));

          acts && self.holds_as_written(person, relation, object)
        }
      }
    });

    Box::pin(async move { Ok(Verdict { caller, holds }) })
  }

  fn declare_designed<'a>(
    &'a self,
    _key: &'a str,
    lines: &'a [Designed],
    _pause: Duration,
  ) -> BoxFuture<'a, Result<(), Declined>> {
    if let Some(status) = *self.declaration_refused.lock().unwrap() {
      return Box::pin(async move {
        Err(Declined::Answered {
          status,
          said: "refused".to_owned(),
        })
      });
    }

    self.declared.lock().unwrap().push(lines.to_vec());

    Box::pin(async { Ok(()) })
  }

  fn senders_of_user<'a>(&'a self, user: &'a str) -> BoxFuture<'a, Answer<Vec<i64>>> {
    let linked = self
      .users
      .lock()
      .unwrap()
      .iter()
      .filter(|(_, one)| one.as_str() == user)
      .map(|(sender, _)| *sender)
      .collect::<Vec<i64>>();

    Box::pin(async move { Ok(linked) })
  }

  fn render<'a>(&'a self, line: &'a Render) -> BoxFuture<'a, Answer<String>> {
    Box::pin(async move { Ok(format!("{} in {}", line.code, line.language)) })
  }

  fn watched_rooms(&self) -> BoxFuture<'_, Answer<Vec<i64>>> {
    let rooms = self.watched.lock().unwrap().clone();

    Box::pin(async move { Ok(rooms) })
  }

  fn node_of<'a>(&'a self, user: &'a str) -> BoxFuture<'a, Answer<UserNode>> {
    if self.unread_nodes.lock().unwrap().contains(user) {
      return Box::pin(async move {
        Err(PortFailure::Answered {
          url: format!("http://web.invalid/users/{user}/node"),
          status: 503,
          answer: None,
        })
      });
    }

    let node = self.nodes.lock().unwrap().get(user).cloned().unwrap_or_default();

    Box::pin(async move { Ok(node) })
  }

  fn organisation_unit(&self, unit: i64) -> BoxFuture<'_, Answer<Option<OrganisationUnit>>> {
    let held = self.organisation.lock().unwrap().get(&unit).cloned();

    Box::pin(async move { Ok(held) })
  }

  fn company_of<'a>(&'a self, user: &'a str) -> BoxFuture<'a, Answer<Option<i64>>> {
    let company = self.companies.lock().unwrap().get(user).copied();

    Box::pin(async move { Ok(company) })
  }

  fn entry_allowed<'a>(&'a self, entry: &'a EntryCheck) -> BoxFuture<'a, Answer<bool>> {
    if *self.down.lock().unwrap() {
      return Box::pin(async move { Err(unanswered("checks/entry")) });
    }

    let allowed = self.entries.lock().unwrap().contains(entry);

    Box::pin(async move { Ok(allowed) })
  }

  fn chat_services_of(&self, account: i64) -> BoxFuture<'_, Answer<Offered>> {
    let answer = match self.chat_services.lock().unwrap().get(&account).cloned() {
      None => Ok(Offered::Unnarrowed),
      Some(Some(keys)) => Ok(Offered::Keys(keys)),
      Some(None) => Err(unanswered("chain/kinds/chat.services/resolve")),
    };

    Box::pin(async move { answer })
  }

  fn link_sender<'a>(&'a self, user: &'a str, sender: i64) -> BoxFuture<'a, Answer<()>> {
    self.linked.lock().unwrap().push((user.to_owned(), sender));
    self.link_heard.notify_one();

    Box::pin(async { Ok(()) })
  }

  // Every account it knows: each platform administrator, each account a messenger account is set for and each user
  // it holds.
  fn users(&self) -> BoxFuture<'_, Answer<Vec<String>>> {
    if *self.down.lock().unwrap() {
      return Box::pin(async move { Err(unanswered("users")) });
    }

    let mut users: BTreeSet<String> = self.admins.lock().unwrap().iter().cloned().collect();

    users.extend(self.messenger_accounts.lock().unwrap().keys().map(|(account, _)| account.to_string()));
    users.extend(self.users.lock().unwrap().values().cloned());

    Box::pin(async move { Ok(users.into_iter().collect()) })
  }

  fn messenger_account_of<'a>(
    &'a self,
    account: i64,
    service: &'a str,
  ) -> BoxFuture<'a, Answer<Option<ChatMessengerAccount>>> {
    let answer = match self.messenger_accounts.lock().unwrap().get(&(account, service.to_owned())).cloned()
    {
      None => Ok(None),
      Some(Some(set)) => Ok(Some(set)),
      Some(None) => Err(unanswered("chain/kinds/chat.service.account/resolve")),
    };

    Box::pin(async move { answer })
  }
}

/// Where the receiver's news is heard: each message told, in order, and every other event the stream would carry
/// of a window closed or a verdict written.
#[derive(Default)]
pub struct Heard(pub Mutex<Vec<(i64, i64)>>, pub Mutex<Vec<Value>>);

impl Heard {
  pub fn told(&self) -> Vec<(i64, i64)> {
    self.0.lock().unwrap().clone()
  }

  /// The events of one type the stream was told, in order.
  pub fn events(&self, kind: &str) -> Vec<Value> {
    self.1.lock().unwrap().iter().filter(|event| event["type"] == kind).cloned().collect()
  }
}

impl News for Heard {
  fn message(&self, chat_id: i64, message_id: i64) {
    self.0.lock().unwrap().push((chat_id, message_id));
  }

  fn window_closed(&self, chat_id: i64, agent: &str, at: i64) {
    self.1.lock().unwrap().push(bmo_receiver::events::window_closed(chat_id, agent, at));
  }

  fn room_moved(&self, from: i64, to: i64) {
    self.1.lock().unwrap().push(bmo_receiver::events::room_moved(from, to));
  }

  fn publish(&self, event: &Value) {
    self.1.lock().unwrap().push(event.clone());
  }

  fn tell_present(&self, _key: &str, event: &Value) {
    self.1.lock().unwrap().push(event.clone());
  }

  fn end_present(&self, _key: &str, event: &Value) {
    self.1.lock().unwrap().push(event.clone());
  }
}

/// What the wake was handed: each message by its room and number, whether the owner said it, and how it came.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Woken {
  Words {
    chat_id: i64,
    message_id: i64,
    owner: bool,
    how: How,
  },
  File {
    chat_id: i64,
    message_id: i64,
    owner: bool,
    caption: String,
  },
}

/// The wake, keeping what it was handed and waking nobody.
#[derive(Default)]
pub struct WakeStandIn(pub Mutex<Vec<Woken>>);

impl WakeStandIn {
  pub fn woken(&self) -> Vec<Woken> {
    self.0.lock().unwrap().clone()
  }
}

impl Wake for WakeStandIn {
  fn words<'a>(
    &'a self,
    _receiver: &'a Receiver,
    inbound: &'a Inbound,
    _room: Room,
    owner: bool,
    how: How,
  ) -> BoxFuture<'a, Result<(), NotReceived>> {
    self.0.lock().unwrap().push(Woken::Words {
      chat_id: inbound.chat_id,
      message_id: inbound.message_id,
      owner,
      how,
    });

    Box::pin(async { Ok(()) })
  }

  fn file<'a>(
    &'a self,
    _receiver: &'a Receiver,
    inbound: &'a Inbound,
    _room: Room,
    owner: bool,
    caption: &'a str,
  ) -> BoxFuture<'a, Result<(), NotReceived>> {
    self.0.lock().unwrap().push(Woken::File {
      chat_id: inbound.chat_id,
      message_id: inbound.message_id,
      owner,
      caption: caption.to_owned(),
    });

    Box::pin(async { Ok(()) })
  }
}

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

/// The default answerer as the stand-in agency registers it where a test registers it not: holding each stand-in
/// chat service's own account.
pub fn default_registration() -> Agent {
  let mut agent = registration(AGENT, SENDER, vec![ADDRESS], None);

  agent.row.insert("accounts".to_owned(), service_accounts());
  agent
}

/// The default answerer's accounts as the stand-in agency registers them: each stand-in service's own.
pub fn service_accounts() -> Value {
  Value::Array(
    STAND_IN_ROADS
      .iter()
      .map(|road| serde_json::json!({ "service": road, "number": SERVICE_ACCOUNT.to_string(), "secret": "a-bot" }))
      .collect(),
  )
}

/// An agent as the agency registers it, owned by the account given: the person whose messenger account its words go
/// out in where no account of its own stands in the room.
pub fn owned_by(mut agent: Agent, account: i64) -> Agent {
  agent.row.insert("ownerAccount".to_owned(), serde_json::json!(account));
  agent
}

/// An agent as the agency registers it: the deployment's default answerer, `AGENT`, owned by the owner's account
/// as a deployment registers it, so what its sessions and rounds are told reaches his private room; any other
/// agent owned by no account unless a test says so.
pub fn registration(name: &str, label: &str, words: Vec<&str>, window: Option<i64>) -> Agent {
  let mut row = serde_json::Map::<String, Value>::new();

  row.insert("aliases".to_owned(), serde_json::json!(words.join(",")));

  if name == AGENT {
    row.insert("ownerAccount".to_owned(), serde_json::json!(OWNERS_ACCOUNT));
  }

  if let Some(window) = window {
    row.insert("windowSeconds".to_owned(), serde_json::json!(window));
  }

  Agent {
    name: name.to_owned(),
    label: Some(label.to_owned()),
    awake: true,
    brain_folder: None,
    row,
  }
}

/// The agency: the agents it registers, the supervisors whose road answers through the rest,
/// the deployment's rest, every other agent removal it was asked, the field it refuses another agent's call on
/// where a test sets one, every push it was asked with what it says of it (a push failing where it says
/// nothing), and the session its rounds go on where a test stands one.
pub struct StandInAgency {
  /// What each live turn it is asked answers, in order: its events as the test sends them, or a refusal.
  pub live: Mutex<VecDeque<Result<mpsc::UnboundedReceiver<LiveEvent>, PortFailure>>>,
  /// Every live turn it was asked, the supervisor and the ask, in order.
  pub live_asked: Mutex<Vec<(String, LiveAsk)>>,
  pub session: Mutex<Option<Arc<StandInSession>>>,
  /// Every owner whose slots it was asked to give back, in order.
  pub double_releases: Mutex<Vec<String>>,
  pub removals: Mutex<Vec<(String, Removal)>>,
  pub refusing: Mutex<Option<FieldRefusal>>,
  /// The code a removal is refused with, as the agency's 409, where a test sets one.
  pub removal_refused: Mutex<Option<String>>,
  /// Every reset it was asked, the supervisor and the body, in order.
  pub resets: Mutex<Vec<(String, Value)>>,
  pub pushes: Mutex<Vec<(String, String)>>,
  /// The files each push named, in the order of `pushes`.
  pub pushed_files: Mutex<Vec<Vec<String>>>,
  pub pushed_answers: Mutex<Vec<Vec<i64>>>,
  pub saying: Mutex<Option<Said>>,
  /// The events it keeps from the moment its output is next read, as the agency's end is published after it.
  pub kept_after_output: Mutex<Option<Vec<Event>>>,
  /// Whether every push is answered that no such run is going.
  pub run_gone: Mutex<bool>,
  /// Every session whose output it was asked to read, in order.
  pub output_reads: Mutex<Vec<String>>,
  /// Whether its output read reaches nothing at all, as an agency that is not there does. Where the read reaches
  /// the session it stands, it answers that send's standing as the session knows it.
  pub output_unreachable: std::sync::atomic::AtomicBool,
  /// Where a test holds pushes: each one, once recorded, answers only after the test lets one go here.
  pub held_pushes: Mutex<Option<Arc<tokio::sync::Notify>>>,
  pub agents: Mutex<Vec<Agent>>,
  /// Each account whose ground a test named, as the folders it answers for it.
  pub grounds: Mutex<BTreeMap<i64, Vec<String>>>,
  /// Each worker a test runs a job on, as the ground it answers for that job's run.
  pub run_grounds: Mutex<BTreeMap<String, RunGround>>,
  /// How often it was asked for its agents.
  pub agents_asked: AtomicUsize,
  /// Every supervisor it was asked for by its name, in order.
  pub supervisors_read: Mutex<Vec<String>>,
  /// Every supervisor whose reset point alone it was asked for, in order.
  pub reset_points_read: Mutex<Vec<String>>,
  /// Every supervisor an add handed it, in order.
  pub added_rows: Mutex<Vec<NewSupervisor>>,
  pub roads_answering: Mutex<BTreeSet<String>>,
  pub rest: Mutex<Rest>,
  // Whether its rest is answered in a shape the call does not read, as an agency of another version answers.
  pub rest_unreadable: Mutex<bool>,
  pub passed: Mutex<Option<RestKind>>,
  // The rooms it was asked to forget, each with whether the asking was a preview.
  pub forgotten: Mutex<Vec<(i64, bool)>>,
  /// The roles it lists.
  pub roles: Mutex<Vec<Role>>,
  /// The repositories it lists.
  pub repositories: Mutex<Vec<Repository>>,
  // The runs it holds, each its id and the moment it began, in epoch seconds.
  pub runs: Mutex<BTreeMap<i64, i64>>,
  // Every round whose runs it was asked for, and every message attached to a run, as the run and the message.
  pub rounds_asked: Mutex<Vec<String>>,
  /// The sessions a fold was asked of.
  pub folds: Mutex<Vec<String>>,
  /// The runs still open, as the list of runs answers them.
  pub open: Mutex<Vec<OpenRun>>,
  /// The jobs starting or running, as the list of jobs answers them.
  pub running: Mutex<Vec<RunningJob>>,
  pub attached: Mutex<Vec<(i64, i64)>>,
  // The sessions it lists, each with its state, where a test sets them.
  pub listed: Mutex<Option<Vec<(Session, SessionState)>>>,
  // Whether it answers nothing of its agents and sessions, as an agency that is down.
  pub down: Mutex<bool>,
  // Each session's loaded documents, as the last keep left them.
  pub loads: Mutex<BTreeMap<String, Vec<Load>>>,
  // Every session whose loads it was asked to forget, in order.
  pub loads_forgotten: Mutex<Vec<String>>,
  // Every session it was asked to end, in order.
  pub ends: Mutex<Vec<String>>,
  /// The events it keeps, as its page of kept events answers them.
  pub kept: Mutex<Vec<Event>>,
  /// The streams it opens in their order where a test scripts them: each carries its events and then ends, as a
  /// stream an agency's restart cuts; one opened past the script is refused as an agency that is down.
  pub streams: Mutex<Option<std::collections::VecDeque<Vec<Event>>>>,
  /// What its output read answers for each session, where a test sets it; `unknown-session` for any other.
  pub outputs: Mutex<BTreeMap<String, Output>>,
  /// The agency on a real port that carries its sends, their events and their reads, where a test stands one.
  pub carrier: Mutex<Option<Arc<dyn Agency>>>,
  /// The supervisors whose settings switch their brain off, where a test names any.
  pub brain_off: Mutex<BTreeSet<String>>,
  /// The supervisors whose settings switch their reference off, where a test names any.
  pub reference_off: Mutex<BTreeSet<String>>,
  /// Whether no session stands to start, its program gone: a start answers 404.
  pub none_standing: Mutex<bool>,
  /// The typed line every supervisor's program is on, where a test sets one.
  pub typed: Mutex<Option<TypedLine>>,
}

impl StandInAgency {
  pub fn new() -> Self {
    StandInAgency {
      live: Mutex::default(),
      live_asked: Mutex::default(),
      session: Mutex::default(),
      double_releases: Mutex::default(),
      removals: Mutex::default(),
      refusing: Mutex::default(),
      removal_refused: Mutex::default(),
      brain_off: Mutex::default(),
      reference_off: Mutex::default(),
      none_standing: Mutex::default(),
      resets: Mutex::default(),
      pushes: Mutex::default(),
      pushed_files: Mutex::default(),
      pushed_answers: Mutex::default(),
      saying: Mutex::default(),
      kept_after_output: Mutex::default(),
      run_gone: Mutex::default(),
      output_reads: Mutex::default(),
      output_unreachable: std::sync::atomic::AtomicBool::new(false),
      held_pushes: Mutex::default(),
      agents: Mutex::default(),
      agents_asked: AtomicUsize::new(0),
      supervisors_read: Mutex::default(),
      reset_points_read: Mutex::default(),
      added_rows: Mutex::default(),
      grounds: Mutex::default(),
      run_grounds: Mutex::default(),
      roads_answering: Mutex::default(),
      rest: Mutex::new(Rest {
        resting: false,
        until: None,
        kind: None,
      }),
      rest_unreadable: Mutex::default(),
      passed: Mutex::default(),
      forgotten: Mutex::default(),
      roles: Mutex::default(),
      repositories: Mutex::default(),
      runs: Mutex::default(),
      rounds_asked: Mutex::default(),
      folds: Mutex::default(),
      open: Mutex::default(),
      running: Mutex::default(),
      attached: Mutex::default(),
      listed: Mutex::default(),
      down: Mutex::default(),
      loads: Mutex::default(),
      loads_forgotten: Mutex::default(),
      ends: Mutex::default(),
      kept: Mutex::default(),
      streams: Mutex::default(),
      outputs: Mutex::default(),
      carrier: Mutex::default(),
      typed: Mutex::default(),
    }
  }

  /// The typed line every supervisor's program is on from now on: none where `typed` is none.
  pub fn typing(&self, typed: Option<TypedLine>) {
    *self.typed.lock().unwrap() = typed;
  }

  /// Its sends, their events and their reads carried from now on by `carrier`.
  pub fn carried_through(&self, carrier: Arc<dyn Agency>) {
    *self.carrier.lock().unwrap() = Some(carrier);
  }

  fn carrier(&self) -> Option<Arc<dyn Agency>> {
    self.carrier.lock().unwrap().clone()
  }

  /// The streams it opens from now on, each its events and then its end.
  pub fn streaming(&self, streams: Vec<Vec<Event>>) {
    *self.streams.lock().unwrap() = Some(streams.into());
  }

  /// What its output read answers for the session from now on.
  pub fn reading(&self, session: &str, read: Output) {
    self.outputs.lock().unwrap().insert(session.to_owned(), read);
  }

  /// The events it keeps from now on, oldest first.
  pub fn keeping(&self, events: Vec<Event>) {
    *self.kept.lock().unwrap() = events;
  }

  /// The events it keeps once its output is next read, replacing those it keeps now.
  pub fn keeping_after_output(&self, events: Vec<Event>) {
    *self.kept_after_output.lock().unwrap() = Some(events);
  }

  /// Every session it was asked to end, in order.
  pub fn ended(&self) -> Vec<String> {
    self.ends.lock().unwrap().clone()
  }

  /// Each session's loaded documents, as the last keep left them.
  pub fn loaded(&self) -> BTreeMap<String, Vec<Load>> {
    self.loads.lock().unwrap().clone()
  }

  /// Every session whose loads it was asked to forget, in order.
  pub fn loads_forgotten(&self) -> Vec<String> {
    self.loads_forgotten.lock().unwrap().clone()
  }

  /// The sessions it lists, each with the state it answers for it.
  pub fn listing(&self, sessions: Vec<(Session, SessionState)>) {
    *self.listed.lock().unwrap() = Some(sessions);
  }

  /// Answering nothing of its agents and sessions from now on.
  pub fn going_down(&self) {
    *self.down.lock().unwrap() = true;
  }

  fn is_down(&self) -> bool {
    *self.down.lock().unwrap()
  }

  pub fn registering(&self, agents: Vec<Agent>) {
    *self.agents.lock().unwrap() = agents.clone();
  }

  /// The agents it registers now.
  pub fn agents(&self) -> Vec<Agent> {
    self.agents.lock().unwrap().clone()
  }

  pub fn answering_on_their_roads(&self, agents: Vec<String>) {
    *self.roads_answering.lock().unwrap() =
      agents.iter().map(|agent| agent.to_owned()).collect::<BTreeSet<String>>();
  }

  pub fn at_rest(&self, rest: Rest) {
    *self.rest.lock().unwrap() = rest.clone();
  }

  /// The folders it answers as the ground of `account`, for a test whose files stand in one of them.
  pub fn grounding(&self, account: i64, folders: &[&std::path::Path]) {
    *self.grounds.lock().unwrap() =
      [(account, folders.iter().map(|folder| folder.to_string_lossy().into_owned()).collect())]
        .into_iter()
        .collect();
  }

  /// A job running on `worker` for an item ordered by `account`, whose run stands on these folders.
  pub fn running(&self, worker: &str, account: i64, folders: &[&str]) {
    self.run_grounds.lock().unwrap().insert(
      worker.to_owned(),
      RunGround {
        worker: worker.to_owned(),
        job: 1,
        item: Some(1),
        account,
        folders: folders.iter().map(|folder| (*folder).to_owned()).collect(),
      },
    );
  }

  /// Its rest answered from now on in a shape the call does not read.
  pub fn rest_unreadable(&self) {
    *self.rest_unreadable.lock().unwrap() = true;
  }

  /// No session standing to start from now on, as where the agent's program went down: a start answers 404.
  pub fn none_standing(&self) {
    *self.none_standing.lock().unwrap() = true;
  }

  /// The session its rounds go on.
  pub fn carrying_on(&self, session: Arc<StandInSession>) {
    *self.session.lock().unwrap() = Some(session);
  }

  fn standing_session(&self) -> Option<Arc<StandInSession>> {
    self.session.lock().unwrap().clone()
  }
}

fn not_asked_agency<T>(what: &str) -> BoxFuture<'_, Answer<T>> {
  panic!("a stand-in agency was asked {what}, which no test sets")
}

// What an agency that is down answers.
fn agency_down<T: Send + 'static>(path: &str) -> BoxFuture<'static, Answer<T>> {
  let url = format!("http://agency.invalid/{path}");

  Box::pin(async move {
    Err(PortFailure::Answered {
      url,
      status: 503,
      answer: None,
    })
  })
}

impl Agency for StandInAgency {
  fn live_answer<'a>(&'a self, supervisor: &'a str, ask: &'a LiveAsk) -> BoxFuture<'a, Answer<LiveEvents>> {
    self.live_asked.lock().unwrap().push((supervisor.to_owned(), ask.clone()));

    let scripted = self.live.lock().unwrap().pop_front().expect("a live answer the test scripted");

    Box::pin(async move {
      scripted.map(|events| {
        Box::pin(futures_util::stream::unfold(events, |mut events| async move {
          events.recv().await.map(|event| (event, events))
        })) as LiveEvents
      })
    })
  }

  fn switches<'a>(&'a self, supervisor: &'a str) -> BoxFuture<'a, Answer<Switches>> {
    let switches = Switches {
      brain_on: !self.brain_off.lock().unwrap().contains(supervisor),
      reference_on: !self.reference_off.lock().unwrap().contains(supervisor),
    };

    Box::pin(async move { Ok(switches) })
  }

  fn supervisors(&self) -> BoxFuture<'_, Answer<Agents>> {
    self.agents_asked.fetch_add(1, Ordering::SeqCst);

    if self.is_down() {
      return agency_down("supervisors");
    }

    // The default answerer stands registered as holding each stand-in service's own account, as the deployment
    // registers it: where a test registers it naming no accounts, it holds those all the same.
    let mut agents = self.agents.lock().unwrap().clone();

    match agents.iter_mut().find(|agent| agent.name == AGENT) {
      Some(agent) if !agent.row.contains_key("accounts") => {
        agent.row.insert("accounts".to_owned(), service_accounts());
      }
      Some(_) => {}
      None => agents.push(default_registration()),
    }

    Box::pin(async move {
      Ok(Agents {
        agents,
        more: false,
      })
    })
  }

  fn supervisor<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Answer<Option<Agent>>> {
    self.supervisors_read.lock().unwrap().push(name.to_owned());

    if self.is_down() {
      return agency_down("supervisors");
    }

    let found = self.agents.lock().unwrap().iter().find(|agent| agent.name == name).cloned();

    Box::pin(async move { Ok(found) })
  }

  fn reset_point<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Answer<Option<ResetPoint>>> {
    self.reset_points_read.lock().unwrap().push(name.to_owned());

    if self.is_down() {
      return agency_down("supervisors");
    }

    let found =
      self
        .agents
        .lock()
        .unwrap()
        .iter()
        .find(|agent| agent.name == name)
        .map(|agent| ResetPoint {
          supervisor: agent.name.clone(),
          reset_point: agent.row.get("resetPoint").and_then(Value::as_i64),
        });

    Box::pin(async move { Ok(found) })
  }

  fn roles(&self) -> BoxFuture<'_, Answer<Vec<Role>>> {
    let roles = self.roles.lock().unwrap().clone();

    Box::pin(async move { Ok(roles) })
  }

  fn repositories(&self) -> BoxFuture<'_, Answer<Vec<Repository>>> {
    let repositories = self.repositories.lock().unwrap().clone();

    Box::pin(async move { Ok(repositories) })
  }

  fn road_answers<'a>(&'a self, supervisor: &'a str) -> BoxFuture<'a, Answer<bool>> {
    let answers = self.roads_answering.lock().unwrap().contains(supervisor);

    Box::pin(async move { Ok(answers) })
  }

  fn typed_line<'a>(&'a self, _supervisor: &'a str) -> BoxFuture<'a, Answer<Option<TypedLine>>> {
    let typed = self.typed.lock().unwrap().clone();

    Box::pin(async move { Ok(typed) })
  }

  fn person_ground<'a>(&'a self, account: i64) -> BoxFuture<'a, Answer<PersonGround>> {
    if let Some(named) = self.grounds.lock().unwrap().get(&account).cloned() {
      return Box::pin(async move {
        Ok(PersonGround {
          account,
          folders: named,
        })
      });
    }
    let workspaces: Vec<String> = self
      .agents
      .lock()
      .unwrap()
      .iter()
      .filter(|agent| agent.row.get("ownerAccount").and_then(Value::as_i64) == Some(account))
      .map(|agent| format!("/workspaces/{}/scratch", agent.name))
      .collect();
    // The stand-in names the home its own way: what the agency really answers is its isolation policy's, and a
    // test of the receiver reads the join, not the naming.
    let mut folders = vec![format!("/isolation/{account}/home")];

    folders.extend(workspaces);

    Box::pin(async move { Ok(PersonGround { account, folders }) })
  }

  fn run_ground<'a>(&'a self, worker: &'a str) -> BoxFuture<'a, Answer<Option<RunGround>>> {
    let run = self.run_grounds.lock().unwrap().get(worker).cloned();

    Box::pin(async move { Ok(run) })
  }

  fn unit_ground(&self, unit: i64) -> BoxFuture<'_, Answer<UnitGround>> {
    let folders: Vec<String> = self
      .agents
      .lock()
      .unwrap()
      .iter()
      .filter(|agent| agent.row.get("ownerUnit").and_then(Value::as_i64) == Some(unit))
      .map(|agent| format!("/workspaces/{}/scratch", agent.name))
      .collect();

    Box::pin(async move { Ok(UnitGround { unit, folders }) })
  }

  fn rest(&self) -> BoxFuture<'_, Answer<Rest>> {
    if *self.rest_unreadable.lock().unwrap() {
      return Box::pin(async move {
        Err(PortFailure::Undecodable {
          url: "http://agency.invalid/rest".to_owned(),
          why: "missing field `resting`".to_owned(),
        })
      });
    }

    let rest = self.rest.lock().unwrap().clone();

    Box::pin(async move { Ok(rest) })
  }

  fn passed_rest(&self) -> BoxFuture<'_, Answer<Passed>> {
    let kind = *self.passed.lock().unwrap();

    Box::pin(async move { Ok(Passed { kind }) })
  }

  fn start<'a>(&'a self, agent: &'a str, scope: Scope) -> BoxFuture<'a, Answer<Session>> {
    if *self.none_standing.lock().unwrap() {
      return Box::pin(async {
        Err(PortFailure::Answered {
          url: "http://agency.invalid/sessions".to_owned(),
          status: 404,
          answer: None,
        })
      });
    }

    let Some(session) = self.standing_session() else {
      return not_asked_agency("a session");
    };

    Box::pin(async move { session.start(agent, scope).await })
  }

  fn send<'a>(&'a self, send: &'a SendAsk) -> BoxFuture<'a, Answer<Delivery>> {
    if let Some(carrier) = self.carrier() {
      return Box::pin(async move { carrier.send(send).await });
    }

    let Some(session) = self.standing_session() else { return not_asked_agency("a send") };

    Box::pin(async move { session.send(send).await })
  }

  fn state<'a>(&'a self, session: &'a str) -> BoxFuture<'a, Answer<SessionState>> {
    if self.is_down() {
      return agency_down("session/state");
    }

    let listed = self.listed.lock().unwrap().clone().unwrap_or_default();

    if let Some((_, state)) = listed.into_iter().find(|(listed, _)| listed.id == session) {
      return Box::pin(async move { Ok(state) });
    }

    let Some(session) = self.standing_session() else {
      return not_asked_agency("a session's state");
    };

    Box::pin(async move { session.state().await })
  }

  fn double_release<'a>(&'a self, owner: &'a str) -> BoxFuture<'a, Answer<()>> {
    self.double_releases.lock().unwrap().push(owner.to_owned());

    Box::pin(async { Ok(()) })
  }

  fn interrupt<'a>(&'a self, _session: &'a str) -> BoxFuture<'a, Answer<()>> {
    not_asked_agency("an interrupt")
  }

  fn fold<'a>(&'a self, session: &'a str) -> BoxFuture<'a, Answer<()>> {
    self.folds.lock().unwrap().push(session.to_owned());
    Box::pin(async { Ok(()) })
  }

  // A session is ended only where a test stands one, as a replaced session is.
  fn end<'a>(&'a self, session: &'a str) -> BoxFuture<'a, Answer<()>> {
    if self.standing_session().is_none() {
      return not_asked_agency("an end");
    }

    self.ends.lock().unwrap().push(session.to_owned());

    Box::pin(async { Ok(()) })
  }

  fn sessions(&self) -> BoxFuture<'_, Answer<Vec<Session>>> {
    if self.is_down() {
      return agency_down("session/list");
    }

    let listed = self.listed.lock().unwrap().clone().unwrap_or_default();

    Box::pin(async move { Ok(listed.into_iter().map(|(session, _)| session).collect()) })
  }

  fn forget_room(&self, chat_id: i64, dry_run: bool) -> BoxFuture<'_, Answer<Forgotten>> {
    self.forgotten.lock().unwrap().push((chat_id, dry_run));

    Box::pin(async {
      Ok(Forgotten {
        gone: json!({ "sessions": 1 }).as_object().unwrap().clone(),
        stayed: vec![],
      })
    })
  }

  fn register_hook<'a>(
    &'a self,
    _point: &'a str,
    _url: &'a str,
    _token: &'a str,
  ) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async { Ok(()) })
  }

  fn run_log<'a>(&'a self, _run: &'a str, _after: Option<i64>) -> BoxFuture<'a, Answer<Vec<RunLine>>> {
    let Some(session) = self.standing_session() else {
      return not_asked_agency("a run's log");
    };

    Box::pin(async move { session.run_log().await })
  }

  fn run(&self, id: i64) -> BoxFuture<'_, Answer<Option<Run>>> {
    let run = self.runs.lock().unwrap().get(&id).map(|started_at| Run {
      started_at: *started_at,
    });

    Box::pin(async move { Ok(run) })
  }

  fn round_runs<'a>(&'a self, round: &'a str) -> BoxFuture<'a, Answer<Vec<i64>>> {
    self.rounds_asked.lock().unwrap().push(round.to_owned());

    // Newest first, as the agency answers.
    Box::pin(async move { Ok(vec![ROUND_RUN, ROUND_RUN - 1]) })
  }

  fn open_runs(&self) -> BoxFuture<'_, Answer<Vec<OpenRun>>> {
    if self.is_down() {
      return agency_down("runs");
    }

    let open = self.open.lock().unwrap().clone();

    Box::pin(async move { Ok(open) })
  }

  fn running_jobs(&self) -> BoxFuture<'_, Answer<Vec<RunningJob>>> {
    if self.is_down() {
      return agency_down("jobs");
    }

    let running = self.running.lock().unwrap().clone();

    Box::pin(async move { Ok(running) })
  }

  fn attach_message(&self, run: i64, message: i64) -> BoxFuture<'_, Answer<()>> {
    self.attached.lock().unwrap().push((run, message));

    Box::pin(async move { Ok(()) })
  }

  fn loads<'a>(&'a self, session: &'a str) -> BoxFuture<'a, Answer<Vec<Load>>> {
    let kept = self.loads.lock().unwrap().get(session).cloned().unwrap_or_default();

    Box::pin(async move { Ok(kept) })
  }

  fn keep_loads<'a>(&'a self, session: &'a str, loads: &'a [Load]) -> BoxFuture<'a, Answer<()>> {
    self.loads.lock().unwrap().insert(session.to_owned(), loads.to_vec());

    Box::pin(async { Ok(()) })
  }

  fn forget_loads<'a>(&'a self, session: &'a str) -> BoxFuture<'a, Answer<()>> {
    self.loads_forgotten.lock().unwrap().push(session.to_owned());
    self.loads.lock().unwrap().remove(session);

    Box::pin(async { Ok(()) })
  }

  fn output<'a>(&'a self, session: &'a str) -> BoxFuture<'a, Answer<Output>> {
    self.output_reads.lock().unwrap().push(session.to_owned());

    if let Some(events) = self.kept_after_output.lock().unwrap().take() {
      *self.kept.lock().unwrap() = events;
    }

    if let Some(carrier) = self.carrier() {
      return Box::pin(async move { carrier.output(session).await });
    }

    if self.output_unreachable.load(Ordering::SeqCst) {
      return Box::pin(async move {
        Err(PortFailure::Transport {
          url: format!("agency/sessions/{session}/output"),
          why: "the agency is not there".to_owned(),
        })
      });
    }

    let read = self
      .outputs
      .lock()
      .unwrap()
      .get(session)
      .cloned()
      .or_else(|| self.standing_session().and_then(|standing| standing.output()));

    Box::pin(async move {
      read.ok_or_else(|| PortFailure::Answered {
        url: format!("http://agency.invalid/sessions/{session}/output"),
        status: 404,
        answer: Some(receiver_ports::WireError {
          code: "unknown-session".to_owned(),
          error: "The session holds no run to read.".to_owned(),
        }),
      })
    })
  }

  fn kept_events(&self, after: Option<i64>) -> BoxFuture<'_, Answer<KeptEvents>> {
    if let Some(carrier) = self.carrier() {
      return Box::pin(async move { carrier.kept_events(after).await });
    }

    let items = self
      .kept
      .lock()
      .unwrap()
      .iter()
      .filter(|event| after.is_none_or(|after| event.id.is_some_and(|id| id > after)))
      .cloned()
      .collect();

    Box::pin(async move { Ok(KeptEvents { items, more: false }) })
  }

  fn events<'a>(&'a self, kinds: &'a [&'a str]) -> BoxFuture<'a, Answer<Events>> {
    if let Some(carrier) = self.carrier() {
      return Box::pin(async move { carrier.events(kinds).await });
    }

    if let Some(streams) = self.streams.lock().unwrap().as_mut() {
      let Some(events) = streams.pop_front() else {
        return agency_down("events");
      };

      return Box::pin(async move {
        let stream: Events = futures_util::stream::iter(events.into_iter().map(Ok)).boxed();

        Ok(stream)
      });
    }

    let Some(session) = self.standing_session() else {
      return not_asked_agency("the events");
    };

    Box::pin(async move { session.events().await })
  }

  fn push<'a>(
    &'a self,
    session: &'a str,
    words: &'a str,
    files: &'a [String],
    answers: &'a [i64],
  ) -> BoxFuture<'a, Answer<Said>> {
    self.pushes.lock().unwrap().push((session.to_owned(), words.to_owned()));
    self.pushed_files.lock().unwrap().push(files.to_vec());
    self.pushed_answers.lock().unwrap().push(answers.to_vec());

    let said = *self.saying.lock().unwrap();
    let held = self.held_pushes.lock().unwrap().clone();
    let gone = *self.run_gone.lock().unwrap();

    Box::pin(async move {
      if let Some(held) = held {
        held.notified().await;
      }

      if gone {
        return Err(PortFailure::Answered {
          url: "agency/session/push".to_owned(),
          status: 404,
          answer: None,
        });
      }

      said.ok_or(PortFailure::Transport {
        url: "agency/session/push".to_owned(),
        why: "the stand-in says nothing".to_owned(),
      })
    })
  }

  fn add_supervisor<'a>(
    &'a self,
    added: &'a NewSupervisor,
  ) -> BoxFuture<'a, Answer<Result<Value, FieldRefusal>>> {
    self.added_rows.lock().unwrap().push(added.clone());

    if let Some(refusal) = self.refusing.lock().unwrap().clone() {
      return Box::pin(async move { Ok(Err(refusal)) });
    }

    let mut row = serde_json::Map::<String, Value>::new();

    row.insert("promptShape".to_owned(), serde_json::json!("pieces"));
    row.insert("seeded".to_owned(), serde_json::json!(false));
    row.insert("windowSeconds".to_owned(), serde_json::json!(180));

    self.agents.lock().unwrap().push(Agent {
      name: added.name.clone(),
      label: Some(added.label.clone()),
      awake: true,
      brain_folder: None,
      row,
    });

    let answer = serde_json::json!({ "supervisor": { "name": added.name }, "brain": "made" });

    Box::pin(async move { Ok(Ok(answer)) })
  }

  fn remove_supervisor<'a>(&'a self, name: &'a str, removal: &'a Removal) -> BoxFuture<'a, Answer<()>> {
    if let Some(code) = self.removal_refused.lock().unwrap().clone() {
      return Box::pin(async move {
        Err(PortFailure::Answered {
          url: "agency/supervisors".to_owned(),
          status: 409,
          answer: Some(WireError {
            code,
            error: "refused".to_owned(),
          }),
        })
      });
    }

    self.removals.lock().unwrap().push((name.to_owned(), removal.clone()));

    let mut held = self.agents.lock().unwrap();

    if let Some(at) = held.iter().position(|one| one.name == name) {
      held.remove(at);
    }

    Box::pin(async { Ok(()) })
  }

  fn reset_supervisor<'a>(&'a self, name: &'a str, reset: &'a Value) -> BoxFuture<'a, Answer<Value>> {
    self.resets.lock().unwrap().push((name.to_owned(), reset.clone()));

    let answer = serde_json::json!({ "agent": name, "rows": [] });

    Box::pin(async move { Ok(answer) })
  }
}

/// bmo-job: the questions of its jobs that wait in a room, the items it holds open and every answer it was asked
/// to settle.
pub struct StandInJob {
  pub open: Mutex<BTreeMap<i64, Vec<OpenQuestion>>>,
  pub settled: Mutex<Vec<Chosen>>,
  pub talked: Mutex<Vec<Talked>>,
  pub talk_refusal: Mutex<Option<String>>,
  pub moved: Mutex<Vec<Moved>>,
  pub items: Mutex<Vec<ItemRow>>,
}

impl StandInJob {
  pub fn new() -> Self {
    StandInJob {
      open: Mutex::default(),
      settled: Mutex::default(),
      talked: Mutex::default(),
      talk_refusal: Mutex::default(),
      moved: Mutex::default(),
      items: Mutex::default(),
    }
  }

  /// The open items bmo-job holds, as it keeps them.
  pub fn filing(&self, items: Vec<ItemRow>) {
    *self.items.lock().unwrap() = items.clone();
  }

  pub fn asking(&self, chat_id: i64, question: OpenQuestion) {
    self.open.lock().unwrap().insert(chat_id, [question].to_vec());
  }

  pub fn settled(&self) -> Vec<Chosen> {
    self.settled.lock().unwrap().clone()
  }

  /// Every later talk refused with the code given, as bmo-job refuses one; none written.
  pub fn refusing_talk(&self, code: &str) {
    *self.talk_refusal.lock().unwrap() = Some(code.to_owned());
  }

  pub fn talked(&self) -> Vec<Talked> {
    self.talked.lock().unwrap().clone()
  }

  pub fn moved(&self) -> Vec<Moved> {
    self.moved.lock().unwrap().clone()
  }
}

fn not_asked_job<T>(what: &str) -> BoxFuture<'_, Answer<T>> {
  panic!("a stand-in bmo-job was asked {what}, which no test sets")
}

impl Job for StandInJob {
  fn holdings(&self, _chat_id: i64) -> BoxFuture<'_, Answer<Vec<RoomHolding>>> {
    not_asked_job("a room's holdings")
  }

  fn items(&self) -> BoxFuture<'_, Answer<Vec<ItemRow>>> {
    Box::pin(async { Ok(self.items.lock().unwrap().clone()) })
  }

  fn open_questions(&self, chat_id: i64) -> BoxFuture<'_, Answer<Vec<OpenQuestion>>> {
    let open = self.open.lock().unwrap().get(&chat_id).cloned().unwrap_or_default();

    Box::pin(async move { Ok(open) })
  }

  fn settle<'a>(&'a self, chosen: &'a Chosen) -> BoxFuture<'a, Answer<()>> {
    self.settled.lock().unwrap().push(chosen.clone());

    Box::pin(async move { Ok(()) })
  }

  fn talk<'a>(&'a self, talked: &'a Talked) -> BoxFuture<'a, Answer<()>> {
    if let Some(code) = self.talk_refusal.lock().unwrap().clone() {
      return Box::pin(async move {
        Err(PortFailure::Answered {
          url: "http://job.test/question-talk".into(),
          status: 409,
          answer: Some(WireError {
            code,
            error: "The question refused the talk.".into(),
          }),
        })
      });
    }

    self.talked.lock().unwrap().push(talked.clone());

    Box::pin(async move { Ok(()) })
  }

  fn queue_moved<'a>(&'a self, moved: Option<&'a str>) -> BoxFuture<'a, Answer<()>> {
    self.moved.lock().unwrap().push(Moved {
      detail: moved.map(str::to_owned),
    });

    Box::pin(async move { Ok(()) })
  }
}

/// What the conversations were handed: each agent, its room and message, the files ahead of it, whether the
/// ground opens the room's window and whether the message was read through somebody else's account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handed {
  pub agent: String,
  pub chat_id: i64,
  pub message_id: i64,
  pub files: Vec<i64>,
  pub opens_window: bool,
  pub read_through: Option<bool>,
}

/// What a round's own `say` put into a room: the agent that said it, the room its round works in, the room the
/// words went into, the words, the message they answer, the road they went on and whether they went said aloud.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaidWords {
  pub agent: String,
  pub round_chat: i64,
  pub chat_id: i64,
  pub words: String,
  pub reply_to: Option<i64>,
  pub via: Option<String>,
  pub spoken: bool,
}

/// The conversations, keeping every round they were handed and opening the room's window where asked, as the
/// conversations of a room do.
/// Every agent's round stands as working in every room, so a send asked as an agent's round is carried as its
/// own, unless the test lets the rounds stand idle.
pub struct Taken {
  db: DatabaseConnection,
  handed: Mutex<Vec<Handed>>,
  said: Mutex<Vec<SaidWords>>,
  next: std::sync::atomic::AtomicI64,
  idle: std::sync::atomic::AtomicBool,
  answering: Mutex<Option<Answering>>,
  heard: Mutex<(i64, Vec<HeardMessage>)>,
  room_lane: std::sync::atomic::AtomicBool,
  working: Mutex<std::collections::BTreeSet<i64>>,
}

impl Taken {
  pub fn new(db: DatabaseConnection) -> Self {
    Taken {
      db,
      handed: Mutex::default(),
      said: Mutex::default(),
      next: std::sync::atomic::AtomicI64::new(1),
      idle: std::sync::atomic::AtomicBool::new(false),
      answering: Mutex::default(),
      heard: Mutex::default(),
      room_lane: std::sync::atomic::AtomicBool::new(false),
      working: Mutex::default(),
    }
  }

  /// Whether a round stands in the room, so it is not at rest.
  pub fn working_in(&self, room: i64, working: bool) {
    let mut rooms = self.working.lock().unwrap();

    if working {
      rooms.insert(room);
    } else {
      rooms.remove(&room);
    }
  }

  /// Every word a round's own `say` put into a room, in order.
  pub fn says(&self) -> Vec<SaidWords> {
    self.said.lock().unwrap().clone()
  }

  /// Whether a room's own program of every agent carries a round now.
  pub fn room_lane_carrying(&self, carrying: bool) {
    self.room_lane.store(carrying, std::sync::atomic::Ordering::SeqCst);
  }

  /// The round every agent carries now, as its record of it reads: none where no round is carried.
  pub fn carrying(&self, answering: Option<Answering>) {
    *self.answering.lock().unwrap() = answering;
  }

  /// The people's messages every agent's round answering in `room` holds.
  pub fn hearing(&self, room: i64, messages: Vec<HeardMessage>) {
    *self.heard.lock().unwrap() = (room, messages);
  }

  pub fn handed(&self) -> Vec<Handed> {
    self.handed.lock().unwrap().clone()
  }

  /// No agent's round works anywhere from now on.
  pub fn standing_idle(&self) {
    self.idle.store(true, std::sync::atomic::Ordering::SeqCst);
  }
}

impl Runner for Taken {
  fn hand<'a>(
    &'a self,
    agent: &'a str,
    files: &'a [Inbound],
    message: &'a Inbound,
    _room: Room,
    opens_window: bool,
    _window_only: bool,
  ) -> BoxFuture<'a, bool> {
    self.handed.lock().unwrap().push(Handed {
      agent: agent.to_owned(),
      chat_id: message.chat_id,
      message_id: message.message_id,
      files: files.iter().map(|file| file.message_id).collect(),
      opens_window,
      read_through: message.via_reader,
    });

    Box::pin(async move {
      if opens_window {
        let until = bmo_receiver::now_ms() + WINDOW * 1_000;

        bmo_receiver::receiver::wake::agents::open_window(&self.db, message.chat_id, agent, until)
          .await
          .ok();
      }

      true
    })
  }

  fn forget(&self, _chat_id: i64) -> BoxFuture<'_, ()> {
    Box::pin(async {})
  }

  fn at_rest(&self, chat_id: i64) -> bool {
    !self.working.lock().unwrap().contains(&chat_id)
  }

  fn in_round(&self, _agent: &str, _chat_id: i64) -> bool {
    !self.idle.load(std::sync::atomic::Ordering::SeqCst)
  }

  fn say<'a>(
    &'a self,
    agent: &'a str,
    round_chat: i64,
    chat_id: i64,
    said: bmo_receiver::chat::conversation::Saying,
  ) -> BoxFuture<'a, Result<bmo_receiver::chat::conversation::Sent, String>> {
    let words = said.words.clone();
    let reply_to = said.reply_to;
    let via = said.via.clone();
    let spoken = said.spoken.is_some();
    let message_id = self.next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);

    self.said.lock().unwrap().push(SaidWords {
      agent: agent.to_owned(),
      round_chat,
      chat_id,
      words: words.clone(),
      reply_to,
      via,
      spoken,
    });

    Box::pin(async move {
      Ok(bmo_receiver::chat::conversation::Sent {
        message_id,
        text: words,
      })
    })
  }

  fn answering(&self, _agent: &str) -> Option<Answering> {
    self.answering.lock().unwrap().clone()
  }

  fn heard(&self, _agent: &str, room: i64) -> Vec<HeardMessage> {
    let heard = self.heard.lock().unwrap();

    if heard.0 == room { heard.1.clone() } else { Vec::new() }
  }

  fn room_lane_answering(&self, _agent: &str) -> bool {
    self.room_lane.load(std::sync::atomic::Ordering::SeqCst)
  }
}

/// One learning the stand-in voice engine was asked: the key, the talk, the utterances and the consent.
pub type Learned = (String, String, Vec<u64>, Option<String>);

/// The voice engine, keeping every briefing it was handed and answering a line's briefings from them, each in the
/// state the test gives it, else in the state the test sets for all; a stop ends every briefing of its kind not yet
/// ended, once the stops the test makes fail have failed. A briefing is taken only once the test lets go of `taking`.
pub struct StandInVoice {
  /// What it hears in every recording, none where it cannot be reached.
  pub hearing: Mutex<Option<receiver_ports::voice::Heard>>,
  /// Every recording it was handed to hear and the language named for it, in order.
  pub recordings: Mutex<Vec<(Vec<u8>, Option<String>)>>,
  /// The talk each recording was heard under, in the order heard.
  pub talks: Mutex<Vec<Option<String>>>,
  /// Every learning asked, in order.
  pub learnings: Mutex<Vec<Learned>>,
  /// The prints it keeps, each by its key as the seconds it holds and when its person consented.
  pub prints: Mutex<BTreeMap<String, (f64, i64)>>,
  /// Every correction asked, in order, as the words heard and those meant.
  pub corrections: Mutex<Vec<(String, String)>>,
  /// Set by a test, a learning of more than one utterance is refused as one the talk let go.
  pub letting_go: AtomicBool,
  pub briefed: Mutex<Vec<NewBriefing>>,
  /// Every line put to the engine's check, in order.
  pub converted: Mutex<Vec<NewConversion>>,
  /// The sentence the engine's check refuses with, where the test has it refuse.
  pub refusing: Mutex<Option<String>>,
  pub state: Mutex<String>,
  /// The state of each briefing the test or a stop gave one of its own, by its id.
  pub states: Mutex<BTreeMap<i64, String>>,
  /// Held by a test, every briefing handed over waits for it to be let go before it is taken.
  pub taking: tokio::sync::RwLock<()>,
  /// How many briefings were handed over, taken or still waiting on `taking`.
  pub handed: AtomicUsize,
  /// How many stops still fail before one is taken.
  pub failing_stops: Mutex<usize>,
  /// Every stop asked, in order, each with whether it was taken.
  pub stops: Mutex<Vec<bool>>,
  /// Every line named, as the briefing and the message it went out as.
  pub lines: Mutex<Vec<(i64, i64)>>,
}

/// The sound the stand-in engine answers for a done briefing: the start of an Ogg stream and the briefing's id.
pub fn stand_in_sound(briefing_id: i64) -> Vec<u8> {
  format!("OggS briefing {briefing_id}").into_bytes()
}

impl StandInVoice {
  pub fn new() -> Self {
    Self {
      hearing: Mutex::default(),
      recordings: Mutex::default(),
      talks: Mutex::default(),
      learnings: Mutex::default(),
      corrections: Mutex::default(),
      letting_go: AtomicBool::default(),
      prints: Mutex::default(),
      briefed: Mutex::default(),
      converted: Mutex::default(),
      refusing: Mutex::default(),
      state: Mutex::new("waiting".to_owned()),
      states: Mutex::default(),
      taking: tokio::sync::RwLock::default(),
      handed: AtomicUsize::default(),
      failing_stops: Mutex::default(),
      stops: Mutex::default(),
      lines: Mutex::default(),
    }
  }

  /// Every line named, as the briefing and the message it went out as.
  pub fn lines(&self) -> Vec<(i64, i64)> {
    self.lines.lock().unwrap().clone()
  }

  /// Every line put to the engine's check, in order.
  pub fn converted(&self) -> Vec<NewConversion> {
    self.converted.lock().unwrap().clone()
  }

  /// Every briefing taken, in order.
  pub fn briefed(&self) -> Vec<NewBriefing> {
    self.briefed.lock().unwrap().clone()
  }

  /// Where the briefing `id` stands: its own state where it has one, else the state set for all.
  pub fn state_of(&self, id: i64) -> String {
    let own = self.states.lock().unwrap().get(&id).cloned();

    own.unwrap_or_else(|| self.state.lock().unwrap().clone())
  }

  /// Every stop asked, in order, each with whether it was taken.
  pub fn stops(&self) -> Vec<bool> {
    self.stops.lock().unwrap().clone()
  }
}

/// The brain stand-in's number for every agent's one brain.
pub const BRAIN: i64 = 9;

/// The brain as a test sets it: every agent's brain is `BRAIN`, whether a consolidation is due is what the test
/// says, and every fold reported is kept, by the brain and the session key. It keeps people only once a test says
/// what it holds of them: what it holds of each person by key, and whom each memory is about.
pub struct StandInBrain {
  pub due: Mutex<bool>,
  pub folds: Mutex<Vec<(i64, String)>>,
  pub people: Mutex<Option<HashMap<String, Known>>>,
  pub about: Mutex<HashMap<i64, Vec<String>>>,
  pub joins: Mutex<Vec<Vec<String>>>,
  /// Every voice link written: the agent, the person's key, the print's key and the fact.
  pub voice_links: Mutex<Vec<(String, String, String, String)>>,
  /// Every voice link ended: the agent and the print's key.
  pub voice_unlinks: Mutex<Vec<(String, String)>>,
  /// Every name written for a person first heard by voice: the person's key and the name.
  pub voice_names: Mutex<Vec<(String, String)>>,
}

impl StandInBrain {
  pub fn new() -> Self {
    Self {
      due: Mutex::new(false),
      folds: Mutex::default(),
      people: Mutex::default(),
      about: Mutex::default(),
      joins: Mutex::default(),
      voice_links: Mutex::default(),
      voice_names: Mutex::default(),
      voice_unlinks: Mutex::default(),
    }
  }

  /// From now on it keeps people, holding what `known` names of each and nothing of anyone else.
  pub fn knowing(&self, known: &[(&str, Known)]) {
    let held = known.iter().map(|(key, known)| ((*key).to_owned(), *known)).collect();

    *self.people.lock().unwrap() = Some(held);
  }

  /// Every join of a person's keys told since the last call, in order, the keys after the first sorted.
  pub fn joins(&self) -> Vec<Vec<String>> {
    let mut joins = std::mem::take(&mut *self.joins.lock().unwrap());

    joins.iter_mut().for_each(|keys| keys[1..].sort());
    joins
  }

  /// Every fold reported, in order.
  pub fn folds(&self) -> Vec<(i64, String)> {
    self.folds.lock().unwrap().clone()
  }
}

impl BrainUnit for StandInBrain {
  fn link_voice<'a>(
    &'a self,
    agent: &'a str,
    person: &'a str,
    print_key: &'a str,
    text: &'a str,
  ) -> BoxFuture<'a, Answer<()>> {
    self.voice_links.lock().unwrap().push((
      agent.to_owned(),
      person.to_owned(),
      print_key.to_owned(),
      text.to_owned(),
    ));

    Box::pin(async { Ok(()) })
  }

  fn unlink_voice<'a>(&'a self, agent: &'a str, print_key: &'a str) -> BoxFuture<'a, Answer<()>> {
    self.voice_unlinks.lock().unwrap().push((agent.to_owned(), print_key.to_owned()));

    Box::pin(async { Ok(()) })
  }

  fn name_person<'a>(
    &'a self,
    _agent: &'a str,
    person: &'a str,
    _print_key: &'a str,
    name: &'a str,
  ) -> BoxFuture<'a, Answer<()>> {
    self.voice_names.lock().unwrap().push((person.to_owned(), name.to_owned()));

    Box::pin(async { Ok(()) })
  }

  fn due<'a>(&'a self, _agent: &'a str) -> BoxFuture<'a, Answer<Option<bool>>> {
    let due = *self.due.lock().unwrap();

    Box::pin(async move { Ok(Some(due)) })
  }

  fn fold<'a>(&'a self, _agent: &'a str, session_key: &'a str) -> BoxFuture<'a, Answer<Option<i64>>> {
    self.folds.lock().unwrap().push((BRAIN, session_key.to_owned()));

    Box::pin(async { Ok(Some(0)) })
  }

  fn person<'a>(&'a self, _agent: &'a str, key: &'a str) -> BoxFuture<'a, Answer<Option<Known>>> {
    let known = self
      .people
      .lock()
      .unwrap()
      .as_ref()
      .map(|people| people.get(key).copied().unwrap_or_default());

    Box::pin(async move { Ok(known) })
  }

  fn people_of<'a>(
    &'a self,
    _agent: &'a str,
    memories: &'a [i64],
  ) -> BoxFuture<'a, Answer<Option<Vec<String>>>> {
    let about = self.about.lock().unwrap();
    let people = memories.iter().flat_map(|id| about.get(id).cloned().unwrap_or_default()).collect();

    Box::pin(async move { Ok(Some(people)) })
  }

  fn join_person<'a>(&'a self, keys: &'a [String]) -> BoxFuture<'a, Answer<Joined>> {
    self.joins.lock().unwrap().push(keys.to_vec());

    Box::pin(async { Ok(Joined::default()) })
  }
}

/// The listening tool as a test sets it: what it hears, or the reason it does not, and every path it was handed.
pub struct StandInHearing {
  answer: Mutex<Option<Result<HearingHeard, String>>>,
  pub asked: Mutex<Vec<PathBuf>>,
}

impl StandInHearing {
  pub fn new() -> Self {
    Self {
      answer: Mutex::new(Some(Ok(HearingHeard {
        transcript: "a voice note".to_owned(),
        language: "en".to_owned(),
        seconds: Some(1.0),
      }))),
      asked: Mutex::default(),
    }
  }

  /// What the next recording is heard as.
  pub fn saying(&self, transcript: &str, seconds: Option<f64>) {
    *self.answer.lock().unwrap() = Some(Ok(HearingHeard {
      transcript: transcript.to_owned(),
      language: "en".to_owned(),
      seconds,
    }));
  }

  /// The next recording it cannot hear, and why.
  pub fn failing(&self, why: &str) {
    *self.answer.lock().unwrap() = Some(Err(why.to_owned()));
  }

  /// Every recording path it was handed, in order.
  pub fn asked(&self) -> Vec<PathBuf> {
    self.asked.lock().unwrap().clone()
  }
}

impl Hearing for StandInHearing {
  fn transcribe<'a>(&'a self, path: &'a Path) -> BoxFuture<'a, Answer<HearingHeard>> {
    self.asked.lock().unwrap().push(path.to_path_buf());

    let answer = self.answer.lock().unwrap().clone();

    Box::pin(async move {
      match answer {
        Some(Ok(heard)) => Ok(heard),
        Some(Err(why)) => Err(PortFailure::Transport {
          url: "http://tool-host/tool-calls".to_owned(),
          why,
        }),
        None => Err(PortFailure::Transport {
          url: "http://tool-host/tool-calls".to_owned(),
          why: "the stand-in hearing was given no answer".to_owned(),
        }),
      }
    })
  }
}

impl VoiceEngine for StandInVoice {
  fn correct_hearing<'a>(&'a self, heard: &'a str, meant: &'a str) -> BoxFuture<'a, Answer<()>> {
    self.corrections.lock().unwrap().push((heard.to_owned(), meant.to_owned()));

    Box::pin(async { Ok(()) })
  }

  fn hear<'a>(
    &'a self,
    wav: Vec<u8>,
    language: Option<&'a str>,
    talk: Option<&'a str>,
  ) -> BoxFuture<'a, Answer<receiver_ports::voice::Heard>> {
    self.recordings.lock().unwrap().push((wav, language.map(str::to_owned)));
    self.talks.lock().unwrap().push(talk.map(str::to_owned));

    let heard = self.hearing.lock().unwrap().clone();

    Box::pin(async move {
      heard.ok_or_else(|| PortFailure::Transport {
        url: "http://voice/hearings".to_owned(),
        why: "the stand-in engine hears nothing".to_owned(),
      })
    })
  }

  fn learn<'a>(
    &'a self,
    key: &'a str,
    talk: &'a str,
    utterances: &'a [u64],
    consent: Option<&'a str>,
  ) -> BoxFuture<'a, Answer<()>> {
    self.learnings.lock().unwrap().push((
      key.to_owned(),
      talk.to_owned(),
      utterances.to_vec(),
      consent.map(str::to_owned),
    ));

    let gone = utterances.len() > 1 && self.letting_go.load(Ordering::SeqCst);

    Box::pin(async move {
      if !gone {
        return Ok(());
      }

      Err(PortFailure::Answered {
        url: "http://voice/voiceprints".to_owned(),
        status: 404,
        answer: Some(WireError {
          code: "not-found".to_owned(),
          error: "the talk keeps no such utterance".to_owned(),
        }),
      })
    })
  }

  fn print<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Answer<Option<Print>>> {
    let print = self.prints.lock().unwrap().get(key).map(|&(seconds, consented_at)| Print {
      seconds,
      consented_at,
    });

    Box::pin(async move { Ok(print) })
  }

  fn delete_print<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Answer<()>> {
    self.prints.lock().unwrap().remove(key);

    Box::pin(async { Ok(()) })
  }

  fn convert<'a>(&'a self, conversion: &'a NewConversion) -> BoxFuture<'a, Answer<Conversion>> {
    Box::pin(async move {
      self.converted.lock().unwrap().push(conversion.clone());

      match self.refusing.lock().unwrap().clone() {
        Some(sentence) => Err(PortFailure::Answered {
          url: "http://voice/spoken-conversions".to_owned(),
          status: 422,
          answer: Some(WireError {
            code: "unconverted-run".to_owned(),
            error: sentence,
          }),
        }),
        None => Ok(Conversion {
          spoken: conversion.spoken.clone(),
        }),
      }
    })
  }

  fn brief<'a>(&'a self, briefing: &'a NewBriefing) -> BoxFuture<'a, Answer<Briefing>> {
    Box::pin(async move {
      self.handed.fetch_add(1, Ordering::SeqCst);

      let _taking = self.taking.read().await;
      let mut briefed = self.briefed.lock().unwrap();

      // A key it has taken before answers with that briefing, as the engine does.
      let taken = briefing
        .key
        .as_ref()
        .and_then(|key| briefed.iter().position(|one| one.key.as_ref() == Some(key)));
      let at = taken.unwrap_or_else(|| {
        briefed.push(briefing.clone());
        briefed.len() - 1
      });
      let id = at as i64 + 1;

      Ok(Briefing {
        id,
        kind: briefed[at].kind.clone(),
        state: "waiting".to_owned(),
        synthesis_id: Some(id),
      })
    })
  }

  fn of_line<'a>(
    &'a self,
    chat_id: i64,
    message_id: i64,
    kind: &'a str,
  ) -> BoxFuture<'a, Answer<Vec<Briefing>>> {
    Box::pin(async move {
      let briefed = self.briefed().into_iter();

      Ok(
        briefed
          .enumerate()
          .rev()
          .filter(|(_, one)| {
            one.chat_id == chat_id && one.message_id == Some(message_id) && one.kind == kind
          })
          .map(|(at, one)| Briefing {
            id: at as i64 + 1,
            kind: one.kind,
            state: self.state_of(at as i64 + 1),
            synthesis_id: Some(at as i64 + 1),
          })
          .collect(),
      )
    })
  }

  fn stop_kind<'a>(&'a self, kind: &'a str) -> BoxFuture<'a, Answer<Vec<Briefing>>> {
    Box::pin(async move {
      let mut failing = self.failing_stops.lock().unwrap();

      if *failing > 0 {
        *failing -= 1;
        self.stops.lock().unwrap().push(false);

        return Err(PortFailure::Transport {
          url: "http://voice/briefings/stop".to_owned(),
          why: "the stand-in engine fails this stop".to_owned(),
        });
      }

      drop(failing);
      self.stops.lock().unwrap().push(true);

      let stopped: Vec<Briefing> = self
        .briefed()
        .into_iter()
        .enumerate()
        .map(|(at, one)| Briefing {
          id: at as i64 + 1,
          kind: one.kind,
          state: self.state_of(at as i64 + 1),
          synthesis_id: Some(at as i64 + 1),
        })
        .filter(|one| one.kind == kind && ["waiting", "speaking"].contains(&one.state.as_str()))
        .map(|one| Briefing {
          state: "stopped".to_owned(),
          ..one
        })
        .collect();
      let mut states = self.states.lock().unwrap();

      for one in &stopped {
        states.insert(one.id, one.state.clone());
      }

      Ok(stopped)
    })
  }

  fn stop_in<'a>(&'a self, chat_id: i64, kind: &'a str) -> BoxFuture<'a, Answer<Vec<Briefing>>> {
    Box::pin(async move {
      self.stops.lock().unwrap().push(true);

      let stopped: Vec<Briefing> = self
        .briefed()
        .into_iter()
        .enumerate()
        .filter(|(at, one)| {
          one.chat_id == chat_id
            && one.kind == kind
            && ["waiting", "speaking"].contains(&self.state_of(*at as i64 + 1).as_str())
        })
        .map(|(at, one)| Briefing {
          id: at as i64 + 1,
          kind: one.kind,
          state: "stopped".to_owned(),
          synthesis_id: Some(at as i64 + 1),
        })
        .collect();
      let mut states = self.states.lock().unwrap();

      for one in &stopped {
        states.insert(one.id, one.state.clone());
      }

      Ok(stopped)
    })
  }

  fn briefing(&self, briefing_id: i64) -> BoxFuture<'_, Answer<Briefing>> {
    Box::pin(async move {
      let kind = self
        .briefed()
        .get(briefing_id as usize - 1)
        .map(|one| one.kind.clone())
        .unwrap_or_default();

      Ok(Briefing {
        id: briefing_id,
        kind,
        state: self.state_of(briefing_id),
        synthesis_id: Some(briefing_id),
      })
    })
  }

  fn sound(&self, briefing_id: i64) -> BoxFuture<'_, Answer<Vec<u8>>> {
    Box::pin(async move { Ok(stand_in_sound(briefing_id)) })
  }

  fn name_line(&self, briefing_id: i64, message_id: i64) -> BoxFuture<'_, Answer<Briefing>> {
    Box::pin(async move {
      self.lines.lock().unwrap().push((briefing_id, message_id));

      self.briefing(briefing_id).await
    })
  }
}

/// The declared holders, each answering what a test sets for its address and keeping every address asked.
#[derive(Default)]
pub struct StandInHolders {
  pub held: Mutex<HashMap<String, Vec<Holding>>>,
  pub asked: Mutex<Vec<(String, i64)>>,
}

impl StandInHolders {
  /// The holder at `address` keeping `held` of every room it is asked about.
  pub fn holds(&self, address: &str, held: Vec<Holding>) {
    self.held.lock().unwrap().insert(address.to_owned(), held);
  }
}

impl Holders for StandInHolders {
  fn holdings<'a>(&'a self, address: &'a str, room: i64) -> BoxFuture<'a, Answer<Vec<Holding>>> {
    self.asked.lock().unwrap().push((address.to_owned(), room));
    let held = self.held.lock().unwrap().get(address).cloned().unwrap_or_default();

    Box::pin(async move { Ok(held) })
  }
}

/// The units told of a moved room, each telling taken and kept but where a test has the unit refuse it, and the
/// rows a test has the units told of none hold.
#[derive(Default)]
pub struct StandInFollowers {
  pub told: Mutex<Vec<(String, MovedRoom)>>,
  pub refusing: Mutex<Vec<String>>,
  pub elsewhere: Mutex<Vec<HeldBy>>,
}

impl Followers for StandInFollowers {
  fn units(&self) -> Vec<String> {
    vec!["unit-a".to_owned(), "unit-b".to_owned()]
  }

  fn tell<'a>(&'a self, unit: &'a str, room: &'a MovedRoom) -> BoxFuture<'a, Answer<MovedRows>> {
    let refused = self.refusing.lock().unwrap().iter().any(|one| one == unit);

    if !refused {
      self.told.lock().unwrap().push((unit.to_owned(), room.clone()));
    }

    Box::pin(async move {
      match refused {
        true => Err(PortFailure::Answered {
          url: unit.to_owned(),
          status: 409,
          answer: None,
        }),
        false => Ok(MovedRows::default()),
      }
    })
  }
}

impl Elsewhere for StandInFollowers {
  fn held(&self, _room: i64) -> BoxFuture<'_, Result<Vec<HeldBy>, String>> {
    let held = self.elsewhere.lock().unwrap().clone();

    Box::pin(async move { Ok(held) })
  }
}

/// The cache warmer, keeping what the receiver registered and reported.
pub struct StandInWarmer {
  pub registered: Mutex<Vec<(String, String)>>,
  pub targets: Mutex<Vec<(String, Target)>>,
  pub uses: Mutex<Vec<(String, String, Used)>>,
}

impl StandInWarmer {
  pub fn new() -> Self {
    Self {
      registered: Mutex::default(),
      targets: Mutex::default(),
      uses: Mutex::default(),
    }
  }

  /// The consumer registrations, each by its name and hook URL.
  pub fn hooks(&self) -> Vec<(String, String)> {
    self.registered.lock().unwrap().clone()
  }

  /// The targets registered, each by its name and declaration.
  pub fn targets(&self) -> Vec<(String, Target)> {
    self.targets.lock().unwrap().clone()
  }

  /// Each use reported, in order.
  pub fn used(&self) -> Vec<(String, String, Used)> {
    self.uses.lock().unwrap().clone()
  }
}

impl Warmer for StandInWarmer {
  fn register<'a>(&'a self, consumer: &'a str, hook_url: &'a str) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async {
      self.registered.lock().unwrap().push((consumer.to_owned(), hook_url.to_owned()));

      Ok(())
    })
  }

  fn target<'a>(
    &'a self,
    _consumer: &'a str,
    target: &'a str,
    declared: &'a Target,
  ) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async {
      self.targets.lock().unwrap().push((target.to_owned(), declared.clone()));

      Ok(())
    })
  }

  fn used<'a>(&'a self, consumer: &'a str, target: &'a str, used: Used) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async move {
      self.uses.lock().unwrap().push((consumer.to_owned(), target.to_owned(), used));

      Ok(())
    })
  }
}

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
  pub warmer: Arc<StandInWarmer>,
  pub voice: Arc<StandInVoice>,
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

  /// Why each round that sent nothing says it sent nothing, in the order the rounds ended: the `detail` of each
  /// `skipped` judgement the gate was handed, and of each `skipped` event the stream was told.
  pub fn silences(&self) -> (Vec<Option<String>>, Vec<Option<String>>) {
    let judged = self
      .gate
      .judged
      .lock()
      .unwrap()
      .iter()
      .filter(|judgement| judgement.gate_name == "skipped")
      .map(|judgement| judgement.detail.clone())
      .collect();
    let told = self
      .heard
      .events("skipped")
      .iter()
      .map(|event| event["detail"].as_str().map(str::to_owned))
      .collect();

    (judged, told)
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
  let heard = Arc::new(Heard::default());
  let waking = Arc::new(WakeStandIn::default());
  let gate = Arc::new(StandInGate::default());
  let web = Arc::new(StandInWeb::new());
  let agency = Arc::new(StandInAgency::new());
  let job = Arc::new(StandInJob::new());
  let taken = Arc::new(Taken::new(db.clone()));
  let warmer = Arc::new(StandInWarmer::new());
  let voice = Arc::new(StandInVoice::new());
  let hearing = Arc::new(StandInHearing::new());
  let brain = Arc::new(StandInBrain::new());
  let holders = Arc::new(StandInHolders::default());
  let followers = Arc::new(StandInFollowers::default());
  let services = ChatServices::of(chats.into_iter().map(|chat| (chat.key.clone(), chat as Arc<dyn Chat>)));
  let units = Units {
    roads: Roads::new(services),
    agency: agency.clone(),
    gate: gate.clone(),
    job: job.clone(),
    web: web.clone(),
    warmer: warmer.clone(),
    voice: Some(voice.clone()),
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
    warmer,
    voice,
    hearing,
    brain,
    holders,
    followers,
  }
}

// A send as a chat service receives it: a file the receiver hands over from its disk arrives as its bytes, read
// as the send crosses, so a test reads what went whatever became of the file after; where it stood is noted in
// `streamed`.
async fn crossed(request: &ChatSendRequest, streamed: &Mutex<Vec<PathBuf>>) -> ChatSendRequest {
  async fn bytes(body: &mut FileBody, streamed: &Mutex<Vec<PathBuf>>) {
    if let FileBody::Stored(stored) = body {
      streamed.lock().unwrap().push(stored.path().to_path_buf());
      *body = body.read().await.expect("a stored file is readable as it is sent").into();
    }
  }

  let mut crossed = request.clone();

  match &mut crossed.send {
    ChatSend::Document { bytes: body, .. } => bytes(body, streamed).await,
    ChatSend::Audio { audio, .. } | ChatSend::Voice { audio, .. } => bytes(audio, streamed).await,
    ChatSend::Album { items, .. } => {
      for item in items {
        if let AlbumItem::File(file) = item {
          bytes(&mut file.bytes, streamed).await;
        }
      }
    }
    _ => {}
  }

  crossed
}
