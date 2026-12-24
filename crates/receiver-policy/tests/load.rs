//! Every part of the policy reads as its type, every file under `policy/` is a part, and the lines carry the marks
//! their readers fill (docs/policy.md).

use receiver_policy::alerts::ALERTS;
use receiver_policy::answer_reading::ANSWER_READING;
use receiver_policy::brain_signals::BRAIN_SIGNALS;
use receiver_policy::chat_health::CHAT_HEALTH;
use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::commands::COMMANDS;
use receiver_policy::files::FILES;
use receiver_policy::fill_marks;
use receiver_policy::handover::HANDOVER;
use receiver_policy::keepalive::KEEPALIVE;
use receiver_policy::kept::KEPT;
use receiver_policy::open_files::OPEN_FILES;
use receiver_policy::output_language::OUTPUT_LANGUAGE;
use receiver_policy::owner_facts::OWNER_FACTS;
use receiver_policy::person_joins::PERSON_JOINS;
use receiver_policy::presence::PRESENCE;
use receiver_policy::providers::{Handover, PROVIDERS};
use receiver_policy::resends::RESENDS;
use receiver_policy::resident_run::RESIDENT_RUN;
use receiver_policy::rest::REST;
use receiver_policy::restart::RESTART;
use receiver_policy::roads::ROADS;
use receiver_policy::roles::ROLES;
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
  let _ = (&*RESIDENT_RUN, &*REST, &*RESTART, &*ROADS, &*ROLES, &*SCRIPTS);
  let _ = (&*ALERTS, &*ANSWER_READING, &*KEPT, &*OPEN_FILES, &*PRESENCE);
  let _ = (&*TALK, &*WAKE, &*OWNER_FACTS, &*TOOL_HOST, &*VOICE_BRIEFING);
  let _ = (&*PERSON_JOINS, &*RESENDS, &*OUTPUT_LANGUAGE, &*BRAIN_SIGNALS);

  vec![
    "alerts.toml",
    "answer-reading.toml",
    "brain-signals.toml",
    "chat-health.toml",
    "chat-round.toml",
    "commands.toml",
    "files.toml",
    "fixed-lines.toml",
    "handover.toml",
    "keepalive.toml",
    "kept.toml",
    "open-files.toml",
    "output-language.toml",
    "owner-facts.toml",
    "person-joins.toml",
    "presence.toml",
    "providers.toml",
    "resends.toml",
    "resident-run.toml",
    "rest.toml",
    "restart.toml",
    "roads.toml",
    "roles.toml",
    "room-moves.toml",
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
fn the_roads_roles_lines_and_providers_answer_what_the_receiver_asks() {
  assert_eq!(ROADS.record.key, "record");
  assert!(!ROADS.marks.picture.is_empty() && !ROADS.marks.voice.is_empty());
  let filling = &ROADS.filling;
  assert!(!filling.heads.is_empty() && filling.heads.iter().all(|head| !head.trim().is_empty()));
  assert!(0 < filling.default_rows && filling.default_rows <= filling.most_rows);
  assert!(ROLES.supervisor_sends() && !ROLES.sends(&["graph.read", "queue.read"]));
  let claude = PROVIDERS.provider("claude-code").expect("claude-code is declared");
  assert_eq!(claude.handover, Handover::Fold);
  assert_eq!(claude.keepalive_idle_minutes, Some(40));
  assert_eq!(claude.lifetime_minutes(), Some(60), "the touch is due before the cache expires");
  let registered = PROVIDERS.provider("registered").expect("registered is declared");
  assert_eq!(registered.handover, Handover::Handoff);
}

#[test]
fn a_mark_is_filled_once_and_a_mark_nothing_names_stays() {
  assert_eq!(fill_marks("{a} and {b}", &[("a", "{b}"), ("b", "two")]), "{b} and two");
  assert_eq!(fill_marks("{missing} {", &[]), "{missing} {");
}
