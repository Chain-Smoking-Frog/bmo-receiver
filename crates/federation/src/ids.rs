//! The names of a federated room: a server, a person or a supervisor on one, an event and a room.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use url::Url;

use crate::Error;
use crate::bytes::byte_text;

/// A server's name: its console's public address without the scheme and the trailing slash.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ServerName(String);

impl ServerName {
  pub fn as_str(&self) -> &str {
    &self.0
  }
}

impl FromStr for ServerName {
  type Err = Error;

  fn from_str(text: &str) -> Result<Self, Error> {
    let refused = Error::Malformed("server name");
    // The characters are held narrow so a name never needs escaping where a request header lists it.
    let plain = |c: char| c.is_ascii_alphanumeric() || "._~-/:[]".contains(c);
    if !text.chars().all(plain) || text.ends_with('/') {
      return Err(refused);
    }
    let url = Url::parse(&format!("https://{text}")).map_err(|_| refused.clone())?;
    let written = url.as_str().strip_prefix("https://").map(|rest| rest.trim_end_matches('/'));
    if written != Some(text) || !url.username().is_empty() || url.password().is_some() {
      return Err(refused);
    }
    Ok(Self(text.to_owned()))
  }
}

/// Who speaks on a server: one of its accounts, or a supervisor of one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Local {
  Account(i64),
  Supervisor(String),
}

/// `@<account>:<server>`, or `@<supervisor>-agent:<server>`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct UserId {
  local: Local,
  server: ServerName,
}

const AGENT: &str = "-agent";

impl UserId {
  pub fn account(account: i64, server: ServerName) -> Result<Self, Error> {
    if account <= 0 {
      return Err(Error::Malformed("account"));
    }
    Ok(Self {
      local: Local::Account(account),
      server,
    })
  }

  pub fn supervisor(name: &str, server: ServerName) -> Result<Self, Error> {
    let barred = |c: char| c == ':' || c == '@' || c.is_whitespace() || c.is_control();
    if name.is_empty() || name.contains(barred) {
      return Err(Error::Malformed("supervisor name"));
    }
    Ok(Self {
      local: Local::Supervisor(name.to_owned()),
      server,
    })
  }

  pub fn local(&self) -> &Local {
    &self.local
  }

  pub fn server(&self) -> &ServerName {
    &self.server
  }
}

impl FromStr for UserId {
  type Err = Error;

  fn from_str(text: &str) -> Result<Self, Error> {
    let refused = Error::Malformed("user id");
    // A local part holds no colon, so the first one ends it; a server name may hold a port's.
    let (local, server) = text
      .strip_prefix('@')
      .and_then(|rest| rest.split_once(':'))
      .ok_or_else(|| refused.clone())?;
    let server = server.parse()?;
    if let Some(name) = local.strip_suffix(AGENT) {
      return Self::supervisor(name, server);
    }
    match local.parse::<i64>() {
      Ok(account) if account.to_string() == local => Self::account(account, server),
      _ => Err(refused),
    }
  }
}

impl fmt::Display for UserId {
  fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
    match &self.local {
      Local::Account(account) => write!(out, "@{account}:{}", self.server),
      Local::Supervisor(name) => write!(out, "@{name}{AGENT}:{}", self.server),
    }
  }
}

impl fmt::Display for ServerName {
  fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
    out.write_str(&self.0)
  }
}

impl TryFrom<String> for ServerName {
  type Error = Error;

  fn try_from(text: String) -> Result<Self, Error> {
    text.parse()
  }
}

impl From<ServerName> for String {
  fn from(name: ServerName) -> String {
    name.0
  }
}

impl TryFrom<String> for UserId {
  type Error = Error;

  fn try_from(text: String) -> Result<Self, Error> {
    text.parse()
  }
}

impl From<UserId> for String {
  fn from(user: UserId) -> String {
    user.to_string()
  }
}

byte_text!(
  /// The sha256 of an event's canonical bytes without its signatures.
  EventId, 32, "event id"
);

byte_text!(
  /// The id of a room's create event.
  RoomId, 32, "room id"
);
