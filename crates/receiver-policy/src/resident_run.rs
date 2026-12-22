//! One send put into an agent's standing program, as the receiver composes it: how full a session may be before it is folded.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResidentRun {
  /// How full a session's context may be before it is folded once its run is over.
  pub fold_ratio: f64,
}

crate::part!(pub RESIDENT_RUN: ResidentRun = "resident-run.toml");
