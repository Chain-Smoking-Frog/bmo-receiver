//! A line that stands still with words waiting or a round standing, noticed and taken up again: what it holds is
//! kept findable, and its clock is the service's (docs/wake.md, 「The room's queue and the round」).

use std::collections::BTreeSet;

use super::*;
use crate::chat::instructions::{Addressed, take_back};

/// What a pump's round took out of its conversation and no session has been seen to take.
#[derive(Default)]
pub(super) struct Took {
  pub words: Vec<Inbound>,
  pub rows: Vec<i64>,
}

/// Words on their way to their room's conversation, with the task taking them there.
pub(super) struct Delivery {
  pub chat_id: i64,
  pub room: Room,
  pub words: Vec<Inbound>,
  pub rows: Vec<i64>,
  task: Option<AbortHandle>,
}

impl Delivery {
  pub fn new(chat_id: i64, room: Room, words: Vec<Inbound>, rows: Vec<i64>) -> Self {
    Self {
      chat_id,
      room,
      words,
      rows,
      task: None,
    }
  }
}

/// Since when a room has stood on the same words or the same round, as the watch first saw it.
pub(super) struct Waiting {
  since: i64,
  held: Stands,
}

// What a room stands on: the earliest of the words and rows waiting in it by number, and the number of its round's
// picture.
#[derive(Clone, Copy, Default)]
struct Stands {
  oldest: Option<i64>,
  round: Option<u64>,
}

impl Stands {
  // Whether either the words or the round are those seen before.
  fn still(self, seen: Stands) -> bool {
    (self.oldest.is_some() && self.oldest == seen.oldest)
      || (self.round.is_some() && self.round == seen.round)
  }
}

// A delivery counted until its task ends.
struct OnItsWay(Conversations, u64);

impl Drop for OnItsWay {
  fn drop(&mut self) {
    self.0.state().delivering.remove(&self.1);
  }
}

// A room marked folding until this is dropped.
pub(super) struct Folding(Conversations, i64);

impl Drop for Folding {
  fn drop(&mut self) {
    self.0.state().folding.remove(&self.1);
    self.0.0.receiver.news().end_fold(self.1);
  }
}

// A room taken out of a stalled line, to be handed on afresh.
struct TakenUp {
  chat_id: i64,
  delivery: u64,
  room: Room,
  words: Vec<Inbound>,
  rows: Vec<i64>,
  read: Option<Held>,
}

impl State {
  /// The deliveries of the rooms `of` holds let go, their tasks stopped; answered with them.
  pub(super) fn drop_deliveries(&mut self, of: impl Fn(i64) -> bool) -> Vec<Delivery> {
    let numbers: Vec<u64> = self
      .delivering
      .iter()
      .filter(|(_, delivery)| of(delivery.chat_id))
      .map(|(number, _)| *number)
      .collect();

    numbers
      .into_iter()
      .filter_map(|number| self.delivering.remove(&number))
      .inspect(|delivery| {
        if let Some(task) = &delivery.task {
          task.abort();
        }
      })
      .collect()
  }

  /// A delivery written down, under the number its task is set off with.
  pub(super) fn expect(&mut self, delivery: Delivery) -> u64 {
    self.deliveries += 1;
    self.delivering.insert(self.deliveries, delivery);
    self.deliveries
  }

  // The rooms words or rows wait in or a round stands in, each with what it stands on.
  fn waiting_rooms(&self) -> HashMap<i64, Stands> {
    let mut rooms: HashMap<i64, Stands> = HashMap::new();
    let mut note = |chat_id: i64, oldest: Option<i64>| {
      let held = rooms.entry(chat_id).or_default();

      let oldest = oldest.unwrap_or(i64::MAX);

      held.oldest = Some(held.oldest.map_or(oldest, |held| held.min(oldest)));
    };

    for (chat_id, conv) in &self.active {
      let words = conv.took.words.iter().chain(&conv.buffer);
      let rows = conv.took.rows.iter().chain(&conv.instruction_ids);
      let waits =
        words.clone().next().is_some() || !conv.took.rows.is_empty() || !conv.instructions.is_empty();

      if waits {
        note(*chat_id, words.map(|word| word.message_id).min().or_else(|| rows.min().copied()));
      }
    }

    for delivery in self.delivering.values() {
      note(delivery.chat_id, delivery.words.iter().map(|word| word.message_id).min());
    }

    // Words a failed round gave back while its pump still runs: that pump has yet to plan the room's reopening.
    for (chat_id, back) in &self.given_back {
      if self.pictured.contains_key(chat_id) {
        note(*chat_id, back.words.iter().map(|word| word.message_id).min());
      }
    }

    for (chat_id, picture) in &self.pictured {
      rooms.entry(*chat_id).or_default().round = Some(*picture);
    }

    rooms
  }

