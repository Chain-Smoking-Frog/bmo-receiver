//! The brain's consolidation as the receiver answers to it (docs/unified-bmo.md, 「The brain's consolidation」):
//! the line a session about to be folded consolidates by, and a fold the receiver asked of a session reported to
//! the agent's brain so its marks of that session clear. A report is made once; a failure is said in the journal
//! and leaves the fold as it stands.

use crate::now_ms;
use crate::receiver::Receiver;
use receiver_policy::handover::HANDOVER;

/// The instruction a session about to be folded consolidates its brain by: one line of the system's own.
pub fn instruction() -> String {
  super::instructions::plain(&HANDOVER.chat.tag, &HANDOVER.chat.consolidate, now_ms())
}

/// A fold of `session` reported to the agent's brain, under the session's id as its key; whether the brain took
/// it.
pub async fn report_fold(receiver: &Receiver, agent: &str, session: &str) -> bool {
  let Some(brain) = receiver.units().brain.clone() else {
    return false;
  };

  match brain.fold(&super::lane::agent_of(agent), session).await {
    Ok(Some(_)) => true,
    Ok(None) => {
      eprintln!("bmo-receiver: the fold of session {session} was reported to no brain: {agent} has none");

      false
    }
    Err(why) => {
      eprintln!("bmo-receiver: the fold of session {session} was not reported to {agent}'s brain: {why}");

      false
    }
  }
}
