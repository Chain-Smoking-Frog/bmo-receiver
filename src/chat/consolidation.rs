//! The brain's consolidation as the receiver answers to it (docs/unified-bmo.md, 「The brain's consolidation」):
//! whether a round's agent's brain says a consolidation is due, which the round's index block then says; the one
//! quiet send a session about to be folded is asked to consolidate in; and a fold the receiver asked of a session
//! reported to the agent's brain so its marks of that session clear. Each is asked once; a failure is said in the
//! journal and leaves the round or the fold as it stands.

use receiver_policy::handover::HANDOVER;
use receiver_ports::agency::{Delivery, SendAsk, SendRoom};

use crate::receiver::Receiver;
use crate::{now_ms, rounds};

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

/// The instruction a session about to be folded consolidates its brain by: one whispered line of the system's own.
pub fn instruction() -> String {
  super::instructions::plain(&HANDOVER.chat.tag, true, &HANDOVER.chat.consolidate, now_ms())
}

/// The session about to be folded asked one quiet send to consolidate its brain, answering `chat_id`, waited on until it ends; whether it was carried. The fold never waits on more than this: where the
/// send cannot be composed, is refused or fails, the journal says the consolidation was skipped.
pub async fn before_fold(receiver: &Receiver, agent: &str, session: &str, chat_id: i64) -> bool {
  let skipped = |why: String| {
    eprintln!(
      "bmo-receiver: {agent}'s consolidation before the fold of session {session} was skipped: {why}"
    );

    false
  };
  let send = SendAsk {
    session: session.to_owned(),
    prompt: instruction(),
    room: Some(SendRoom { chat_id }),
    via: None,
    answers: vec![],
    began: Some(now_ms()),
    round: Some(rounds::of_round(chat_id)),
    files: vec![],
    key: None,
  };

  // The fold's holder waits on the agency here: a handoff asked from inside this send is not held behind it.
  let _at_agency = receiver.waits_on_agency(agent);

  match receiver.units().agency.send(&send).await {
    Ok(Delivery::Delivered) => true,
    Ok(Delivery::Blocked) => skipped("the session took no send".to_owned()),
    Err(why) => skipped(why.to_string()),
  }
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
