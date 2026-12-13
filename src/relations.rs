//! The receiver's names in the web unit's relation store, the one authority over who reaches what
//! (`docs/receiver.md`, 「Who may do what」): the receiver writes the relations its own data holds and asks the
//! store, keeping no permission rule of its own. A store that does not answer refuses: no rule stands in for it.
//! The platform mode (`crate::platform_mode`) is read here alone: in standalone mode every check is allowed without
//! asking the store and nothing is written to it, and in console mode only a tuple the store holds allows.

use receiver_ports::http::PortFailure;
use receiver_ports::web::Relation;

use crate::platform_mode::PlatformMode;
use crate::receiver::Receiver;

/// The object the platform's own standing is held on.
pub const PLATFORM: &str = "platform:root";

/// The relation a platform administrator holds on [`PLATFORM`].
pub const ADMIN: &str = "admin";

/// The relation an account holds on what is its own.
pub const OWNER: &str = "owner";

/// The relation of whoever may change an object: its owners and editors, and whoever governs it, by the store's
/// own rules.
pub const EDITOR: &str = "editor";

/// The relation an account holds on a room it is a member of.
pub const MEMBER: &str = "member";

/// The platform's own subject, which owns a room no account and no unit leads.
pub const SYSTEM: &str = "system:root";

/// A console account as a subject.
pub fn user(account: impl std::fmt::Display) -> String {
  format!("user:{account}")
}

/// A room of the receiver's as an object.
pub fn room(chat: i64) -> String {
  format!("receiver/room:{chat}")
}

// Whether the platform mode judges permissions by the store and keeps its tuples: false in standalone mode, where
// no relation store stands.
fn judged(receiver: &Receiver) -> bool {
  receiver.platform_mode().judges()
}

// The store's answer on one tuple, as the platform mode lets it stand: allowed in standalone mode without asking.
async fn allowed(receiver: &Receiver, relation: &Relation) -> Result<bool, PortFailure> {
  if !judged(receiver) {
    return Ok(true);
  }

  receiver.units().web.relation_allowed(relation).await
}

/// One relation tuple.
pub fn tuple(subject: impl Into<String>, relation: &str, object: impl Into<String>) -> Relation {
  Relation {
    subject: subject.into(),
    relation: relation.to_owned(),
    object: object.into(),
  }
}

/// Whether the store says the account is a platform administrator. An account named by nothing is none, and the
/// store is not asked; in standalone mode every one is.
pub async fn platform_admin(receiver: &Receiver, account: &str) -> Result<bool, PortFailure> {
  let account = account.trim();

  if judged(receiver) && account.is_empty() {
    return Ok(false);
  }

  allowed(receiver, &tuple(user(account), ADMIN, PLATFORM)).await
}

/// Whether the store says the account holds the relation on a room.
pub async fn on_room(
  receiver: &Receiver,
  account: impl std::fmt::Display,
  relation: &str,
  chat: i64,
) -> Result<bool, PortFailure> {
  allowed(receiver, &tuple(user(account), relation, room(chat))).await
}

/// A supervisor the agency registers, as an object; its owner tuples are the agency's to write.
pub fn supervisor(name: &str) -> String {
  format!("agency/supervisor:{name}")
}

/// An agent the agency registers, as an object; its owner tuples are the agency's to write.
pub fn agent(name: &str) -> String {
  format!("agency/agent:{name}")
}

/// A person, by the console account they are, as an object of the receiver's: owned by that account
/// ([`person_owned`]).
pub fn person(account: impl std::fmt::Display) -> String {
  format!("receiver/person:{account}")
}

/// Whether the store says the account governs an object, holding `admin` on it by the store's own rules. An account
/// named by nothing governs nothing, and the store is not asked; in standalone mode every one governs everything.
pub async fn governs(receiver: &Receiver, account: &str, object: &str) -> Result<bool, PortFailure> {
  let account = account.trim();

  if judged(receiver) && account.is_empty() {
    return Ok(false);
  }

  allowed(receiver, &tuple(user(account), ADMIN, object)).await
}

/// Whether the store says the account may change an object, holding `editor` on it by the store's own rules: an
/// owner, an editor, or whoever governs it. An account named by nothing edits nothing, and the store is not asked; in
/// standalone mode every one edits everything.
pub async fn edits(receiver: &Receiver, account: &str, object: &str) -> Result<bool, PortFailure> {
  let account = account.trim();

  if judged(receiver) && account.is_empty() {
    return Ok(false);
  }

  allowed(receiver, &tuple(user(account), EDITOR, object)).await
}

/// The person's own `owner` tuple written where the store does not hold it: an account owns the person it is, so
/// the heads of its unit govern it by the store's rules. Written as an account comes to stand (a sender linked to
/// it, the pass at start), never on a read; in standalone mode never.
pub async fn person_owned(receiver: &Receiver, account: i64) -> Result<(), PortFailure> {
  if !judged(receiver) {
    return Ok(());
  }

  let web = &receiver.units().web;
  let object = person(account);
  let subject = user(account);

  if web.relation_holders(OWNER, &object).await?.contains(&subject) {
    return Ok(());
  }

  web.relation_written(&tuple(subject, OWNER, object)).await
}

