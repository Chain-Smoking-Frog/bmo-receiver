//! The roads a room may be answered on (docs/receiver.md, 「The one hard rule」 and 「Identity, and whose
//! account acts」): each chat service the configuration lists, reached through bmo-chat-client, and the
//! room's own record. Which service a room is on, who the agent is there and whose one-to-one it is are
//! each that service's answer; what differs between services is read from what each declares. Nothing here
//! compares a road's key to a literal.

pub mod added;
pub mod archived;
pub mod avatar;
pub mod brief;
pub mod declared;
pub mod held;
pub mod keeping;
pub mod listed;
pub mod own_program;
pub mod program_room;
pub mod providers;
pub mod record;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use bmo_chat_client::{
  AttachedQuery, ChatAttached, ChatCapability, ChatDeclaration, ChatMessengerAccount, ChatModeStanding,
  ChatSendRequest, ChatSent, ChatVoice, ClientFailure, ProviderRoom,
};
use futures_util::future::BoxFuture;
use receiver_policy::kept::KEPT;
use receiver_policy::roads::ROADS;
use receiver_ports::chat::{Chat, ChatAnswer, ChatServices};

pub use declared::Facts;

use crate::kept::Kept;
use crate::receiver::{Receiver, Room};
use crate::room_record::forget::{Forgetting, RoomForget};
use crate::room_record::{Facing, RoomHolding, Says};
use crate::{all, one};
use providers::{Carriage, Delivery, SaidBy};
use receiver_codes::RoomRemovalWarning;

// A room a chat service still holds, where a later message would register it anew, named by the road's key.
fn reachable<'a>(facing: &'a Facing<'a>) -> Says<'a, RoomRemovalWarning> {
  Box::pin(async move {
    let roads = facing.receiver.roads();
    let Some(key) = roads.room_road(facing.room).await? else { return Ok(None) };

    Ok(Some(RoomRemovalWarning::Road { road: key }))
  })
}

crate::room_holding!(RoomHolding::Warns {
  what: "a road that can still reach the room",
  warns: reachable,
});

// What each road said of a room let go as the room's registration is removed.
fn forget_facts(receiver: &Receiver, room: i64) -> Forgetting<'_> {
  Box::pin(async move { receiver.roads().forget_room(room) })
}

crate::room_forget!(RoomForget {
  what: "what each road said of the room",
  forget: forget_facts,
});

/// A road a line goes out on: the room's own record, a federated room's, or a chat service by its key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Road {
  Record,
  /// The record of a room shared with other servers: a line on it is kept as the record keeps one, and carried to
  /// them as a room's lines are to its providers.
  Federation,
  Service(String),
}

impl Road {
  /// A provider's key as the road it is.
  pub fn of(key: &str) -> Self {
    match key {
      key if key == ROADS.record.key => Self::Record,
      key if key == ROADS.federation.key => Self::Federation,
      key => Self::Service(key.to_owned()),
    }
  }

  /// The road's key, as a message and a round name it.
  pub fn key(&self) -> &str {
    match self {
      Self::Record => &ROADS.record.key,
      Self::Federation => &ROADS.federation.key,
      Self::Service(key) => key,
    }
  }
}

/// What carries a federated room's lines to its other servers (docs/federation.md), given to the roads by a
/// receiver that federates.
pub trait Federated: Send + Sync {
  /// A kept message written to the room.
  fn deliver<'a>(&'a self, delivery: &'a Delivery) -> BoxFuture<'a, Carriage>;

  /// A message of the room deleted here by `by`.
  fn delete<'a>(&'a self, chat_id: i64, message_id: i64, by: &'a SaidBy) -> BoxFuture<'a, Carriage>;
}

/// The account a send into a room goes out in (docs/receiver.md, 「A room's chat providers」), read from the
/// room's leaders by the receiver that gives it to the roads.
pub trait SendingAccount: Send + Sync {
  /// The account a send into the room goes out in where it speaks as `speaker`; none where the room's leaders
  /// give none.
  fn of<'a>(&'a self, chat_id: i64, speaker: Option<&'a str>) -> BoxFuture<'a, Option<i64>>;
}

/// Where a person's messenger account on a chat service is read (docs/receiver.md, 「A person's messenger
/// account」), by the receiver that gives it to the roads.
pub trait MessengerAccounts: Send + Sync {
  /// The messenger account the person `account` set on the chat service `road`; none where they set none, and why
  /// where it could not be read.
  fn of<'a>(
    &'a self,
    account: i64,
    road: &'a str,
  ) -> BoxFuture<'a, Result<Option<ChatMessengerAccount>, String>>;

  /// The sender `sender`, the person number a messenger account the person `account` set attaches as on a chat
  /// service, linked to the person; why where it was not.
  fn link(&self, account: i64, sender: i64) -> BoxFuture<'_, Result<(), String>>;

  /// Every person who could set a messenger account, by account, in ascending order; why where they could not be
  /// read.
  fn people(&self) -> BoxFuture<'_, Result<Vec<i64>, String>>;

  /// The machine the person `account` is bound to, the node their own PC stands as; none where they are bound to
  /// none, and why where it could not be read.
  fn own_machine(&self, account: i64) -> BoxFuture<'_, Result<Option<String>, String>>;
}

/// The person whose own account a send acts in: the account it names where it speaks in a person's voice and names
/// no speaker of its own, since a speaker is an agent's account and every other voice the service's own.
pub fn person_acted_for(request: &ChatSendRequest) -> Option<i64> {
  let persons = matches!(request.mode, Some(ChatVoice::HumanReader | ChatVoice::HumanAvatar));

  request.account_id.filter(|_| persons && request.speaker.is_none())
}

