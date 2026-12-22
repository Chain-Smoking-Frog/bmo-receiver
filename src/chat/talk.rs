//! A talk the owner has with the default answerer from the console about one thing he has open there — an item in the
//! item talk panel, a document in the document viewer (docs/api.md, 「Talks」, `POST /talks`). The
//! default answerer itself answers: the one session every room shares takes the message as a round of the owner's
//! private chat, in the same line as every room's rounds, and its answer is handed back to the console alone. What a
//! message is about is its subject's: the head it opens on. The session keeps its own memory of the talk, but it is
//! folded and replaced over time, so a message restates the last few messages.

use receiver_policy::fill_marks;
use receiver_policy::talk::TALK;

use super::ask::Carry;
use super::conversation::{Asking, BoxFuture, Conversations, Failure, Follower, Talking};
use super::shape;

use crate::now_ms;
use crate::receiver::Receiver;

/// One earlier message as a message restates it: whether the owner said it, and its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TalkMessage {
  pub owner: bool,
  pub text: String,
}

/// One message asked: the head the subject opens on, whose first entry is the tags its line stands under and the rest
/// the notes beside it, the messages before this one and what he says now.
#[derive(Clone, Debug)]
pub struct TalkRequest {
  pub head: Vec<String>,
  pub messages: Vec<TalkMessage>,
  pub said: String,
}

/// Why a message came back with nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TalkFailure {
  /// The rest closes the default answerer's road.
  Resting,
  Limit,
  Outage,
  Other(String),
}

/// Where one talk stands in the process: whether a message is being answered, and why the last went unanswered.
/// Neither is kept anywhere else, since a message is a round of the session rather than a row: a restart ends it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TalkState {
  pub answering: bool,
  pub failure: Option<String>,
}

/// Where every talk stands, and what takes their messages.
#[derive(Default)]
pub struct Standing {
  states: std::sync::Mutex<std::collections::HashMap<String, TalkState>>,
  taker: std::sync::OnceLock<std::sync::Arc<dyn Talking>>,
}

impl Standing {
  fn states(&self) -> std::sync::MutexGuard<'_, std::collections::HashMap<String, TalkState>> {
    self.states.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
  }

  /// What takes the messages from now on; the first given stands.
  pub fn hold(&self, taker: std::sync::Arc<dyn Talking>) {
    let _ = self.taker.set(taker);
  }

  pub fn taker(&self) -> Option<std::sync::Arc<dyn Talking>> {
    self.taker.get().cloned()
  }

  /// Where one talk stands now.
  pub fn state(&self, key: &str) -> TalkState {
    self.states().get(key).cloned().unwrap_or_default()
  }

  /// The talk taken into a message send, where it is not on one already: whether it was.
  pub fn begin(&self, key: &str) -> bool {
    let mut states = self.states();
    let state = states.entry(key.to_owned()).or_default();

    if state.answering {
      return false;
    }

    *state = TalkState {
      answering: true,
      failure: None,
    };

    true
  }

  /// The talk's send over, with why it went unanswered where it did.
  pub fn end(&self, key: &str, failure: Option<String>) {
    self.states().insert(
      key.to_owned(),
      TalkState {
        answering: false,
        failure: failure.clone(),
      },
    );
  }
}

/// Words clipped to so many characters, an ellipsis marking the cut.
pub fn clip(text: &str, limit: usize) -> String {
  if text.chars().count() <= limit {
    text.to_owned()
  } else {
    format!("{}…", text.chars().take(limit).collect::<String>())
  }
}

