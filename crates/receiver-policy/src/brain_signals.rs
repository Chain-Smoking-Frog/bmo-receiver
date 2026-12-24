//! What happened told to the brain (docs/receiver.md, 「What the brain is told happened」): how often and how many.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrainSignals {
  /// How long the clock rests between two passes, in seconds.
  pub every_seconds: u64,
  /// The most signals one read takes from the queue.
  pub batch: i64,
}

crate::part!(pub BRAIN_SIGNALS: BrainSignals = "brain-signals.toml");
