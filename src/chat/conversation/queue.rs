//! How a room's words are gathered, delivered and pumped into its rounds.

use super::*;
use crate::chat::talk_report::{self, Sending};
use crate::receiver::wake::rest;

impl Conversations {
  // The deadline the window stands until.
  pub(super) fn set_deadline(&self, conv: &mut Conv, chat_id: i64, ms: i64) {
    if let Some(timer) = conv.timer.take() {
      timer.abort();
    }

    let this = self.clone();

    conv.timer = Some(tokio::spawn(async move {
      tokio::time::sleep(Duration::from_millis(ms.max(0) as u64)).await;
      Box::pin(this.on_deadline(chat_id)).await;
    }));
  }

  async fn restart_timer(&self, chat_id: i64) {
    let ms = self.window_ms().await;
    let mut state = self.state();

    if let Some(conv) = state.active.get_mut(&chat_id) {
      self.set_deadline(conv, chat_id, ms);
    }
  }

  pub(super) async fn restart_window(&self, chat_id: i64) {
    self.restart_timer(chat_id).await;

    let until = now_ms() + self.window_ms().await;

    if let Some(conv) = self.state().active.get_mut(&chat_id) {
      conv.window_until = until;
    }

    self.set_window(chat_id, until).await;
  }

  async fn on_deadline(&self, chat_id: i64) {
    let closes = {
      let mut state = self.state();
      let Some(conv) = state.active.get_mut(&chat_id) else {
        return;
      };

      // The deadline has come: its timer is the task running this, which nothing is to abort now.
      drop(conv.timer.take());

      conv.answered && conv.buffer.is_empty() && conv.instructions.is_empty() && !conv.has_round()
    };

    if closes {
      self.close(chat_id).await;
      return;
    }

    let pumps = self.state().active.get(&chat_id).is_some_and(|conv| !conv.has_round());

    // The round the deadline sets going is no part of the deadline's own task.
    if pumps {
      self.spawn_pump(chat_id);
    }
  }

  /// A room's message joins its queue rather than waking the session at once; a message that calls the agent opens
  /// the room's window now, so what the caller adds meanwhile is let in (docs/wake.md, 「The room's queue and the
  /// round」).
  pub async fn enqueue(&self, message: Inbound, room: Room, opens_window: bool) {
    let chat_id = message.chat_id;

    if opens_window {
      self.open_window(chat_id).await;
    }

    let mut state = self.state();

    // From here until a round takes it the message stands queued in the picture (docs/receiver.md, 「The event
    // stream」).
    if !state.active.get(&chat_id).is_some_and(|conv| conv.seen.contains(&message.message_id)) {
      self.0.receiver.news().queue_message(chat_id, message.message_id);
    }

    match state.queue.get_mut(&chat_id) {
      Some(gathering) => gathering.push(message),
      None => {
        let this = self.clone();
        let delay = self.0.timings.queue;

        state.queue.insert(chat_id, vec![message]);
        tokio::spawn(async move {
          tokio::time::sleep(delay).await;
          drop(this.0.queue_hold.read().await);

          // The batch counts as delivering from the moment it leaves the queue, under the same lock, so no moment
          // finds it in neither while its conversation is still being woken.
          let mut state = this.state();
          let gathered = state.queue.remove(&chat_id).unwrap_or_default();
          let number = state.expect(Delivery::new(chat_id, room, gathered.clone(), vec![]));
          let delivering = this.clone();

          this.set_off(&mut state, number, async move {
            Box::pin(delivering.deliver(chat_id, gathered, room)).await;
          });
        });
      }
    }
  }

  // A call opens its room's window: a conversation already running takes it as its own; otherwise the window is
  // written down at once and the conversation the queue is about to wake takes it over.
  async fn open_window(&self, chat_id: i64) {
    if self.is_active(chat_id) {
      self.restart_window(chat_id).await;
      return;
    }

    let until = now_ms() + self.window_ms().await;

    if self.window_until(chat_id).await < until {
      self.set_window(chat_id, until).await;
    }

    self.state().called_windows.insert(chat_id, until);
  }

  async fn deliver(&self, chat_id: i64, batch: Vec<Inbound>, room: Room) {
    self.publish(json!({
      "type": "queued",
      "chatId": chat_id,
      "messageId": batch.last().map(|message| message.message_id),
      "detail": format!("{} message(s)", batch.len()),
    }));

    if self.is_active(chat_id) {
      self.state().called_windows.remove(&chat_id);

      for message in batch {
        self.forward(message).await;
      }

      return;
    }

    self.wake(batch, room).await;
  }

