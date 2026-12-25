//! The cache keeper's touch of the default answerer's session, as the receiver puts it in (docs/bmo-window.md, 「The
//! touch」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keepalive {
  pub tag: String,
  pub prompt: String,
}

crate::part!(pub KEEPALIVE: Keepalive = "keepalive.toml");
