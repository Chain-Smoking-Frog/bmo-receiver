//! What lets a server in: the invite token and the code it travels in, and the signature a request between two
//! servers carries.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::bytes::{self, byte_text};
use crate::events::{Event, JoinContent, Kind};
use crate::ids::{RoomId, ServerName, UserId};
use crate::keys::{PublicKey, Purpose, ServerSecret, Signature};
use crate::permissions::Permission;
use crate::{Error, canonical};

/// The most server addresses an invite code lists.
pub const CODE_SERVERS: usize = 3;

byte_text!(
  /// The id a token is used once under and revoked by.
  TokenId, 16, "token id"
);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InviteClaims {
  pub token_id: TokenId,
  pub room: RoomId,
  pub issuer: UserId,
  pub issuer_server: ServerName,
  pub grants: BTreeSet<Permission>,
  pub expires_at: i64,
}

/// An invite, signed by the issuer's server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InviteToken {
  #[serde(flatten)]
  pub claims: InviteClaims,
  pub sig: Signature,
}

impl InviteToken {
  pub fn signed(claims: InviteClaims, secret: &ServerSecret) -> Result<Self, Error> {
    let sig = secret.sign(Purpose::Invite, &claims)?;
    Ok(Self { claims, sig })
  }

  /// The signature under the issuer server's key. It reads no clock: expiry is judged once, on acceptance.
  pub fn verify(&self, key: &PublicKey) -> Result<(), Error> {
    if *self.claims.issuer.server() != self.claims.issuer_server {
      return Err(Error::Server);
    }
    key.verify(Purpose::Invite, &self.claims, &self.sig)
  }

  pub fn check_live(&self, now: i64) -> Result<(), Error> {
    if now < self.claims.expires_at { Ok(()) } else { Err(Error::Expired) }
  }
}

/// Takes a join in: holds the key it carries to `origin_key`, the one the joining server's request was verified
/// under, checks its signature, its token's signature under `issuer_key` and the token's expiry at `now`, then
/// countersigns it as `server`. Whether that server and the issuer may do so is the room's judgement.
pub fn accept(
  join: &mut Event,
  origin_key: &PublicKey,
  issuer_key: &PublicKey,
  now: i64,
  server: ServerName,
  secret: &ServerSecret,
) -> Result<(), Error> {
  if join.body.kind != Kind::Join {
    return Err(Error::Malformed("join"));
  }
  let content: JoinContent =
    serde_json::from_value(join.body.content.clone()).map_err(|_| Error::Malformed("join"))?;
  if content.keys.signing != *origin_key {
    return Err(Error::Key);
  }
  join.verify(origin_key)?;
  if *join.body.sender.server() != join.body.origin {
    return Err(Error::Server);
  }
  let token = content.token.ok_or(Error::Malformed("join"))?;
  token.verify(issuer_key)?;
  if token.claims.room != join.room_id()? {
    return Err(Error::Room);
  }
  token.check_live(now)?;
  join.countersign(server, secret)
}

/// What a person hands another to come in: the room, the token and member servers to ask.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InviteCode {
  pub room: RoomId,
  pub token: InviteToken,
  pub servers: Vec<ServerName>,
}

impl InviteCode {
  pub fn encode(&self) -> Result<String, Error> {
    self.check()?;
    Ok(bytes::encode(&canonical::to_vec(self)?))
  }

  pub fn decode(code: &str) -> Result<Self, Error> {
    let refused = Error::Malformed("invite code");
    let read = bytes::decode(code.trim(), "invite code")?;
    let code: Self = serde_json::from_slice(&read).map_err(|_| refused)?;
    code.check()?;
    Ok(code)
  }

  fn check(&self) -> Result<(), Error> {
    if self.servers.is_empty() || self.servers.len() > CODE_SERVERS || self.token.claims.room != self.room {
      return Err(Error::Malformed("invite code"));
    }
    Ok(())
  }
}

const SCHEME: &str = "BMO-Federation ";

/// The request a signature speaks for.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
  pub method: &'a str,
  pub path: &'a str,
  /// The JSON body, where the request has one.
  pub content: Option<&'a Value>,
}

#[derive(Serialize)]
struct SignedRequest<'a> {
  method: &'a str,
  path: &'a str,
  origin: &'a ServerName,
  destination: &'a ServerName,
  content: Option<&'a Value>,
}

/// The `Authorization` header of a request between servers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestSignature {
  pub origin: ServerName,
  pub destination: ServerName,
  pub key: PublicKey,
  pub sig: Signature,
}

impl RequestSignature {
  pub fn signed(
    request: Request<'_>,
    origin: ServerName,
    destination: ServerName,
    secret: &ServerSecret,
  ) -> Result<Self, Error> {
    let Request {
      method,
      path,
      content,
    } = request;
    let signed = SignedRequest {
      method,
      path,
      origin: &origin,
      destination: &destination,
      content,
    };
    let sig = secret.sign(Purpose::Request, &signed)?;
    Ok(Self {
      key: secret.public().signing,
      origin,
      destination,
      sig,
    })
  }

  pub fn header(&self) -> String {
    let Self {
      origin,
      destination,
      key,
      sig,
    } = self;
    format!("{SCHEME}origin={origin},destination={destination},key={key},sig={sig}")
  }

  // Read here because the scheme is this protocol's own, four fields whose values hold no comma, and no
  // maintained library reads an authorization scheme's parameters.
  pub fn parse(header: &str) -> Result<Self, Error> {
    let refused = || Error::Malformed("authorization header");
    let mut fields = header.strip_prefix(SCHEME).ok_or_else(refused)?.split(',');
    let mut field = |name: &str| {
      let (found, value) = fields.next().and_then(|field| field.split_once('=')).ok_or_else(refused)?;
      if found == name { Ok(value) } else { Err(refused()) }
    };
    let parsed = Self {
      origin: field("origin")?.parse()?,
      destination: field("destination")?.parse()?,
      key: field("key")?.parse()?,
      sig: field("sig")?.parse()?,
    };
    if fields.next().is_some() {
      return Err(refused());
    }
    Ok(parsed)
  }

  /// Whether `request` was signed for `me` with `key`, the current key the caller holds for `origin`.
  pub fn verify(&self, request: Request<'_>, me: &ServerName, key: &PublicKey) -> Result<(), Error> {
    if self.destination != *me {
      return Err(Error::Server);
    }
    if self.key != *key {
      return Err(Error::Key);
    }
    let Request {
      method,
      path,
      content,
    } = request;
    let signed = SignedRequest {
      method,
      path,
      origin: &self.origin,
      destination: &self.destination,
      content,
    };
    key.verify(Purpose::Request, &signed, &self.sig)
  }
}
