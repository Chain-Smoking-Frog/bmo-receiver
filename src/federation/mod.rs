//! This server's part in federated rooms (docs/federation.md): its keys, the events it keeps and passes on, and
//! the requests it takes from and makes to the other servers of a room. The rules those events come to are the
//! `federation` crate's.

pub mod client;
pub mod governance;
pub mod incoming;
pub mod intake;
pub mod keys;
pub mod outbox;
pub mod outgoing;
pub mod profiles;
pub mod rate;
pub mod room;
pub mod store;
pub mod succession;
pub mod supervisors;

use std::path::PathBuf;

use ::federation::ids::ServerName;
use ::federation::keys::{DocumentBody, KeyDocument};
use serde::Deserialize;

use client::Client;
use keys::{Held, KeyFolder};
use rate::Rates;

use crate::store::Fault;

// How long a key document this server signs stands.
const DOCUMENT_MS: i64 = 24 * 60 * 60 * 1000;

/// The `[federation]` table of the configuration.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
  /// The console's public address; empty where this server federates with none.
  #[serde(default)]
  pub address: String,
  /// Whether peers at loopback and private addresses are called, over plain HTTP: for tests alone.
  #[serde(default)]
  pub private_peers: bool,
}

impl Settings {
  /// The address without its scheme and closing slash.
  pub fn server_name(&self) -> Result<Option<ServerName>, ::federation::Error> {
    let address = self.address.trim();
    if address.is_empty() {
      return Ok(None);
    }
    let bare = address
      .strip_prefix("https://")
      .or_else(|| address.strip_prefix("http://"))
      .unwrap_or(address);

    bare.trim_end_matches('/').parse().map(Some)
  }
}

pub struct Federation {
  pub name: ServerName,
  pub folder: PathBuf,
  pub client: Client,
  pub rates: Rates,
  /// Held while a join is taken in, so that two on one token are not both told they came in.
  pub accepting: tokio::sync::Mutex<()>,
  /// Held while a room's events are shown, so that none is shown twice.
  pub showing: tokio::sync::Mutex<()>,
}

impl Federation {
  pub fn new(name: ServerName, private_peers: bool, folder: PathBuf) -> Self {
    Self {
      client: Client::new(name.clone(), private_peers),
      name,
      folder,
      rates: Rates::default(),
      accepting: tokio::sync::Mutex::default(),
      showing: tokio::sync::Mutex::default(),
    }
  }

  /// The keys this server holds, made where it has none yet.
  pub fn keys(&self) -> Result<Held, Fault> {
    KeyFolder::new(&self.folder)
      .held()
      .map_err(|why| Fault::new(format!("the federation keys: {why}")))
  }

  /// What this server publishes about its keys.
  pub fn key_document(&self, now: i64) -> Result<KeyDocument, Fault> {
    let held = self.keys()?;
    let secret = held.current();
    let body = DocumentBody {
      server: self.name.clone(),
      keys: secret.public(),
      former: held.former(),
      valid_until: now + DOCUMENT_MS,
    };

    KeyDocument::signed(body, &secret).map_err(|why| Fault::new(why.to_string()))
  }
}