  /// A room's conversation woken by the words it was handed.
  pub async fn wake(&self, seed: Vec<Inbound>, room: Room) {
    let Some(first) = seed.first().cloned() else {
      return;
    };
    let chat_id = first.chat_id;

    if self.is_active(chat_id) {
      for message in seed {
        self.forward(message).await;
      }

      return;
    }

    self.remember_room(chat_id).await;

    let held = self.held_session(chat_id).await;
    let window = self.window_ms().await;
    let pumps = {
      let mut state = self.state();

      if state.active.contains_key(&chat_id) {
        false
      } else {
        let called = state.called_windows.remove(&chat_id).unwrap_or(0);
        let mut conv = Conv::new(chat_id, room, held);

        for message in seed {
          if conv.seen.insert(message.message_id) {
            conv.buffer.push(message);
          }
        }

        if let Some(back) = state.given_back.remove(&chat_id) {
          conv.take_back(back);
        }

        conv.window_until = called;
        self.set_deadline(&mut conv, chat_id, window);
        state.active.insert(chat_id, conv);
        self.ring();
        true
      }
    };

    if pumps {
      self.spawn_pump(chat_id);
    }
  }

  // Words or a quiet instruction have just come in: the working round's look pushes them without waiting for its
  // next tick. The permit is kept where no look waits yet.
  fn ring(&self) {
    self.0.arrived.notify_one();
  }

  async fn forward(&self, message: Inbound) {
    let chat_id = message.chat_id;
    let (restarts, pumps) = {
      let mut state = self.state();
      let Some(conv) = state.active.get_mut(&chat_id) else {
        return;
      };

      if !conv.seen.insert(message.message_id) {
        return;
      }

      conv.buffer.push(message);
      self.ring();

      // The conversation lives on while its room is let in, but the room speaking does not open the window.
      let restarts = conv.answered;

      if restarts {
        conv.answered = false;
      }

      (restarts, !conv.has_round())
    };

    if restarts {
      self.restart_timer(chat_id).await;
    }

    if pumps {
      self.spawn_pump(chat_id);
    }
  }

  /// A quiet instruction the working send's program is to read at once.
  pub async fn instruct_now(&self, chat_id: i64, text: String) {
    self.join(chat_id, text, None, None, Vec::new(), true).await;
  }

  /// A quiet instruction joins the room's own session like a message, but consumes nothing and is never seen in
  /// the room; a row of the archive's is settled once the round that takes it has ended.
  pub async fn instruct(
    &self,
    chat_id: i64,
    text: String,
    id: Option<i64>,
    via: Option<String>,
    events: Vec<SituationEvent>,
  ) {
    self.join(chat_id, text, id, via, events, false).await;
  }

  async fn join(
    &self,
    chat_id: i64,
    text: String,
    id: Option<i64>,
    via: Option<String>,
    events: Vec<SituationEvent>,
    urgent: bool,
  ) {
    self.remember_room(chat_id).await;
    println!("quiet instruction for chat {chat_id}: {}", text.split('\n').next().unwrap_or_default());

    let (exists, pumps) = {
      let mut state = self.state();

      match state.active.get_mut(&chat_id) {
        Some(conv) => {
          conv.instructions.push(text.clone());
          conv.instruction_ids.extend(id);
          conv.instruction_roads.extend(via.clone());
          conv.instruction_events.extend(events.clone());
          conv.urgent |= urgent;
          self.ring();
          (true, !conv.has_round())
        }
        None => (false, false),
      }
    };

    if exists {
      if pumps {
        self.spawn_pump(chat_id);
      }

      return;
    }

    let room = Room {
      identity: None,
      private_to: None,
      sealed: false,
    };
    let held = self.held_session(chat_id).await;
    let window = self.window_ms().await;
    let pumps = {
      let mut state = self.state();

      // The words a failed round left unread open the conversation with the instruction.
      let back = if state.active.contains_key(&chat_id) {
        None
      } else {
        state.given_back.remove(&chat_id)
      };

      // A conversation another word opened meanwhile takes the instruction as its own.
      match state.active.entry(chat_id) {
        std::collections::hash_map::Entry::Occupied(mut standing) => {
          let conv = standing.get_mut();

          conv.instructions.push(text);
          conv.instruction_ids.extend(id);
          conv.instruction_roads.extend(via);
          conv.instruction_events.extend(events);
          !conv.has_round()
        }
        std::collections::hash_map::Entry::Vacant(vacant) => {
          let mut conv = Conv::new(chat_id, room, held);

          conv.instructions.push(text);
          conv.instruction_ids.extend(id);
          conv.instruction_roads.extend(via);
          conv.instruction_events.extend(events);

          if let Some(back) = back {
            conv.take_back(back);
          }

          self.set_deadline(&mut conv, chat_id, window);
          vacant.insert(conv);
          true
        }
      }
    };

    self.ring();

    if pumps {
      self.spawn_pump(chat_id);
    }
  }

