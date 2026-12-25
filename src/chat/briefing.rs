//! The voice briefing (docs/voiced-notices.md, 「The voice briefing」): its two switches, the engine's summaries
//! stopped when the whole one is switched off, the voice an agent speaks in, a notice round's summary handed to the
//! voice engine, and a line's full reading made or answered as it stands there whichever way the switch stands. The
//! engine speaks and keeps every briefing; this decides when one is spoken.

use receiver_codes::{SendRefusal, VoiceFact, VoiceRefusal};
use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::fill_marks;
use receiver_ports::http::Answer;
use receiver_ports::speech::{Briefing, NewBriefing, SpeechEngine};

use room_calls::output_language::{Language, foreign};
use room_calls::sends::{Asker, BriefInput, BriefKind};

use super::handed;
use super::notices::{Voiced, queue_notice};
use super::output_language::{self, spoken_code, translated};
use crate::receiver::{Inbound, NotReceived, Receiver, hearing};
use crate::store::settings;

/// The setting the whole briefing is switched by, on unless it holds `off`.
pub const SWITCH: &str = "voice_briefing";

/// The setting whether a summary plays by itself is switched by, on unless it holds `off`.
pub const AUTOPLAY: &str = "voice_briefing_autoplay";

/// The kind of briefing spoken unasked, the only one the whole switch governs.
pub const SUMMARY: &str = "summary";

/// The kind of briefing a person asks for from a line, made whichever way the switch stands.
pub const FULL: &str = "full";

/// The kind the owner's line about the switch stands under, one waiting at a time.
const SWITCH_KIND: &str = "voice-briefing";

// How short a line's first sentence is for its second to be spoken with it.
const SHORT_OPENING: usize = 40;

/// Whether a switch is on: any value but `off`, and no row at all.
pub async fn on(receiver: &Receiver, key: &str) -> bool {
  settings::get(receiver.db(), key).await.ok().flatten().as_deref() != Some("off")
}

/// The two switches as they stand.
pub async fn switches(receiver: &Receiver) -> (bool, bool) {
  (on(receiver, SWITCH).await, on(receiver, AUTOPLAY).await)
}

/// One switch set; setting the whole briefing off stops every summary the engine holds, and moving it queues its
/// line for the owner's private chat, where a write that changes nothing says nothing.
pub async fn set(receiver: &Receiver, key: &str, value: bool) -> Result<(), NotReceived> {
  let was = on(receiver, key).await;

  settings::set(receiver.db(), key, if value { "on" } else { "off" }).await?;

  if key == SWITCH && !value {
    silence(receiver);
  }

  if key == SWITCH && was != value {
    let fact = if value { VoiceFact::BriefingOn } else { VoiceFact::BriefingOff };
    let notice = Voiced {
      fact: fact.to_string(),
      kind: Some(SWITCH_KIND.to_owned()),
      events: vec![],
      rides: false,
    };

    let what = "the voice briefing's switch";

    let rooms =
      crate::accounts::concerned_rooms(receiver, crate::accounts::Concerned::Administrator, what).await;

    for room in &rooms {
      queue_notice(receiver, *room, &notice).await?;
    }

    if !rooms.is_empty() {
      super::restart::kick(receiver);
    }
  }

  Ok(())
}

/// Every summary the engine holds that has not ended stopped, as the whole briefing switched off asks, and no full
/// reading a person asked for: asked now, and where the engine did not take the stop, asked again at the policy's
/// pace for as long as the switch stays off. Nothing waits on it, since a call to an engine that is down waits
/// until it listens.
pub fn silence(receiver: &Receiver) {
  let receiver = receiver.clone();

  tokio::spawn(async move {
    // The engine is read anew at each asking, so the asking ends once nothing fills the slot.
    while let Some(engine) = receiver.units().speech_engine().await {
      if stopped(engine.as_ref()).await {
        return;
      }

      tokio::time::sleep(receiver.voice_stop_pace()).await;

      if switched_back_on(&receiver).await {
        println!("voice briefing: switched on again, so its stop is asked no more");
        return;
      }
    }
  });
}

/// The engine asked once to stop every room's summaries; whether it did.
async fn stopped(engine: &dyn SpeechEngine) -> bool {
  match engine.stop_kind(SUMMARY).await {
    Ok(stopped) => {
      println!("voice briefing: switched off, {} summaries stopped", stopped.len());
      true
    }
    Err(why) => {
      eprintln!(
        "voice briefing: switched off, but the engine did not stop its summaries, asked again: {why}"
      );
      false
    }
  }
}

