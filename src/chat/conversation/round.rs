//! One round of a room: carried, settled, and failed where it fails.

use super::*;

impl Conversations {
  // The words of a round that failed for anything but a stop left unread (docs/messages.md, 「Read marker」): the
  // read mark back where it stood before the round, and the words it took, with those that came in while it
  // worked, kept for the room's next conversation. A failure the agency answered is counted on them, and words
  // whose count reaches the policy's `failure_limit` go with the round as read; one where the agency was
  // unreachable counts nothing.
  pub(super) fn leave_unread(&self, chat_id: i64, record: &Record, counted: bool) {
    let mut state = self.state();
    let Some(conv) = state.active.get_mut(&chat_id) else { return };
    let times = conv.given_back + i64::from(counted);

    // What the round took is kept or let go here, and waits nowhere else.
    conv.took = Took::default();

    if times >= CHAT_ROUND.instructions.failure_limit {
      let held: Vec<i64> = record.took.iter().map(|message| message.message_id).collect();

      unanswered(chat_id, &held, &format!("its round failed {times} times, so they go with it as read"));

      // Words that came in while the doomed round worked never stood in a round of their own: they wait for the
      // room's next one, at a count below the limit so the next failure does not let them go unread with it.
      let mut kept: HashSet<i64> = held.into_iter().collect();
      let waiting: Vec<Inbound> =
        conv.buffer.drain(..).filter(|message| kept.insert(message.message_id)).collect();

      if !waiting.is_empty() {
        let room = conv.room;
        let named: Vec<i64> = waiting.iter().map(|message| message.message_id).collect();

        state.given_back.insert(
          chat_id,
          GivenBack {
            words: waiting,
            room,
            times: CHAT_ROUND.instructions.failure_limit - 1,
          },
        );
        left_waiting(chat_id, &named, "the round that held them failed to its limit");
      }

      return;
    }

    let mut kept = HashSet::new();
    let words: Vec<Inbound> = record
      .took
      .iter()
      .cloned()
      .chain(conv.buffer.drain(..))
      .filter(|message| kept.insert(message.message_id))
      .collect();

    if words.is_empty() {
      return;
    }

    conv.held.last_consumed_id = record.read_before;

    let room = conv.room;
    let named: Vec<i64> = words.iter().map(|message| message.message_id).collect();

    state.given_back.insert(chat_id, GivenBack { words, room, times });
    left_waiting(chat_id, &named, "its round failed");
  }

  // A round's failure read as a cut where the agency's going away or the rest explains it (docs/bmo-window.md,
  // 「Quiet instruction」): the agency answering nothing, holding no record or no end of the round, or cutting it
  // with no end it kept is a cut by the agency, and a failure the agency answered while the rest closes the agent's
  // road is a cut by the rest. Neither counts, and the round is continued rather than ordered.
  pub(super) async fn cut_or(&self, ended: Result<(), Failure>) -> Result<(), Failure> {
    match ended {
      Err(Failure::Transport(why)) => Err(Failure::Cut {
        by: CutBy::Agency,
        why,
      }),
      Err(failure) if failure.counted() && self.road_rests().await => Err(Failure::Cut {
        by: CutBy::Rest,
        why: failure.reason(),
      }),
      other => other,
    }
  }

  // A round that failed, wherever in it the failure came from: it ends the conversation the way a failed run
  // does, a stop with nothing of the failure road, a cut with its continuation, any other with its order.
  pub(super) async fn fail_round(&self, chat_id: i64, failure: Failure) {
    self.shown_typing(chat_id, false).await;

    let message = {
      let mut state = self.state();
      let conv = state.active.get_mut(&chat_id);

      match conv {
        Some(conv) => {
          conv.in_flight = false;
          conv.took = Took::default();
          conv.held.last_consumed_id
        }
        None => None,
      }
    };

    self.close(chat_id).await;

    let stopped = matches!(failure, Failure::Stopped);
    let said = failure.reason();
    let mut ended = json!({
      "type": if stopped { "run-stopped" } else { "run-failed" },
      "chatId": chat_id,
      "messageId": message,
      "detail": said,
    });

    // A cut round ends as cut, naming what cut it, never as broken or as finished.
    if let Failure::Cut { by, .. } = &failure {
      ended["type"] = json!("run-cut");
      ended["cut"] = json!(by.word());
    }

    self.publish(ended);

    self.0.health.failed(&self.0.receiver, self.agent(), chat_id, &failure).await;
  }

