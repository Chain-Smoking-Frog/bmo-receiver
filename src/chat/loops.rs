//! Which lanes run a send now, told to every room the lane's supervisor answers (docs/receiver.md, 「The event
//! stream」). What is told carries nothing of the work itself: no words, and no number of another room.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use receiver_policy::kept::KEPT;
use serde_json::json;

use super::doing::Doing;
use super::lane::Lane;
use crate::kept::Kept;
use crate::listings::Asked;
use crate::now_ms;
use crate::receiver::{News, Receiver, reads, wake};

/// The loops under way, shared by every clone of a receiver. Each change is told under the one lock it is made
/// under, so no `on` can follow the `off` that ended its loop.
pub struct Loops {
  held: Mutex<Held>,
  rooms: Kept<String, Vec<i64>>,
  watching_typed: AtomicBool,
}

#[derive(Default)]
struct Held {
  lanes: HashMap<String, Running>,
  // Numbers each send as it begins and each movement of one, so the later of two is the greater.
  count: u64,
}

// One lane's loop, from its first send to the end of its last.
struct Running {
  // The number of the send that began it, by which a lookup tells its loop from a later one.
  began: u64,
  since: i64,
  moved_at: i64,
  told_at: Instant,
  sends: BTreeMap<u64, Working>,
  // What the sends already over wrote.
  ended_tokens: i64,
  // The rooms told of this loop, each with the `here` last told it.
  told: BTreeMap<i64, bool>,
  // What the rooms were last told of the loop all together.
  told_doing: Doing,
}

struct Working {
  chat_id: i64,
  mixed: bool,
  doing: Doing,
  moved: u64,
}

impl Running {
  // Whether all the lane does now is this room's, with no other room's words in it.
  fn here(&self, room: i64) -> bool {
    self.sends.values().all(|send| send.chat_id == room && !send.mixed)
  }

  // What the send that moved last does, with the tokens of every send of the loop.
  fn doing(&self) -> Doing {
    let last = self.sends.values().max_by_key(|send| send.moved);
    let tokens = self.ended_tokens + self.sends.values().map(|send| send.doing.tokens).sum::<i64>();

    Doing {
      tokens,
      ..last.map(|send| send.doing.clone()).unwrap_or_default()
    }
  }

  // Whether the loop does something else than the rooms were last told, its tokens aside.
  fn changed(&self) -> bool {
    let now = self.doing();
    let told = &self.told_doing;

    (now.state, &now.said, &now.tools) != (told.state, &told.said, &told.tools)
  }

  fn event(&self, agent: &str, room: i64, on: bool, here: bool) -> (String, serde_json::Value) {
    let doing = self.doing();
    let event = json!({
      "type": "loop",
      "chatId": room,
      "messageId": null,
      "speaker": { "id": null, "name": agent },
      "on": on,
      "since": self.since,
      "movedAt": self.moved_at,
      "here": here,
      "state": doing.state,
      "tokens": doing.tokens,
    });

    (format!("loop:{room}:{agent}"), event)
  }

  fn tell(&mut self, news: &dyn News, agent: &str, room: i64) {
    let here = self.here(room);
    let (key, event) = self.event(agent, room, true, here);

    self.told.insert(room, here);
    news.tell_present(&key, &event);
  }

  fn tell_all(&mut self, news: &dyn News, agent: &str) {
    self.told_at = Instant::now();
    self.told_doing = self.doing();

    for room in self.told.keys().copied().collect::<Vec<_>>() {
      self.tell(news, agent, room);
    }
  }

  // Every room told again where the loop does something else, else those whose `here` has changed.
  fn retell_changed(&mut self, news: &dyn News, agent: &str) {
    if self.changed() {
      self.tell_all(news, agent);

      return;
    }

    let changed: Vec<i64> = self
      .told
      .iter()
      .filter(|(room, here)| self.here(**room) != **here)
      .map(|(room, _)| *room)
      .collect();

    for room in changed {
      self.tell(news, agent, room);
    }
  }
}

impl Default for Loops {
  fn default() -> Self {
    Self {
      held: Mutex::default(),
      rooms: Kept::new(Duration::from_secs(KEPT.loop_rooms_seconds)),
      watching_typed: AtomicBool::new(false),
    }
  }
}

impl Loops {
  fn held(&self) -> MutexGuard<'_, Held> {
    self.held.lock().unwrap_or_else(PoisonError::into_inner)
  }

  /// Another room's words about to go into the lane's send of this room.
  pub fn mixed(&self, news: &dyn News, lane: &str, chat_id: i64) {
    let mut held = self.held();
    let Some(running) = held.lanes.get_mut(lane) else { return };

    for send in running.sends.values_mut().filter(|send| send.chat_id == chat_id) {
      send.mixed = true;
    }

    running.retell_changed(news, Lane::of_key(lane).agent());
  }
}

/// One send's part of its lane's loop, which ends for every room told of it as the lane's last part is dropped.
pub struct Looping {
  loops: Arc<Loops>,
  news: Arc<dyn News>,
  lane: Lane,
  send: u64,
  gap: Duration,
}

impl Looping {
  /// What the send is seen to do: the rooms are told at once where the loop does something else, and at most once
  /// a gap where its tokens alone moved.
  pub fn saw(&self, seen: Doing) {
    let mut held = self.loops.held();

    held.count += 1;

    let moved = held.count;
    let Some(running) = held.lanes.get_mut(&self.lane.key()) else { return };
    let Some(send) = running.sends.get_mut(&self.send) else { return };
    let doing = Doing {
      tokens: seen.tokens.max(send.doing.tokens),
      said: seen.said.or_else(|| send.doing.said.clone()),
      ..seen
    };

    if doing != send.doing {
      send.doing = doing;
      send.moved = moved;
      running.moved_at = now_ms();
    }

    let due = running.doing().tokens != running.told_doing.tokens && running.told_at.elapsed() >= self.gap;

    if due || running.changed() {
      running.tell_all(self.news.as_ref(), self.lane.agent());
    }
  }
}

