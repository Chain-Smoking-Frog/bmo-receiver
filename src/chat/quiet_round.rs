//! The refusal of a send an agent asks into a room while its quiet round works there (docs/bmo-window.md, 「Quiet
//! instruction」): a round no room's words opened that holds only agent-only rows is a record the agent reads, and
//! nothing of it goes into the room.

use receiver_codes::SendRefusal;
use room_calls::sends::Asker;

use crate::receiver::Receiver;

/// The refusal of a send the agent's session asks into a room its quiet round works in; none for an asker naming no
/// agent or no room, a job's send, or a room no quiet round of the agent's works in.
pub fn refused(receiver: &Receiver, asker: &Asker) -> Option<String> {
  let agent = asker.agent_name.as_deref().map(str::trim).filter(|agent| !agent.is_empty())?;
  let room = asker.room?;

  (!asker.job
    && receiver
      .runner()
      .is_some_and(|runner| runner.in_quiet_round(agent, asker.session.as_deref(), room)))
  .then(|| {
    SendRefusal::Quiet {
      agent: agent.to_owned(),
      room,
    }
    .to_string()
  })
}