  /// The lane's own opening of a room's next round (docs/messages.md, 「Read marker」): words a counted failure
  /// gave back with no row of the agent waiting in the room would else stand unread until a new word or a
  /// restart. The wait stands once for a room; the words' own failure count still caps the tries.
  pub(super) fn schedule_reopen(&self, chat_id: i64) {
    if !self.state().reopening.insert(chat_id) {
      return;
    }

    let this = self.clone();
    let every = self.0.receiver.reopen_wait();

    tokio::spawn(async move {
      tokio::time::sleep(every).await;

      this.state().reopening.remove(&chat_id);
      Box::pin(this.reopen(chat_id)).await;
    });
  }

  /// The room's next round, opened by the lane itself on the words its last counted failure gave back, where
  /// they still wait, no conversation of the room stands, and no row of the agent waits to open it.
  async fn reopen(&self, chat_id: i64) {
    if self.is_active(chat_id) {
      return;
    }

    match crate::chat::instructions::waiting(self.0.receiver.db(), self.agent(), chat_id).await {
      Ok(true) => return,
      Ok(false) => {}
      Err(why) => {
        eprintln!(
          "chat {chat_id}: whether {agent} had a row waiting in the room could not be read: {}",
          why.detail,
          agent = self.agent()
        );

        if self.state().given_back.contains_key(&chat_id) {
          self.schedule_reopen(chat_id);
        }

        return;
      }
    }

    let held = self.held_session(chat_id).await;
    let window = self.window_ms().await;
    let pumps = {
      let mut state = self.state();

      if state.active.contains_key(&chat_id) {
        return;
      }

      let Some(back) = state.given_back.remove(&chat_id) else { return };
      let mut conv = Conv::new(chat_id, back.room, held);

      conv.take_back(back);
      self.set_deadline(&mut conv, chat_id, window);
      state.active.insert(chat_id, conv);
      true
    };

    if pumps {
      println!(
        "chat {chat_id}: the lane opens the room's next round on the words its failed rounds gave back"
      );
      self.spawn_pump(chat_id);
    }
  }

  // A round of a talk's lane that failed: the lane tries once more on a session opened afresh, and the working lane
  // takes the talk and its words after that.
  async fn talk_failed(&self, chat_id: i64, record: &Record, why: &str) {
    eprintln!("chat {chat_id}: the talk's round failed: {why}");

    let room = self.state().active.get(&chat_id).map(|conv| conv.room);
    let drained = self.drain(chat_id).await;
    let room = room.or_else(|| drained.first().map(|(_, room)| *room));
    let mut words: Vec<(Inbound, Room)> = match room {
      Some(room) => record.took.iter().cloned().map(|word| (word, room)).collect(),
      None => Vec::new(),
    };

    words.extend(drained);
    self.shown_typing(chat_id, false).await;

    let receiver = self.receiver();

    if receiver.talk_lanes().failed(chat_id) == Some(true) {
      if let Err(why) = receiver.units().agency.end(self.lane()).await {
        eprintln!("chat {chat_id}: the failed talk's session was not ended: {why}");
      }

      if words.is_empty() {
        self
          .instruct(chat_id, CHAT_ROUND.live_lane.opening.clone(), None, None, Vec::new())
          .await;
      }

      for (word, room) in words {
        self.enqueue(word, room, false).await;
      }
    } else if let Some(runner) = receiver.runner() {
      runner.hand_to(self.agent(), chat_id, words).await;
    }
  }

  // What a round of a talk's lane answered, gathered for the working session where the two exchange words.
  async fn report_talk(&self, chat_id: i64) {
    let receiver = self.receiver();
    let Some((agent, setup)) = receiver.talk_lanes().standing_in(chat_id) else { return };

    if !setup.exchange || agent != self.agent() {
      return;
    }

    if let Err(why) = talk_report::report(&receiver, chat_id, &agent, Sending::Gather).await {
      eprintln!("chat {chat_id}: what the talk said was not gathered for {agent}: {}", why.detail);
    }
  }

  pub(super) fn spawn_pump(&self, chat_id: i64) {
    let this = self.clone();
    let mut state = self.state();
    let pumping = tokio::spawn(async move { Box::pin(this.pump(chat_id)).await });
    let pumps = state.pumps.entry(chat_id).or_default();

    pumps.retain(|pump| !pump.is_finished());
    pumps.push(pumping.abort_handle());
  }

