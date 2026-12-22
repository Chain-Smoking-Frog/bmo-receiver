//! The voice engine's port: a briefing taken in and read, its sound fetched and its line named, the briefings a line
//! holds looked up, and the briefings of one kind stopped, in every room or in one, a voice print learned, read and
//! deleted, and a misheard word's correction recorded (`docs/boundary-api.md`, 「The voice engine」; the voice's
//! `docs/boundary-api.md`, 「Briefings」). Bodies are camelCase, behind the bearer token the configuration holds for
//! it.

use futures_util::future::BoxFuture;
use reqwest::Method;
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};

use crate::http::{Answer, Caller, Peer};

/// A line to speak for a room, as the engine takes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewBriefing {
  pub voice_name: String,
  pub text: String,
  /// The words the voice says, as the caller wrote them after the conversion; the engine's mechanical conversion of
  /// `text` where absent.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub spoken: Option<String>,
  pub chat_id: i64,
  pub message_id: Option<i64>,
  /// `summary`, `full` or `speech`.
  pub kind: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub title: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub emotion: Option<String>,
  pub plays: bool,
  /// The caller's own name for the line, so a second ask of the same line answers the first briefing.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key: Option<String>,
  /// The agent whose line it speaks, kept with the line as given.
  pub asked_by: String,
}

/// A speech service registered with the engine, and the account whose turn it hears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Service {
  pub id: i64,
  pub account: i64,
}

/// What the engine heard in a sound.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Heard {
  /// Empty where no speech was heard.
  #[serde(default)]
  pub text: String,
  #[serde(default)]
  pub seconds: Option<f64>,
  /// What the hearing took, as the engine says it.
  #[serde(default)]
  pub timings: serde_json::Value,
  /// Who spoke, where the hearing named a talk and the engine could tell.
  #[serde(default)]
  pub speaker: Option<Speaker>,
}

/// Who spoke in a recording, as the engine judged it. It names a key and never a person.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Speaker {
  /// The key a registered person's voice print was kept under; none for a voice not recognised or not judged.
  #[serde(default)]
  pub key: Option<String>,
  /// The number, from 1, of an unrecognised voice within the talk.
  #[serde(default)]
  pub unknown: Option<i64>,
  /// How many different voices the talk has heard so far.
  #[serde(default)]
  pub voices: i64,
  /// The number the recording is learned by (`learn`); none where it was not judged.
  #[serde(default)]
  pub utterance: Option<u64>,
  /// The best score against the registered people; none where nobody is registered or it was not judged.
  #[serde(default)]
  pub score: Option<f32>,
}

/// A line and the spoken words a caller would have for it, put to the engine's check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewConversion {
  pub text: String,
  pub spoken: String,
}

/// What the engine's conversion answers for a line whose spoken words stand to its check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversion {
  /// The words the voice would be handed.
  pub spoken: String,
}

/// A briefing as the receiver reads it: its id, its kind and where it stands, and the synthesis that speaks it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Briefing {
  pub id: i64,
  pub kind: String,
  /// `waiting`, `speaking`, `done`, `failed` or `stopped`.
  pub state: String,
  #[serde(default)]
  pub synthesis_id: Option<i64>,
}

/// What the engine says of a voice print it keeps.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Print {
  /// How much speech the print holds.
  pub seconds: f64,
  /// When its person consented, in epoch milliseconds.
  pub consented_at: i64,
}

#[derive(Serialize)]
struct Learning<'a> {
  talk: &'a str,
  utterances: &'a [u64],
  #[serde(skip_serializing_if = "Option::is_none")]
  consent: Option<&'a str>,
}

#[derive(Serialize)]
struct Correction<'a> {
  meant: &'a str,
}

/// A briefing's line, named or let go.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Line {
  message_id: Option<i64>,
}

#[derive(Deserialize)]
struct Page {
  items: Vec<Briefing>,
}

// Which briefings a stop ends: those of one kind, in one room or in every room where it names none.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Stop<'a> {
  #[serde(skip_serializing_if = "Option::is_none")]
  chat_id: Option<i64>,
  kind: &'a str,
}

