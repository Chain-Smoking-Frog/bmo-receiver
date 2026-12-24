//! The notification sounds a voice note is heard with: settled for the whole note, from the marks its agent put in it,
//! before its words are handed to the voice engine, by the numbers of `policy/alerts.toml`.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::LazyLock;
use std::time::Duration;

use receiver_policy::alerts::ALERTS;
use regex::{Captures, Regex};
use room_calls::sends::{Alert, AlertMark};

use crate::js::{self, SPACE};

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

/// A note's words exactly as the voice engine is handed them.
#[derive(Clone, Copy, Debug)]
pub enum Words<'a> {
  /// The written words, of which the engine says no code block.
  Written(&'a str),
  /// The spoken words the call carries, said as they stand.
  Spoken(&'a str),
}

// A sound and where in the words it is heard, in bytes.
struct Placed {
  alert: Alert,
  at: usize,
}

static QUOTE: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(&format!("^[{SPACE}]*(?:>[{SPACE}]?)+")).expect("a quote"));

static FENCE: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(&format!("^[{SPACE}]*(`{{3,}}|~{{3,}})")).expect("a code block's fence"));

// The written words with every character of a code block a space, so each other word keeps its place. A block is what
// the engine's own reader takes for one and not what markdown does, so no markdown library finds it: it opens on a
// line's three or more backticks or tildes and ends with the next line opening on as many, else with the words.
fn without_code(words: &str) -> String {
  let mut said = String::with_capacity(words.len());
  let mut opened = None;

  for line in words.split_inclusive(['\n', '\r']) {
    let own = QUOTE.replace(line, "");
    let fence = FENCE.captures(&own).map(|fence| fence[1].to_owned());

    let code = match &opened {
      Some(marks) => {
        if js::trim(&own).starts_with(marks) {
          opened = None;
        }

        true
      }
      None => {
        opened = fence;
        opened.is_some()
      }
    };

    if code {
      said.extend(line.bytes().map(|byte| if byte == b'\n' { '\n' } else { ' ' }));
    } else {
      said.push_str(line);
    }
  }

  said
}

// What else of the written words holds letters the engine does not say: a link's address, a web address, and a line's
// list mark with no words after it.
static UNSAID: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(concat!(
    r"(?m)^[^\p{L}\p{N}\n]*(?:[0-9]{1,3}[.)][ \t]+)?(?:\[[xX]\][ \t]+)?(?:\]\(\S*\)|[^\p{L}\p{N}\n])*$",
    r"|\]\(\S*\)|(?i:https?)://\S+",
  ))
  .expect("what the engine does not say")
});

static LIST_MARK: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(&format!(
    r"^[{SPACE}]*(?:[-*+\x{{2022}}]|[0-9]{{1,3}}[.)])[{SPACE}]+(?:\[[ xX]\][{SPACE}]+)?"
  ))
  .expect("a list mark")
});

// A link's address is taken up to the last bracket before a space, since the engine ends it at its own closing one,
// however deep others nest in it or a backslash keeps them plain: words written straight after it may go with it, which
// only leaves a sound out.
static ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(&format!(r#"\]\([^{SPACE}]*\)|(?i:https?)://[^{SPACE}<>"'`\p{{Hangul}}]+"#))
    .expect("an address")
});

// A letter or a figure as `UNSAID` reads them, which an emoji drawn as a letter is not.
static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}]").expect("a word's letter"));

// Whether the engine says any word of the written words before a sound. It reads them alone, cut off at the sound, and
// by its own lines and list marks, so what `UNSAID` finds in the whole words does not answer this.
fn says_words(before: &str) -> bool {
  before.split(['\n', '\r']).any(|line| {
    let own = QUOTE.replace(line, "");
    let item = LIST_MARK.replace(&own, "");

    WORD.is_match(&ADDRESS.replace_all(&item, ""))
  })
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

// What may stand where a dash was: any signs and spaces but those a sentence ends on, or the tilde of a range, which
// has no space after it and so ends none.
const REPLACED: &str = r"(?:[^\p{L}\p{N}.!?…。｡．！？~～]+|~)";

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
  Regex::new(&written.join(REPLACED)).ok()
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

// The sounds one note is heard with, in order: the most urgent first, each kept that stands the gap away from every one
// kept before it, as many as a note may have.
fn chosen(words: &str, mut sounds: Vec<Placed>) -> Vec<Placed> {
  let gap = Duration::from_millis(ALERTS.gap_ms);
  let mut kept: Vec<Placed> = vec![];

  sounds.sort_by_key(|sound| sound.alert);

  for sound in sounds {
    let apart = |other: &Placed| {
      let between = sound.at.min(other.at)..sound.at.max(other.at);

      said_in(&words[between]) >= gap
    };

    if kept.len() < ALERTS.most_sounds && kept.iter().all(apart) {
      kept.push(sound);
    }
  }

  kept.sort_by_key(|sound| sound.at);
  kept
}

/// The sounds a note is heard with, placed in the words said aloud; `live` where they are said in a live talk, whose
/// first words wait for no sound.
pub fn planned(words: Words, marks: &[AlertMark], live: bool) -> Plan {
  let any_said: fn(&str) -> bool = match words {
    Words::Written(_) => says_words,
    Words::Spoken(_) => |before| before.contains(char::is_alphanumeric),
  };
  // The words sentences are found in and those the engine says, which hold every word at the same byte as `words`.
  let (words, found_in, said) = match words {
    Words::Written(words) => {
      let found_in = without_code(words);
      let said = UNSAID
        .replace_all(&found_in, |unsaid: &Captures| " ".repeat(unsaid[0].len()))
        .into_owned();

      (words, Cow::Owned(found_in), Cow::Owned(said))
    }
    Words::Spoken(words) => (words, Cow::Borrowed(words), Cow::Borrowed(words)),
  };
  let (mut sounds, misplaced) = placed(&found_in, marks);
  let mut heard = BTreeSet::new();

  // First, so a sound left out takes no later one's place.
  sounds.retain(|sound| !live || any_said(&found_in[..sound.at]));
  sounds.retain(|sound| heard.insert(sound.alert));

  let sounds = chosen(&said, sounds)
    .into_iter()
    .map(|sound| Sound {
      alert: sound.alert,
      at: words[..sound.at].chars().count(),
    })
    .collect();

  Plan { sounds, misplaced }
}
