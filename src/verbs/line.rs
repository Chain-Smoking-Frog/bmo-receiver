//! The line a verb runs in, as the process's environment says it (the agency's `docs/agent-roles.md`, 「Who a send goes out as」):
//! a process a resident program started takes the run's own variables from the run its place says is going — none
//! for a person's line — and every other process has them in its own environment.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

// The variable naming a resident program's place, whose run's variables a verb reads.
const PLACE_VARIABLE: &str = "BMO_AGENT_PLACE";

// The variable naming the agent whose round this process works in.
const AGENT_VARIABLE: &str = "BMO_RUN_AGENT";

// The variable naming the room whose round this process works in.
const CHAT_VARIABLE: &str = "BMO_RUN_CHAT";

// The job runner's own marker, set by the runner once it holds its checkout's lock.
const JOB_RUNNER_MARKER: &str = "BMO_TASK_LOCKED";

// The variables that belong to one run rather than to the program, and the prefix naming them.
const RUN_VARIABLES: [&str; 3] = ["BMO_RUN_NAME", "BMO_TASK_LOCKED", "BMO_WORK_ORDER_STEP"];
const RUN_PREFIX: &str = "BMO_RUN_";

// The run standing in a place, as much of it as a verb reads.
#[derive(Deserialize)]
struct PlaceRun {
  #[serde(default)]
  person: bool,
  #[serde(default)]
  env: BTreeMap<String, String>,
}

/// Whether a variable belongs to one run rather than to the program.
fn is_run_variable(name: &str) -> bool {
  RUN_VARIABLES.contains(&name) || name.starts_with(RUN_PREFIX)
}

/// The process's environment with its run's own variables in it.
pub fn environment(env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
  let Some(place) = env.get(PLACE_VARIABLE).filter(|place| !place.is_empty()) else {
    return env.clone();
  };
  let run = std::fs::read_to_string(Path::new(place).join("run.json"))
    .ok()
    .and_then(|text| serde_json::from_str::<PlaceRun>(&text).ok());
  let mut own: BTreeMap<String, String> = env
    .iter()
    .filter(|(name, _)| !is_run_variable(name))
    .map(|(name, value)| (name.clone(), value.clone()))
    .collect();

  if let Some(run) = run.filter(|run| !run.person) {
    own.extend(run.env);
  }

  own
}

fn process_environment() -> BTreeMap<String, String> {
  environment(&std::env::vars().collect())
}

/// The agent whose round this process works in, or none for a process no agent's round started.
pub fn agent() -> Option<String> {
  process_environment()
    .get(AGENT_VARIABLE)
    .map(|named| named.trim().to_owned())
    .filter(|named| !named.is_empty())
}

/// The session the round this process works in goes on, or none for a process no agent's round started.
pub fn session() -> Option<String> {
  process_environment()
    .get(room_calls::line::SESSION_VARIABLE)
    .map(|named| named.trim().to_owned())
    .filter(|named| !named.is_empty())
}

/// The moment the round this process works in took its words, in epoch milliseconds, or none for a process
/// no agent's round started.
pub fn began() -> Option<i64> {
  process_environment()
    .get(room_calls::line::BEGAN_VARIABLE)
    .and_then(|at| at.trim().parse().ok())
}

/// The room whose round this process works in, or none for a process no room's round started.
pub fn chat() -> Option<i64> {
  process_environment().get(CHAT_VARIABLE).and_then(|chat| chat.trim().parse().ok())
}

/// Whether a job is the one running this: a Claude Code session the job runner holds.
pub fn inside_job() -> bool {
  let set = |value: Option<&String>| value.is_some_and(|value| !value.is_empty());

  set(std::env::var("CLAUDECODE").ok().as_ref()) && set(process_environment().get(JOB_RUNNER_MARKER))
}
