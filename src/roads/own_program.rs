//! A room that keeps a program of its own (`docs/unified-bmo.md`, 「A room with a program of its own」): every
//! supervisor's rounds there go on a lane and a session of the room's own, beside its rounds in its other rooms.

use crate::{Fault, holds_room, set_room};
use sea_orm::ConnectionTrait;

/// Whether a room keeps a program of its own; a room never set keeps none.
pub async fn own_program<C: ConnectionTrait>(db: &C, chat_id: i64) -> Result<bool, Fault> {
  holds_room(db, "room_own_programs", chat_id).await
}

/// A room set to keep a program of its own, or to keep none, at a moment.
pub async fn set<C: ConnectionTrait>(db: &C, chat_id: i64, own: bool, now: i64) -> Result<(), Fault> {
  set_room(db, "room_own_programs", chat_id, own, now).await
}
