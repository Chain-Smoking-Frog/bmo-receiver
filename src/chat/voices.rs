//! The voices of the live talks (docs/messages.md, 「Claiming a voice」): what each voice said to the agent, learned
//! into its person's print, a claimed voice linked to the person in the agent's brain, and a name learned put on the
//! voice's earlier lines.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::fill_marks;
use receiver_ports::speech::Speaker;

use crate::accounts;
use crate::chat::live;
use crate::receiver::{Receiver, reads};
use crate::{Fault, all, now_ms, run};

// The talks whose voices are held, and the parts a claim can still name.
const TALKS: usize = 64;
const PARTS: usize = 512;

// The key of a person who has no account: their record identity.
const GUEST: &str = "sender:";

/// Who spoke a part of a live talk and to whom.
pub struct Spoken {
  pub talk: String,
  pub agent: String,
  pub account: i64,
  /// The name the account's caller held the talk under.
  pub caller: String,
  pub speaker: Speaker,
}

// A part held for a claim, under its room and message and the numbering of its talk it was told in.
struct Part {
  at: (i64, i64),
  numbering: u32,
  spoken: Arc<Spoken>,
}

impl Part {
  fn of_voice(&self, talk: &str, numbering: u32, number: i64) -> bool {
    self.spoken.talk == talk && self.numbering == numbering && self.spoken.speaker.number == Some(number)
  }
}

#[derive(Default)]
struct Held {
  // How often each talk was seen numbered afresh: the engine does so once it has let a talk go, and a voice is told
  // by its number within one numbering only.
  talks: VecDeque<(String, u32)>,
  parts: VecDeque<Part>,
}

// What is held of the voice that spoke a part.
struct Voiced {
  spoken: Arc<Spoken>,
  // The messages of its parts.
  lines: Vec<i64>,
  utterances: Vec<u64>,
  // The person it was recognised as, by this part or else by the latest of its parts that was.
  key: Option<String>,
}

/// The utterances each voice of the latest talks said, and who spoke their latest parts.
#[derive(Clone, Default)]
pub struct Voices(Arc<Mutex<Held>>);

impl Voices {
  fn held(&self) -> std::sync::MutexGuard<'_, Held> {
    self.0.lock().unwrap_or_else(PoisonError::into_inner)
  }

  /// The part kept for a claim, its utterance under its voice.
  pub fn keep(&self, room: i64, message: i64, spoken: Spoken) {
    let mut held = self.held();
    let Held { talks, parts } = &mut *held;
    let mut numbering = match talks.iter().position(|(name, _)| *name == spoken.talk) {
      Some(at) => talks.remove(at).map(|(_, numbering)| numbering).unwrap_or_default(),
      None => 0,
    };
    let speaker = &spoken.speaker;

    // A voice once named stays named and keeps its unknown number, unless the engine numbered the talk afresh.
    if let Some(number) = speaker.number
      && speaker.key.is_none()
      && parts
        .iter()
        .filter(|part| part.of_voice(&spoken.talk, numbering, number))
        .any(|part| part.spoken.speaker.key.is_some() || part.spoken.speaker.unknown != speaker.unknown)
    {
      numbering += 1;
    }

    talks.push_back((spoken.talk.clone(), numbering));

    if talks.len() > TALKS {
      talks.pop_front();
    }

    parts.push_back(Part {
      at: (room, message),
      numbering,
      spoken: Arc::new(spoken),
    });

    if parts.len() > PARTS {
      parts.pop_front();
    }
  }

  fn voice_of(&self, room: i64, message: i64) -> Option<Voiced> {
    let held = self.held();
    let part = held.parts.iter().find(|part| part.at == (room, message))?;
    let spoken = part.spoken.clone();
    let (mut lines, mut utterances, mut key) = (Vec::new(), Vec::new(), spoken.speaker.key.clone());

    if let Some(number) = spoken.speaker.number {
      let voice: Vec<&Part> = held
        .parts
        .iter()
        .filter(|other| other.of_voice(&spoken.talk, part.numbering, number))
        .collect();

      lines = voice.iter().map(|other| other.at.1).collect();
      key = key.or_else(|| voice.iter().rev().find_map(|other| other.spoken.speaker.key.clone()));

      // The latest of the voice's utterances, the part's own always among them.
      let own = spoken.speaker.utterance;
      let kept = CHAT_ROUND.voice_print.kept_utterances.saturating_sub(usize::from(own.is_some()));
      let others: Vec<u64> = voice
        .iter()
        .filter_map(|other| other.spoken.speaker.utterance)
        .filter(|&utterance| Some(utterance) != own)
        .collect();

      utterances = others[others.len().saturating_sub(kept)..].to_vec();
      utterances.extend(own);
      utterances.sort_unstable();
    }

    Some(Voiced {
      spoken,
      lines,
      utterances,
      key,
    })
  }
}

