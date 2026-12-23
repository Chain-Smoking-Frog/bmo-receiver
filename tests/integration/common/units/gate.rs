//! The stand-in for the gate.

use super::*;

/// One index asked of the gate: the room, the session and agent it was asked for, and the room's audience.
pub type IndexAsked = (i64, Option<String>, Option<String>, Audience);

/// The gate: every judgement written is kept, every attach of a round's judgements asked is kept, each the room,
/// the message and the round's start, and every copy of gate options asked is kept, each the agent it is for and
/// the agent copied from.
#[derive(Default)]
pub struct StandInGate {
  pub judged: Mutex<Vec<Judgement>>,
  pub attached: Mutex<Vec<(i64, i64, i64)>>,
  pub copied: Mutex<Vec<(String, String)>>,
  /// The index the gate serves, by room, and the session and agent each was asked for; none served where empty.
  pub index: Mutex<BTreeMap<i64, Vec<IndexGroup>>>,
  pub indexed: Mutex<Vec<IndexAsked>>,
  /// What a translation reads every original as; the gate answers none where none is set.
  pub reading: Mutex<Option<String>>,
  /// Every translation asked, as the language and the originals.
  pub translated: Mutex<Vec<(String, Vec<String>)>>,
}

impl Gate for StandInGate {
  fn translate<'a>(
    &'a self,
    language: &'a str,
    originals: &'a [String],
  ) -> BoxFuture<'a, Answer<Vec<Reading>>> {
    self.translated.lock().unwrap().push((language.to_owned(), originals.to_vec()));

    let reading = self.reading.lock().unwrap().clone();

    Box::pin(async move { Ok(reading.into_iter().map(|text| Reading { text, whole: true }).collect()) })
  }

  fn index<'a>(
    &'a self,
    room: i64,
    session: Option<&'a str>,
    agent: Option<&'a str>,
    audience: Audience,
  ) -> BoxFuture<'a, Answer<Option<Vec<IndexGroup>>>> {
    Box::pin(async move {
      let index = self.index.lock().unwrap();

      if index.is_empty() {
        return Ok(None);
      }

      self.indexed.lock().unwrap().push((
        room,
        session.map(str::to_owned),
        agent.map(str::to_owned),
        audience,
      ));

      Ok(Some(index.get(&room).cloned().unwrap_or_default()))
    })
  }

  fn judge<'a>(&'a self, judgement: &'a Judgement) -> BoxFuture<'a, Answer<()>> {
    self.judged.lock().unwrap().push(judgement.clone());

    Box::pin(async { Ok(()) })
  }

  fn attach<'a>(&'a self, chat: i64, message: i64, since: i64) -> BoxFuture<'a, Answer<()>> {
    self.attached.lock().unwrap().push((chat, message, since));

    Box::pin(async { Ok(()) })
  }

  fn copy_options<'a>(&'a self, agent: &'a str, from: &'a str) -> BoxFuture<'a, Answer<()>> {
    self.copied.lock().unwrap().push((agent.to_owned(), from.to_owned()));

    Box::pin(async { Ok(()) })
  }
}