/// Whose one-to-one a room the record holds alone is (docs/receiver.md, 「Console rooms and accounts」), read by the
/// receiver that gives it to the roads.
pub trait RecordPrivacy: Send + Sync {
  /// Whose one-to-one a room on the record alone is: the record identity of the account whose private room it is,
  /// sealed where it is a BMO's private room whose person cannot be read, and no one's for every other room.
  fn private_to<'a>(&'a self, chat_id: i64) -> BoxFuture<'a, RecordPrivate>;
}

/// Whose one-to-one a room on the record alone is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordPrivate {
  /// No one's: a group room.
  Shared,
  /// The record identity of the account whose private room it is.
  To(i64),
  /// A private room whose person cannot be read now, read as no group all the same.
  Sealed,
}

/// The chat services, what each has declared, read once and kept, and what each said of a room, kept for a
/// short span by road and room: the room as the service answered it, or none where it does not hold the room.
#[derive(Clone)]
pub struct Roads {
  chats: ChatServices,
  declared: Arc<Mutex<BTreeMap<String, ChatDeclaration>>>,
  rooms: Kept<(String, i64), Option<ProviderRoom>>,
  // The chat services that did not answer of a room in time, each passed by while it is kept here.
  silent: Kept<String, ()>,
  // How long a chat service is waited for when it is asked of a room.
  answer_within: Duration,
  // The receiver's store, which says which rooms stand on the record alone; given once the receiver stands.
  store: Arc<OnceLock<sea_orm::DatabaseConnection>>,
  // The owner's sender, his number on every road, by which his one-to-one is told as anyone's is; given once the
  // receiver stands.
  owner: Arc<OnceLock<i64>>,
  // What carries a federated room's lines; none where this server federates with none.
  federation: Arc<OnceLock<Arc<dyn Federated>>>,
  // Where the account a send goes out in is read; given once the receiver stands, and the last given stands.
  accounts: Arc<Mutex<Option<Arc<dyn SendingAccount>>>>,
  // Where a person's messenger account is read; given once the receiver stands, and the last given stands.
  messengers: Arc<Mutex<Option<Arc<dyn MessengerAccounts>>>>,
  // Each person, chat service and messenger account whose sender was linked or found untold within the span.
  attached: Kept<String, ()>,
  // Each one whose sender could not be read, which is asked again only once this span has passed, so a person's
  // node that is down is looked at once a span and not once a call.
  unlinked: Kept<String, ()>,
  // Where whose private room a room on the record alone is, is read; given once the receiver stands, and the last
  // given stands.
  privacy: Arc<Mutex<Option<Arc<dyn RecordPrivacy>>>>,
  // Whether a fact nothing keeps is asked of its chat service; the roads reading what is kept alone ask none.
  afresh: bool,
  // Whether a chat service that does not answer ends a reading that turns on it in an error (`strictly`).
  strict: bool,
}

// A chat service's answer that did not come is said once and read as no answer, so one service that does not
// answer never stops a room another service holds.
fn heard<T>(road: &str, asked: &str, answer: Result<T, impl std::fmt::Display>) -> Option<T> {
  answer
    .map_err(|why| eprintln!("bmo-receiver: the {road} road did not answer {asked}: {why}"))
    .ok()
}

impl Roads {
  /// The chat services, what each says of a room kept for the span the policy sets.
  pub fn new(chats: ChatServices) -> Self {
    Self::keeping_for(chats, Duration::from_secs(KEPT.room_seconds))
  }

  /// The chat services, what each says of a room kept for `span`.
  pub fn keeping_for(chats: ChatServices, span: Duration) -> Self {
    Self {
      chats,
      declared: Arc::default(),
      rooms: Kept::new(span),
      silent: Kept::new(Duration::from_secs(KEPT.road_silent_seconds)),
      answer_within: Duration::from_secs(KEPT.road_answer_seconds),
      store: Arc::default(),
      federation: Arc::default(),
      owner: Arc::default(),
      accounts: Arc::default(),
      messengers: Arc::default(),
      attached: Kept::new(Duration::from_secs(KEPT.attached_seconds)),
      unlinked: Kept::new(Duration::from_secs(KEPT.failed_ask_seconds)),
      privacy: Arc::default(),
      afresh: true,
      strict: false,
    }
  }

  /// The same roads waiting `span` for one answer of a chat service, in place of the policy's
  /// `road_answer_seconds`.
  pub fn waiting_within(mut self, span: Duration) -> Self {
    self.answer_within = span;

    self
  }

  /// The same roads passing a chat service that did not answer by for `span`, in place of the policy's
  /// `road_silent_seconds`.
  pub fn passing_by_for(mut self, span: Duration) -> Self {
    self.silent = Kept::new(span);

    self
  }

  /// The same roads reading a chat service's facts only as they are kept: what a service declares and says of a
  /// room, and the room it reaches the owner in, are read where kept and read as no answer where not, and no
  /// service is asked afresh. A chat service's question about a room is answered through these (docs/receiver.md,
  /// 「What is kept for a moment」), since the service may be asking while it answers the receiver's own question.
  pub fn kept_alone(&self) -> Self {
    Self {
      afresh: false,
      strict: false,
      ..self.clone()
    }
  }

  /// The same roads, sharing all that is kept, telling a chat service that did not answer from one that answered no:
  /// a reading that turns on what a silent service would have said is an error, for a caller that ends something on
  /// the answer. What another service answered stands, and a service that is passed by is not asked
  /// (docs/receiver.md, 「What is kept for a moment」).
  pub fn strictly(&self) -> Self {
    Self {
      strict: true,
      ..self.clone()
    }
  }

  /// Whether a chat service that did not answer is an error to these roads (`strictly`).
  pub(crate) fn is_strict(&self) -> bool {
    self.strict
  }

