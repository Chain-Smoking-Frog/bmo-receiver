//! The supervisor routes and a room's list of supervisors (docs/api.md, 「Supervisors」): a supervisor added with a
//! room of its own, removed, started afresh, and the names a room's list may hold.

use http::StatusCode;
use serde::{Deserialize, Serialize};
use strum::{IntoStaticStr, VariantNames};

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error, IntoStaticStr, VariantNames)]
#[strum(serialize_all = "kebab-case")]
pub enum SupervisorRefusal {
  #[error(
    "the agency registers no supervisor {supervisor}; name one GET /supervisors lists, or have the \
     account it is to belong to register it in the console first"
  )]
  UnknownSupervisor { supervisor: String },
  #[error(
    "a name starts with a lower-case letter and holds lower-case letters, digits and hyphens, at most 40"
  )]
  Name,
  #[error("the name {name} is another supervisor's already")]
  NameTaken { name: String },
  #[error("a supervisor needs a label")]
  Label,
  #[error("the agency refused the road on the provider {provider}")]
  Provider { provider: String },
  #[error("the model is chosen among the registered models that have an address")]
  Model,
  #[error("the repository is chosen among the agency's repositories: {repository}")]
  Repository { repository: String },
  #[error("the room needs a title")]
  Room,
  #[error("{label} is seeded by the deployment, so it cannot be removed")]
  Seeded { label: String },
  #[error("{label} is the default answerer, so it cannot be removed until another supervisor is")]
  DefaultAnswerer { label: String },
  #[error("{label} is working now; removing it anyway asks force")]
  Running { label: String },
  #[error("the asked action is not one this route takes")]
  Action,
  #[error("a supervisor is added for account {account} by that account or a head of its unit alone")]
  NotOwnersAccount { account: i64 },
  #[error("a call naming no agent acts as no account; call it from an agent's own round")]
  NoAgent,
  #[error(
    "{supervisor} is filed under organisation unit {unit} and no account, so its verbs act as no account; a head \
     of the unit acts in the console"
  )]
  UnitsSupervisor { supervisor: String, unit: i64 },
  #[error(
    "the agency registers {supervisor} with no owner account, so its verbs act as no account; the account it is to \
     belong to registers its owner in the console"
  )]
  NoOwnerAccount { supervisor: String },
  #[error("{supervisor} is a supervisor of room {room} alone, so it stands, reads and speaks nowhere else")]
  RoomBound { supervisor: String, room: i64 },
}

impl SupervisorRefusal {
  fn answers(&self) -> StatusCode {
    match self {
      Self::UnknownSupervisor { .. } => StatusCode::NOT_FOUND,
      Self::NotOwnersAccount { .. } => StatusCode::FORBIDDEN,
      Self::NameTaken { .. }
      | Self::Seeded { .. }
      | Self::DefaultAnswerer { .. }
      | Self::Running { .. }
      | Self::NoAgent
      | Self::UnitsSupervisor { .. }
      | Self::NoOwnerAccount { .. }
      | Self::RoomBound { .. } => StatusCode::CONFLICT,
      Self::Name
      | Self::Label
      | Self::Provider { .. }
      | Self::Model
      | Self::Repository { .. }
      | Self::Room
      | Self::Action => StatusCode::BAD_REQUEST,
    }
  }
}

coded!(SupervisorRefusal);
refused!(SupervisorRefusal);

/// What the owner is told of a new supervisor's room, to hear in the answer to the console's add.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, IntoStaticStr, VariantNames)]
#[serde(tag = "code", rename_all = "kebab-case")]
#[strum(serialize_all = "kebab-case")]
pub enum SupervisorFact {
  /// The supervisor took back a room already standing under its name, retitled; its messages and documents stay.
  RoomTakenBack { label: String, title: String },
}

coded!(SupervisorFact);

impl std::fmt::Display for SupervisorFact {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      Self::RoomTakenBack { label, title } => write!(
        f,
        "{label} took back the room already standing under its name; the room is now titled {title}, and its \
         messages and documents stay"
      ),
    }
  }
}
