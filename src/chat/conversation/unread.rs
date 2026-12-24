//! Which words of a room the working round has not read, so that a send of it into the room is held until it has
//! (docs/messages.md, 「Words handed to the room's supervisor」): what the receiver still holds, what a push is
//! carrying, and what a push put in that the program has not read yet.

use super::*;
use crate::chat::live;
use receiver_policy::chat_round;
use tokio::time::Instant;

// A message by its room and its number there.
type Key = (i64, i64);

fn key(message: &Inbound) -> Key {
  (message.chat_id, message.message_id)
}

/// What a working round keeps of the words its sends are judged by.
#[derive(Default)]
pub(super) struct Unread {
  // The words a push put into the round.
  entered: HashMap<Key, Inbound>,
  // The words a send that went out counts as read.
  read: HashSet<Key>,
  // The words a push refused, or did not bring in time, which no send waits for again.
  unwaited: HashSet<Key>,
  // When each word was first told to a send held for it.
  told: HashMap<Key, i64>,
  // How many sends in a row into each room were held for new words.
  held: HashMap<i64, u32>,
}

impl Unread {
  pub(super) fn entered(&mut self, messages: &[Inbound]) {
    self.entered.extend(messages.iter().map(|message| (key(message), message.clone())));
  }

  pub(super) fn unwaited(&mut self, messages: &[Inbound]) {
    self.unwaited.extend(messages.iter().map(key));
  }

  // The send into `room` held or let go, on the words looked at that went into the round and those of them still
  // standing unread: the words it is held for, oldest first, none where it goes. A send that goes counts the words
  // looked at as read.
  fn judge(&mut self, room: i64, looked: Vec<Inbound>, standing: &HashSet<Key>, now: i64) -> Vec<Inbound> {
    let policy: &chat_round::Unread = &CHAT_ROUND.unread;
    let mut unread: Vec<Inbound> = looked
      .iter()
      .filter(|message| standing.contains(&key(message)) && !self.read.contains(&key(message)))
      .cloned()
      .collect();
    let new: Vec<Key> = unread.iter().map(key).filter(|key| !self.told.contains_key(key)).collect();
    let holds = if new.is_empty() {
      unread
        .iter()
        .any(|message| self.told.get(&key(message)).is_some_and(|told| now - told < policy.again_ms))
    } else {
      self.held.get(&room).copied().unwrap_or_default() < policy.limit
    };

    if !holds {
      self.held.remove(&room);
      self.read.extend(looked.iter().map(key));

      return Vec::new();
    }

    if !new.is_empty() {
      *self.held.entry(room).or_default() += 1;
      self.told.extend(new.into_iter().map(|key| (key, now)));
    }

    unread.sort_by_key(|message| (message.sent_at, message.message_id));
    unread
  }
}

// Where a word stands.
#[derive(Clone, Copy)]
enum Place {
  // In the round.
  Entered,
  // With the push under way.
  Taken,
  // Still with the receiver: gathering, on its way, or waiting in its conversation.
  Held,
}

impl State {
  fn unread_of(&mut self, round_chat: i64) -> Option<&mut Unread> {
    self.active.get_mut(&round_chat)?.carried.as_mut().map(|carried| &mut carried.unread)
  }

  // Where each word stood as a send was asked. A word a push is carrying is noted even where no send waits for it
  // any more, so that it does not pass for a new one once it is in.
  fn places_as_asked(&self, round_chat: i64, room: i64) -> HashMap<Key, Place> {
    let carried = self.active.get(&round_chat).and_then(|conv| conv.carried.as_ref());
    let carrying = carried.and_then(|carried| carried.taken.as_ref()).into_iter();
    let looked = self.unread_candidates(round_chat, room);

    carrying
      .flat_map(|taken| &taken.messages)
      .map(|word| (key(word), Place::Taken))
      .chain(looked.iter().map(|(word, place)| (key(word), *place)))
      .collect()
  }

  // The words people said in `room` that the round working in `round_chat` may not have read, each once, where it
  // stands now. A round that takes no more pushes is waited on for none.
  fn unread_candidates(&self, round_chat: i64, room: i64) -> Vec<(Inbound, Place)> {
    let Some(carried) = self.active.get(&round_chat).and_then(|conv| conv.carried.as_ref()) else {
      return Vec::new();
    };
    let unread = &carried.unread;
    let conv = self.active.get(&room);
    let entered = unread.entered.values().map(|message| (message, Place::Entered));
    let taken = carried.taken.iter().flat_map(|taken| &taken.messages).map(|word| (word, Place::Taken));
    let waiting = conv.into_iter().flat_map(|conv| &conv.buffer);
    // A word the conversation has seen and that waits nowhere was read already.
    let coming = self
      .queue
      .get(&room)
      .into_iter()
      .flatten()
      .chain(self.delivering.values().flat_map(|delivery| &delivery.words))
      .filter(|word| !conv.is_some_and(|conv| conv.seen.contains(&word.message_id)));
    let held = waiting.chain(coming).map(|word| (word, Place::Held));
    let mut met = HashSet::new();

    entered
      .chain(
        taken
          .chain(held)
          .filter(|(word, _)| carried.open && !unread.unwaited.contains(&key(word))),
      )
      .filter(|(word, _)| {
        word.chat_id == room
          && word.agents_own != Some(true)
          && !unread.read.contains(&key(word))
          && met.insert(key(word))
      })
      .map(|(word, place)| (word.clone(), place))
      .collect()
  }
}