  // Whether roads reading strictly take a chat service as silent without asking it.
  fn passed_by(&self, key: &str) -> bool {
    self.strict && self.silent.get(&key.to_owned()).is_some()
  }

  // One of several services' answers, any of which may settle a reading: where these roads read strictly, the
  // reading goes on past one that could not be read and keeps why in `unread`, to end on where no other settles it.
  pub(crate) fn or_unread<T>(
    &self,
    answer: Result<T, String>,
    unread: &mut Option<String>,
  ) -> Result<Option<T>, String> {
    match answer {
      Ok(answer) => Ok(Some(answer)),
      Err(why) if self.strict => {
        unread.get_or_insert(why);

        Ok(None)
      }
      Err(why) => Err(why),
    }
  }

  /// The owner's sender (docs/receiver.md, 「Identity, and whose account acts」); the first given stands.
  pub fn with_owner(&self, sender: i64) {
    let _ = self.owner.set(sender);
  }

  /// Whose one-to-one with the account a chat service says a room is, by the person's sender: none for a room the
  /// record holds alone, which no chat service carries, and for every room no service says is one. A room whose
  /// providers cannot be read is an error naming the room.
  pub async fn said_private_to(&self, chat_id: i64) -> Result<Option<i64>, String> {
    if self.record_alone(chat_id).await? {
      return Ok(None);
    }

    Ok(self.holder(chat_id).await?.and_then(|(_, room)| room.private_to))
  }

  /// The roads carrying federated rooms' lines through `federation`; the first given stands.
  pub fn with_federation(&self, federation: Arc<dyn Federated>) {
    let _ = self.federation.set(federation);
  }

  /// What carries federated rooms' lines, where this server federates.
  pub fn federation(&self) -> Option<&dyn Federated> {
    self.federation.get().map(|federation| &**federation)
  }

  /// The roads reading the account each send goes out in from `accounts`; the last given stands.
  pub fn with_accounts(&self, accounts: Arc<dyn SendingAccount>) {
    *self.accounts.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(accounts);
  }

  /// The roads reading whose private room a room on the record alone is from `privacy`; the last given stands.
  pub fn with_privacy(&self, privacy: Arc<dyn RecordPrivacy>) {
    *self.privacy.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(privacy);
  }

  /// One send handed to the chat service `road` (docs/receiver.md, 「A room's chat providers」): a send that names no
  /// account of its own names the one the room's leaders give it, and none where the roads were given no reading of
  /// them, except a person's own words and acts, which never go out in an account read from the leaders; one that acts in a person's own account carries the messenger account they set there, and is not made
  /// where that could not be read (「A person's messenger account」).
  pub async fn send(
    &self,
    road: &str,
    service: &dyn Chat,
    request: &ChatSendRequest,
  ) -> ChatAnswer<ChatSent> {
    let accounts = self.accounts.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    let mut request = request.clone();

    if request.account_id.is_none()
      && request.mode != Some(ChatVoice::HumanReader)
      && let Some(accounts) = accounts
    {
      request.account_id = accounts.of(request.room_id, request.speaker.as_deref()).await;
    }

    if let Some(person) = person_acted_for(&request) {
      // Nothing has been sent yet, so this failure is one where nothing was reached.
      request.messenger_account =
        self.messenger_of(person, road).await.map_err(|why| ClientFailure::Unreachable {
          url: format!("the messenger account of account {person} on {road}"),
          waited: Duration::ZERO,
          why,
        })?;
    }

    service.send(&request).await
  }

  /// The roads reading a person's messenger account from `messengers`; the last given stands.
  pub fn with_messengers(&self, messengers: Arc<dyn MessengerAccounts>) {
    *self.messengers.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(messengers);
  }

  /// The messenger account the person `account` set on the chat service `road`: none where they set none or the
  /// roads were given no reading of it, and why where it could not be read. Beside the call it is read for, the
  /// sender that account attaches as is linked to the person (docs/receiver.md, 「A person's messenger account」).
  pub async fn messenger_of(
    &self,
    account: i64,
    road: &str,
  ) -> Result<Option<ChatMessengerAccount>, String> {
    let messengers = self.messengers.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    let Some(messengers) = messengers else { return Ok(None) };
    let read = messengers.of(account, road).await?;

    if let Some(messenger) = &read {
      self.link_attached(messengers, account, road, messenger);
    }

    Ok(read)
  }

  /// The node a person's own PC stands as: the machine their account is bound to, none where they are bound to none
  /// or the roads were given no reading of people, and why where it could not be read.
  pub async fn own_machine(&self, account: i64) -> Result<Option<String>, String> {
    let messengers = self.messengers.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    let Some(messengers) = messengers else { return Ok(None) };

    messengers.own_machine(account).await
  }

  /// Every person who could set a messenger account, in ascending order of account: none where the roads were given
  /// no reading of them, and why where they could not be read.
  pub async fn people(&self) -> Result<Vec<i64>, String> {
    let messengers = self.messengers.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    let Some(messengers) = messengers else { return Ok(Vec::new()) };

    messengers.people().await
  }