  // Everything a stalled line holds of the rooms `concerned`, taken out of it and written down as deliveries in the
  // same moment, with the tasks to stop and the pictures to end.
  fn take_up(&mut self, concerned: &BTreeSet<i64>, now: i64) -> (Vec<TakenUp>, Vec<AbortHandle>, Vec<u64>) {
    let mut taken = vec![];
    let mut tasks = vec![];
    let mut pictures = vec![];

    for &chat_id in concerned {
      self.give_back_taken(chat_id);
      self.stalled.remove(&chat_id);
      tasks.extend(self.pumps.remove(&chat_id).unwrap_or_default());
      pictures.extend(self.pictured.remove(&chat_id));

      let conv = self.active.remove(&chat_id);
      let numbers: Vec<u64> = self
        .delivering
        .iter()
        .filter(|(_, delivery)| delivery.chat_id == chat_id)
        .map(|(number, _)| *number)
        .collect();
      let mut deliveries: Vec<(u64, Delivery)> = numbers
        .into_iter()
        .filter_map(|number| self.delivering.remove(&number).map(|delivery| (number, delivery)))
        .collect();

      deliveries.sort_by_key(|(number, _)| *number);

      let mut room = deliveries.first().map(|(_, delivery)| delivery.room);
      let mut words = vec![];
      let mut rows = vec![];
      let mut buffer = vec![];
      let mut read = None;

      if let Some(mut conv) = conv {
        if let Some(timer) = conv.timer.take() {
          timer.abort();
        }

        if conv.window_until > now {
          self.called_windows.insert(chat_id, conv.window_until);
        }

        room = Some(conv.room);

        if conv.took.words.is_empty() {
          read = Some(conv.held);
        }

        words = conv.took.words;
        rows = conv.took.rows;
        rows.append(&mut conv.instruction_ids);
        buffer = conv.buffer;
      }

      for (_, delivery) in deliveries {
        tasks.extend(delivery.task);
        words.extend(delivery.words);
        rows.extend(delivery.rows);
      }

      words.extend(buffer);

      let mut seen = HashSet::new();

      words.retain(|word| seen.insert(word.message_id));
      rows.sort_unstable();
      rows.dedup();

      // A round left standing with its conversation gone names no room, and hands on no words.
      let room = room.unwrap_or_default();
      let delivery = self.expect(Delivery::new(chat_id, room, words.clone(), rows.clone()));

      taken.push(TakenUp {
        chat_id,
        delivery,
        room,
        words,
        rows,
        read,
      });
    }

    (taken, tasks, pictures)
  }
}

impl Conversations {
  // The task of a delivery written down, set off under the lock that wrote it down.
  pub(super) fn set_off(
    &self,
    state: &mut State,
    number: u64,
    task: impl Future<Output = ()> + Send + 'static,
  ) {
    let Some(delivery) = state.delivering.get_mut(&number) else { return };
    let this = self.clone();
    let running = tokio::spawn(async move {
      let _on_its_way = OnItsWay(this, number);

      task.await;
    });

    delivery.task = Some(running.abort_handle());
  }

  // The room marked folding, until the guard answered is dropped.
  pub(super) fn begin_fold(&self, chat_id: i64) -> Folding {
    self.state().folding.insert(chat_id);
    self.0.receiver.news().begin_fold(chat_id);

    Folding(self.clone(), chat_id)
  }

