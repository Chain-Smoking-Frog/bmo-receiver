//! A stand-in for the agency's sessions (docs/boundary-api.md, 「The agency」): a session started for every asking,
//! its state, the `session.changed` events of every send it carries on its event stream, with whatever else a test
//! publishes there, and an empty run log. A send it is told to hold stands working after it started until the test
//! lets it go, so words can come into the room while it works, and one it is told to name late stands unnamed until
//! the test names it; a send ends answered, or as the test set it to end.

use std::collections::VecDeque;
use std::sync::Mutex;

use futures_util::future::BoxFuture;
use receiver_ports::agency::{
  Delivery, Event, Events, Output, RunLine, Scope, SendAsk, Session, SessionState,
};
use receiver_ports::http::{Answer, WireError};
use serde_json::json;
use tokio::sync::{Notify, broadcast};

/// What a send does beside answering.
type Act = Box<dyn Fn(&SendAsk) + Send + Sync>;

/// The session every send goes on: every start and send it was asked, the answer each send ends with, and the
/// sends it holds working.
pub struct StandInSession {
  pub id: String,
  pub answer: String,
  pub starts: Mutex<Vec<Scope>>,
  /// Each start's scope with the room whose settings it named.
  pub settings_rooms: Mutex<Vec<(Scope, Option<i64>)>>,
  /// The agent each start named, in order.
  pub started_for: Mutex<Vec<String>>,
  pub sends: Mutex<Vec<SendAsk>>,
  events: broadcast::Sender<Event>,
  // The ends its runs came to, which the agency keeps for a follower that missed one.
  ends: Mutex<Vec<Event>>,
  // How many sends, from the first, stand working until let go; and the letting go.
  holding: Mutex<usize>,
  let_go: Notify,
  working: Mutex<bool>,
  // What every send's end says beside its session, where a test sets it: its answer otherwise.
  ending: Mutex<Option<serde_json::Value>>,
  // The answers the sends give in their order, ahead of `answer`, where a test scripts them.
  script: Mutex<VecDeque<String>>,
  // The sends, counted from 1, that stand working until let go, where a test names some.
  held_sends: Mutex<Vec<usize>>,
  // Why the session's prefix changed, as its state names it, where a test sets it.
  prefix_change: Mutex<Option<String>>,
  // Whether its state says the agency opened it without the handoff it was owed.
  handoff_lost: Mutex<bool>,
  handoff_skipped: Mutex<bool>,
  // Why the agency owes a replacement of its own, as its state names it, where a test sets it.
  replacement_owed: Mutex<Option<String>>,
  // The generation its state names: none until a test sets one.
  generation: Mutex<serde_json::Value>,
  // The provider and model its state names.
  provider: Mutex<String>,
  model: Mutex<String>,
  // The tokens its state says it carries, of a window of 200,000, and whether its program carries its own fold.
  carried: Mutex<i64>,
  folds_itself: Mutex<bool>,
  // What a send does beside answering, where a test sets it: a handoff written, as a session with a file tool
  // writes it.
  acting: Mutex<Option<Act>>,
  // The lines its runs' log holds, where a test writes some.
  pub logged: Mutex<Vec<RunLine>>,
  // Whether the situation update's send is answered and kept out of the test's list of prompts.
  hide_situation: Mutex<bool>,
  // The words a send's prompt holds for the session to refuse it, as an agency that cannot carry it answers.
  refusing: Mutex<Option<String>>,
  // The words a send's prompt holds that have it refused once, as a session not ready to take one answers.
  pub unready: Mutex<Option<String>>,
  // The words a send's prompt holds that end it as a run whose program died.
  failing: Mutex<Option<String>>,
  // Whether a send asked while another works is refused as the agency refuses a session in a send, and how many
  // were refused so.
  busy: Mutex<bool>,
  refused: Mutex<usize>,
  // Where a send that answers a room's words says its answer, as an agent's own round says it with its `say` tool: the
  // receiver, the agent and the road its sends are asked on. Where none is set, no answer is said.
  says: Mutex<Option<(bmo_receiver::receiver::Receiver, String, String)>>,
  // The sends, counted from 1, that say their answer though no chat line stands in their prompt, as a send of a
  // quiet instruction the room hears does.
  says_sends: Mutex<Vec<usize>>,
  // Each send it carried, by its number: whether it stands working yet and its end once it came, as the agency's
  // store is what its output read answers from.
  runs: Mutex<std::collections::BTreeMap<i64, (bool, Option<serde_json::Value>)>>,
  talks: Mutex<std::collections::HashSet<String>>,
  failing_at: Mutex<Option<String>>,
}

