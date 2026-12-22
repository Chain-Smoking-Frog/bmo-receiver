//! The stand-in for the voice engine.

use super::*;

/// One learning the stand-in voice engine was asked: the key, the talk, the utterances and the consent.
pub type Learned = (String, String, Vec<u64>, Option<String>);

/// The voice engine, keeping every briefing it was handed and answering a line's briefings from them, each in the
/// state the test gives it, else in the state the test sets for all; a stop ends every briefing of its kind not yet
/// ended, once the stops the test makes fail have failed. A briefing is taken only once the test lets go of `taking`.
pub struct StandInVoice {
  /// What it hears in every recording, none where it cannot be reached.
  pub hearing: Mutex<Option<receiver_ports::voice::Heard>>,
  /// Every recording it was handed to hear and the language named for it, in order.
  pub recordings: Mutex<Vec<(Vec<u8>, Option<String>)>>,
  /// The talk each recording was heard under, in the order heard.
  pub talks: Mutex<Vec<Option<String>>>,
  /// The speech service each recording named, in the order heard.
  pub services: Mutex<Vec<Option<Service>>>,
  /// Set by a test, every hearing is refused with it.
  pub unheard: Mutex<Option<PortFailure>>,
  /// Every learning asked, in order.
  pub learnings: Mutex<Vec<Learned>>,
  /// The prints it keeps, each by its key as the seconds it holds and when its person consented.
  pub prints: Mutex<BTreeMap<String, (f64, i64)>>,
  /// Every correction asked, in order, as the words heard and those meant.
  pub corrections: Mutex<Vec<(String, String)>>,
  /// Set by a test, a learning of more than one utterance is refused as one the talk let go.
  pub letting_go: AtomicBool,
  pub briefed: Mutex<Vec<NewBriefing>>,
  /// Every line put to the engine's check, in order.
  pub converted: Mutex<Vec<NewConversion>>,
  /// The sentence the engine's check refuses with, where the test has it refuse.
  pub refusing: Mutex<Option<String>>,
  pub state: Mutex<String>,
  /// The state of each briefing the test or a stop gave one of its own, by its id.
  pub states: Mutex<BTreeMap<i64, String>>,
  /// Held by a test, every briefing handed over waits for it to be let go before it is taken.
  pub taking: tokio::sync::RwLock<()>,
  /// How many briefings were handed over, taken or still waiting on `taking`.
  pub handed: AtomicUsize,
  /// How many stops still fail before one is taken.
  pub failing_stops: Mutex<usize>,
  /// Every stop asked, in order, each with whether it was taken.
  pub stops: Mutex<Vec<bool>>,
  /// Every line named, as the briefing and the message it went out as.
  pub lines: Mutex<Vec<(i64, i64)>>,
}

/// The sound the stand-in engine answers for a done briefing: the start of an Ogg stream and the briefing's id.
pub fn stand_in_sound(briefing_id: i64) -> Vec<u8> {
  format!("OggS briefing {briefing_id}").into_bytes()
}

impl StandInVoice {
  pub fn new() -> Self {
    Self {
      hearing: Mutex::default(),
      recordings: Mutex::default(),
      talks: Mutex::default(),
      services: Mutex::default(),
      unheard: Mutex::default(),
      learnings: Mutex::default(),
      corrections: Mutex::default(),
      letting_go: AtomicBool::default(),
      prints: Mutex::default(),
      briefed: Mutex::default(),
      converted: Mutex::default(),
      refusing: Mutex::default(),
      state: Mutex::new("waiting".to_owned()),
      states: Mutex::default(),
      taking: tokio::sync::RwLock::default(),
      handed: AtomicUsize::default(),
      failing_stops: Mutex::default(),
      stops: Mutex::default(),
      lines: Mutex::default(),
    }
  }

  /// Every line named, as the briefing and the message it went out as.
  pub fn lines(&self) -> Vec<(i64, i64)> {
    self.lines.lock().unwrap().clone()
  }

  /// Every line put to the engine's check, in order.
  pub fn converted(&self) -> Vec<NewConversion> {
    self.converted.lock().unwrap().clone()
  }

