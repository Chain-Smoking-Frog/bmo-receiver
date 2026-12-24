//! What follows a round's send on its conversation's behalf.

use super::*;

impl Aside for Follower {
  fn offer(&self) -> BoxFuture<'_, Option<Offer>> {
    Box::pin(Follower::offer(self))
  }

  fn files<'a>(&'a self, words: &'a str) -> BoxFuture<'a, Vec<String>> {
    Box::pin(async move {
      let receiver = self.conversations.receiver();
      let rooms = {
        let offered = self.offered();

        offered
          .as_ref()
          .map(|offered| offered.rooms.clone())
          .unwrap_or_else(|| vec![self.chat_id])
      };
      let mut files: Vec<String> = vec![];

      for room in rooms {
        match crate::receiver::files::named_in(receiver.db(), room, words).await {
          Ok(named) => {
            for path in named {
              if !files.contains(&path) {
                files.push(path);
              }
            }
          }
          Err(why) => {
            eprintln!("chat {room}: the files pushed words name were not read: {}", why.detail);
          }
        }
      }

      files
    })
  }

  fn settle(&self, outcome: AsideOutcome) -> BoxFuture<'_, ()> {
    Box::pin(Follower::settle(self, outcome))
  }
}

// The slots followers' pictures stand in, one a follower.
static FOLLOWERS: AtomicU64 = AtomicU64::new(1);

// A paragraph offered to the working round, with the rooms its words and instructions came from, which the files it
// names are looked up in.
pub(super) struct Offered {
  paragraph: Paragraph,
  rooms: Vec<i64>,
}

// What follows a round's send on its conversation's behalf: the round's picture published to the room's screens
// only where it changed, standing for a screen that connects later until the round ends, and what the rooms of the
// lane say meanwhile put into the round as they arrive.
pub struct Follower {
  conversations: Conversations,
  chat_id: i64,
  // The slot the round's picture stands in.
  pub(super) slot: u64,
  told: Mutex<Told>,
  offered: Mutex<Option<Offered>>,
  // The session and run carrying the round, once the agency named the run.
  run: Mutex<Option<(String, String)>>,
}

impl Follower {
  pub fn new(conversations: &Conversations, chat_id: i64) -> Self {
    Self {
      conversations: conversations.clone(),
      chat_id,
      slot: FOLLOWERS.fetch_add(1, Ordering::Relaxed),
      told: Mutex::new(Told::default()),
      offered: Mutex::new(None),
      run: Mutex::new(None),
    }
  }

