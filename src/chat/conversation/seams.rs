//! What a conversation is given to work through, and what goes in and out over those seams.

use super::*;

/// What a round asks of what stands around the conversations: the rows that ride a room's next round, and a room
/// shown typing.
pub trait Hooks: Send + Sync + 'static {
  fn riders(&self, agent: &str, chat_id: i64) -> BoxFuture<'_, ()>;
  fn typing(&self, agent: &str, chat_id: i64, on: bool) -> BoxFuture<'_, ()>;
}

/// Why a round's send did not answer: it was stopped, it failed outright, or the session's engine ended it with an
/// error, of the kind the engine named where it named one.
/// The agency carries the send and answers with its fault; the rest of the road's reason is the agency's to tell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
  Stopped,
  Transport(String),
  Failed(String),
  Engine {
    reason: String,
    kind: Option<String>,
  },
  /// The round was cut before it ended, not broken: the agency went away under it, or the rest closed its road. Its
  /// round is continued in its room (docs/bmo-window.md, 「Quiet instruction」).
  Cut {
    by: CutBy,
    why: String,
  },
}

/// What cut a round's send before it ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CutBy {
  /// The agency lost the round's send: it went away under it, answered nothing, or kept no end of it.
  Agency,
  /// The rest closed the agent's road while the round worked.
  Rest,
}

impl CutBy {
  /// The word the round's end and its continuation name the cause by.
  pub fn word(self) -> &'static str {
    match self {
      CutBy::Agency => "agency",
      CutBy::Rest => "rest",
    }
  }
}

impl Failure {
  /// Whether the failure counts against the rows and the words its round took: one the agency answered, or a step
  /// of the receiver's own; never one where the agency was unreachable, a rest, or a stop asked
  /// (docs/bmo-window.md, 「Quiet instruction」).
  pub fn counted(&self) -> bool {
    matches!(self, Failure::Failed(_) | Failure::Engine { .. })
  }

  /// The failure as the round's line says it.
  pub fn reason(&self) -> String {
    match self {
      Failure::Stopped => "stopped".to_owned(),
      Failure::Transport(why)
      | Failure::Failed(why)
      | Failure::Engine { reason: why, .. }
      | Failure::Cut { why, .. } => why.clone(),
    }
  }

  /// The failure as a person reading the journal or the round's record is told it: what the round's line says,
  /// and where a round ended with no reason named, the round log's own words for that, `none given`.
  pub fn said(&self) -> String {
    let said = self.reason();

    if said.trim().is_empty() { crate::chat::round_log::NO_REASON.to_owned() } else { said }
  }
}

/// A round's answer as the round reads it: its words, the mode it answered in, the session it went out on, what
/// the session now holds against the window it holds it in, the run whose log holds its calls and what the session
/// held as the round went out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply {
  pub text: String,
  pub mode: Option<String>,
  pub account: Option<String>,
  pub session: Option<String>,
  pub context_tokens: Option<i64>,
  pub context_window: Option<i64>,
  /// The share of the window the session folds at, its supervisor's compaction threshold as the agency
  /// gives it.
  pub fold_ratio: Option<f64>,
  /// Whether the session's program carries its own fold, as the agency says.
  pub folds_itself: bool,
  /// Whether the session's program compacted it inside the send.
  pub compacted: bool,
  pub replaced: Vec<SessionReason>,
  pub run: Option<String>,
  /// What the session held as the round went out, which what a round read is counted from.
  pub before: crate::chat::round_log::Before,
}

impl Reply {
  /// The share of its window the session's context now fills, where the agency told both.
  pub fn context_ratio(&self) -> Option<f64> {
    match (self.context_tokens, self.context_window) {
      (Some(tokens), Some(window)) if window > 0 => Some(tokens as f64 / window as f64),
      _ => None,
    }
  }
}

/// What a conversation keeps of the session its room's rounds go on: the session it resumes, why it was replaced,
/// what it holds of its context and the message its rounds have read up to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
  /// The lane the session is kept for, by its key: the agent's name for its main lane, an own room's key for a room
  /// keeping a program of its own (docs/unified-bmo.md, 「A room with a program of its own」).
  pub lane: String,
  pub chat_id: i64,
  pub session: Option<String>,
  pub account: Option<String>,
  pub context_tokens: Option<i64>,
  pub replaced: Vec<SessionReason>,
  pub last_consumed_id: Option<i64>,
}

