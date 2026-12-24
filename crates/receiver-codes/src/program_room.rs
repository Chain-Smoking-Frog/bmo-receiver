//! Linking a room to another room's program (docs/api.md, 「Rooms」): why a link was not made or taken away.

use http::StatusCode;
use strum::{IntoStaticStr, VariantNames};

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error, IntoStaticStr, VariantNames)]
#[strum(serialize_all = "kebab-case")]
pub enum ProgramRoomRefusal {
  #[error("a unit holds the room, so it is not linked")]
  RoomHeld,
  #[error("the room is archived, so it is not linked")]
  LinkedRoomArchived,
  #[error("the room is linked to another room already")]
  RoomLinked,
  #[error("a room is not linked to itself")]
  SameRoom,
  #[error("the room to link to is itself linked to another")]
  ProgramRoomLinked,
  #[error("the room is not linked to the room named")]
  ProgramRoomDiffers,
}

impl ProgramRoomRefusal {
  fn answers(&self) -> StatusCode {
    StatusCode::CONFLICT
  }
}

coded!(ProgramRoomRefusal);
refused!(ProgramRoomRefusal);