  // The road this round's answer goes back on, as the roads its words came in on and its instructions were asked
  // on choose it.
  async fn road_of(&self, chat_id: i64, batch: &[Inbound], roads: &[String]) -> Result<String, Failure> {
    let came: Vec<&str> = batch.iter().map(|message| message.via.as_str()).collect();
    let asked: Vec<&str> = roads.iter().map(String::as_str).collect();

    Ok(
      self
        .0
        .receiver
        .roads()
        .round_road(chat_id, &came, &asked)
        .await
        .map_err(Failure::Failed)?
        .map(|road| road.key().to_owned())
        .unwrap_or_default(),
    )
  }

  // The read position moves to the newest message the round carries.
  async fn consume(&self, chat_id: i64, batch: &[Inbound]) {
    if batch.is_empty() {
      return;
    }

    let db = self.0.receiver.db();
    let mut consumed = self.state().active.get(&chat_id).and_then(|conv| conv.held.last_consumed_id);

    for message in batch {
      let earlier = match consumed {
        None => false,
        Some(consumed) => stands_at_or_before(db, chat_id, message.message_id, consumed).await,
      };

      if !earlier {
        consumed = Some(message.message_id);
      }
    }

    if let Some(conv) = self.state().active.get_mut(&chat_id) {
      conv.held.last_consumed_id = consumed;
    }
  }

  // Whether every instruction this round carries is an agent-only notice: a record the agent reads and no room
  // hears. A round of such rows alone sends no message (docs/bmo-window.md, 「Quiet instruction」).
  async fn agent_only_round(receiver: &Receiver, ids: &[i64]) -> bool {
    if ids.is_empty() {
      return false;
    }

    for id in ids {
      let row = match one(
        receiver.db(),
        r#"SELECT "agent_only" FROM "instructions" WHERE "id" = $1"#,
        vec![(*id).into()],
      )
      .await
      {
        Ok(Some(row)) => row,
        _ => return false,
      };

      if !row.try_get::<bool>("", "agent_only").unwrap_or(false) {
        return false;
      }
    }

    true
  }

