//! What a room is after a set of its events: who is in it and may do what, and what each kind of event asks of
//! that before it counts.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::events::{
  AcceptContent, EpochKeyContent, JoinContent, Kind, PermissionsContent, RevokeInviteContent,
  TargetContent, TransferContent, VoteContent,
};
use crate::ids::{EventId, Local, RoomId, ServerName, UserId};
use crate::keys::{KeyRotation, ServerKeys};
use crate::permissions::{ALL, INVITED, Permission, SUPERVISOR};
use crate::settings::{Settings, SettingsChange, SuccessionMode};
use crate::tokens::TokenId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
  /// What it was granted; [`State::permissions`] answers what it may do.
  pub grants: BTreeSet<Permission>,
  /// The place of its join in the room's order: the smaller came in first.
  pub joined: usize,
  /// The person a supervisor belongs to.
  pub sponsor: Option<UserId>,
}

/// A succession under way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Succession {
  pub claims: BTreeSet<UserId>,
  /// Set once a majority of the voters claimed, which lets them vote and close.
  pub open: bool,
  /// Each voter's candidate.
  pub votes: BTreeMap<UserId, UserId>,
}

/// Who revoked an invite token: a moderator revokes it for good, a member only where it issued the token.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Revocation {
  pub moderator: bool,
  pub members: BTreeSet<UserId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
  pub room: RoomId,
  pub owner: UserId,
  /// How many times the ownership changed hands.
  pub reign: u64,
  pub members: BTreeMap<UserId, Member>,
  pub admins: BTreeSet<UserId>,
  pub settings: Settings,
  /// Every server that was ever in the room, under the keys it last held there.
  pub servers: BTreeMap<ServerName, ServerKeys>,
  /// The transfer of ownership waiting to be taken up, and by whom.
  pub transfer: Option<(EventId, UserId)>,
  pub succession: Succession,
  /// Each epoch, under its event's id, with the servers in the room that were sealed its key.
  pub epochs: BTreeMap<EventId, BTreeSet<ServerName>>,
  /// The latest epoch and the servers it was drawn for.
  pub epoch: Option<(EventId, BTreeSet<ServerName>)>,
  pub used_tokens: BTreeSet<TokenId>,
  pub revoked_tokens: BTreeMap<TokenId, Revocation>,
}

/// An event's content read by its kind.
#[derive(Clone, Debug)]
pub(crate) enum Content {
  /// A kind whose content the rules do not read.
  Unread,
  Create(ServerKeys),
  Join(Box<JoinContent>),
  /// The sender of the message a redact names, where that is a message among its ancestors.
  Redact(Option<UserId>),
  Kick(UserId),
  RevokeInvite(TokenId),
  Grant(PermissionsContent),
  Revoke(PermissionsContent),
  AppointAdmin(UserId),
  DismissAdmin(UserId),
  Settings(SettingsChange),
  ServerKey(KeyRotation),
  Transfer(UserId),
  Accept(EventId),
  Vote(UserId),
  EpochKey(Box<EpochKeyContent>),
}

