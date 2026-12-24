//! The handoff a replaced session leaves its successor (docs/unified-bmo.md, 「Replacing the session」): before the
//! agent's one session is ended it is asked one more round to write its handoff file under the data root, and the
//! new session's first round opens on that file, on the receiver's transcript of the old session where it wrote
//! nothing, and on the word that nothing was recovered only where neither stands, the owner told so once.
//! A session closed clean is asked one more round that consolidates its brain and folds with no handoff, and its
//! successor's first round opens on no note at all.

use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;
use receiver_codes::{HandoverCause, HealthFact, SessionReason};
use receiver_policy::fill_marks;
use receiver_policy::handover::HANDOVER;
use receiver_ports::agency::{Events, SendAsk, SendRoom};
use receiver_ports::http::PortFailure;
use tokio::time::MissedTickBehavior;

use super::attach::answered_within;
use super::doing::Doing;
use super::loops::Looping;
use super::notices::{self, Voiced};
use super::progress::RunProgress;
use crate::receiver::Receiver;
use crate::{now_ms, rounds};

/// What the agency's asking for a handoff names (docs/api.md, 「Handoffs」): the room whose session is asked and
/// whose line is told, the cause and the asker's account the line names, and whether the session closes clean,
/// writing no handoff, so the fresh session opens on no note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
  pub room: Option<i64>,
  pub cause: HandoverCause,
  pub by: Option<i64>,
  pub clean: bool,
}

/// A handoff file a closing session wrote: where it stands and its whole text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handoff {
  pub path: PathBuf,
  pub text: String,
}

/// What a new session's first round opens on: its predecessor's handoff, the receiver's transcript of it, or
/// nothing recovered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
  Handed(Handoff),
  Carried(String),
  Lost,
}

/// The folder an agent's handoffs are kept in, under the data root.
pub fn folder(root: &Path, agent: &str) -> PathBuf {
  root.join(fill_marks(&HANDOVER.folder, &[("agent", agent)]))
}

/// The instruction a closing session writes its handoff to `path` by.
pub fn instruction(path: &Path) -> String {
  let path = path.display().to_string();
  let chat = &HANDOVER.chat;

  super::instructions::plain(&chat.tag, &fill_marks(&chat.ask, &[("path", &path)]), now_ms())
}

/// The handoff written at `path`, where it stands and is not empty, copied to the newest beside it.
pub fn read(path: &Path) -> Option<Handoff> {
  let text = std::fs::read_to_string(path).ok()?;

  if text.trim().is_empty() {
    return None;
  }

  if let Some(folder) = path.parent()
    && let Err(why) = std::fs::copy(path, folder.join(&HANDOVER.latest))
  {
    eprintln!("the newest handoff was not copied beside {}: {why}", path.display());
  }

  Some(Handoff {
    path: path.to_owned(),
    text,
  })
}

/// Whether the agency answered that the session is in a run and takes no other until it ends.
pub fn busy(why: &PortFailure) -> bool {
  why.status() == Some(409)
}

/// The session's send ended, as the agency's stream says, whether or not it was this asking's own; false
/// where the stream ended first.
async fn waited(events: &mut Events, session: &str) -> bool {
  while let Some(read) = events.next().await {
    match read {
      Ok(event)
        if event.kind == "session.changed"
          && event.data.get("session").and_then(serde_json::Value::as_str) == Some(session)
          && event.data.get("end").is_some() =>
      {
        return true;
      }
      Ok(_) => {}
      Err(why) => {
        eprintln!("the agency's events failed while a handoff waited for {session}'s send: {why}");

        return false;
      }
    }
  }

  false
}

/// The instruction a session about to be closed clean consolidates and folds by: one line of the system's own.
pub fn clean_instruction() -> String {
  super::instructions::plain(&HANDOVER.chat.tag, &HANDOVER.chat.clean, now_ms())
}