/// The message as the session reads it: one line of the system's own, under the tags the head's first entry names,
/// at the moment `at`, holding what he says now, then the head's other entries and the last few messages restated,
/// each as a note on a line of its own. The owner's name and the default answerer's label stand in the notes in
/// place of the policy's marks.
pub fn prompt(
  head: &[String],
  messages: &[TalkMessage],
  said: &str,
  owner: &str,
  agent: &str,
  at: i64,
) -> String {
  let (tags, rest) = head.split_first().map_or(("", &[][..]), |(tags, rest)| (tags.as_str(), rest));
  let mut notes: Vec<String> = rest.to_vec();
  let earlier = &messages[messages.len().saturating_sub(TALK.messages_given)..];
  let names = [("owner", owner), ("agent", agent)];

  for message in earlier {
    let speaker = fill_marks(if message.owner { &TALK.owner } else { &TALK.agent }, &names);
    let words = shape::indented(&clip(&message.text, TALK.message_clip));

    notes.push(fill_marks(&TALK.before, &[("speaker", &speaker), ("text", &words)]));
  }

  shape::line(tags, at, said, &notes)
}

/// An item as its talk's head names it.
pub struct ItemTopic {
  pub id: i64,
  pub title: String,
  pub done: bool,
  pub merged_into: Option<i64>,
  pub held: bool,
  /// Why it is held, where it is: `stop`, `pause`, `failure` or any other hold.
  pub hold: Option<String>,
  /// Whether a run of it still ends while it is held.
  pub stopping: bool,
  pub approved: bool,
  pub status: String,
}

/// What the item's state is called in its talk's head.
pub fn item_state(item: &ItemTopic) -> String {
  let states = &TALK.item.states;

  if item.done {
    return states.done.clone();
  }

  if let Some(into) = item.merged_into {
    return fill_marks(&states.merged, &[("into", &into.to_string())]);
  }

  if item.held {
    return match (item.hold.as_deref(), item.stopping) {
      (Some("stop"), true) => states.stop_pending.clone(),
      (Some("stop"), false) => states.stop.clone(),
      (Some("pause"), true) => states.pause_pending.clone(),
      (Some("pause"), false) => states.pause.clone(),
      (_, true) => states.held_pending.clone(),
      (Some("failure"), false) => states.held_failure.clone(),
      _ => states.held.clone(),
    };
  }

  if item.approved { item.status.clone() } else { states.waiting.clone() }
}

/// The talk about one item: its record is not copied in, since the session reads it with the queue tool's
/// `todo_show` as it stands now.
pub fn item_request(item: &ItemTopic, messages: Vec<TalkMessage>, said: String) -> TalkRequest {
  let id = item.id.to_string();
  let state = item_state(item);

  TalkRequest {
    head: vec![
      fill_marks(&TALK.item.tag, &[("id", id.as_str())]),
      fill_marks(&TALK.item.note, &[("title", item.title.as_str()), ("state", state.as_str())]),
    ],
    messages,
    said,
  }
}

/// A document as its talk's head names it: its name, its root's label and writer, its file here and the
/// version he was reading, and the passage he selected under its heading.
pub struct DocumentTopic {
  pub document: String,
  pub label: String,
  pub writer: String,
  pub file: String,
  pub version: String,
  pub heading: Option<String>,
  pub passage: Option<String>,
  pub translated: bool,
}

/// The talk about one document: its tags and a note naming it, then the passage he selected, where he selected one,
/// as a note of its own.
pub fn document_request(topic: &DocumentTopic, messages: Vec<TalkMessage>, said: String) -> TalkRequest {
  let lines = &TALK.document;
  let version: String = topic.version.chars().take(12).collect();
  let mut head = vec![
    fill_marks(&lines.tag, &[("file", topic.file.as_str())]),
    fill_marks(
      &lines.note,
      &[
        ("document", topic.document.as_str()),
        ("label", topic.label.as_str()),
        ("writer", topic.writer.as_str()),
        ("version", version.as_str()),
      ],
    ),
  ];

  if let Some(passage) = &topic.passage {
    let translated = if topic.translated { lines.translated.as_str() } else { "" };
    // The heading goes inside the note that names it.
    let under = match &topic.heading {
      Some(heading) => fill_marks(&lines.under, &[("heading", heading)]),
      None => String::new(),
    };
    let text = shape::indented(&clip(passage, lines.passage_clip));

    head.push(fill_marks(
      &lines.passage,
      &[("under", &under), ("translated", translated), ("text", &text)],
    ));
  }

  TalkRequest {
    head,
    messages,
    said,
  }
}

