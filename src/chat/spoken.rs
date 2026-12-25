//! An answer said aloud (docs/voiced-notices.md, 「An answer said aloud」): an agent's round asks with `speak` that
//! its own words go out as a voice note in the agent's own voice. The voice engine speaks them as a briefing of the
//! kind `speech`, the agent speaking as itself, which a listener showing the speaker plays, and the note goes out
//! on the room's road with the words beside it, the same send every other `say` of the round makes.

use std::time::Duration;

use receiver_codes::SendRefusal;
use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::voice_briefing::VOICE_BRIEFING;
use receiver_ports::http::PortFailure;
use receiver_ports::speech::{Briefing, BriefingAlert, NewBriefing, NewConversion};
use room_calls::output_language::{Language, foreign};
use room_calls::sends::{AlertMark, SpeakInput};

use super::alerts::{Words, planned};
use super::briefing::voice_of;
use super::output_language::spoken_code;
use crate::form::{outgoing, strip_prompt_scaffolding};
use crate::receiver::Receiver;

/// The kind of briefing an answer said aloud is: the agent speaking as itself in a room.
pub const SPEECH: &str = "speech";

/// The engine's code for spoken words its check refuses.
const UNCONVERTED_RUN: &str = "unconverted-run";

/// The code of a speech whose engine is not named, is not reached or gives no answer that can be read.
const UNREACHABLE: &str = "unreachable";

/// The code of a speech the engine took and then failed to make.
const SPEAKING_FAILED: &str = "speaking-failed";

/// The code of a speech that did not end within the policy's bound.
const SPEECH_SLOW: &str = "speech-slow";

/// How a round's answer goes out said aloud: the emotion it is said with, where the round named one, the spoken
/// words the caller wrote after the mechanical conversion, which stood to the engine's check when the call was made,
/// where the agent's voice is held to a language, that language and the words said `instead` of written words that are
/// not in it, and the notification sounds its agent marked it with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spoken {
  pub emotion: Option<String>,
  pub words: Option<String>,
  pub language: Option<Language>,
  pub instead: Option<String>,
  pub alerts: Vec<AlertMark>,
}

/// An answer's speech as the engine made it: the briefing that spoke it and its sound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Voiced {
  pub briefing: i64,
  pub sound: Vec<u8>,
}

/// Why a speech was not said: the sentence for the journal and the code a talk's screens are told, none where the
/// speech was stopped or the agent has no voice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsaid {
  pub code: Option<String>,
  pub why: String,
}

impl Unsaid {
  fn coded(code: &str, why: String) -> Self {
    Self {
      code: Some(code.to_owned()),
      why,
    }
  }

  // The engine's own code where it refused with one.
  fn called(failure: &PortFailure, why: String) -> Self {
    Self::coded(failure.code().unwrap_or(UNREACHABLE), why)
  }

  fn unnamed_engine() -> Self {
    Self::coded(UNREACHABLE, "no voice engine is named".to_owned())
  }
}

// The emotion named, where it names one: a word of the set an answer is said with, or the refusal naming the set.
fn emotion_of(input: &SpeakInput) -> Result<Option<String>, String> {
  let Some(named) = input.emotion.as_deref().map(str::trim).filter(|named| !named.is_empty()) else {
    return Ok(None);
  };

  if CHAT_ROUND.voice.knows(named) {
    return Ok(Some(named.to_owned()));
  }

  Err(
    SendRefusal::SpeakEmotion {
      emotion: named.to_owned(),
      emotions: CHAT_ROUND.voice.emotions.join(", "),
    }
    .to_string(),
  )
}

