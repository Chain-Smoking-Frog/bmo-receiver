//! What the working session sends into a room a live talk stands in (docs/messages.md, 「The live talk」): with the
//! exchange on its words are the talk session's to tell, and a picture or a file goes out and only that is told.

use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::fill_marks;
use room_calls::sends::Asker;

use super::instructions::{Addressed, Queued, TALK_ONLY, queue};
use super::lane::Lane;
use super::talk_lane::Setup;
use crate::Fault;
use crate::receiver::Receiver;

// The kind a renewed note's row goes under.
const RENEWED_NOTE: &str = "talk-note";

/// The settings of the talk standing in the asker's room, where the asker is its supervisor's working session.
pub fn beside(receiver: &Receiver, asker: &Asker) -> Option<Setup> {
  let agent = asker.agent_name.as_deref()?.trim();
  let lane = Lane::of_session(agent, asker.session.as_deref()?)?;

  if asker.job || lane.live_room().is_some() {
    return None;
  }

  receiver.talk_lanes().beside(asker.room?, agent)
}

/// The words of a `say` or `speak` handed to the talk session to tell, answering the line its asker reads.
pub async fn handed_down(
  receiver: &Receiver,
  room: i64,
  agent: &str,
  how: &str,
  words: &str,
) -> Result<String, Fault> {
  let chat = room.to_string();
  let policy = &CHAT_ROUND.live_lane;
  let text = fill_marks(&policy.handed_down, &[("room", &chat), ("how", how), ("text", words)]);

  pass(receiver, room, agent, &text, None, None).await?;

  Ok(fill_marks(&policy.handed_down_line, &[("room", &chat)]))
}

/// The talk session told that a picture or a file went into its room.
pub async fn sent(
  receiver: &Receiver,
  room: i64,
  agent: &str,
  what: &str,
  words: &str,
) -> Result<(), Fault> {
  let marks = [("room", &*room.to_string()), ("what", what), ("text", words)];

  let text = fill_marks(&CHAT_ROUND.live_lane.handed_sent, &marks);

  pass(receiver, room, agent, &text, Some(TALK_ONLY), None).await
}

/// The talk session told of the room's note as it was renewed while the talk stands; one not yet taken is replaced.
pub async fn renewed(receiver: &Receiver, room: i64, agent: &str, note: &str) -> Result<(), Fault> {
  let text = fill_marks(&CHAT_ROUND.live_lane.note_renewed, &[("note", note)]);

  pass(receiver, room, agent, &text, Some(TALK_ONLY), Some(RENEWED_NOTE)).await
}

async fn pass(
  receiver: &Receiver,
  room: i64,
  agent: &str,
  text: &str,
  sort: Option<&str>,
  kind: Option<&str>,
) -> Result<(), Fault> {
  let queued = Queued {
    sort,
    kind,
    publisher: Some(&CHAT_ROUND.live_lane.tag),
    lane: Addressed::Live,
    ..Queued::default()
  };

  queue(receiver.db(), agent, room, text, &queued).await?;

  if let Some(pass) = receiver.pass() {
    pass.kick();
  }

  Ok(())
}
