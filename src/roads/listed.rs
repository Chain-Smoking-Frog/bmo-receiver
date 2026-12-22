//! Whether a room stands on the console's room list (`docs/api.md`, 「Rooms」): a room left off it belongs to another
//! unit's screen, which shows it in a page of its own.

use crate::{Fault, holds_room, set_room};
use sea_orm::ConnectionTrait;

/// Whether a room stands on the console's room list; a room never set does.
pub async fn listed<C: ConnectionTrait>(db: &C, chat_id: i64) -> Result<bool, Fault> {
  Ok(!holds_room(db, "unlisted_rooms", chat_id).await?)
}

/// A room set on the console's room list, or off it, at a moment.
pub async fn set<C: ConnectionTrait>(db: &C, chat_id: i64, listed: bool, now: i64) -> Result<(), Fault> {
  set_room(db, "unlisted_rooms", chat_id, !listed, now).await
}