  /// Every briefing taken, in order.
  pub fn briefed(&self) -> Vec<NewBriefing> {
    self.briefed.lock().unwrap().clone()
  }

  /// Where the briefing `id` stands: its own state where it has one, else the state set for all.
  pub fn state_of(&self, id: i64) -> String {
    let own = self.states.lock().unwrap().get(&id).cloned();

    own.unwrap_or_else(|| self.state.lock().unwrap().clone())
  }

  /// Every stop asked, in order, each with whether it was taken.
  pub fn stops(&self) -> Vec<bool> {
    self.stops.lock().unwrap().clone()
  }
}

impl VoiceEngine for StandInVoice {
  fn correct_hearing<'a>(&'a self, heard: &'a str, meant: &'a str) -> BoxFuture<'a, Answer<()>> {
    self.corrections.lock().unwrap().push((heard.to_owned(), meant.to_owned()));

    Box::pin(async { Ok(()) })
  }

  fn hear<'a>(
    &'a self,
    wav: Vec<u8>,
    language: Option<&'a str>,
    talk: Option<&'a str>,
    service: Option<Service>,
  ) -> BoxFuture<'a, Answer<receiver_ports::voice::Heard>> {
    self.recordings.lock().unwrap().push((wav, language.map(str::to_owned)));
    self.talks.lock().unwrap().push(talk.map(str::to_owned));

    self.services.lock().unwrap().push(service);

    let heard = self.hearing.lock().unwrap().clone();
    let unheard = self.unheard.lock().unwrap().clone();

    Box::pin(async move {
      if let Some(refusal) = unheard {
        return Err(refusal);
      }

      heard.ok_or_else(|| PortFailure::Transport {
        url: "http://voice/hearings".to_owned(),
        why: "the stand-in engine hears nothing".to_owned(),
      })
    })
  }

  fn learn<'a>(
    &'a self,
    key: &'a str,
    talk: &'a str,
    utterances: &'a [u64],
    consent: Option<&'a str>,
  ) -> BoxFuture<'a, Answer<()>> {
    self.learnings.lock().unwrap().push((
      key.to_owned(),
      talk.to_owned(),
      utterances.to_vec(),
      consent.map(str::to_owned),
    ));

    let gone = utterances.len() > 1 && self.letting_go.load(Ordering::SeqCst);

    Box::pin(async move {
      if !gone {
        return Ok(());
      }

      Err(PortFailure::Answered {
        url: "http://voice/voiceprints".to_owned(),
        status: 404,
        answer: Some(WireError {
          code: "not-found".to_owned(),
          error: "the talk keeps no such utterance".to_owned(),
        }),
      })
    })
  }

  fn print<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Answer<Option<Print>>> {
    let print = self.prints.lock().unwrap().get(key).map(|&(seconds, consented_at)| Print {
      seconds,
      consented_at,
    });

    Box::pin(async move { Ok(print) })
  }

  fn delete_print<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Answer<()>> {
    self.prints.lock().unwrap().remove(key);

    Box::pin(async { Ok(()) })
  }

  fn convert<'a>(&'a self, conversion: &'a NewConversion) -> BoxFuture<'a, Answer<Conversion>> {
    Box::pin(async move {
      self.converted.lock().unwrap().push(conversion.clone());

      match self.refusing.lock().unwrap().clone() {
        Some(sentence) => Err(PortFailure::Answered {
          url: "http://voice/spoken-conversions".to_owned(),
          status: 422,
          answer: Some(WireError {
            code: "unconverted-run".to_owned(),
            error: sentence,
          }),
        }),
        None => Ok(Conversion {
          spoken: conversion.spoken.clone(),
        }),
      }
    })
  }

  fn brief<'a>(&'a self, briefing: &'a NewBriefing) -> BoxFuture<'a, Answer<Briefing>> {
    Box::pin(async move {
      self.handed.fetch_add(1, Ordering::SeqCst);

      let _taking = self.taking.read().await;
      let mut briefed = self.briefed.lock().unwrap();

      // A key it has taken before answers with that briefing, as the engine does.
      let taken = briefing
        .key
        .as_ref()
        .and_then(|key| briefed.iter().position(|one| one.key.as_ref() == Some(key)));
      let at = taken.unwrap_or_else(|| {
        briefed.push(briefing.clone());
        briefed.len() - 1
      });
      let id = at as i64 + 1;

      Ok(Briefing {
        id,
        kind: briefed[at].kind.clone(),
        state: "waiting".to_owned(),
        synthesis_id: Some(id),
      })
    })
  }

  fn of_line<'a>(
    &'a self,
    chat_id: i64,
    message_id: i64,
    kind: &'a str,
  ) -> BoxFuture<'a, Answer<Vec<Briefing>>> {
    Box::pin(async move {
      let briefed = self.briefed().into_iter();

      Ok(
        briefed
          .enumerate()
          .rev()
          .filter(|(_, one)| {
            one.chat_id == chat_id && one.message_id == Some(message_id) && one.kind == kind
          })
          .map(|(at, one)| Briefing {
            id: at as i64 + 1,
            kind: one.kind,
            state: self.state_of(at as i64 + 1),
            synthesis_id: Some(at as i64 + 1),
          })
          .collect(),
      )
    })
  }

  fn stop_kind<'a>(&'a self, kind: &'a str) -> BoxFuture<'a, Answer<Vec<Briefing>>> {
    Box::pin(async move {
      let mut failing = self.failing_stops.lock().unwrap();

      if *failing > 0 {
        *failing -= 1;
        self.stops.lock().unwrap().push(false);

        return Err(PortFailure::Transport {
          url: "http://voice/briefings/stop".to_owned(),
          why: "the stand-in engine fails this stop".to_owned(),
        });
      }

      drop(failing);
      self.stops.lock().unwrap().push(true);

      let stopped: Vec<Briefing> = self
        .briefed()
        .into_iter()
        .enumerate()
        .map(|(at, one)| Briefing {
          id: at as i64 + 1,
          kind: one.kind,
          state: self.state_of(at as i64 + 1),
          synthesis_id: Some(at as i64 + 1),
        })
        .filter(|one| one.kind == kind && ["waiting", "speaking"].contains(&one.state.as_str()))
        .map(|one| Briefing {
          state: "stopped".to_owned(),
          ..one
        })
        .collect();
      let mut states = self.states.lock().unwrap();

      for one in &stopped {
        states.insert(one.id, one.state.clone());
      }

      Ok(stopped)
    })
  }

  fn stop_in<'a>(&'a self, chat_id: i64, kind: &'a str) -> BoxFuture<'a, Answer<Vec<Briefing>>> {
    Box::pin(async move {
      self.stops.lock().unwrap().push(true);

      let stopped: Vec<Briefing> = self
        .briefed()
        .into_iter()
        .enumerate()
        .filter(|(at, one)| {
          one.chat_id == chat_id
            && one.kind == kind
            && ["waiting", "speaking"].contains(&self.state_of(*at as i64 + 1).as_str())
        })
        .map(|(at, one)| Briefing {
          id: at as i64 + 1,
          kind: one.kind,
          state: "stopped".to_owned(),
          synthesis_id: Some(at as i64 + 1),
        })
        .collect();
      let mut states = self.states.lock().unwrap();

      for one in &stopped {
        states.insert(one.id, one.state.clone());
      }

      Ok(stopped)
    })
  }

  fn briefing(&self, briefing_id: i64) -> BoxFuture<'_, Answer<Briefing>> {
    Box::pin(async move {
      let kind = self
        .briefed()
        .get(briefing_id as usize - 1)
        .map(|one| one.kind.clone())
        .unwrap_or_default();

      Ok(Briefing {
        id: briefing_id,
        kind,
        state: self.state_of(briefing_id),
        synthesis_id: Some(briefing_id),
      })
    })
  }

  fn sound(&self, briefing_id: i64) -> BoxFuture<'_, Answer<Vec<u8>>> {
    Box::pin(async move { Ok(stand_in_sound(briefing_id)) })
  }

  fn name_line(&self, briefing_id: i64, message_id: i64) -> BoxFuture<'_, Answer<Briefing>> {
    Box::pin(async move {
      self.lines.lock().unwrap().push((briefing_id, message_id));

      self.briefing(briefing_id).await
    })
  }
}