/// What a round hands the session: the composed prompt, the room its round answers in, the road it answers on,
/// the messages it answers and when it took them. The carrying fills what the session's own program needs
/// beside these — its room block — from the receiver's own parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asking {
  pub chat_id: i64,
  pub session: String,
  pub prompt: String,
  pub via: Option<String>,
  pub answers: Vec<i64>,
  pub began: i64,
  /// What the round was built with, each document by its source and its path, which the carrying writes down
  /// beside its run.
  pub context: Vec<(String, String)>,
  /// The round goes on the session as it stands, and no replacement is judged for it: a situation note is written
  /// by the session that answered in the room, whatever is about to become of that session.
  pub standing: bool,
  /// The send is tried once: one the agency does not take fails at once rather than being sent again, since a fold
  /// waits on it.
  pub once: bool,
  /// The round belongs to a handover of the session it goes into, which its send says.
  pub handoff: bool,
}

/// What carries a composed round into the agent's session and answers with what the session said. The agency
/// carries the round; its answer comes back as the round's end. Filled by the module that owns the carrying.
pub trait Carrying: Send + Sync {
  fn carry<'a>(
    &'a self,
    asking: &'a Asking,
    held: &'a Held,
    follower: &'a Follower,
  ) -> BoxFuture<'a, Result<Reply, Failure>>;
}

/// What sends the agent's own words into a room it answers, on the road the round answers on: the number of the
/// message it went out as and its words, or why nothing went out. Filled by the module that owns the send.
pub trait Sending: Send + Sync {
  fn send<'a>(
    &'a self,
    receiver: &'a Receiver,
    outgoing: &'a crate::chat::reply::OutgoingReply,
  ) -> BoxFuture<'a, Result<Sent, Unsent>>;
}

/// What writes a session's and its road's records as a round went out, and what folds a session past its window.
/// Filled by the modules that own the notes and the fold.
pub trait Noting: Send + Sync {
  fn note<'a>(
    &'a self,
    receiver: &'a Receiver,
    agent: &'a str,
    held: &'a Held,
    reply: &'a Reply,
    ms: i64,
  ) -> BoxFuture<'a, ()>;
  fn fold<'a>(
    &'a self,
    receiver: &'a Receiver,
    agent: &'a str,
    chat_id: i64,
    held: &'a Held,
    conversations: &'a Conversations,
  ) -> BoxFuture<'a, ()>;
}

/// The health of the rooms' sessions as the conversations read it: whether a room has fallen silent or the rest
/// closes the agent's road, the order a broken run raises, and the minute the failure orders are looked over on.
/// Filled by the module that owns the health.
pub trait Health: Send + Sync {
  fn silenced<'a>(&'a self, receiver: &'a Receiver, agent: &'a str, chat_id: i64) -> BoxFuture<'a, bool>;
  fn road_rests<'a>(&'a self, receiver: &'a Receiver, agent: &'a str) -> BoxFuture<'a, bool>;
  fn failed<'a>(
    &'a self,
    receiver: &'a Receiver,
    agent: &'a str,
    chat_id: i64,
    failure: &'a Failure,
  ) -> BoxFuture<'a, ()>;
}

/// What a round's answer went out as, where it went out: the number of its message and its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sent {
  pub message_id: i64,
  pub text: String,
}

/// Why an answer did not reach its room: the reason, and whether the send failed after it may have reached the
/// chat service, so the room may hold it though no number came back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsent {
  pub reason: String,
  pub may_have_gone: bool,
  /// Whether the send was held back on purpose: its reason is the answer, and it is not tried again.
  pub held: bool,
}

impl Unsent {
  /// A send that proved nothing reached the room.
  pub fn nothing_went(reason: impl Into<String>) -> Self {
    Unsent {
      reason: reason.into(),
      may_have_gone: false,
      held: false,
    }
  }

