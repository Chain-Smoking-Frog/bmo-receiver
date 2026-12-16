//! Every part of the policy reads as its type, every file under `policy/` is a part, and the lines carry the marks
//! their readers fill (docs/policy.md).

use receiver_policy::answer_reading::ANSWER_READING;
use receiver_policy::chat_health::CHAT_HEALTH;
use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::commands::COMMANDS;
use receiver_policy::files::FILES;
use receiver_policy::fill_marks;
use receiver_policy::handover::HANDOVER;
use receiver_policy::keepalive::KEEPALIVE;
use receiver_policy::kept::KEPT;
use receiver_policy::open_files::OPEN_FILES;
use receiver_policy::owner_facts::OWNER_FACTS;
use receiver_policy::person_joins::PERSON_JOINS;
use receiver_policy::presence::PRESENCE;
use receiver_policy::providers::{Handover, PROVIDERS, Record};
use receiver_policy::resident_run::RESIDENT_RUN;
use receiver_policy::rest::REST;
use receiver_policy::restart::RESTART;
use receiver_policy::roads::ROADS;
use receiver_policy::roles::ROLES;
use receiver_policy::run_lines::RUN_LINES;
use receiver_policy::scripts::SCRIPTS;
use receiver_policy::talk::TALK;
use receiver_policy::tool_host::TOOL_HOST;
use receiver_policy::voice_briefing::VOICE_BRIEFING;
use receiver_policy::wake::WAKE;

const POLICY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../policy");

/// Every part, by its file, read here so a file that does not read as its type fails this test.
fn parts() -> Vec<&'static str> {
  let _ = (&*CHAT_HEALTH, &*CHAT_ROUND, &*COMMANDS);
  let _ = (&*FILES, &*HANDOVER, &*KEEPALIVE, &*PROVIDERS);
  let _ = (&*RESIDENT_RUN, &*REST, &*RESTART, &*ROADS, &*ROLES, &*RUN_LINES, &*SCRIPTS);
  let _ = (&*ANSWER_READING, &*KEPT, &*OPEN_FILES, &*PRESENCE);
  let _ = (&*TALK, &*WAKE, &*OWNER_FACTS, &*TOOL_HOST, &*VOICE_BRIEFING);
  let _ = &*PERSON_JOINS;

  vec![
    "answer-reading.toml",
    "chat-health.toml",
    "chat-round.toml",
    "commands.toml",
    "files.toml",
    "fixed-lines.toml",
    "handover.toml",
    "keepalive.toml",
    "kept.toml",
    "open-files.toml",
    "owner-facts.toml",
    "person-joins.toml",
    "presence.toml",
    "providers.toml",
    "resident-run.toml",
    "rest.toml",
    "restart.toml",
    "roads.toml",
    "roles.toml",
    "room-moves.toml",
    "run-lines.toml",
    "scripts.toml",
    "talk.toml",
    "tool-host.toml",
    "voice-briefing.toml",
    "wake.toml",
  ]
}

#[test]
fn every_part_reads_and_every_file_is_a_part() {
  let mut files: Vec<String> = std::fs::read_dir(POLICY)
    .expect("the policy folder is readable")
    .map(|entry| entry.expect("a policy entry is readable").file_name().to_string_lossy().into_owned())
    .collect();
  files.sort();

  assert_eq!(files, parts());
}

#[test]
fn the_rounds_lines_carry_their_marks() {
  assert_eq!(CHAT_ROUND.recent_messages, 30);
  assert_eq!(
    CHAT_ROUND.archived_messages, 100,
    "the archived block carries 100 unread messages by default"
  );
  assert_eq!(CHAT_ROUND.line.utc_offset_minutes, 540);
  assert_eq!(CHAT_ROUND.situation.gap_messages, 200);
  assert_eq!(CHAT_ROUND.voice.emotions.len(), 10);
  assert!(CHAT_ROUND.brief.made.contains("{message}") && CHAT_ROUND.brief.made.contains("{id}"));
  assert!(CHAT_ROUND.brief.made.contains("{kind}"));
  assert!(CHAT_ROUND.brief.standing.contains("{message}") && CHAT_ROUND.brief.standing.contains("{id}"));
  assert!(CHAT_ROUND.brief.off.contains("{message}"));
}

#[test]
fn the_talks_name_the_owner_and_the_agent_by_their_marks() {
  assert_eq!(TALK.messages_given, 6);
  assert!(TALK.item.tag.contains("{id}") && TALK.document.tag.contains("{file}"));
  assert_eq!((TALK.owner.as_str(), TALK.agent.as_str()), ("{owner}", "{agent}"));
  assert_eq!(fill_marks(&TALK.owner, &[("owner", "the-owner")]), "the-owner");
}