  pub(super) fn offered(&self) -> MutexGuard<'_, Option<Offered>> {
    self.offered.lock().unwrap_or_else(PoisonError::into_inner)
  }

  /// Waits until words or a quiet instruction come into the lane.
  pub async fn arrived(&self) {
    self.conversations.0.arrived.notified().await;
  }

  // What came for the lane's rooms while the round works, taken where the round still takes it (docs/bmo-window.md,
  // 「The openings」, `push`): the rooms' words, as a question boundary takes them, and the working room's quiet
  // instructions delivered meanwhile where the round takes those too.
  pub async fn offer(&self) -> Option<Offer> {
    let chat_id = self.chat_id;
    let conversations = &self.conversations;
    {
      let mut state = conversations.state();
      let carried = state.active.get_mut(&chat_id)?.carried.as_mut()?;

      if !carried.open || carried.pushing {
        return None;
      }

      carried.pushing = true;
    }
    // What the push takes stands with the round until the agency answers, where a cut-off reaches it; the paragraph
    // is built from a copy. The words leave their rooms under the same lock, so a send judged meanwhile finds them.
    let (messages, instructions, ids, urgent) = {
      let mut state = conversations.state();
      let messages = state.meanwhile(chat_id);
      let (instructions, ids, urgent) = state.take_push(chat_id, messages.clone())?;

      (messages, instructions, ids, urgent)
    };

    // Whose the words the round was given are, whether one came in relayed from another room and whether one stands
    // under no sender at all are written into its record here, before a paragraph built from them can reach it: a
    // round holding another person's words answers as nobody's own. A push that never goes in leaves the record
    // closed for that round (docs/api.md, 「Supervisors」).
    let mut lines = conversations.lines_of_any(&messages).await;
    let brought = crate::chat::instructions::brought(conversations.0.receiver.db(), chat_id, &ids).await;

    lines.peoples.extend(brought.peoples);
    lines.unattributed |= brought.unattributed;
    conversations.join_answering(chat_id, &lines, brought.brought_in);

    let mut rooms = vec![chat_id];

    for message in &messages {
      if !rooms.contains(&message.chat_id) {
        rooms.push(message.chat_id);
      }
    }

    let built = crate::chat::mid_round::paragraph(&Push {
      receiver: &conversations.0.receiver,
      agent: conversations.agent(),
      messages: &messages,
      instructions: &instructions,
      instruction_ids: &ids,
    })
    .await;
    let now = urgent || crate::chat::live::holds_live(conversations.0.receiver.db(), &messages).await;
    let mut state = conversations.state();
    // A cut-off heard while the paragraph was built let go what it carries, so it does not go out.
    let goes = state
      .active
      .get(&chat_id)
      .and_then(|conv| conv.carried.as_ref())
      .is_some_and(|carried| carried.open && carried.taken.is_some());

    match built {
      Ok(paragraph) if goes => {
        let words = paragraph.text.clone();
        let answers = messages.iter().map(|message| message.message_id).collect();

        // Told before the words go out, so no screen reads this room's picture once they are in it.
        if brought.brought_in || rooms.len() > 1 {
          let receiver = &conversations.0.receiver;

          receiver.loops().mixed(receiver.news(), conversations.lane(), chat_id);
        }

        *self.offered() = Some(Offered { paragraph, rooms });

        Some(Offer {
          words,
          answers,
          now,
        })
      }
      built => {
        if let Err(why) = built {
          eprintln!("chat {chat_id}: words for the working send could not be put in: {}", why.detail);
        }

        state.give_back_taken(chat_id);

        if let Some(carried) = state.active.get_mut(&chat_id).and_then(|conv| conv.carried.as_mut()) {
          carried.pushing = false;
        }

        conversations.0.pushed.notify_waiters();

        None
      }
    }
  }

  /// Whether the round's own send holds an answer relayed out of another room in its prompt.
  pub async fn opens_on_relay(&self) -> bool {
    let own = {
      let state = self.conversations.state();

      state
        .active
        .get(&self.chat_id)
        .and_then(|conv| conv.carried.as_ref())
        .map(|carried| carried.own.clone())
        .unwrap_or_default()
    };

    crate::chat::instructions::brought(self.conversations.0.receiver.db(), self.chat_id, &own)
      .await
      .brought_in
  }

  /// The session and run carrying the round, where one is named.
  pub fn run(&self) -> Option<(String, String)> {
    self.run.lock().unwrap_or_else(PoisonError::into_inner).clone()
  }

  /// The named run let go: the round's send goes again, and its run is yet to be named.
  pub fn unnamed(&self) {
    *self.run.lock().unwrap_or_else(PoisonError::into_inner) = None;
  }

  /// The session carrying the round now, as the agency named its run: the rows its prompt holds written as
  /// carried by it where no send carried them before, and every row pushed into it from now on.
  pub async fn carried_by(&self, session: &str, run: &str) {
    *self.run.lock().unwrap_or_else(PoisonError::into_inner) = Some((session.to_owned(), run.to_owned()));

    let own = {
      let mut state = self.conversations.state();
      let Some(conv) = state.active.get_mut(&self.chat_id) else { return };
      let Some(carried) = conv.carried.as_mut() else { return };

      carried.session = Some(session.to_owned());

      let own = carried.own.clone();

      // The pump's own send is with the session now: what its round took waits no longer.
      if conv.quiet.is_none() {
        conv.took = Took::default();
      }

      own
    };

    if let Err(why) =
      crate::chat::instructions::carried_by(self.conversations.0.receiver.db(), &own, session).await
    {
      eprintln!(
        "chat {}: the rows the working send carries were not written down: {}",
        self.chat_id, why.detail
      );
    }
  }

  /// The room's messages this round's own send handed its session are marked read in the record, where the program
  /// has been seen to take them (docs/messages.md, 「Read counts」): taken out of the round here, so no later look
  /// marks them again.
  pub async fn mark_handed(&self) {
    let marks = {
      let mut state = self.conversations.state();

      match state.active.get_mut(&self.chat_id).and_then(|conv| conv.carried.as_mut()) {
        Some(carried) => std::mem::take(&mut carried.marks),
        None => return,
      }
    };

    if marks.is_empty() {
      return;
    }

    let delivered: Vec<(i64, i64)> =
      marks.into_iter().map(|message_id| (self.chat_id, message_id)).collect();

    crate::chat::read_mark::mark(&self.conversations.receiver(), &delivered).await;
  }

  // What the send took joins the send: its messages shown to the send, waiting for the marks that settle them,
  // its instructions among the rows the send settles, carried by the send that took them. What it did not take,
  // refused or met by a wait on a person, goes back to the front of what waits. What a cut-off let go while the
  // push was out neither joins the send nor goes back.
  pub async fn settle(&self, outcome: AsideOutcome) {
    let chat_id = self.chat_id;
    let Some(offered) = self.offered().take() else { return };
    let Offered { paragraph, .. } = offered;
    let conversations = &self.conversations;
    let took = {
      let mut state = conversations.state();
      let (took, back) = {
        let Some(conv) = state.active.get_mut(&chat_id) else { return };
        let Some(carried) = conv.carried.as_mut() else { return };

        carried.pushing = false;

        let Some(taken) = carried.taken.take() else { return };

        if outcome == AsideOutcome::Delivered {
          let Taken {
            messages,
            instructions,
            ids,
            roads,
            ..
          } = taken;
          let took = (
            messages.len(),
            instructions.len(),
            messages.clone(),
            ids.clone(),
            carried.session.clone(),
          );

          carried.quiet = false;
          carried.unread.entered(&messages, now_ms());
          carried.shown.extend(messages);
          carried.roads.extend(roads);
          carried.settling.extend(ids);
          carried.pushed.push(paragraph.text);

          if !paragraph.instructions.is_empty() {
            carried.pushed_instructions.push(paragraph.instructions);
          }

          (Some(took), None)
        } else {
          carried.unread.unwaited(&taken.messages);
          (None, Some(taken))
        }
      };

      if let Some(taken) = back {
        state.give_back(chat_id, taken.messages, taken.instructions, taken.ids, taken.roads, taken.events);
      }

      took
    };

    conversations.0.pushed.notify_waiters();

    let Some((messages, pushed, took, ids, session)) = took else { return };

    if let Some(session) = session
      && let Err(why) =
        crate::chat::instructions::carried_by(conversations.0.receiver.db(), &ids, &session).await
    {
      eprintln!(
        "chat {chat_id}: the rows pushed into the working send were not written down: {}",
        why.detail
      );
    }

    conversations.took_meanwhile(chat_id, &took);

    // The agency answered that the send took these words: each message the round accepted stands read in its own
    // room, where that room holds one person and one supervisor (docs/messages.md, 「Read counts」).
    let marks: Vec<(i64, i64)> = took.iter().map(|message| (message.chat_id, message.message_id)).collect();

    crate::chat::read_mark::mark(&conversations.receiver(), &marks).await;

    println!(
      "chat {chat_id}: {messages} message(s) and {pushed} instruction(s) went into the working send"
    );
  }

  // The working round is over: it takes no more, words offered and never answered for go back, and what the
  // pushes grew the round by is the round's to decide on.
  pub fn finish(&self) -> Option<Carried> {
    self.offered().take();
    self.conversations.0.receiver.news().clear_standing(self.slot);

    let mut state = self.conversations.state();

    state.give_back_taken(self.chat_id);

    let carried = state.active.get_mut(&self.chat_id)?.carried.take();

    self.conversations.0.pushed.notify_waiters();
    carried
  }

  // The round's picture, published to the room's screens where it changed (docs/receiver.md, 「The event stream」).
  pub fn progressed(&self, progress: &RunProgress) {
    let told = self.told.lock().unwrap_or_else(PoisonError::into_inner).tell(
      progress,
      now_ms(),
      CHAT_ROUND.progress.gap_ms as i64,
    );
    let Some(picture) = told else { return };

    let message = self
      .conversations
      .state()
      .active
      .get(&self.chat_id)
      .and_then(|conv| conv.held.last_consumed_id);

    self.conversations.publish_standing(
      self.slot,
      json!({ "type": "run-progress", "chatId": self.chat_id, "messageId": message, "progress": picture }),
    );
  }
}

