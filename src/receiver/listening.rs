//! Whether the receiver listens to a room (docs/wake.md, 「Who reaches the session」; docs/store.md,
//! `allowed_chats` and `denied_chats`): the rooms the console's room list holds less the ones the owner denied; no
//! room is listened to for being anyone's in particular. A room the receiver does not listen to wakes nobody, and is kept unless
//! it stands on no list and the owner chose not to keep such a room (docs/receiver.md, 「Keeping a room never
//! added」).

use sea_orm::DatabaseConnection;

use super::pinned;
use crate::{Fault, all, holds_room};

/// What puts a room on the console's room list, each read off the receiver's own record.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Standing {
  /// On the listen list: the owner allowed it with his allow command and has not denied it since.
  pub allowed: bool,
  /// Denied with the owner's deny command and not allowed since: kept, carried and never answered.
  pub denied: bool,
  /// Added from a chat service.
  pub added: bool,
  /// Naming the supervisors that answer it.
  pub supervised: bool,
  /// Pinned over the rest.
  pub pinned: bool,
}

impl Standing {
  /// Whether the room is listened to: a room the console's room list holds unless the owner denied it.
  pub fn listened(self) -> bool {
    !self.denied && (self.allowed || self.added || self.supervised || self.pinned)
  }

  /// Whether anything of the record holds the room: a room allowed, denied, added, naming its supervisors or
  /// pinned. A room nothing holds is kept only as the owner's keeping choice says.
  pub fn held(self) -> bool {
    self.allowed || self.denied || self.added || self.supervised || self.pinned
  }

  /// What the record says of one room.
  pub async fn of(db: &DatabaseConnection, chat_id: i64) -> Result<Self, Fault> {
    Ok(Self {
      allowed: holds_room(db, "allowed_chats", chat_id).await?,
      denied: holds_room(db, "denied_chats", chat_id).await?,
      added: holds_room(db, "added_rooms", chat_id).await?,
      supervised: holds_room(db, "room_supervisors", chat_id).await?,
      pinned: pinned::pinned(db).await?.contains(&chat_id),
    })
  }
}

/// Whether the receiver listens to a room.
pub async fn listens(db: &DatabaseConnection, chat_id: i64) -> Result<bool, Fault> {
  Ok(Standing::of(db, chat_id).await?.listened())
}

/// Every room the receiver listens to, in the order of their numbers with the pinned ones after: each room one of
/// `Standing`'s grounds names, less the ones the owner denied, so a room known by its pin alone stands here as one
/// known by its record does.
pub async fn listened(db: &DatabaseConnection) -> Result<Vec<i64>, Fault> {
  let numbers = |sql: &'static str| async move {
    all(db, sql, vec![])
      .await?
      .iter()
      .map(|row| row.try_get::<i64>("", "chat_id").map_err(Fault::from))
      .collect::<Result<Vec<i64>, Fault>>()
  };
  let held = numbers(
    r#"SELECT "chat_id" FROM "allowed_chats" UNION SELECT "chat_id" FROM "added_rooms"
         UNION SELECT "chat_id" FROM "room_supervisors" ORDER BY "chat_id""#,
  )
  .await?;
  let denied = numbers(r#"SELECT "chat_id" FROM "denied_chats""#).await?;
  let mut rooms: Vec<i64> = vec![];

  for chat_id in held.into_iter().chain(pinned::pinned(db).await?) {
    if !denied.contains(&chat_id) && !rooms.contains(&chat_id) {
      rooms.push(chat_id);
    }
  }

  Ok(rooms)
}