/// Whether the whole switch reads on again; a store that cannot be read leaves it off, so the stop is still asked.
async fn switched_back_on(receiver: &Receiver) -> bool {
  settings::get(receiver.db(), SWITCH)
    .await
    .is_ok_and(|value| value.as_deref() != Some("off"))
}

/// A summary handed to the engine while the whole switch stands on; none where it is off. One the engine took
/// while the switch was being set off is stopped with the rest, since the switch is read again once it is taken.
async fn hand_over_summary(
  receiver: &Receiver,
  engine: &dyn SpeechEngine,
  summary: &NewBriefing,
) -> Option<Answer<Briefing>> {
  if !on(receiver, SWITCH).await {
    return None;
  }

  let taken = engine.brief(summary).await;

  if taken.is_ok() && !on(receiver, SWITCH).await {
    silence(receiver);
  }

  Some(taken)
}

/// The voice an agent's lines are spoken in, the one its registration names; none where it names none.
pub async fn voice_of(receiver: &Receiver, agent: &str) -> Option<String> {
  let agents = receiver.agents().await.ok()?;
  let registered = agents.agents.iter().find(|one| one.name == agent)?;

  registered
    .row
    .get("voice")
    .and_then(serde_json::Value::as_str)
    .map(str::trim)
    .filter(|voice| !voice.is_empty())
    .map(str::to_owned)
}

// The label an agent is named by in a refusal.
async fn label_of(receiver: &Receiver, agent: &str) -> String {
  let agents = receiver.agents().await.ok();

  agents
    .and_then(|agents| agents.agents.into_iter().find(|one| one.name == agent))
    .and_then(|registered| registered.label)
    .filter(|label| !label.trim().is_empty())
    .unwrap_or_else(|| agent.to_owned())
}

/// The opening of a line, spoken for a notice round whose `brief` gave no summary: its first sentence, or its first
/// two where the first is short.
pub fn line_opening(text: &str) -> String {
  let mut sentences: Vec<String> = vec![];
  let mut current = String::new();
  let mut characters = text.chars().peekable();

  while let Some(character) = characters.next() {
    if character == '\n' {
      sentences.push(std::mem::take(&mut current));
      continue;
    }

    current.push(character);

    let ends = matches!(character, '.' | '?' | '!' | '…')
      && characters.peek().is_none_or(|next| next.is_whitespace());

    if ends {
      sentences.push(std::mem::take(&mut current));
    }
  }

  sentences.push(current);

  let sentences: Vec<&str> = sentences.iter().map(|one| one.trim()).filter(|one| !one.is_empty()).collect();
  let first = sentences.first().copied().unwrap_or_default();

  match sentences.get(1) {
    Some(second) if first.chars().count() < SHORT_OPENING => format!("{first} {second}"),
    _ => first.to_owned(),
  }
}

/// What a notice round's summary says: the emotion it is said with where one is known, its title where it has one,
/// and its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
  pub emotion: Option<String>,
  pub title: Option<String>,
  pub text: String,
}

/// A notice turn's summary handed to the voice engine: the summary the `brief` tool gave, or the line's opening
/// where the round ended without one. Whether it plays by itself is the second switch as it stands now. Words not in
/// the agent's briefing language are translated first, behind the round's end, and where that fails nothing is read.
pub async fn speak_summary(
  receiver: &Receiver,
  agent: &str,
  chat_id: i64,
  message_id: i64,
  line: &str,
  summary: Option<Summary>,
) {
  let Some(engine) = receiver.units().speech_engine().await else {
    return;
  };
  let Some(voice) = voice_of(receiver, agent).await else {
    return;
  };
  let Summary {
    emotion,
    title,
    text,
  } = summary.unwrap_or_else(|| Summary {
    emotion: None,
    title: None,
    text: line_opening(line),
  });

  if text.trim().is_empty() {
    return;
  }

  let language = output_language::of(receiver, agent).await.briefing;
  let foreign_in = |words: &str| language.is_some_and(|held| foreign(held, words, &[]).is_some());
  let untranslated = language.filter(|_| foreign_in(&text));
  let briefing = NewBriefing {
    voice_name: voice,
    language: language.map(|held| held.code().to_owned()),
    title: title.filter(|title| !foreign_in(title)),
    text,
    chat_id,
    message_id: Some(message_id),
    kind: SUMMARY.to_owned(),
    emotion,
    plays: on(receiver, AUTOPLAY).await,
    key: None,
    asked_by: agent.to_owned(),
    spoken: None,
    service: None,
    service_account: None,
    alerts: vec![],
  };

  let Some(language) = untranslated else {
    return summarised(receiver, engine.as_ref(), &briefing).await;
  };
  let receiver = receiver.clone();

  tokio::spawn(async move {
    match translated(&receiver, language, &briefing.text).await {
      Ok(text) => summarised(&receiver, engine.as_ref(), &NewBriefing { text, ..briefing }).await,
      Err(why) => eprintln!("notice round in {chat_id}: no summary is spoken: {why}"),
    }
  });
}

