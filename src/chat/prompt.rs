//! What a round of BMO's chat session is handed (docs/bmo-window.md, 「What every round carries」): the lines the
//! room's catch-up gives where its window opens again, then the batch's chat lines and the quiet instructions' lines
//! in the order they arrived (docs/messages.md, 「The line grammar」). A round carries no head, scope, count or
//! closing line of its own.

use std::collections::HashSet;

use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::fill_marks;

use super::answer_watch::watch_lines;
use super::cache::{self, Route};
use super::conversation::unified_session;
use super::lane::Lane;
use super::output_language;
use super::room_brief;
use super::shape::{Reading, sends};
use crate::Fault;
use crate::receiver::{Inbound, Receiver, rows};

/// What a round is composed for: its room, the words it reads, its quiet instructions with the rows they carry, and
/// what the conversation knows of the round.
pub struct Round<'a> {
  /// The agent whose round it is.
  pub agent: &'a str,
  /// The lane the round goes on, by its key: the agent's name for its main lane, an own room's key for a room
  /// keeping a program of its own (docs/unified-bmo.md, 「A room with a program of its own」).
  pub lane: &'a str,
  pub chat_id: i64,
  pub batch: &'a [Inbound],
  pub instructions: &'a [String],
  pub instruction_ids: &'a [i64],
  /// Whether this is the conversation's first asking, which carries what the session missed.
  pub first_call: bool,
  /// The session the round goes on in, which says whether a unified session has seen this room.
  pub session: Option<&'a str>,
  /// The room's words not yet taken, which the prompt does not show.
  pub pending: &'a HashSet<i64>,
}

/// A round's prompt, with what it read.
pub struct Composed {
  pub prompt: String,
  pub context: Vec<(String, String)>,
  /// The room's messages carried into the prompt as past conversation, by their numbers.
  pub archived: Vec<i64>,
  /// The languages line the prompt carries, recorded once the round's send is taken.
  pub told: Option<output_language::Told>,
  /// The room brief's line the prompt carries, recorded once the round's send is taken.
  pub briefed: Option<room_brief::Told>,
}

// Whether the round opens on a session that does not hold the room's conversation: a handover, to a session the
// agency never opened or one this round will replace, or a return to a room the agent's one session has not
// answered in (docs/instruction.md, 「The round」; docs/unified-bmo.md, 「The system prompt and the room
// switch」).
async fn opening_round(
  receiver: &Receiver,
  round: &Round<'_>,
  standing: Option<&str>,
) -> Result<bool, Fault> {
  let state = match standing {
    Some(session) => receiver.units().agency.state(session).await.unwrap_or_default(),
    None => Default::default(),
  };

  if !state.generation.as_i64().is_some_and(|generation| generation > 0) {
    return Ok(true);
  }

  if !unified_session(receiver, round.agent).await && !linked(round) {
    return Ok(false);
  }

  let seen = match standing {
    Some(session) => rows::session_saw(receiver.db(), session, round.chat_id).await?,
    None => false,
  };

  if !seen {
    return Ok(true);
  }

  // A session this round replaces is a handover too, though the old one still stands and holds this room.
  let asked = Route {
    provider: state.provider.clone().unwrap_or_default(),
    model: state.model.clone().unwrap_or_default(),
    session: standing.map(str::to_owned),
    transcript: None,
  };

  Ok(
    cache::reset_reason(receiver.db(), round.lane, &asked, &state)
      .await
      .ok()
      .flatten()
      .is_some(),
  )
}

// Whether the round's lane is another room's own, its session serving several rooms whatever the supervisor's scope.
fn linked(round: &Round<'_>) -> bool {
  Lane::of_key(round.lane).own_room().is_some_and(|room| room != round.chat_id)
}