#[test]
fn the_other_lines_carry_their_marks_and_numbers() {
  assert_eq!(FILES.unnamed, "attachment");
  assert!(RESTART.deployed.purpose.contains("{purpose}"));
  assert_eq!(RESTART.ride_minutes, 3);
  assert_eq!(WAKE.file_lead_seconds, 120);
  assert!(WAKE.file_lead_messages > 0);
  assert!(HANDOVER.transcript.answer.contains("{agent}"));
  assert!(CHAT_HEALTH.order.what.contains("{where}") && CHAT_HEALTH.order.check_seconds > 0);
  assert!(REST.lift_check_seconds > 0);
  assert!(RESIDENT_RUN.fold_ratio > 0.0 && RESIDENT_RUN.fold_ratio < 1.0);
  assert!(!KEEPALIVE.prompt.is_empty());
}

// A replacement's lines are each one tagged line of the system's own, and the first round of the new session names how
// it opens (docs/messages.md, 「The line grammar」).
#[test]
fn a_replacement_s_lines_are_short_and_each_names_what_it_asks() {
  let chat = &HANDOVER.chat;

  assert_eq!(chat.tag, "session");
  assert!(chat.ask.contains("{path}") && chat.handed.contains("{path}"));
  assert!(!chat.consolidate.is_empty() && !chat.clean.is_empty() && chat.clean != chat.consolidate);
  assert!(chat.lost != chat.carried && chat.carried != chat.handed);
  assert!(
    [&chat.ask, &chat.consolidate, &chat.clean, &chat.handed, &chat.carried, &chat.lost]
      .iter()
      .all(|line| !line.contains('\n'))
  );
}

#[test]
fn the_roads_roles_lines_and_providers_answer_what_the_receiver_asks() {
  assert_eq!(ROADS.record.key, "record");
  assert!(!ROADS.marks.picture.is_empty() && !ROADS.marks.voice.is_empty());
  let filling = &ROADS.filling;
  assert!(!filling.heads.is_empty() && filling.heads.iter().all(|head| !head.trim().is_empty()));
  assert!(0 < filling.default_rows && filling.default_rows <= filling.most_rows);
  assert!(ROLES.supervisor_sends() && !ROLES.sends(&["graph.read", "queue.read"]));
  assert!(RUN_LINES.composes_typed_lines("chat") && !RUN_LINES.composes_typed_lines("worker"));
  let claude = PROVIDERS.provider("claude-code").expect("claude-code is declared");
  assert_eq!((claude.record, claude.handover), (Record::Transcript, Handover::Fold));
  assert_eq!(claude.keepalive_idle_minutes, Some(40));
  assert_eq!(claude.lifetime_minutes(), Some(60), "the touch is due before the cache expires");
  let registered = PROVIDERS.provider("registered").expect("registered is declared");
  assert_eq!((registered.record, registered.handover), (Record::Endpoint, Handover::Handoff));
  assert!(!registered.own_words.is_empty());
}

#[test]
fn every_command_has_its_plain_form_first() {
  let phrases = &COMMANDS.phrases;
  let firsts = [
    (&phrases.unmute, "member:unmute"),
    (&phrases.mute, "member:mute"),
    (&phrases.notice_restart_on, "notice:restart:on"),
    (&phrases.notice_restart_off, "notice:restart:off"),
    (&phrases.photos_on, "photos:on"),
    (&phrases.photos_off, "photos:off"),
  ];

  for (said, plain) in firsts {
    assert_eq!(said.first().map(String::as_str), Some(plain));
  }
  assert!(!COMMANDS.polite_tails.is_empty() && !COMMANDS.option_suffixes.is_empty());
}

#[test]
fn a_mark_is_filled_once_and_a_mark_nothing_names_stays() {
  assert_eq!(fill_marks("{a} and {b}", &[("a", "{b}"), ("b", "two")]), "{b} and two");
  assert_eq!(fill_marks("{missing} {", &[]), "{missing} {");
}

#[test]
fn an_answer_reading_table_that_still_names_a_language_loads_and_ignores_it() {
  use receiver_policy::answer_reading::AnswerReading;

  let policy =
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../policy/answer-reading.toml"))
      .expect("the answer-reading policy reads");
  let text = format!("{policy}\n[language]\njudged_from = 4\n");
  let parsed: AnswerReading = toml::from_str(&text).expect("the old language keys load");

  assert_eq!(parsed.language.map(|language| language.judged_from), Some(4));
}
