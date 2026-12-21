//! What another server of a federated room is refused with (docs/federation.md).

use http::StatusCode;
use strum::{IntoStaticStr, VariantNames};

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error, IntoStaticStr, VariantNames)]
#[strum(serialize_all = "kebab-case")]
pub enum FederationRefusal {
  /// This server has no address for other servers.
  #[error("this server joins no federated rooms")]
  FederationOff,
  /// The request carries no signature of its server's key for this server.
  #[error("the request is not signed by the server it names: {why}")]
  FederationUnsigned { why: String },
  /// The server asked too often.
  #[error("the server {server} asks too often")]
  FederationRate { server: String },
  /// This server holds no such room or file.
  #[error("this server holds nothing under that name")]
  FederationUnknown,
  /// The server has no part in the room.
  #[error("the server {server} has no member in the room")]
  FederationNotMember { server: String },
  /// No server of an invite code took the join.
  #[error("no server of the code took the join: {why}")]
  FederationUnreached { why: String },
  /// The room's rules do not take what was sent.
  #[error("the room does not take it: {why}")]
  FederationDenied { why: String },
  /// A supervisor has written the messages the room allows it in ten minutes.
  #[error("its supervisor has sent its {limit} messages of these ten minutes")]
  FederationSupervisorLimit { limit: u32 },
}

impl FederationRefusal {
  fn answers(&self) -> StatusCode {
    match self {
      Self::FederationOff | Self::FederationUnknown => StatusCode::NOT_FOUND,
      Self::FederationUnsigned { .. } => StatusCode::UNAUTHORIZED,
      Self::FederationRate { .. } | Self::FederationSupervisorLimit { .. } => StatusCode::TOO_MANY_REQUESTS,
      Self::FederationNotMember { .. } | Self::FederationDenied { .. } => StatusCode::FORBIDDEN,
      Self::FederationUnreached { .. } => StatusCode::BAD_GATEWAY,
    }
  }
}

coded!(FederationRefusal);
refused!(FederationRefusal);
