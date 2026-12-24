//! A room added on a chat service (docs/receiver.md, 「Adding a room」): what a service offers for it, read off what
//! it declares and never off its name, and the room kept with its title and its list of providers, the service it
//! was chosen on and the room's record; and the voice a service answers a room by (「A room's chat providers」).

use std::collections::BTreeSet;

use bmo_chat_client::{ChatCapability, ChatDeclaration, ChatModeStanding, ChatVoice};
use sea_orm::{ConnectionTrait, DatabaseConnection, TransactionTrait};

use super::{Road, Roads, providers};
use crate::receiver::rows;
use crate::{Fault, chat_ids, holds_room, now_ms, one, run};

/// Whether a service lists the rooms its account is in, as it declares.
pub fn lists_rooms(declared: &ChatDeclaration) -> bool {
  can(declared, ChatCapability::RoomList)
}

/// Whether a service declares a capability: listing its contacts, or starting a conversation of a shape.
pub fn can(declared: &ChatDeclaration, capability: ChatCapability) -> bool {
  declared.can.contains(&capability)
}

/// Whether a room was added from a chat service.
pub async fn is_added<C: ConnectionTrait>(db: &C, chat_id: i64) -> Result<bool, Fault> {
  holds_room(db, "added_rooms", chat_id).await
}

/// Every room added through the person's account `account` (docs/receiver.md, 「Adding a room」).
pub async fn through(db: &DatabaseConnection, account: i64) -> Result<BTreeSet<i64>, Fault> {
  chat_ids(
    db,
    r#"SELECT "chat_id" FROM "added_rooms" WHERE "added_through" = $1"#,
    vec![account.into()],
  )
  .await
}

/// Once at start, every room recorded before the record named the account it was added through and the account that
/// added it given the one account rooms were added through and by then: `account`, the one the web unit links to the
/// deployment's own sender. The rows filled.
pub async fn unrecorded_filled(db: &DatabaseConnection, account: i64) -> Result<u64, Fault> {
  run(
    db,
    r#"UPDATE "added_rooms" SET "added_through" = COALESCE("added_through", $1), "added_by" = COALESCE("added_by", $1)
       WHERE "added_through" IS NULL OR "added_by" IS NULL"#,
    vec![account.into()],
  )
  .await
}