// The spoken words the call carries, put to the engine's check against the written words as the briefing will carry
// them: none where the call gave none, or the sentence saying why the words cannot be said.
async fn words_of(
  receiver: &Receiver,
  input: &SpeakInput,
  language: Option<Language>,
) -> Result<Option<String>, String> {
  let Some(given) = input.spoken.as_deref().map(str::trim).filter(|given| !given.is_empty()) else {
    return Ok(None);
  };
  let engine = receiver
    .units()
    .speech_engine()
    .await
    .ok_or_else(|| SendRefusal::SpeakNoEngine.to_string())?;
  let text = outgoing(&strip_prompt_scaffolding(&input.text));
  let asked = NewConversion {
    language: spoken_code(language, &text),
    text,
    spoken: given.to_owned(),
  };

  match engine.convert(&asked).await {
    Ok(_) => Ok(Some(given.to_owned())),
    Err(PortFailure::Answered {
      answer: Some(answer),
      ..
    }) if answer.code == UNCONVERTED_RUN => Err(
      SendRefusal::SpeakUnconverted {
        found: answer.error,
      }
      .to_string(),
    ),
    Err(why) => Err(format!("the voice engine did not check the spoken words: {why}")),
  }
}

/// `speak` asked in the agent's own round: how its words go out said aloud, or the one sentence saying why they
/// cannot — an emotion outside the set, no voice engine named, no voice of the agent's own, or spoken words the
/// engine's check refuses, or words not in `language`, the agent's voice language. The road's voice verb is asked of
/// it by the send itself.
pub async fn said_aloud(
  receiver: &Receiver,
  agent: &str,
  input: &SpeakInput,
  language: Option<Language>,
) -> Result<Spoken, String> {
  let emotion = emotion_of(input)?;

  if receiver.units().speech_engine().await.is_none() {
    return Err(SendRefusal::SpeakNoEngine.to_string());
  }

  if voice_of(receiver, agent).await.is_none() {
    return Err(
      SendRefusal::SpeakVoiceless {
        agent: agent.to_owned(),
      }
      .to_string(),
    );
  }

  let other = language.and_then(|held| Some((held, foreign(held, &input.text, &input.as_is)?)));
  let (words, instead) = match other {
    Some((held, sentence)) => (None, Some(instead_of(input, held, sentence)?)),
    None => (words_of(receiver, input, language).await?, None),
  };

  Ok(Spoken {
    emotion,
    words,
    language,
    instead,
    alerts: input.alerts.clone(),
  })
}

// The words said instead of written words that are not in the voice language: the spoken words the call carries, in
// that language, which no check holds against the written ones.
fn instead_of(input: &SpeakInput, language: Language, sentence: String) -> Result<String, String> {
  let code = language.code().to_owned();
  let Some(given) = input.spoken.as_deref().map(str::trim).filter(|given| !given.is_empty()) else {
    return Err(
      SendRefusal::SpeakOtherLanguage {
        language: code,
        sentence,
      }
      .to_string(),
    );
  };

  match foreign(language, given, &input.as_is) {
    None => Ok(outgoing(&strip_prompt_scaffolding(given))),
    Some(sentence) => Err(
      SendRefusal::SpokenLanguage {
        language: code,
        sentence,
      }
      .to_string(),
    ),
  }
}

// The speech service that says an agent's words in a live talk, with the talk's account: none where the room holds
// no talk of the agent's or its registration names no live voice.
async fn live_service(receiver: &Receiver, agent: &str, chat_id: i64) -> Option<(i64, i64)> {
  let account = receiver.live_talks().account_in(chat_id, agent)?;
  let agents = receiver.agents().await.ok()?;
  let registered = agents.agents.iter().find(|one| one.name == agent)?;
  let service = registered.row.get("liveVoice").and_then(serde_json::Value::as_i64)?;

  Some((service, account))
}

// Whether words said in the room are heard in a live talk: one held open there, whichever agent it is with, or one
// whose web may still come back to it.
fn said_live(receiver: &Receiver, chat_id: i64) -> bool {
  receiver.live_talks().held_in(chat_id) || receiver.talk_lanes().awaited(chat_id)
}

// The sounds the words are heard with, as the engine takes them; a mark let go is told in the journal.
fn sounded(chat_id: i64, words: Words, marks: &[AlertMark], live: bool) -> Vec<BriefingAlert> {
  let plan = planned(words, marks, live);

  for mark in &plan.misplaced {
    eprintln!("chat {chat_id}: a `{}` sound has no sentence to be heard before", mark.sound.name());
  }

  let sounds = plan.sounds.into_iter().map(|sound| BriefingAlert {
    sound: sound.alert.name().to_owned(),
    at: sound.at,
  });

  sounds.collect()
}

