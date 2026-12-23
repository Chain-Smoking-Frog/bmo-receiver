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
  // Every foreign word.
  foreign: usize,
  // Whether the foreign words are enough to refuse the sentence.
  refused: bool,
}

fn held(language: Language, sentence: &str) -> Held {
  let policy = &*OUTPUT_LANGUAGE;
  let mut held = Held::default();
  let (mut run, mut other_scripts) = (0, 0);
  let (mut han, mut kana, mut latin) = (0, 0, 0);

  for word in sentence.split_whitespace() {
    let (mut native, mut latin_word, mut cjk, mut alphabetic) = (false, false, 0, false);

    for found in word.chars().filter_map(script) {
      han += usize::from(found == Script::Han);
      kana += usize::from(found == Script::Kana);
      latin += usize::from(found == Script::Latin);

      if language.writes_in(found) {
        native = true;
      } else {
        match found {
          Script::Latin => latin_word = true,
          Script::Han | Script::Kana => cjk += 1,
          Script::Hangul | Script::Other => alphabetic = true,
        }
      }
    }

    let weight = usize::from(alphabetic).max(usize::div_ceil(cjk, policy.characters_per_word));

    if weight > 0 {
      other_scripts += weight;
      held.foreign += weight;
      run = 0;
    } else if native {
      held.native += 1;
      run = 0;
    } else if latin_word {
      held.foreign += 1;
      run += 1;
    }

    held.refused |= run >= policy.foreign_words;

    // A list of names is no sentence.
    if word.ends_with([',', ';', ':', '、', '，']) {
      run = 0;
    }
  }

  held.refused |= other_scripts >= policy.foreign_words
    || (language == Language::Japanese && kana == 0 && han >= policy.kanaless_han)
    || (language == Language::English
      && latin >= policy.told_apart_letters
      && whatlang::detect(sentence)
        .is_some_and(|found| found.is_reliable() && found.lang() != whatlang::Lang::Eng));

  held
}

/// The first of the text's own words that are not in `language`, none where the text is in it. The phrases of
/// `as_is` are left as they are. A few foreign words are read as a name only in a text that holds words of the
/// language too.
pub fn foreign(language: Language, text: &str, as_is: &[String]) -> Option<String> {
  let mut phrases: Vec<&String> = as_is.iter().filter(|phrase| !phrase.trim().is_empty()).collect();
  phrases.sort_by_key(|phrase| std::cmp::Reverse(phrase.len()));

  let kept = phrases
    .into_iter()
    .fold(text.to_owned(), |rest, phrase| rest.replace(phrase.as_str(), " "));
  let bare = SET_ASIDE
    .iter()
    .fold(kept, |rest, (pattern, with)| pattern.replace_all(&rest, *with).into_owned());
  let (mut native, mut words, mut first) = (0, 0, None);

  for sentence in own_sentences(&bare) {
    let held = held(language, &sentence);
    let sentence = sentence.trim();

    if held.refused {
      return Some(sentence.to_owned());
    }

    native += held.native;
    words += held.foreign;

    if held.foreign > 0 {
      first.get_or_insert_with(|| sentence.to_owned());
    }
  }

  first.filter(|_| native == 0 && words >= OUTPUT_LANGUAGE.foreign_words)
}