/// The account that added the room from a chat service, an owner of the room; none for a room not added from one,
/// or added before the adder was recorded and not filled yet.
pub async fn added_by<C: ConnectionTrait>(db: &C, chat_id: i64) -> Result<Option<i64>, Fault> {
  Ok(
    one(db, r#"SELECT "added_by" FROM "added_rooms" WHERE "chat_id" = $1"#, vec![chat_id.into()])
      .await?
      .and_then(|row| row.try_get::<Option<i64>>("", "added_by").ok().flatten()),
  )
}

/// The person's account the room was added through; none for a room not added from a chat service, or added
/// through no account named.
pub async fn added_through<C: ConnectionTrait>(db: &C, chat_id: i64) -> Result<Option<i64>, Fault> {
  Ok(
    one(
      db,
      r#"SELECT "added_through" FROM "added_rooms" WHERE "chat_id" = $1"#,
      vec![chat_id.into()],
    )
    .await?
    .and_then(|row| row.try_get::<Option<i64>>("", "added_through").ok().flatten()),
  )
}

/// Every room added from a chat service.
pub async fn every(db: &DatabaseConnection) -> Result<BTreeSet<i64>, Fault> {
  chat_ids(db, r#"SELECT "chat_id" FROM "added_rooms""#, vec![]).await
}

/// The key a voice is kept by, as the chat protocol names it (`human-avatar`, `bot-account`, and the rest).
pub fn voice_key(voice: ChatVoice) -> Option<String> {
  serde_json::to_value(voice).ok().and_then(|value| value.as_str().map(str::to_owned))
}

/// The voice a service stands on alone: `human-avatar` where that is the one mode it declares active. The owner's
/// own voice is never it, since that voice goes on the owner's words alone and is the one a read-only room takes.
pub fn sole_voice(declared: &ChatDeclaration) -> Option<ChatVoice> {
  let mut active = declared.modes.iter().filter(|mode| mode.standing == ChatModeStanding::Active);

  match (active.next(), active.next()) {
    (Some(mode), None) if mode.voice == ChatVoice::HumanAvatar => Some(mode.voice),
    _ => None,
  }
}

/// The voice the service under `key` answers a room by, the one a send that names none of its own goes in there
/// (docs/receiver.md, 「A room's chat providers」): [`reading_voice`], except that `human-avatar`, a person's own
/// account, is the voice only where the room's avatar switch is on (「A room's avatar switch」), and none where it
/// is off.
pub async fn voice_in(roads: &Roads, key: &str, chat_id: i64) -> Result<Option<ChatVoice>, String> {
  Ok(match reading_voice(roads, key, chat_id).await? {
    Some(ChatVoice::HumanAvatar) if !roads.avatar_on(chat_id).await => None,
    voice => voice,
  })
}

/// The voice the service under `key` reads a room by, whatever the room's avatar switch says: the default
/// answerer's, which is the service's own account where that is in the room and the owner's where it is not. Where
/// the service's answer for the room states modes, they decide it: none where they hold `bot-account` or
/// `own-account`, an account of the service's own, which the service answers in where it stands in the room, else
/// `human-avatar` where they hold it. Where it states none, the one voice the service stands on, else none.
pub async fn reading_voice(roads: &Roads, key: &str, chat_id: i64) -> Result<Option<ChatVoice>, String> {
  Ok(match roads.room_of(key, chat_id).await?.flatten().and_then(|room| room.modes) {
    Some(modes) if modes.iter().any(ones_own_voice) => None,
    Some(modes) => modes.contains(&ChatVoice::HumanAvatar).then_some(ChatVoice::HumanAvatar),
    None => roads.declaration_read(key).await?.as_ref().and_then(sole_voice),
  })
}

/// Whether a voice is one a chat service speaks with an account of its own: `bot-account`, the platform's official
/// bot interface, or `own-account`, an ordinary account of the provider's own held by no person. The other voices
/// are a person's account (`human-reader`, `human-avatar`) or no messenger at all (`direct`).
pub fn ones_own_voice(voice: &ChatVoice) -> bool {
  matches!(voice, ChatVoice::BotAccount | ChatVoice::OwnAccount)
}

/// Whether the chat service under `key` speaks in a room with an account of its own (docs/receiver.md, 「A room
/// read through a person's account」): its answer for the room holds one of its own voices among the voices the
/// room is read by, or, where it names no voices, its declaration has one standing active. Where it does, the
/// room's `identity` is that account's number, which is the number the agent's words are filed under there and
/// nobody's person's number; where it does not, the room is read through a person's account alone, and its
/// `identity` is that account's own number, which is that person's.
pub async fn speaks_in_its_own_account(roads: &Roads, key: &str, chat_id: i64) -> Result<bool, String> {
  Ok(match roads.room_of(key, chat_id).await?.flatten().and_then(|room| room.modes) {
    Some(modes) => modes.iter().any(ones_own_voice),
    None => roads.declaration_read(key).await?.is_some_and(|declared| {
      declared
        .modes
        .iter()
        .any(|mode| mode.standing == ChatModeStanding::Active && ones_own_voice(&mode.voice))
    }),
  })
}

/// Whether a room is one where nothing can be said in a chat service's own voice (docs/receiver.md, 「Console rooms
/// and accounts」): at least one road the room admits holds it, and every road holding it states the voices it has
/// there, in its answer for the room or in its declaration, with no account of its own among them
/// ([`speaks_in_its_own_account`]), so a notice sent there could go out only in a person's own account. A room the
/// record holds alone, one no road answers for, and one a road holding it states no voices of are not such rooms:
/// nothing says they are. To the roads reading strictly, a service that may hold the room and did not answer is an
/// error where no other can speak there.
pub async fn speechless(roads: &Roads, chat_id: i64) -> Result<bool, String> {
  let mut held = false;
  let mut unread = None;

  for key in roads.chats().names() {
    if !roads.admits(chat_id, key).await? {
      continue;
    }

    match roads.or_unread(speaks_where_held(roads, key, chat_id).await, &mut unread)? {
      Some(Some(true)) => return Ok(false),
      Some(Some(false)) => held = true,
      Some(None) | None => {}
    }
  }

  unread.map_or(Ok(held), Err)
}

// Whether the chat service under `key` can speak in a room with an account of its own, or states no voices there;
// none where it does not hold the room.
async fn speaks_where_held(roads: &Roads, key: &str, chat_id: i64) -> Result<Option<bool>, String> {
  if roads.held_on(key, chat_id).await?.is_none() {
    return Ok(None);
  }

  Ok(Some(
    !states_voices(roads, key, chat_id).await? || speaks_in_its_own_account(roads, key, chat_id).await?,
  ))
}

// Whether the chat service under `key` states the voices it has in a room: its answer for the room names them, or
// its declaration lists modes.
async fn states_voices(roads: &Roads, key: &str, chat_id: i64) -> Result<bool, String> {
  if roads.room_of(key, chat_id).await?.flatten().is_some_and(|room| room.modes.is_some()) {
    return Ok(true);
  }

  Ok(roads.declaration_read(key).await?.is_some_and(|declared| !declared.modes.is_empty()))
}

/// Why an agent with no account of its own in a room cannot answer it in the owner's account on one of its chat
/// services (docs/api.md, 「Rooms」, `ownerVoice`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnerVoiceBlocked {
  /// `owner-voice-inactive`, `room-read-only` or `avatar-off`.
  pub code: &'static str,
  /// The chat service's key.
  pub provider: String,
  /// The chat service's label.
  pub label: String,
  /// The service's own reason, where it gave one.
  pub reason: Option<String>,
}

/// Whether the owner's account answers a room on each chat service of its list: none where every one of them
/// takes it, else the first that does not, and why. A service that blocks it itself is told before the room's avatar
/// switch, which turning on would not mend; where none does and the switch is off, the first chat service of the list
/// is named with `avatar-off` and no reason. A room on the record alone is never blocked.
pub async fn owner_voice(
  db: &DatabaseConnection,
  roads: &Roads,
  chat_id: i64,
) -> Result<Option<OwnerVoiceBlocked>, Fault> {
  let mut first = None;

  for key in providers::listed(db, roads, chat_id).await?.providers {
    if roads.chats().road(&key).is_none() {
      continue;
    }

    let declared = roads.declaration(&key).await;
    let label = declared.as_ref().map_or_else(|| key.clone(), |declared| declared.label.clone());

    first.get_or_insert_with(|| (key.clone(), label.clone()));
    let avatar = declared.as_ref().and_then(|declared| {
      declared.modes.iter().find(|mode| mode.voice == ChatVoice::HumanAvatar).cloned()
    });

    match avatar {
      Some(mode) if mode.standing == ChatModeStanding::Active => {}
      mode => {
        return Ok(Some(OwnerVoiceBlocked {
          code: "owner-voice-inactive",
          provider: key,
          label,
          reason: mode.and_then(|mode| mode.reason),
        }));
      }
    }

    let stated = roads.room_of(&key, chat_id).await?.flatten().and_then(|room| room.modes);

    if stated.is_some_and(|modes| !modes.contains(&ChatVoice::HumanAvatar)) {
      return Ok(Some(OwnerVoiceBlocked {
        code: "room-read-only",
        provider: key,
        label,
        reason: None,
      }));
    }
  }

  Ok(match first {
    Some((provider, label)) if !roads.avatar_on(chat_id).await => Some(OwnerVoiceBlocked {
      code: "avatar-off",
      provider,
      label,
      reason: None,
    }),
    _ => None,
  })
}

/// A room added on the service under `key`, through the person's account `through` where one is named: its title
/// where one is given, and its list of providers set to that service and the record, in one write. Whether it was
/// added; a room added before is not, and nothing is written.
pub async fn add(
  db: &DatabaseConnection,
  chat_id: i64,
  key: &str,
  title: Option<&str>,
  through: Option<i64>,
  by: i64,
) -> Result<bool, Fault> {
  let transaction = db.begin().await.map_err(Fault::from)?;
  let added = run(
    &transaction,
    r#"INSERT INTO "added_rooms" ("chat_id", "added_at", "added_through", "added_by") VALUES ($1, $2, $3, $4)
       ON CONFLICT DO NOTHING"#,
    vec![chat_id.into(), now_ms().into(), through.into(), by.into()],
  )
  .await?;

  if added == 0 {
    transaction.rollback().await.map_err(Fault::from)?;

    return Ok(false);
  }

  if let Some(title) = title {
    rows::set_chat_title(&transaction, chat_id, title).await?;
  }

  providers::write_list(&transaction, chat_id, &[key.to_owned(), Road::Record.key().to_owned()]).await?;
  transaction.commit().await.map_err(Fault::from)?;

  Ok(true)
}
