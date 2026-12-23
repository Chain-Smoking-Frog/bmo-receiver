//! How long the receiver keeps what it reads of another unit before it asks again (docs/receiver.md, 「What is
//! kept for a moment」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
  /// How long a chat service's answer about a room is kept, in seconds.
  pub room_seconds: u64,
  /// How long a chat service is waited for when it is asked of a room, in seconds.
  pub road_answer_seconds: u64,
  /// How long a chat service that did not answer is asked of no room, in seconds.
  pub road_silent_seconds: u64,
  /// How long the agency's list of agents is kept, in seconds.
  pub agents_seconds: u64,
  /// How long the rooms a supervisor answers are kept for telling its loop, in seconds.
  pub loop_rooms_seconds: u64,
  /// How long the account a chat service's person is linked to is kept, in seconds.
  pub link_seconds: u64,
  /// How long the sender a person's messenger account attaches as is taken as linked, in seconds.
  pub attached_seconds: u64,
  /// How long a failed ask of a chat service — a listing or the sender an account attaches as — is kept before it
  /// is asked again, in seconds.
  pub failed_ask_seconds: u64,
  /// How long a room's members as its own chat service lists them answer, in seconds.
  pub members_seconds: u64,
  /// How long a page of a chat service's rooms or contacts answers, in seconds.
  pub pages_seconds: u64,
  /// How long one listing of the receiver's own is allowed to run, in seconds.
  pub listing_ask_seconds: u64,
  /// How long a search for people by name on a chat service is waited for, in seconds.
  pub people_search_seconds: u64,
  /// How long a screen's listing is waited for where nothing is kept, in seconds.
  pub listing_wait_seconds: u64,
  /// How old a kept listing may be before it answers nothing at all, in seconds.
  pub listing_stale_seconds: u64,
}

crate::part!(pub KEPT: Kept = "kept.toml");
