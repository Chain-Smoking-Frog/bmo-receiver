//! The signed events a room is made of. An event's id is the hash of its body, and its signature is over the
//! same canonical bytes; the accepting server's countersignature stands outside both.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::ids::{EventId, RoomId, ServerName, UserId};
use crate::keys::{PublicKey, Purpose, ServerKeys, ServerSecret, Signature};
use crate::tokens::InviteToken;
use crate::{Error, canonical};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
  Create,
  Join,
  ProfileOffer,
  Message,
  Redact,
  Leave,
  RevokeInvite,
  Grant,
  Revoke,
  AppointAdmin,
  DismissAdmin,
  Kick,
  Settings,
  ServerKey,
  TransferOwnership,
  AcceptOwnership,
  SuccessionClaim,
  SuccessionVote,
  SuccessionClose,
  EpochKey,
}

impl Kind {
  /// Whether an event of this kind can change what another event is allowed.
  pub fn is_power(self) -> bool {
    !matches!(self, Self::Message | Self::Redact | Self::ProfileOffer)
  }
}

/// Everything of an event that is hashed and signed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Body {
  /// Left out by the create event alone, whose own id names the room.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub room: Option<RoomId>,
  pub kind: Kind,
  pub sender: UserId,
  pub origin: ServerName,
  pub prev: Vec<EventId>,
  pub auth: Vec<EventId>,
  pub depth: u64,
  pub content: Value,
  /// The sender's clock, for showing; nothing is ordered by it.
  pub origin_ts: i64,
}

impl Body {
  pub fn id(&self) -> Result<EventId, Error> {
    Ok(EventId(Sha256::digest(canonical::to_vec(self)?).into()))
  }

  pub fn sign(self, secret: &ServerSecret) -> Result<Event, Error> {
    let sig = secret.sign(Purpose::Event, &self)?;
    Ok(Event {
      body: self,
      sig,
      accepted_by: None,
    })
  }
}

/// A member server's word that it took an invite in: its signature over the join's id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Acceptance {
  pub server: ServerName,
  pub sig: Signature,
}

#[derive(Serialize)]
struct Accepted<'a> {
  event: EventId,
  server: &'a ServerName,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
  #[serde(flatten)]
  pub body: Body,
  pub sig: Signature,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub accepted_by: Option<Acceptance>,
}

impl Event {
  pub fn id(&self) -> Result<EventId, Error> {
    self.body.id()
  }

  pub fn room_id(&self) -> Result<RoomId, Error> {
    match (self.body.kind, self.body.room) {
      (Kind::Create, None) => Ok(RoomId(self.id()?.0)),
      (Kind::Create, Some(_)) | (_, None) => Err(Error::Room),
      (_, Some(room)) => Ok(room),
    }
  }

  /// The signature under the key the caller holds for the origin, and the event's fit with its room.
  pub fn verify(&self, key: &PublicKey) -> Result<(), Error> {
    self.room_id()?;
    key.verify(Purpose::Event, &self.body, &self.sig)
  }

  pub fn countersign(&mut self, server: ServerName, secret: &ServerSecret) -> Result<(), Error> {
    let sig = secret.sign(
      Purpose::Acceptance,
      &Accepted {
        event: self.id()?,
        server: &server,
      },
    )?;
    self.accepted_by = Some(Acceptance { server, sig });
    Ok(())
  }

  /// The countersignature under the key the caller holds for the server it names.
  pub fn verify_acceptance(&self, key: &PublicKey) -> Result<(), Error> {
    let accepted = self.accepted_by.as_ref().ok_or(Error::Signature)?;
    let signed = Accepted {
      event: self.id()?,
      server: &accepted.server,
    };
    key.verify(Purpose::Acceptance, &signed, &accepted.sig)
  }
}

/// The content of a create event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateContent {
  pub keys: ServerKeys,
}

/// The content of a join event: the joining server's keys, the invite where one let it in, and the person a
/// supervisor belongs to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoinContent {
  pub keys: ServerKeys,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub token: Option<InviteToken>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub owner: Option<UserId>,
}
