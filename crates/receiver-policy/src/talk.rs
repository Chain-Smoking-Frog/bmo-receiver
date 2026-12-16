//! The lines a console talk's message is composed in (docs/api.md, 「Talks」, `POST /talks`).

use serde::Deserialize;

/// What an item's state is called in its talk's note.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemStates {
  pub done: String,
  pub merged: String,
  pub stop: String,
  pub stop_pending: String,
  pub pause: String,
  pub pause_pending: String,
  pub held: String,
  pub held_failure: String,
  pub held_pending: String,
  pub waiting: String,
}

/// The talk about one TODO item.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
  pub tag: String,
  pub note: String,
  pub states: ItemStates,
}

/// The talk about one document.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
  pub passage_clip: usize,
  pub tag: String,
  pub note: String,
  pub passage: String,
  pub under: String,
  pub translated: String,
}

/// The talk about anything a caller names.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct About {
  pub tag: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Talk {
  pub messages_given: usize,
  pub message_clip: usize,
  pub before: String,
  pub owner: String,
  pub agent: String,
  pub item: Item,
  pub document: Document,
  pub about: About,
}

crate::part!(pub TALK: Talk = "talk.toml");
