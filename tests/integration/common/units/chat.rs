//! The stand-in for the chat services.

use super::*;

/// The keys of the stand-in chat services the tests stand, on each of which the default answerer holds the
/// service's own account.
pub const STAND_IN_ROADS: &[&str] =
  &["road-a", "road-b", "road-c", "road-d", "road-down", "chat-a", "kakaotalk"];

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
  /// The kinds of send it answers it is not ready for, until a test lets them go.
  pub unready_for: Mutex<Vec<ChatVerb>>,
  /// The refusal every send is answered with, where a test set one: its status and its code, none for an answer
  /// that carries no error shape.
  sends_refused: Mutex<Option<(u16, Option<bmo_chat_client::ErrorCode>)>>,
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
  /// The room it goes quiet at a question of, and how many questions of it it answers before that.
  pub quiets_at: Mutex<Option<(i64, usize)>>,
  /// The rooms of its own it no longer holds, as one its account was put out of.
  pub left: Mutex<BTreeSet<i64>>,
  /// Whether it takes, from a test's word on and until its next, the question of what it declares, and of whose
  /// one-to-one a room of its own is, and never answers it.
  pub declaration_hushed: std::sync::atomic::AtomicBool,
  pub private_rooms_hushed: std::sync::atomic::AtomicBool,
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
  // The hold on the next send, and the failure it ends in where it is not taken.
  held_send: Mutex<Option<(Arc<tokio::sync::Notify>, Option<ClientFailure>)>>,
  holding_send: Mutex<bool>,
  // The receiving side it asks about a room before it answers what it says of that room, where one is given.
  asking_back: Mutex<Option<Arc<dyn ChatReceiver>>>,
}

// A send standing held, told so until it is let go or its caller drops it.
struct Holding<'a>(&'a Mutex<bool>);

impl<'a> Holding<'a> {
  fn of(told: &'a Mutex<bool>) -> Self {
    *told.lock().unwrap() = true;

    Holding(told)
  }
}