/// The closing session asked one more send to write its handoff file, waited on until the send ends however long
/// it takes; the file it wrote, where it stands and is not empty. A send the session is already in is waited out on
/// the agency's stream and the asking made again, so a handoff is not lost to a session that was working. A send
/// that fails leaves whatever the file holds. The send answers `chat_id`, carrying that room's block as every send
/// of a session across rooms does.
pub async fn ask(receiver: &Receiver, agent: &str, session: &str, chat_id: i64) -> Option<Handoff> {
  let folder = folder(receiver.data_root().path(), agent);

  if let Err(why) = std::fs::create_dir_all(&folder) {
    eprintln!("{agent}: the handoffs' folder {} could not be made: {why}", folder.display());

    return None;
  }

  let path = folder.join(format!("{}.md", now_ms()));

  closing_send(receiver, agent, session, chat_id, instruction(&path)).await;

  let handed = read(&path);

  if handed.is_none() {
    eprintln!("{agent}: session {session} wrote no handoff at {}", path.display());
  }

  handed
}

/// The closing session asked one more send to consolidate its brain and tell it of the fold exactly as the handoff
/// send does, writing no handoff (docs/unified-bmo.md, 「Replacing the session」), waited on as that send is.
pub async fn close_clean(receiver: &Receiver, agent: &str, session: &str, chat_id: i64) {
  closing_send(receiver, agent, session, chat_id, clean_instruction()).await;
}

// One more send of a closing session, answering `chat_id`, waited on until it ends however
// long it takes: a send the session is already in is waited out on the agency's stream and the asking made again.
async fn closing_send(receiver: &Receiver, agent: &str, session: &str, chat_id: i64, prompt: String) {
  let send = SendAsk {
    session: session.to_owned(),
    prompt,
    room: Some(SendRoom { chat_id }),
    via: None,
    answers: vec![],
    began: Some(now_ms()),
    round: Some(rounds::of_round(chat_id)),
    files: vec![],
    key: None,
    handoff: true,
  };
  let agency = receiver.units().agency.clone();
  // Whoever holds the agent's round for this handoff waits on the agency from here on.
  let _at_agency = receiver.waits_on_agency(agent);
  // And the handoff's own send does, so an asking made from inside it is told apart from one in line.
  let _handing = receiver.handoff_waits_on_agency(agent);
  // It folds every room's work into its note, so no room is told it as its own.
  let looping = super::loops::begin(receiver, &super::lane::Lane::of_key(agent), chat_id, true);

  // The stream is opened before the send is tried: a send that refuses this one ends after the refusal, and its
  // end is what the asking waits on.
  let mut ended = match agency.events(&["session.changed"]).await {
    Ok(ended) => Some(ended),
    Err(why) => {
      eprintln!("{agent}: the agency's events were not read for the closing send: {why}");

      None
    }
  };

  loop {
    // The run the session stands on before the send is another's.
    let earlier = answered_within(receiver.answer_within(), "the run's output", agency.output(session))
      .await
      .ok()
      .map(|output| output.run);

    match watched(receiver, session, earlier, &looping, agency.send(&send)).await {
      Ok(_) => break,
      Err(why) if busy(&why) => {
        eprintln!("{agent}: session {session} is in a run; the closing send waits for it to end");

        let Some(ended) = ended.as_mut() else {
          eprintln!("{agent}: the closing send of session {session} was not waited on: no events are read");

          break;
        };

        if !waited(ended, session).await {
          eprintln!(
            "{agent}: the closing send of session {session} was not waited on: the stream ended first"
          );

          break;
        }
      }
      Err(why) => {
        eprintln!("{agent}: the closing send of session {session} failed: {why}");

        break;
      }
    }
  }
}

