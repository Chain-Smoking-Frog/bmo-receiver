//! A federated room as a person of this server makes, shares and comes into it.

use std::collections::BTreeSet;

use ::federation::events::{Body, Event, JoinContent, Kind};
use ::federation::ids::{EventId, RoomId, ServerName, UserId};
use ::federation::permissions::{INVITED, Permission};
use ::federation::resolve::{Resolution, resolve};
use ::federation::tokens::{InviteClaims, InviteCode, InviteToken, TokenId};
use reqwest::Method;
use serde::Deserialize;
use serde_json::json;

use super::intake::{self, Events, NotTaken};
use super::keys::drawn;
use super::{Federation, incoming, profiles, store, supervisors};
use crate::now_ms;
use crate::receiver::Receiver;
use crate::roads::{Road, providers};
use crate::store::{Fault, run};

// The most servers a code names to come in through.
const CODE_SERVERS: usize = 3;
// The most pages of events asked of a server while coming in.
const PAGES: usize = 1000;
/// How long a code stands where none is asked for, and the longest one may be asked for, in hours.
pub const CODE_HOURS: (u32, u32) = (24, 720);

#[derive(Debug, thiserror::Error)]
pub enum Unmade {
  #[error("this server joins no federated rooms")]
  Off,
  #[error("the code is no invite code")]
  Code,
  #[error("no server of the code took the join: {0}")]
  Unreached(String),
  #[error(transparent)]
  NotTaken(#[from] NotTaken),
}

impl From<Fault> for Unmade {
  fn from(why: Fault) -> Self {
    Self::NotTaken(why.into())
  }
}

impl From<::federation::Error> for Unmade {
  fn from(why: ::federation::Error) -> Self {
    Self::NotTaken(why.into())
  }
}

fn federation(receiver: &Receiver) -> Result<&Federation, Unmade> {
  receiver.federation().map(|federation| &**federation).ok_or(Unmade::Off)
}

async fn known(receiver: &Receiver, room: RoomId) -> Result<Resolution, Unmade> {
  Ok(resolve(room, &store::events(receiver.db(), room).await?)?)
}

// The room as this receiver keeps one: a record room on the federated road alone, `account` its member.
async fn open(receiver: &Receiver, room: RoomId, account: i64) -> Result<i64, Unmade> {
  let db = receiver.db();
  let chat = match store::chat_of(db, room).await? {
    Some(chat) => chat,
    None => {
      let title = known(receiver, room).await?.state.settings.title;
      let chat = crate::roads::record::next_room(db).await?;
      let record = Road::Record.key();
      run(
        db,
        r#"INSERT INTO "provider_rooms" ("provider", "room_id", "chat_id", "title") VALUES ($1, $2, $3, $4)"#,
        vec![record.into(), chat.to_string().into(), chat.into(), title.clone().into()],
      )
      .await?;
      providers::choose(db, chat, &[Road::Federation.key().to_owned()]).await?;
      crate::receiver::rows::set_chat_title(db, chat, &title).await?;
      store::keep_room(db, room, Some(chat), now_ms()).await?;

      chat
    }
  };
  crate::accounts::let_in(db, chat, account, account).await?;
  crate::relations::room_changed(receiver, chat).await;

  Ok(chat)
}

/// A new federated room, `account` its owner: its number here.
pub async fn create(receiver: &Receiver, account: i64, title: &str) -> Result<i64, Unmade> {
  let federation = federation(receiver)?;
  let secret = federation.keys()?.current();
  let owner = UserId::account(account, federation.name.clone())?;
  let create = Body {
    room: None,
    kind: Kind::Create,
    sender: owner.clone(),
    origin: federation.name.clone(),
    prev: Vec::new(),
    auth: Vec::new(),
    depth: 0,
    content: json!({ "keys": secret.public() }),
    origin_ts: now_ms(),
  }
  .sign(&secret)?;
  let room = create.room_id()?;
  store::keep_room(receiver.db(), room, None, now_ms()).await?;
  store::keep_event(receiver.db(), room, &create, now_ms()).await?;
  let join = json!({ "keys": secret.public() });
  intake::emit(receiver.db(), federation, room, owner.clone(), Kind::Join, join).await?;
  let settings = json!({ "title": title });
  intake::emit(receiver.db(), federation, room, owner, Kind::Settings, settings).await?;
  let chat = open(receiver, room, account).await?;
  profiles::offer(receiver, room, account).await?;
  supervisors::bring(receiver, room, chat, account).await?;

  Ok(chat)
}

/// A code that lets one server's person into the room kept as `chat`, and until when.
pub async fn invite(
  receiver: &Receiver,
  chat: i64,
  account: i64,
  grants: Option<BTreeSet<Permission>>,
  hours: u32,
) -> Result<(String, TokenId, i64), Unmade> {
  let federation = federation(receiver)?;
  let room = store::room_of(receiver.db(), chat).await?.ok_or(NotTaken::NoRoom)?;
  let known = known(receiver, room).await?;
  let issuer = UserId::account(account, federation.name.clone())?;
  let held = known.state.permissions(&issuer);
  let grants = grants.unwrap_or_else(|| INVITED.into());
  if !held.contains(&Permission::Invite) || !grants.is_subset(&held) {
    return Err(NotTaken::Denied.into());
  }
  let mut token_id = [0; 16];
  token_id.copy_from_slice(&drawn()[..16]);
  let expires_at = now_ms() + i64::from(hours.clamp(1, CODE_HOURS.1)) * 3_600_000;
  let claims = InviteClaims {
    token_id: TokenId(token_id),
    room,
    issuer,
    issuer_server: federation.name.clone(),
    grants,
    expires_at,
  };
  let token = InviteToken::signed(claims, &intake::secret_in(federation, &known)?)?;
  let others = servers_of(&known).into_iter().filter(|server| *server != federation.name);
  let servers = std::iter::once(federation.name.clone()).chain(others).take(CODE_SERVERS).collect();

  let token_id = token.claims.token_id;
  store::keep_invite(receiver.db(), room, token_id, &token.claims.issuer).await?;
  let code = InviteCode {
    room,
    token,
    servers,
  };

  Ok((code.encode()?, token_id, expires_at))
}

fn servers_of(known: &Resolution) -> Vec<ServerName> {
  known.state.current_servers().into_iter().cloned().collect()
}

// This server's join on `token`, written after `prev`.
fn written(
  federation: &Federation,
  room: RoomId,
  user: UserId,
  token: InviteToken,
  (prev, depth): (Vec<EventId>, u64),
  secret: &::federation::keys::ServerSecret,
) -> Result<Event, Unmade> {
  let content = JoinContent {
    keys: secret.public(),
    token: Some(token),
    owner: None,
  };

  Ok(
    Body {
      room: Some(room),
      kind: Kind::Join,
      sender: user,
      origin: federation.name.clone(),
      prev,
      auth: Vec::new(),
      depth,
      content: serde_json::to_value(content).map_err(|_| Unmade::Code)?,
      origin_ts: now_ms(),
    }
    .sign(secret)?,
  )
}

#[derive(Deserialize)]
struct Place {
  prev: Vec<EventId>,
  depth: u64,
}

// Comes into a room through one of its servers: asks where the join follows, sends it and takes in every event.
async fn through(
  receiver: &Receiver,
  server: &ServerName,
  room: RoomId,
  user: &UserId,
  token: &InviteToken,
) -> Result<(), Unmade> {
  let federation = federation(receiver)?;
  let secret = federation.keys()?.current();
  let path = format!("/federation/v1/rooms/{room}/join");
  let unreached = |why: super::client::Unreached| Unmade::Unreached(why.to_string());
  let asked = json!({ "token": token });
  let place: Place = federation
    .client
    .ask(server, Method::POST, &path, &asked, &secret)
    .await
    .map_err(unreached)?;
  let join = written(federation, room, user.clone(), token.clone(), (place.prev, place.depth), &secret)?;
  let sent = json!({ "join": join });
  let mut answer: Events = federation
    .client
    .ask(server, Method::POST, &path, &sent, &secret)
    .await
    .map_err(unreached)?;
  store::keep_room(receiver.db(), room, None, now_ms()).await?;
  for _ in 0..PAGES {
    let more = answer.more;
    intake::take(receiver, room, answer.events, Some(server)).await?;
    if !more {
      break;
    }
    let held = store::events(receiver.db(), room).await?;
    answer = intake::missing_of(receiver, room, server, &held).await?;
  }
  if !known(receiver, room).await?.state.members.contains_key(user) {
    return Err(Unmade::Unreached(format!("{server} answered a room without the join")));
  }

  Ok(())
}

/// `account` comes into the room a code names: its number here.
pub async fn join(receiver: &Receiver, account: i64, code: &str) -> Result<i64, Unmade> {
  let federation = federation(receiver)?;
  let code = InviteCode::decode(code).map_err(|_| Unmade::Code)?;
  let room = code.room;
  let user = UserId::account(account, federation.name.clone())?;
  let here = match store::holds(receiver.db(), room).await? {
    true => Some(known(receiver, room).await?),
    false => None,
  }
  .filter(|known| known.state.current_servers().contains(&federation.name));

  match here {
    Some(known) if known.state.members.contains_key(&user) => {}
    // A server already in the room takes its own person in.
    Some(known) => {
      let secret = intake::secret_in(federation, &known)?;
      let place = intake::join_place(receiver, room, &code.token).await?;
      let join = written(federation, room, user.clone(), code.token.clone(), place, &secret)?;
      intake::accept_join(receiver, room, join, &secret.public().signing).await?;
    }
    None => {
      let mut failed = "the code names no other server".to_owned();
      let mut came = false;
      for server in code.servers.iter().filter(|server| **server != federation.name) {
        match through(receiver, server, room, &user, &code.token).await {
          Ok(()) => {
            came = true;
            break;
          }
          Err(why) => failed = why.to_string(),
        }
      }
      if !came {
        store::drop_room(receiver.db(), room).await?;

        return Err(Unmade::Unreached(failed));
      }
    }
  }
  let chat = open(receiver, room, account).await?;
  profiles::offer(receiver, room, account).await?;
  supervisors::bring(receiver, room, chat, account).await?;
  incoming::apply(receiver, room).await?;

  Ok(chat)
}
