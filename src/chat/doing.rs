//! What a send does now, read off its round's picture for the loop told to the rooms (docs/receiver.md, 「The event
//! stream」).

use receiver_policy::chat_round::CHAT_ROUND;

use super::progress::{RunAction, RunProgress};
use super::talk::clip;

// How many characters of a call's text are kept, an ellipsis marking the cut.
const CALL_CHARS: usize = 1_000;

/// The state a send is in, the tokens it wrote, the last line it said and the calls it is at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Doing {
  pub state: &'static str,
  pub tokens: i64,
  pub said: Option<String>,
  pub tools: Vec<DoingTool>,
}

/// One call a send is at, its `state` none while it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DoingTool {
  pub name: Option<String>,
  pub text: String,
  pub state: Option<String>,
}

impl Default for Doing {
  fn default() -> Self {
    Self {
      state: "thinking",
      tokens: 0,
      said: None,
      tools: Vec::new(),
    }
  }
}

impl Doing {
  /// What the picture says is done now, `open` being the kind of the block still being written.
  pub fn of(progress: &RunProgress, open: Option<&str>) -> Self {
    let writing = match open {
      Some("thinking") => Some("thinking"),
      Some("text") => Some("writing"),
      _ => None,
    };
    let calls: Vec<&RunAction> = progress.actions.iter().filter(|action| action.kind == "tool").collect();
    let running: Vec<&RunAction> = calls.iter().copied().filter(|call| call.state.is_none()).collect();
    let state = match (writing, running.last()) {
      (Some(state), _) => state,
      (None, Some(call)) => state_of(call.name.as_deref()),
      (None, None) if progress.phase != "tool" => progress.phase,
      // A pane program names its tool and files no call of it.
      (None, None) if calls.is_empty() => state_of(progress.tool.as_deref()),
      (None, None) => "thinking",
    };
    // A call that just ended stays in sight until the send moves on.
    let shown = match calls.last() {
      Some(last) if running.is_empty() && writing.is_none() && progress.phase == "tool" => vec![*last],
      _ => running,
    };

    Self {
      state,
      tokens: progress.output_tokens(),
      said: progress.said.last().map(|line| line.text.clone()),
      tools: shown
        .into_iter()
        .map(|call| DoingTool {
          name: call.name.clone(),
          text: clip(&call.text, CALL_CHARS),
          state: call.state.clone(),
        })
        .collect(),
    }
  }
}

// The state a call of the tool puts a send in.
fn state_of(tool: Option<&str>) -> &'static str {
  let name = tool.unwrap_or_default().to_lowercase();
  let kinds = &CHAT_ROUND.loops.tools;

  [
    ("command", &kinds.command),
    ("reading", &kinds.reading),
    ("editing", &kinds.editing),
    ("searching", &kinds.searching),
    ("web", &kinds.web),
  ]
  .into_iter()
  .find(|(_, tools)| tools.contains(&name))
  .map_or("tool", |(state, _)| state)
}