// A send waited on while the loop is told what its run does, read every look off the session's run and open block;
// a read that fails, or goes unanswered past the bound, leaves the picture until the next.
async fn watched<T>(
  receiver: &Receiver,
  session: &str,
  earlier: Option<String>,
  looping: &Looping,
  sending: impl Future<Output = T>,
) -> T {
  let agency = receiver.units().agency.clone();
  let bound = receiver.answer_within();
  let mut sending = std::pin::pin!(sending);
  let mut look = tokio::time::interval(receiver.loop_pace().look.max(Duration::from_millis(1)));
  let mut picture = RunProgress::default();
  let mut after = 0;

  look.set_missed_tick_behavior(MissedTickBehavior::Delay);

  loop {
    tokio::select! {
      answer = &mut sending => return answer,
      _ = look.tick() => {}
    }

    let Ok(output) = answered_within(bound, "the run's output", agency.output(session)).await else {
      continue;
    };

    if !output.running || earlier.as_ref() == Some(&output.run) {
      continue;
    }

    let since = (after != 0).then_some(after);
    let call = agency.run_log(&output.run, since);
    let Ok(lines) = answered_within(bound, "the run's log", call).await else { continue };

    for line in lines {
      let id = line.get("id").and_then(serde_json::Value::as_i64);

      if after != 0 && id.is_some_and(|id| id <= after) {
        continue;
      }

      if let Some(read) = picture.logged(&line) {
        picture = read;
      }

      after = id.unwrap_or(after);
    }

    let open = answered_within(bound, "the open block", agency.open_block(session))
      .await
      .ok()
      .flatten();

    picture = picture.with_open(open.as_ref().map(|block| (block.kind.as_str(), block.bytes)));
    looping.saw(Doing::of(&picture, open.as_ref().map(|block| block.kind.as_str())));
  }
}

/// The note a new session's first round opens with: one line of the system's own, naming the handoff file where one
/// stands and neither pasting it nor the transcript.
pub fn carried_note(note: &Note) -> String {
  let chat = &HANDOVER.chat;
  let words = match note {
    Note::Handed(handoff) => fill_marks(&chat.handed, &[("path", &handoff.path.display().to_string())]),
    Note::Carried(_) => chat.carried.clone(),
    Note::Lost => chat.lost.clone(),
  };

  super::instructions::plain(&chat.tag, &words, now_ms())
}

/// What the receiver keeps of a replaced session: the transcript of what the agent answered — a room's own answers
/// for a room's own session — or, where none is kept, that nothing was recovered.
pub async fn recorded(receiver: &Receiver, agent: &str, room: Option<i64>) -> Note {
  let db = receiver.db();
  let kept = match room {
    Some(chat_id) => super::cache::room_transcript(db, agent, chat_id).await,
    None => super::cache::transcript(db, agent).await,
  };

  match kept {
    Ok(Some(kept)) => Note::Carried(kept),
    Ok(None) | Err(_) => Note::Lost,
  }
}

/// The note a fresh session opens on where the session it replaced left no handoff: the recorded one, the owner told
/// once where nothing was recovered (docs/unified-bmo.md, 「Replacing the session」).
pub async fn fallback(receiver: &Receiver, agent: &str, room: Option<i64>, reason: SessionReason) -> Note {
  let note = recorded(receiver, agent, room).await;

  if matches!(note, Note::Lost) {
    tell_lost(receiver, agent, reason).await;
  }

  note
}

/// The person the supervisor concerns told, once in their private room, that nothing of a replaced session could be
/// carried over.
pub async fn tell_lost(receiver: &Receiver, agent: &str, reason: SessionReason) {
  let said = &HANDOVER.lost_notice;
  let notice = Voiced {
    fact: HealthFact::HandoffLost {
      agent: super::lane::agent_of(agent),
      reason: reason.to_string(),
    }
    .to_string(),
    kind: Some(said.kind.clone()),
    events: vec![],
    rides: false,
  };

  let concerned = crate::accounts::concerned_with(receiver, agent).await;
  let Some(room) = crate::accounts::concerned_room(receiver, concerned, "a lost handoff").await else {
    return;
  };

  if let Err(why) = notices::queue_notice(receiver, room, &notice).await {
    eprintln!("{agent}: {concerned} was not told the handoff was lost: {why}");
  }
}

