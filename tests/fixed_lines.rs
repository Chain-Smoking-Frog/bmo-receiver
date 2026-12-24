//! A fixed line where the web unit's language packs cannot render it (docs/voiced-notices.md, 「Lines that stay
//! fixed」): every line has a plain sentence in each language the policy holds, a line falls back to it with its
//! fields filled in as words, and a code with no sentence is dropped, never sent as its code and fields. A usage
//! limit's lines are said in the receiver's own sentence, which names the time zone of the moment it ends.

use bmo_receiver::receiver::speech::{own, plain};
use receiver_codes::FixedLine;
use receiver_codes::draws::{DrawAsked, DrawLine, DrawResult};
use receiver_policy::fixed_lines::FIXED_LINES;
use serde_json::{Map, Value, json};
use strum::VariantNames;

fn fields_of(line: &FixedLine) -> (String, Map<String, Value>) {
  let Value::Object(mut fields) = serde_json::to_value(line).unwrap() else {
    panic!("a fixed line is an object");
  };
  let code = fields.remove("code").and_then(|code| code.as_str().map(str::to_owned)).unwrap();

  (code, fields)
}

#[test]
fn every_fixed_line_has_a_plain_sentence_in_every_language_the_policy_holds() {
  assert!(FIXED_LINES.sentences.contains_key("ko") && FIXED_LINES.sentences.contains_key("en"));

  for language in FIXED_LINES.sentences.keys() {
    for code in FixedLine::VARIANTS {
      assert!(FIXED_LINES.sentence(language, code).is_some(), "{code} has no sentence in {language}");
    }
  }
}

#[test]
fn a_line_falls_back_to_its_sentence_with_its_fields_as_words_and_never_as_its_code() {
  let draw = FixedLine::Draw(DrawLine {
    label: None,
    asked: DrawAsked::Dice {
      count: 2,
      sides: 6,
      modifier: 0,
    },
    result: DrawResult::Dice {
      faces: vec![3, 5],
      total: 8,
    },
    number: 4,
    seed: "ab".to_owned(),
    method: "bmo-draw-v1".to_owned(),
    answered: None,
    next: "cd".to_owned(),
  });

  for line in [
    draw,
    FixedLine::RunBroken {
      agent: "agent-a".to_owned(),
      cause: None,
      record: None,
    },
    FixedLine::GoingDownForUpdate {
      items: vec![12, 14],
    },
  ] {
    let (code, fields) = fields_of(&line);

    for language in ["ko", "en"] {
      let said =
        plain(language, &code, &fields).unwrap_or_else(|| panic!("{code} in {language} says nothing"));

      assert!(!said.contains(&code) && !said.contains('{') && !said.contains('"'), "{code}: {said}");
    }
  }

  let (code, fields) = fields_of(&FixedLine::Draw(DrawLine {
    label: Some("who goes first".to_owned()),
    asked: DrawAsked::Pick { items: 3, take: 1 },
    result: DrawResult::Pick {
      picked: vec!["agent-b".to_owned()],
    },
    number: 9,
    seed: "ef".to_owned(),
    method: "bmo-draw-v1".to_owned(),
    answered: None,
    next: "01".to_owned(),
  }));
  let said = plain("en", &code, &fields).unwrap();

  assert!(said.contains("Draw 9") && said.contains("agent-b") && said.contains("ef"), "{said}");
}

#[test]
fn a_code_no_sentence_can_be_made_of_is_dropped() {
  assert_eq!(plain("ko", "no-such-line", &Map::new()), None);
  assert_eq!(plain("xx", "going-down", &Map::new()), None);

  let mut fields = Map::new();

  fields.insert("agent".to_owned(), json!("agent-a"));
  assert_eq!(
    plain("en", "run-broken", &fields).as_deref(),
    Some("The work of agent-a stopped partway."),
    "an empty field leaves no gap"
  );
}

#[test]
fn a_handover_line_reads_as_a_reset_for_the_cause_reset_and_as_a_sleep_for_any_other() {
  let line = |cause: &str| {
    let mut fields = Map::new();

    fields.insert("agent".to_owned(), json!("agent-a"));
    fields.insert("cause".to_owned(), json!(cause));
    fields
  };

  for language in ["ko", "en"] {
    let reset = plain(language, "session-handed-over", &line("reset")).unwrap();
    let full = plain(language, "session-handed-over", &line("full")).unwrap();

    assert!(reset.contains("agent-a") && full.contains("agent-a"), "{reset} / {full}");
    assert_ne!(reset, full, "the reset reads apart from the sleep in {language}");
    assert_eq!(full, plain(language, "session-handed-over", &line("other")).unwrap());
  }
}

// The sentence of a usage limit ending at `until`, in epoch seconds, said at `now`, in epoch milliseconds.
fn begins(language: &str, until: Option<i64>, now: i64) -> Option<String> {
  let (code, fields) = fields_of(&FixedLine::RestBegins { until });

  own(language, &code, &fields, now)
}

// 2030-03-18 02:46 at the policy's offset, an hour before it, and the same day a year before.
const UNTIL: i64 = 1_900_000_000;
const HOUR_BEFORE: i64 = (UNTIL - 3_600) * 1_000;
const YEAR_BEFORE: i64 = (UNTIL - 365 * 86_400) * 1_000;

#[test]
fn a_usage_limits_line_names_the_time_zone_of_the_moment_it_ends() {
  for language in FIXED_LINES.sentences.keys() {
    let said =
      begins(language, Some(UNTIL), HOUR_BEFORE).unwrap_or_else(|| panic!("no sentence in {language}"));

    assert!(said.contains("03-18 02:46 (UTC+09:00)") && !said.contains("2030"), "{said}");
  }

  assert_eq!(begins("en", None, HOUR_BEFORE).as_deref(), FIXED_LINES.sentence("en", "rest-begins"));
  assert_eq!(
    begins("xx", Some(UNTIL), HOUR_BEFORE),
    None,
    "a language the policy lacks is left to the web unit"
  );
}

#[test]
fn a_usage_limit_that_ends_in_another_year_is_told_with_that_year() {
  for language in FIXED_LINES.sentences.keys() {
    let said = begins(language, Some(UNTIL), YEAR_BEFORE).unwrap();

    assert!(said.contains("2030-03-18 02:46 (UTC+09:00)"), "{said}");
  }

  // 2027-01-01 00:30 at the policy's offset, still 2026 in UTC: the year is the one of the offset the line names.
  let until = 1_798_731_000;
  let said =
    |minutes_before: i64| begins("en", Some(until), (until - minutes_before * 60) * 1_000).unwrap();

  assert!(said(31).contains("2027-01-01 00:30 (UTC+09:00)"), "{}", said(31));
  assert!(!said(30).contains("2027"), "{}", said(30));
}

#[test]
fn a_usage_limit_whose_end_no_calendar_holds_is_told_with_no_end() {
  for language in FIXED_LINES.sentences.keys() {
    assert_eq!(
      begins(language, Some(i64::MAX), HOUR_BEFORE).as_deref(),
      FIXED_LINES.sentence(language, "rest-begins")
    );
  }
}
