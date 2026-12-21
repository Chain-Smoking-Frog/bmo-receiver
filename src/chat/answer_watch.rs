//! The line a round carries for a watched sender's words (docs/bmo-window.md, 「What every round carries」).

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::fill_marks;

use super::shape::{flatten, line_sender};
use crate::Fault;
use crate::answer_watches::{self, Watch};
use crate::receiver::{Inbound, Receiver};

/// One line of the system's own for each watch of `agent` whose person said any of `batch` in the watch's room, at
/// the time of the first such message. It goes by who speaks, whatever woke the agent.
pub async fn watch_lines(
  receiver: &Receiver,
  agent: &str,
  batch: &[Inbound],
) -> Result<Vec<String>, Fault> {
  let mut unshown: HashMap<i64, Vec<Watch>> = HashMap::new();
  let mut lines = Vec::new();

  for message in batch {
    let watches = match unshown.entry(message.chat_id) {
      Entry::Occupied(entry) => entry.into_mut(),
      Entry::Vacant(entry) => {
        entry.insert(answer_watches::on(receiver.db(), message.chat_id, agent).await?)
      }
    };

    if watches.is_empty() {
      continue;
    }

    let sender = line_sender(receiver, message).await;

    watches.retain(|watch| {
      let spoke = watch.person == sender;

      if spoke {
        lines.push(line(watch, message.sent_at));
      }

      !spoke
    });
  }

  Ok(lines)
}

fn line(watch: &Watch, at: i64) -> String {
  let said = &CHAT_ROUND.answer_watch;
  let text = fill_marks(
    &said.line,
    &[
      ("id", &watch.id.to_string()),
      ("room", &watch.chat_id.to_string()),
      ("person", &flatten(&watch.person)),
      ("asked", &flatten(&watch.asked)),
      ("awaited", &flatten(&watch.awaited)),
      ("why", &flatten(&watch.why)),
      ("then", &flatten(&watch.then)),
    ],
  );

  super::instructions::plain(&said.tag, &text, at)
}
