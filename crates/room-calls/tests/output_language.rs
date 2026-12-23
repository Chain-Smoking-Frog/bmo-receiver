//! Which words pass as written in a language, and which sentence of the others is named.

use room_calls::output_language::{Language, foreign};
use serde::Deserialize;
use serde_json::Value;

const FIXTURE: &str = include_str!("../../../tests/fixtures/output-language.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
  language: Language,
  text: String,
  #[serde(rename = "asIs", default)]
  as_is: Vec<String>,
  #[serde(default)]
  refused: Option<String>,
}

#[test]
fn words_pass_in_their_language_and_the_first_sentence_in_another_is_named() {
  let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
  let cases: Vec<Case> = serde_json::from_value(fixture["cases"].clone()).unwrap();
  let wrong: Vec<String> = cases
    .iter()
    .filter_map(|case| {
      let found = foreign(case.language, &case.text, &case.as_is);

      (found != case.refused).then(|| format!("{} {:?}: {found:?}", case.language.code(), case.text))
    })
    .collect();

  assert!(wrong.is_empty(), "{wrong:#?}");
}
