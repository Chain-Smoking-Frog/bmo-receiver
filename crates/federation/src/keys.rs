//! A server's keys, the document it publishes them in and the change from one pair to the next.

use ed25519_dalek::{Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use x25519_dalek::StaticSecret;

use crate::bytes::byte_text;
use crate::ids::ServerName;
use crate::{Error, canonical};

/// The longest a key document may stand valid from the moment it is read.
pub const DOCUMENT_LIFE_MS: i64 = 7 * 24 * 60 * 60 * 1000;

byte_text!(
  /// An ed25519 public key, which also names the key in a request's header.
  PublicKey, 32, "public key"
);

byte_text!(
  /// An x25519 public key, which a room's keys are sealed to.
  SealingKey, 32, "sealing key"
);

byte_text!(
  /// An ed25519 signature.
  Signature, 64, "signature"
);

/// What a signature is made for, so one made for one purpose never verifies as another.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Purpose {
  Event,
  Acceptance,
  Document,
  Rotation,
  Invite,
  Request,
}

impl Purpose {
  fn message(self, value: &impl Serialize) -> Result<Vec<u8>, Error> {
    let tag = match self {
      Self::Event => "event",
      Self::Acceptance => "acceptance",
      Self::Document => "key-document",
      Self::Rotation => "key-rotation",
      Self::Invite => "invite",
      Self::Request => "request",
    };
    let mut message = format!("bmo-federation/{tag}\0").into_bytes();
    message.extend(canonical::to_vec(value)?);
    Ok(message)
  }
}

impl PublicKey {
  pub(crate) fn verify(
    &self,
    purpose: Purpose,
    value: &impl Serialize,
    signature: &Signature,
  ) -> Result<(), Error> {
    let key = VerifyingKey::from_bytes(&self.0).map_err(|_| Error::Malformed("public key"))?;
    let signature = ed25519_dalek::Signature::from_bytes(&signature.0);
    // Strict, so that every server takes and refuses the same signatures.
    key.verify_strict(&purpose.message(value)?, &signature).map_err(|_| Error::Signature)
  }
}

/// The public half of a server's keys, as a create and a join carry them into a room.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerKeys {
  pub signing: PublicKey,
  pub sealing: SealingKey,
}

/// A server's secret keys, built from the bytes its caller drew and keeps.
pub struct ServerSecret {
  signing: SigningKey,
  sealing: StaticSecret,
}

impl ServerSecret {
  pub fn from_bytes(signing: [u8; 32], sealing: [u8; 32]) -> Self {
    Self {
      signing: SigningKey::from_bytes(&signing),
      sealing: StaticSecret::from(sealing),
    }
  }

  pub fn public(&self) -> ServerKeys {
    ServerKeys {
      signing: PublicKey(self.signing.verifying_key().to_bytes()),
      sealing: SealingKey(x25519_dalek::PublicKey::from(&self.sealing).to_bytes()),
    }
  }

  /// The secret shared with the holder of `with`, under the sealing key.
  pub(crate) fn exchange(&self, with: &SealingKey) -> x25519_dalek::SharedSecret {
    self.sealing.diffie_hellman(&x25519_dalek::PublicKey::from(with.0))
  }

  pub(crate) fn sign(&self, purpose: Purpose, value: &impl Serialize) -> Result<Signature, Error> {
    Ok(Signature(self.signing.sign(&purpose.message(value)?).to_bytes()))
  }
}

/// A key a server signed with until it changed it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormerKey {
  pub signing: PublicKey,
  pub replaced_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentBody {
  pub server: ServerName,
  pub keys: ServerKeys,
  pub former: Vec<FormerKey>,
  pub valid_until: i64,
}

/// What a server publishes about its keys, signed with the current one. It vouches for the requests of a living
/// server; a room's events are verified by the keys the room itself holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyDocument {
  #[serde(flatten)]
  pub body: DocumentBody,
  pub sig: Signature,
}

impl KeyDocument {
  pub fn signed(body: DocumentBody, secret: &ServerSecret) -> Result<Self, Error> {
    if body.keys != secret.public() {
      return Err(Error::Key);
    }
    let sig = secret.sign(Purpose::Document, &body)?;
    Ok(Self { body, sig })
  }

  pub fn verify(&self, server: &ServerName, now: i64) -> Result<(), Error> {
    if self.body.server != *server {
      return Err(Error::Server);
    }
    if self.body.valid_until <= now {
      return Err(Error::Expired);
    }
    if self.body.valid_until > now.saturating_add(DOCUMENT_LIFE_MS) {
      return Err(Error::ValidTooLong);
    }
    self.body.keys.signing.verify(Purpose::Document, &self.body, &self.sig)
  }
}

#[derive(Serialize)]
struct Change<'a> {
  server: &'a ServerName,
  previous: &'a PublicKey,
  keys: &'a ServerKeys,
}

/// A server's next keys, signed with the signing key they replace: the content of a `server_key` event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyRotation {
  pub keys: ServerKeys,
  pub sig: Signature,
}

impl KeyRotation {
  pub fn signed(server: &ServerName, previous: &ServerSecret, keys: ServerKeys) -> Result<Self, Error> {
    let change = Change {
      server,
      previous: &previous.public().signing,
      keys: &keys,
    };
    let sig = previous.sign(Purpose::Rotation, &change)?;
    Ok(Self { keys, sig })
  }

  pub fn verify(&self, server: &ServerName, current: &PublicKey) -> Result<(), Error> {
    let change = Change {
      server,
      previous: current,
      keys: &self.keys,
    };
    current.verify(Purpose::Rotation, &change, &self.sig)
  }
}