// A notice round's summary handed over, the journal told how it went.
async fn summarised(receiver: &Receiver, engine: &dyn SpeechEngine, briefing: &NewBriefing) {
  let chat_id = briefing.chat_id;

  match hand_over_summary(receiver, engine, briefing).await {
    Some(Ok(taken)) => println!("notice round in {chat_id}: summary taken as briefing {}", taken.id),
    Some(Err(why)) => eprintln!("notice round in {chat_id} could not be summarised: {why}"),
    None => {
      println!("notice round in {chat_id}: the voice briefing was switched off, so no summary is spoken")
    }
  }
}

// Whether a line's full reading in the engine still stands: not failed or stopped, and not in another language than
// the briefing language. One the engine keeps no words of is left standing.
fn stands(standing: &Briefing, language: Option<Language>) -> bool {
  !["failed", "stopped"].contains(&standing.state.as_str())
    && language
      .is_none_or(|held| standing.text.as_deref().is_none_or(|text| foreign(held, text, &[]).is_none()))
}

/// Whether a round of this agent may be summarised at all: the switch on, a voice engine named and the agent's
/// registration naming a voice.
pub async fn speaks(receiver: &Receiver, agent: &str) -> bool {
  receiver.units().speech_engine().await.is_some()
    && on(receiver, SWITCH).await
    && voice_of(receiver, agent).await.is_some()
}

/// Whether somebody spoke in a round's new messages (docs/voiced-notices.md, 「The summary of a notice round」):
/// neither an agent's line, which the row's agent or the handed line's stamp names, nor a line the service
/// itself put in the room, which stands under no sender (`docs/messages.md`, 「The archive」).
pub fn somebody_spoke(batch: &[Inbound], agents: &std::collections::HashSet<i64>) -> bool {
  batch.iter().any(|message| {
    message.sender_id.is_some() && message.agents_own != Some(true) && !agents.contains(&message.message_id)
  })
}

/// Where a line's full reading stands: being made, or ready to be heard, with the engine's briefing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
  pub ready: bool,
  /// The engine's briefing.
  pub briefing: Option<i64>,
}

/// Why a line's full reading was not launched: a voice refusal, or no agent's line at that place.
#[derive(Debug)]
pub enum Unread {
  Refused(VoiceRefusal),
  NoLine,
  Failed(NotReceived),
}

impl From<NotReceived> for Unread {
  fn from(why: NotReceived) -> Self {
    Self::Failed(why)
  }
}

// A line's words and the agent whose line it is: an archived line names its agent, and a line under the
// deployment's sender name is the configured agent's. None where the message is no line with words of its own.
async fn line_of(
  receiver: &Receiver,
  chat_id: i64,
  message_id: i64,
) -> Result<Option<(String, String)>, NotReceived> {
  let line = crate::one(
    receiver.db(),
    r#"SELECT "text", "agent_name", "sender_name" FROM "messages" WHERE "chat_id" = $1 AND "message_id" = $2"#,
    vec![chat_id.into(), message_id.into()],
  )
  .await?;
  let Some(line) = line else { return Ok(None) };
  let text: Option<String> =
    line.try_get("", "text").map_err(|why| NotReceived::from(crate::Fault::from(why)))?;
  let agent: Option<String> = line
    .try_get("", "agent_name")
    .map_err(|why| NotReceived::from(crate::Fault::from(why)))?;
  let sender: Option<String> = line
    .try_get("", "sender_name")
    .map_err(|why| NotReceived::from(crate::Fault::from(why)))?;
  let deployment = receiver.deployment();
  let agent = agent.or_else(|| {
    (sender.as_deref() == Some(deployment.sender_name.as_str())).then(|| deployment.agent.clone())
  });
  let (Some(text), Some(agent)) = (text.filter(|text| !text.trim().is_empty()), agent) else {
    return Ok(None);
  };

  Ok(Some((text, agent)))
}

