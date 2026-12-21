//! The end-to-end encryption of a room. Each epoch has one key, sealed to the sealing key of every server then
//! in the room; messages are encrypted under it and each file under a key of its own. Every key, nonce and
//! ephemeral secret is the caller's to draw, fresh for each use.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, XChaCha20Poly1305};
use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::bytes::{Bytes, byte_text};
use crate::events::EpochKeyContent;
use crate::ids::{EventId, RoomId, ServerName, UserId};
use crate::keys::{SealingKey, ServerSecret};
use crate::state::State;
use crate::{Error, canonical};

const NONCE: usize = 24;

byte_text!(
  /// The sha256 of an encrypted file, which names it between servers.
  BlobId, 32, "blob id"
);

/// The key of an epoch or of one file. It is written inside sealed and encrypted bytes alone, and never shown.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Bytes", into = "Bytes")]
pub struct RoomKey(pub [u8; 32]);

impl fmt::Debug for RoomKey {
  fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
    out.write_str("RoomKey(..)")
  }
}

impl TryFrom<Bytes> for RoomKey {
  type Error = Error;

  fn try_from(bytes: Bytes) -> Result<Self, Error> {
    bytes.0.try_into().map(Self).map_err(|_| Error::Malformed("room key"))
  }
}

impl From<RoomKey> for Bytes {
  fn from(key: RoomKey) -> Bytes {
    Bytes(key.0.to_vec())
  }
}

/// Bytes only the holder of one sealing key opens.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sealed {
  pub ephemeral: SealingKey,
  pub ciphertext: Bytes,
}

/// What a sealed room key is for, so that a box moved elsewhere does not open.
#[derive(Serialize)]
#[serde(tag = "use", rename_all = "snake_case")]
enum Use<'a> {
  Epoch {
    room: RoomId,
    server: &'a ServerName,
    servers: &'a BTreeSet<ServerName>,
  },
  History {
    room: RoomId,
    server: &'a ServerName,
    epoch: EventId,
  },
}

// The key of one box. The ephemeral secret is used once, so the box needs no nonce of its own.
fn box_cipher(
  shared: x25519_dalek::SharedSecret,
  ephemeral: &SealingKey,
  recipient: &SealingKey,
) -> Result<ChaCha20Poly1305, Error> {
  if !shared.was_contributory() {
    return Err(Error::Cipher);
  }
  let salt = [ephemeral.0, recipient.0].concat();
  let mut key = [0; 32];
  Hkdf::<Sha256>::new(Some(&salt), shared.as_bytes())
    .expand(b"bmo-federation/seal", &mut key)
    .map_err(|_| Error::Cipher)?;
  Ok(ChaCha20Poly1305::new(&key.into()))
}

fn seal(
  recipient: &SealingKey,
  used: &Use<'_>,
  key: &RoomKey,
  ephemeral: [u8; 32],
) -> Result<Sealed, Error> {
  let ephemeral = x25519_dalek::StaticSecret::from(ephemeral);
  let public = SealingKey(x25519_dalek::PublicKey::from(&ephemeral).to_bytes());
  let shared = ephemeral.diffie_hellman(&x25519_dalek::PublicKey::from(recipient.0));
  let payload = Payload {
    msg: &key.0,
    aad: &canonical::to_vec(used)?,
  };
  let ciphertext = box_cipher(shared, &public, recipient)?
    .encrypt(&Default::default(), payload)
    .map_err(|_| Error::Cipher)?;
  Ok(Sealed {
    ephemeral: public,
    ciphertext: Bytes(ciphertext),
  })
}

fn unseal(secret: &ServerSecret, used: &Use<'_>, sealed: &Sealed) -> Result<RoomKey, Error> {
  let shared = secret.exchange(&sealed.ephemeral);
  let payload = Payload {
    msg: &sealed.ciphertext.0,
    aad: &canonical::to_vec(used)?,
  };
  let key = box_cipher(shared, &sealed.ephemeral, &secret.public().sealing)?
    .decrypt(&Default::default(), payload)
    .map_err(|_| Error::Cipher)?;
  RoomKey::try_from(Bytes(key))
}

/// The content of the next epoch_key event of a room in `state`: `key` sealed to every server there, and to
/// each that is owed history the keys of earlier epochs found in `held`. `ephemeral` is asked once per box.
pub fn new_epoch(
  state: &State,
  key: &RoomKey,
  held: &BTreeMap<EventId, RoomKey>,
  ephemeral: &mut impl FnMut() -> [u8; 32],
) -> Result<EpochKeyContent, Error> {
  let room = state.room;
  let sealing = |server: &ServerName| {
    state
      .servers
      .get(server)
      .map(|keys| keys.sealing)
      .ok_or(Error::Malformed("server name"))
  };
  let servers: BTreeSet<ServerName> = state.current_servers().into_iter().cloned().collect();
  let mut keys = BTreeMap::new();
  for server in &servers {
    let used = Use::Epoch {
      room,
      server,
      servers: &servers,
    };
    keys.insert(server.clone(), seal(&sealing(server)?, &used, key, ephemeral())?);
  }
  let mut history: BTreeMap<EventId, BTreeMap<ServerName, Sealed>> = BTreeMap::new();
  for (server, owed) in state.owed_history() {
    for (epoch, key) in owed.iter().filter_map(|epoch| Some((*epoch, held.get(epoch)?))) {
      let used = Use::History {
        room,
        server,
        epoch,
      };
      let sealed = seal(&sealing(server)?, &used, key, ephemeral())?;
      history.entry(epoch).or_default().insert(server.clone(), sealed);
    }
  }
  Ok(EpochKeyContent {
    servers,
    keys,
    history,
  })
}

