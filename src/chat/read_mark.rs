//! The read mark the receiver's own record puts on a private room's messages (docs/messages.md, 「Read counts」):
//! the moment a message is handed to the account's own session, the record counts it read by the one person the
//! room is private to, so the console colours its sent mark read. A group room is none of this module's: its reads
//! are what its chat services tell, and nothing here marks them.

use std::collections::BTreeSet;

use crate::accounts::{self, Privacy};
use crate::events;
use crate::receiver::{Receiver, platform};
use crate::roads::Road;

/// The messages handed to a session, each by its room and its number there: in every room the record keeps as one
/// account's private room, each message stands read by that one person, and a mark that moved is told on the
/// stream as the message's `message-changed`. A room no account holds is passed over, a mark already standing
/// moves nothing, and one that could not be written is said in the log and lets the round go on.
pub async fn mark(receiver: &Receiver, delivered: &[(i64, i64)]) {
  let rooms: BTreeSet<i64> = delivered.iter().map(|(room, _)| *room).collect();

  for room in rooms {
    if !matches!(accounts::privacy(receiver, room).await, Ok(Privacy::Of(_))) {
      continue;
    }

    for (_, message_id) in delivered.iter().filter(|pair| pair.0 == room) {
      match platform::read_count(receiver.db(), room, *message_id, Road::Record.key(), 1).await {
        Ok(true) => receiver.news().publish(&events::message_changed(room, *message_id)),
        Ok(false) => {}
        Err(why) => {
          eprintln!("chat {room}: message {message_id}'s read mark was not written down: {why}");
        }
      }
    }
  }
}