  // Whatever arrived while a reply was in flight runs as soon as that reply is done.
  pub(super) fn pump_pending(&self, chat_id: i64) {
    let pending = self
      .state()
      .active
      .get(&chat_id)
      .map(|conv| (!conv.instructions.is_empty() || !conv.buffer.is_empty()) && !conv.has_round());

    if pending == Some(true) {
      self.spawn_pump(chat_id);
    }
  }

  async fn pump(&self, chat_id: i64) {
    // Words that arrive while the agent's session is replaced wait for the fresh session; the room is told so once
    // (docs/unified-bmo.md, 「Replacing the session」).
    if self.0.receiver.replacing_untold(self.lane(), chat_id) {
      self.say_tidying(chat_id).await;
    }

    {
      let mut state = self.state();
      let Some(conv) = state.active.get_mut(&chat_id) else { return };

      if conv.has_round() {
        return;
      }

      conv.in_flight = true;
      // The round has said nothing yet, and stands by no name yet.
      conv.said = false;
      conv.last_line = None;
      conv.working = None;
    }

    // Every round is shown as its agent's, from whatever it comes to: the default answerer as the room's own voice,
    // any other agent under the number its words are filed under.
    if let Err(why) = self.speaker_in(chat_id).await {
      eprintln!("chat {chat_id}: {why}; the room's round does not begin");

      if let Some(conv) = self.state().active.get_mut(&chat_id) {
        conv.in_flight = false;
      }

      return;
    }

    if self.silenced(chat_id).await {
      let (message, held) = {
        let mut state = self.state();
        let Some(conv) = state.active.get_mut(&chat_id) else {
          return;
        };

        conv.in_flight = false;
        (conv.held.last_consumed_id, conv.buffer.clone())
      };

      // The words it held go with it unanswered, said once (docs/wake.md, 「Who reaches the session」), and stay
      // unread for the backlog that serves them as the rest lifts.
      rest::note_held(&self.0.receiver, self.agent(), chat_id, &held).await;

      let held: Vec<i64> = held.iter().map(|message| message.message_id).collect();

      unanswered(chat_id, &held, &format!("{}'s road is closed by the rest", self.agent()));
      self.close(chat_id).await;
      self.publish(waited(chat_id, message, None));
      return;
    }

    // A quiet round asked without the lock may stand in the room by now, which this round is not to run over.
    let round_lock = self
      .round_clear_of("a room's round", |state| {
        state.folding.contains(&chat_id)
          || state.active.get(&chat_id).is_some_and(|conv| conv.quiet.is_some())
      })
      .await;
    let (messages, instructions, read, empty) = {
      let mut state = self.state();
      let Some(conv) = state.active.get_mut(&chat_id) else {
        drop(round_lock);
        return;
      };
      let read: Vec<i64> = conv.buffer.iter().map(|message| message.message_id).collect();

      if conv.buffer.is_empty() && conv.instructions.is_empty() {
        let close = !conv.answered && conv.buffer.is_empty() && conv.instructions.is_empty();

        conv.in_flight = false;
        conv.working = None;
        (0, 0, vec![], Some(close))
      } else {
        (conv.buffer.len(), conv.instructions.len(), read, None)
      }
    };

    // A conversation whose words went into another room's working round has nothing of its own to open a round on.
    if let Some(close) = empty {
      if close {
        self.close(chat_id).await;
      }

      drop(round_lock);
      return;
    }

    let handovers = self.0.receiver.handovers(self.lane());
    let under_way = self.round_under_way();
    let reading = read.last().copied();
    let mut picture = json!({
      "chatId": chat_id,
      "messageId": reading,
      "messageIds": read,
      "messages": messages,
      "instructions": instructions,
      "since": now_ms() / 1000,
    });

    if let Some(speaker) = self.state().speakers.get(&chat_id).cloned() {
      picture["speaker"] = speaker;
    }

    let pictured = self.0.receiver.news().begin_round(&picture);

    self.state().pictured.insert(chat_id, pictured);

    self.publish(json!({
      "type": "run-started",
      "chatId": chat_id,
      "messageId": reading,
      "detail": if instructions > 0 {
        format!("{messages} message(s), {instructions} instruction(s)")
      } else {
        format!("{messages} message(s)")
      },
    }));

    let round = rounds::new_name(chat_id);
    let mut record = Record::default();
    // A round's future holds the whole of its asking: it stands on the heap, not on a worker's stack.
    let ended = rounds::within(round.clone(), Box::pin(self.round(chat_id, &round, &mut record))).await;
    let ended = self.cut_or(ended).await;
    // A round that failed for anything but a stop asked of it gives back every row and word it took, the failure
    // counted only where the agency answered it; one where the agency was unreachable holds the agent's rows until
    // it answers again (docs/bmo-window.md, 「Quiet instruction」).
    let stopped = matches!(&ended, Err(Failure::Stopped));
    let failed = ended.is_err() && !stopped;
    let counted = matches!(&ended, Err(failure) if failure.counted());
    // What a round that failed says of itself: the journal says it with the rows the round gives back, and the
    // round log keeps it on the round whose run failed. A round that ended has nothing to say.
    let why = ended.as_ref().err().map(Failure::said).unwrap_or_default();

    if failed && self.live_room() == Some(chat_id) {
      self.talk_failed(chat_id, &record, &why).await;
    } else if let Err(failure) = ended {
      if failed {
        self.leave_unread(chat_id, &record, counted);
      }

      if failed
        && !counted
        && let Some(pass) = self.0.receiver.pass()
      {
        pass.hold(self.agent());
      }

      // The words a round the rest cut leaves unread stand unanswered in the room, unless the round spoke there.
      if matches!(
        &failure,
        Failure::Cut {
          by: CutBy::Rest,
          ..
        }
      ) {
        let left = {
          let state = self.state();
          let spoke = state.active.get(&chat_id).is_some_and(|conv| conv.said);

          state.given_back.get(&chat_id).filter(|_| !spoke).map(|back| back.words.clone())
        };

        rest::note_unanswered(&self.0.receiver, self.agent(), chat_id, &left.unwrap_or_default()).await;
      }

      self.fail_round(chat_id, failure).await;
    } else {
      if let Some(conv) = self.state().active.get_mut(&chat_id) {
        // A round that ended has dealt with the words a failed one gave back.
        conv.given_back = 0;
      }

      if !stopped && self.live_room() == Some(chat_id) {
        self.report_talk(chat_id).await;
      } else if !stopped && self.live_room().is_none() {
        self.renew_notes(chat_id, !record.settling.is_empty());
      }
    }

    let settling = record.settling.clone();

    // The rows the round took end with it: settled where a round carried them and the round ended with its message
    // or its skip, let go where a stop was asked of it, and back to pending otherwise. A write that failed leaves
    // them handed, for the reconcile or the next start to give back. Its round's mark goes with it.
    let db = self.0.receiver.db();
    let ending = if stopped {
      crate::chat::instructions::let_go(
        db,
        &settling,
        crate::chat::instructions::why::STOPPED,
        Some(&round),
      )
      .await
      .map(|()| vec![])
    } else if failed {
      crate::chat::instructions::give_back(db, &round, &settling, counted, &why).await
    } else {
      crate::chat::instructions::settle(db, &round, &settling).await
    };

    match ending {
      Ok(given) if !given.is_empty() => {
        if let Some(pass) = self.0.receiver.pass() {
          pass.kick();
        }
      }
      Ok(_) => {}
      Err(why) => eprintln!("chat {chat_id}: the rows of round {round} were not settled: {}", why.detail),
    }

    self.state().pictured.remove(&chat_id);
    self.0.receiver.news().end_round(pictured);
    self.shown_typing(chat_id, false).await;

    // A session the round replaced ahead of its send leaves the words failed rounds gave back in other rooms to
    // the fresh session.
    if self.0.receiver.handovers(self.lane()) != handovers {
      self.hand_given_back(Some(chat_id)).await;
    }

    // A replacement the round found owed is made now that it has ended, where no words wait (docs/unified-bmo.md,
    // 「Replacing the session」).
    self.settle_owed_behind_round(Some(chat_id)).await;

    // Words a counted failure gave back with no row of the agent waiting in the room would stand unread until a
    // new word or a restart: the lane takes the room's next round upon itself once the reopen wait has passed
    // (docs/messages.md, 「Read marker」).
    if counted && self.state().given_back.contains_key(&chat_id) {
      match crate::chat::instructions::waiting(self.0.receiver.db(), self.agent(), chat_id).await {
        Ok(false) => self.schedule_reopen(chat_id),
        Ok(true) => {}
        Err(why) => {
          eprintln!(
            "chat {chat_id}: whether {} had a row waiting in the room could not be read: {}",
            self.agent(),
            why.detail
          );
          self.schedule_reopen(chat_id);
        }
      }
    }

    drop(under_way);
    drop(round_lock);
  }
}