  // The sender the messenger account `messenger` attaches as on the chat service `road`, asked of the service and
  // linked to the person `account` in a task of its own, so no call waits on it; once a span for each person,
  // service and setting. Where it cannot be read the failure is kept a while before the look is asked again, so a
  // node that is down is not looked at once a call. What it comes to is said on the log.
  fn link_attached(
    &self,
    messengers: Arc<dyn MessengerAccounts>,
    account: i64,
    road: &str,
    messenger: &ChatMessengerAccount,
  ) {
    let Some(service) = self.chats.road(road).cloned() else { return };
    let key = format!("{account} {road} {}", serde_json::to_string(messenger).unwrap_or_default());

    if self.attached.get(&key).is_some() || self.unlinked.get(&key).is_some() {
      return;
    }

    self.attached.keep(key.clone(), ());

    let attached = self.attached.clone();
    let unlinked = self.unlinked.clone();
    let query = AttachedQuery::of(Some(account), messenger);
    let road = road.to_owned();

    tokio::spawn(async move {
      let linked = match service.attached_person(&query).await {
        Ok(ChatAttached {
          person_id: Some(sender),
        }) => messengers.link(account, sender).await.map(|()| Some(sender)),
        Ok(ChatAttached { person_id: None }) => Ok(None),
        Err(why) => Err(why.to_string()),
      };

      match linked {
        Ok(Some(sender)) => {
          eprintln!("bmo-receiver: sender {sender} on {road} is linked to account {account}")
        }
        Ok(None) => {
          eprintln!("bmo-receiver: {road} cannot tell whose account account {account} attaches as")
        }
        Err(why) => {
          attached.forget(|kept| *kept == key);
          unlinked.keep(key, ());
          eprintln!(
            "bmo-receiver: the sender account {account} attaches as on {road} was not linked, so it is asked again in a while: {why}"
          );
        }
      }
    });
  }

  /// The roads reading the receiver's store for the rooms on the record alone; the first given stands.
  pub fn with_store(&self, db: sea_orm::DatabaseConnection) {
    let _ = self.store.set(db);
  }

  /// Whether a room no chat service holds stands on the record alone (docs/receiver.md, 「A room's chat
  /// providers」): its list of providers names the record, or, where none was chosen, the room is one the receiver
  /// numbered on the record or keeps messages of.
  async fn on_record(&self, chat_id: i64) -> Result<bool, String> {
    let Some(db) = self.store.get() else { return Ok(false) };
    let record = Road::Record.key();

    if let Some(chosen) = self.chosen(chat_id).await? {
      return Ok(chosen.iter().any(|key| key == record));
    }

    let known = one(
      db,
      r#"SELECT 1 AS "known" WHERE EXISTS (SELECT 1 FROM "provider_rooms" WHERE "provider" = $1 AND "chat_id" = $2)
           OR EXISTS (SELECT 1 FROM "messages" WHERE "chat_id" = $2)"#,
      vec![record.into(), chat_id.into()],
    )
    .await
    .map_err(|why| format!("room {chat_id}: whether the record holds it could not be read: {}", why.detail))?;

    Ok(known.is_some())
  }

  /// Whether the record holds a room alone by its own rows (docs/receiver.md, 「A room's chat providers」): its
  /// chosen list names no chat service the configuration lists, or, where none was chosen, the record gave its
  /// number. No chat service is asked of such a room: what it is, the record says.
  ///
  /// A room whose providers cannot be read is an error naming the room and the cause, never a room the record holds
  /// alone.
  pub async fn record_alone(&self, chat_id: i64) -> Result<bool, String> {
    let Some(db) = self.store.get() else { return Ok(false) };

    if let Some(chosen) = self.chosen(chat_id).await? {
      return Ok(!chosen.iter().any(|key| self.service(key).is_some()));
    }

    let numbered = one(
      db,
      r#"SELECT 1 AS "numbered" FROM "provider_rooms" WHERE "provider" = $1 AND "chat_id" = $2"#,
      vec![Road::Record.key().into(), chat_id.into()],
    )
    .await
    .map_err(|why| {
      format!("room {chat_id}: whether the record numbered it could not be read: {}", why.detail)
    })?;

    Ok(numbered.is_some())
  }

  /// Whether the room is shared with other servers.
  pub async fn federated(&self, chat_id: i64) -> Result<bool, String> {
    let chosen = self.chosen(chat_id).await?;

    Ok(chosen.iter().flatten().any(|key| key == Road::Federation.key()))
  }

  /// The providers a room's list names, in order, where its list was chosen; none where it was never set
  /// (docs/receiver.md, 「A room's chat providers」). A list that cannot be read is an error naming the room, never a
  /// list not chosen.
  pub async fn chosen(&self, chat_id: i64) -> Result<Option<Vec<String>>, String> {
    let Some(db) = self.store.get() else { return Ok(None) };
    let rows = all(
      db,
      r#"SELECT "provider" FROM "room_providers" WHERE "chat_id" = $1 ORDER BY "place""#,
      vec![chat_id.into()],
    )
    .await
    .map_err(|why| format!("room {chat_id}: its chosen providers could not be read: {}", why.detail))?;
    let chosen = rows
      .iter()
      .map(|row| {
        row
          .try_get::<String>("", "provider")
          .map_err(|why| format!("room {chat_id}: a chosen provider could not be read: {why}"))
      })
      .collect::<Result<Vec<String>, String>>()?;

    Ok((!chosen.is_empty()).then_some(chosen))
  }

  /// Whether a room takes and is sent what a road carries: every road where its list was never chosen, and the
  /// roads its chosen list names where it was; a list that cannot be read is an error naming the room.
  pub async fn admits(&self, chat_id: i64, key: &str) -> Result<bool, String> {
    Ok(self.chosen(chat_id).await?.is_none_or(|chosen| chosen.iter().any(|named| named == key)))
  }