// What the session missed, the agent's own lines left out of every round's (docs/bmo-window.md, 「What every round
// carries」): everything since the agent last answered on a round that opens or returns, and on an ordinary round
// the messages after the read marker no round handed it; the batch's own messages are shown a few lines further
// on. A session fresh to the room is handed the room's recent messages instead, so it can carry on before
// answering; a window that was off and opens again is handed the unread since the read marker as one block.
async fn archived(
  receiver: &Receiver,
  round: &Round<'_>,
  standing: Option<&str>,
  opening: bool,
  fresh: bool,
) -> Result<Vec<Inbound>, Fault> {
  let db = receiver.db();
  let last_read = rows::last_read(db, round.chat_id).await?;

  // A later call of the round carries only what no earlier round handed it yet; a round no room's words opened carries
  // none, since words that called nobody are no round's to answer and wait for the next window to open.
  if !opening {
    return if round.batch.is_empty() {
      Ok(vec![])
    } else {
      never_handed(db, round, last_read).await
    };
  }

  let many_rooms = unified_session(receiver, round.agent).await || linked(round);
  let seen = match standing {
    Some(session) if many_rooms => rows::session_saw(db, session, round.chat_id).await?,
    _ => false,
  };
  let context = match last_read {
    Some(last) if !fresh && !(many_rooms && !seen) => {
      rows::messages_after(db, round.chat_id, last, "").await?
    }
    _ => rows::recent_messages(db, round.chat_id, CHAT_ROUND.recent_messages, "").await?,
  };
  let batch: HashSet<i64> = round.batch.iter().map(|message| message.message_id).collect();
  let agents = rows::agent_lines(db, round.chat_id, &context).await?;
  let is_own = |id: i64| agents.get(&id).is_some_and(|agent| agent == round.agent);

  Ok(
    context
      .into_iter()
      .filter(|message| !batch.contains(&message.message_id) && !is_own(message.message_id))
      .collect(),
  )
}

// The messages after the room's read marker that an ordinary round's session was never handed: those of nobody
// calling the agent, which no round put in, the agent's own and the round's batch left out. A room with no read
// marker has none such, since its first round opens.
async fn never_handed(
  db: &sea_orm::DatabaseConnection,
  round: &Round<'_>,
  last_read: Option<i64>,
) -> Result<Vec<Inbound>, Fault> {
  let Some(last) = last_read else {
    return Ok(vec![]);
  };
  let batch: HashSet<i64> = round.batch.iter().map(|message| message.message_id).collect();
  let after: Vec<Inbound> = rows::messages_after(db, round.chat_id, last, "")
    .await?
    .into_iter()
    .filter(|message| !batch.contains(&message.message_id))
    .collect();

  if after.is_empty() {
    return Ok(after);
  }

  let own: HashSet<i64> = rows::agent_message_ids(db, round.chat_id, &after).await?;

  Ok(after.into_iter().filter(|message| !own.contains(&message.message_id)).collect())
}

/// The unread messages an archived block carries of those it is handed, oldest first: the newest `cap` of them in
/// their order, with how many older ones it leaves out.
pub fn carried_unread(mut unread: Vec<Inbound>, cap: usize) -> (Vec<Inbound>, usize) {
  let left_out = unread.len().saturating_sub(cap);

  (unread.split_off(left_out), left_out)
}

// The stretch of a room a round went back and read, as one line.
fn archive_range(chat_id: i64, messages: &[Inbound]) -> String {
  let reads = &CHAT_ROUND.reads;
  let first = messages.iter().map(|message| message.message_id).min().unwrap_or_default();
  let last = messages.iter().map(|message| message.message_id).max().unwrap_or_default();
  let span = if first == last {
    fill_marks(&reads.one, &[("first", &first.to_string())])
  } else {
    fill_marks(&reads.span, &[("first", &first.to_string()), ("last", &last.to_string())])
  };

  fill_marks(
    &reads.range,
    &[("chat", &chat_id.to_string()), ("span", &span), ("count", &messages.len().to_string())],
  )
}