/// The answer's words handed to the engine as a `speech` of the room in the agent's own voice, which it takes at
/// once; why not where there is no engine, no voice or it refused. The key names one outgoing line, so only a try
/// of that line again takes the same speech.
pub async fn taken(
  receiver: &Receiver,
  agent: &str,
  chat_id: i64,
  text: &str,
  spoken: &Spoken,
  key: Option<String>,
) -> Result<Briefing, Unsaid> {
  let engine = receiver.units().speech_engine().await.ok_or_else(Unsaid::unnamed_engine)?;
  let voice = voice_of(receiver, agent).await.ok_or_else(|| Unsaid {
    code: None,
    why: format!("{agent} has no voice"),
  })?;
  let service = live_service(receiver, agent, chat_id).await;
  let text = spoken.instead.as_deref().unwrap_or(text);
  // A registered service's sound is its own, and the engine joins none into it.
  let alerts = if service.is_none() && receiver.sounds_alerts_for(agent) {
    let words = spoken.words.as_deref().map_or(Words::Written(text), Words::Spoken);

    sounded(chat_id, words, &spoken.alerts, said_live(receiver, chat_id))
  } else {
    vec![]
  };

  engine
    .brief(&NewBriefing {
      voice_name: voice,
      text: text.to_owned(),
      spoken: spoken.words.clone(),
      language: spoken_code(spoken.language, text),
      chat_id,
      message_id: None,
      kind: SPEECH.to_owned(),
      title: None,
      emotion: spoken.emotion.clone(),
      plays: true,
      key,
      asked_by: agent.to_owned(),
      service: service.map(|(id, _)| id),
      service_account: service.map(|(_, account)| account),
      alerts,
    })
    .await
    .map_err(|why| Unsaid::called(&why, format!("the voice engine did not take the speech: {why}")))
}

/// A taken speech's sound once it is done, or why there is none: a failure of the engine, or a speech that did not
/// end within the policy's bound, which is stopped.
pub async fn made(receiver: &Receiver, chat_id: i64, taken: Briefing) -> Result<Voiced, Unsaid> {
  let engine = receiver.units().speech_engine().await.ok_or_else(Unsaid::unnamed_engine)?;
  let every = Duration::from_millis(VOICE_BRIEFING.speech_read_every_ms);
  let within = receiver.speech_within();
  let started = tokio::time::Instant::now();
  let mut standing = taken;

  loop {
    match standing.state.as_str() {
      "done" => break,
      "failed" | "stopped" => {
        return Err(Unsaid {
          code: (standing.state == "failed").then(|| SPEAKING_FAILED.to_owned()),
          why: format!("speech {} {} in the voice engine", standing.id, standing.state),
        });
      }
      _ if started.elapsed() >= within => {
        if let Err(why) = engine.stop_in(chat_id, SPEECH).await {
          eprintln!("chat {chat_id}: speech {} was not stopped: {why}", standing.id);
        }

        return Err(Unsaid::coded(
          SPEECH_SLOW,
          format!("speech {} did not end within {} seconds", standing.id, within.as_secs()),
        ));
      }
      _ => {}
    }

    tokio::time::sleep(every).await;
    standing = engine
      .briefing(standing.id)
      .await
      .map_err(|why| Unsaid::called(&why, format!("speech {} could not be read: {why}", standing.id)))?;
  }

  let sound = engine.sound(standing.id).await.map_err(|why| {
    Unsaid::called(&why, format!("the sound of speech {} could not be fetched: {why}", standing.id))
  })?;

  Ok(Voiced {
    briefing: standing.id,
    sound,
  })
}

/// The speech told the line it went out as, so the line carries its own voice; a failure is the journal's alone,
/// since the note is in the room either way.
pub async fn name_line(receiver: &Receiver, chat_id: i64, briefing: i64, message_id: i64) {
  let Some(engine) = receiver.units().speech_engine().await else {
    return;
  };

  if let Err(why) = engine.name_line(briefing, message_id).await {
    eprintln!("chat {chat_id}: speech {briefing} was not told its line {message_id}: {why}");
  }
}