/// The settings key a handoff written ahead of a fresh session the agency opens is kept under, until that session's
/// first round carries it (docs/unified-bmo.md, 「Replacing the session」).
pub fn pending_key(agent: &str) -> String {
  format!("{agent}_handoff_pending")
}

// The agents whose handoff is being asked for now.
type Locks = std::collections::HashMap<String, std::sync::Arc<tokio::sync::Mutex<()>>>;

static UNDER_WAY: std::sync::LazyLock<std::sync::Mutex<Locks>> = std::sync::LazyLock::new(Default::default);

/// An agent's handoff being asked for, held so a second asking for the same agent waits in line behind it, however
/// long it takes. Dropped, it lets the next asking go.
pub struct Asking {
  _held: tokio::sync::OwnedMutexGuard<()>,
}

impl Asking {
  /// Whether an asking for the agent's handoff holds the line now.
  pub fn under_way(agent: &str) -> bool {
    let line = UNDER_WAY.lock().unwrap_or_else(std::sync::PoisonError::into_inner);

    line.get(agent).is_some_and(|line| line.try_lock().is_err())
  }

  /// The agent's round to ask, once every asking for it ahead of this one has ended; none where an asking ahead
  /// holds the line while its handoff send waits on the agency, since the asking then comes from inside the very
  /// handoff send the one ahead waits on, and waiting in line behind it would never end.
  pub async fn begin(receiver: &Receiver, agent: &str) -> Option<Self> {
    let line = UNDER_WAY
      .lock()
      .unwrap_or_else(std::sync::PoisonError::into_inner)
      .entry(agent.to_owned())
      .or_default()
      .clone();

    if let Ok(held) = line.clone().try_lock_owned() {
      return Some(Asking { _held: held });
    }

    tokio::select! {
      held = line.lock_owned() => Some(Asking { _held: held }),
      () = receiver.handoff_at_agency(agent) => None,
    }
  }
}

/// The settings key the transcript of a session replaced while its agent was quiet is kept under where it wrote no
/// handoff, until the fresh session's first round carries it (docs/unified-bmo.md, 「Replacing the session」).
pub fn carried_key(agent: &str) -> String {
  format!("{agent}_transcript_pending")
}

/// The settings key the word that nothing of a replaced session was recovered is kept under, until the fresh
/// session's first round opens on it.
pub fn lost_key(agent: &str) -> String {
  format!("{agent}_handoff_lost")
}

/// The settings key the mark that an agent's session was asked to start clean is kept under, until the fresh
/// session's first round takes it: the agent's one session, or its session of `room` (docs/unified-bmo.md,
/// 「Replacing the session」).
pub fn clean_key(agent: &str, room: Option<i64>) -> String {
  match room {
    Some(chat_id) => format!("{agent}_handoff_clean:{chat_id}"),
    None => format!("{agent}_handoff_clean"),
  }
}

/// The agent's next fresh session made to start clean: whatever was kept for it let go, and the mark kept that its
/// first round opens on no note — the agent's one session's, or its session of `room`'s.
pub async fn keep_clean(receiver: &Receiver, agent: &str, room: Option<i64>) {
  let db = receiver.db();

  for key in [pending_key(agent), carried_key(agent), lost_key(agent)] {
    if let Err(why) = crate::store::settings::take(db, &key).await {
      eprintln!("{agent}: what was kept for its fresh session was not let go: {}", why.detail);
    }
  }

  if let Err(why) = crate::store::settings::set(db, &clean_key(agent, room), "clean").await {
    eprintln!("{agent}: the mark to start its fresh session clean was not kept: {}", why.detail);
  }
}

/// Whether the agent's session — its one session, or its session of `room` — was asked to start clean, the mark
/// taken either way, so a session the agency resumed lets it go.
pub async fn take_clean(receiver: &Receiver, agent: &str, room: Option<i64>) -> bool {
  crate::store::settings::take(receiver.db(), &clean_key(agent, room))
    .await
    .ok()
    .flatten()
    .is_some()
}