  /// The chat services of a room that declare they tell how many people have read a message, by key
  /// (docs/messages.md, 「Read counts」): the roads its chosen list names where it names one, every configured
  /// service where it names none. A service that declares nothing, or does not answer for its declaration, tells
  /// no reads; a list that cannot be read is an error naming the room.
  pub async fn telling_reads(&self, chat_id: i64) -> Result<Vec<String>, String> {
    let chosen = self.chosen(chat_id).await?;
    let mut telling = Vec::new();

    for key in self.chats().names() {
      if chosen.as_ref().is_some_and(|chosen| !chosen.iter().any(|named| named == key)) {
        continue;
      }
      if self
        .declaration(key)
        .await
        .is_some_and(|declared| declared.can.contains(&ChatCapability::ReadCounts))
      {
        telling.push(key.to_owned());
      }
    }

    Ok(telling)
  }

  /// The room's own road: the first provider its chosen list names; where none was chosen, the chat service that
  /// holds it, else the record where the room stands on it alone; none where no road holds the room. A room whose
  /// providers cannot be read is an error naming the room.
  pub async fn own(&self, chat_id: i64) -> Result<Option<Road>, String> {
    if let Some(chosen) = self.chosen(chat_id).await? {
      return Ok(chosen.first().map(|key| Road::of(key)));
    }

    if let Some(key) = self.room_road(chat_id).await? {
      return Ok(Some(Road::Service(key)));
    }

    Ok(self.on_record(chat_id).await?.then_some(Road::Record))
  }

  pub fn chats(&self) -> &ChatServices {
    &self.chats
  }

  fn service(&self, key: &str) -> Option<&Arc<dyn Chat>> {
    self.chats.road(key)
  }

  /// Tell the chat service `key` that the people's messenger accounts changed, so it re-reads the accounts list
  /// and applies it at once. None where the receiver lists no such service, and why where the service did not
  /// take the word.
  pub async fn accounts_changed(&self, key: &str) -> Result<(), String> {
    let Some(service) = self.service(key) else {
      return Err(format!("the receiver lists no chat service {key}"));
    };

    service.accounts_changed().await.map_err(|why| {
      format!("the chat service {key} did not take the word that the messenger accounts changed: {why}")
    })
  }

  // One answer asked of a chat service, waited for no longer than any other answer about a room. Where none comes
  // the reading takes none of it and the next reading asks again: a road is passed by for a span only where a
  // room's facts are what did not come (docs/receiver.md, 「What is kept for a moment」), so a service that
  // declares itself late is not held to declare nothing for a whole span.
  async fn within<T>(
    &self,
    key: &str,
    asked: &str,
    answer: impl std::future::Future<Output = ChatAnswer<T>>,
  ) -> Option<T> {
    match tokio::time::timeout(self.answer_within, answer).await {
      Ok(got) => heard(key, asked, got),
      Err(_) => {
        eprintln!(
          "bmo-receiver: the {key} road did not answer {asked} within {} s, so this reading takes none of it",
          self.answer_within.as_secs()
        );

        None
      }
    }
  }

  /// What a chat service declares of itself, asked once and kept; none where it is not listed or does not answer
  /// within the span every other answer about a room is waited for.
  pub async fn declaration(&self, key: &str) -> Option<ChatDeclaration> {
    if let Some(declared) = self.declared_before(key) {
      return Some(declared);
    }

    if !self.afresh {
      return None;
    }

    let declared = self.within(key, "its declaration", self.service(key)?.declaration()).await?;

    self
      .declared
      .lock()
      .unwrap_or_else(|poisoned| poisoned.into_inner())
      .insert(key.to_owned(), declared.clone());

    Some(declared)
  }

  fn declared_before(&self, key: &str) -> Option<ChatDeclaration> {
    self.declared.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(key).cloned()
  }

  /// What a chat service declares, for a reading of a room that turns on it: as `declaration`, but an error to the
  /// roads reading strictly where a listed service did not declare itself.
  pub async fn declaration_read(&self, key: &str) -> Result<Option<ChatDeclaration>, String> {
    let declared = match self.declared_before(key) {
      None if self.passed_by(key) => None,
      None => self.declaration(key).await,
      declared => declared,
    };

    if declared.is_none() && self.strict && self.service(key).is_some() {
      return Err(format!("the {key} road did not answer its declaration"));
    }

    Ok(declared)
  }

  /// What a chat service declares of itself now, asked afresh and kept in place of what was kept; none where it is
  /// not listed or does not answer. A mode's standing moves while the service runs, so a choice that turns on it
  /// asks here, waited for no longer than any other answer about a room and read as what stands kept where none
  /// comes. The roads reading what is kept alone read the kept declaration.
  pub async fn declaration_now(&self, key: &str) -> Option<ChatDeclaration> {
    if !self.afresh {
      return self.declaration(key).await;
    }

    let service = self.service(key)?;
    let Some(declared) = self.within(key, "its declaration", service.declaration()).await else {
      return self.declaration(key).await;
    };

    self
      .declared
      .lock()
      .unwrap_or_else(|poisoned| poisoned.into_inner())
      .insert(key.to_owned(), declared.clone());

    Some(declared)
  }

  /// What a road declares; a chat service that has declared nothing is named by its key alone, performs nothing and
  /// folds nothing.
  pub async fn facts(&self, road: &Road) -> Facts {
    match road {
      Road::Record => Facts::record(),
      Road::Federation => Facts::federation(),
      Road::Service(key) => match self.declaration(key).await {
        Some(declared) => Facts::of(&declared),
        None => Facts {
          key: key.clone(),
          label: key.clone(),
          can: vec![],
          unpinned: vec![],
          writing: String::new(),
          foldable: false,
          shows: None,
          speakers: false,
          file_bytes: None,
          album_photos: None,
          caption: None,
        },
      },
    }
  }

