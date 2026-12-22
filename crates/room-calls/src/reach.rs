//! How far the caller of a verb reaches on this machine, and the one opening of a path it names
//! (docs/room-files.md, 「Tools that take a path」; the agency's `docs/account-isolation.md`, 「A hosted
//! entry's path」).
//!
//! The receiver answers the reach beside the account a call acts as (`GET /acting-account`): a caller that
//! keeps the machine whole reaches every path and is answered no folders, and every other caller reaches the
//! folders of its own ground alone — the home its isolation node runs as, the work folder of each agent its
//! account owns, and the kept files, the pictures and the outbox of every room it stands in.
//!
//! The opening is the base library's, the one every unit taking a caller's path stands on: the folder is
//! opened and held and the rest of the way walked from it, so the file judged is the file read, nothing
//! outward is followed, a link laid inside a folder leads nowhere out and `..` climbs nothing. Outside the
//! ground a path is answered with [`OUTSIDE`], which says nothing of whether the file stands.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// What every path outside the caller's own ground is answered with. The same sentence answers a path that
/// stands, one that does not, and one that runs out of the ground through a link.
pub const OUTSIDE: &str = "the path is not one of the caller's own";

/// What a path that stands for a folder rather than a file is answered with.
fn no_file() -> std::io::Error {
  std::io::Error::new(std::io::ErrorKind::InvalidInput, "a folder is no file to send")
}

/// The folders the receiver's answer names for a caller that reaches its own folders alone; none where the
/// answer says the caller keeps the machine whole, which reaches every folder.
pub fn folders(answer: &Value) -> Vec<PathBuf> {
  answer
    .get("folders")
    .and_then(Value::as_array)
    .map(|held| held.iter().filter_map(Value::as_str).map(PathBuf::from).collect())
    .unwrap_or_default()
}

/// One caller's reach on this machine.
pub struct Reach(bmo_app_transport::Ground);

impl Reach {
  /// The reach of a caller that keeps the machine whole: every path opens where it stands, links and all.
  pub const fn whole_machine() -> Self {
    Self(bmo_app_transport::Ground::WholeMachine)
  }

  /// The reach of a caller that opens these folders and nothing else.
  pub fn own(folders: Vec<PathBuf>) -> Self {
    Self(bmo_app_transport::Ground::Own(folders))
  }

  /// Whether this caller reaches every folder, which is what lets a send carry a file from the disk as it
  /// goes instead of holding its bytes here first.
  pub fn keeps_machine(&self) -> bool {
    matches!(self.0, bmo_app_transport::Ground::WholeMachine)
  }

  /// The bytes of a path the caller named, opened beneath its own ground.
  pub fn read(&self, path: &str) -> std::io::Result<Vec<u8>> {
    Self::drained(self.0.open_read(Path::new(path))?)
  }

  /// The bytes of a file the caller named as the road is to carry them: opened beneath the caller's own ground
  /// and held here for a caller that reaches only its folders, or left on the disk for a caller that keeps the
  /// machine whole, whose send reads the file as it goes. What is no file is refused either way, in the same
  /// sentence, and nothing of it is read.
  pub fn carried(&self, path: &str) -> Result<bmo_chat_client::FileBody, std::io::Error> {
    if self.keeps_machine() {
      return match std::fs::metadata(path) {
        Ok(standing) if standing.is_file() => Ok(bmo_chat_client::FileBody::stored(path)),
        Ok(_) => Err(no_file()),
        Err(why) => Err(why),
      };
    }

    let opened = self.0.open_read(Path::new(path))?;

    if !opened.metadata()?.is_file() {
      return Err(no_file());
    }

    Ok(Self::drained(opened)?.into())
  }

  /// Everything one opened file holds.
  fn drained(mut opened: std::fs::File) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();

    opened.read_to_end(&mut bytes)?;

    Ok(bytes)
  }
}
