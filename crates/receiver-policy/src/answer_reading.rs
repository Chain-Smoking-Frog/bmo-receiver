//! The words an answer's own sentences are read by (docs/answer-checks.md, 「Where the readings stand」): the
//! syllables a sentence ends on and the words of something that has to happen first.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reading {
  pub closings: String,
  pub awaiting: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnswerReading {
  pub reading: Reading,
}

crate::part!(pub ANSWER_READING: AnswerReading = "answer-reading.toml");