impl StandInSession {
  pub fn new(id: &str, answer: &str) -> Self {
    StandInSession {
      id: id.to_owned(),
      answer: answer.to_owned(),
      starts: Mutex::default(),
      settings_rooms: Mutex::default(),
      started_for: Mutex::default(),
      sends: Mutex::default(),
      events: broadcast::channel(64).0,
      ends: Mutex::default(),
      holding: Mutex::new(0),
      let_go: Notify::new(),
      working: Mutex::new(false),
      ending: Mutex::default(),
      script: Mutex::default(),
      held_sends: Mutex::default(),
      prefix_change: Mutex::default(),
      handoff_lost: Mutex::default(),
      handoff_skipped: Mutex::default(),
      model: Mutex::new("model-a".to_owned()),
      replacement_owed: Mutex::default(),
      generation: Mutex::new(json!(null)),
      logged: Mutex::default(),
      provider: Mutex::new("provider-a".to_owned()),
      carried: Mutex::new(1000),
      folds_itself: Mutex::new(false),
      acting: Mutex::default(),
      hide_situation: Mutex::new(true),
      refusing: Mutex::default(),
      unready: Mutex::default(),
      failing: Mutex::default(),
      busy: Mutex::default(),
      refused: Mutex::default(),
      says: Mutex::default(),
      says_sends: Mutex::default(),
      runs: Mutex::default(),
      talks: Mutex::default(),
      failing_at: Mutex::default(),
    }
  }

  /// What the agency's output read answers for the send counted `run`: running while it works, ended once it
  /// ended, nothing where no such send was ever carried.
  pub fn read(&self, run: i64) -> Option<Output> {
    let (working, end) = self.runs.lock().unwrap().get(&run).cloned()?;
    let text = end
      .and_then(|end| end.get("answer").and_then(|one| one.as_str()).map(str::to_owned))
      .unwrap_or_default();

    Some(Output {
      run: format!("run-{run}"),
      running: working,
      text,
      waiting: None,
    })
  }

  /// The output of the newest send this session carried, where it carried any.
  pub fn output(&self) -> Option<Output> {
    let last = *self.runs.lock().unwrap().keys().last()?;

    self.read(last)
  }

  /// A send asked while another works is refused 409 `session-busy`, as the agency refuses a session in a run.
  pub fn busy(self) -> Self {
    *self.busy.lock().unwrap() = true;
    self
  }

  /// How many sends were refused because another worked.
  pub fn refused(&self) -> usize {
    *self.refused.lock().unwrap()
  }

  /// A send whose prompt holds `words` is refused, kept out of `prompts`.
  pub fn refusing(self, words: &str) -> Self {
    *self.refusing.lock().unwrap() = Some(words.to_owned());
    self
  }

  /// A send whose prompt holds `words` ends failed, as a run whose program died; every other answers as it would.
  pub fn failing(self, words: &str) -> Self {
    *self.failing.lock().unwrap() = Some(words.to_owned());
    self
  }

  /// From now on every send's end says this beside its session, and its answer where none is named.
  pub fn end_as(&self, ending: Option<serde_json::Value>) {
    *self.ending.lock().unwrap() = ending;
  }

