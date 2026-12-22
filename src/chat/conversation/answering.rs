//! Whose words the round a supervisor carries now answers.

use super::*;

/// The round a supervisor carries now, as far as it is anyone's own: the room it answers in, the senders of the
/// people's words it holds, whether it holds words brought in from elsewhere — an answer relayed out of another
/// room, a line the record keeps under another agent's name, or a line whose agent that record could not be read
/// for — and whether it holds a people's word the record gives no sender number to, which stands for nobody the
/// receiver can ask about. The one thing it is read for is the route naming the account an agent's verbs act as,
/// which settles from these whether the round is one person's own, so a tool of that person's own data acts for him
/// and for nobody else (docs/api.md, 「Supervisors」). Nor are `in_round`, `busy`, `round_room` or what a send of
/// the round holds open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answering {
  pub room: i64,
  pub peoples: HashSet<i64>,
  pub brought_in: bool,
  pub unattributed: bool,
}

impl Answering {
  /// A round answering no person's words in the room `room`: a notice, a quiet instruction or an agent's line.
  pub fn of(room: i64) -> Self {
    Answering {
      room,
      peoples: HashSet::new(),
      brought_in: false,
      unattributed: false,
    }
  }

  /// The same round holding the words of `peoples`.
  pub fn holding(mut self, peoples: impl IntoIterator<Item = i64>) -> Self {
    self.peoples.extend(peoples);

    self
  }

  /// The same round holding words brought in from another room or another agent, or words whose agent the record
  /// could not be read for, which are nobody's own anywhere.
  pub fn brought_in(mut self) -> Self {
    self.brought_in = true;

    self
  }

  /// The same round holding a people's word the record gives no sender number to, which is somebody else's: nobody
  /// answers for it.
  pub fn unattributed(mut self) -> Self {
    self.unattributed = true;

    self
  }
}

/// The round a supervisor carries now, standing in its conversations for as long as this guard does. It is written
/// under the lane's round lock, which keeps one round of a supervisor's lane going at a time, and goes before that lock
/// is given back — on an error, a cancelled future or a reset the guard is dropped with the round's future, so no
/// round is ever left recorded after it ended.
pub struct AnsweringRound(pub(super) Conversations);

impl Drop for AnsweringRound {
  fn drop(&mut self) {
    let mut state = self.0.state();

    state.answering = None;
    state.heard.clear();
  }
}

/// One person's message a round holds: its room, its number there and who said it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeardMessage {
  pub room: i64,
  pub message_id: i64,
  pub sender: i64,
}

/// Whose a set of messages is: the senders of its people's words, whether it holds a people's word the record
/// gives no sender number to, whether it holds words brought in from elsewhere, and which of its messages are
/// known to be a person's, each with its sender.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lines {
  pub peoples: Vec<i64>,
  pub unattributed: bool,
  pub brought_in: bool,
  pub messages: Vec<HeardMessage>,
}

impl Lines {
  /// The lines of `batch`, judged from what the record answered about each line's agent. A line the record keeps
  /// under another agent's name is one brought in, and a people's line it gives no sender number to is somebody
  /// else's: its speaker answers for nobody, so the round that holds it is not one person's own. Where the answer
  /// could not be read at all, no line is known to be an agent's and every one has to stand for a person's — in a
  /// room read through a person's own account the agent's words carry that person's number, so an unreadable read
  /// would hand another agent's words to one person's guard. Such a read is held to have brought words in from
  /// elsewhere, the way a relayed instruction is held to be one where its own row cannot be consulted.
  pub fn of(agent: &str, batch: &[Inbound], record: Result<HashMap<i64, String>, Fault>) -> Self {
    let (kept, unreadable) = match record {
      Ok(kept) => (kept, false),
      Err(_) => (HashMap::new(), true),
    };
    let said: Vec<&Inbound> = batch.iter().filter(|line| !kept.contains_key(&line.message_id)).collect();

    // A line that may be an agent's is left out: this list opens what a person may ask, where `peoples` closes it.
    let messages = said
      .iter()
      .filter(|_| !unreadable)
      .filter_map(|line| {
        Some(HeardMessage {
          room: line.chat_id,
          message_id: line.message_id,
          sender: line.sender_id?,
        })
      })
      .collect();

    Lines {
      messages,
      peoples: said.iter().filter_map(|line| line.sender_id).collect(),
      unattributed: said.iter().any(|line| line.sender_id.is_none()),
      brought_in: unreadable || kept.values().any(|named| named.trim() != agent.trim()),
    }
  }
}
