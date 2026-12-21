//! The server's secret keys, each 32 bytes in a file of its own under the data root's `federation` folder, read
//! by its owner alone. A replaced key stays beside the current one: rooms sign with it until they are told of the
//! change, and what was sealed to it still arrives.

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use ::federation::keys::{FormerKey, PublicKey, ServerSecret};
use rand::RngCore;

const SIGNING: &str = "server";
const SEALING: &str = "sealing";

pub struct KeyFolder {
  folder: PathBuf,
}

/// The keys as they stand: the current of each kind first, then the replaced ones, newest first.
pub struct Held {
  signing: Vec<([u8; 32], i64)>,
  sealing: Vec<([u8; 32], i64)>,
}

impl Held {
  pub fn current(&self) -> ServerSecret {
    ServerSecret::from_bytes(self.signing[0].0, self.sealing[0].0)
  }

  /// The secret that signs as `key`, where it is or was this server's.
  pub fn signing_as(&self, key: &PublicKey) -> Option<ServerSecret> {
    self
      .signing
      .iter()
      .map(|(signing, _)| ServerSecret::from_bytes(*signing, self.sealing[0].0))
      .find(|secret| secret.public().signing == *key)
  }

  /// The secrets that open what was sealed to this server, the current one first.
  pub fn opening(&self) -> Vec<ServerSecret> {
    self
      .sealing
      .iter()
      .map(|(sealing, _)| ServerSecret::from_bytes(self.signing[0].0, *sealing))
      .collect()
  }

  pub fn former(&self) -> Vec<FormerKey> {
    self
      .signing
      .iter()
      .skip(1)
      .map(|(signing, replaced_at)| FormerKey {
        signing: ServerSecret::from_bytes(*signing, *signing).public().signing,
        replaced_at: *replaced_at,
      })
      .collect()
  }
}

/// 32 random bytes, as a key or a nonce is made from.
pub fn drawn() -> [u8; 32] {
  let mut bytes = [0; 32];
  rand::rng().fill_bytes(&mut bytes);

  bytes
}

// Writes a key file that does not stand yet.
fn write_new(path: &Path, bytes: &[u8; 32]) -> io::Result<()> {
  fs::OpenOptions::new()
    .write(true)
    .create_new(true)
    .mode(0o600)
    .open(path)?
    .write_all(bytes)
}

fn read(path: &Path) -> io::Result<[u8; 32]> {
  fs::read(path)?
    .try_into()
    .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, format!("{} is no key", path.display())))
}

impl KeyFolder {
  pub fn new(folder: &Path) -> Self {
    Self {
      folder: folder.to_owned(),
    }
  }

  fn current(&self, kind: &str) -> PathBuf {
    self.folder.join(format!("{kind}.key"))
  }

  // The keys of a kind, the current one made where none stands yet.
  fn keys(&self, kind: &str) -> io::Result<Vec<([u8; 32], i64)>> {
    let current = self.current(kind);
    if !current.exists() {
      // Written aside and linked in whole, so that a reader never meets half a key; the first to link wins.
      let aside = self.folder.join(format!(".{kind}-{:x}", rand::rng().next_u64()));
      write_new(&aside, &drawn())?;
      let linked = fs::hard_link(&aside, &current);
      fs::remove_file(&aside)?;
      match linked {
        Err(why) if why.kind() != io::ErrorKind::AlreadyExists => return Err(why),
        _ => {}
      }
    }

    let prefix = format!("{kind}-");
    let mut former = Vec::new();
    for entry in fs::read_dir(&self.folder)? {
      let name = entry?.file_name();
      let replaced = name
        .to_str()
        .and_then(|name| name.strip_prefix(&prefix)?.strip_suffix(".key")?.parse::<i64>().ok());
      if let Some(at) = replaced {
        former.push((read(&self.folder.join(&name))?, at));
      }
    }
    former.sort_by_key(|(_, at)| std::cmp::Reverse(*at));

    Ok(std::iter::once((read(&current)?, 0)).chain(former).collect())
  }

  pub fn held(&self) -> io::Result<Held> {
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&self.folder)?;

    Ok(Held {
      signing: self.keys(SIGNING)?,
      sealing: self.keys(SEALING)?,
    })
  }

  /// A new pair of keys, the one before it kept as replaced at `now`.
  pub fn rotate(&self, now: i64) -> io::Result<Held> {
    self.held()?;
    for kind in [SIGNING, SEALING] {
      let current = self.current(kind);
      write_new(&self.folder.join(format!("{kind}-{now}.key")), &read(&current)?)?;
      let aside = self.folder.join(format!(".{kind}-{now}"));
      write_new(&aside, &drawn())?;
      fs::rename(aside, current)?;
    }

    self.held()
  }
}