/// A line's full reading: answered as it stands in the engine where one is waiting, speaking or done, made from
/// the line's own words otherwise. Only an agent's own line, in a voice its registration names, has one; a person
/// asks for it, so the whole switch is never read for it.
pub async fn reading(receiver: &Receiver, chat_id: i64, message_id: i64) -> Result<Reading, Unread> {
  let (text, agent) = line_of(receiver, chat_id, message_id).await?.ok_or(Unread::NoLine)?;
  let Some(voice) = voice_of(receiver, &agent).await else {
    return Err(Unread::Refused(VoiceRefusal::Voiceless {
      label: label_of(receiver, &agent).await,
    }));
  };
  let unreachable = |reason: String| Unread::Refused(VoiceRefusal::Unreachable { reason });
  let Some(engine) = receiver.units().speech_engine().await else {
    return Err(unreachable("no voice engine is configured".to_owned()));
  };
  let standing = engine
    .of_line(chat_id, message_id, FULL)
    .await
    .map_err(|why| unreachable(why.to_string()))?;

  let language = output_language::of(receiver, &agent).await.briefing;

  // A reading that stands for nothing is launched anew by asking for it again.
  if let Some(standing) = standing.first().filter(|standing| stands(standing, language)) {
    return Ok(Reading {
      ready: standing.state == "done",
      briefing: Some(standing.id),
    });
  }

  let text = hearing::unmarked(receiver.db(), chat_id, message_id, text)
    .await
    .map_err(NotReceived::from)?;
  let text = match language {
    Some(language) => translated(receiver, language, &text).await.map_err(|why| {
      eprintln!("chat {chat_id}: message {message_id} is not read: {why}");

      Unread::Refused(VoiceRefusal::Untranslated {
        language: language.code().to_owned(),
      })
    })?,
    None => text,
  };
  let briefing = NewBriefing {
    voice_name: voice,
    language: language.map(|held| held.code().to_owned()),
    text,
    chat_id,
    message_id: Some(message_id),
    kind: FULL.to_owned(),
    title: None,
    emotion: None,
    plays: false,
    key: None,
    asked_by: agent,
    spoken: None,
    service: None,
    service_account: None,
    alerts: vec![],
  };
  let taken = engine.brief(&briefing).await.map_err(|why| unreachable(why.to_string()))?;

  Ok(Reading {
    ready: taken.state == "done",
    briefing: Some(taken.id),
  })
}