impl Drop for Looping {
  fn drop(&mut self) {
    let key = self.lane.key();
    let mut held = self.loops.held();
    let Some(running) = held.lanes.get_mut(&key) else { return };

    if let Some(send) = running.sends.remove(&self.send) {
      running.ended_tokens += send.doing.tokens;
    }

    if !running.sends.is_empty() {
      running.retell_changed(self.news.as_ref(), self.lane.agent());

      return;
    }

    for (room, here) in &running.told {
      let (key, event) = running.event(self.lane.agent(), *room, false, *here);

      self.news.end_present(&key, &event);
    }

    held.lanes.remove(&key);
  }
}

/// A send of the lane working in a room, from now until what this answers is dropped, `mixed` where another room's
/// words are already in it. The working room is told at
/// once; the other rooms of a loop just begun are looked up beside the send, which never waits for them.
pub fn begin(receiver: &Receiver, lane: &Lane, chat_id: i64, mixed: bool) -> Looping {
  let loops = receiver.loops().clone();
  let news = receiver.news_shared();
  let (send, fresh) = {
    let mut held = loops.held();

    held.count += 1;

    let send = held.count;
    let now = now_ms();
    let running = held.lanes.entry(lane.key()).or_insert_with(|| Running {
      began: send,
      since: now,
      moved_at: now,
      told_at: Instant::now(),
      sends: BTreeMap::new(),
      ended_tokens: 0,
      told: BTreeMap::new(),
      told_doing: Doing::default(),
    });

    running.sends.insert(
      send,
      Working {
        chat_id,
        mixed,
        doing: Doing::default(),
        moved: send,
      },
    );
    running.retell_changed(news.as_ref(), lane.agent());

    if !running.told.contains_key(&chat_id) {
      running.tell(news.as_ref(), lane.agent(), chat_id);
    }

    (send, running.began == send)
  };

  if fresh && lane.own_room().is_none() {
    tokio::spawn(tell_answered(receiver.clone(), lane.clone(), send));
  }

  Looping {
    loops,
    news,
    lane: lane.clone(),
    send,
    gap: receiver.loop_pace().told_gap,
  }
}

async fn tell_answered(receiver: Receiver, lane: Lane, began: u64) {
  let rooms = answered_rooms(&receiver, &lane).await;
  let news = receiver.news_shared();
  let mut held = receiver.loops().held();
  let Some(running) = held.lanes.get_mut(&lane.key()).filter(|running| running.began == began) else {
    return;
  };

  for room in rooms {
    if !running.told.contains_key(&room) {
      running.tell(news.as_ref(), lane.agent(), room);
    }
  }
}

// The rooms the main lane's supervisor answers, but for those keeping a program of their own, kept for a span
// where every one of them could be judged.
async fn answered_rooms(receiver: &Receiver, lane: &Lane) -> Vec<i64> {
  let key = lane.key();

  if let Some(rooms) = receiver.loops().rooms.get(&key) {
    return rooms;
  }

  let all = match reads::rooms(receiver.db()).await {
    Ok(all) => all,
    Err(why) => {
      eprintln!("{key}: the rooms to tell of its loop were not read: {}", why.detail);

      return Vec::new();
    }
  };
  let mut rooms = Vec::new();
  let mut whole = true;

  for room in all {
    let answered = match crate::roads::own_program::own_program(receiver.db(), room).await {
      Ok(true) => continue,
      Ok(false) => wake::agents::answers(receiver, lane.agent(), room, Asked::By("a running loop"))
        .await
        .map_err(|why| why.to_string()),
      Err(why) => Err(why.detail),
    };

    match answered {
      Ok(true) => rooms.push(room),
      Ok(false) => {}
      Err(why) => {
        eprintln!("chat {room}: whether {key} answers it was not read for its loop: {why}");
        whole = false;
      }
    }
  }

  if whole {
    receiver.loops().rooms.keep(key, rooms.clone());
  }

  rooms
}

/// The loop of a line a person typed into the default answerer's program, which no send of the receiver's carries:
/// read off the agency until the program is on no typed line. One watch runs at a time.
pub fn watch_typed(receiver: &Receiver) {
  if receiver.loops().watching_typed.swap(true, Ordering::SeqCst) {
    return;
  }

  let receiver = receiver.clone();

  tokio::spawn(async move {
    typed_until_over(&receiver).await;
    receiver.loops().watching_typed.store(false, Ordering::SeqCst);
  });
}

// The line is asked of the receiver before the program starts on it, so the first sight of it is waited for.
async fn typed_until_over(receiver: &Receiver) {
  let agent = receiver.default_answerer();
  let Some(room) = crate::accounts::agents_private_room(receiver, &agent).await else {
    return;
  };
  let pace = receiver.loop_pace();
  let deadline = Instant::now() + pace.typed_wait;
  let mut looping = None;

  loop {
    match receiver.units().agency.typed_line(&agent).await {
      Ok(Some(_)) => {
        if looping.is_none() {
          looping = Some(begin(receiver, &Lane::main(&agent), room, false));
        }
      }
      _ if looping.is_some() || Instant::now() >= deadline => return,
      _ => {}
    }

    tokio::select! {
      () = tokio::time::sleep(pace.typed_poll) => {}
      () = receiver.stopped() => return,
    }
  }
}
