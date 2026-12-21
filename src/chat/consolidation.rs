//! The brain's consolidation as the receiver answers to it (docs/unified-bmo.md, 「The brain's consolidation」):
//! whether a round's agent's brain says a consolidation is due, which the round's index block then says; the line a
//! session about to be folded consolidates by; and a fold the receiver asked of a session
//! reported to the agent's brain so its marks of that session clear. Each is asked once; a failure is said in the
//! journal and leaves the round or the fold as it stands.

use crate::now_ms;
use crate::receiver::Receiver;
use receiver_policy::handover::HANDOVER;

/// Whether the agent's brain says a consolidation is due; no where the deployment names no brain, the agent has
/// none, or the brain did not answer.
pub async fn due(receiver: &Receiver, agent: &str) -> bool {
  let Some(brain) = receiver.units().brain.clone() else {
    return false;
  };

  // A lane's brain is its supervisor's.
  match brain.due(&super::lane::agent_of(agent)).await {
    Ok(due) => due.unwrap_or(false),
    Err(why) => {
      eprintln!("bmo-receiver: {agent}'s brain did not say whether a consolidation is due: {why}");

      false
    }
  }
}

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