/// A voice briefing the agent asks for its own line (docs/voiced-notices.md, 「The voice briefing」): a summary of
/// the last line of a notice round while that round works, or a line's full reading given ahead of its chip.
/// Nothing is handed to another room's supervisor: a briefing is made only in the agent's own round, for a line
/// of its own.
pub async fn briefed(
  receiver: &Receiver,
  asker: &Asker,
  input: &BriefInput,
) -> Result<Vec<String>, String> {
  let agent = asker
    .agent_name
    .as_deref()
    .map(str::trim)
    .filter(|agent| !agent.is_empty())
    .ok_or_else(|| "no agent's round asks this briefing".to_owned())?
    .to_owned();

  if asker.job || !handed::own_round(receiver, asker) {
    return Err(
      "a briefing is made only in the agent's own round: call brief from a round working in the room of its line"
        .to_owned(),
    );
  }

  let chat = asker
    .room
    .ok_or_else(|| "no room names this briefing: call it in the room whose line it is".to_owned())?;
  let Some((_, line_agent)) =
    line_of(receiver, chat, input.message).await.map_err(|why| why.to_string())?
  else {
    return Err(format!("no line {} of {agent} stands in chat {chat} to brief", input.message));
  };

  if line_agent.trim() != agent {
    return Err(format!("no line {} of {agent} stands in chat {chat} to brief", input.message));
  }

  if input.text.trim().is_empty() {
    return Err("the briefing has no words to say: write the words the voice reads in `text`".to_owned());
  }

  let emotion = match input.emotion.as_deref().map(str::trim).filter(|named| !named.is_empty()) {
    Some(named) if CHAT_ROUND.voice.knows(named) => Some(named.to_owned()),
    Some(named) => {
      return Err(
        SendRefusal::BriefEmotion {
          emotion: named.to_owned(),
          emotions: CHAT_ROUND.voice.emotions.join(", "),
        }
        .to_string(),
      );
    }
    None => None,
  };

  let Some(engine) = receiver.units().speech_engine().await else {
    return Err(SendRefusal::BriefNoEngine.to_string());
  };
  let Some(voice) = voice_of(receiver, &agent).await else {
    return Err(
      SendRefusal::BriefVoiceless {
        agent: agent.clone(),
      }
      .to_string(),
    );
  };

  let language = output_language::of(receiver, &agent).await.briefing;
  let other = language.and_then(|held| {
    let sentence = [Some(input.text.as_str()), input.title.as_deref()]
      .into_iter()
      .flatten()
      .find_map(|words| foreign(held, words, &input.as_is))?;

    Some(SendRefusal::OutputLanguage {
      language: held.code().to_owned(),
      sentence,
    })
  });

  if let Some(refusal) = other {
    return Err(refusal.to_string());
  }

  let spoken_in = spoken_code(language, &input.text);
  let kind = match input.kind {
    BriefKind::Summary => SUMMARY,
    BriefKind::Full => FULL,
  };

  match input.kind {
    BriefKind::Summary => {
      let conversations = receiver
        .runner()
        .and_then(|runner| runner.round_conversations(&agent, asker.session.as_deref(), chat));
      let line_is_notice = handed::round_room(asker) == Some(chat)
        && conversations
          .as_ref()
          .is_some_and(|conversations| conversations.notice_line(chat, input.message));

      if !line_is_notice {
        return Err(format!(
          "message {} is not the last line of a notice round of {agent} in chat {chat}: a summary is made only for \
           that line, after saying it in the notice round",
          input.message
        ));
      }

      if !on(receiver, SWITCH).await {
        return Ok(vec![fill_marks(&CHAT_ROUND.brief.off, &[("message", &input.message.to_string())])]);
      }

      let briefing = NewBriefing {
        voice_name: voice,
        language: spoken_in,
        text: input.text.clone(),
        chat_id: chat,
        message_id: Some(input.message),
        kind: SUMMARY.to_owned(),
        title: input
          .title
          .as_deref()
          .map(str::trim)
          .filter(|title| !title.is_empty())
          .map(str::to_owned),
        emotion,
        plays: on(receiver, AUTOPLAY).await,
        key: None,
        asked_by: agent.clone(),
        spoken: None,
        service: None,
        service_account: None,
        alerts: vec![],
      };

      let taken = match hand_over_summary(receiver, engine.as_ref(), &briefing).await {
        Some(Ok(taken)) => taken,
        Some(Err(why)) => return Err(format!("the voice engine did not take the briefing: {why}")),
        None => {
          return Ok(vec![fill_marks(&CHAT_ROUND.brief.off, &[("message", &input.message.to_string())])]);
        }
      };

      if let Some(conversations) = conversations {
        conversations.briefed(chat, input.message);
      }

      Ok(vec![fill_marks(
        &CHAT_ROUND.brief.made,
        &[("kind", kind), ("id", &taken.id.to_string()), ("message", &input.message.to_string())],
      )])
    }
    BriefKind::Full => {
      let standing = engine
        .of_line(chat, input.message, FULL)
        .await
        .map_err(|why| format!("the voice engine did not answer: {why}"))?;

      if let Some(standing) = standing.first().filter(|standing| stands(standing, language)) {
        return Ok(vec![fill_marks(
          &CHAT_ROUND.brief.standing,
          &[("message", &input.message.to_string()), ("id", &standing.id.to_string())],
        )]);
      }

      let briefing = NewBriefing {
        voice_name: voice,
        language: spoken_in,
        text: input.text.clone(),
        chat_id: chat,
        message_id: Some(input.message),
        kind: FULL.to_owned(),
        title: None,
        emotion,
        plays: false,
        key: None,
        asked_by: agent.clone(),
        spoken: None,
        service: None,
        service_account: None,
        alerts: vec![],
      };
      let taken = engine
        .brief(&briefing)
        .await
        .map_err(|why| format!("the voice engine did not take the briefing: {why}"))?;

      Ok(vec![fill_marks(
        &CHAT_ROUND.brief.made,
        &[("kind", kind), ("id", &taken.id.to_string()), ("message", &input.message.to_string())],
      )])
    }
  }
}
