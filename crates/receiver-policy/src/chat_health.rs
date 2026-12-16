//! What a room's session is told of its health (docs/voiced-notices.md): the notices the owner hears in the
//! agent's own voice, what a failure order names a broken chat round as, and the chat touch target as the receiver
//! declares it to the cache warmer.

use serde::Deserialize;

/// A notice's fact, as one English line, and the kind it stands under.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Notice {
  pub fact: String,
  pub kind: String,
}

/// What a failure order names a broken chat round as.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Order {
  pub what: String,
  /// A broken chat round of another agent's: with `{agent}` and `{where}`.
  pub another: String,
  pub check_seconds: u64,
}

/// The cache warmer's touch of a quiet room's session, and the chat touch target as the receiver declares it to
/// the warmer (docs/boundary-api.md, 「The cache warmer」).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Touch {
  pub label: String,
  pub rank: i64,
  pub idle_ms: i64,
  pub lifetime_ms: i64,
  pub margin_ms: i64,
  pub ping_bound_ms: i64,
  pub warm_by_default: bool,
  pub failure_touches: bool,
  pub honours_idle_override: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatHealth {
  pub outage_lifted: Notice,
  pub rest_lifted: Notice,
  pub order: Order,
  pub touch: Touch,
}

crate::part!(pub CHAT_HEALTH: ChatHealth = "chat-health.toml");