/// The keys the epoch_key event `id` seals to `me`: its own epoch's and those of earlier ones. A box of history
/// that does not open is passed over; the epoch's own not opening fails.
pub fn open_epoch(
  room: RoomId,
  id: EventId,
  content: &EpochKeyContent,
  me: &ServerName,
  secret: &ServerSecret,
) -> Result<BTreeMap<EventId, RoomKey>, Error> {
  let mut opened = BTreeMap::new();
  for (epoch, sealed) in &content.history {
    let used = Use::History {
      room,
      server: me,
      epoch: *epoch,
    };
    if let Some(key) = sealed.get(me).and_then(|sealed| unseal(secret, &used, sealed).ok()) {
      opened.insert(*epoch, key);
    }
  }
  if let Some(sealed) = content.keys.get(me) {
    let used = Use::Epoch {
      room,
      server: me,
      servers: &content.servers,
    };
    opened.insert(id, unseal(secret, &used, sealed)?);
  }
  Ok(opened)
}

/// The content of a message event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageContent {
  pub epoch: EventId,
  pub nonce: Bytes,
  pub ciphertext: Bytes,
}

/// What a message says, as only the room's servers read it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plaintext {
  pub text: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub reply_to: Option<EventId>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub file: Option<FileRef>,
}

/// A file a message carries: where its encrypted bytes are asked for and what opens them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRef {
  pub hash: BlobId,
  pub key: RoomKey,
  pub name: String,
  pub mime: String,
}

/// What a message's ciphertext is bound to, so that it reads only as its sender's, in its room and epoch.
#[derive(Serialize)]
struct Bound<'a> {
  room: RoomId,
  sender: &'a UserId,
  epoch: EventId,
}

pub fn encrypt_message(
  room: RoomId,
  sender: &UserId,
  epoch: EventId,
  key: &RoomKey,
  plaintext: &Plaintext,
  nonce: [u8; NONCE],
) -> Result<MessageContent, Error> {
  let payload = Payload {
    msg: &canonical::to_vec(plaintext)?,
    aad: &canonical::to_vec(&Bound {
      room,
      sender,
      epoch,
    })?,
  };
  let ciphertext = XChaCha20Poly1305::new(&key.0.into())
    .encrypt(&nonce.into(), payload)
    .map_err(|_| Error::Cipher)?;
  Ok(MessageContent {
    epoch,
    nonce: Bytes(nonce.to_vec()),
    ciphertext: Bytes(ciphertext),
  })
}

/// Opens the message `sender` sent in `room`, under the key of the epoch its content names.
pub fn decrypt_message(
  room: RoomId,
  sender: &UserId,
  content: &MessageContent,
  key: &RoomKey,
) -> Result<Plaintext, Error> {
  let nonce: [u8; NONCE] = content.nonce.0.as_slice().try_into().map_err(|_| Error::Cipher)?;
  let payload = Payload {
    msg: &content.ciphertext.0,
    aad: &canonical::to_vec(&Bound {
      room,
      sender,
      epoch: content.epoch,
    })?,
  };
  let read = XChaCha20Poly1305::new(&key.0.into())
    .decrypt(&nonce.into(), payload)
    .map_err(|_| Error::Cipher)?;
  serde_json::from_slice(&read).map_err(|_| Error::Malformed("message"))
}

/// A file's bytes encrypted under its own key, the nonce before them, and the name they are asked for by.
pub fn encrypt_file(key: &RoomKey, file: &[u8], nonce: [u8; NONCE]) -> Result<(BlobId, Vec<u8>), Error> {
  let sealed = XChaCha20Poly1305::new(&key.0.into())
    .encrypt(&nonce.into(), file)
    .map_err(|_| Error::Cipher)?;
  let blob = [&nonce[..], &sealed].concat();
  Ok((BlobId(Sha256::digest(&blob).into()), blob))
}

/// Opens a file fetched under `hash`, refusing bytes that are not the ones named.
pub fn decrypt_file(hash: BlobId, key: &RoomKey, blob: &[u8]) -> Result<Vec<u8>, Error> {
  if BlobId(Sha256::digest(blob).into()) != hash {
    return Err(Error::Cipher);
  }
  let (nonce, sealed) = blob.split_first_chunk::<NONCE>().ok_or(Error::Cipher)?;
  XChaCha20Poly1305::new(&key.0.into())
    .decrypt(&(*nonce).into(), sealed)
    .map_err(|_| Error::Cipher)
}
