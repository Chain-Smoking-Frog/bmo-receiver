//! A console account's message that did not go (docs/receiver.md, 「Sending again」): the waits between its tries.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resends {
  /// The wait after each try that certainly did not go, in seconds; a try after the last is held.
  pub delays_seconds: Vec<u64>,
  /// How often what waits is looked at, in seconds.
  pub every_seconds: u64,
  /// How long a stopping service waits for the sends under way, in seconds.
  pub stop_wait_seconds: u64,
}

crate::part!(pub RESENDS: Resends = "resends.toml");