/// An organisation unit as a subject.
pub fn unit(id: impl std::fmt::Display) -> String {
  format!("unit:{id}")
}

/// Whether the store says the account owns a room: a private room is its account's own, and a room is its leaders'
/// (docs/receiver.md, 「Who may do what」).
pub async fn owns_room(receiver: &Receiver, account: i64, chat: i64) -> Result<bool, PortFailure> {
  on_room(receiver, account, OWNER, chat).await
}

/// The subjects the receiver's own data names a room's owners now: the accounts and units that lead the
/// supervisors it names, the account it is private to, and the account that added it from a chat service. A room whose supervisors the agency does not answer is a
/// call that did not reach, never a room no one owns.
pub async fn room_owners(receiver: &Receiver, chat: i64) -> Result<Vec<String>, String> {
  let named = room_answerers(receiver, chat).await?;

  owners_among(receiver, chat, &named).await
}

/// The agents the room names as its answerers, awake and not turned off there, as the agency answers them now.
async fn room_answerers(
  receiver: &Receiver,
  chat: i64,
) -> Result<Vec<crate::receiver::wake::agents::Designated>, String> {
  crate::receiver::wake::agents::named_designated(receiver, chat, crate::listings::Asked::Governing)
    .await
    .map_err(|why| why.to_string())
}

// The owners the receiver's data names for a room whose named answerers are given.
async fn owners_among(
  receiver: &Receiver,
  chat: i64,
  named: &[crate::receiver::wake::agents::Designated],
) -> Result<Vec<String>, String> {
  use crate::receiver::wake::agents;

  let mut owners: Vec<String> = agents::leaders_of(named).iter().map(user).collect();

  owners.extend(agents::leading_units(named).iter().map(unit));

  if let Some(crate::accounts::Privacy::Of(account)) =
    crate::accounts::kept_privacy(receiver.db(), chat).await.map_err(|why| why.detail)?
  {
    owners.push(user(account));
  }

  if let Some(adder) = crate::roads::added::added_by(receiver.db(), chat).await.map_err(|why| why.detail)? {
    owners.push(user(adder));
  }

  owners.sort();
  owners.dedup();
  Ok(owners)
}

/// A room's `owner` and `member` tuples brought to what the receiver's data names now ([`room_owners`], the room's
/// member accounts and the agents that answer in it, each as `agency/agent:<name>`). Written where a registration, a room's lead, its privacy or its members change, and by the
/// pass at start, never on a read; in standalone mode never.
pub async fn room_synced(receiver: &Receiver, chat: i64) -> Result<(), String> {
  if !judged(receiver) {
    return Ok(());
  }

  let named = room_answerers(receiver, chat).await?;
  let mut owners = owners_among(receiver, chat, &named).await?;

  // A room nobody leads is the platform's own.
  if owners.is_empty() {
    owners.push(SYSTEM.to_owned());
  }

  let mut members: Vec<String> = crate::accounts::members(receiver.db(), chat)
    .await
    .map_err(|why| why.detail)?
    .iter()
    .map(|member| user(member.account))
    .collect();

  members.extend(named.iter().map(|answerer| agent(&answerer.name)));
  members.sort();
  members.dedup();

  held_as(receiver, OWNER, &room(chat), &owners).await.map_err(|why| why.to_string())?;
  held_as(receiver, MEMBER, &room(chat), &members).await.map_err(|why| why.to_string())
}

/// [`room_synced`] where a write already stood on the record: a failure is logged, and the pass at the next start
/// writes the room again.
pub async fn room_changed(receiver: &Receiver, chat: i64) {
  if let Err(why) = room_synced(receiver, chat).await {
    println!("chat {chat}: the room's relations were not written, so the next start writes them: {why}");
  }
}

/// The relation's tuples on an object brought to the subjects given: each one missing written, each one held that is
/// not among them removed; in standalone mode nothing.
pub async fn held_as(
  receiver: &Receiver,
  relation: &str,
  object: &str,
  subjects: &[String],
) -> Result<(), PortFailure> {
  if !judged(receiver) {
    return Ok(());
  }

  let web = &receiver.units().web;
  let held = web.relation_holders(relation, object).await?;

  for subject in subjects.iter().filter(|subject| !held.contains(subject)) {
    web.relation_written(&tuple(subject.as_str(), relation, object)).await?;
  }

  for gone in held.iter().filter(|held| !subjects.contains(held)) {
    web.relation_removed(&tuple(gone.as_str(), relation, object)).await?;
  }

  Ok(())
}

/// Every `owner` and `member` tuple a removed room held, removed with its registration.
pub async fn room_let_go(receiver: &Receiver, chat: i64) -> Result<(), PortFailure> {
  held_as(receiver, OWNER, &room(chat), &[]).await?;
  held_as(receiver, MEMBER, &room(chat), &[]).await
}

/// The person's own tuple removed with its account.
pub async fn person_let_go(receiver: &Receiver, account: i64) -> Result<(), PortFailure> {
  held_as(receiver, OWNER, &person(account), &[]).await
}

