//! An answer said aloud (docs/voiced-notices.md, 「An answer said aloud」): an agent's round asks with `speak` that
//! its own words go out as a voice note in the agent's own voice. The voice engine speaks them as a briefing of the
//! kind `speech`, the agent speaking as itself, which a listener showing the speaker plays, and the note goes out
//! on the room's road with the words beside it, the same send every other `say` of the round makes.

use std::time::Duration;

use receiver_codes::SendRefusal;
use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::voice_briefing::VOICE_BRIEFING;
use receiver_ports::http::PortFailure;
use receiver_ports::voice::{Briefing, NewBriefing, NewConversion};
use room_calls::sends::SpeakInput;

use super::briefing::voice_of;
use crate::form::{outgoing, strip_prompt_scaffolding};
use crate::receiver::Receiver;

/// The kind of briefing an answer said aloud is: the agent speaking as itself in a room.
pub const SPEECH: &str = "speech";

/// The engine's code for spoken words its check refuses.
const UNCONVERTED_RUN: &str = "unconverted-run";

/// How a round's answer goes out said aloud: the emotion it is said with, where the round named one, and the spoken
/// words the caller wrote after the mechanical conversion, which stood to the engine's check when the call was made.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spoken {
  pub emotion: Option<String>,
  pub words: Option<String>,
}

/// An answer's speech as the engine made it: the briefing that spoke it and its sound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Voiced {
  pub briefing: i64,
  pub sound: Vec<u8>,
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
async fn words_of(receiver: &Receiver, input: &SpeakInput) -> Result<Option<String>, String> {
  let Some(given) = input.spoken.as_deref().map(str::trim).filter(|given| !given.is_empty()) else {
    return Ok(None);
  };
  let engine = receiver.units().voice.clone().ok_or_else(|| SendRefusal::SpeakNoEngine.to_string())?;
  let asked = NewConversion {
    text: outgoing(&strip_prompt_scaffolding(&input.text)),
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
/// engine's check refuses. The road's voice verb is asked of it by the send itself.
pub async fn said_aloud(receiver: &Receiver, agent: &str, input: &SpeakInput) -> Result<Spoken, String> {
  let emotion = emotion_of(input)?;

  if receiver.units().voice.is_none() {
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

  let words = words_of(receiver, input).await?;

  Ok(Spoken { emotion, words })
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
) -> Result<Briefing, String> {
  let engine = receiver.units().voice.clone().ok_or_else(|| "no voice engine is named".to_owned())?;
  let voice = voice_of(receiver, agent).await.ok_or_else(|| format!("{agent} has no voice"))?;
  let service = live_service(receiver, agent, chat_id).await;

  engine
    .brief(&NewBriefing {
      voice_name: voice,
      text: text.to_owned(),
      spoken: spoken.words.clone(),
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
    })
    .await
    .map_err(|why| format!("the voice engine did not take the speech: {why}"))
}

/// A taken speech's sound once it is done, or why there is none: a failure of the engine, or a speech that did not
/// end within the policy's bound, which is stopped.
pub async fn made(receiver: &Receiver, chat_id: i64, taken: Briefing) -> Result<Voiced, String> {
  let engine = receiver.units().voice.clone().ok_or_else(|| "no voice engine is named".to_owned())?;
  let every = Duration::from_millis(VOICE_BRIEFING.speech_read_every_ms);
  let within = Duration::from_millis(VOICE_BRIEFING.speech_within_ms);
  let started = tokio::time::Instant::now();
  let mut standing = taken;

  loop {
    match standing.state.as_str() {
      "done" => break,
      "failed" | "stopped" => {
        return Err(format!("speech {} {} in the voice engine", standing.id, standing.state));
      }
      _ if started.elapsed() >= within => {
        if let Err(why) = engine.stop_in(chat_id, SPEECH).await {
          eprintln!("chat {chat_id}: speech {} was not stopped: {why}", standing.id);
        }

        return Err(format!("speech {} did not end within {} seconds", standing.id, within.as_secs()));
      }
      _ => {}
    }

    tokio::time::sleep(every).await;
    standing = engine
      .briefing(standing.id)
      .await
      .map_err(|why| format!("speech {} could not be read: {why}", standing.id))?;
  }

  let sound = engine
    .sound(standing.id)
    .await
    .map_err(|why| format!("the sound of speech {} could not be fetched: {why}", standing.id))?;

  Ok(Voiced {
    briefing: standing.id,
    sound,
  })
}

/// The speech told the line it went out as, so the line carries its own voice; a failure is the journal's alone,
/// since the note is in the room either way.
pub async fn name_line(receiver: &Receiver, chat_id: i64, briefing: i64, message_id: i64) {
  let Some(engine) = receiver.units().voice.clone() else {
    return;
  };

  if let Err(why) = engine.name_line(briefing, message_id).await {
    eprintln!("chat {chat_id}: speech {briefing} was not told its line {message_id}: {why}");
  }
}
