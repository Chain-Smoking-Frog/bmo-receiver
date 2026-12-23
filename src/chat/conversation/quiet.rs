//! The mark a quiet round stands under in its room's conversation, released however the round ends.

use super::*;

// How a room's conversation stood before a quiet round was opened in it.
pub(super) struct Stood {
  pub(super) opened: bool,
  pub(super) in_flight: bool,
  pub(super) said: bool,
  pub(super) working: Option<Working>,
  pub(super) carried: Option<Carried>,
}

/// What a released quiet round leaves to be decided of its conversation.
pub(super) struct Released {
  opened: bool,
  said: bool,
}

// The quiet round's mark on a room's conversation. Dropped unreleased, its round was abandoned: what was pushed
// into it goes back and what waits opens the room's next round.
pub(super) struct QuietMark {
  conversations: Conversations,
  chat_id: i64,
  round: String,
  stood: Option<Stood>,
}

impl QuietMark {
  pub(super) fn new(conversations: Conversations, chat_id: i64, round: String, stood: Stood) -> Self {
    Self {
      conversations,
      chat_id,
      round,
      stood: Some(stood),
    }
  }

  // The conversation as it stood before, once; none where the mark no longer stands on it.
  pub(super) fn release(&mut self) -> Option<Released> {
    let stood = self.stood.take()?;
    let mut state = self.conversations.state();
    let conv = state.active.get_mut(&self.chat_id)?;

    if conv.quiet.as_deref() != Some(&self.round) {
      return None;
    }

    let said = conv.said;

    conv.quiet = None;
    conv.said = stood.said || (stood.in_flight && said);

    if conv.in_flight {
      // A round of the pump that started meanwhile has written its own, which stays.
      if conv.working.as_ref().is_none_or(|working| working.round == self.round) {
        conv.working = stood.working;
      }

      if conv.carried.is_none() {
        conv.carried = stood.carried;
      }
    } else {
      conv.working = None;
      conv.carried = None;
    }

    Some(Released {
      opened: stood.opened,
      said,
    })
  }
}

impl Drop for QuietMark {
  fn drop(&mut self) {
    if self.stood.is_none() {
      return;
    }

    let carried = {
      let mut state = self.conversations.state();
      let marked = state
        .active
        .get(&self.chat_id)
        .is_some_and(|conv| conv.quiet.as_deref() == Some(&self.round));

      if marked {
        state.give_back_taken(self.chat_id);
      }

      state
        .active
        .get_mut(&self.chat_id)
        .filter(|_| marked)
        .and_then(|conv| conv.carried.take())
    };

    let released = self.release();
    let conversations = self.conversations.clone();
    let chat_id = self.chat_id;

    let round = self.round.clone();

    tokio::spawn(async move {
      // What was pushed into the abandoned send is settled as a send that never ended.
      if let Some(carried) = carried {
        let abandoned = Failure::Transport("the send was abandoned before its end".to_owned());

        conversations.settle_quiet(chat_id, &round, carried, Some(&abandoned)).await;
      }

      if let Some(released) = released {
        let window = conversations.window_ms().await;

        conversations.settle_released(chat_id, released, window).await;
      }
    });
  }
}

impl Conversations {
  // The room's conversation as it stood before its quiet round.
  pub(super) async fn stand_again(&self, chat_id: i64, mut mark: QuietMark) {
    let window = self.window_ms().await;

    if let Some(released) = mark.release() {
      self.settle_released(chat_id, released, window).await;
    }
  }

  // What follows a released quiet round: a conversation the round opened closes unless something was said or read
  // in it, as does one whose deadline passed while the round stood, and what still waits opens the room's next
  // round.
  async fn settle_released(&self, chat_id: i64, released: Released, window: i64) {
    let closes = {
      let mut state = self.state();
      let Some(conv) = state.active.get_mut(&chat_id) else { return };
      let unclocked = released.opened || (!conv.has_round() && conv.timer.is_none());
      let waits = !conv.buffer.is_empty() || !conv.instructions.is_empty();
      let kept = conv.answered || released.said || waits;

      if unclocked && kept {
        self.set_deadline(conv, chat_id, window);
      }

      unclocked && !kept
    };

    if closes {
      self.close(chat_id).await;
    }

    self.pump_pending(chat_id);
  }
}
