//! The rest as the receiver lifts it (docs/receiver.md): when a login rests, and until when, is the agency's.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rest {
  /// How often a rest past its end is looked for and lifted, in seconds.
  pub lift_check_seconds: u64,
  /// How long after a line that surely did not reach its room it is said again, in seconds; twice as long each
  /// time after; a room that could not be read for its line is asked again after the same waits.
  pub say_again_seconds: i64,
  /// In how many sends at most such a line is said.
  pub say_tries: u32,
  /// How long the telling waits for one such line's send, in seconds, before it goes on; the send settles
  /// its room's record itself as it ends.
  pub say_within_seconds: u64,
  /// How long the deployment has answered before the rooms told of a usage limit are told it lifted, in seconds.
  pub lifted_after_seconds: i64,
}

crate::part!(pub REST: Rest = "rest.toml");
