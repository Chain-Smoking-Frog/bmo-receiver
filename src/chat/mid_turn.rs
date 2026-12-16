//! Words that arrive while a round's turn is working, put into that turn at its next look rather than held for
//! the next round (the agency's `docs/agent-control.md`, 「Words that arrive while a turn is working」;
//! docs/bmo-window.md, 「The openings」, `push`): the one paragraph they go in as, the chat and system lines a round's
//! own turn carries, in the order they arrived, with no marker, count or scope line of their own.

use crate::Fault;
use crate::receiver::{Inbound, Receiver};

/// What a push carries into the working turn.
pub struct Push<'a> {
  pub receiver: &'a Receiver,
  pub messages: &'a [Inbound],
  pub instructions: &'a [String],
  /// The rows the instructions came as, in the same order.
  pub instruction_ids: &'a [i64],
}

/// The paragraph a push goes in as, and the instructions as the session reads them.
pub struct Paragraph {
  pub text: String,
  pub instructions: String,
}

/// The paragraph the push's words go into the working turn as: the lines the round's own are, one to a message and one
/// to an instruction, in the order they arrived, each message from another room on the lane keeping its room's tag.
pub async fn paragraph(push: &Push<'_>) -> Result<Paragraph, Fault> {
  let (lines, shown) =
    super::prompt::lines_in_order(push.receiver, push.messages, push.instruction_ids, push.instructions)
      .await?;

  Ok(Paragraph {
    text: lines.join("\n"),
    instructions: shown.join("\n"),
  })
}
