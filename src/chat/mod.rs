//! The conversations of every conversational agent in its rooms (docs/wake.md; docs/bmo-window.md): each room's
//! queue, rounds, window and waits, the round's send on the agent's session with the words pushed into it, the
//! answer sent on the road the round answers on, and the instruction pass over every agent's rows.

pub mod answer_watch;
pub mod around;
pub mod ask;
pub mod attach;
pub mod briefing;
pub mod cache;
pub mod consolidation;
pub mod context;
pub mod conversation;
pub mod cut_off;
pub mod double_slots;
pub mod fold;
pub mod generation;
pub mod handed;
pub mod handed_over;
pub mod handoff;
pub mod health;
pub mod instructions;
pub mod lane;
pub mod live;
pub mod mid_round;
pub mod notices;
pub mod overtime;
pub mod progress;
pub mod quiet_round;
pub use room_calls::promises;
pub mod prompt;
pub mod read_mark;
pub mod records;
pub mod relaunch;
pub mod relays;
pub mod reply;
pub mod reset;
pub mod restart;
pub mod round_log;
pub mod runner;
pub mod shape;
pub mod situation;
pub mod spoken;
pub mod talk;
pub mod touch;
pub mod turnover;
pub mod typed;
pub mod voices;
