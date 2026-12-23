//! Whether words are in the language their sender is held to (docs/answer-checks.md, 「The language an answer
//! goes out in」): the words' own sentences, with code, quotations, links, commands, mentions and the phrases
//! kept as they are set aside, told by the scripts their words are written in.

use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::promises::own_sentences;
use receiver_policy::output_language::OUTPUT_LANGUAGE;
use receiver_policy::scripts::{SCRIPTS, holds_any};

/// A language words can be held to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
  #[serde(rename = "ko")]
  Korean,
  #[serde(rename = "en")]
  English,
  #[serde(rename = "ja")]
  Japanese,
  #[serde(rename = "zh-CN")]
  Chinese,
}

impl Language {
  /// The language's code, as a setting holds it.
  pub fn code(self) -> &'static str {
    match self {
      Self::Korean => "ko",
      Self::English => "en",
      Self::Japanese => "ja",
      Self::Chinese => "zh-CN",
    }
  }

  /// The language's English name.
  pub fn name(self) -> &'static str {
    match self {
      Self::Korean => "Korean",
      Self::English => "English",
      Self::Japanese => "Japanese",
      Self::Chinese => "Chinese",
    }
  }

  fn writes_in(self, script: Script) -> bool {
    matches!(
      (self, script),
      (Self::Korean, Script::Hangul)
        | (Self::English, Script::Latin)
        | (Self::Japanese, Script::Kana | Script::Han)
        | (Self::Chinese, Script::Han)
    )
  }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Script {
  Latin,
  Hangul,
  Kana,
  Han,
  Other,
}

fn script(character: char) -> Option<Script> {
  if !character.is_alphabetic() {
    None
  } else if holds_any(&SCRIPTS.hangul_letters, character) {
    Some(Script::Hangul)
  } else if holds_any(&SCRIPTS.kana_letters, character) {
    Some(Script::Kana)
  } else if holds_any(&SCRIPTS.han_letters, character) {
    Some(Script::Han)
  } else if holds_any(&SCRIPTS.latin_letters, character) {
    Some(Script::Latin)
  } else {
    Some(Script::Other)
  }
}

// What is not a sentence's own words and is set aside before the sentences are cut, since a link or a file name
// holds the marks a sentence ends on. An apostrophe inside a word goes too, which would else open a quotation.
static SET_ASIDE: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
  [
    (r"(?s)```.*?(?:```|\z)", " "),
    (r"`[^`\n]*`", " "),
    // Quoted lines and shell lines.
    (r"(?m)^[ \t]*(?:>|\$ ).*$", " "),
    // Mentions.
    (r"@[\p{L}\p{N}_.\-]+", " "),
    // Links, paths, identifiers, assignments, flags and dotted names.
    (r#"[[!-~]&&[^"'`]]*[/\\_=][[!-~]&&[^"'`]]*"#, " "),
    (r"(^|\s)--?[A-Za-z][A-Za-z0-9\-]*", "$1"),
    (r"[A-Za-z0-9\-]+(?:\.[A-Za-z0-9\-]+)+", " "),
    (r"([A-Za-z])['’]([A-Za-z])", "$1$2"),
  ]
  .into_iter()
  .map(|(pattern, with)| (Regex::new(pattern).expect("a set-aside pattern"), with))
  .collect()
});

// What one sentence holds of the chosen language and of others.
#[derive(Default)]
struct Held {
  // Words of the chosen language.
  native: usize,
  // Foreign words written in Latin, and in any other script.
  latin: usize,
  other: usize,
  // Han and kana characters.
  han: usize,
  kana: usize,
  // Whether the foreign words are enough to refuse the sentence.
  refused: bool,
}

fn held(language: Language, sentence: &str) -> Held {
  let policy = &*OUTPUT_LANGUAGE;
  let words = |characters: usize| usize::div_ceil(characters, policy.characters_per_word);
  let mut held = Held::default();
  // Foreign words in a row, and whether a Latin row holds a word that is no name.
  let (mut latin_run, mut other_run, mut plain) = (0, 0, false);
  let mut latin_letters = 0;

  for word in sentence.split_whitespace() {
    let (mut native, mut native_cjk, mut cjk, mut alphabetic, mut latin) = (false, 0, 0, false, false);

    for found in word.chars().filter_map(script) {
      held.han += usize::from(found == Script::Han);
      held.kana += usize::from(found == Script::Kana);
      latin_letters += usize::from(found == Script::Latin);

      match found {
        Script::Han | Script::Kana if language.writes_in(found) => native_cjk += 1,
        _ if language.writes_in(found) => native = true,
        Script::Latin => latin = true,
        Script::Han | Script::Kana => cjk += 1,
        Script::Hangul | Script::Other => alphabetic = true,
      }
    }

    let kept = usize::from(native).max(words(native_cjk));
    let foreign = usize::from(alphabetic).max(words(cjk));

    held.native += kept;

    if foreign > 0 {
      held.other += foreign;
      other_run += foreign;
      (latin_run, plain) = (0, false);
    } else if kept > 0 {
      (latin_run, other_run, plain) = (0, 0, false);
    } else if latin {
      held.latin += 1;
      latin_run += 1;
      plain |= !word.chars().any(|character| character.is_uppercase() || character.is_numeric());
    }

    held.refused |= other_run >= policy.foreign_words || (plain && latin_run >= policy.foreign_words);

    // A list of names is no sentence.
    if word.ends_with([',', ';', ':', '、', '，']) {
      (latin_run, other_run, plain) = (0, 0, false);
    }
  }

  held.refused |= (held.other >= 2 && held.other > held.native)
    || (language == Language::Japanese && chinese(held.han, held.kana))
    || (language == Language::English
      && latin_letters >= policy.told_apart_letters
      && whatlang::detect(sentence)
        .is_some_and(|found| found.is_reliable() && found.lang() != whatlang::Lang::Eng));

  held
}

// Whether Han characters stand with no kana in a number Japanese does not write.
fn chinese(han: usize, kana: usize) -> bool {
  kana == 0 && han >= OUTPUT_LANGUAGE.kanaless_han
}

/// The first of the text's own words that are not in `language`, none where the text is in it. The phrases of
/// `as_is` are left as they are. A text with no word of the language at all passes only as a few Latin words,
/// read as a name.
pub fn foreign(language: Language, text: &str, as_is: &[String]) -> Option<String> {
  let mut phrases: Vec<&String> = as_is.iter().filter(|phrase| !phrase.trim().is_empty()).collect();
  phrases.sort_by_key(|phrase| std::cmp::Reverse(phrase.len()));

  let kept = phrases
    .into_iter()
    .fold(text.to_owned(), |rest, phrase| rest.replace(phrase.as_str(), " "));
  let bare = SET_ASIDE
    .iter()
    .fold(kept, |rest, (pattern, with)| pattern.replace_all(&rest, *with).into_owned());
  let mut whole = Held::default();
  let mut first = None;

  for sentence in own_sentences(&bare) {
    let held = held(language, &sentence);
    let sentence = sentence.trim();

    if held.refused {
      return Some(sentence.to_owned());
    }

    whole.native += held.native;
    whole.latin += held.latin;
    whole.other += held.other;
    whole.han += held.han;
    whole.kana += held.kana;

    if held.latin + held.other > 0 || (language == Language::Japanese && held.han > 0) {
      first.get_or_insert_with(|| sentence.to_owned());
    }
  }

  let none_of_it = whole.native == 0 && (whole.other > 0 || whole.latin >= OUTPUT_LANGUAGE.foreign_words);

  first.filter(|_| none_of_it || (language == Language::Japanese && chinese(whole.han, whole.kana)))
}
