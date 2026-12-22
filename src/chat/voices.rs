//! The voices of the live talks (docs/messages.md, 「Claiming a voice」): what each voice said to the agent, learned
//! into its person's print, and a claimed voice linked to the person in the agent's brain.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::fill_marks;
use receiver_ports::voice::Speaker;

use crate::accounts;
use crate::receiver::{Receiver, reads};
use crate::{now_ms, run};

// The talks whose voices are held, and the parts a claim can still name.
const TALKS: usize = 64;
const PARTS: usize = 512;

// The key of a person who has no account: their record identity.
const GUEST: &str = "sender:";

// A voice as the engine tells it apart within a talk.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Voice {
  Key(String),
  Unknown(i64),
}

impl Voice {
  fn of(speaker: &Speaker) -> Option<Self> {
    match (&speaker.key, speaker.unknown) {
      (Some(key), _) => Some(Self::Key(key.clone())),
      (None, Some(unknown)) => Some(Self::Unknown(unknown)),
      (None, None) => None,
    }
  }
}

type Talk = HashMap<Voice, VecDeque<u64>>;

/// Who spoke a part of a live talk and to whom.
pub struct Spoken {
  pub talk: String,
  pub agent: String,
  pub account: i64,
  /// The name the account's caller held the talk under.
  pub caller: String,
  pub speaker: Speaker,
}

#[derive(Default)]
struct Held {
  talks: VecDeque<(String, Talk)>,
  // Each part under its room and message.
  parts: VecDeque<((i64, i64), Arc<Spoken>)>,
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

    if let (Some(number), Some(voice)) = (spoken.speaker.utterance, Voice::of(&spoken.speaker)) {
      let mut talk = match held.talks.iter().position(|(name, _)| *name == spoken.talk) {
        Some(at) => held.talks.remove(at).map(|(_, talk)| talk).unwrap_or_default(),
        None => Talk::new(),
      };
      let numbers = talk.entry(voice).or_default();

      numbers.push_back(number);

      while numbers.len() > CHAT_ROUND.voice_print.kept_utterances {
        numbers.pop_front();
      }

      held.talks.push_back((spoken.talk.clone(), talk));

      if held.talks.len() > TALKS {
        held.talks.pop_front();
      }
    }

    held.parts.push_back(((room, message), Arc::new(spoken)));

    if held.parts.len() > PARTS {
      held.parts.pop_front();
    }
  }

  fn part(&self, room: i64, message: i64) -> Option<Arc<Spoken>> {
    self
      .held()
      .parts
      .iter()
      .find(|(key, _)| *key == (room, message))
      .map(|(_, spoken)| spoken.clone())
  }

  // The utterances the part's voice holds now.
  fn numbers(&self, spoken: &Spoken) -> Vec<u64> {
    let Some(voice) = Voice::of(&spoken.speaker) else { return Vec::new() };
    let held = self.held();

    held
      .talks
      .iter()
      .find(|(name, _)| *name == spoken.talk)
      .and_then(|(_, talk)| talk.get(&voice))
      .map(|numbers| numbers.iter().copied().collect())
      .unwrap_or_default()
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

/// A part's utterance taken into the print of the voice it was recognised as; an unrecognised voice is saved only
/// when it is claimed. A failure is logged and costs the talk nothing.
pub async fn learn_recognised(receiver: &Receiver, talk: &str, speaker: &Speaker) {
  let (Some(number), Some(key)) = (speaker.utterance, speaker.key.as_deref()) else {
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
  let spoken = receiver.live_voices().part(room, message).ok_or(Unclaimed::NoPart)?;

  if spoken.agent != agent {
    return Err(Unclaimed::NotTheirs);
  }

  let number = spoken.speaker.utterance.ok_or(Unclaimed::Unjudged)?;

  if Voice::of(&spoken.speaker).is_none() {
    return Err(Unclaimed::Unjudged);
  }

  let numbers = receiver.live_voices().numbers(&spoken);

  claimed(receiver, &spoken, name, &numbers, number).await.map_err(Unclaimed::NotSaved)
}

async fn learn(
  receiver: &Receiver,
  talk: &str,
  key: &str,
  numbers: &[u64],
  consent: Option<&str>,
) -> Result<(), String> {
  let voice = receiver.units().voice.clone().ok_or("no voice engine is configured")?;

  voice.learn(key, talk, numbers, consent).await.map_err(|why| why.to_string())
}

// The claimed voice saved under its person's key, with everything the voice said in the talk, then
// linked to the person.
async fn claimed(
  receiver: &Receiver,
  said: &Spoken,
  name: Option<&str>,
  numbers: &[u64],
  number: u64,
) -> Result<(), String> {
  let db = receiver.db();
  let own = name_of(receiver, said.account).await;
  let same = |one: &str, other: &str| one.to_lowercase() == other.to_lowercase();
  let guest = name
    .map(str::trim)
    .filter(|name| !name.is_empty() && !same(name, &own) && !same(name, said.caller.trim()));
  let held = said.speaker.key.as_deref();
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
    return Ok(());
  };
  let person = sender.to_string();

  if new {
    brain
      .name_person(&said.agent, &person, &key, &name)
      .await
      .map_err(|why| why.to_string())?;
  }

  let fact = fill_marks(&CHAT_ROUND.voice_print.link_fact, &[("name", &name), ("key", &key)]);

  brain.link_voice(&said.agent, &person, &key, &fact).await.map_err(|why| why.to_string())
}