  // One round, from what is waiting to whatever it ends in.
  pub(super) async fn round(&self, chat_id: i64, round: &str, record: &mut Record) -> Result<(), Failure> {
    let receiver = self.receiver();

    // The round begins here: every judgement the gate writes of it comes after.
    let began = now_ms();

    // The rows waiting to ride this room's next round go in now, before the round takes what it carries.
    let talking = self.live_room().is_some();

    // A row riding the room's next round is the working lane's, never a talk's.
    if !talking {
      self.0.hooks.riders(self.agent(), chat_id).await;
    }

    let taken = {
      let mut state = self.state();
      let Some(conv) = state.active.get_mut(&chat_id) else {
        return Ok(());
      };
      let batch = std::mem::take(&mut conv.buffer);

      let roads = std::mem::take(&mut conv.instruction_roads);

      let asks = !batch.is_empty() && conv.asked_at.is_none();
      let instructions = std::mem::take(&mut conv.instructions);
      let ids = std::mem::take(&mut conv.instruction_ids);

      conv.instruction_events.clear();
      conv.urgent = false;
      record.settling.extend(ids.iter().copied());
      record.took = batch.clone();
      conv.took = Took {
        words: batch.clone(),
        rows: ids.clone(),
      };
      record.read_before = conv.held.last_consumed_id;

      (batch, roads, instructions, ids, conv.first_call, conv.held.clone(), asks)
    };
    let (mut batch, roads, mut instructions, ids, first_call, mut held, asks) = taken;

    // How long the answer took is counted from the end of what was asked, which only the record says.
    if asks {
      let asked = crate::chat::live::asked_at(receiver.db(), &batch).await;

      if let Some(conv) = self.state().active.get_mut(&chat_id) {
        conv.asked_at = conv.asked_at.or(asked);
      }
    }
    let lines = self.lines_of(chat_id, &batch).await;

    // The round this supervisor carries now, written down for whoever asks whose account its verbs act as
    // (docs/api.md, 「Supervisors」). A word brought in from another room, a line kept under another agent's name
    // and a word the record gives no sender to are each said here once for the whole round, whether they came with
    // the round or into its working send.
    let mut answering = Answering::of(chat_id).holding(lines.peoples.iter().copied());

    let brought = crate::chat::instructions::brought(receiver.db(), chat_id, &ids).await;

    answering = answering.holding(brought.peoples);

    if lines.brought_in || brought.brought_in {
      answering = answering.brought_in();
    }

    if lines.unattributed || brought.unattributed {
      answering = answering.unattributed();
    }

    let _answering = self.begin_answering(answering, lines.messages);
    let mut via = self.road_of(chat_id, &batch, &roads).await?;

    // The note of this room as it stands is kept on the messages the round judges, for the console's record. No
    // round writes a note or waits on one: notes are written by sends of their own (docs/instruction.md, 「The
    // situation note」).
    if !batch.is_empty() && !talking && receiver.situation_updates() {
      self.note_judged(chat_id, &batch).await;
    }

    let pending: HashSet<i64> = self.pending(chat_id).into_iter().collect();
    let composed = prompt::compose(
      &receiver,
      &Round {
        agent: self.agent(),
        lane: self.lane(),
        chat_id,
        batch: &batch,
        instructions: &instructions,
        instruction_ids: &ids,
        first_call,
        session: held.session.as_deref(),
        pending: &pending,
      },
    )
    .await
    .map_err(|why| Failure::Failed(why.detail))?;
    let prompt = composed.prompt.clone();

    if let Some(conv) = self.state().active.get_mut(&chat_id) {
      conv.first_call = false;
    }

    self.consume(chat_id, &batch).await;
    held.last_consumed_id = self.state().active.get(&chat_id).and_then(|conv| conv.held.last_consumed_id);

    let follower = Follower::new(self, chat_id);
    let quiet = batch.is_empty() && Self::agent_only_round(&receiver, &record.settling).await;

    // The round's own send hands the session its batch and the messages carried in as past conversation: each is
    // owed a read mark once the program is confirmed to have taken them (docs/messages.md, 「Read counts」).
    let mut marks: Vec<i64> = batch.iter().map(|message| message.message_id).collect();

    marks.extend(composed.archived.iter().copied());

    self.carry_round(
      chat_id,
      Carried::open(true, roads.clone()).holding(ids.clone()).marks(marks).quiet(quiet),
    );

    let agents = rows::agent_message_ids(receiver.db(), chat_id, &batch).await.unwrap_or_default();
    let notice = !instructions.is_empty()
      && !crate::chat::briefing::somebody_spoke(&batch, &agents)
      && self.own_account_room().await == Some(chat_id);

    // The round stands for its own sends to read: its name, the moment it began, the road it answers on, and
    // whether it is a notice round.
    if let Some(conv) = self.state().active.get_mut(&chat_id) {
      conv.working = Some(Working {
        round: round.to_owned(),
        began,
        via: via.clone(),
        notice,
      });
    }

    let started = now_ms();
    let asking = Asking {
      chat_id,
      session: held.session.clone().unwrap_or_default(),
      prompt: prompt.clone(),
      via: match via.as_str() {
        "" => None,
        road => Some(road.to_owned()),
      },
      answers: batch.iter().map(|message| message.message_id).collect(),
      began: started,
      context: composed.context.clone(),
      standing: false,
      once: false,
      handoff: false,
    };

    let mut log = crate::chat::round_log::Log::new(&receiver, round, chat_id, self.agent());

    let asked = self.0.carrying.carry(&asking, &held, &follower).await;
    let carried = follower.finish();
    let mut pushed: Vec<Inbound> = vec![];
    let mut read_elsewhere = false;

    // The instructions the round took while it worked are the round's as much as those it froze, so the road the
    // answer goes back on reads the grown set. The room's messages it took are the round's own, shown to it as they
    // came.
    if let Some(carried) = carried {
      record.settling.extend(carried.settling.iter().copied());

      if carried.roads.len() > roads.len() {
        via = self.road_of(chat_id, &batch, &carried.roads).await?;

        if let Some(conv) = self.state().active.get_mut(&chat_id)
          && let Some(working) = conv.working.as_mut()
        {
          working.via = via.clone();
        }
      }

      instructions.extend(carried.pushed_instructions.iter().cloned());
      pushed = carried.into_shown();
    }

    // A round whose run failed showed nothing: what was pushed into it goes back to wait, and the round log keeps
    // the round's row with why the run failed.
    if let Err(failure) = &asked {
      self.give_back_words(chat_id, std::mem::take(&mut pushed));

      // Until the failure is settled the round's words wait again, so a stall on the way there loses none.
      if !matches!(failure, Failure::Stopped)
        && let Some(conv) = self.state().active.get_mut(&chat_id)
      {
        conv.took = Took {
          words: record.took.clone(),
          rows: record.settling.clone(),
        };
      }

      let why = failure.said();

      log
        .round(
          crate::chat::round_log::Kind::Round,
          crate::chat::round_log::MESSAGE,
          None,
          crate::chat::round_log::Answered::Failed,
          Some(&why),
          now_ms() - started,
        )
        .await;
    }

    let reply = asked?;

    if talking {
      receiver.talk_lanes().told(chat_id);
    }

    // The session answered what the round took, whether or not it was ever seen to take it.
    if let Some(conv) = self.state().active.get_mut(&chat_id) {
      conv.took = Took::default();
    }

    let stripped = crate::form::strip_prompt_scaffolding(&reply.text);
    let ratio = reply.context_ratio();
    let fold_at = reply.fold_ratio;
    let folds_itself = reply.folds_itself;

    self.0.noting.note(&receiver, self.lane(), &held, &reply, now_ms() - started).await;
    held.context_tokens = reply.context_tokens.or(held.context_tokens);
    held.session = reply.session.clone().or(held.session);
    held.replaced = reply.replaced.clone();

    if let Some(told) = composed.told {
      crate::chat::output_language::told(&receiver, told, held.session.as_deref()).await;
    }

    // A session compacted inside the send holds the brief as a summary alone, so the next round tells it again.
    if let Some(briefed) = composed.briefed.filter(|_| !reply.compacted) {
      crate::chat::room_brief::told(&receiver, briefed, held.session.as_deref()).await;
    }

    if let Some(reason) = held.replaced.last() {
      self.state().woken.insert(chat_id, reason.to_string());
    }

    self.keep_session(chat_id, &held);

    // The words pushed into the working round were shown to it, so they are read now and wait no longer.
    if !pushed.is_empty() {
      read_elsewhere = self.settle_pushed(chat_id, pushed, &mut batch, &mut held).await;
    }

    // An agent-only notice alone in a round is a quiet round: the agent reads it, and nothing goes into the room.
    if batch.is_empty()
      && !read_elsewhere
      && !instructions.is_empty()
      && Self::agent_only_round(&receiver, &record.settling).await
    {
      return self.silent_end(chat_id, &batch, &mut held, None).await;
    }

    // A round that says nothing sends nothing.
    if stripped.is_empty() {
      return self.silent_end(chat_id, &batch, &mut held, None).await;
    }

    let reply = Reply {
      text: stripped,
      ..reply.clone()
    };
    // The fold reads the context the process's last round left.
    let ratio = reply.context_ratio().or(ratio);
    let fold_at = reply.fold_ratio.or(fold_at);
    let folds_itself = reply.folds_itself || folds_itself;

    held.context_tokens = reply.context_tokens.or(held.context_tokens);

    let reads = crate::chat::round_log::reads(
      &receiver,
      self.agent(),
      chat_id,
      held.session.as_deref(),
      &reply.before,
      &reply.run.iter().cloned().collect::<Vec<_>>(),
    )
    .await;

    log
      .round(
        crate::chat::round_log::Kind::Round,
        crate::chat::round_log::MESSAGE,
        Some(&reply.text),
        crate::chat::round_log::Answered::Answered,
        None,
        now_ms() - started,
      )
      .await;

    self.keep_session(chat_id, &held);

    // The room is about to be answered, so a replacement is behind it.
    self.state().woken.remove(&chat_id);

    // The round's text never goes out: the round's words reach the room only as its own `say` calls put them there
    // (docs/messages.md, 「What an agent can send back」). The round log keeps the text, and the round ends as a
    // silent one does — its read mark kept and its room answered — its skip written only where the round said
    // nothing at all.
    self.silent_end(chat_id, &batch, &mut held, None).await?;

    log.end(self.agent(), now_ms() - began, &reads, held.session.as_deref()).await;

    // A talk's session is never folded: its next start opens another once it is full, so a full one is started
    // again before its next send.
    match self.live_room() {
      Some(room) if crate::chat::fold::past_fold(held.session.as_deref(), ratio, fold_at) => {
        receiver.talk_lanes().forget_session(room);
      }
      Some(_) => {}
      None => self.maybe_fold(chat_id, held.session.as_deref(), ratio, fold_at, folds_itself).await,
    }

    self.pump_pending(chat_id);

    Ok(())
  }