/// The talk about anything a caller names: the kind of thing it is, the words the caller writes about it and the
/// fields it hands, each a note, with no kind enumerated here. A caller's own subject needs no code in the
/// receiver.
pub fn general_request(
  kind: &str,
  heading: Option<&str>,
  fields: &serde_json::Map<String, serde_json::Value>,
  messages: Vec<TalkMessage>,
  said: String,
) -> TalkRequest {
  let mut head = vec![fill_marks(&TALK.about.tag, &[("kind", kind)])];

  if let Some(heading) = heading.filter(|line| !line.trim().is_empty()) {
    head.push(format!("about: {}", shape::indented(heading)));
  }

  for (name, value) in fields {
    let written = value.as_str().map(str::to_owned).unwrap_or_else(|| value.to_string());

    head.push(format!("{name}: {}", shape::indented(&written)));
  }

  TalkRequest {
    head,
    messages,
    said,
  }
}

/// A round's failure as the talk reads it: a limit, an outage, or the reason beside it, a stop among them.
fn failure_of(failure: Failure) -> TalkFailure {
  match failure {
    Failure::Limit => TalkFailure::Limit,
    Failure::Outage => TalkFailure::Outage,
    Failure::Stopped => TalkFailure::Other("stopped".to_owned()),
    Failure::Transport(why)
    | Failure::Failed(why)
    | Failure::Engine { reason: why, .. }
    | Failure::Cut { why, .. } => TalkFailure::Other(why.clone()),
  }
}

/// A talk's round as the default answerer's conversations take it: the round restated and asked of the session
/// the owner's chat resumes, whose answer is handed back rather than sent. The conversations hold their round
/// around it.
pub async fn answer(
  conversations: &Conversations,
  request: &TalkRequest,
) -> Result<Option<String>, TalkFailure> {
  // Every use here is the private room of the account the agent belongs to: the talk runs as a round of it.
  let owners = conversations
    .own_account_room()
    .await
    .ok_or_else(|| TalkFailure::Other("the account the agent belongs to has no private room".into()))?;
  let receiver = conversations.receiver();

  // The talk is a round of the owner's chat, so the rest is read off the default answerer's own road: a round on
  // a road the rest closes could only fail, and the talk keeps no words to answer once it lifts.
  if conversations.road_rests().await {
    return Err(TalkFailure::Resting);
  }

  let said = request.said.clone();
  let names = (receiver.owner_name(owners).await, agent_label(&receiver, conversations.agent()).await);
  let written = prompt(&request.head, &request.messages, &said, &names.0, &names.1, now_ms());
  let held = conversations.held_session(owners).await;
  let asking = Asking {
    chat_id: owners,
    session: held.session.clone().unwrap_or_default(),
    prompt: written,
    via: None,
    answers: Vec::new(),
    began: now_ms(),
    context: vec![],
    standing: false,
    once: false,
    handoff: false,
  };
  let follower = Follower::new(conversations, owners);
  let carried = Carry::new(receiver).carries(&asking, &held, &follower).await;

  Ok(match carried {
    Ok(reply) => Some(crate::form::strip_prompt_scaffolding(&reply.text)),
    // A round that failed while the rest closes the road failed for the rest.
    Err(_) if conversations.road_rests().await => return Err(TalkFailure::Resting),
    Err(failure) => return Err(failure_of(failure)),
  })
}

// The default answerer's conversations take a talk's rounds, behind whatever round is running.
impl Talking for Conversations {
  fn talk<'a>(&'a self, request: &'a TalkRequest) -> BoxFuture<'a, Result<Option<String>, TalkFailure>> {
    Box::pin(Conversations::talk(self, request))
  }
}

/// The default answerer's registered label, which its own words are called by.
async fn agent_label(receiver: &Receiver, agent: &str) -> String {
  receiver
    .agents()
    .await
    .ok()
    .and_then(|listed| listed.agents.iter().find(|one| one.name == agent).and_then(|one| one.label.clone()))
    .unwrap_or_else(|| agent.to_owned())
}
