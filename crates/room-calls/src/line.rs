//! The line a call of the receiver's tool is made in, read afresh from the call's session record
//! (docs/chat-mcp.md, 「Call context」), and the refusal of a round its agent's reset overtook (docs/wake.md,
//! 「An agent's reset」): a round begun at or before the agent's reset point does nothing more, whichever tool
//! it calls. The tool host hands the line's variables whole — its own run's, overlaid by the run a resident
//! program's place names — and the receiver, which keeps each agent's point as the agency's cut-off names
//! it, judges the round by the moment it began.

use std::collections::BTreeMap;

/// The run variable naming the agent the call is for.
pub const AGENT_VARIABLE: &str = "BMO_RUN_AGENT";

/// The run variable carrying the moment the round took its words, in unix milliseconds.
pub const BEGAN_VARIABLE: &str = "BMO_RUN_BEGAN";

/// The run variable naming the room the round answers.
pub const CHAT_VARIABLE: &str = "BMO_RUN_CHAT";

/// The run variable naming the road the round answers its room on.
pub const VIA_VARIABLE: &str = "BMO_RUN_VIA";

/// The run variable naming the messages the round answers, by their ids, separated by commas.
pub const MESSAGES_VARIABLE: &str = "BMO_RUN_MESSAGES";

/// The variable naming the run the call keeps its records under.
pub const RUN_NAME_VARIABLE: &str = "BMO_RUN_NAME";

/// The session the call's line goes on, by the id the agency gives it.
pub const SESSION_VARIABLE: &str = "BMO_RUN_SESSION";

/// The job runner's own marker, set once it holds its checkout's lock: a run carrying it is a job's.
pub const JOB_VARIABLE: &str = "BMO_TASK_LOCKED";

/// What a call that needs a room and reads none is refused with.
pub const NO_ROOM: &str =
  "this call was made outside any round, so it has no room to act in: name one with chat";

/// What a send naming no room is refused with.
pub const UNNAMED_ROOM: &str =
  "name the room with chat: a send goes to no room by default, not even this round's own";

/// Where an agent's reset point is kept among the receiver's settings: the moment its last reset cut it off
/// at, in unix milliseconds.
pub fn reset_point_key(agent: &str) -> String {
  format!("reset_point:{agent}")
}

/// Whether the point overtakes a round begun at `began`.
pub fn overtakes(point: Option<i64>, began: i64) -> bool {
  point.is_some_and(|point| began <= point)
}

/// The words a call of an overtaken round is refused with.
pub fn overtaken_refusal(agent: &str) -> String {
  format!(
    "{agent} was reset after this round began, so nothing the round does is kept any more: end the round without another call"
  )
}

/// What a call reads of its line: the agent it is, the moment it took its words, the room it answers and the road
/// it answers on, the messages it answers, the run it keeps its records under, and whether a job runs it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
  pub agent: Option<String>,
  /// In unix milliseconds.
  pub began: Option<i64>,
  pub chat: Option<i64>,
  pub via: Option<String>,
  pub messages: Vec<i64>,
  pub run_name: Option<String>,
  pub session: Option<String>,
  pub job: bool,
}

/// The room a call acts in, and the road it goes out on where the line names one for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Room {
  pub chat: i64,
  pub via: Option<String>,
}

impl Line {
  /// The line the record's call is made in, out of the variables the tool host hands the call.
  pub fn of(variables: &BTreeMap<String, String>) -> Self {
    let named = |name: &str| -> Option<String> {
      variables
        .get(name)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
    };

    Self {
      agent: named(AGENT_VARIABLE),
      began: named(BEGAN_VARIABLE).and_then(|at| at.trim().parse().ok()),
      chat: named(CHAT_VARIABLE).and_then(|chat| chat.trim().parse().ok()),
      via: named(VIA_VARIABLE),
      messages: named(MESSAGES_VARIABLE)
        .unwrap_or_default()
        .split(',')
        .filter_map(|one| one.trim().parse().ok())
        .collect(),
      run_name: named(RUN_NAME_VARIABLE),
      session: named(SESSION_VARIABLE),
      job: named(JOB_VARIABLE).is_some(),
    }
  }

  /// The room a call acts in, the one it named. The round's road goes with the round's own room alone; a call
  /// addressed to another room goes out on that room's own road.
  pub fn room(&self, named: i64) -> Room {
    let own = Some(named) == self.chat;

    Room {
      chat: named,
      via: if own { self.via.clone() } else { None },
    }
  }
}