  /// The situation update's send answers its default and stays out of `prompts`, so a test about a round reads
  /// the same sends it did.
  pub fn hiding_situations(self) -> Self {
    *self.hide_situation.lock().unwrap() = true;
    self
  }

  /// The situation update's send is shown and answered from the script, for a test about that send.
  pub fn showing_situations(self) -> Self {
    *self.hide_situation.lock().unwrap() = false;
    self
  }

  /// Its state names this reason for a changed prefix from now on.
  pub fn prefix_changed(&self, why: &str) {
    *self.prefix_change.lock().unwrap() = Some(why.to_owned());
  }

  /// Its state says, from now on, whether the agency opened it without the handoff it was owed.
  pub fn handoff_lost(&self, lost: bool) {
    *self.handoff_lost.lock().unwrap() = lost;
  }

  /// Its state says, from now on, whether that handoff was left unasked on purpose.
  pub fn handoff_skipped(&self, skipped: bool) {
    *self.handoff_skipped.lock().unwrap() = skipped;
  }

  /// Its state names this model from now on.
  pub fn now_on_model(&self, model: &str) {
    *self.model.lock().unwrap() = model.to_owned();
  }

  /// Its state names no replacement the agency owes from now on.
  pub fn replacement_made(&self) {
    *self.replacement_owed.lock().unwrap() = None;
  }

  /// Its state names this reason for a replacement the agency owes from now on.
  pub fn replacement_owed(&self, why: &str) {
    *self.replacement_owed.lock().unwrap() = Some(why.to_owned());
  }

  /// Its state says it is past every fold share from now on, and whether its program carries its own fold.
  pub fn full(self, folds_itself: bool) -> Self {
    *self.carried.lock().unwrap() = 190_000;
    *self.folds_itself.lock().unwrap() = folds_itself;
    self
  }

  /// Its state names this provider from now on.
  pub fn on_provider(self, provider: &str) -> Self {
    *self.provider.lock().unwrap() = provider.to_owned();
    self
  }

  /// Its state names this generation from now on, or none, on a session already standing.
  pub fn now_at(&self, generation: Option<i64>) {
    *self.generation.lock().unwrap() = generation.map_or(json!(null), |generation| json!(generation));
  }

  /// Its state names this generation from now on.
  pub fn at_generation(self, generation: i64) -> Self {
    *self.generation.lock().unwrap() = json!(generation);
    self
  }

  /// Every send does this as it works, before it ends.
  pub fn acting(self, act: impl Fn(&SendAsk) + Send + Sync + 'static) -> Self {
    *self.acting.lock().unwrap() = Some(Box::new(act));
    self
  }

  /// The sends answer these in their order, then `answer`.
  pub fn answering(self, answers: &[&str]) -> Self {
    *self.script.lock().unwrap() = answers.iter().map(|answer| (*answer).to_owned()).collect();
    self
  }

  /// The send numbered `run`, counted from 1, stands working once it started, until `let_go`.
  pub fn holding_send(self, run: usize) -> Self {
    self.holding_sends(&[run])
  }

  /// Each send numbered in `runs`, counted from 1, stands working once it started, until `let_go`.
  pub fn holding_sends(self, runs: &[usize]) -> Self {
    *self.held_sends.lock().unwrap() = runs.to_vec();
    self
  }

  /// The first send stands working once it started, until `let_go`.
  pub fn holding_the_first(self) -> Self {
    *self.holding.lock().unwrap() = 1;
    self
  }

  /// Every send ends saying `ending` beside its session, in place of its answer.
  pub fn ending_with(self, ending: serde_json::Value) -> Self {
    *self.ending.lock().unwrap() = Some(ending);
    self
  }

  /// How many streams read its events now.
  pub fn listeners(&self) -> usize {
    self.events.receiver_count()
  }

