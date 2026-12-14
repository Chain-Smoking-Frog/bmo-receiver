//! One person's senders told to the brain (docs/receiver.md, 「One person's senders in the brain」): how often they
//! are read and told again.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonJoins {
  /// How often every person's senders are read and told again.
  pub again_seconds: u64,
}

crate::part!(pub PERSON_JOINS: PersonJoins = "person-joins.toml");
