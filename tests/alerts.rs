//! The notification sounds a voice note is heard with (`src/chat/alerts.rs`): a test to each rule.

use bmo_receiver::chat::alerts::{Sound, planned};
use room_calls::sends::Alert::{self, Done, General, Question, Trouble};
use room_calls::sends::AlertMark;

// Each long enough to hold the sounds on both its sides three seconds apart.
const NEWS: &str = "The nightly backup of both disks ran to its end.";
const FIXED: &str = "The broken link on the front page is mended.";
const BROKEN: &str = "The second disk has stopped answering altogether.";
const ASKED: &str = "Shall I order a new disk for it today?";

fn opens(sound: Alert) -> AlertMark {
  AlertMark {
    sound,
    before: None,
  }
}

fn before(sound: Alert, words: &str) -> AlertMark {
  AlertMark {
    sound,
    before: Some(words.to_owned()),
  }
}

// The sounds of a note outside a live talk, each with the words that follow it.
fn heard<'a>(words: &'a str, marks: &[AlertMark]) -> Vec<(Alert, &'a str)> {
  heard_in(words, marks, false)
}

fn heard_live<'a>(words: &'a str, marks: &[AlertMark]) -> Vec<(Alert, &'a str)> {
  heard_in(words, marks, true)
}

fn heard_in<'a>(words: &'a str, marks: &[AlertMark], live: bool) -> Vec<(Alert, &'a str)> {
  let after = |at| words.char_indices().nth(at).map_or("", |(byte, _)| &words[byte..]);

  planned(words, marks, live)
    .sounds
    .iter()
    .map(|sound| (sound.alert, after(sound.at)))
    .collect()
}

#[test]
fn a_note_with_no_marks_opens_on_general() {
  let words = format!("{NEWS} {FIXED}");

  assert_eq!(heard(&words, &[]), [(General, words.as_str())]);
}

#[test]
fn a_sound_before_a_later_sentence_is_heard_after_the_one_the_note_opens_on() {
  let words = format!("{NEWS} {ASKED}");

  assert_eq!(
    heard(&words, &[before(Question, "Shall I")]),
    [(General, words.as_str()), (Question, ASKED)]
  );
  assert_eq!(
    heard(&words, &[before(Question, "Shall I"), opens(Done)]),
    [(Done, words.as_str()), (Question, ASKED)]
  );
}

#[test]
fn a_place_is_counted_in_characters_of_the_words() {
  let said: toml::Table = include_str!("fixtures/alerts-korean.toml").parse().expect("the fixture is TOML");
  let [first, second, opening] =
    ["first", "second", "opening"].map(|key| said[key].as_str().expect("words"));
  let words = format!("{first} {second}");

  assert_eq!(
    planned(&words, &[opens(Done), before(Question, opening)], false).sounds,
    [
      Sound { alert: Done, at: 0 },
      Sound {
        alert: Question,
        at: first.chars().count() + 1,
      },
    ],
  );
}

#[test]
fn of_three_sounds_or_more_the_two_most_urgent_are_heard() {
  let words = format!("{NEWS} {FIXED} {BROKEN} {ASKED}");
  let marks = [before(Done, FIXED), before(Trouble, BROKEN), before(Question, ASKED)];

  assert_eq!(
    heard(&words, &marks),
    [(Trouble, format!("{BROKEN} {ASKED}").as_str()), (Question, ASKED)],
  );
}

#[test]
fn a_mark_naming_no_sentence_of_the_words_or_general_past_the_opening_is_let_go() {
  let marks = [
    before(Trouble, "The third disk"),
    before(Question, "nightly backup"),
    before(Done, " "),
    before(General, FIXED),
  ];
  let words = format!("{NEWS} {FIXED}");
  let plan = planned(&words, &marks, false);

  assert_eq!(
    plan.sounds,
    [Sound {
      alert: General,
      at: 0
    }]
  );
  assert_eq!(plan.misplaced, marks);
}