  /// What a chat service says of a room, kept for the span: the room as it answers it, none where it does not
  /// hold the room, and nothing where it is not listed or did not answer, which is kept not at all. A room the
  /// record holds alone is held by no service, and no service is asked of it; the roads reading what is kept alone
  /// read nothing where nothing is kept, and to the roads reading strictly a listed service that did not answer is
  /// an error naming the road and the room.
  pub async fn room_of(&self, key: &str, chat_id: i64) -> Result<Option<Option<ProviderRoom>>, String> {
    let said = self.room_said(key, chat_id).await?;

    if said.is_none() && self.strict && self.service(key).is_some() {
      return Err(silence(key, chat_id));
    }

    Ok(said)
  }

  // What `room_of` answers, a listed service that did not answer read as nothing whichever way the roads read.
  async fn room_said(&self, key: &str, chat_id: i64) -> Result<Option<Option<ProviderRoom>>, String> {
    if self.record_alone(chat_id).await? {
      return Ok(Some(None));
    }

    let held = (key.to_owned(), chat_id);

    if let Some(kept) = self.rooms.get(&held) {
      return Ok(Some(kept));
    }

    if !self.afresh {
      return Ok(None);
    }

    if self.silent.get(&key.to_owned()).is_some() {
      return Ok(None);
    }

    let Some(service) = self.service(key) else { return Ok(None) };
    let said = match tokio::time::timeout(self.answer_within, service.room(chat_id)).await {
      Ok(Ok(room)) => Some(room).filter(|room| room.owns),
      Ok(Err(ClientFailure::Answered { status: 404, .. })) => None,
      Ok(Err(why)) => {
        eprintln!("bmo-receiver: the {key} road did not answer what it says of the room: {why}");
        self.silent.keep(key.to_owned(), ());

        return Ok(None);
      }
      Err(_) => {
        eprintln!(
          "bmo-receiver: the {key} road did not answer what it says of the room within {} s, so it is asked of no room for a while",
          self.answer_within.as_secs()
        );
        self.silent.keep(key.to_owned(), ());

        return Ok(None);
      }
    };

    self.rooms.keep(held, said.clone());

    if let Some(title) = said.as_ref().and_then(|room| room.title.as_deref()) {
      self.retitle(key, chat_id, title).await?;
    }

    Ok(Some(said))
  }

  // The room's kept title replaced by what a chat service answered for it afresh, where that service is the
  // room's own (docs/receiver.md, 「A room's title」) and whose registration stands: the first chat service its chosen
  // list names, or, where none was chosen, any service that holds it. A title that could not be written is said and the facts stand.
  async fn retitle(&self, key: &str, chat_id: i64, title: &str) -> Result<(), String> {
    let Some(db) = self.store.get() else { return Ok(()) };

    if !crate::receiver::rows::is_registered(db, chat_id).await.map_err(|why| why.detail)? {
      return Ok(());
    }

    let titles = match self.chosen(chat_id).await? {
      Some(chosen) => {
        chosen.iter().find(|named| self.service(named).is_some()).is_some_and(|own| own == key)
      }
      None => true,
    };

    if !titles {
      return Ok(());
    }

    if let Err(why) = crate::receiver::rows::retitle(db, chat_id, title).await {
      eprintln!(
        "bmo-receiver: room {chat_id} kept its title, since the {key} road's could not be written: {}",
        why.detail
      );
    }

    Ok(())
  }

  /// The room as a chat service holds it; none where it does not hold it or did not answer. To the roads reading
  /// strictly, one that may hold the room and did not answer is an error.
  pub(crate) async fn held_on(&self, key: &str, chat_id: i64) -> Result<Option<ProviderRoom>, String> {
    match self.room_said(key, chat_id).await? {
      None if self.strict && self.possible_holders(chat_id).await?.admit(key) => Err(silence(key, chat_id)),
      said => Ok(said.flatten()),
    }
  }

  /// What each road said of a room let go, so the next read asks again.
  pub fn forget_room(&self, chat_id: i64) {
    self.rooms.forget(|(_, room)| *room == chat_id);
  }

  // The first chat service that says a room is its own, with what it says of it. A service that did not answer is
  // passed by for one that holds the room; to the roads reading strictly, where none does and one that did not
  // answer may, that is an error.
  async fn holder(&self, chat_id: i64) -> Result<Option<(String, ProviderRoom)>, String> {
    let mut silent = Vec::new();

    for key in self.chats.names() {
      match self.room_said(key, chat_id).await? {
        Some(Some(room)) => return Ok(Some((key.to_owned(), room))),
        Some(None) => {}
        None => silent.push(key),
      }
    }

    if self.strict && !silent.is_empty() {
      let holders = self.possible_holders(chat_id).await?;

      if let Some(key) = silent.into_iter().find(|key| holders.admit(key)) {
        return Err(silence(key, chat_id));
      }
    }

    Ok(None)
  }

  // The chat services that may hold a room, read off the store alone: those its chosen list names; where none was
  // chosen, those that handed over a message of it; and any where neither names one.
  async fn possible_holders(&self, chat_id: i64) -> Result<PossibleHolders, String> {
    if let Some(chosen) = self.chosen(chat_id).await? {
      return Ok(PossibleHolders::These(chosen));
    }

    let Some(db) = self.store.get() else { return Ok(PossibleHolders::Any) };
    let unread =
      |why: String| format!("room {chat_id}: the roads its messages came on could not be read: {why}");
    let came = all(
      db,
      r#"SELECT DISTINCT "via" FROM "messages" WHERE "chat_id" = $1 AND "via" IS NOT NULL"#,
      vec![chat_id.into()],
    )
    .await
    .map_err(|why| unread(why.detail))?
    .iter()
    .map(|row| row.try_get::<String>("", "via").map_err(|why| unread(why.to_string())))
    .collect::<Result<Vec<String>, String>>()?;
    let services: Vec<String> =
      came.into_iter().filter(|via| matches!(Road::of(via), Road::Service(_))).collect();

    Ok(if services.is_empty() {
      PossibleHolders::Any
    } else {
      PossibleHolders::These(services)
    })
  }

