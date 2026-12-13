//! The relations the receiver's own design holds (docs/receiver.md, 「Who may call the receiver」): the units that
//! call it, the console acting for people, and the chat services that hand it messages, each a line of the
//! `relations.toml` at the repository's root, compiled into the binary and declared to the web unit under the
//! receiver's key as the service starts.

use std::time::Duration;

use receiver_ports::web::{Declined, Designed, read_designed};

use crate::config::Config;
use crate::receiver::Receiver;

/// The relations as the file at the repository's root writes them.
const FILE: &str = include_str!("../relations.toml");

/// How long a declaration waits before it asks again where the web unit is not reached or fails.
pub const PAUSE: Duration = Duration::from_secs(5);

/// The lines the receiver's design holds.
pub fn lines() -> Result<Vec<Designed>, String> {
  read_designed(FILE)
}

/// The lines declared under `key` as soon as the web unit answers; a refusal, which asking again does not
/// change, is the error, and so is a file that does not read.
pub async fn declare(receiver: &Receiver, key: &str, pause: Duration) -> Result<usize, String> {
  let lines = lines()?;

  receiver
    .units()
    .web
    .declare_designed(key, &lines, pause)
    .await
    .map_err(|why: Declined| why.to_string())?;

  Ok(lines.len())
}

/// The declaration made as the service starts, in the background and never blocking it: where the platform judges by
/// the web unit's relation store, the receiver's key is read and the lines declared, and a key that cannot be
/// read or a refusal is said once and not asked again. Standing alone, where no web unit stands, nothing is
/// declared.
pub async fn at_start(config: &Config, receiver: &Receiver) {
  if !receiver.platform_mode().judges() {
    return;
  }

  let key = match config.key() {
    Ok(key) => key,
    Err(why) => {
      eprintln!("bmo-receiver: the relations were not declared: {why}");

      return;
    }
  };

  match declare(receiver, &key, PAUSE).await {
    Ok(declared) => {
      println!("bmo-receiver: {declared} relation(s) of the design declared to the web unit")
    }
    Err(why) => eprintln!("bmo-receiver: the relations were not declared: {why}"),
  }
}