impl Conversations {
  /// The words people said in `room` that the program of the round working in `round_chat` has not read, oldest
  /// first: a send of the round into the room is held for them. None where it goes, which it also does where what
  /// stands unread cannot be told. Words a push has yet to bring are waited for.
  pub async fn unread_words(&self, round_chat: i64, room: i64) -> Vec<Inbound> {
    let asked = self.state().places_as_asked(round_chat, room);

    // Words still being heard in a talk are waited for, and judged as any others once they are handed on.
    if let Some(talk) = self.0.receiver.live_talks().talk_in(room, self.agent()) {
      talk.floor.heard_out().await;
    }

    let mut candidates = self.state().unread_candidates(round_chat, room);
    let mut live_ids = HashSet::new();

    if !candidates.is_empty() {
      let messages: Vec<Inbound> = candidates.iter().map(|(word, _)| word.clone()).collect();
      let db = self.0.receiver.db();
      let read =
        tokio::try_join!(live::sound_lines(db, room, &messages), live::live_lines(db, room, &messages));

      match read {
        Ok((sounds, lines)) => {
          candidates.retain(|(word, _)| !sounds.contains(&word.message_id));
          live_ids = lines;
        }
        Err(why) => {
          eprintln!("chat {room}: the send goes, its unread words not told apart: {}", why.detail);

          return Vec::new();
        }
      }
    }

    let awaited = candidates
      .iter()
      .filter(|(_, place)| !matches!(place, Place::Entered))
      .map(|(word, _)| key(word))
      .collect();

    self.await_pushes(round_chat, room, awaited).await;

    let mut looked = Vec::new();
    let mut standing = HashSet::new();
    let mut undecided = Vec::new();
    let session = {
      let state = self.state();
      let Some(carried) = state.active.get(&round_chat).and_then(|conv| conv.carried.as_ref()) else {
        return Vec::new();
      };

      for (word, _) in candidates {
        if !carried.unread.entered.contains_key(&key(&word)) {
          continue;
        }

        // A word the receiver held as the send was asked, or that came after, was not read when the call was
        // written. One a push was carrying or had put in is unread only while the program's queue holds it, but
        // for a live talk's line being carried: it is read at once, the program dropping what it was writing.
        let stands = match asked.get(&key(&word)) {
          None | Some(Place::Held) => true,
          Some(Place::Taken) => live_ids.contains(&word.message_id),
          Some(Place::Entered) => false,
        };

        if stands {
          standing.insert(key(&word));
        } else {
          undecided.push(key(&word));
        }

        looked.push(word);
      }

      carried.session.clone()
    };

    if let Some(session) = session
      && !undecided.is_empty()
    {
      let queued = self.queued_at_agency(&session).await;

      standing.extend(undecided.into_iter().filter(|(_, message)| queued.contains(message)));
    }

    // One lock decides, so two sends judged together do not let each other by.
    let mut state = self.state();

    match state.unread_of(round_chat) {
      Some(unread) => unread.judge(room, looked, &standing, now_ms()),
      None => Vec::new(),
    }
  }

  // Waits for the pushes to bring `awaited` into the round, for as long as the policy gives them. One a push
  // refused, or did not bring in time, is waited for no more and left to the next round.
  async fn await_pushes(&self, round_chat: i64, room: i64, mut awaited: Vec<Key>) {
    let deadline = Instant::now() + self.0.timings.settle;

    while !awaited.is_empty() {
      let pushed = self.0.pushed.notified();
      tokio::pin!(pushed);
      // Listening before the look, so a push ending between the two is heard.
      pushed.as_mut().enable();

      let coming: HashSet<Key> = self
        .state()
        .unread_candidates(round_chat, room)
        .iter()
        .filter(|(_, place)| !matches!(place, Place::Entered))
        .map(|(word, _)| key(word))
        .collect();

      awaited.retain(|key| coming.contains(key));

      if awaited.is_empty() {
        break;
      }

      if tokio::time::timeout_at(deadline, pushed).await.is_err() {
        if let Some(unread) = self.state().unread_of(round_chat) {
          unread.unwaited.extend(awaited);
        }

        break;
      }
    }
  }

  // The numbers of the pushed messages the agency names unread; none where it does not answer in time or fails.
  async fn queued_at_agency(&self, session: &str) -> Vec<i64> {
    let agency = self.0.receiver.units().agency.clone();

    match tokio::time::timeout(self.0.timings.ask, agency.unread(session)).await {
      Ok(Ok(unread)) => unread,
      Ok(Err(why)) => {
        eprintln!("session {session}: the words its program has not read were not told: {why}");

        Vec::new()
      }
      Err(_) => {
        eprintln!("session {session}: the words its program has not read were not told in time");

        Vec::new()
      }
    }
  }
}