  /// The line looked at, at `now` in epoch milliseconds: where words or rows have waited, or a round has stood, the
  /// policy's `stalled_seconds` while nothing of the line was at the agency or folding, its rounds are stopped, its
  /// lock renewed and everything waiting handed on afresh. Work at the agency is never cut.
  pub async fn take_up_stalled(&self, now: i64) {
    let working = self.0.receiver.at_agency_count(self.lane()) > 0;
    let holder = self.0.round.holder();
    let (taken, tasks, pictures, taken_at) = {
      let mut state = self.state();

      if working || !state.folding.is_empty() {
        state.stalled.clear();
        return;
      }

      let waiting = state.waiting_rooms();

      state.stalled.retain(|chat_id, _| waiting.contains_key(chat_id));

      let mut longest = 0;

      for (&chat_id, &held) in &waiting {
        let seen = state.stalled.entry(chat_id).or_insert(Waiting { since: now, held });

        if !held.still(seen.held) {
          seen.since = now;
        }

        seen.held = held;
        longest = longest.max(now - seen.since);
      }

      if waiting.is_empty() || longest < CHAT_ROUND.conversation.stalled_seconds * 1000 {
        return;
      }

      let concerned: BTreeSet<i64> = waiting
        .keys()
        .copied()
        .chain(state.active.iter().filter(|(_, conv)| conv.has_round()).map(|(chat_id, _)| *chat_id))
        .chain(state.pictured.keys().copied())
        .collect();
      let rounds: Vec<String> = concerned
        .iter()
        .filter_map(|chat_id| state.active.get(chat_id).map(|conv| (chat_id, conv)))
        .map(|(chat_id, conv)| {
          format!("chat {chat_id} in_flight={} quiet={:?}", conv.in_flight, conv.quiet)
        })
        .collect();
      let (taken, tasks, pictures) = state.take_up(&concerned, now);
      let taken_at = now_ms();
      let words: Vec<String> = taken
        .iter()
        .map(|room| {
          let named: Vec<i64> = room.words.iter().map(|word| word.message_id).collect();

          format!("chat {} messages {named:?} rows {:?}", room.chat_id, room.rows)
        })
        .collect();

      println!(
        "{}: the line stood {} s with words waiting or a round standing and nothing working, so it is taken up again: {}; rounds: \
         {}; round lock: {}",
        self.lane(),
        longest / 1000,
        words.join(", "),
        rounds.join(", "),
        holder.map_or("free".to_owned(), |holder| {
          format!("held by {} for {} s", holder.what, (now_ms() - holder.since) / 1000)
        })
      );

      (taken, tasks, pictures, taken_at)
    };

    for task in &tasks {
      task.abort();
    }

    // What an aborted task held is dropped before the new rounds begin, so no late drop clears what is theirs.
    for _ in 0..1000 {
      if tasks.iter().all(AbortHandle::is_finished) {
        break;
      }

      tokio::time::sleep(Duration::from_millis(1)).await;
    }

    for picture in pictures {
      self.0.receiver.news().end_round(picture);
    }

    self.0.round.renew();
    self.hand_on(taken, taken_at);

    let given_back: Vec<i64> = self.state().given_back.keys().copied().collect();

    for chat_id in given_back {
      self.schedule_reopen(chat_id);
    }
  }

  // Each room's words handed on in a task of its own, so a database that answers nothing stops no watch: the next
  // look takes the task up like any other.
  fn hand_on(&self, taken: Vec<TakenUp>, taken_at: i64) {
    let mut state = self.state();

    for room in taken {
      let this = self.clone();

      self.set_off(&mut state, room.delivery, async move {
        this.shown_typing(room.chat_id, false).await;

        if let Some(held) = room.read {
          this.persist(&held).await;
        }

        let db = this.0.receiver.db();

        let lane = this.live_room().map_or(Addressed::Room, |_| Addressed::Live);

        match take_back(db, this.agent(), lane, room.chat_id, &room.rows, taken_at).await {
          Ok(given) if !given.is_empty() => {
            println!("chat {}: rows {given:?} of the stalled line are pending again", room.chat_id);

            if let Some(pass) = this.0.receiver.pass() {
              pass.kick();
            }
          }
          Ok(_) => {}
          Err(why) => {
            eprintln!("chat {}: instructions could not be returned: {}", room.chat_id, why.detail)
          }
        }

        Box::pin(this.wake(room.words, room.room)).await;
      });
    }
  }
}
