//! A line a person typed into the default answerer's program, as the round that composes it reads it (docs/bmo-window.md,
//! 「A line typed into the program」).
//!
//! The line is the owner's alone, since only he reaches the program, and it is read as one of the system's own lines:
//! the answer stays on the program's screen.

use receiver_policy::chat_round::CHAT_ROUND;

use super::conversation::{BoxFuture, Conversations, Typing};
use crate::Fault;
use crate::receiver::Receiver;

/// What the program is handed beside the line: the line as one of the system's own, under the tag, at the moment
/// it was typed.
pub fn context(text: &str, at_ms: i64) -> String {
  super::instructions::plain(&CHAT_ROUND.typed.tag, text, at_ms)
}

// The default answerer's conversations compose a line typed into its program.
impl Typing for Conversations {
  fn typed_line<'a>(
    &'a self,
    _receiver: &'a Receiver,
    _agent: &'a str,
    text: &'a str,
    session_id: &'a str,
    at_ms: i64,
  ) -> BoxFuture<'a, Result<String, Fault>> {
    Box::pin(Conversations::typed_line(self, text, session_id, at_ms))
  }
}
