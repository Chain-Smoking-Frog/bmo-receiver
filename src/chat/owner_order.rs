//! Whether a message a call names is the owner's own word in the round that asks: one the round holds, said by a
//! person, and that person the owner.

use room_calls::sends::Asker;

use crate::accounts;
use crate::chat::handed;
use crate::receiver::Receiver;

/// Whether the message numbered `message` is the owner's word in the asker's own round, looked for in the room the
/// round works in and the room the call goes into. Where both rooms hold a message of that number, each has to be
/// the owner's. A job, a send outside the agent's own round and a call naming no message are no owner's word.
pub async fn owners(receiver: &Receiver, asker: &Asker, message: Option<i64>) -> bool {
  let (Some(agent), Some(round)) = (asker.agent_name.as_deref(), handed::round_room(asker)) else {
    return false;
  };
  let Some(message) = message.filter(|_| handed::own_round(receiver, asker)) else {
    return false;
  };
  let Some(runner) = receiver.runner() else {
    return false;
  };
  let senders: Vec<i64> = runner
    .heard(agent.trim(), asker.session.as_deref(), round)
    .into_iter()
    .filter(|said| said.message_id == message && (said.room == round || Some(said.room) == asker.room))
    .map(|said| said.sender)
    .collect();

  if senders.is_empty() {
    return false;
  }

  let owner = accounts::owner_senders(receiver).await;

  receiver.admin_senders().read(receiver).await;

  senders
    .iter()
    .all(|sender| owner.contains(sender) && receiver.speaks_as_admin(Some(*sender)))
}
