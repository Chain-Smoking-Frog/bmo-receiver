//! How a sentence is told to be in another language than the one asked (docs/policy.md).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputLanguage {
  pub foreign_words: usize,
  pub characters_per_word: usize,
  pub kanaless_han: usize,
  pub told_apart_letters: usize,
}

crate::part!(pub OUTPUT_LANGUAGE: OutputLanguage = "output-language.toml");