/// Why a claim of a voice saved nothing.
pub enum Unclaimed {
  /// No part of a live talk is held under that message.
  NoPart,
  /// The asking agent is not the one the part was said to.
  NotTheirs,
  /// The engine did not judge the part's voice.
  Unjudged,
  NotSaved(String),
}

/// The shown name of an account, the account's number where it has none.
pub async fn name_of(receiver: &Receiver, account: i64) -> String {
  let db = receiver.db();
  let named = match accounts::identity(db, account).await {
    Ok(person) => reads::display_name(db, person).await.ok().flatten(),
    Err(_) => None,
  };

  named.unwrap_or_else(|| account.to_string())
}

/// The shown name of the person a print key stands for, none for a key that is no account's and no guest's.
pub async fn named(receiver: &Receiver, key: &str) -> Option<String> {
  match key.strip_prefix(GUEST) {
    Some(sender) => {
      let sender = sender.parse().ok()?;
      let name = reads::display_name(receiver.db(), sender).await.ok().flatten();

      Some(name.unwrap_or_else(|| key.to_owned()))
    }
    None => Some(name_of(receiver, key.parse().ok()?).await),
  }
}

/// The keys of the voices an account knows: the print under its own number, then those claimed in its talks.
pub async fn keys_of(receiver: &Receiver, account: i64) -> Result<Vec<String>, Fault> {
  let linked = all(
    receiver.db(),
    r#"SELECT "print_key" FROM "voice_links" WHERE "account" = $1
       GROUP BY "print_key" ORDER BY MIN("created_at"), "print_key""#,
    vec![account.into()],
  )
  .await?;
  let mut keys = linked
    .iter()
    .map(|row| row.try_get("", "print_key"))
    .collect::<Result<Vec<String>, _>>()?;
  let own = account.to_string();

  if !keys.contains(&own) {
    keys.insert(0, own);
  }

  Ok(keys)
}

/// The name of the person `key` stands for put on the lines of the voice that spoke a part, those that carry none. A
/// failure is logged and costs the talk nothing.
pub async fn name_lines(receiver: &Receiver, room: i64, message: i64, key: &str) {
  let Some(voice) = receiver.live_voices().voice_of(room, message) else { return };
  let Some(name) = named(receiver, key).await else { return };

  match live::name_speaker(receiver.db(), room, &voice.lines, &name).await {
    Ok(changed) => {
      for line in changed {
        receiver.news().publish(&crate::events::message_changed(room, line));
      }
    }
    Err(why) => eprintln!("chat {room}: the name of a voice was not kept: {}", why.detail),
  }
}

/// A part's utterance taken into the print of the voice it was surely recognised as; an unrecognised voice is saved
/// only when it is claimed. A failure is logged and costs the talk nothing.
pub async fn learn_recognised(receiver: &Receiver, talk: &str, speaker: &Speaker) {
  let (Some(number), Some(key), true) = (speaker.utterance, speaker.key.as_deref(), speaker.sure) else {
    return;
  };

  if let Err(why) = learn(receiver, talk, key, &[number], None).await {
    eprintln!("talk {talk}: a voice was not saved: {why}");
  }
}