/// Every call the receiver makes on the voice engine.
pub trait VoiceEngine: Send + Sync {
  /// The words of one recording, a WAV, in the language of the code given, else in the one the engine detects. With a
  /// `talk`, an opaque name the caller gives the conversation, the engine also tells who spoke. With a `service`, the
  /// engine asks that service, as the account may use it, and refuses with a code where it cannot.
  fn hear<'a>(
    &'a self,
    wav: Vec<u8>,
    language: Option<&'a str>,
    talk: Option<&'a str>,
    service: Option<Service>,
  ) -> BoxFuture<'a, Answer<Heard>>;

  /// Utterances a talk heard taken into the print of `key`; a key with no print yet needs the version of the
  /// consent the person gave.
  fn learn<'a>(
    &'a self,
    key: &'a str,
    talk: &'a str,
    utterances: &'a [u64],
    consent: Option<&'a str>,
  ) -> BoxFuture<'a, Answer<()>>;

  /// The print kept under `key`; none where the engine keeps none it can use.
  fn print<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Answer<Option<Print>>>;

  /// The print under `key` deleted; a key with none is left as it is.
  fn delete_print<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Answer<()>>;

  /// The words `heard` kept as a mishearing of `meant`, which every later hearing writes instead.
  fn correct_hearing<'a>(&'a self, heard: &'a str, meant: &'a str) -> BoxFuture<'a, Answer<()>>;

  /// A line's spoken words put to the engine's check, answered 422 `unconverted-run` where they fail it. The engine
  /// asks no model and keeps nothing.
  fn convert<'a>(&'a self, conversion: &'a NewConversion) -> BoxFuture<'a, Answer<Conversion>>;

  /// A briefing taken in, answered at once.
  fn brief<'a>(&'a self, briefing: &'a NewBriefing) -> BoxFuture<'a, Answer<Briefing>>;

  /// The briefings of one kind a line holds, newest first.
  fn of_line<'a>(
    &'a self,
    chat_id: i64,
    message_id: i64,
    kind: &'a str,
  ) -> BoxFuture<'a, Answer<Vec<Briefing>>>;

  /// Every room's briefings of one kind that have not ended stopped at once, answered with the briefings it
  /// stopped.
  fn stop_kind<'a>(&'a self, kind: &'a str) -> BoxFuture<'a, Answer<Vec<Briefing>>>;

  /// One room's briefings of one kind that have not ended stopped at once, answered with the briefings it stopped.
  fn stop_in<'a>(&'a self, chat_id: i64, kind: &'a str) -> BoxFuture<'a, Answer<Vec<Briefing>>>;

  /// One briefing as it stands.
  fn briefing(&self, briefing_id: i64) -> BoxFuture<'_, Answer<Briefing>>;

  /// A done briefing's sound, OGG/Opus.
  fn sound(&self, briefing_id: i64) -> BoxFuture<'_, Answer<Vec<u8>>>;

  /// A briefing's line named, the message it went out as.
  fn name_line(&self, briefing_id: i64, message_id: i64) -> BoxFuture<'_, Answer<Briefing>>;
}

/// The voice engine over HTTP.
#[derive(Debug, Clone)]
pub struct HttpVoice {
  caller: Caller,
}

impl HttpVoice {
  pub fn new(peer: &Peer) -> Self {
    Self::with_caller(Caller::new(peer))
  }

  pub fn with_caller(caller: Caller) -> Self {
    Self { caller }
  }
}

