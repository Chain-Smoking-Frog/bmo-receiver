//! What a talk's lane asks of its conversations as the talk ends: the words it did not read, and its summary.

use std::collections::HashSet;

use super::*;

impl Conversations {
  /// Every word of a room's waiting in this lane taken out of it, oldest first, each with what its road said of
  /// the room, and the room's conversation closed.
  pub async fn drain(&self, chat_id: i64) -> Vec<(Inbound, Room)> {
    // What a word no conversation holds is handed on with; a room that cannot be read is taken as sealed.
    let facts = self.0.receiver.roads().room_facts(chat_id).await.unwrap_or_else(|why| {
      eprintln!("chat {chat_id}: the room's facts were not read: {why}");

      Room {
        sealed: true,
        ..Room::default()
      }
    });
    let words = {
      let mut state = self.state();
      let mut words: Vec<(Inbound, Room)> = Vec::new();

      if let Some(back) = state.given_back.remove(&chat_id) {
        words.extend(back.words.into_iter().map(|word| (word, back.room)));
      }

      if let Some(conv) = state.active.get_mut(&chat_id) {
        let room = conv.room;
        let taken = conv.carried.as_mut().and_then(|carried| carried.taken.take());

        words.extend(
          taken
            .map(|taken| taken.messages)
            .unwrap_or_default()
            .into_iter()
            .map(|word| (word, room)),
        );
        words.extend(conv.buffer.drain(..).map(|word| (word, room)));
      }

      for delivery in state.drop_deliveries(|room| room == chat_id) {
        words.extend(delivery.words.into_iter().map(|word| (word, delivery.room)));
      }

      let gathered = state.queue.remove(&chat_id).unwrap_or_default();

      let room = state.active.get(&chat_id).map_or(facts, |conv| conv.room);

      words.extend(gathered.into_iter().map(|word| (word, room)));
      words
    };

    self.close(chat_id).await;

    let mut seen = HashSet::new();
    let mut words: Vec<(Inbound, Room)> = words
      .into_iter()
      .filter(|(word, _)| word.chat_id == chat_id && seen.insert(word.message_id))
      .collect();

    words.sort_by_key(|(word, _)| word.message_id);
    words
  }

  /// The talk's session asked for its summary, as a quiet round of the room behind whatever round is running;
  /// none where it wrote none.
  pub async fn talk_summary(&self, chat_id: i64, prompt: &str) -> Option<String> {
    let _lock = self.0.round.take("a talk's summary").await;
    let asking = Asking {
      chat_id,
      session: String::new(),
      prompt: prompt.to_owned(),
      via: None,
      answers: vec![],
      began: now_ms(),
      context: Default::default(),
      standing: true,
      once: true,
      handoff: false,
    };
    let held = self.held_session(chat_id).await;
    let asked = self.carry_quietly(&asking, &held).await;

    // Cleared under the round's lock, so no send before the summary is told the talk is on again.
    self.0.receiver.talk_lanes().untold(chat_id);

    self.close_idle(chat_id).await;

    match asked {
      Ok(reply) => Some(crate::form::strip_prompt_scaffolding(&reply.text)).filter(|text| !text.is_empty()),
      Err(failure) => {
        eprintln!("chat {chat_id}: the talk's session wrote no summary: {}", failure.said());

        None
      }
    }
  }

  // A conversation a quiet round opened and left with nothing to do is closed.
  async fn close_idle(&self, chat_id: i64) {
    let idle = self
      .state()
      .active
      .get(&chat_id)
      .is_some_and(|conv| !conv.has_round() && conv.buffer.is_empty() && conv.instructions.is_empty());

    if idle {
      self.close(chat_id).await;
    }
  }
}
