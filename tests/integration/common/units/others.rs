//! The stand-in for the news, the wake, the runner and the other units.

use super::*;

/// Where the receiver's news is heard: each message told, in order, and every other event the stream would carry
/// of a window closed or a verdict written.
#[derive(Default)]
pub struct Heard(pub Mutex<Vec<(i64, i64)>>, pub Mutex<Vec<Value>>);

impl Heard {
  pub fn told(&self) -> Vec<(i64, i64)> {
    self.0.lock().unwrap().clone()
  }

  /// The events of one type the stream was told, in order.
  pub fn events(&self, kind: &str) -> Vec<Value> {
    self.1.lock().unwrap().iter().filter(|event| event["type"] == kind).cloned().collect()
  }
}

impl News for Heard {
  fn message(&self, chat_id: i64, message_id: i64) {
    self.0.lock().unwrap().push((chat_id, message_id));
  }

  fn window_closed(&self, chat_id: i64, agent: &str, at: i64) {
    self.1.lock().unwrap().push(bmo_receiver::events::window_closed(chat_id, agent, at));
  }

  fn room_moved(&self, from: i64, to: i64) {
    self.1.lock().unwrap().push(bmo_receiver::events::room_moved(from, to));
  }

  fn publish(&self, event: &Value) {
    self.1.lock().unwrap().push(event.clone());
  }

  fn move_round(&self, _id: u64, message_ids: &[i64]) {
    let event = json!({ "type": "round-moved", "messageIds": message_ids });

    self.1.lock().unwrap().push(event);
  }

  fn tell_present(&self, _key: &str, event: &Value) {
    self.1.lock().unwrap().push(event.clone());
  }

  fn end_present(&self, _key: &str, event: &Value) {
    self.1.lock().unwrap().push(event.clone());
  }
}

/// What the wake was handed: each message by its room and number, whether the owner said it, and how it came.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Woken {
  Words {
    chat_id: i64,
    message_id: i64,
    owner: bool,
    how: How,
  },
  File {
    chat_id: i64,
    message_id: i64,
    owner: bool,
    caption: String,
  },
}

/// The wake, keeping what it was handed and waking nobody.
#[derive(Default)]
pub struct WakeStandIn(pub Mutex<Vec<Woken>>);

impl WakeStandIn {
  pub fn woken(&self) -> Vec<Woken> {
    self.0.lock().unwrap().clone()
  }
}

impl Wake for WakeStandIn {
  fn words<'a>(
    &'a self,
    _receiver: &'a Receiver,
    inbound: &'a Inbound,
    _room: Room,
    owner: bool,
    how: How,
  ) -> BoxFuture<'a, Result<(), NotReceived>> {
    self.0.lock().unwrap().push(Woken::Words {
      chat_id: inbound.chat_id,
      message_id: inbound.message_id,
      owner,
      how,
    });

    Box::pin(async { Ok(()) })
  }

  fn file<'a>(
    &'a self,
    _receiver: &'a Receiver,
    inbound: &'a Inbound,
    _room: Room,
    owner: bool,
    caption: &'a str,
  ) -> BoxFuture<'a, Result<(), NotReceived>> {
    self.0.lock().unwrap().push(Woken::File {
      chat_id: inbound.chat_id,
      message_id: inbound.message_id,
      owner,
      caption: caption.to_owned(),
    });

    Box::pin(async { Ok(()) })
  }
}

/// What the conversations were handed: each agent, its room and message, the files ahead of it, whether the
/// ground opens the room's window and whether the message was read through somebody else's account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handed {
  pub agent: String,
  pub chat_id: i64,
  pub message_id: i64,
  pub files: Vec<i64>,
  pub opens_window: bool,
  pub read_through: Option<bool>,
}

/// What a round's own `say` put into a room: the agent that said it, the room its round works in, the room the
/// words went into, the words, the message they answer, the road they went on and whether they went said aloud.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaidWords {
  pub agent: String,
  pub round_chat: i64,
  pub chat_id: i64,
  pub words: String,
  pub reply_to: Option<i64>,
  pub via: Option<String>,
  pub spoken: bool,
}

/// The conversations, keeping every round they were handed and opening the room's window where asked, as the
/// conversations of a room do.
/// Every agent's round stands as working in every room, so a send asked as an agent's round is carried as its
/// own, unless the test lets the rounds stand idle.
pub struct Taken {
  db: DatabaseConnection,
  handed: Mutex<Vec<Handed>>,
  said: Mutex<Vec<SaidWords>>,
  next: std::sync::atomic::AtomicI64,
  idle: std::sync::atomic::AtomicBool,
  answering: Mutex<Vec<Answering>>,
  heard: Mutex<(i64, Vec<HeardMessage>)>,
  room_lane: std::sync::atomic::AtomicBool,
  working: Mutex<std::collections::BTreeSet<i64>>,
}