  /// A send that answers a room's words (its prompt holds a chat line) says its answer into that room, as the
  /// agent `agent`'s own round does with its `say` tool on road `via`; a send of quiet instructions says nothing.
  pub fn says_through(&self, receiver: bmo_receiver::receiver::Receiver, agent: &str, via: &str) {
    *self.says.lock().unwrap() = Some((receiver, agent.to_owned(), via.to_owned()));
  }

  /// The send standing working ends.
  pub fn let_go(&self) {
    self.let_go.notify_one();
  }

  /// Whether a send has started and not yet ended.
  pub fn working(&self) -> bool {
    *self.working.lock().unwrap()
  }

  /// Every send's prompt, in the order they were carried.
  pub fn prompts(&self) -> Vec<String> {
    self.sends.lock().unwrap().iter().map(|send| send.prompt.clone()).collect()
  }

  /// The messages each send it was sent answers, in order.
  pub fn answered(&self) -> Vec<Vec<i64>> {
    self.sends.lock().unwrap().iter().map(|send| send.answers.clone()).collect()
  }

  /// The room each send it was sent answers, in order; None for a send naming no room.
  pub fn rooms(&self) -> Vec<Option<i64>> {
    self
      .sends
      .lock()
      .unwrap()
      .iter()
      .map(|send| send.room.as_ref().map(|room| room.chat_id))
      .collect()
  }

  /// The ends kept, which carry no event number and so stand only past no mark.
  pub fn kept_ends(&self) -> Vec<Event> {
    self.ends.lock().unwrap().clone()
  }

  /// An event published on its stream.
  pub fn told(&self, kind: &str, data: serde_json::Value) {
    let _ = self.events.send(Event {
      kind: kind.to_owned(),
      data,
      ..Event::default()
    });
  }

  /// Every send into a session whose id holds `part` ends failed from now on.
  pub fn failing_at(self, part: &str) -> Self {
    *self.failing_at.lock().unwrap() = Some(part.to_owned());
    self
  }

  /// The session and the prompt of every send, in order.
  pub fn carried(&self) -> Vec<(String, String)> {
    self
      .sends
      .lock()
      .unwrap()
      .iter()
      .map(|send| (send.session.clone(), send.prompt.clone()))
      .collect()
  }

  pub fn start(&self, agent: &str, scope: Scope) -> BoxFuture<'_, Answer<Session>> {
    // A live talk has a session of its own, which is resumed once a send has gone into it.
    let (id, resumed) = match scope {
      Scope::LiveTalk { room } => {
        let id = format!("{agent}@live-{room}");
        let resumed = self.talks.lock().unwrap().contains(&id);

        (id, resumed)
      }
      _ => (self.id.clone(), false),
    };

    self.starts.lock().unwrap().push(scope);
    self.started_for.lock().unwrap().push(agent.to_owned());

    let session = Session {
      id,
      agent: agent.to_owned(),
      scope,
      resumed,
    };

