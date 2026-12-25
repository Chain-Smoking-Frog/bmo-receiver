//! The chat receiver, `bmo-receiver` (docs/boundary-api.md): what becomes of a message whichever chat service
//! hands it over. It keeps the rooms, their rules, rights and windows, builds the envelope a round goes out in,
//! and wakes the agents a room's words, a quiet instruction or a job's end call for. Every other unit is
//! reached through a port over HTTP; the chat services through bmo-chat-client.

pub mod accounts;
pub mod answer_watches;
pub mod audience;
pub mod brain_signals;
pub mod chat;
pub mod command;
pub mod config;
pub mod dashes;
pub mod data_root;
pub mod designed;
pub mod events;
pub mod federation;
pub mod form;
pub mod ground;
pub mod hearing;
pub mod json;
pub mod kept;
pub mod listings;
pub mod open_files;
pub mod owner_room;
pub mod person_joins;
pub mod platform_mode;
pub mod presence;
pub mod private_rooms;
pub mod quiet;
pub mod receiver;
pub mod relations;
pub mod retired;
pub mod road_facts;
pub mod roads;
pub mod room_moves;
pub mod room_record;
pub mod rounds;
pub mod routes;
pub mod run_lines;
pub mod service_start;
pub mod store;
pub mod tool_env;
pub mod tools_heard;
pub mod verbs;
pub mod web_address;
pub mod workers;

/// The text readings a JavaScript side is kept answers with, held in the shared crate so the receiver's verbs
/// and its tools read it alike.
pub use room_calls::js;

pub use store::{Fault, all, chat_ids, holds_room, one, run, set_room};

/// The version this build answers with: the set's, which the testbed hands the build as `BMO_VERSION`, else
/// the manifest's placeholder (bmo-chat's `docs/conventions.md`, 「Versions」).
pub const VERSION: &str = match option_env!("BMO_VERSION") {
  Some(version) => version,
  None => env!("CARGO_PKG_VERSION"),
};

/// The moment it is, in epoch milliseconds.
pub fn now_ms() -> i64 {
  std::time::SystemTime::now()
    .duration_since(std::time::UNIX_EPOCH)
    .map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}
