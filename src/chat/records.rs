//! The records kept beside a room's runs (docs/store.md, `run_records`): the receiver neither writes nor reads
//! one, and a room's go with the room.

use crate::room_record::{As, RoomHolding, Rows};

// A run's records go with its room: a chat run's by the room its name opens with, any other run's where its log
// lines are the room's, but a job's, whose run and records stay with the job.
crate::room_holding!(RoomHolding::Goes {
  rows: Rows {
    table: "run_records",
    condition: "run LIKE 'chat:' || CAST($1 AS TEXT) || ':%'",
    room: As::Number,
    reads: &[],
  },
  column: None,
  files: None,
  why: "what a room's runs wrote down goes with the runs",
});