impl VoiceEngine for HttpVoice {
  fn hear<'a>(
    &'a self,
    wav: Vec<u8>,
    language: Option<&'a str>,
    talk: Option<&'a str>,
    service: Option<Service>,
  ) -> BoxFuture<'a, Answer<Heard>> {
    Box::pin(async move {
      let query: Vec<(&str, String)> = language
        .map(|code| ("language", code.to_owned()))
        .into_iter()
        .chain(talk.map(|talk| ("talk", talk.to_owned())))
        .chain(service.map(|service| ("service", service.id.to_string())))
        .collect();
      let headers: Vec<_> =
        service.map(|service| ("owner-key", service.account.to_string())).into_iter().collect();

      self.caller.post_bytes(&["hearings"], &query, "audio/wav", wav, &headers).await
    })
  }

  fn learn<'a>(
    &'a self,
    key: &'a str,
    talk: &'a str,
    utterances: &'a [u64],
    consent: Option<&'a str>,
  ) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async move {
      let learning = Learning {
        talk,
        utterances,
        consent,
      };
      let _: IgnoredAny = self.caller.post(&["voiceprints", key, "learnings"], &learning).await?;

      Ok(())
    })
  }

  fn print<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Answer<Option<Print>>> {
    Box::pin(async move { self.caller.found(&["voiceprints", key], &[]).await })
  }

  fn delete_print<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async move {
      match self.caller.emptied(&["voiceprints", key], &[]).await {
        Err(failure) if failure.status() == Some(404) => Ok(()),
        deleted => deleted,
      }
    })
  }

  fn correct_hearing<'a>(&'a self, heard: &'a str, meant: &'a str) -> BoxFuture<'a, Answer<()>> {
    Box::pin(async move {
      let correction = Correction { meant };

      self.caller.done(Method::PUT, &["hearing-corrections", heard], &correction).await
    })
  }

  fn convert<'a>(&'a self, conversion: &'a NewConversion) -> BoxFuture<'a, Answer<Conversion>> {
    Box::pin(async move { self.caller.post(&["spoken-conversions"], conversion).await })
  }

  fn brief<'a>(&'a self, briefing: &'a NewBriefing) -> BoxFuture<'a, Answer<Briefing>> {
    Box::pin(async move { self.caller.post(&["briefings"], briefing).await })
  }

  fn of_line<'a>(
    &'a self,
    chat_id: i64,
    message_id: i64,
    kind: &'a str,
  ) -> BoxFuture<'a, Answer<Vec<Briefing>>> {
    Box::pin(async move {
      let query = [
        ("chatId", chat_id.to_string()),
        ("messageId", message_id.to_string()),
        ("kind", kind.to_owned()),
        ("limit", "10".to_owned()),
      ];
      let page: Page = self.caller.get(&["briefings"], &query).await?;

      Ok(page.items)
    })
  }

  fn stop_kind<'a>(&'a self, kind: &'a str) -> BoxFuture<'a, Answer<Vec<Briefing>>> {
    Box::pin(async move {
      let page: Page = self
        .caller
        .post(
          &["briefings", "stop"],
          &Stop {
            chat_id: None,
            kind,
          },
        )
        .await?;

      Ok(page.items)
    })
  }

  fn stop_in<'a>(&'a self, chat_id: i64, kind: &'a str) -> BoxFuture<'a, Answer<Vec<Briefing>>> {
    Box::pin(async move {
      let stop = Stop {
        chat_id: Some(chat_id),
        kind,
      };
      let page: Page = self.caller.post(&["briefings", "stop"], &stop).await?;

      Ok(page.items)
    })
  }

  fn briefing(&self, briefing_id: i64) -> BoxFuture<'_, Answer<Briefing>> {
    Box::pin(async move { self.caller.get(&["briefings", &briefing_id.to_string()], &[]).await })
  }

  fn sound(&self, briefing_id: i64) -> BoxFuture<'_, Answer<Vec<u8>>> {
    Box::pin(async move {
      let id = briefing_id.to_string();
      let url = self.caller.url(&["briefings", &id, "sound"])?.to_string();
      let answer = self.caller.open(&["briefings", &id, "sound"], &[]).await?;
      let bytes = answer.bytes().await.map_err(|why| crate::http::PortFailure::Transport {
        url,
        why: why.to_string(),
      })?;

      Ok(bytes.to_vec())
    })
  }

  fn name_line(&self, briefing_id: i64, message_id: i64) -> BoxFuture<'_, Answer<Briefing>> {
    Box::pin(async move {
      let line = Line {
        message_id: Some(message_id),
      };

      self.caller.post(&["briefings", &briefing_id.to_string(), "line"], &line).await
    })
  }
}