    Box::pin(async move { Ok(session) })
  }

  pub fn state(&self) -> BoxFuture<'_, Answer<SessionState>> {
    let state = SessionState {
      session: self.id.clone(),
      provider: Some(self.provider.lock().unwrap().clone()),
      model: Some(self.model.lock().unwrap().clone()),
      place: json!(null),
      generation: self.generation.lock().unwrap().clone(),
      context: json!({ "carried": *self.carried.lock().unwrap(), "window": 200000 }),
      fold_ratio: None,
      folds_itself: *self.folds_itself.lock().unwrap(),
      supervisor: None,
      role: None,
      prefix_change_reason: self.prefix_change.lock().unwrap().clone(),
      handoff_lost: *self.handoff_lost.lock().unwrap(),
      handoff_skipped: *self.handoff_skipped.lock().unwrap(),
      replacement_owed: self.replacement_owed.lock().unwrap().clone(),
    };

    Box::pin(async move { Ok(state) })
  }

  pub fn events(&self) -> BoxFuture<'_, Answer<Events>> {
    let heard = self.events.subscribe();
    let stream = futures_util::stream::unfold(heard, |mut heard| async move {
      loop {
        match heard.recv().await {
          Ok(event) => return Some((Ok(event), heard)),
          Err(broadcast::error::RecvError::Lagged(_)) => continue,
          Err(broadcast::error::RecvError::Closed) => return None,
        }
      }
    });

    Box::pin(async move { Ok(Box::pin(stream) as Events) })
  }

  pub fn send<'a>(&'a self, send: &'a SendAsk) -> BoxFuture<'a, Answer<Delivery>> {
    Box::pin(async move {
      if *self.busy.lock().unwrap() && *self.working.lock().unwrap() {
        *self.refused.lock().unwrap() += 1;

        return Err(receiver_ports::PortFailure::Answered {
          url: format!("http://agency.invalid/sessions/{}/messages", self.id),
          status: 409,
          answer: Some(WireError {
            code: "session-busy".to_owned(),
            error: format!("{} is in a run", self.id),
          }),
        });
      }

      if self
        .refusing
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|words| send.prompt.contains(words.as_str()))
      {
        return Err(receiver_ports::PortFailure::Answered {
          url: format!("http://agency.invalid/sessions/{}/messages", self.id),
          status: 503,
          answer: None,
        });
      }

      if self
        .unready
        .lock()
        .unwrap()
        .take_if(|words| send.prompt.contains(words.as_str()))
        .is_some()
      {
        return Err(receiver_ports::PortFailure::Answered {
          url: format!("http://agency.invalid/sessions/{}/messages", self.id),
          status: 422,
          answer: Some(WireError {
            code: "backend-refused".to_owned(),
            error: "the session was not started".to_owned(),
          }),
        });
      }

      let hidden = *self.hide_situation.lock().unwrap() && send.prompt.contains("]: situation note, room ");
      let number = {
        let mut sends = self.sends.lock().unwrap();

        if hidden {
          sends.len()
        } else {
          sends.push(send.clone());
          sends.len()
        }
      };
      let holds = if hidden {
        false
      } else {
        let mut holding = self.holding.lock().unwrap();
        let holds = *holding > 0 || self.held_sends.lock().unwrap().contains(&number);

        *holding = holding.saturating_sub(1);
        holds
      };
      let answer = if hidden {
        String::new()
      } else {
        self.script.lock().unwrap().pop_front().unwrap_or_else(|| self.answer.clone())
      };

      let run = format!("run-{number}");

      *self.working.lock().unwrap() = true;

      if !hidden {
        self.runs.lock().unwrap().insert(number as i64, (true, None));
      }

      self.talks.lock().unwrap().insert(send.session.clone());
      self.told("session.changed", json!({ "session": send.session, "run": run, "at": 0 }));

      if holds {
        self.let_go.notified().await;
      }

      if let Some(act) = self.acting.lock().unwrap().as_ref() {
        act(send);
      }

      let says = self.says.lock().unwrap().clone();

      if let (Some((receiver, agent, via)), Some(room)) = (says, send.room.as_ref())
        && !hidden
        && !answer.is_empty()
        && (send.prompt.lines().any(|line| line.starts_with("[chat:"))
          || self.says_sends.lock().unwrap().contains(&number))
      {
        let said = agent_says(&receiver, &agent, room.chat_id, &via, &answer).await;

        assert!(said.get("refusal").is_none(), "the send's say was refused: {said}");
      }

      let fails = self
        .failing
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|words| send.prompt.contains(words.as_str()));
      let fails = fails
        || self
          .failing_at
          .lock()
          .unwrap()
          .as_ref()
          .is_some_and(|part| send.session.contains(part.as_str()));
      let mut ended = if fails {
        json!({ "outcome": "failed", "reason": "the program died" })
      } else {
        self
          .ending
          .lock()
          .unwrap()
          .clone()
          .unwrap_or_else(|| json!({ "outcome": "answered", "answer": answer }))
      };

      ended["run"] = json!(run);
      ended["delivery"] = ended.get("delivery").cloned().unwrap_or_else(|| json!("taken"));
      let told = json!({ "session": send.session, "run": run, "at": 0, "end": ended });

      // Kept before the run reads ended, as the agency publishes an end before it says the run is over.
      self.ends.lock().unwrap().push(Event {
        kind: "session.changed".to_owned(),
        data: told.clone(),
        ..Event::default()
      });
      *self.working.lock().unwrap() = false;

      // The hidden sends answer under the next carried send's number, so they stand in the read store under
      // none of them; what the probe can come to read is a carried send's own standing only.
      if !hidden && let Some(standing) = self.runs.lock().unwrap().get_mut(&(number as i64)) {
        *standing = (false, Some(ended.clone()));
      }

      self.told("session.changed", told);

      Ok(Delivery::Delivered)
    })
  }

  pub fn run_log(&self) -> BoxFuture<'_, Answer<Vec<RunLine>>> {
    let logged = self.logged.lock().unwrap().clone();

    Box::pin(async move { Ok(logged) })
  }
}

