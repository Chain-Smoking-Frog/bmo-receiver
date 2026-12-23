//! The one runner of every conversational agent (the agency's `docs/agents.md`, 「One runner」): each agent's conversations in
//! its rooms, made the first time the agent is woken and kept for as long as the process stands, all on the same
//! surroundings and the same timings. An agent's conversations stand one to a lane (docs/unified-bmo.md, 「A room
//! with a program of its own」): its main lane, under its name, and the lane of each room keeping a program of its
//! own, under that room's key, so a round in such a room never waits on a round of another. The conversations of the
//! default answerer the receiver starts with stand from the start and keep its clocks; the console's talks, the
//! warmer's touch and a typed line go to the main lane of the supervisor the default answerer setting names as each
//! comes (docs/api.md, 「Supervisors」).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use receiver_policy::chat_round::CHAT_ROUND;

use super::conversation::{BoxFuture, Conversations, Failure, Hooks, Talking, Timings, Touching, Typing};
use super::lane::Lane;
use super::talk::{TalkFailure, TalkRequest};
use super::touch::TouchAnswer;
use crate::Fault;
use crate::now_ms;
use crate::receiver::{Inbound, Receiver, Room};
use crate::room_record::RoomForget;
use crate::room_record::forget::Forgetting;

/// Every conversational agent's conversations: cloned freely, every clone the same.
#[derive(Clone)]
pub struct Runner(Arc<Inner>);

struct Inner {
  receiver: Receiver,
  hooks: Arc<dyn Hooks>,
  timings: Timings,
  default: Conversations,
  standing: Mutex<HashMap<String, Conversations>>,
}

impl Runner {
  /// The runner with the default answerer's conversations standing.
  pub fn new(receiver: Receiver, hooks: Arc<dyn Hooks>, timings: Timings, default_answerer: &str) -> Self {
    let default = Conversations::new(receiver.clone(), hooks.clone(), timings, default_answerer);
    let standing = HashMap::from([(default_answerer.to_owned(), default.clone())]);

    Self(Arc::new(Inner {
      receiver,
      hooks,
      timings,
      default,
      standing: Mutex::new(standing),
    }))
  }

  /// The conversations of the default answerer the runner started with.
  pub fn default_answerer(&self) -> &Conversations {
    &self.0.default
  }

  /// The conversations of the supervisor the default answerer setting names now.
  pub fn answering_unnamed(&self) -> Conversations {
    self.of(&self.0.receiver.default_answerer())
  }

  /// A lane's conversations by its key, made on first asking: an agent's name asks its main lane.
  pub fn of(&self, lane: &str) -> Conversations {
    let mut standing = self.0.standing.lock().unwrap_or_else(PoisonError::into_inner);

    standing
      .entry(lane.to_owned())
      .or_insert_with(|| {
        Conversations::new(self.0.receiver.clone(), self.0.hooks.clone(), self.0.timings, lane)
      })
      .clone()
  }

  /// The conversations an agent's rounds in a room go on as the room stands now, made on first asking: the room's
  /// own lane where it keeps a program of its own, the agent's main lane otherwise, which it also is where that
  /// could not be read.
  pub async fn in_room(&self, agent: &str, chat_id: i64) -> Conversations {
    let lane = Lane::of_room(self.0.receiver.db(), agent, chat_id).await.unwrap_or_else(|why| {
      eprintln!(
        "chat {chat_id}: whether the room keeps a program of its own was not read: {}",
        why.detail
      );

      Lane::main(agent)
    });

    self.of(&lane.key())
  }

  /// A lane's conversations by its key, where they stand already.
  pub fn standing(&self, lane: &str) -> Option<Conversations> {
    self.0.standing.lock().unwrap_or_else(PoisonError::into_inner).get(lane).cloned()
  }

  /// The lane of an agent's whose conversation stands in a room now, one with a round working there before any
  /// other: whichever lane holds the room's conversation, so a room that took up or let go of a program of its own
  /// is found on the lane its standing conversation is on until that conversation ends.
  pub fn holding(&self, agent: &str, chat_id: i64) -> Option<Conversations> {
    let lanes = self.lanes(agent);

    lanes
      .iter()
      .find(|conversations| conversations.in_round(chat_id))
      .or_else(|| lanes.iter().find(|conversations| conversations.is_active(chat_id)))
      .cloned()
  }

  /// Every lane of an agent's that stands now, its main lane among them where it stands.
  pub fn lanes(&self, agent: &str) -> Vec<Conversations> {
    self
      .every()
      .into_iter()
      .filter(|conversations| conversations.agent() == agent)
      .collect()
  }

  /// Every agent's conversations standing now.
  pub fn every(&self) -> Vec<Conversations> {
    self
      .0
      .standing
      .lock()
      .unwrap_or_else(PoisonError::into_inner)
      .values()
      .cloned()
      .collect()
  }

  /// Every lane looked at for words that stand still, at `now` in epoch milliseconds.
  pub async fn take_up_stalled(&self, now: i64) {
    for conversations in self.every() {
      conversations.take_up_stalled(now).await;
    }
  }

  /// The watch over every lane, on the round policy's clock, for as long as the process stands.
  pub fn keep_watch(&self) {
    let this = self.clone();
    let every = Duration::from_secs(CHAT_ROUND.conversation.stalled_look_seconds);

    tokio::spawn(async move {
      loop {
        tokio::time::sleep(every).await;
        this.take_up_stalled(now_ms()).await;
      }
    });
  }

  /// Whether no agent's conversations have anything waiting or running.
  pub fn idle(&self) -> bool {
    self.every().iter().all(Conversations::idle)
  }
}