  // The words a send took while it worked, read where they belong: the working room's own join `batch`, and each
  // other room's are marked read and answered in that room alone. Whether any other room's were among them.
  async fn settle_pushed(
    &self,
    chat_id: i64,
    pushed: Vec<Inbound>,
    batch: &mut Vec<Inbound>,
    held: &mut Held,
  ) -> bool {
    let mut own: Vec<Inbound> = vec![];
    let mut others: Vec<(i64, Vec<Inbound>)> = vec![];
    let mut read_elsewhere = false;

    for message in pushed {
      if message.chat_id == chat_id {
        own.push(message);
      } else if let Some((_, waiting)) = others.iter_mut().find(|(room, _)| *room == message.chat_id) {
        waiting.push(message);
      } else {
        others.push((message.chat_id, vec![message]));
      }
    }

    if !own.is_empty() {
      batch.extend(own);
      self.consume(chat_id, batch).await;
      held.last_consumed_id = self.state().active.get(&chat_id).and_then(|conv| conv.held.last_consumed_id);
    }

    for (room, words) in others {
      read_elsewhere = true;
      self.consume(room, &words).await;
      self.answered_elsewhere(room).await;
    }

    read_elsewhere
  }

  // A room whose words a send of another room's, or of the session's own work, has taken: its read mark written,
  // the room answered, and its queued mark cleared where nothing more waits.
  async fn answered_elsewhere(&self, room: i64) {
    let mark = self.state().active.get(&room).map(|conv| conv.held.clone());

    if let Some(mark) = mark {
      self.persist(&mark).await;
    }

    let waiting = {
      let mut state = self.state();

      if let Some(conv) = state.active.get_mut(&room) {
        conv.answered = true;
        conv.asked_at = None;
      }

      state.queue.contains_key(&room) || state.active.get(&room).is_some_and(|conv| !conv.buffer.is_empty())
    };

    if !waiting {
      self.0.receiver.news().drop_queued(room);
    }
  }