impl Taken {
  pub fn new(db: DatabaseConnection) -> Self {
    Taken {
      db,
      handed: Mutex::default(),
      said: Mutex::default(),
      next: std::sync::atomic::AtomicI64::new(1),
      idle: std::sync::atomic::AtomicBool::new(false),
      answering: Mutex::default(),
      heard: Mutex::default(),
      room_lane: std::sync::atomic::AtomicBool::new(false),
      working: Mutex::default(),
    }
  }

  /// Whether a round stands in the room, so it is not at rest.
  pub fn working_in(&self, room: i64, working: bool) {
    let mut rooms = self.working.lock().unwrap();

    if working {
      rooms.insert(room);
    } else {
      rooms.remove(&room);
    }
  }

  /// Every word a round's own `say` put into a room, in order.
  pub fn says(&self) -> Vec<SaidWords> {
    self.said.lock().unwrap().clone()
  }

  /// Whether a room's own program of every agent carries a round now.
  pub fn room_lane_carrying(&self, carrying: bool) {
    self.room_lane.store(carrying, std::sync::atomic::Ordering::SeqCst);
  }

  /// The round every agent carries now, as its record of it reads: none where no round is carried.
  pub fn carrying(&self, answering: Option<Answering>) {
    *self.answering.lock().unwrap() = answering.into_iter().collect();
  }

  /// The rounds carried at once, one to a lane.
  pub fn carrying_each(&self, answering: Vec<Answering>) {
    *self.answering.lock().unwrap() = answering;
  }

  /// The people's messages every agent's round answering in `room` holds.
  pub fn hearing(&self, room: i64, messages: Vec<HeardMessage>) {
    *self.heard.lock().unwrap() = (room, messages);
  }

  pub fn handed(&self) -> Vec<Handed> {
    self.handed.lock().unwrap().clone()
  }

  /// No agent's round works anywhere from now on.
  pub fn standing_idle(&self) {
    self.idle.store(true, std::sync::atomic::Ordering::SeqCst);
  }
}

impl Runner for Taken {
  fn hand<'a>(
    &'a self,
    agent: &'a str,
    files: &'a [Inbound],
    message: &'a Inbound,
    _room: Room,
    opens_window: bool,
    _window_only: bool,
  ) -> BoxFuture<'a, bool> {
    self.handed.lock().unwrap().push(Handed {
      agent: agent.to_owned(),
      chat_id: message.chat_id,
      message_id: message.message_id,
      files: files.iter().map(|file| file.message_id).collect(),
      opens_window,
      read_through: message.via_reader,
    });

    Box::pin(async move {
      if opens_window {
        let until = bmo_receiver::now_ms() + WINDOW * 1_000;

        bmo_receiver::receiver::wake::agents::open_window(&self.db, message.chat_id, agent, until)
          .await
          .ok();
      }

      true
    })
  }

  fn forget(&self, _chat_id: i64) -> BoxFuture<'_, ()> {
    Box::pin(async {})
  }

  fn at_rest(&self, chat_id: i64) -> bool {
    !self.working.lock().unwrap().contains(&chat_id)
  }

  fn in_round(&self, _agent: &str, _chat_id: i64) -> bool {
    !self.idle.load(std::sync::atomic::Ordering::SeqCst)
  }

  fn say<'a>(
    &'a self,
    agent: &'a str,
    _session: Option<&'a str>,
    round_chat: i64,
    chat_id: i64,
    said: bmo_receiver::chat::conversation::Saying,
  ) -> BoxFuture<'a, Result<bmo_receiver::chat::conversation::Sent, String>> {
    let words = said.words.clone();
    let reply_to = said.reply_to;
    let via = said.via.clone();
    let spoken = said.spoken.is_some();
    let message_id = self.next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);

    self.said.lock().unwrap().push(SaidWords {
      agent: agent.to_owned(),
      round_chat,
      chat_id,
      words: words.clone(),
      reply_to,
      via,
      spoken,
    });

    Box::pin(async move {
      Ok(bmo_receiver::chat::conversation::Sent {
        message_id,
        text: words,
      })
    })
  }

  fn answering(&self, _agent: &str) -> Vec<Answering> {
    self.answering.lock().unwrap().clone()
  }

  fn carried_in(&self, _agent: Option<&str>, room: i64) -> Vec<(Answering, Vec<HeardMessage>)> {
    let heard = self.heard("", None, room);

    self
      .answering("")
      .into_iter()
      .filter(|answering| answering.room == room)
      .map(|answering| (answering, heard.clone()))
      .collect()
  }

  fn heard(&self, _agent: &str, _session: Option<&str>, room: i64) -> Vec<HeardMessage> {
    let heard = self.heard.lock().unwrap();

    if heard.0 == room { heard.1.clone() } else { Vec::new() }
  }

  fn room_lane_answering(&self, _agent: &str) -> bool {
    self.room_lane.load(std::sync::atomic::Ordering::SeqCst)
  }
}

/// The listening tool as a test sets it: what it hears, or the reason it does not, and every path it was handed.
pub struct StandInHearing {
  answer: Mutex<Option<Result<HearingHeard, String>>>,
  pub asked: Mutex<Vec<PathBuf>>,
}

