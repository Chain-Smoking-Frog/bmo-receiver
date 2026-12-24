//! Which notification sounds a voice note is heard with, and where.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Alerts {
  /// The most sounds one voice note is heard with.
  pub most_sounds: usize,
  /// The least time between two sounds, in milliseconds, as `chars_per_second` judges it.
  pub gap_ms: u64,
  /// How many letters and digits a voice says in a second: an estimate, so a faster voice brings two sounds closer.
  pub chars_per_second: u64,
}

crate::part!(pub ALERTS: Alerts = "alerts.toml");