impl Content {
  /// `None` where the content does not fit the kind. A redact's is read apart, as it needs the room's graph.
  pub(crate) fn read(kind: Kind, content: &Value) -> Option<Self> {
    fn read<T: serde::de::DeserializeOwned>(content: &Value) -> Option<T> {
      serde_json::from_value(content.clone()).ok()
    }
    Some(match kind {
      Kind::Create => Self::Create(read::<crate::events::CreateContent>(content)?.keys),
      Kind::Join => Self::Join(Box::new(read(content)?)),
      Kind::Kick => Self::Kick(read::<TargetContent>(content)?.user),
      Kind::AppointAdmin => Self::AppointAdmin(read::<TargetContent>(content)?.user),
      Kind::DismissAdmin => Self::DismissAdmin(read::<TargetContent>(content)?.user),
      Kind::Grant => Self::Grant(read(content)?),
      Kind::Revoke => Self::Revoke(read(content)?),
      Kind::RevokeInvite => Self::RevokeInvite(read::<RevokeInviteContent>(content)?.token_id),
      Kind::Settings => Self::Settings(read(content)?),
      Kind::ServerKey => Self::ServerKey(read(content)?),
      Kind::TransferOwnership => Self::Transfer(read::<TransferContent>(content)?.to),
      Kind::AcceptOwnership => Self::Accept(read::<AcceptContent>(content)?.transfer),
      Kind::SuccessionVote => Self::Vote(read::<VoteContent>(content)?.candidate),
      Kind::ProfileOffer
      | Kind::Message
      | Kind::Redact
      | Kind::Leave
      | Kind::SuccessionClaim
      | Kind::SuccessionClose => Self::Unread,
      Kind::EpochKey => Self::EpochKey(Box::new(read(content)?)),
    })
  }
}

/// The parts of an event the rules read.
pub(crate) struct Deed<'a> {
  pub id: EventId,
  pub kind: Kind,
  pub sender: &'a UserId,
  pub content: &'a Content,
  /// Its place in the room's order.
  pub place: usize,
}

fn is_account(user: &UserId) -> bool {
  matches!(user.local(), Local::Account(_))
}

impl State {
  pub(crate) fn created(room: RoomId, creator: &UserId, keys: ServerKeys) -> Self {
    let member = Member {
      grants: INVITED.into(),
      joined: 0,
      sponsor: None,
    };
    Self {
      room,
      owner: creator.clone(),
      reign: 0,
      members: BTreeMap::from([(creator.clone(), member)]),
      admins: BTreeSet::new(),
      settings: Settings::default(),
      servers: BTreeMap::from([(creator.server().clone(), keys)]),
      transfer: None,
      succession: Succession::default(),
      epochs: BTreeMap::new(),
      epoch: None,
      used_tokens: BTreeSet::new(),
      revoked_tokens: BTreeMap::new(),
    }
  }

  /// The servers that have a member now.
  pub fn current_servers(&self) -> BTreeSet<&ServerName> {
    self.members.keys().map(UserId::server).collect()
  }

  /// Whether the servers changed since the latest epoch, so a new one is due before anything more is written.
  pub fn needs_epoch(&self) -> bool {
    let current = self.current_servers();
    self.epoch.as_ref().is_none_or(|(_, servers)| !servers.iter().eq(current))
  }

  /// The epochs each server is still to be handed: none where the room keeps its history from newcomers.
  pub fn owed_history(&self) -> BTreeMap<&ServerName, BTreeSet<EventId>> {
    let mut owed: BTreeMap<&ServerName, BTreeSet<EventId>> = BTreeMap::new();
    if !self.settings.history_visible {
      return owed;
    }
    for server in self.current_servers() {
      for (epoch, holders) in &self.epochs {
        if !holders.contains(server) {
          owed.entry(server).or_default().insert(*epoch);
        }
      }
    }
    owed
  }

  fn serves(&self, server: &ServerName) -> bool {
    self.members.keys().any(|member| member.server() == server)
  }

  /// What `user` may do now: everything for the owner, and for a supervisor what its person may do of
  /// [`SUPERVISOR`].
  pub fn permissions(&self, user: &UserId) -> BTreeSet<Permission> {
    if *user == self.owner {
      return ALL.into();
    }
    match self.members.get(user) {
      Some(Member {
        sponsor: Some(person),
        ..
      }) => {
        let held = self.permissions(person);
        SUPERVISOR.into_iter().filter(|permission| held.contains(permission)).collect()
      }
      Some(member) => member.grants.clone(),
      None => BTreeSet::new(),
    }
  }

  fn may(&self, user: &UserId, permission: Permission) -> bool {
    self.permissions(user).contains(&permission)
  }