  /// The chat service a room is on: the first that says the room is its own. A room whose providers cannot be read
  /// is an error naming the room, as is, to the roads reading strictly, one no service holds while one that may did
  /// not answer.
  pub async fn room_road(&self, chat_id: i64) -> Result<Option<String>, String> {
    Ok(self.holder(chat_id).await?.map(|(key, _)| key))
  }

  /// What the road a room is on says of it: who the agent is there, and whose one-to-one with the agent it is. Each
  /// road's answer is kept for the span, and the road that holds the room answers both; no room is marked anyone's
  /// in particular. A room no road holds is, where it stands on the record alone as a BMO's private room, one-to-one with its account's record identity, or
  /// sealed where that identity cannot be read.
  /// A room whose providers cannot be read is an error naming the room, never a room sealed or shared; so is one
  /// whose service did not answer, to the roads reading strictly.
  pub async fn room_facts(&self, chat_id: i64) -> Result<Room, String> {
    if let Some((_, room)) = self.holder(chat_id).await? {
      return Ok(Room {
        identity: room.identity,
        private_to: room.private_to,
        sealed: false,
      });
    }

    let privacy = self.privacy.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    let private = match privacy {
      Some(privacy) if self.record_alone(chat_id).await? => privacy.private_to(chat_id).await,
      _ => RecordPrivate::Shared,
    };
    let private_to = match private {
      RecordPrivate::To(person) => Some(person),
      RecordPrivate::Shared | RecordPrivate::Sealed => None,
    };

    Ok(Room {
      private_to,
      sealed: private == RecordPrivate::Sealed,
      ..Room::default()
    })
  }

  /// Whether a chat service reads a room in the owner's account alone (docs/receiver.md, 「A read-only room」): its
  /// answer for the room states the room's modes and they hold `human-reader` alone. Where the answer states none,
  /// the service declares the `human-reader` mode, and either that is the one voice it has active or it holds the
  /// room under no identity of its own. A service that declares nothing, or does not answer for the room, speaks
  /// there as it always has, and is an error to the roads reading strictly; a room the record holds alone no service
  /// reads.
  pub async fn reads_only(&self, key: &str, chat_id: i64) -> Result<bool, String> {
    if self.record_alone(chat_id).await? {
      return Ok(false);
    }

    let room = self.room_of(key, chat_id).await?;

    if let Some(Some(ProviderRoom {
      modes: Some(modes), ..
    })) = &room
    {
      return Ok(!modes.is_empty() && modes.iter().all(|voice| *voice == ChatVoice::HumanReader));
    }

    let Some(declared) = self.declaration_read(key).await? else { return Ok(false) };

    if !declared.modes.iter().any(|mode| mode.voice == ChatVoice::HumanReader) {
      return Ok(false);
    }

    let active: Vec<ChatVoice> = declared
      .modes
      .iter()
      .filter(|mode| mode.standing == ChatModeStanding::Active)
      .map(|mode| mode.voice)
      .collect();

    if !active.is_empty() && active.iter().all(|voice| *voice == ChatVoice::HumanReader) {
      return Ok(true);
    }

    Ok(matches!(room, Some(Some(room)) if room.identity.is_none()))
  }

  /// Who the agent is in a room: the number its words there are filed under, as the room's road says.
  pub async fn identity_in(&self, chat_id: i64) -> Result<Option<i64>, String> {
    Ok(self.room_facts(chat_id).await?.identity)
  }

  // Whether a chat service reaches a room: one of its own, or the owner's one-to-one it reaches beyond its own rooms,
  // asked by his sender as anyone's would be. A service that did not answer reaches none, and is an error to the
  // roads reading strictly.
  async fn reaches(&self, key: &str, chat_id: i64) -> Result<bool, String> {
    match self.reaches_if_read(key, chat_id).await? {
      None if self.strict => Err(silence(key, chat_id)),
      reaches => Ok(reaches.unwrap_or(false)),
    }
  }

  // Whether a chat service reaches a room; none where it did not answer.
  async fn reaches_if_read(&self, key: &str, chat_id: i64) -> Result<Option<bool>, String> {
    if self.service(key).is_none() || self.record_alone(chat_id).await? {
      return Ok(Some(false));
    }

    let held = self.room_said(key, chat_id).await?.map(|room| room.is_some());

    if held == Some(true) || !self.afresh {
      return Ok(held);
    }

    let Some(owner) = self.owner.get().copied() else { return Ok(held) };
    let private = self.private_room_on(key, "the owner's private room", owner).await;

    Ok(match private {
      Some(room) if room == Some(chat_id) => Some(true),
      Some(_) => held,
      None => None,
    })
  }

  // The one-to-one a chat service holds with a person, by the person's sender: none within where it holds none, and
  // none where it is not listed or did not answer.
  async fn private_room_on(&self, key: &str, asked: &str, person: i64) -> Option<Option<i64>> {
    if self.passed_by(key) {
      return None;
    }

    let service = self.service(key)?;

    self
      .within(key, asked, async {
        match service.private_room(person).await {
          Err(ClientFailure::Answered { status: 404, .. }) => Ok(None),
          answer => answer,
        }
      })
      .await
  }

  /// The one-to-one a chat service holds with a person, by the person's sender, the first service in the
  /// configuration's order that names one; none where none does or none answers in time. To the roads reading
  /// strictly, none named while a service did not answer is an error.
  pub async fn one_to_one_with(&self, person: i64) -> Result<Option<i64>, String> {
    let mut silent = None;

    for key in self.chats.names() {
      match self.private_room_on(key, "a person's private room", person).await {
        Some(Some(room)) => return Ok(Some(room)),
        Some(None) => {}
        None => {
          silent.get_or_insert(key);
        }
      }
    }

    match silent {
      Some(key) if self.strict => {
        Err(format!("the {key} road did not answer which room is its one-to-one with a person"))
      }
      _ => Ok(None),
    }
  }