impl Drop for Holding<'_> {
  fn drop(&mut self) {
    *self.0.lock().unwrap() = false;
  }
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

  /// From now on it answers `questions` more of the room, and goes quiet at the next as `hush` quiets it.
  pub fn hush_after(&self, room: i64, questions: usize) {
    *self.quiets_at.lock().unwrap() = Some((room, questions));
  }

  /// From now on it answers every question of a room, and every listing, again.
  pub fn unhush(&self) {
    *self.quiets_at.lock().unwrap() = None;
    self.hushed.store(false, Ordering::SeqCst);
  }

  /// From now on it answers that it does not hold the room.
  pub fn leaving(&self, room: i64) {
    self.left.lock().unwrap().insert(room);
  }

  /// Whether, from now on, it takes the question of what it declares and answers it not.
  pub fn hush_declaration(&self, hushed: bool) {
    self.declaration_hushed.store(hushed, Ordering::SeqCst);
  }

  /// Whether, from now on, it takes the question of a person's one-to-one and answers it not.
  pub fn hush_private_rooms(&self, hushed: bool) {
    self.private_rooms_hushed.store(hushed, Ordering::SeqCst);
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

  /// From now on every send is answered with this status, and this code where one is given.
  pub fn refusing_sends(&self, status: u16, code: Option<bmo_chat_client::ErrorCode>) {
    *self.sends_refused.lock().unwrap() = Some((status, code));
  }

  /// From now on it takes sends again, after it refused them.
  pub fn taking_sends_again(&self) {
    *self.sends_refused.lock().unwrap() = None;
  }

  /// Every send of these kinds is answered as not ready, so nothing of it went.
  pub fn unready_for(&self, verbs: &[ChatVerb]) {
    *self.unready_for.lock().unwrap() = verbs.to_vec();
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

  /// Holds the next send until the handle returned is notified.
  pub fn hold_next_send(&self) -> Arc<tokio::sync::Notify> {
    self.hold_next_send_to(None)
  }

  /// Holds the next send as `hold_next_send` does, and fails it then as a service nothing reached.
  pub fn hold_next_send_to_fail(&self) -> Arc<tokio::sync::Notify> {
    self.hold_next_send_to(Some(self.unreached()))
  }

  /// Holds the next send as `hold_next_send` does, and breaks it then after the service may have read it.
  pub fn hold_next_send_to_break(&self) -> Arc<tokio::sync::Notify> {
    self.hold_next_send_to(Some(self.broken()))
  }

  fn hold_next_send_to(&self, failure: Option<ClientFailure>) -> Arc<tokio::sync::Notify> {
    let release = Arc::new(tokio::sync::Notify::new());

    *self.held_send.lock().unwrap() = Some((release.clone(), failure));

    release
  }

  // A send that reached nothing.
  fn unreached(&self) -> ClientFailure {
    ClientFailure::Unreachable {
      url: format!("http://{}.invalid/send", self.key),
      waited: Duration::ZERO,
      why: "connection closed before message completed".to_owned(),
    }
  }

  // A send that broke after the service may have read it.
  fn broken(&self) -> ClientFailure {
    ClientFailure::Transport {
      url: format!("http://{}.invalid/send", self.key),
      why: "connection closed before message completed".to_owned(),
    }
  }

  /// Whether a send stands held now.
  pub fn holding_a_send(&self) -> bool {
    *self.holding_send.lock().unwrap()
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

    if self.self_silent || self.declaration_hushed.load(Ordering::SeqCst) {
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
      .try_update(Ordering::SeqCst, Ordering::SeqCst, |left| left.checked_sub(1))
      .is_ok()
    {
      return Box::pin(async { Err(self.broken()) });
    }

    if self
      .failing_sends
      .try_update(Ordering::SeqCst, Ordering::SeqCst, |left| left.checked_sub(1))
      .is_ok()
    {
      return Box::pin(async { Err(self.unreached()) });
    }

    if let Some((status, code)) = *self.sends_refused.lock().unwrap() {
      return Box::pin(async move {
        Err(ClientFailure::Answered {
          url: "the stand-in chat service".to_owned(),
          status,
          answer: code
            .map(|code| bmo_chat_client::WireError::new(code, "The stand-in refuses every send.")),
        })
      });
    }

    if self.unready_for.lock().unwrap().contains(&request.send.kind()) {
      return Box::pin(async {
        Err(answered_with(503, bmo_chat_client::ErrorCode::NotReady, "The stand-in is not ready."))
      });
    }

    let held = self.held_send.lock().unwrap().take();
    let answer = self.answer.lock().unwrap().clone().unwrap_or_else(|| ChatSent {
      message_id: Some(900 + self.numbered.fetch_add(1, Ordering::SeqCst)),
      missed: vec![],
    });

    Box::pin(async move {
      if let Some((release, failure)) = held {
        let holding = Holding::of(&self.holding_send);

        release.notified().await;
        drop(holding);

        if let Some(failure) = failure {
          return Err(failure);
        }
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

  fn room(&self, chat_id: i64) -> BoxFuture<'_, ChatAnswer<ProviderRoom>> {
    self.rooms_asked.fetch_add(1, Ordering::SeqCst);

    if let Some((room, left)) = self.quiets_at.lock().unwrap().as_mut()
      && *room == chat_id
    {
      match left.checked_sub(1) {
        Some(fewer) => *left = fewer,
        None => self.hush(),
      }
    }

    if self.answers_nothing() {
      return Box::pin(std::future::pending());
    }

    if let Some(refused) = self.refusing(&format!("rooms/{chat_id}")) {
      return refused;
    }

    let owns = self.owns.contains(&chat_id) && !self.left.lock().unwrap().contains(&chat_id);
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

  fn private_room(&self, person: i64) -> BoxFuture<'_, ChatAnswer<Option<i64>>> {
    if let Some(refused) = self.refusing(&format!("people/{person}/private-room")) {
      return refused;
    }

    self.private_rooms_asked.fetch_add(1, Ordering::SeqCst);

    if self.self_silent || self.private_rooms_hushed.load(Ordering::SeqCst) {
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