/// The lines a round's words are, one to a message and one to an instruction, in the order they arrived, and the
/// instructions' own lines as the session reads them.
pub async fn lines_in_order(
  receiver: &Receiver,
  messages: &[Inbound],
  instruction_ids: &[i64],
  instructions: &[String],
) -> Result<(Vec<String>, Vec<String>), Fault> {
  let reading = Reading { receiver };
  let mut lines: Vec<(i64, String)> = vec![];

  for send in sends(messages) {
    lines.push((send.message.sent_at, reading.send_line(&send).await?));
  }

  let mut shown = vec![];

  if !instructions.is_empty() {
    let notices = super::instructions::notices(receiver, instruction_ids, instructions).await;

    shown = super::instructions::shown(&notices);
    lines.extend(notices.iter().map(|notice| (notice.at, super::instructions::line(notice))));
  }

  lines.sort_by_key(|(at, _)| *at);

  Ok((lines.into_iter().map(|(_, line)| line).collect(), shown))
}

/// The round's prompt: the catch-up lines where its window opens again, then the words of the batch and the quiet
/// instructions as lines in the order they arrived.
pub async fn compose(receiver: &Receiver, round: &Round<'_>) -> Result<Composed, Fault> {
  let chat_id = round.chat_id;
  let mut lines: Vec<String> = Vec::new();
  let mut context: Vec<(String, String)> = Vec::new();
  // The session the round goes on, which says whether it already holds the conversation: the one the round holds,
  // else the one the agency stands for the agent, which a start writes nothing of.
  let standing = match round.session {
    Some(session) => Some(session.to_owned()),
    None => {
      let unified = unified_session(receiver, round.agent).await;
      let scope = super::ask::scope_of(round.lane, unified, chat_id);

      super::ask::started(receiver, round.lane, round.agent, scope)
        .await
        .ok()
        .map(|session| session.id)
    }
  };
  // The catch-up lines ride the round that opens a conversation on the room's words, which is the room's window
  // opening after it was off, and the round that opens a session or returns to a room; never an ordinary round. A
  // session fresh to the room reads the room's recent messages there before it answers.
  let reopening = round.first_call && !round.batch.is_empty();
  let fresh_session = reopening && opening_round(receiver, round, standing.as_deref()).await?;
  // A talk's session is told the room by its opening note.
  let read_back = match Lane::of_key(round.lane).live_room() {
    Some(_) => Vec::new(),
    None => archived(receiver, round, standing.as_deref(), reopening, fresh_session).await?,
  };
  // A sound a part of this round names as heard before it is told under that part alone.
  let named = super::live::told_by(receiver.db(), round.batch).await?;
  let unread: Vec<Inbound> = read_back
    .into_iter()
    .filter(|message| !round.pending.contains(&message.message_id) && !named.contains(&message.message_id))
    .collect();
  let (archived, _) = carried_unread(unread, CHAT_ROUND.archived_messages as usize);

  if !archived.is_empty() {
    context.push(("archive".to_owned(), archive_range(chat_id, &archived)));
    lines.extend(Reading { receiver }.lines(&archived).await?);
  }

  lines.extend(
    lines_in_order(receiver, round.batch, round.instruction_ids, round.instructions)
      .await?
      .0,
  );
  lines.extend(watch_lines(receiver, round.agent, round.batch).await?);

  let mut told = None;
  let mut briefed = None;

  if let Some(session) = standing.as_deref().filter(|_| !lines.is_empty()) {
    let unified = unified_session(receiver, round.agent).await;
    let scope = super::ask::scope_of(round.lane, unified, chat_id);

    // Each goes to the head, so the languages line stands over the brief's.
    if let Some((line, owed)) = room_brief::line(receiver, round.lane, unified, chat_id, session).await? {
      lines.insert(0, line);
      briefed = Some(owed);
    }

    if let Some((line, owed)) = output_language::line(receiver, round.agent, scope, session).await? {
      lines.insert(0, line);
      told = Some(owed);
    }
  }

  Ok(Composed {
    told,
    briefed,
    prompt: lines.join("\n"),
    context,
    archived: archived.iter().map(|message| message.message_id).collect(),
  })
}