/// The pass at start: every room the record holds, registered or kept private, and every person the web unit holds
/// written as the receiver's data names them now, so the store holds what was there before it kept relations. The
/// rooms and people written; a room or person that failed is logged and written at the next start. In standalone
/// mode nothing is written.
pub async fn at_start(receiver: &Receiver) -> (usize, usize) {
  if !judged(receiver) {
    return (0, 0);
  }

  let mut rooms = std::collections::BTreeSet::new();

  match crate::receiver::rows::registered_rooms(receiver.db()).await {
    Ok(registered) => rooms.extend(registered),
    Err(why) => {
      println!("bmo-receiver: the registered rooms were not read for their relations: {}", why.detail)
    }
  }

  match crate::accounts::kept_private_rooms(receiver.db()).await {
    Ok(kept) => rooms.extend(kept.into_keys()),
    Err(why) => {
      println!("bmo-receiver: the private rooms were not read for their relations: {}", why.detail)
    }
  }

  let mut written = (0, 0);

  for chat in rooms {
    match room_synced(receiver, chat).await {
      Ok(()) => written.0 += 1,
      Err(why) => println!("chat {chat}: the room's relations were not written: {why}"),
    }
  }

  match receiver.roads().people().await {
    Ok(people) => {
      for account in people {
        match person_owned(receiver, account).await {
          Ok(()) => written.1 += 1,
          Err(why) => println!("bmo-receiver: account {account}'s own relation was not written: {why}"),
        }
      }
    }
    Err(why) => println!("bmo-receiver: the people were not read for their relations: {why}"),
  }

  written
}

/// The accounts the store names platform administrators, by their keys; a unit holding the standing names none
/// here, and a subject that is no account's key is passed over. In standalone mode every account is one, so these
/// are the accounts the record keeps a private room for, and the store is not asked.
pub async fn platform_admins(receiver: &Receiver) -> Result<Vec<i64>, String> {
  if !judged(receiver) {
    let kept = crate::accounts::kept_private_rooms(receiver.db()).await.map_err(|why| why.detail)?;
    let mut accounts: Vec<i64> = kept.into_values().filter_map(|privacy| privacy.account()).collect();

    accounts.sort_unstable();
    accounts.dedup();

    return Ok(accounts);
  }

  let web = &receiver.units().web;
  let held = web.relation_holders(ADMIN, PLATFORM).await.map_err(|why| why.to_string())?;

  Ok(
    held
      .iter()
      .filter_map(|subject| subject.strip_prefix("user:")?.trim().parse().ok())
      .collect(),
  )
}

/// The senders whose words carry a platform administrator's standing: each sender the web unit links to an account
/// the store names a platform administrator. Read afresh as words arrive and a round opens, and held between those
/// reads for what decides without waiting; before any read none is held, and a read the store or the web unit does
/// not answer holds none until one answers. In standalone mode every sender's words carry it, and nothing is read.
#[derive(Debug, Default)]
pub struct AdminSenders {
  held: std::sync::RwLock<std::collections::BTreeSet<i64>>,
  mode: PlatformMode,
}

impl AdminSenders {
  /// The set for a receiver in the platform mode given, holding none yet.
  pub fn new(mode: PlatformMode) -> Self {
    Self {
      held: Default::default(),
      mode,
    }
  }

  /// Whether the sender's words carry the standing, as last read.
  pub fn holds(&self, sender: i64) -> bool {
    !self.mode.judges()
      || self.held.read().unwrap_or_else(std::sync::PoisonError::into_inner).contains(&sender)
  }

  /// Whether words of the sender, where one is named, carry the standing, as last read.
  pub fn holds_sender(&self, sender: Option<i64>) -> bool {
    sender.is_some_and(|sender| self.holds(sender))
  }

  /// Whether every sender given carries it, as last read; none given carries nothing.
  pub fn hold_all(&self, senders: impl IntoIterator<Item = i64>) -> bool {
    let held = self.held.read().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut any = false;

    for sender in senders {
      if self.mode.judges() && !held.contains(&sender) {
        return false;
      }

      any = true;
    }

    any
  }

  /// The set read afresh from the store and the web unit's links; where either fails none is held, so a standing
  /// the store no longer answers for is never kept. In standalone mode nothing is read.
  pub async fn read(&self, receiver: &Receiver) {
    if !self.mode.judges() {
      return;
    }

    let senders = admin_senders(receiver).await.unwrap_or_else(|why| {
      println!("bmo-receiver: the platform administrators' senders were not read, so none holds the standing: {why}");
      Default::default()
    });

    *self.held.write().unwrap_or_else(std::sync::PoisonError::into_inner) = senders;
  }
}

async fn admin_senders(receiver: &Receiver) -> Result<std::collections::BTreeSet<i64>, String> {
  let mut senders = std::collections::BTreeSet::new();

  for account in platform_admins(receiver).await? {
    senders.extend(
      receiver
        .units()
        .web
        .senders_of_user(&account.to_string())
        .await
        .map_err(|why| why.to_string())?,
    );
  }

  Ok(senders)
}
