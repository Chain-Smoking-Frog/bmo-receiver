//! A federated room's members, rights and settings: what they are, what an account of this server changes of
//! them, and what a change leaves to do in the room as it is kept here.

use std::collections::{BTreeMap, BTreeSet};

use ::federation::events::{Event, Kind, PermissionsContent, ProfileContent};
use ::federation::ids::{EventId, Local, RoomId, UserId};
use ::federation::permissions::Permission;
use ::federation::resolve::{Resolution, resolve};
use ::federation::settings::SettingsChange;
use ::federation::tokens::TokenId;
use serde_json::{Value, json};

use super::intake::{self, NotTaken};
use super::{Federation, incoming, store};
use crate::receiver::Receiver;
use crate::store::{Fault, all, one, run};

/// One change an account makes to a room.
pub enum Change {
  Settings(SettingsChange),
  Appoint(UserId),
  Dismiss(UserId),
  /// The permissions a member holds from now on.
  Grants(UserId, BTreeSet<Permission>),
  Kick(UserId),
  Leave,
  RevokeInvite(TokenId),
  Transfer(UserId),
  Accept,
  Vote(UserId),
}

async fn read(
  receiver: &Receiver,
  chat: i64,
) -> Result<(&Federation, RoomId, Vec<Event>, Resolution), NotTaken> {
  let federation = receiver.federation().ok_or(NotTaken::NoRoom)?;
  let room = store::room_of(receiver.db(), chat).await?.ok_or(NotTaken::NoRoom)?;
  let events = store::events(receiver.db(), room).await?;
  let known = resolve(room, &events)?;

  Ok((federation, room, events, known))
}

fn member(user: &UserId) -> Value {
  json!({ "user": user })
}

// The events that make a change, in order: none where the room stands so already.
fn written(known: &Resolution, change: Change) -> Result<Vec<(Kind, Value)>, NotTaken> {
  let unwritten = |why: serde_json::Error| NotTaken::Store(Fault::new(why.to_string()));

  Ok(match change {
    Change::Settings(change) => vec![(Kind::Settings, serde_json::to_value(change).map_err(unwritten)?)],
    Change::Appoint(user) => vec![(Kind::AppointAdmin, member(&user))],
    Change::Dismiss(user) => vec![(Kind::DismissAdmin, member(&user))],
    Change::Kick(user) => vec![(Kind::Kick, member(&user))],
    Change::Leave => vec![(Kind::Leave, json!({}))],
    Change::RevokeInvite(token_id) => vec![(Kind::RevokeInvite, json!({ "token_id": token_id }))],
    Change::Transfer(to) => vec![(Kind::TransferOwnership, json!({ "to": to }))],
    Change::Accept => {
      let (transfer, _) = known.state.transfer.as_ref().ok_or(NotTaken::Denied)?;

      vec![(Kind::AcceptOwnership, json!({ "transfer": transfer }))]
    }
    Change::Vote(candidate) => vec![(Kind::SuccessionVote, json!({ "candidate": candidate }))],
    Change::Grants(user, wanted) => {
      let held = &known.state.members.get(&user).ok_or(NotTaken::Denied)?.grants;
      let taken: BTreeSet<Permission> = held.difference(&wanted).copied().collect();
      let given: BTreeSet<Permission> = wanted.difference(held).copied().collect();
      let mut events = Vec::new();
      for (kind, permissions) in [(Kind::Revoke, taken), (Kind::Grant, given)] {
        if !permissions.is_empty() {
          let content = PermissionsContent {
            user: user.clone(),
            permissions,
          };
          events.push((kind, serde_json::to_value(content).map_err(unwritten)?));
        }
      }

      events
    }
  })
}

/// Makes a change to the room under `chat` as `account`, where the room's rules permit it.
pub async fn change(receiver: &Receiver, chat: i64, account: i64, change: Change) -> Result<(), NotTaken> {
  let (federation, room, _, known) = read(receiver, chat).await?;
  let sender = UserId::account(account, federation.name.clone())?;
  if !known.state.members.contains_key(&sender) {
    return Err(NotTaken::Denied);
  }
  // A revocation by anyone else would stand in the room and take nothing back.
  if let Change::RevokeInvite(token) = change
    && !known.state.moderates(&sender)
    && !store::issued(receiver.db(), room, token, &sender).await?
  {
    return Err(NotTaken::Denied);
  }
  for (kind, content) in written(&known, change)? {
    intake::emit(receiver.db(), federation, room, sender.clone(), kind, content).await?;
  }

  incoming::apply(receiver, room).await
}