/// The note kept for an agent's next fresh session taken: the handoff where its file still stands, else the
/// transcript kept for it, where the session the round goes on is a fresh one; none otherwise. Taken either way, so a
/// session the agency resumed lets it go.
pub async fn take_pending(receiver: &Receiver, agent: &str, fresh: bool) -> Option<Note> {
  let db = receiver.db();
  let path = crate::store::settings::take(db, &pending_key(agent)).await.ok().flatten();
  let carried = crate::store::settings::take(db, &carried_key(agent)).await.ok().flatten();
  let lost = crate::store::settings::take(db, &lost_key(agent)).await.ok().flatten();

  if !fresh {
    return None;
  }

  let handed = path.and_then(|path| {
    let text = std::fs::read_to_string(&path).ok().filter(|text| !text.trim().is_empty())?;

    Some(Note::Handed(Handoff {
      path: PathBuf::from(path),
      text,
    }))
  });

  handed
    .or_else(|| carried.filter(|kept| !kept.trim().is_empty()).map(Note::Carried))
    .or_else(|| lost.map(|_| Note::Lost))
}

/// The note a session replaced while its agent was quiet left kept for the fresh session's first round: the handoff's
/// path, or the transcript where it wrote none. Nothing recovered leaves nothing to keep.
pub async fn keep_pending(receiver: &Receiver, agent: &str, note: &Note) {
  let db = receiver.db();
  let kept = match note {
    Note::Handed(handed) => {
      crate::store::settings::set(db, &pending_key(agent), &handed.path.display().to_string()).await
    }
    Note::Carried(kept) => crate::store::settings::set(db, &carried_key(agent), kept).await,
    Note::Lost => crate::store::settings::set(db, &lost_key(agent), "lost").await,
  };

  if let Err(why) = kept {
    eprintln!("{agent}: the note for its fresh session was not kept: {}", why.detail);
  }
}

/// The last asking of one kind for an agent: when it was made, and how many have come in a row since within the
/// handover policy's span (docs/unified-bmo.md, 「Replacing the session」).
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct Last {
  at: i64,
  times: u32,
}

fn last_key(agent: &str, kind: &str) -> String {
  format!("{agent}_last_{kind}")
}

/// How many askings of `kind` for an agent have come in a row within the span of the last one made, this one
/// counted; none where this one comes outside it, which is then written down as the last made. `moves` has an
/// asking within the span count as made too, so the span runs from it.
pub async fn in_a_row(receiver: &Receiver, agent: &str, kind: &str, moves: bool) -> Option<u32> {
  let db = receiver.db();
  let key = last_key(agent, kind);
  let now = now_ms();
  let span = HANDOVER.again_minutes * 60_000;
  let last = crate::store::settings::get(db, &key)
    .await
    .ok()
    .flatten()
    .and_then(|held| serde_json::from_str::<Last>(&held).ok());
  let (next, counted) = match last {
    Some(last) if now - last.at < span => {
      let times = last.times + 1;

      (
        Last {
          at: if moves { now } else { last.at },
          times,
        },
        Some(times),
      )
    }
    _ => (Last { at: now, times: 1 }, None),
  };

  if let Err(why) =
    crate::store::settings::set(db, &key, &serde_json::to_string(&next).unwrap_or_default()).await
  {
    eprintln!("{agent}: the last {kind} was not written down: {}", why.detail);
  }

  counted
}

/// The handoff kept for an agent's next fresh session, where its file still stands, without taking it.
pub async fn kept(receiver: &Receiver, agent: &str) -> Option<Handoff> {
  let path = crate::store::settings::get(receiver.db(), &pending_key(agent)).await.ok().flatten()?;
  let text = std::fs::read_to_string(&path).ok().filter(|text| !text.trim().is_empty())?;

  Some(Handoff {
    path: PathBuf::from(path),
    text,
  })
}
