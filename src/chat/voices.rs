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

// The talks whose voices are held.
const TALKS: usize = 64;

// The key of a person who has no account: their record identity.
const GUEST: &str = "sender:";

// A voice as the engine tells it apart within a talk.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Voice {
  Key(String),
  Unknown(i64),
}

type Talk = HashMap<Voice, VecDeque<u64>>;

/// The utterances each voice of the latest talks said to the agent.
#[derive(Clone, Default)]
pub struct Voices(Arc<Mutex<VecDeque<(String, Talk)>>>);

impl Voices {
  // The utterance kept under its voice; the numbers the voice holds now.
  fn said(&self, talk: &str, voice: Voice, number: u64) -> Vec<u64> {
    let mut talks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
    let mut held = match talks.iter().position(|(name, _)| name == talk) {
      Some(at) => talks.remove(at).map(|(_, held)| held).unwrap_or_default(),
      None => Talk::new(),
    };
    let numbers = held.entry(voice).or_default();

    numbers.push_back(number);

    while numbers.len() > CHAT_ROUND.voice_print.kept_utterances {
      numbers.pop_front();
    }

    let numbers = numbers.iter().copied().collect();

    talks.push_back((talk.to_owned(), held));

    if talks.len() > TALKS {
      talks.pop_front();
    }

    numbers
  }
}

/// Something said to the agent in a live talk and answered.
pub struct Said<'a> {
  pub talk: &'a str,
  pub agent: &'a str,
  pub account: i64,
  /// The name the account's caller sent the turn under.
  pub caller: &'a str,
  pub speaker: &'a Speaker,
  /// The claim of the voice where one was made, with the name given by someone other than the account.
  pub claim: Option<Option<&'a str>>,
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

/// What was said kept for its voice: a recognised voice's print takes it in, and a claimed voice is saved as its
/// person's. A failure is logged and costs the talk nothing.
pub async fn heard(receiver: &Receiver, said: Said<'_>) {
  let Some(number) = said.speaker.utterance else {
    if said.claim.is_some() {
      eprintln!("talk {}: a claimed voice was not judged, so nothing is saved", said.talk);
    }

    return;
  };
  let voice = match (&said.speaker.key, said.speaker.unknown) {
    (Some(key), _) => Voice::Key(key.clone()),
    (None, Some(unknown)) => Voice::Unknown(unknown),
    (None, None) => return,
  };
  let numbers = receiver.live_voices().said(said.talk, voice, number);
  let kept = match said.claim {
    Some(name) => claimed(receiver, &said, name, &numbers, number).await,
    None => match &said.speaker.key {
      Some(key) => learn(receiver, said.talk, key, &[number], None).await,
      None => Ok(()),
    },
  };

  if let Err(why) = kept {
    eprintln!("talk {}: a voice was not saved: {why}", said.talk);
  }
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

// The claimed voice saved under its person's key, with everything the voice said to the agent in the talk, then
// linked to the person.
async fn claimed(
  receiver: &Receiver,
  said: &Said<'_>,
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
  if let Err(why) = learn(receiver, said.talk, &key, numbers, consent).await {
    if numbers.len() == 1 {
      return Err(why);
    }

    learn(receiver, said.talk, &key, &[number], consent).await?;
  }

  run(
    db,
    r#"INSERT INTO "voice_links" ("print_key", "account", "sender_id", "agent", "created_at")
       VALUES ($1, $2, $3, $4, $5) ON CONFLICT ("print_key", "agent") DO NOTHING"#,
    vec![
      key.clone().into(),
      said.account.into(),
      sender.into(),
      said.agent.into(),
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
      .name_person(said.agent, &person, &key, &name)
      .await
      .map_err(|why| why.to_string())?;
  }

  let fact = fill_marks(&CHAT_ROUND.voice_print.link_fact, &[("name", &name), ("key", &key)]);

  brain.link_voice(said.agent, &person, &key, &fact).await.map_err(|why| why.to_string())
}