  /// A send of the session's own work in the room `asking` names, carried as a quiet round of it: the words and
  /// quiet instructions that come while it works are pushed into it, the agent's `say` calls are answered, and what
  /// it took is settled in the rooms that own it. Nothing is opened where a round of the room already pushes into a
  /// run. The caller holds the agent's round.
  pub async fn carry_quietly(&self, asking: &Asking, held: &Held) -> Result<Reply, Failure> {
    let chat_id = asking.chat_id;
    let round = rounds::current().unwrap_or_else(|| rounds::new_name(chat_id));
    let standing_held = self.held_session(chat_id).await;
    let stood = {
      let mut state = self.state();
      let pushing = state
        .active
        .get(&chat_id)
        .and_then(|conv| conv.carried.as_ref())
        .is_some_and(|carried| carried.session.is_some());

      (!pushing).then(|| {
        let opened = !state.active.contains_key(&chat_id);
        let conv = state
          .active
          .entry(chat_id)
          .or_insert_with(|| Conv::new(chat_id, Room::default(), standing_held));
        let stood = Stood {
          opened,
          in_flight: conv.in_flight,
          said: conv.said,
          working: conv.working.take(),
          carried: conv.carried.take(),
        };

        if !conv.in_flight {
          conv.said = false;
        }

        conv.quiet = Some(round.clone());
        conv.working = Some(Working {
          round: round.clone(),
          began: asking.began,
          via: String::new(),
          notice: false,
        });
        conv.carried = Some(Carried::open(true, vec![]).quiet(true));

        stood
      })
    };
    let Some(stood) = stood else {
      let follower = Follower::new(self, chat_id);
      let carried = self.0.carrying.carry(asking, held, &follower).await;

      // What is pushed here stays the pushing round's to close: only this send's own picture goes.
      follower.offered().take();
      self.0.receiver.news().clear_standing(follower.slot);

      return carried;
    };
    let mark = QuietMark::new(self.clone(), chat_id, round.clone(), stood);
    // The record of whose words the send answers is opened by the words pushed into it, and goes with the send.
    let _answering = self.state().answering.is_none().then(|| AnsweringRound(self.clone()));
    let follower = Follower::new(self, chat_id);
    let asked = rounds::within(round.clone(), self.0.carrying.carry(asking, held, &follower)).await;
    let carried = follower.finish();

    if let Some(carried) = carried {
      self.settle_quiet(chat_id, &round, carried, asked.as_ref().err()).await;
    }

    self.stand_again(chat_id, mark).await;

    asked
  }

