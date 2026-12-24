//! The stand-in for the brain.

use super::*;

/// The brain stand-in's number for every agent's one brain.
pub const BRAIN: i64 = 9;

/// The brain as a test sets it: every agent's brain is `BRAIN`, and every fold reported is kept, by the brain and
/// the session key.
pub struct StandInBrain {
  pub folds: Mutex<Vec<(i64, String)>>,
  pub joins: Mutex<Vec<Vec<String>>>,
  /// Every voice link written: the agent, the person's key, the print's key and the fact.
  pub voice_links: Mutex<Vec<(String, String, String, String)>>,
  /// Every voice link ended: the agent and the print's key.
  pub voice_unlinks: Mutex<Vec<(String, String)>>,
  /// Every name written for a person first heard by voice: the person's key and the name.
  pub voice_names: Mutex<Vec<(String, String)>>,
  /// Every signal taken, in order.
  pub signals: Mutex<Vec<Signal>>,
  /// Whether no signal is taken, as while the brain is down.
  pub down: AtomicBool,
}

impl StandInBrain {
  pub fn new() -> Self {
    Self {
      folds: Mutex::default(),
      joins: Mutex::default(),
      voice_links: Mutex::default(),
      voice_names: Mutex::default(),
      voice_unlinks: Mutex::default(),
      signals: Mutex::default(),
      down: AtomicBool::new(false),
    }
  }

  /// Every join of a person's keys told since the last call, in order, the keys after the first sorted.
  pub fn joins(&self) -> Vec<Vec<String>> {
    let mut joins = std::mem::take(&mut *self.joins.lock().unwrap());

    joins.iter_mut().for_each(|keys| keys[1..].sort());
    joins
  }

  /// Every fold reported, in order.
  pub fn folds(&self) -> Vec<(i64, String)> {
    self.folds.lock().unwrap().clone()
  }
}

impl BrainUnit for StandInBrain {
  fn link_voice<'a>(
    &'a self,
    agent: &'a str,
    person: &'a str,
    print_key: &'a str,
    text: &'a str,
  ) -> BoxFuture<'a, Answer<()>> {
    self.voice_links.lock().unwrap().push((
      agent.to_owned(),
      person.to_owned(),
      print_key.to_owned(),
      text.to_owned(),
    ));

    Box::pin(async { Ok(()) })
  }

  fn unlink_voice<'a>(&'a self, agent: &'a str, print_key: &'a str) -> BoxFuture<'a, Answer<()>> {
    self.voice_unlinks.lock().unwrap().push((agent.to_owned(), print_key.to_owned()));

    Box::pin(async { Ok(()) })
  }

  fn name_person<'a>(
    &'a self,
    _agent: &'a str,
    person: &'a str,
    _print_key: &'a str,
    name: &'a str,
  ) -> BoxFuture<'a, Answer<()>> {
    self.voice_names.lock().unwrap().push((person.to_owned(), name.to_owned()));

    Box::pin(async { Ok(()) })
  }

  fn fold<'a>(&'a self, _agent: &'a str, session_key: &'a str) -> BoxFuture<'a, Answer<Option<i64>>> {
    self.folds.lock().unwrap().push((BRAIN, session_key.to_owned()));

    Box::pin(async { Ok(Some(0)) })
  }

  fn signal<'a>(&'a self, signal: &'a Signal) -> BoxFuture<'a, Answer<()>> {
    if self.down.load(Ordering::SeqCst) {
      let why = PortFailure::Unreachable {
        url: "/signals".to_owned(),
        why: "the brain does not listen".to_owned(),
      };

      return Box::pin(async { Err(why) });
    }

    self.signals.lock().unwrap().push(signal.clone());

    Box::pin(async { Ok(()) })
  }

  fn join_person<'a>(&'a self, keys: &'a [String]) -> BoxFuture<'a, Answer<Joined>> {
    self.joins.lock().unwrap().push(keys.to_vec());

    Box::pin(async { Ok(Joined::default()) })
  }
}
