//! The receiver's codes (docs/codes.md): every refusal it answers, every fact it hands a room's agent and every
//! fixed line a room hears, as enums of stable kebab-case codes with structured fields, and the kinds those
//! fields take. None carries a sentence in a room's language: a refusal carries the one English sentence its
//! caller reads beside its code, a fact the English its agent reads, and a fixed line only its code and fields,
//! which the web unit's language packs render.

use std::fmt::Display;

use http::StatusCode;

/// Implements [`Code`] for each family as the kebab-case name of its variant.
macro_rules! coded {
  ($($family:ty),+ $(,)?) => {
    $(
      impl $crate::Code for $family {
        fn code(&self) -> &'static str {
          self.into()
        }
      }
    )+
  };
}

/// Implements [`Refused`] for each family from the status each of its variants answers with.
macro_rules! refused {
  ($($family:ty),+ $(,)?) => {
    $(
      impl $crate::Refused for $family {
        fn status(&self) -> http::StatusCode {
          self.answers()
        }
      }
    )+
  };
}

pub mod avatars;
pub mod draws;
pub mod federation;
pub mod file_fills;
pub mod fixed_lines;
pub mod health;
pub mod kinds;
pub mod message_acts;
pub mod owner_sends;
pub mod program_room;
pub mod room_accounts;
pub mod room_addition;
pub mod room_members;
pub mod room_reads;
pub mod room_removal;
pub mod sends;
pub mod settings;
pub mod supervisors;
pub mod talk;
pub mod voice;

pub use avatars::AvatarRefusal;
pub use draws::{DrawAsked, DrawLine, DrawResult};
pub use federation::FederationRefusal;
pub use file_fills::FileFillRefusal;
pub use fixed_lines::FixedLine;
pub use health::HealthFact;
pub use kinds::{HandoverCause, RoundOpening, RunTitle, SessionReason, SkipReason};
pub use message_acts::MessageActRefusal;
pub use owner_sends::{FileUnsent, OwnerSendRefusal};
pub use program_room::ProgramRoomRefusal;
pub use room_accounts::RoomAccountRefusal;
pub use room_addition::RoomAdditionRefusal;
pub use room_members::RoomMembersRefusal;
pub use room_reads::RoomReadRefusal;
pub use room_removal::{RemovalLeft, RoomRemovalRefusal, RoomRemovalWarning};
pub use sends::SendRefusal;
pub use settings::SettingFact;
pub use supervisors::{SupervisorFact, SupervisorRefusal};
pub use talk::TalkRefusal;
pub use voice::{VoiceFact, VoiceRefusal};

/// A refusal, a fact or a fixed line, named by its code.
pub trait Code {
  fn code(&self) -> &'static str;
}

/// A refusal, which answers its own status beside its code and its English sentence.
pub trait Refused: Code + Display {
  fn status(&self) -> StatusCode;
}

/// A list laid out for an English sentence, its members joined by commas.
pub(crate) fn listed<T: Display>(members: &[T]) -> String {
  members.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")
}