/// An account is being taken out of the room under `chat`: where that is a federated room it is a member of, it
/// leaves it for every server. The owner cannot.
pub async fn departing(receiver: &Receiver, chat: i64, account: i64) -> Result<(), NotTaken> {
  let Some(federation) = receiver.federation() else { return Ok(()) };
  let Some(room) = store::room_of(receiver.db(), chat).await? else { return Ok(()) };
  let known = resolve(room, &store::events(receiver.db(), room).await?)?;
  let user = UserId::account(account, federation.name.clone())?;
  if known.state.members.contains_key(&user) {
    intake::emit(receiver.db(), federation, room, user, Kind::Leave, json!({})).await?;
    incoming::apply(receiver, room).await?;
  }

  Ok(())
}

/// Brings the room as it is kept here in line with its events: its title, and the accounts and supervisors of this
/// server that are members no longer.
pub async fn settle(
  receiver: &Receiver,
  federation: &Federation,
  chat: i64,
  events: &[Event],
  known: &Resolution,
) -> Result<(), NotTaken> {
  let db = receiver.db();
  let title = &known.state.settings.title;
  let kept =
    one(db, r#"SELECT "title" FROM "chat_titles" WHERE "chat_id" = $1"#, vec![chat.into()]).await?;
  let kept = kept.map(|row| row.try_get::<String>("", "title")).transpose().map_err(Fault::from)?;
  let mut changed = false;
  if !title.is_empty() && kept.as_ref() != Some(title) {
    crate::receiver::rows::set_chat_title(db, chat, title).await?;
    changed = true;
  }

  let gone: BTreeSet<&UserId> = events
    .iter()
    .filter(|event| event.body.kind == Kind::Join && event.body.origin == federation.name)
    .map(|event| &event.body.sender)
    .filter(|user| !known.state.members.contains_key(user))
    .collect();
  for user in gone {
    match user.local() {
      Local::Account(account) => {
        changed |= crate::accounts::take_out(db, chat, *account, *account).await?;
      }
      Local::Supervisor(name) => {
        let sql = r#"DELETE FROM "room_supervisors" WHERE "chat_id" = $1 AND "supervisor" = $2"#;
        changed |= run(db, sql, vec![chat.into(), name.clone().into()]).await? > 0;
      }
    }
  }
  if changed {
    crate::relations::room_changed(receiver, chat).await;
  }

  Ok(())
}

// The name each member offered last.
fn offered(events: &[Event], known: &Resolution) -> Result<BTreeMap<UserId, String>, NotTaken> {
  let mut found = BTreeMap::new();
  for event in events {
    found.insert(event.id()?, event);
  }
  let mut names = BTreeMap::new();
  for id in &known.order {
    let offer = found
      .get(id)
      .filter(|event| event.body.kind == Kind::ProfileOffer && known.is_valid(id));
    if let Some(event) = offer
      && let Ok(profile) = serde_json::from_value::<ProfileContent>(event.body.content.clone())
    {
      names.insert(event.body.sender.clone(), profile.name);
    }
  }

  Ok(names)
}

/// The room under `chat` as `GET /rooms/{roomId}/federation` answers it.
pub async fn view(receiver: &Receiver, chat: i64) -> Result<Value, NotTaken> {
  let (federation, room, events, known) = read(receiver, chat).await?;
  let names = offered(&events, &known)?;
  let state = &known.state;
  let mut joined: Vec<_> = state.members.iter().collect();
  joined.sort_by_key(|(_, member)| member.joined);
  let members: Vec<Value> = joined
    .into_iter()
    .map(|(user, member)| {
      json!({
        "user": user,
        "name": names.get(user),
        "server": user.server(),
        "sponsor": member.sponsor,
        "grants": member.grants,
        "permissions": state.permissions(user),
      })
    })
    .collect();
  let sql = r#"SELECT "server" FROM "federation_outbox" WHERE "room_id" = $1 GROUP BY "server""#;
  let behind: Vec<String> = all(receiver.db(), sql, vec![room.to_string().into()])
    .await?
    .iter()
    .map(|row| row.try_get::<String>("", "server"))
    .collect::<Result<_, _>>()
    .map_err(Fault::from)?;
  let transfer: Option<(&EventId, &UserId)> = state.transfer.as_ref().map(|(event, to)| (event, to));

  Ok(json!({
    "room": room,
    "server": federation.name,
    "owner": state.owner,
    "admins": state.admins,
    "members": members,
    "settings": state.settings,
    "transfer": transfer.map(|(event, to)| json!({ "event": event, "to": to })),
    "succession": {
      "claims": state.succession.claims,
      "open": state.succession.open,
      "votes": state.succession.votes,
      "voters": state.voters(),
    },
    "servers": state.current_servers(),
    // Servers that have not yet been sent everything.
    "behind": behind,
  }))
}
