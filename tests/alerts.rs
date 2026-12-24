//! The notification sounds a voice note is heard with (`src/chat/alerts.rs`): a test to each rule.

use bmo_receiver::chat::alerts::{Sound, Words, planned};
use bmo_receiver::js::is_space;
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
  heard_in(Words::Written(words), marks, false)
}

fn heard_live<'a>(words: &'a str, marks: &[AlertMark]) -> Vec<(Alert, &'a str)> {
  heard_in(Words::Written(words), marks, true)
}

fn heard_in<'a>(words: Words<'a>, marks: &[AlertMark], live: bool) -> Vec<(Alert, &'a str)> {
  let (Words::Written(text) | Words::Spoken(text)) = words;
  let after = |at| text.char_indices().nth(at).map_or("", |(byte, _)| &text[byte..]);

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
fn a_place_is_counted_in_characters_of_the_words_after_a_full_stop_or_a_tilde() {
  let said: toml::Table = include_str!("fixtures/alerts-korean.toml").parse().expect("the fixture is TOML");
  let [stopped, drawn_out, second, opening] =
    ["first", "drawn_out", "second", "opening"].map(|key| said[key].as_str().expect("words"));

  for first in [stopped, drawn_out] {
    let words = format!("{first} {second}");

    assert_eq!(
      planned(Words::Written(&words), &[opens(Done), before(Question, opening)], false).sounds,
      [
        Sound { alert: Done, at: 0 },
        Sound {
          alert: Question,
          at: first.chars().count() + 1,
        },
      ],
    );
  }
}

#[test]
fn a_tilde_ends_a_sentence_only_with_a_space_after_it() {
  let range = "Of all the disks 3~5 have stopped answering.";

  assert_eq!(heard(range, &[before(Trouble, "5 have")]), [(General, range)]);

  for tilde in ['~', '\u{ff5e}'] {
    let words = format!("The nightly backup ran to its very end{tilde} {ASKED}");

    assert_eq!(
      heard(&words, &[before(Question, ASKED)]),
      [(General, words.as_str()), (Question, ASKED)]
    );
  }
}

// The words are those a room is sent, whose dashes were replaced; an agent names them as it wrote them.
#[test]
fn a_sentence_is_found_by_opening_words_whose_dashes_were_replaced_in_it() {
  for (said, named) in [
    ("The new disk: it is here.", "The new disk \u{2014} it is"),
    ("The new disk: it is here.", "The new disk\u{2015}it is"),
    ("The new disk: it is here.", "The new disk \u{2013} it is"),
    ("The new disk: it is here.", "The new disk \u{2014}"),
    ("The new disk: it is here.", "The new disk \u{2013}"),
    ("The new disk: it is here.", "\u{2014} The new disk"),
    ("The new disk, the big one, is here.", "The new disk \u{2014} the big one \u{2014} is"),
    ("The new disk (big, fast) is here.", "The new disk \u{2014} big, fast \u{2014} is"),
    ("Disks 3\u{2013}5 are full.", "Disks 3\u{2013}5 are"),
    ("Disks 3~5 are full.", "Disks 3\u{2014}5 are"),
    ("Disks 3~5 are full.", "Disks 3\u{2015}5 are"),
  ] {
    let words = format!("{NEWS} {said}");

    assert_eq!(
      heard(&words, &[before(Trouble, named)]),
      [(General, words.as_str()), (Trouble, said)],
      "{named}"
    );
  }

  for named in ["The new disk \u{2014} is", "The new \u{2014} it is", "\u{2014}"] {
    let words = format!("{NEWS} The new disk: it is here.");

    assert_eq!(heard(&words, &[before(Trouble, named)]), [(General, words.as_str())], "{named}");
  }
}

#[test]
fn a_dash_in_the_opening_words_passes_no_sentence_s_end() {
  let said: toml::Table = include_str!("fixtures/alerts-korean.toml").parse().expect("the fixture is TOML");
  let [first, ended, crossing] =
    ["first", "ended", "crossing"].map(|key| said[key].as_str().expect("words"));
  let korean = format!("{first} {ended}");

  assert_eq!(heard(&korean, &[before(Done, crossing)]), [(General, korean.as_str())]);

  for end in [
    ". ",
    "! ",
    "? ",
    "\u{2026} ",
    "\u{3002}",
    "\u{ff0e}",
    "\u{ff01}",
    "\u{ff1f}",
    ".\" ",
    "~ ",
    "~\n",
    "\u{ff5e} ",
  ] {
    let words = format!("{NEWS} The new disk{end}It is here.");

    assert_eq!(
      heard(&words, &[before(Trouble, "The new disk \u{2014} It is")]),
      [(General, words.as_str())],
      "{end}"
    );
  }

  let words = format!("{NEWS}\nThe new disk\nIt is here.");

  assert_eq!(
    heard(&words, &[before(Trouble, "The new disk \u{2014} It is")]),
    [(General, words.as_str()), (Trouble, "The new disk\nIt is here.")],
    "a line break is passed"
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
fn an_urgent_sound_too_close_to_a_more_urgent_one_leaves_its_place_to_one_that_is_not() {
  let words = format!("{NEWS} All broken. {ASKED}");

  assert_eq!(
    heard(&words, &[opens(Done), before(Trouble, "All broken"), before(Question, ASKED)]),
    [(Done, words.as_str()), (Trouble, format!("All broken. {ASKED}").as_str())],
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
  let plan = planned(Words::Written(&words), &marks, false);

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

// The voice engine says no word of a code block in the written words.
#[test]
fn a_code_block_is_no_words_before_a_sound() {
  const CODE: &str = "git merge --no-ff the-branch-with-the-new-disk";
  let asked = [before(Question, "Shall I")];

  for block in [
    format!("```sh\n{CODE}\n```\n"),
    format!("  ~~~~\n{CODE}\n```\n~~~\n{CODE}\n~~~~\n\n"),
    format!("> ```\n> {CODE}\n> ```\n"),
    format!("```\r\n{CODE}\r\n```\r\n"),
    format!("```\n{ASKED}\n```\n"),
  ] {
    let words = format!("{block}{ASKED} {NEWS}");
    let question = format!("{ASKED} {NEWS}");

    assert_eq!(heard_live(&words, &asked), [], "{block}");
    assert_eq!(
      heard(&words, &asked),
      [(Question, question.as_str())],
      "no second sound at the opening: {block}"
    );

    let later = format!("{NEWS}\n{block}{ASKED}");

    assert_eq!(heard_live(&later, &asked), [(Question, ASKED)], "{block}");
  }

  let unclosed = format!("{NEWS}\n```\n{ASKED}");

  assert_eq!(heard(&unclosed, &asked), [(General, unclosed.as_str())]);
}

#[test]
fn a_link_that_says_nothing_and_a_list_mark_alone_are_no_words_before_a_sound() {
  for unsaid in [
    "![](https://example.com/a/picture/of/the/new/disk.png)\n",
    "[\u{1f44d}](https://example.com/a/page/of/the/new/disk) ",
    "[***](docs/the-new-disk-and-how-it-is-mounted.md)\n",
    "![](docs/plan_\\(v2.png)\n",
    "![](images/a\\)b.png)\n",
    "![](images/a(b(c)).png)\n",
    "[\u{2197}](docs/a_(b_(c)))\n",
    "https://example.com/a/page/of/the/new/disk\n",
    "\u{1f170}\u{fe0f}\n",
    "***\n1. \n",
    "1. \n",
    "- [x] \n",
  ] {
    let words = format!("{unsaid}{ASKED}");

    assert_eq!(heard_live(&words, &[before(Question, "Shall I")]), [], "{unsaid}");
  }

  let linked = format!("[The page](https://example.com/page) is up. {ASKED}");

  assert_eq!(heard_live(&linked, &[before(Question, "Shall I")]), [(Question, ASKED)]);
}

#[test]
fn a_list_mark_alone_is_no_words_before_a_sound_whatever_space_or_line_end_stands_by_it() {
  let rare = ('\0'..=char::MAX)
    .filter(|&character| is_space(character) && !matches!(character, '\n' | '\r' | ' ' | '\t'));
  let mut unsaid: Vec<_> = rare
    .flat_map(|space| ["1.", "1)", "- [x]"].map(|mark| format!("{mark}{space}\n")))
    .collect();

  unsaid.extend(["1.\u{feff} ", "> 1.\u{a0}\n", "![](https://example.com/a.png)\r1. "].map(str::to_owned));

  for unsaid in unsaid {
    let words = format!("{unsaid}{ASKED}");

    assert_eq!(heard_live(&words, &[before(Question, "Shall I")]), [], "{unsaid:?}");
  }
}

#[test]
fn a_mark_the_engine_says_is_words_before_a_sound() {
  for said in ["[x] \n", "# 1. \n", "- 1. \n"] {
    let words = format!("{said}{ASKED}");

    assert_eq!(heard_live(&words, &[before(Question, "Shall I")]), [(Question, ASKED)], "{said:?}");
  }
}

#[test]
fn spoken_words_are_said_as_they_stand_whatever_the_engine_leaves_out_of_written_ones() {
  for said in ["```\nThe nightly backup ran to its end.\n```\n", "1. \n", "https://example.com/page\n"] {
    let words = format!("{said}{ASKED}");

    assert_eq!(
      heard_in(Words::Spoken(&words), &[before(Question, "Shall I")], true),
      [(Question, ASKED)],
      "{said:?}"
    );
  }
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
