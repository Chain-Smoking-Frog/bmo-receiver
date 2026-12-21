//! The rules of a federated room (docs/federation.md): what every server holding the room must answer alike.
//! Nothing here does IO, reads a clock or draws randomness; a caller hands in the time and the key bytes.

mod bytes;
pub mod canonical;
pub mod crypto;
pub mod events;
pub mod ids;
pub mod keys;
pub mod permissions;
pub mod resolve;
pub mod settings;
pub mod state;
pub mod tokens;

use thiserror::Error;

pub use bytes::Bytes;

/// Why a name, a document, an event, a token or a request is refused.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum Error {
  #[error("not a {0}")]
  Malformed(&'static str),
  #[error("canonical JSON holds no number but an integer")]
  Fraction,
  #[error("the signature does not verify")]
  Signature,
  #[error("does not decrypt")]
  Cipher,
  #[error("the server name is not the expected one")]
  Server,
  #[error("the key is not the expected one")]
  Key,
  #[error("expired")]
  Expired,
  #[error("valid for longer than a key document may be")]
  ValidTooLong,
  #[error("the event and the room it names do not fit")]
  Room,
}