// A round left on a way that never finished it lets its picture go all the same.
impl Drop for Follower {
  fn drop(&mut self) {
    self.conversations.0.receiver.news().clear_standing(self.slot);
  }
}

/// The one journal line a conversation says for the room's words it lets go unanswered, naming them, where it held
/// any (docs/wake.md, 「Who reaches the session」).
pub fn unanswered(chat_id: i64, messages: &[i64], why: &str) {
  if messages.is_empty() {
    return;
  }

  let named = messages.iter().map(i64::to_string).collect::<Vec<_>>().join(", ");

  println!("chat {chat_id}: message(s) {named} go unanswered: {why}");
}

/// The one journal line a conversation says when the room's words start waiting for its next round, naming them
/// and why they wait (docs/messages.md, 「Read marker」).
pub(super) fn left_waiting(chat_id: i64, messages: &[i64], why: &str) {
  if messages.is_empty() {
    return;
  }

  let named = messages.iter().map(i64::to_string).collect::<Vec<_>>().join(", ");

  println!("chat {chat_id}: message(s) {named} wait for the room's next round: {why}");
}

/// Every event of a room goes out as the agent's own: under the speaker its rounds there are shown as, unless the
/// event already names its own.
pub fn told_as(mut event: Value, speaker: Option<Value>) -> Value {
  if event.get("speaker").is_none()
    && let Some(speaker) = speaker
  {
    event["speaker"] = speaker;
  }

  event
}