/// Kept for the tests that once set a chain of instruction stages: no stage runs any more.
pub async fn set_chain(_db: &sea_orm::DatabaseConnection, _chain: &[&str]) {}

/// No stage follows a send: its own answer is the message.
pub async fn no_stages(_db: &sea_orm::DatabaseConnection) {}

/// What a session with a file tool does with the handoff instruction: `note` written to the file it names.
pub fn writing_handoff(note: &'static str) -> impl Fn(&SendAsk) + Send + Sync + 'static {
  move |send: &SendAsk| {
    if let Some(path) = handoff_path(&send.prompt) {
      std::fs::write(path, note).unwrap();
    }
  }
}

/// The file a handoff instruction names, where the prompt is one.
pub fn handoff_path(prompt: &str) -> Option<String> {
  prompt
    .lines()
    .filter(|line| line.contains("/handoffs/") && line.trim_end().ends_with(".md"))
    .find_map(|line| line.find('/').map(|at| line[at..].trim_end().to_owned()))
}

/// The words of the system's own session line a prompt opens on, where it opens on one.
pub fn session_words(prompt: &str) -> Option<&str> {
  let first = prompt.lines().next()?;

  first.strip_prefix("[session][time:")?.split_once("]: ").map(|(_, words)| words)
}

/// What a session does in a send that answers a room: it says `text` into `room` with its `say` tool, as the
/// agent's own round asks it on road `via`, and what the receiver answered. The send is working while it is said;
/// an answer that is not said goes nowhere.
pub async fn agent_says(
  receiver: &bmo_receiver::receiver::Receiver,
  agent: &str,
  room: i64,
  via: &str,
  text: &str,
) -> serde_json::Value {
  use axum::body::{Body, to_bytes};
  use axum::extract::Request;
  use room_calls::sends::{Act, Asked, Asker, SayInput};
  use tower::ServiceExt;

  const TOKEN: &str = "the-token";

  let asker = Asker {
    room: Some(room),
    via: Some(via.to_owned()),
    agent_name: Some(agent.to_owned()),
    by: Some(format!("chat:{room}")),
    ..Asker::default()
  };
  let act = Act::Say(SayInput {
    chat: None,
    via: None,
    text: text.to_owned(),
    reply: false,
    reply_to: None,
    as_is: vec![],
  });
  let request = Request::post("/sends")
    .header("authorization", format!("Bearer {TOKEN}"))
    .body(Body::from(serde_json::to_string(&Asked { asker, act }).unwrap()))
    .unwrap();
  let answer = bmo_receiver::routes::routes(receiver.clone(), TOKEN).oneshot(request).await.unwrap();

  assert_eq!(answer.status(), axum::http::StatusCode::OK);
  serde_json::from_slice(&to_bytes(answer.into_body(), usize::MAX).await.unwrap()).unwrap()
}