impl StandInHearing {
  pub fn new() -> Self {
    Self {
      answer: Mutex::new(Some(Ok(HearingHeard {
        transcript: "a voice note".to_owned(),
        language: "en".to_owned(),
        seconds: Some(1.0),
      }))),
      asked: Mutex::default(),
    }
  }

  /// What the next recording is heard as.
  pub fn saying(&self, transcript: &str, seconds: Option<f64>) {
    *self.answer.lock().unwrap() = Some(Ok(HearingHeard {
      transcript: transcript.to_owned(),
      language: "en".to_owned(),
      seconds,
    }));
  }

  /// The next recording it cannot hear, and why.
  pub fn failing(&self, why: &str) {
    *self.answer.lock().unwrap() = Some(Err(why.to_owned()));
  }

  /// Every recording path it was handed, in order.
  pub fn asked(&self) -> Vec<PathBuf> {
    self.asked.lock().unwrap().clone()
  }
}

impl Hearing for StandInHearing {
  fn transcribe<'a>(&'a self, path: &'a Path) -> BoxFuture<'a, Answer<HearingHeard>> {
    self.asked.lock().unwrap().push(path.to_path_buf());

    let answer = self.answer.lock().unwrap().clone();

    Box::pin(async move {
      match answer {
        Some(Ok(heard)) => Ok(heard),
        Some(Err(why)) => Err(PortFailure::Transport {
          url: "http://tool-host/tool-calls".to_owned(),
          why,
        }),
        None => Err(PortFailure::Transport {
          url: "http://tool-host/tool-calls".to_owned(),
          why: "the stand-in hearing was given no answer".to_owned(),
        }),
      }
    })
  }
}

/// The declared holders, each answering what a test sets for its address and keeping every address asked.
#[derive(Default)]
pub struct StandInHolders {
  pub held: Mutex<HashMap<String, Vec<Holding>>>,
  pub asked: Mutex<Vec<(String, i64)>>,
}

impl StandInHolders {
  /// The holder at `address` keeping `held` of every room it is asked about.
  pub fn holds(&self, address: &str, held: Vec<Holding>) {
    self.held.lock().unwrap().insert(address.to_owned(), held);
  }
}

impl Holders for StandInHolders {
  fn holdings<'a>(&'a self, address: &'a str, room: i64) -> BoxFuture<'a, Answer<Vec<Holding>>> {
    self.asked.lock().unwrap().push((address.to_owned(), room));
    let held = self.held.lock().unwrap().get(address).cloned().unwrap_or_default();

    Box::pin(async move { Ok(held) })
  }
}

/// The units told of a moved room, each telling taken and kept but where a test has the unit refuse it, and the
/// rows a test has the units told of none hold.
#[derive(Default)]
pub struct StandInFollowers {
  pub told: Mutex<Vec<(String, MovedRoom)>>,
  pub refusing: Mutex<Vec<String>>,
  pub elsewhere: Mutex<Vec<HeldBy>>,
}

impl Followers for StandInFollowers {
  fn units(&self) -> Vec<String> {
    vec!["unit-a".to_owned(), "unit-b".to_owned()]
  }

  fn tell<'a>(&'a self, unit: &'a str, room: &'a MovedRoom) -> BoxFuture<'a, Answer<MovedRows>> {
    let refused = self.refusing.lock().unwrap().iter().any(|one| one == unit);

    if !refused {
      self.told.lock().unwrap().push((unit.to_owned(), room.clone()));
    }

    Box::pin(async move {
      match refused {
        true => Err(PortFailure::Answered {
          url: unit.to_owned(),
          status: 409,
          answer: None,
        }),
        false => Ok(MovedRows::default()),
      }
    })
  }
}

impl Elsewhere for StandInFollowers {
  fn held(&self, _room: i64) -> BoxFuture<'_, Result<Vec<HeldBy>, String>> {
    let held = self.elsewhere.lock().unwrap().clone();

    Box::pin(async move { Ok(held) })
  }
}

/// The filler of `receiver/touch`, keeping what the receiver registered and reported.
pub struct StandInTouch {
  pub registered: Mutex<Vec<(String, String)>>,
  pub targets: Mutex<Vec<(String, Target)>>,
}

impl StandInTouch {
  pub fn new() -> Self {
    Self {
      registered: Mutex::default(),
      targets: Mutex::default(),
    }
  }
}

impl Touch for StandInTouch {
  fn register<'a>(&'a self, consumer: &'a str, hook_url: &'a str) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async {
      self.registered.lock().unwrap().push((consumer.to_owned(), hook_url.to_owned()));

      Ok(())
    })
  }

  fn target<'a>(
    &'a self,
    _consumer: &'a str,
    target: &'a str,
    declared: &'a Target,
  ) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async {
      self.targets.lock().unwrap().push((target.to_owned(), declared.clone()));

      Ok(())
    })
  }
}
