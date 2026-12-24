//! The notification sounds a voice note is heard with: settled for the whole note, from the marks its agent put in it,
//! before its words are handed to the voice engine, by the numbers of `policy/alerts.toml`.

use std::collections::BTreeSet;
use std::sync::LazyLock;
use std::time::Duration;

use receiver_policy::alerts::ALERTS;
use regex::Regex;
use room_calls::sends::{Alert, AlertMark};

/// A sound and how many characters (Unicode scalar values) of the words stand before the sentence it is heard before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sound {
  pub alert: Alert,
  pub at: usize,
}

/// The sounds a note is heard with, in order, and the marks let go since they name no sentence of it, or ask for
/// `general` past its opening.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
  pub sounds: Vec<Sound>,
  pub misplaced: Vec<AlertMark>,
}

// A sound and where in the words it is heard, in bytes.
struct Placed {
  alert: Alert,
  at: usize,
}

// What stands before a sentence's first letter: the text's or a line's start or the last sentence's end, then the
// sentence's own list mark, emphasis or opening quotes, which are captured since the sound is heard before them.
static SENTENCE_START: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(concat!(
    r"(?:^|\n|[.!?…~～][^\p{L}\p{N}\s]*\s|[。！？][”’」』）)]*)\s*",
    r"((?:[0-9]{1,3}[.)]\s|[^\p{L}\p{N}\n])*)$",
  ))
  .expect("a sentence's start")
});

// A dash between words as `src/dashes.rs` replaces it, with the space around it.
static DASH: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(r"\s*[\u{2014}\u{2015}]+\s*|\s+\u{2013}\s+").expect("a dash"));

// Finds the opening words, whatever signs took the place of the dashes between them; none where they are no words.
fn opened_on(opening: &str) -> Option<Regex> {
  // The spaces let a dash at either end be read as one with a space on both its sides.
  let padded = format!(" {opening} ");
  let written: Vec<_> = DASH
    .split(&padded)
    .map(str::trim)
    .filter(|part| !part.is_empty())
    .map(regex::escape)
    .collect();

  if written.is_empty() {
    return None;
  }

  // Refused only past the size a pattern may have, which no sentence's opening words come near.
  Regex::new(&written.join(r"[^\p{L}\p{N}]+")).ok()
}

// Where the first sentence opening on `opening` begins; none where no sentence does.
fn sentence_at(words: &str, opening: &str) -> Option<usize> {
  opened_on(opening)?
    .find_iter(words)
    .find_map(|found| Some(SENTENCE_START.captures(&words[..found.start()])?.get(1)?.start()))
}

// The sounds the marks ask for, in the order they are heard, the first always one the note opens on; and the marks
// let go.
fn placed(words: &str, marks: &[AlertMark]) -> (Vec<Placed>, Vec<AlertMark>) {
  let (mut sounds, mut misplaced) = (vec![], vec![]);

  for mark in marks {
    let at = match &mark.before {
      None => Some(0),
      Some(_) if mark.sound == Alert::General => None,
      Some(opening) => sentence_at(words, opening),
    };

    match at {
      Some(at) => sounds.push(Placed {
        alert: mark.sound,
        at,
      }),
      None => misplaced.push(mark.clone()),
    }
  }

  if marks.iter().all(|mark| mark.before.is_some()) {
    sounds.push(Placed {
      alert: Alert::General,
      at: 0,
    });
  }

  sounds.sort_by_key(|sound| (sound.at, sound.alert));
  (sounds, misplaced)
}

// How long the words take to say, judged before they are spoken.
fn said_in(words: &str) -> Duration {
  let said = words.chars().filter(|character| character.is_alphanumeric()).count() as u64;

  Duration::from_millis(said * 1000 / ALERTS.chars_per_second)
}

// The most urgent sounds, as many as one note is heard with.
fn most_urgent(sounds: Vec<Placed>) -> Vec<Placed> {
  let kept: BTreeSet<Alert> = sounds
    .iter()
    .map(|sound| sound.alert)
    .collect::<BTreeSet<_>>()
    .into_iter()
    .take(ALERTS.most_sounds)
    .collect();

  sounds.into_iter().filter(|sound| kept.contains(&sound.alert)).collect()
}

// Of two sounds closer than the gap, the more urgent.
fn apart(words: &str, sounds: Vec<Placed>) -> Vec<Placed> {
  let gap = Duration::from_millis(ALERTS.gap_ms);
  let mut kept: Vec<Placed> = vec![];

  for sound in sounds {
    match kept.last_mut() {
      Some(before) if said_in(&words[before.at..sound.at]) < gap => {
        if sound.alert < before.alert {
          *before = sound;
        }
      }
      _ => kept.push(sound),
    }
  }

  kept
}

/// The sounds a note is heard with, placed in the `words` said aloud exactly as the voice engine is handed them;
/// `live` where they are said in a live talk, whose first words wait for no sound.
pub fn planned(words: &str, marks: &[AlertMark], live: bool) -> Plan {
  let (mut sounds, misplaced) = placed(words, marks);
  let mut heard = BTreeSet::new();

  // First, so a sound left out takes no later one's place.
  sounds.retain(|sound| !live || words[..sound.at].contains(char::is_alphanumeric));
  sounds.retain(|sound| heard.insert(sound.alert));

  let sounds = apart(words, most_urgent(sounds))
    .into_iter()
    .map(|sound| Sound {
      alert: sound.alert,
      at: words[..sound.at].chars().count(),
    })
    .collect();

  Plan { sounds, misplaced }
}