  /// Whether the record is where a line nobody asked for goes in a room: a road reaching the room shows its whole
  /// line, so whatever the record keeps is read there. Where none does, the room's own road carries it; no road
  /// reaches a room the record holds alone. To the roads reading strictly, none showing it while a service did not
  /// answer is an error.
  pub async fn shown(&self, chat_id: i64) -> Result<bool, String> {
    match self.shown_if_read(chat_id).await? {
      None if self.strict => {
        Err(format!("room {chat_id}: a road that may show it did not answer, and no other shows it"))
      }
      shown => Ok(shown.unwrap_or(false)),
    }
  }

  // Whether a road reaching the room shows it; none where none is known to and one did not answer.
  async fn shown_if_read(&self, chat_id: i64) -> Result<Option<bool>, String> {
    if self.record_alone(chat_id).await? {
      return Ok(Some(false));
    }

    let mut silent = false;

    for key in self.chats.names() {
      let Ok(declared) = self.declaration_read(key).await else {
        silent = true;
        continue;
      };

      if !declared.is_some_and(|declared| declared.shows.is_some()) {
        continue;
      }

      match self.reaches_if_read(key, chat_id).await? {
        Some(true) => return Ok(Some(true)),
        Some(false) => {}
        None => silent = true,
      }
    }

    Ok((!silent).then_some(false))
  }

  /// Where a line nobody asked for goes in a room — a round opened by the system's own lines alone, a line the service says
  /// itself, a send that names no road: the room's record where a road reaching the room shows it, the room's own
  /// road everywhere else, and none where no road holds the room.
  pub async fn unasked(&self, chat_id: i64) -> Result<Option<Road>, String> {
    // A chosen list alone decides: its first provider is where such a line goes.
    if self.chosen(chat_id).await?.is_some() {
      return self.own(chat_id).await;
    }

    // A road that did not answer whether it shows the room leaves the room's own road, which says itself where it
    // cannot be read.
    if self.shown_if_read(chat_id).await? == Some(true) {
      return Ok(Some(Road::Record));
    }

    self.own(chat_id).await
  }

  /// The road a round in a room answers on, given the road it was asked on: that road where it is the room's own or
  /// reaches the room, and the room's own road everywhere else.
  pub async fn answering(&self, chat_id: i64, via: Option<&str>) -> Result<Option<Road>, String> {
    let own = self.own(chat_id).await?;
    let Some(via) = via else { return Ok(own) };

    // A chosen list alone decides: the road asked on where the list names it, the room's own road otherwise.
    if let Some(chosen) = self.chosen(chat_id).await? {
      return Ok(if chosen.iter().any(|named| named == via) { Some(Road::of(via)) } else { own });
    }

    if via == ROADS.record.key {
      return Ok(if self.shown(chat_id).await? { Some(Road::Record) } else { own });
    }

    if own.as_ref().is_some_and(|own| own.key() == via) || self.reaches(via, chat_id).await? {
      return Ok(Some(Road::Service(via.to_owned())));
    }

    Ok(own)
  }

  /// The road a send goes out on in a room, given the road its caller named: the one `answering` chooses for a road
  /// named, and the unasked road where none is.
  pub async fn sending(&self, chat_id: i64, via: Option<&str>) -> Result<Option<Road>, String> {
    match via {
      Some(via) => self.answering(chat_id, Some(via)).await,
      None => self.unasked(chat_id).await,
    }
  }

  /// The road a round answers on, given the roads its messages came in on and those its instructions were asked on:
  /// the one every word came in on, the room's own where they came in on more than one; for a round of instructions
  /// alone, the road they were asked on where they agree, and otherwise — a round opened by the system's own lines
  /// alone — the unasked road, whichever road the owner last spoke on.
  pub async fn round_road(
    &self,
    chat_id: i64,
    came: &[&str],
    asked: &[&str],
  ) -> Result<Option<Road>, String> {
    let (came, asked) = (distinct(came), distinct(asked));

    match (came.as_slice(), asked.as_slice()) {
      ([_, _, ..], _) => self.own(chat_id).await,
      ([one], _) | ([], [one]) => self.answering(chat_id, Some(one)).await,
      _ => self.unasked(chat_id).await,
    }
  }

  /// Whether an answer can be pinned to a message that came in on a road by one of its read modes. A road that
  /// declares nothing, or a message that names no mode, can be answered where it stands.
  pub async fn pinnable(&self, via: &str, mode: Option<&str>) -> bool {
    let Some(mode) = mode else { return true };

    !self
      .facts(&Road::Service(via.to_owned()))
      .await
      .unpinned
      .iter()
      .any(|unpinned| unpinned == mode)
  }
}

// The chat services that may hold a room.
enum PossibleHolders {
  Any,
  These(Vec<String>),
}

impl PossibleHolders {
  fn admit(&self, key: &str) -> bool {
    match self {
      Self::Any => true,
      Self::These(keys) => keys.iter().any(|one| one == key),
    }
  }
}

// Why a reading of a room ends on a chat service that did not answer.
fn silence(key: &str, chat_id: i64) -> String {
  format!("room {chat_id}: the {key} road did not answer what it says of the room")
}

// Each road named once.
fn distinct<'a>(roads: &[&'a str]) -> Vec<&'a str> {
  let mut roads = roads.to_vec();

  roads.sort_unstable();
  roads.dedup();
  roads
}