  /// A send held back before anything went out, `refusal` telling its asker why.
  pub fn held_back(refusal: impl Into<String>) -> Self {
    Unsent {
      held: true,
      ..Self::nothing_went(refusal)
    }
  }
}

/// What a round of a console talk is asked with, and what it answers with (docs/unified-bmo.md, 「Console
/// conversation in the private chat」): the conversations take it as a round of the owner's private chat.
pub trait Talking: Send + Sync {
  fn talk<'a>(&'a self, request: &'a TalkRequest) -> BoxFuture<'a, Result<Option<String>, TalkFailure>>;
}

/// The touch of the quiet rooms' sessions, on the idle stretch the keeper names where it shortens it
/// (docs/bmo-window.md, 「The touch」): the conversations take it behind whatever round is running. The replacement
/// an agent's one session owes is made the same way, where the agent is quiet (docs/unified-bmo.md, 「Replacing the
/// session」).
pub trait Touching: Send + Sync {
  fn touch<'a>(
    &'a self,
    receiver: &'a Receiver,
    agent: &'a str,
    idle_override_ms: Option<i64>,
  ) -> BoxFuture<'a, Result<TouchAnswer, Fault>>;

  /// The replacement the agent's one session owes made now where the agent is quiet: true where one was made,
  /// false where none was owed or a round holds the lock, which makes it once it ends.
  fn settle_owed<'a>(&'a self, receiver: &'a Receiver, agent: &'a str) -> BoxFuture<'a, bool>;

  /// The agent's standing session asked for its handoff, or to close clean, ahead of a fresh session the agency
  /// opens, behind any round of the agent's: the file it wrote, none where it had no session to ask, wrote nothing
  /// or closed clean. `asked` names the room, and the cause and the asker the room's line names.
  fn hand_off<'a>(
    &'a self,
    receiver: &'a Receiver,
    agent: &'a str,
    asked: crate::chat::handoff::Request,
  ) -> BoxFuture<'a, Result<Option<crate::chat::handoff::Handoff>, Failure>>;
}

/// What the window hands a line a person typed into the agent's program (docs/bmo-window.md, 「A line typed into
/// the program」): the conversations compose it as a round of the owner's private chat.
pub trait Typing: Send + Sync {
  fn typed_line<'a>(
    &'a self,
    receiver: &'a Receiver,
    agent: &'a str,
    text: &'a str,
    session_id: &'a str,
    at_ms: i64,
  ) -> BoxFuture<'a, Result<String, Fault>>;
}

/// What the conversations' own clock looks over on the health policy's minute, for as long as the process stands
/// (docs/answer-checks.md). Filled by the module that owns the failure orders.
pub trait Orders: Send + Sync {
  fn check_failure_orders(&self, receiver: &Receiver, agent: &str);
}

/// What became of words pushed into a working round: the round took them, its program waits on a person, or they
/// did not go in. The carrying reads the agency's answer to the push and names one of these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AsideOutcome {
  Delivered,
  Waiting,
  Refused,
}

/// The words a working round is offered and the numbers of the room messages they carry, which the send answers
/// beside the ones it began with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
  pub words: String,
  pub answers: Vec<i64>,
  /// Whether the working program reads them at once rather than at its next step: a live talk's part is among them.
  pub now: bool,
}

/// What a working round is offered words through: the words that came for the lane's rooms, composed, where it
/// still takes some, and what became of them once the agency answered.
pub trait Aside: Send + Sync {
  fn offer(&self) -> BoxFuture<'_, Option<Offer>>;

  /// The room's stored files `words` name, which go with them (docs/room-files.md, 「Message files」); none where
  /// the round stands in no room.
  fn files<'a>(&'a self, _words: &'a str) -> BoxFuture<'a, Vec<String>> {
    Box::pin(async { vec![] })
  }

  fn settle(&self, outcome: AsideOutcome) -> BoxFuture<'_, ()>;
}

impl From<Said> for AsideOutcome {
  fn from(said: Said) -> Self {
    match said {
      Said::Delivered => Self::Delivered,
      Said::Waiting => Self::Waiting,
      Said::Refused => Self::Refused,
    }
  }
}