  /// The owner before an admin before a member before anyone else: the smaller stands higher.
  pub(crate) fn rank(&self, user: &UserId) -> u8 {
    match user {
      user if *user == self.owner => 0,
      user if self.admins.contains(user) => 1,
      user if self.members.contains_key(user) => 2,
      _ => 3,
    }
  }

  /// Whether `user` is the owner or an admin.
  pub fn moderates(&self, user: &UserId) -> bool {
    self.rank(user) <= 1
  }

  /// Who votes in a succession: the admins, or every person where there is none; never the owner.
  pub fn voters(&self) -> BTreeSet<&UserId> {
    if !self.admins.is_empty() {
      return self.admins.iter().collect();
    }
    self.members.keys().filter(|user| is_account(user) && **user != self.owner).collect()
  }

  fn is_voter(&self, user: &UserId) -> bool {
    self.voters().contains(user)
  }

  fn majority(&self, among: impl Iterator<Item = bool>) -> bool {
    among.filter(|counted| *counted).count() * 2 > self.voters().len()
  }

  /// A person of the room other than the owner, who may take the room over or be managed.
  fn is_other_person(&self, user: &UserId) -> bool {
    is_account(user) && *user != self.owner && self.members.contains_key(user)
  }

  fn earliest<'a>(&self, among: impl Iterator<Item = &'a UserId>) -> Option<&'a UserId> {
    among.min_by_key(|user| self.members.get(user).map(|member| member.joined))
  }

  /// Whom a close makes the owner, where it can name one.
  fn successor(&self) -> Option<UserId> {
    match self.settings.succession_mode {
      SuccessionMode::JoinOrder => self.earliest(self.voters().into_iter()).cloned(),
      SuccessionMode::Vote => {
        let voters = self.voters();
        let mut count: BTreeMap<&UserId, usize> = BTreeMap::new();
        for (voter, candidate) in &self.succession.votes {
          if voters.contains(voter) && self.is_other_person(candidate) {
            *count.entry(candidate).or_default() += 1;
          }
        }
        let most = count.values().copied().max()?;
        self
          .earliest(count.into_iter().filter(|(_, votes)| *votes == most).map(|(user, _)| user))
          .cloned()
      }
    }
  }

  /// Whether the sender may do this in this state. Signatures, the graph and a countersignature are not judged
  /// here.
  pub(crate) fn permits(&self, deed: &Deed<'_>) -> bool {
    let sender = deed.sender;
    if deed.kind == Kind::Join {
      return self.admits(deed);
    }
    let Some(member) = self.members.get(sender) else {
      return false;
    };
    let owner = *sender == self.owner;
    match deed.content {
      Content::Unread => match deed.kind {
        Kind::Message => {
          self.may(sender, Permission::Write)
            && (member.sponsor.is_none() || self.settings.supervisors_allowed)
        }
        Kind::Redact => false,
        Kind::Leave => !owner,
        Kind::SuccessionClaim => self.is_voter(sender),
        Kind::SuccessionClose => {
          self.succession.open && self.is_voter(sender) && self.successor().is_some()
        }
        _ => true,
      },
      Content::Create(_) | Content::Join(_) => false,
      Content::Redact(target) => target
        .as_ref()
        .is_some_and(|target| target == sender || self.may(sender, Permission::Redact)),
      Content::Kick(target) => {
        let Some(removed) = self.members.get(target) else {
          return false;
        };
        let own = removed.sponsor.as_ref() == Some(sender);
        let above = self.rank(sender) <= self.rank(target);
        *target != self.owner && target != sender && (own || (above && self.may(sender, Permission::Kick)))
      }
      Content::RevokeInvite(_) => true,
      Content::Grant(change) | Content::Revoke(change) => {
        let held = self.permissions(sender);
        self.moderates(sender) && self.is_other_person(&change.user) && change.permissions.is_subset(&held)
      }
      Content::AppointAdmin(user) => owner && self.is_other_person(user),
      Content::DismissAdmin(user) => owner && self.admins.contains(user),
      Content::Settings(change) => owner || (!change.is_owners() && self.may(sender, Permission::Settings)),
      Content::ServerKey(rotation) => self
        .servers
        .get(sender.server())
        .is_some_and(|keys| rotation.verify(sender.server(), &keys.signing).is_ok()),
      Content::Transfer(to) => owner && self.is_other_person(to),
      Content::Accept(transfer) => {
        self.transfer.as_ref() == Some(&(*transfer, sender.clone())) && self.is_other_person(sender)
      }
      Content::Vote(candidate) => {
        self.succession.open
          && self.is_voter(sender)
          && !self.succession.votes.contains_key(sender)
          && self.is_other_person(candidate)
      }
      Content::EpochKey(epoch) => self.takes_epoch(epoch),
    }
  }

  // Drawn for exactly the servers in the room, with history only where newcomers may read it.
  fn takes_epoch(&self, epoch: &EpochKeyContent) -> bool {
    let history = &epoch.history;
    epoch.servers.iter().eq(self.current_servers())
      && epoch.keys.keys().eq(&epoch.servers)
      && (history.is_empty() || self.settings.history_visible)
      && history.iter().all(|(earlier, sealed)| {
        self.epochs.contains_key(earlier) && sealed.keys().all(|server| epoch.servers.contains(server))
      })
  }

  // A person comes in on a token, a supervisor on its own person's word.
  fn admits(&self, deed: &Deed<'_>) -> bool {
    let Content::Join(join) = deed.content else {
      return false;
    };
    let sender = deed.sender;
    let server = sender.server();
    if self.serves(server) && self.servers.get(server) != Some(&join.keys) {
      return false;
    }
    // The creator is a member from the create on, and its own join changes nothing.
    if *sender == self.owner {
      return join.token.is_none() && join.owner.is_none();
    }
    if self.members.contains_key(sender) {
      return false;
    }
    if !is_account(sender) {
      return join.token.is_none()
        && self.settings.supervisors_allowed
        && join.owner.as_ref().is_some_and(|person| {
          is_account(person) && person.server() == server && self.may(person, Permission::BringSupervisor)
        });
    }
    let (Some(token), None) = (&join.token, &join.owner) else {
      return false;
    };
    let claims = &token.claims;
    let revoked = self
      .revoked_tokens
      .get(&claims.token_id)
      .is_some_and(|by| by.moderator || by.members.contains(&claims.issuer));
    claims.room == self.room
      && !revoked
      && !self.used_tokens.contains(&claims.token_id)
      && self.may(&claims.issuer, Permission::Invite)
      && claims.grants.is_subset(&self.permissions(&claims.issuer))
      && self
        .servers
        .get(&claims.issuer_server)
        .is_some_and(|keys| token.verify(&keys.signing).is_ok())
  }

  /// Changes the state as a permitted event does. What a concurrent event already took away stays away.
  pub(crate) fn apply(&mut self, deed: &Deed<'_>) {
    let sender = deed.sender;
    match deed.content {
      Content::Create(_) | Content::Redact(_) => {}
      Content::Unread => match deed.kind {
        Kind::Leave => self.remove(sender),
        Kind::SuccessionClaim => {
          self.succession.claims.insert(sender.clone());
          let claimed = self.voters().into_iter().map(|voter| self.succession.claims.contains(voter));
          self.succession.open |= self.majority(claimed);
        }
        Kind::SuccessionClose => {
          if let (true, Some(next)) = (self.succession.open, self.successor()) {
            self.hand_over(next);
          }
        }
        _ => {}
      },
      Content::Join(join) => self.take_in(deed, join),
      Content::Kick(target) => self.remove(target),
      Content::RevokeInvite(token) => {
        let moderator = self.moderates(sender);
        let revocation = self.revoked_tokens.entry(*token).or_default();
        revocation.moderator |= moderator;
        revocation.members.insert(sender.clone());
      }
      Content::Grant(change) => {
        if let Some(member) = self.members.get_mut(&change.user) {
          member.grants.extend(&change.permissions);
        }
      }
      Content::Revoke(change) => {
        if let Some(member) = self.members.get_mut(&change.user) {
          member.grants.retain(|held| !change.permissions.contains(held));
        }
      }
      Content::AppointAdmin(user) => {
        if self.is_other_person(user) {
          self.admins.insert(user.clone());
        }
      }
      Content::DismissAdmin(user) => {
        self.admins.remove(user);
      }
      Content::Settings(change) => change.apply(&mut self.settings),
      Content::ServerKey(rotation) => {
        self.servers.insert(sender.server().clone(), rotation.keys);
      }
      Content::Transfer(to) => self.transfer = Some((deed.id, to.clone())),
      Content::Accept(transfer) => {
        if self.transfer.as_ref() == Some(&(*transfer, sender.clone())) && self.is_other_person(sender) {
          self.hand_over(sender.clone());
        }
      }
      Content::Vote(candidate) => {
        if !self.succession.open || self.succession.votes.contains_key(sender) {
          return;
        }
        self.succession.votes.insert(sender.clone(), candidate.clone());
        let voters = self.voters();
        let backing = voters.iter().map(|voter| self.succession.votes.get(*voter) == Some(candidate));
        let early = self.settings.succession_mode == SuccessionMode::Vote && self.settings.vote_early_close;
        if early && self.majority(backing) && self.is_other_person(candidate) {
          self.hand_over(candidate.clone());
        }
      }
      Content::EpochKey(epoch) => self.open_epoch(deed.id, epoch),
    }
  }

  // A concurrent removal may have taken out a server the key was sealed to, which then holds nothing here.
  fn open_epoch(&mut self, id: EventId, epoch: &EpochKeyContent) {
    let current: BTreeSet<ServerName> = self.current_servers().into_iter().cloned().collect();
    self.epochs.insert(id, &epoch.servers & &current);
    for (earlier, sealed) in &epoch.history {
      if let Some(holders) = self.epochs.get_mut(earlier) {
        holders.extend(sealed.keys().filter(|server| current.contains(server)).cloned());
      }
    }
    self.epoch = Some((id, epoch.servers.clone()));
  }

  fn take_in(&mut self, deed: &Deed<'_>, join: &JoinContent) {
    let server = deed.sender.server();
    if !self.serves(server) {
      self.servers.insert(server.clone(), join.keys);
    }
    if let Some(token) = &join.token {
      self.used_tokens.insert(token.claims.token_id);
    }
    let grants = join.token.as_ref().map(|token| token.claims.grants.clone()).unwrap_or_default();
    self.members.entry(deed.sender.clone()).or_insert_with(|| Member {
      grants,
      joined: deed.place,
      sponsor: join.owner.clone(),
    });
  }

  // Takes a member out with the supervisors it brought. The owner is out of reach.
  fn remove(&mut self, user: &UserId) {
    if *user == self.owner {
      return;
    }
    let gone: Vec<UserId> = self
      .members
      .iter()
      .filter(|(name, member)| *name == user || member.sponsor.as_ref() == Some(user))
      .map(|(name, _)| name.clone())
      .collect();
    for name in gone {
      self.members.remove(&name);
      self.admins.remove(&name);
      if self.transfer.as_ref().is_some_and(|(_, to)| *to == name) {
        self.transfer = None;
      }
    }
    // A server that left is handed the keys anew if it comes back.
    let current: BTreeSet<ServerName> = self.current_servers().into_iter().cloned().collect();
    for holders in self.epochs.values_mut() {
      holders.retain(|server| current.contains(server));
    }
  }

  fn hand_over(&mut self, next: UserId) {
    self.admins.remove(&next);
    self.owner = next;
    self.reign += 1;
    self.transfer = None;
    self.succession = Succession::default();
  }
}