  // What a quiet round took, settled by how its send ended: read where its words belong and its rows done, or,
  // where the send failed, the words back in their rooms and the rows back in the queue.
  pub(super) async fn settle_quiet(
    &self,
    chat_id: i64,
    round: &str,
    carried: Carried,
    failure: Option<&Failure>,
  ) {
    let ids = carried.settling.clone();
    let pushed = carried.into_shown();
    let db = self.0.receiver.db();
    let ending = match failure {
      None => {
        let own = pushed.iter().any(|message| message.chat_id == chat_id);
        let held = self.state().active.get(&chat_id).map(|conv| conv.held.clone());

        if let Some(mut held) = held {
          self.settle_pushed(chat_id, pushed, &mut vec![], &mut held).await;

          if own {
            self.answered_elsewhere(chat_id).await;
          }
        }

        crate::chat::instructions::settle(db, round, &ids).await
      }
      Some(failure) => {
        self.give_back_words(chat_id, pushed);

        if matches!(failure, Failure::Stopped) {
          crate::chat::instructions::let_go(db, &ids, crate::chat::instructions::why::STOPPED, Some(round))
            .await
            .map(|()| vec![])
        } else {
          crate::chat::instructions::give_back(db, round, &ids, failure.counted(), &failure.said()).await
        }
      }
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
  }

  // The agent's round lock, taken while no fold `blocked` names is under way: a fold consolidates its session under
  // this lock, so nobody waits for a fold while holding it.
  pub(super) async fn round_clear_of(
    &self,
    what: &'static str,
    blocked: impl Fn(&State) -> bool,
  ) -> RoundGuard {
    loop {
      let lock = self.0.round.take(what).await;

      if !blocked(&self.state()) {
        return lock;
      }

      drop(lock);
      tokio::time::sleep(Duration::from_millis(50)).await;
    }
  }

  /// The session about to be folded asked to consolidate its brain, as a quiet round of the room it is folded in,
  /// behind whatever round is running.
  pub async fn consolidate(&self, session: &str, chat_id: i64) {
    let _lock = self.0.round.take("a consolidation").await;
    let asking = Asking {
      chat_id,
      session: session.to_owned(),
      prompt: crate::chat::consolidation::instruction(),
      via: None,
      answers: vec![],
      began: now_ms(),
      context: vec![],
      standing: true,
      once: true,
      handoff: false,
    };
    let held = Held {
      lane: self.lane().to_owned(),
      chat_id,
      session: Some(session.to_owned()),
      account: None,
      context_tokens: None,
      replaced: vec![],
      last_consumed_id: None,
    };

    if let Err(why) = self.carry_quietly(&asking, &held).await {
      eprintln!(
        "bmo-receiver: {}'s consolidation before the fold of session {session} was skipped: {}",
        self.lane(),
        why.said()
      );
    }
  }

  // A round that ends in silence: its session kept, its read mark written and its room answered, the round over;
  // a round of the system's lines alone closes a conversation nothing keeps open. Where the round put words in the
  // room with its own `say` calls its skip is no part of its ending — the sends themselves are written down — and
  // where it said nothing its skip is written with why.
  async fn silent_end(
    &self,
    chat_id: i64,
    batch: &[Inbound],
    held: &mut Held,
    reason: Option<&str>,
  ) -> Result<(), Failure> {
    self.keep_session(chat_id, held);

    let (consumed, said, line) = {
      let mut state = self.state();
      let Some(conv) = state.active.get_mut(&chat_id) else {
        return Ok(());
      };

      conv.asked_at = None;
      (conv.held.last_consumed_id, conv.said, conv.last_line.take())
    };

    // A notice round that ended without a `brief` summary has the line's opening spoken here (docs/voiced-notices.md,
    // 「The summary of a notice round」).
    if let Some((sent, _)) = line
      && self.summary_owed(chat_id).await
    {
      crate::chat::briefing::speak_summary(
        &self.receiver(),
        self.agent(),
        chat_id,
        sent.message_id,
        &sent.text,
        None,
      )
      .await;
    }

    self.persist(held).await;

    if !said {
      self
        .record_skip(chat_id, (!batch.is_empty()).then_some(consumed).flatten(), reason)
        .await;
    }

    let close = {
      let mut state = self.state();
      let Some(conv) = state.active.get_mut(&chat_id) else {
        return Ok(());
      };

      conv.in_flight = false;

      // A quiet round standing here keeps its own name for its sends, and the conversation with it.
      if conv.quiet.is_none() {
        conv.working = None;
      }

      if batch.is_empty() {
        !conv.has_round() && !conv.answered && conv.buffer.is_empty() && conv.instructions.is_empty()
      } else {
        conv.answered = true;
        false
      }
    };

    if close {
      self.close(chat_id).await;
      return Ok(());
    }

    self.pump_pending(chat_id);
    Ok(())
  }
}