/// The voice that spoke a part saved as its person's, with everything it said in the talk: the account's own where
/// `name` is none or the account's, else the named person's.
pub async fn claim(
  receiver: &Receiver,
  room: i64,
  message: i64,
  agent: &str,
  name: Option<&str>,
) -> Result<(), Unclaimed> {
  let voice = receiver.live_voices().voice_of(room, message).ok_or(Unclaimed::NoPart)?;

  if voice.spoken.agent != agent {
    return Err(Unclaimed::NotTheirs);
  }

  let (Some(number), Some(_)) = (voice.spoken.speaker.utterance, voice.spoken.speaker.number) else {
    return Err(Unclaimed::Unjudged);
  };
  let key = claimed(receiver, &voice, name, number).await.map_err(Unclaimed::NotSaved)?;

  name_lines(receiver, room, message, &key).await;

  Ok(())
}

async fn learn(
  receiver: &Receiver,
  talk: &str,
  key: &str,
  numbers: &[u64],
  consent: Option<&str>,
) -> Result<(), String> {
  let voice = receiver.units().speech_engine().await.ok_or("no voice engine is configured")?;

  voice.learn(key, talk, numbers, consent).await.map_err(|why| why.to_string())
}

// The claimed voice saved under its person's key, with everything the voice said in the talk, then
// linked to the person; answered with the key.
async fn claimed(
  receiver: &Receiver,
  voice: &Voiced,
  name: Option<&str>,
  number: u64,
) -> Result<String, String> {
  let (said, numbers) = (&voice.spoken, &voice.utterances);
  let db = receiver.db();
  let own = name_of(receiver, said.account).await;
  let same = |one: &str, other: &str| one.to_lowercase() == other.to_lowercase();
  let guest = name
    .map(str::trim)
    .filter(|name| !name.is_empty() && !same(name, &own) && !same(name, said.caller.trim()));
  let held = voice.key.as_deref();
  let other = || "the voice was recognised as another person's".to_owned();
  // The key, the person's sender number, their name, and whether the person is new.
  let (key, sender, name, new) = match guest {
    None => {
      let key = said.account.to_string();

      if held.is_some_and(|held| held != key) {
        return Err(other());
      }

      let sender = accounts::identity(db, said.account).await.map_err(|why| why.detail)?;

      (key, sender, own, false)
    }
    Some(name) => match held {
      Some(held) => {
        let sender = held.strip_prefix(GUEST).and_then(|sender| sender.parse().ok()).ok_or_else(other)?;

        (held.to_owned(), sender, name.to_owned(), false)
      }
      None => {
        let sender = accounts::guest(db, name).await.map_err(|why| why.detail)?;

        (format!("{GUEST}{sender}"), sender, name.to_owned(), true)
      }
    },
  };
  let consent = Some(CHAT_ROUND.voice_print.spoken_claim_consent.as_str());

  // An earlier utterance the engine has let go of refuses the whole learning, so the claim's own is learned alone.
  if let Err(why) = learn(receiver, &said.talk, &key, numbers, consent).await {
    if numbers.len() == 1 {
      return Err(why);
    }

    learn(receiver, &said.talk, &key, &[number], consent).await?;
  }

  run(
    db,
    r#"INSERT INTO "voice_links" ("print_key", "account", "sender_id", "agent", "created_at")
       VALUES ($1, $2, $3, $4, $5) ON CONFLICT ("print_key", "agent") DO NOTHING"#,
    vec![
      key.clone().into(),
      said.account.into(),
      sender.into(),
      said.agent.clone().into(),
      now_ms().into(),
    ],
  )
  .await
  .map_err(|why| why.detail)?;

  let Some(brain) = receiver.units().brain.clone() else {
    return Ok(key);
  };
  let person = sender.to_string();

  if new {
    brain
      .name_person(&said.agent, &person, &key, &name)
      .await
      .map_err(|why| why.to_string())?;
  }

  let fact = fill_marks(&CHAT_ROUND.voice_print.link_fact, &[("name", &name), ("key", &key)]);

  brain
    .link_voice(&said.agent, &person, &key, &fact)
    .await
    .map_err(|why| why.to_string())?;

  Ok(key)
}