// The runner, as the receiver hands a woken round to it and forgets a room through it.
impl crate::receiver::Runner for Runner {
  fn hand<'a>(
    &'a self,
    agent: &'a str,
    files: &'a [Inbound],
    message: &'a Inbound,
    room: Room,
    opens_window: bool,
    _window_only: bool,
  ) -> BoxFuture<'a, bool> {
    Box::pin(async move {
      let conversations = self.in_room(agent, message.chat_id).await;

      for file in files {
        conversations.enqueue(file.clone(), room, false).await;
      }

      conversations.enqueue(message.clone(), room, opens_window).await;

      true
    })
  }

  fn owed_notes<'a>(&'a self, agent: &'a str, session: &'a str) -> BoxFuture<'a, ()> {
    Box::pin(async move {
      if let Err(why) = self.of(agent).owed_notes(Some(session)).await {
        eprintln!("{agent}: the situation notes owed before the handoff were not all written: {why:?}");
      }
    })
  }

  fn forget(&self, chat_id: i64) -> BoxFuture<'_, ()> {
    Box::pin(async move {
      for conversations in self.every() {
        conversations.forget_room(chat_id).await;
      }
    })
  }

  fn at_rest(&self, chat_id: i64) -> bool {
    self.every().iter().all(|conversations| conversations.at_rest(chat_id))
  }

  fn in_round(&self, agent: &str, chat_id: i64) -> bool {
    self.lanes(agent).iter().any(|conversations| conversations.in_round(chat_id))
  }

  fn round_conversations(&self, agent: &str, chat_id: i64) -> Option<super::conversation::Conversations> {
    self.holding(agent, chat_id)
  }

  // The one round an agent carries now. Where its lanes carry several at once, no one round is the agent's: none is
  // answered, so nothing judged off it reads one person's round for another's.
  fn answering(&self, agent: &str) -> Option<super::conversation::Answering> {
    let mut answering = self.lanes(agent).into_iter().filter_map(|conversations| conversations.answering());
    let one = answering.next();

    if answering.next().is_some() { None } else { one }
  }

  fn heard(&self, agent: &str, room: i64) -> Vec<super::conversation::HeardMessage> {
    self
      .holding(agent, room)
      .map(|conversations| conversations.heard(room))
      .unwrap_or_default()
  }

  fn room_lane_answering(&self, agent: &str) -> bool {
    self
      .lanes(agent)
      .iter()
      .any(|conversations| conversations.own_room().is_some() && conversations.answering().is_some())
  }

  fn in_quiet_round(&self, agent: &str, chat_id: i64) -> bool {
    self.lanes(agent).iter().any(|conversations| conversations.in_quiet_round(chat_id))
  }

  fn say<'a>(
    &'a self,
    agent: &'a str,
    round_chat: i64,
    chat_id: i64,
    said: super::conversation::Saying,
  ) -> BoxFuture<'a, Result<super::conversation::Sent, String>> {
    Box::pin(async move {
      let Some(asking) = self.holding(agent, round_chat) else {
        return Err(format!("no round of {agent} is working in chat {round_chat}"));
      };
      let target = self.in_room(agent, chat_id).await;

      asking.say(&target, round_chat, chat_id, said).await
    })
  }
}

// A talk goes to the default answerer's conversations as the setting stands when it comes, on its main lane, the
// owner's private chat's.
impl Talking for Runner {
  fn talk<'a>(&'a self, request: &'a TalkRequest) -> BoxFuture<'a, Result<Option<String>, TalkFailure>> {
    Box::pin(async move { self.answering_unnamed().talk(request).await })
  }
}

// The warmer's touch goes to the main lane of the agent it names: a room's own program keeps its cache by its own
// rounds. A handoff the agency asks goes to the lane its session's id names.
impl Touching for Runner {
  fn touch<'a>(
    &'a self,
    _receiver: &'a Receiver,
    agent: &'a str,
    idle_override_ms: Option<i64>,
  ) -> BoxFuture<'a, Result<TouchAnswer, Fault>> {
    Box::pin(async move { Ok(self.of(agent).touch(idle_override_ms).await) })
  }

  fn settle_owed<'a>(&'a self, _receiver: &'a Receiver, agent: &'a str) -> BoxFuture<'a, bool> {
    Box::pin(async move { self.of(agent).settle_owed().await })
  }

  fn hand_off<'a>(
    &'a self,
    _receiver: &'a Receiver,
    session: &'a str,
    asked: super::handoff::Request,
  ) -> BoxFuture<'a, Result<Option<super::handoff::Handoff>, Failure>> {
    Box::pin(async move { self.of(session).hand_off(asked).await })
  }
}

// A line typed into an agent's program goes to that agent's main lane, whose program the typing reaches.
impl Typing for Runner {
  fn typed_line<'a>(
    &'a self,
    _receiver: &'a Receiver,
    agent: &'a str,
    text: &'a str,
    session_id: &'a str,
    at_ms: i64,
  ) -> BoxFuture<'a, Result<String, Fault>> {
    Box::pin(async move { self.of(agent).typed_line(text, session_id, at_ms).await })
  }
}

// Every agent's conversations forget a room whose registration is removed.
fn forget_room(receiver: &Receiver, room: i64) -> Forgetting<'_> {
  Box::pin(async move {
    let Some(runner) = receiver.runner() else { return };

    runner.forget(room).await;
  })
}

crate::room_forget!(RoomForget {
  what: "every agent's conversation in the room, its timer, its queue and its window",
  forget: forget_room,
});
