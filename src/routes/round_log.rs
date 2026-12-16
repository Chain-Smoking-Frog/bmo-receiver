//! A room's round log as the console reads it (docs/instruction.md, 「The round log」): the rounds named, or the
//! room's newest rounds where the read names none, each with the rows its rounds and its end wrote.

use axum::extract::{RawQuery, State};
use serde::Deserialize;
use serde_json::json;

use super::{Answered, Served, answered, query, rounds_of, store};

use crate::chat::round_log as log;
use crate::room_moves::under;

#[derive(Deserialize)]
pub struct Asked {
  room: i64,

  #[serde(default)]
  rounds: String,

  /// How many of the room's newest rounds a read naming none answers.
  #[serde(default)]
  limit: Option<u64>,
}

// How many of a room's newest rounds a read naming none answers, unless it asks for another count, and the most
// it may ask for.
const NEWEST_ROUNDS: u64 = 20;
const NEWEST_ROUNDS_MOST: u64 = 200;

/// For a room and the rounds named, or its newest rounds where a read names none, every row each round wrote.
pub async fn rounds(State(served): State<Served>, raw: RawQuery) -> Answered {
  let asked = query::<Asked>(raw)?;
  let db = served.receiver.db();
  let (rounds, more) = if asked.rounds.trim().is_empty() {
    let limit = asked.limit.unwrap_or(NEWEST_ROUNDS).clamp(1, NEWEST_ROUNDS_MOST);

    log::newest_rounds(db, asked.room, limit).await.map_err(store)?
  } else {
    (
      rounds_of(&under(&served.receiver, asked.room).await.map_err(store)?, &asked.rounds),
      false,
    )
  };
  let items = log::read(db, asked.room, &rounds).await.map_err(store)?;

  answered(json!({ "items": items, "more": more }))
}