#[test]
fn a_sentence_is_found_where_it_opens_and_its_sound_stands_before_its_own_marks() {
  let first = "Of the two, the second disk is the older one by some years.";

  for (between, own) in [
    (" ", ""),
    ("\n\n", "- **"),
    ("\n", "2. "),
    (" ", "\""),
    ("\" ", "("),
    (" ", "\u{26a0} "),
  ] {
    let failed = format!("{own}the second disk failed.");
    let words = format!("{first}{between}{failed}");

    assert_eq!(
      heard(&words, &[before(Trouble, "the second disk")]),
      [(General, words.as_str()), (Trouble, failed.as_str())],
    );
  }
}

#[test]
fn a_live_talk_has_no_sound_before_its_first_words_and_keeps_those_of_later_sentences() {
  let words = format!("{NEWS} {ASKED}");
  let later = [(Question, ASKED)];

  assert_eq!(heard_live(&words, &[before(Question, ASKED)]), later);

  for sound in [Trouble, Question, Done, General] {
    assert_eq!(heard_live(NEWS, &[opens(sound)]), [], "{sound:?} opens the note");
  }

  for sound in [Trouble, Done] {
    for first in [opens(sound), before(sound, NEWS)] {
      assert_eq!(heard_live(&words, &[first, before(Question, ASKED)]), later);
    }
  }

  let signs = format!("***\n{BROKEN} {ASKED}");

  assert_eq!(
    heard_live(&signs, &[before(Trouble, BROKEN), before(Question, ASKED)]),
    later,
    "a line of signs says nothing"
  );
}

#[test]
fn a_sound_a_live_talk_leaves_out_keeps_no_later_one_from_being_heard() {
  let words = format!("{NEWS} {BROKEN}");

  assert_eq!(
    heard_live(&words, &[opens(Trouble), before(Trouble, BROKEN)]),
    [(Trouble, BROKEN)],
    "the same sound"
  );

  let words = format!("{NEWS} {FIXED} {ASKED}");
  let marks = [opens(Trouble), before(Done, FIXED), before(Question, ASKED)];

  assert_eq!(
    heard_live(&words, &marks),
    [(Done, format!("{FIXED} {ASKED}").as_str()), (Question, ASKED)],
    "as many as a note is heard with"
  );

  let words = format!("All broken. {FIXED}");

  assert_eq!(
    heard_live(&words, &[opens(Trouble), before(Done, FIXED)]),
    [(Done, FIXED)],
    "less than three seconds after it"
  );
}

#[test]
fn a_sound_is_heard_once_in_a_note() {
  let words = format!("{NEWS} {FIXED} {BROKEN}");

  assert_eq!(
    heard(&words, &[opens(Done), before(Done, FIXED), before(Trouble, BROKEN)]),
    [(Done, words.as_str()), (Trouble, BROKEN)],
  );
}

#[test]
fn of_two_sounds_less_than_three_seconds_apart_the_more_urgent_is_heard() {
  // Twenty-three letters are said in less than three seconds and twenty-four in no less.
  for (short, expected) in [
    ("abcdefghijklmnopqrstuvw.", vec![Trouble]),
    ("abcdefghijklmnopqrstuvwx.", vec![Done, Trouble]),
  ] {
    let words = format!("{short} {BROKEN}");
    let sounds = heard(&words, &[opens(Done), before(Trouble, BROKEN)]);

    assert_eq!(sounds.iter().map(|(alert, _)| *alert).collect::<Vec<_>>(), expected);
  }

  let words = format!("All broken. {FIXED}");

  assert_eq!(heard(&words, &[opens(Trouble), before(Done, FIXED)]), [(Trouble, words.as_str())]);
  assert_eq!(heard(NEWS, &[before(Done, NEWS)]), [(Done, NEWS)], "a mark on the first sentence");
}
