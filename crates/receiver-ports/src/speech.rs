//! The voice engine's port: a briefing taken in and read, its sound fetched and its line named, the briefings a line
//! holds looked up, and the briefings of one kind stopped, in every room or in one, a voice print learned, read and
//! deleted (`docs/boundary-api.md`, 「The speech slot」; the voice's
//! `docs/boundary-api.md`, 「Briefings」). Bodies are camelCase, behind the bearer token the configuration holds for
//! it.

use futures_util::future::BoxFuture;
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};

use crate::http::{Answer, Caller, Peer};

/// A notification sound joined into a line's own sound: the name the voice gives it, and how many characters (Unicode
/// scalar values) of the words said stand before the ones it is heard before, counted in `spoken` where it is given
/// and in `text` otherwise.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BriefingAlert {
  pub sound: String,
  pub at: usize,
}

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
  /// The language the line is said in; the one the engine reads off the words where absent.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub language: Option<String>,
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
  /// The registered speech service that says the line, and the account it says it for.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub service: Option<i64>,
  #[serde(skip)]
  pub service_account: Option<i64>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub alerts: Vec<BriefingAlert>,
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
  /// The number of this voice within a live talk, which stays once it is named.
  #[serde(default)]
  pub number: Option<i64>,
  /// Whether no more is to be told of who the voice is.
  #[serde(default)]
  pub settled: bool,
  /// Whether the recording is sure enough to be added to its person's print.
  #[serde(default)]
  pub sure: bool,
}

/// A line and the spoken words a caller would have for it, put to the engine's check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewConversion {
  pub text: String,
  pub spoken: String,
  /// The language the line is said in; the one the engine reads off the words where absent.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub language: Option<String>,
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
  /// What it speaks; none on a briefing the engine did not speak.
  #[serde(default)]
  pub text: Option<String>,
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
pub trait SpeechEngine: Send + Sync {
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
pub struct HttpSpeech {
  caller: Caller,
}

impl HttpSpeech {
  pub fn new(peer: &Peer) -> Self {
    Self::with_caller(Caller::new(peer))
  }

  pub fn with_caller(caller: Caller) -> Self {
    Self { caller }
  }
}

impl SpeechEngine for HttpSpeech {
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

  fn convert<'a>(&'a self, conversion: &'a NewConversion) -> BoxFuture<'a, Answer<Conversion>> {
    Box::pin(async move { self.caller.post(&["spoken-conversions"], conversion).await })
  }

  fn brief<'a>(&'a self, briefing: &'a NewBriefing) -> BoxFuture<'a, Answer<Briefing>> {
    Box::pin(async move {
      let headers: Vec<_> = briefing
        .service_account
        .map(|account| ("owner-key", account.to_string()))
        .into_iter()
        .collect();

      self.caller.post_headed(&["briefings"], briefing, &headers).await
    })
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
