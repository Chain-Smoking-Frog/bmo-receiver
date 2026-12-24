//! One send of a conversational agent's session (docs/bmo-window.md, 「The shape」; the agency's
//! `docs/api.md`, 「Sessions」): the receiver composes it and hands it across the boundary, the agency
//! carries it into the agent's program and answers with what the session said. The scope is the receiver's
//! declaration — one session across the rooms for an agent whose registration keeps it so, a room's session
//! otherwise — and a session the road says may not be resumed is ended here and started again, the note it
//! left riding at the head of the fresh one's first send. What the send's run leaves in the agency's log is
//! drawn into the room's picture of the round as it goes.

use std::time::Duration;

use serde_json::Value;
use tokio::time::{Instant, MissedTickBehavior};

use receiver_codes::SessionReason;
use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::handover::HANDOVER;
use receiver_ports::agency::{
  Agency, Delivery, Event, Said, Scope, SendAsk, SendRoom, Session, SessionState,
};
use receiver_ports::http::PortFailure;

use super::attach::{Followed, Probed, Reading, Step, answered_within, reading};
use super::cache::{
  Leaving, Route, active_route, owe_replacement, owed_replacement, remember, reset_reason,
  settle_replacement, spend_force, waits_for_quiet,
};
use super::context::{loaded_in, remember_room};
use super::conversation::{
  Aside, Asking, BoxFuture, Carrying, CutBy, Failure, Follower, Held, Offer, Reply, unified_session,
};
use super::doing::Doing;
use super::generation::{self, Standing};
use super::handoff::{self, Note, carried_note};
use super::lane::{Lane, agent_of};
use super::loops;
use super::progress::RunProgress;
use super::round_log::Before;
use crate::Fault;
use crate::now_ms;
use crate::receiver::Receiver;
use crate::roads::program_room;
use crate::room_record::RoomForget;
use crate::rounds;
use crate::run_lines::thinking_of;

// The least a room's first launch since the receiver started is spaced from another room's: several sessions
// starting from cold at once is the shape of abuse.
const LAUNCH_GAP: Duration = Duration::from_secs(10);

// The events a round's send is followed by: its naming, its end, the prompt changing under it, and what it
// waits for while its program is held back (the agency's `docs/api.md`, 「sessions」).
const RUN_KINDS: &[&str] = &["session.changed", "system-prompt-changed"];

// A room whose registration is removed is a room the receiver has not launched for, should it come again.
fn forget_room(receiver: &Receiver, room: i64) -> BoxFuture<'_, ()> {
  Box::pin(async move {
    let _ = receiver.launches().lock().await.rooms.remove(&room);
  })
}

crate::room_forget!(RoomForget {
  what: "the first-launch pacing of the room",
  forget: forget_room,
});

/// The first run of each room since the receiver started, spaced from the first run of any other room: each first
/// launch takes the next free moment on the receiver's one schedule and waits for it alone, so a room already
/// launched, and every other room's launch, never waits behind it (docs/bmo-window.md, 「Quiet instruction」).
async fn pace_first_launch(receiver: &Receiver, chat_id: i64) {
  let wait = {
    let mut launches = receiver.launches().lock().await;

    if !launches.rooms.insert(chat_id) {
      return;
    }

    let now = now_ms();
    let slot = (launches.last + LAUNCH_GAP.as_millis() as i64).max(now);

    launches.last = slot;
    slot - now
  };

  if wait > 0 {
    tokio::time::sleep(Duration::from_millis(wait as u64)).await;
  }
}

/// What a send was handed, by where it came from and what it is: the stretch of the room the round went back and read.
pub fn handed_of(built: &[(String, String)]) -> Vec<(String, String, Option<&'static str>)> {
  built.iter().map(|(source, text)| (source.clone(), text.clone(), None)).collect()
}

/// The situation notes an agent owes written by its session before that session is asked for its handoff
/// (docs/unified-bmo.md, 「Replacing the session」), through the agent's conversations where they stand; a note
/// that is not written stays owed.
async fn owed_notes(receiver: &Receiver, agent: &str, session: &str) {
  let Some(runner) = receiver.runner() else {
    return;
  };

  runner.owed_notes(agent, session).await;
}

/// The replacement an agent's one session owes made while the agent is quiet (docs/unified-bmo.md, 「Replacing the
/// session」): the session writes the notes it owes and its handoff, is ended and started again, and the note the
/// fresh session's first round opens on is kept for it, and the room is told so in one line kept in its record: the
/// room the asking named, else `behind`, the room of the round behind which it was made, else the owner's private
/// room. True where a replacement was owed and made; the caller holds the agent's round, so words that arrive while
/// it is made wait for the fresh session.
pub async fn replace_owed(receiver: &Receiver, agent: &str, behind: Option<i64>) -> bool {
  let db = receiver.db();
  let reason = match owed_replacement(db, agent).await {
    Ok(Some(reason)) => reason,
    Ok(None) => return false,
    Err(why) => {
      eprintln!("{agent}: the replacement owed was not read: {}", why.detail);

      return false;
    }
  };
  let agency = receiver.units().agency.clone();
  let lane = Lane::of_key(agent);
  let Some(chat_id) = crate::accounts::home_of(receiver, &lane).await else {
    eprintln!(
      "{agent}: the replacement owed ({reason}) waits, since no room names the session it replaces"
    );

    return false;
  };
  let scope = lane.scope(unified_session(receiver, agent).await, chat_id);
  let home = match settings_room(receiver, agent).await {
    Ok(home) => home,
    Err(why) => {
      eprintln!("{agent}: the replacement owed ({reason}) waits, the room's link unread: {}", why.detail);

      return false;
    }
  };
  let old = match agency.start(lane.agent(), scope, home).await {
    Ok(standing) => standing.id,
    Err(why) => {
      eprintln!("{agent}: the session owing a replacement ({reason}) was not reached: {why}");

      return false;
    }
  };

  // A replacement the agency owes is its own to make: its handoff request stands in for the receiver's.
  if let Ok(state) = agency.state(&old).await
    && let Some(owed) = state.replacement_owed
  {
    if let Err(why) = spend_force(db, agent).await {
      eprintln!("{agent}: the word to start afresh was not spent: {}", why.detail);
    }

    if let Err(why) = settle_replacement(db, agent).await {
      eprintln!("{agent}: the replacement owed was not settled: {}", why.detail);
    }

    println!(
      "{agent}: session {old} owed a replacement ({reason}) and the agency owes its own ({owed}), which it makes"
    );

    return false;
  }

  // A session no send of the receiver's went on holds nothing to hand over: the debt is settled as it stands.
  let went_on = active_route(db, agent)
    .await
    .ok()
    .flatten()
    .is_some_and(|route| route.session.as_deref() == Some(&old));

  if !went_on {
    if let Err(why) = spend_force(db, agent).await {
      eprintln!("{agent}: the word to start afresh was not spent: {}", why.detail);
    }

    if let Err(why) = settle_replacement(db, agent).await {
      eprintln!("{agent}: the replacement owed was not settled: {}", why.detail);
    }

    super::handed_over::let_go(receiver, agent).await;
    println!(
      "{agent}: session {old} owed a replacement ({reason}) and no send had gone on it; nothing to hand over"
    );

    return true;
  }

  receiver.replacing_begins(agent);
  owed_notes(receiver, agent, &old).await;

  let handed = handoff::ask(receiver, agent, &old, chat_id).await;

  if let Err(why) = agency.end(&old).await {
    eprintln!("{agent}: session {old} was not ended for its replacement ({reason}): {why}");
    receiver.replacing_ends(agent);

    return false;
  }

  generation::forget(receiver, agent, &old).await;

  if let Err(why) = spend_force(db, agent).await {
    eprintln!("{agent}: the word to start afresh was not spent: {}", why.detail);
  }

  if let Err(why) = settle_replacement(db, agent).await {
    eprintln!("{agent}: the replacement owed was not settled: {}", why.detail);
  }

  let note = match handed {
    Some(handed) => Note::Handed(handed),
    None => handoff::fallback(receiver, agent, None, reason).await,
  };

  handoff::keep_pending(receiver, agent, &note).await;

  // The fresh session stands ready for the next round, so no question waits for its start.
  if let Err(why) = agency.start(lane.agent(), scope, home).await {
    eprintln!("{agent}: the fresh session was not started after the replacement ({reason}): {why}");
  }

  receiver.replacing_ends(agent);
  super::handed_over::replaced(receiver, agent, reason, behind).await;

  if let Some(times) = handoff::in_a_row(receiver, agent, &format!("replacement-{reason}"), true).await {
    eprintln!(
      "{agent}: session replaced again for the same reason ({reason}), {times} in a row, each within {} minutes of \
       the last",
      HANDOVER.again_minutes
    );
  }

  println!(
    "{agent}: session {old} replaced while the agent was quiet ({reason}), the next one opening on {}",
    match &note {
      Note::Handed(handed) => handed.path.display().to_string(),
      Note::Carried(_) => "the transcript".to_owned(),
      Note::Lost => "nothing recovered".to_owned(),
    }
  );

  true
}

/// The end of the send holding the session, heard on the round's stream while its own send was refused; a
/// re-attachment that finds no run named ends the wait as well, and the send made again tells whether the session
/// is free.
async fn other_run_ended(followed: &mut Followed) -> Result<(), Failure> {
  loop {
    match followed.next().await? {
      Step::Ended(_) | Step::Unnamed => return Ok(()),
      Step::Event(_) => {}
    }
  }
}

/// Why the agency's answer to a session operation ended the round: uncounted where the agency did not answer.
fn fault_of(why: PortFailure) -> Failure {
  super::attach::failure_of(why)
}

/// The carrying's own key: the round, the room and the moment the round took its words, so a send made again
/// after a cut attaches to the send standing under it.
fn key_of(asking: &Asking) -> String {
  format!(
    "{}:{}:{}",
    rounds::current().unwrap_or_else(|| "send".to_owned()),
    asking.chat_id,
    asking.began
  )
}

/// The number of the last of the agency's events the receiver heard, from which a send made now is followed.
async fn heard_mark(receiver: &Receiver) -> Option<i64> {
  use crate::hearing::Marks;

  crate::hearing::HeardSetting(receiver.db().clone()).last().await.map(|mark| mark.id)
}

/// The session scope a lane's rounds go on: an own room's for a room keeping a program of its own, else one across
/// the supervisor's rooms, or the room's own.
pub fn scope_of(lane: &str, unified: bool, chat_id: i64) -> Scope {
  Lane::of_key(lane).scope(unified, chat_id)
}

/// The session a send of `lane` goes on: a live talk's as its start last answered it, else started now.
pub async fn started(
  receiver: &Receiver,
  lane: &str,
  agent: &str,
  scope: Scope,
) -> Result<Session, Failure> {
  let talk = Lane::of_key(lane).live_room();
  let lanes = receiver.talk_lanes();

  if let Some(kept) = talk.and_then(|room| lanes.session(room, agent)) {
    return Ok(kept);
  }

  let home = settings_room(receiver, lane).await.map_err(|why| Failure::Failed(why.detail))?;
  let started = receiver.units().agency.start(agent, scope, home).await.map_err(fault_of)?;

  if let Some(room) = talk {
    lanes.keep_session(room, agent, &started);
  }

  Ok(started)
}

/// The room whose settings the lane's session reads instead of its own, which every start of the session names: a
/// talk in a linked room reads those of the room it is linked to.
pub async fn settings_room(receiver: &Receiver, lane: &str) -> Result<Option<i64>, Fault> {
  let lane = Lane::of_key(lane);
  let Some(room) = lane.live_room() else { return Ok(None) };

  Ok(program_room::in_effect(receiver.db(), lane.agent(), room).await?.map(|link| link.home))
}

// Whether a send was refused because its session is not ready to take one: gone, or never made ready.
fn unready(why: &PortFailure) -> bool {
  matches!(why.code(), Some("unknown-session" | "backend-refused"))
}

/// The send the agency carries: its prompt and the context the receiver composed around it.
fn send_of(asking: &Asking, session: &Session, prompt: &str, files: Vec<String>) -> SendAsk {
  SendAsk {
    session: session.id.to_owned(),
    prompt: prompt.to_owned(),
    room: Some(SendRoom {
      chat_id: asking.chat_id,
    }),
    via: asking.via.clone(),
    answers: asking.answers.to_vec(),
    began: Some(asking.began),
    round: Some(rounds::of_round(asking.chat_id)),
    files,
    key: Some(key_of(asking)),
    handoff: asking.handoff,
  }
}

// The session a send goes on, as `Carry::opening` leaves it.
struct Opening {
  session: Session,
  note: Option<String>,
  replaced: Vec<SessionReason>,
  answered: Option<u64>,
  judged: bool,
}

// A send that ran, as `Carry::concluded` reads it.
struct Ran {
  session: Session,
  standing: SessionState,
  delivered: Delivery,
  ended: Value,
  judged: bool,
  replaced: Vec<SessionReason>,
  started_id: String,
  cut: bool,
  run: Option<String>,
  before: Before,
}

/// The carrying of a composed round into the agent's session, as the conversations hold it: the receiver it
/// carries for, and how often a working send is looked at for words that came for its room.
#[derive(Clone)]
pub struct Carry {
  receiver: Receiver,
  look: Duration,
}

impl Carry {
  /// The carrying looking at a working send as often as the policy says.
  pub fn new(receiver: Receiver) -> Self {
    Carry::looking_every(receiver, Duration::from_millis(CHAT_ROUND.pushing.look_ms))
  }

  /// The carrying looking at a working send every `look`.
  pub fn looking_every(receiver: Receiver, look: Duration) -> Self {
    Carry { receiver, look }
  }

  /// The agent's one session replaced: asked one more send for its handoff file, ended with what it held, the
  /// owner's word to start afresh spent, and started again; the new session and the note its first send opens
  /// with: the handoff, else the receiver's transcript of the old session, else the word that nothing was
  /// recovered, of which the owner is told.
  async fn replace(
    &self,
    agent: &str,
    old: &str,
    scope: Scope,
    chat_id: i64,
    reason: SessionReason,
  ) -> Result<(Session, String), Failure> {
    let receiver = &self.receiver;
    let agency = receiver.units().agency.clone();
    let db = receiver.db();

    let home = settings_room(receiver, agent).await.map_err(|why| Failure::Failed(why.detail))?;

    // The session about to end writes the situation notes it owes before it is asked for its handoff.
    receiver.replacing_begins(agent);
    owed_notes(receiver, agent, old).await;

    let handed = handoff::ask(receiver, agent, old, chat_id).await;

    if let Err(why) = agency.end(old).await {
      receiver.replacing_ends(agent);

      return Err(fault_of(why));
    }

    // The ended session's loads, its room's block and its cache record go with it; the one started next holds
    // nothing yet.
    generation::forget(receiver, agent, old).await;

    if let Err(why) = spend_force(db, agent).await {
      eprintln!("{agent}: the word to start afresh was not spent: {}", why.detail);
    }

    let note = match handed {
      Some(handed) => Note::Handed(handed),
      None => handoff::fallback(receiver, agent, None, reason).await,
    };
    let again = agency.start(&agent_of(agent), scope, home).await;

    receiver.replacing_ends(agent);

    let again = again.map_err(fault_of)?;

    super::handed_over::replaced(receiver, agent, reason, Some(chat_id)).await;

    if let Some(times) = handoff::in_a_row(receiver, agent, &format!("replacement-{reason}"), true).await {
      eprintln!(
        "{agent}: session replaced again for the same reason ({reason}), {times} in a row, each within {} minutes of \
         the last",
        HANDOVER.again_minutes
      );
    }

    println!(
      "{agent}: session {old} replaced ({reason}), the new one opening on {}",
      match &note {
        Note::Handed(handed) => handed.path.display().to_string(),
        Note::Carried(_) => "the transcript".to_owned(),
        Note::Lost => "nothing recovered".to_owned(),
      }
    );

    Ok((again, carried_note(&note)))
  }

  /// The agent's standing session asked for its handoff ahead of a fresh session the agency is about to open
  /// (docs/api.md, 「Handoffs」), exactly as a replacement asks it, and the file kept for the next fresh session's
  /// first send: the file where it was written, none where the agent has no session to ask or it wrote nothing.
  /// Asked to close clean, the session is asked instead the one send that consolidates its brain and folds with no
  /// handoff, nothing is kept, and the fresh session's first send opens on no note. The agency lets its record of
  /// the session go before it asks, so the state it answers names no generation and is no reason not to ask; only
  /// the asking itself tells whether a session stood. Where the agent keeps one session across its rooms, a room is
  /// told so in one line kept in its record once the asking is done, whether or not a session stood to ask: the
  /// room the asking named, else `behind`, the room of the round behind which it was asked, else the owner's
  /// private room. A room's own session is the agency's, which tells its room's line itself.
  pub async fn hand_off(
    &self,
    agent: &str,
    asked: handoff::Request,
    behind: Option<i64>,
  ) -> Result<Option<handoff::Handoff>, Failure> {
    let receiver = &self.receiver;
    let agency = receiver.units().agency.clone();
    let unified = unified_session(receiver, agent).await;
    let lane = Lane::of_key(agent);
    // A lane of a room keeping a program of its own answers that room alone, never the owner's private chat.
    let chat_id = match asked.room {
      Some(room) => room,
      None => crate::accounts::home_of(receiver, &lane)
        .await
        .ok_or_else(|| Failure::Failed(format!("no room names the session of {agent} to hand over")))?,
    };
    let scope = lane.scope(unified, chat_id);
    // The line of the one session across rooms, told once the asking is done; a room's own session's is the
    // agency's to ask for.
    let told = async || {
      if unified {
        super::handed_over::handed_off(
          receiver,
          agent,
          asked.room.or(behind).or(lane.own_room()),
          asked.cause,
          asked.by,
        )
        .await;
      }
    };
    let home = settings_room(receiver, agent).await.map_err(|why| Failure::Failed(why.detail))?;
    let standing = match agency.start(lane.agent(), scope, home).await {
      Ok(standing) => standing,
      Err(why) if matches!(why.status(), Some(404 | 422)) => {
        eprintln!("{agent}: no session was started to ask for a handoff: {why}");

        if asked.clean {
          handoff::keep_clean(receiver, agent, (!unified).then_some(lane.kept_room(chat_id))).await;
        }

        told().await;

        return Ok(None);
      }
      Err(why) => return Err(Failure::Failed(why.to_string())),
    };

    receiver.replacing_begins(agent);

    // A session closed clean is asked the one round that consolidates and folds, and writes nothing else; one asked
    // for its handoff writes the situation notes it owes first.
    let handed = if asked.clean {
      handoff::close_clean(receiver, agent, &standing.id, chat_id).await;

      None
    } else {
      owed_notes(receiver, agent, &standing.id).await;

      handoff::ask(receiver, agent, &standing.id, chat_id).await
    };

    receiver.replacing_ends(agent);
    told().await;

    if asked.clean {
      handoff::keep_clean(receiver, agent, (!unified).then_some(lane.kept_room(chat_id))).await;

      return Ok(None);
    }

    // The session asked wrote nothing: what the receiver keeps of its answers stands in for the fresh session's
    // first round, or the word that nothing was recovered, the owner told once.
    let Some(handed) = handed else {
      let note = handoff::fallback(receiver, agent, None, SessionReason::Asked).await;

      handoff::keep_pending(receiver, agent, &note).await;

      return Ok(None);
    };

    crate::store::settings::set(
      receiver.db(),
      &handoff::pending_key(agent),
      &handed.path.to_string_lossy(),
    )
    .await
    .map_err(|why| Failure::Failed(why.detail))?;

    Ok(Some(handed))
  }

  pub async fn carries(&self, asking: &Asking, held: &Held, follower: &Follower) -> Result<Reply, Failure> {
    let mut refused = false;
    let carried = self.carried(asking, held, follower, &mut refused).await;

    let Some(room) = Lane::of_key(&held.lane).live_room().filter(|_| refused) else {
      return carried;
    };

    // The talk's kept session is started again and the send made once more on what the start answers.
    self.receiver.talk_lanes().forget_session(room);
    self.carried(asking, held, follower, &mut false).await
  }

  // `unready_session` is set where the send was refused before it began for a session not ready to take one.
  async fn carried(
    &self,
    asking: &Asking,
    held: &Held,
    follower: &Follower,
    unready_session: &mut bool,
  ) -> Result<Reply, Failure> {
    let receiver = &self.receiver;
    let agency = receiver.units().agency.clone();
    let db = receiver.db();
    let agent = held.lane.as_str();
    let chat_id = asking.chat_id;
    // The picture of a round working in a private room of the administrator's account carries the run's last
    // thinking block; no other room's does (docs/messages.md, 「A working round's thinking」).
    let thinking_shown = crate::accounts::private_to_administrator(receiver, chat_id).await;

    pace_first_launch(receiver, chat_id).await;

    let unified = unified_session(receiver, agent).await;
    let scope = scope_of(agent, unified, chat_id);
    let started = started(receiver, agent, &agent_of(agent), scope).await?;
    let started_id = started.id.to_owned();

    // A session the agency has just started is not opened until its first round, so a state it answers
    // "not opened" for is the fresh session's, with no provider or model to resume yet.
    let read = agency.state(&started_id).await;
    let standing = read.clone().unwrap_or_default();
    let opened = Standing::of(&read);

    let Opening {
      session,
      note,
      replaced,
      answered,
      judged,
    } = match Lane::of_key(agent).live_room() {
      Some(room) => self.talk_opening(agent, room, started, opened, &asking.prompt).await?,
      None => self.opening(asking, agent, unified, started, &standing, opened).await?,
    };
    let replacing = !replaced.is_empty();

    let loaded = loaded_in(receiver, Some(session.id.as_str()))
      .await
      .map_err(|why| Failure::Failed(why.detail))?;
    let before = Before {
      session: Some(session.id.clone()),
      loads: loaded,
    };
    // A new session's first send opens on the handoff note, then the send.
    let prompt = match note {
      Some(note) => format!("{note}\n{}", asking.prompt),
      None => asking.prompt.clone(),
    };

    // The room's files the prompt names go with it, so the agency lays them where the session's program opens them.
    let files = crate::receiver::files::named_in(receiver.db(), chat_id, &prompt)
      .await
      .map_err(|why| Failure::Failed(why.detail))?;
    let send = send_of(asking, &session, &prompt, files);
    let mark = heard_mark(receiver).await;
    let bound = receiver.answer_within();
    let pace = receiver.re_attach_pace();
    let mut followed = Followed::open(agency.clone(), &session.id, RUN_KINDS, mark, pace, bound).await;

    // The send is sent apart, so the room's picture of it can be drawn from the run's log while it works; a send
    // whose connection is cut is no end of it, which the round follows on and re-attaches to.
    let sent = send.clone();
    let port = agency.clone();
    // From its send to its end the round waits on the agency: a handoff the agency asks meanwhile, ahead of the
    // fresh session this send goes on, is not held behind the round (docs/unified-bmo.md, 「Replacing the session」).
    let mixed = follower.opens_on_relay().await;
    let at_agency = receiver.waits_on_agency(agent);
    let looping = loops::begin(receiver, &Lane::of_key(agent), chat_id, mixed);
    let mut sending = tokio::spawn(async move { port.send(&sent).await });
    let mut sent_done = false;
    let mut delivered: Option<Delivery> = None;
    let mut carrying: Option<String> = None;

    let handed = handed_of(&asking.context);
    let mut picture = RunProgress::starting(&handed);
    let mut after: i64 = 0;
    let mut ended: Option<Value> = None;
    // An end heard while the send is unanswered and the round's run unnamed, kept aside until the send says
    // whose it was: the round's own where the send went in, the run holding the session where it was refused.
    let mut early: Option<Value> = None;
    let mut look = tokio::time::interval(self.look.max(Duration::from_millis(1)));
    // The push under way, polled beside the stream and the look so a slow answer stops neither.
    let mut pushing: Option<BoxFuture<'_, Offered>> = None;
    let mut last_said: Option<Said> = None;

    look.set_missed_tick_behavior(MissedTickBehavior::Delay);

    while ended.is_none() {
      // A look offers the working send the words that came for its room and reads its run's log as an event
      // does, so the picture moves while the round works between its events.
      let looked = tokio::select! {
        step = followed.next(), if early.is_none() => {
          match step? {
            Step::Ended(end) if !sent_done && followed.run().is_none() => early = Some(end),
            Step::Ended(end) => ended = Some(end),
            Step::Event(Event { kind, data, .. }) => {
              // What the send waits for stands on its picture until the agency says it clears.
              if kind == "session.changed"
                && data
                  .get("run")
                  .and_then(Value::as_str)
                  .is_some_and(|run| followed.run().as_deref() == Some(run))
              {
                picture = picture.waited(data.get("waiting"));
              }

              if kind == "system-prompt-changed"
                && let Err(why) = generation::expect(db, agent, &session.id).await
              {
                eprintln!(
                  "{agent}: session {}'s coming generation was not written down: {}",
                  session.id, why.detail
                );
              }
            }
            // No run of the session was named since the send went out: a send whose connection was cut goes
            // again under its key, and one still waiting is waited on. A send that answered names a run that
            // ended with no end the round could read, so the round fails, uncounted.
            Step::Unnamed if delivered.is_some() => {
              return Err(Failure::Transport(format!(
                "session {}'s send ended with no event of it the agency still keeps",
                session.id
              )));
            }
            Step::Unnamed => {
              if sent_done {
                println!("session {}: its send was never named, so it is sent again under its key", session.id);

                let sent = send.clone();
                let port = agency.clone();

                sending = tokio::spawn(async move { port.send(&sent).await });
                sent_done = false;
              }
            }
          }

          false
        }
        done = &mut sending, if !sent_done => {
          sent_done = true;

          match done {
            Ok(Ok(delivery)) => {
              delivered = Some(delivery);
              ended = early.take();
            }
            // The session is in another run, a handoff's, a replacement's or one the agency runs of its own: the
            // round waits for that run's end and sends its own again, counting nothing (docs/bmo-window.md,
            // 「Every road into the agent」). The stream is opened anew past that end, so it is never read as
            // the round's own.
            Ok(Err(why)) if handoff::busy(&why) && !asking.once => {
              eprintln!(
                "session {}: its send was refused, the session being in another run; the round waits for that \
                 run to end and sends its own again: {why}",
                session.id
              );

              if early.take().is_none() {
                other_run_ended(&mut followed).await?;
              }

              let past = followed.mark().or(mark);

              followed = Followed::open(agency.clone(), &session.id, RUN_KINDS, past, pace, bound).await;
              // A run named before the refusal was the other one.
              follower.unnamed();
              carrying = None;

              let sent = send.clone();
              let port = agency.clone();

              sending = tokio::spawn(async move { port.send(&sent).await });
              sent_done = false;
            }
            // A send tried once that no run was ever named for never went in, so it is not waited for.
            Ok(Err(why)) if super::attach::unreachable(&why) && !(asking.once && followed.run().is_none()) => {
              eprintln!("session {}: the send was cut: {why}", session.id);
              ended = early.take();
              followed.severed();
            }
            Ok(Err(why)) => {
              *unready_session = followed.run().is_none() && unready(&why);

              return Err(fault_of(why));
            }
            Err(_) => {
              ended = early.take();
              followed.severed();
            }
          }

          false
        }
        offered = async {
          match pushing.as_mut() {
            Some(push) => push.await,
            None => std::future::pending().await,
          }
        } => {
          pushing = None;

          if let Some(said) = offered.said {
            if said != Said::Delivered && last_said != Some(said) {
              println!(
                "chat {chat_id}: words pushed into the working send were answered {said:?}; they are offered again"
              );
            }

            last_said = Some(said);
          }

          // A push answered that no such run is going says so of a send that answered; a look that carried no
          // words asked the agency nothing, so the run's output is read for it.
          let gone = match followed.run() {
            Some(_) if offered.run_gone => sent_done,
            Some(_) if offered.unasked && sent_done => match followed.probe().await {
              Probed::Gone => true,
              Probed::Going => false,
            },
            _ => false,
          };

          if gone {
            cut_unheard(&mut followed, &session.id);
          }

          false
        }
        _ = follower.arrived(), if pushing.is_none() && followed.run().is_some() => {
          pushing = Some(Box::pin(pushed(agency.as_ref(), &session.id, follower)));

          false
        }
        _ = look.tick() => {
          match followed.run() {
            Some(_) if pushing.is_none() => {
              pushing = Some(Box::pin(pushed(agency.as_ref(), &session.id, follower)));
            }
            // A send answered whose run no event ever named cuts the following; while its request is still open
            // the agency holds the round, and no look cuts it.
            None if delivered.is_some() => cut_unheard(&mut followed, &session.id),
            _ => {}
          }

          true
        }
      };

      // The run carrying the round, once the agency names it, carries the rows its prompt holds.
      if let Some(run) = followed.run()
        && carrying.as_deref() != Some(run.as_str())
      {
        follower.carried_by(&session.id, &run).await;
        carrying = Some(run);
      }

      if ended.is_some() {
        break;
      }

      if let Some(run) = followed.run() {
        let since = if after == 0 { None } else { Some(after) };

        // A read that failed leaves the picture as it stands until the next look.
        let lines = match answered_within(bound, "the run's log", agency.run_log(&run, since)).await {
          Ok(lines) => lines,
          Err(why) => {
            if looked {
              eprintln!("session {}: the run's log was not read for its picture: {why}", session.id);
            }

            continue;
          }
        };

        // The first trace of the program at work: a line the picture read as its own, or a block it is writing.
        let mut at_work = false;

        for line in lines {
          let id = line.get("id").and_then(Value::as_i64);

          // A line already read changes nothing, so a log that answers more than was asked reads each once.
          if after != 0 && id.is_some_and(|id| id <= after) {
            continue;
          }

          if let Some(read) = picture.logged(&line) {
            picture = read;
            at_work = true;
          }

          if thinking_shown && let Some(thought) = thinking_of(&line).last() {
            picture = picture.thought(thought);
          }

          after = id.unwrap_or(after);
        }

        // The block still being written, which no line says yet, read after the lines that may have said it.
        let open = answered_within(bound, "the open block", agency.open_block(&session.id))
          .await
          .ok()
          .flatten();

        picture = picture.with_open(open.as_ref().map(|block| (block.kind.as_str(), block.bytes)));
        follower.progressed(&picture);
        looping.saw(Doing::of(&picture, open.as_ref().map(|block| block.kind.as_str())));

        // Where the program has been seen at work, the messages this round's own send handed it stand read in its
        // room (docs/messages.md, 「Read counts」).
        if at_work || open.is_some() {
          follower.mark_handed().await;
        }
      }
    }

    // The agency may already have taken what a push under way carries, so its answer settles before the round
    // does: words given back unanswered would be handed a second time. One unanswered past the bound is dropped, and
    // the round's finish gives its words back.
    if let Some(push) = pushing.take()
      && tokio::time::timeout(bound, push).await.is_err()
    {
      eprintln!("session {}: the push under way at the send's end was not answered", session.id);
    }

    drop(pushing);

    let run = followed.run();
    let cut = followed.was_severed();

    drop(followed);
    drop(at_agency);
    drop(looping);

    // The send answers once the run has ended; one whose connection was cut leaves its delivery to what its end
    // says, the words taken where it names nothing else.
    if !sent_done {
      match tokio::time::timeout(bound, &mut sending).await {
        Ok(Ok(Ok(delivery))) => delivered = Some(delivery),
        Ok(Ok(Err(why))) if !super::attach::unreachable(&why) && delivered.is_none() => {
          return Err(fault_of(why));
        }
        Ok(_) => {}
        Err(_) => {
          eprintln!("session {}: its send was not answered after the run ended", session.id);
          sending.abort();
        }
      }
    }

    let delivered = delivered
      .or_else(|| {
        ended
          .as_ref()
          .and_then(|end| end.get("delivery"))
          .and_then(|delivery| serde_json::from_value(delivery.clone()).ok())
      })
      .unwrap_or(Delivery::Delivered);

    if let Some(room) = Lane::of_key(agent).live_room() {
      receiver.talk_lanes().entered(room);
    }

    // A session's first send opens it as the agency carries the send; a state it has not answered for
    // yet is read as the fresh session's, with nothing of a request behind it.
    let ended_read = answered_within(bound, "the session's state", agency.state(&session.id)).await;
    let standing = match &ended_read {
      Ok(standing) => standing.clone(),
      Err(why) => {
        eprintln!("chat {chat_id}: the state of session {} was not read after its send: {why}", session.id);
        Default::default()
      }
    };

    // The generation the session answered on is kept for the next send: one the agency opened while this send
    // ran is the next send's to release (docs/unified-bmo.md, 「Replacing the session」).
    let marker = generation::after(answered, opened, Standing::of(&ended_read).at(), replacing);

    if let Err(why) = generation::keep(db, agent, &session.id, marker).await {
      eprintln!("{agent}: session {}'s generation was not written down: {}", session.id, why.detail);
    }

    let ran = Ran {
      session,
      standing,
      delivered,
      ended: ended.clone().unwrap_or(Value::Null),
      judged,
      replaced,
      started_id,
      cut,
      run,
      before,
    };

    self.concluded(agent, chat_id, follower, ran).await
  }

  // A talk's session is the agency's to keep or open, so it is never replaced or handed off here: what rides at the
  // head of its send is the talk's note, where the session has not been told of it. A session opened anew holds
  // nothing, so what is kept as told to it is forgotten.
  async fn talk_opening(
    &self,
    agent: &str,
    room: i64,
    started: Session,
    opened: Standing,
    asked: &str,
  ) -> Result<Opening, Failure> {
    let receiver = &self.receiver;

    // A session opened anew holds nothing of the talk it would be asked to sum up.
    if !started.resumed && asked == CHAT_ROUND.live_lane.summary_ask {
      return Err(Failure::Failed("the talk's session is gone".to_owned()));
    }

    if !started.resumed {
      super::output_language::untold(receiver, &agent_of(agent), Scope::LiveTalk { room })
        .await
        .map_err(|why| Failure::Failed(why.detail))?;

      super::room_brief::forget(receiver.db(), &started.id)
        .await
        .map_err(|why| Failure::Failed(why.detail))?;

      if let Err(why) = receiver.units().agency.forget_loads(&started.id).await {
        eprintln!("chat {room}: the loads of session {} were not forgotten: {why}", started.id);
      }
    }

    let note = super::talk_lane::note(receiver, room, started.resumed)
      .await
      .map_err(|why| Failure::Failed(why.detail))?;

    Ok(Opening {
      session: started,
      note,
      replaced: vec![],
      answered: opened.at(),
      judged: false,
    })
  }

  // The session this send goes on and the note riding at its head: the session as it stands, or the fresh one a
  // replacement or a generation the agency opened leaves it.
  async fn opening(
    &self,
    asking: &Asking,
    agent: &str,
    unified: bool,
    started: Session,
    standing: &SessionState,
    opened: Standing,
  ) -> Result<Opening, Failure> {
    let receiver = &self.receiver;
    let db = receiver.db();
    let chat_id = asking.chat_id;
    let scope = scope_of(agent, unified, chat_id);
    let started_id = started.id.to_owned();

    // The one session an agent keeps across its rooms, where its head or its road moved, is asked for its
    // handoff, let go here and started again, the note it left riding at the head of the new one's first send
    // (docs/unified-bmo.md, 「Replacing the session」). A room's own session is the agency's to resume.
    let asked = Route {
      provider: standing.provider.as_deref().unwrap_or_default().to_owned(),
      model: standing.model.as_deref().unwrap_or_default().to_owned(),
      session: Some(started_id.clone()),
      transcript: None,
    };
    // A round that goes on the session as it stands judges no replacement.
    let judged = unified && !asking.standing;
    // A replacement the agency owes is its own to make; the round still keeps what it stood on.
    let reason = if judged && standing.replacement_owed.is_none() {
      reset_reason(db, agent, &asked, standing)
        .await
        .map_err(|why| Failure::Failed(why.detail))?
    } else {
      None
    };
    // A replacement never stands between a question and its answer: for a reason the session can still take the
    // send under, the send goes on in the session as it stands and the replacement is owed, to be made once the
    // agent is quiet (docs/unified-bmo.md, 「Replacing the session」).
    let reason = match reason {
      Some(reason) if waits_for_quiet(reason) => {
        match owe_replacement(db, agent, reason).await {
          Ok(true) => println!(
            "{agent}: session {started_id} owes a replacement ({reason}); this send goes on in it, and the session \
             is replaced once the agent is quiet"
          ),
          Ok(false) => {}
          Err(why) => {
            eprintln!("{agent}: the replacement owed ({reason}) was not written down: {}", why.detail)
          }
        }

        None
      }
      other => other,
    };
    let replacing = reason.is_some();
    let (session, note, replaced): (Session, Option<String>, Vec<SessionReason>) = match reason {
      None => (started, None, vec![]),
      Some(reason) => {
        let again = self.replace(agent, &started_id, scope, chat_id, reason).await?;

        (again.0, Some(again.1), vec![reason])
      }
    };

    // A generation the agency opened under the session it handed over is no replacement of the receiver's: what
    // the ended generation held is released before this round is composed, and the fold reported to the brain so
    // the marks it handed that generation clear (docs/unified-bmo.md, 「Replacing the session」). A session the
    // receiver replaced has been released already.
    let answered = if replacing {
      None
    } else {
      generation::answered_on(db, agent, &session.id).await.unwrap_or_else(|why| {
        eprintln!("{agent}: session {}'s generation was not read: {}", session.id, why.detail);

        None
      })
    };
    let expected = if replacing {
      false
    } else {
      generation::pending(db, agent, &session.id).await.unwrap_or_else(|why| {
        eprintln!("{agent}: session {}'s coming generation was not read: {}", session.id, why.detail);

        false
      })
    };
    let released = !replacing && (expected || generation::changed(answered, opened));

    // A generation the agency opened under a room's own session tells its room nothing here: the agency asks for
    // that line itself (docs/unified-bmo.md, 「The room's line」).
    if released {
      generation::release(receiver, agent, &session.id).await;

      if let Err(why) = generation::keep(db, agent, &session.id, opened.released()).await {
        eprintln!("{agent}: session {}'s generation was not written down: {}", session.id, why.detail);
      }
    } else if replacing && let Err(why) = generation::settle(db, agent, &session.id).await {
      eprintln!("{agent}: session {}'s coming generation was not settled: {}", session.id, why.detail);
    }

    let answered = if released { opened.released() } else { answered };
    // A handoff the agency asked for before it opened a fresh session is that session's note: the send is the
    // fresh session's where the agency's state names it never opened, or names a generation it opened under the
    // session, which this send releases; a send on a session it resumed lets the kept handoff go
    // (docs/unified-bmo.md, 「Replacing the session」).
    let fresh = !standing.generation.as_i64().is_some_and(|generation| generation > 0) || released;
    // A fresh session asked to start clean opens on no note at all, whatever was kept or lost
    // (docs/unified-bmo.md, 「Replacing the session」).
    let kept_room = (!unified).then_some(Lane::of_key(agent).kept_room(chat_id));
    let clean = handoff::take_clean(receiver, agent, kept_room).await && fresh;
    let pending = handoff::take_pending(receiver, agent, fresh && note.is_none() && !clean).await;
    let note = note.or_else(|| pending.as_ref().map(carried_note));
    // A session the agency opened without the handoff it was owed opens on what the receiver keeps of its answers
    // — a room's own session on that room's — or on the word that nothing was recovered (docs/unified-bmo.md,
    // 「Replacing the session」).
    let lost = match &note {
      None if standing.handoff_lost && !clean => Some(if standing.handoff_skipped {
        handoff::recorded(receiver, agent, kept_room).await
      } else {
        handoff::fallback(receiver, agent, kept_room, SessionReason::Asked).await
      }),
      _ => None,
    };
    let note = note.or_else(|| lost.as_ref().map(carried_note));

    Ok(Opening {
      session,
      note,
      replaced,
      answered,
      judged,
    })
  }

  // What the send that ran leaves behind, and the answer the round is given of it.
  async fn concluded(
    &self,
    agent: &str,
    chat_id: i64,
    follower: &Follower,
    ran: Ran,
  ) -> Result<Reply, Failure> {
    let receiver = &self.receiver;
    let db = receiver.db();
    let Ran {
      session,
      standing,
      delivered,
      ended,
      judged,
      replaced,
      started_id,
      cut,
      run,
      before,
    } = ran;
    let answer = ended.get("answer").and_then(Value::as_str).unwrap_or_default();
    let outcome = ended.get("outcome").and_then(Value::as_str).unwrap_or_default();

    let compacted = ended.get("compacted").and_then(Value::as_bool).unwrap_or(false);

    if delivered == Delivery::Delivered {
      let _ = remember_room(receiver, &session.id, chat_id).await;

      // A send whose program compacted the session inside it left what it was handed, and what the session held
      // before, as a summary alone: the record of what it holds is let go as after a fold, so the next send hands
      // it in full again (docs/unified-bmo.md, 「The system prompt and the room switch」).
      if compacted {
        super::fold::forget_held(receiver, agent, chat_id, &session.id).await;
      }

      let _ = remember(
        db,
        agent,
        &Leaving {
          chat_id,
          route: Route {
            provider: standing.provider.as_deref().unwrap_or_default().to_owned(),
            model: standing.model.as_deref().unwrap_or_default().to_owned(),
            session: Some(session.id.to_owned()),
            transcript: None,
          },
          moved: standing.prefix_change_reason.clone(),
          judged,
          resumed: replaced.is_empty().then_some(started_id),
          cache_reads: standing.context.get("cacheReadTokens").and_then(Value::as_i64),
          input: standing.context.get("inputTokens").and_then(Value::as_i64),
          text: answer.to_owned(),
        },
      )
      .await;
    }

    let reason = ended.get("reason").and_then(Value::as_str).unwrap_or_default().to_owned();

    match outcome {
      "stopped" => Err(Failure::Stopped),
      // A send that ended failed after the agency went away under it, as its restart cuts the stream and the send,
      // was cut rather than broken (docs/bmo-window.md, 「Quiet instruction」).
      "failed" if cut => Err(Failure::Cut {
        by: CutBy::Agency,
        why: reason,
      }),
      // A send its engine ended with an error says so, with the error's kind where the engine named one.
      "failed" => Err(match ended.get("engineError").filter(|engine| engine.is_object()) {
        Some(engine) => Failure::Engine {
          reason,
          kind: engine.get("kind").and_then(Value::as_str).map(str::to_owned),
        },
        None => Failure::Failed(reason),
      }),
      _ => {
        // A short answer can end before the round ever reads the log: a send the agency answered that it went in is
        // what marks the messages this round handed it (docs/messages.md, 「Read counts」).
        if delivered == Delivery::Delivered {
          follower.mark_handed().await;
        }

        Ok(Reply {
          text: answer.to_owned(),
          mode: standing.provider,
          account: None,
          session: Some(session.id),
          context_tokens: standing.context.get("carried").and_then(Value::as_i64),
          context_window: standing.context.get("window").and_then(Value::as_i64),
          fold_ratio: standing.fold_ratio,
          folds_itself: standing.folds_itself,
          compacted,
          replaced: replaced.clone(),
          run: run.clone(),
          before,
        })
      }
    }
  }
}

/// What became of an offer of the words that came for the lane's rooms while a round works: what the agency said
/// of them, a push that failed counting as refused, whether it answered that no such run is going, and whether the
/// look had no words at all and therefore asked the agency nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Offered {
  pub said: Option<Said>,
  pub run_gone: bool,
  pub unasked: bool,
}

// A run the stream told no end of, which the round re-attaches to and reads the end the agency kept.
fn cut_unheard(followed: &mut Followed, session: &str) {
  match followed.run() {
    Some(run) => {
      eprintln!(
        "session {session}: run {run} is no longer going and no end of it was heard; re-attaching to read it"
      )
    }
    None => eprintln!(
      "session {session}: its send answered and no run of it was ever named; re-attaching to read what stands"
    ),
  }

  followed.cut();
}

/// The words that came for the lane's rooms while its round works, offered to its send and settled on what the
/// agency said became of them; a look with no words asks the agency nothing, and `unasked` says so.
pub async fn pushed(agency: &dyn Agency, session: &str, aside: &dyn Aside) -> Offered {
  let Some(Offer {
    words,
    answers,
    now,
  }) = aside.offer().await
  else {
    return Offered {
      unasked: true,
      ..Offered::default()
    };
  };
  let mut run_gone = false;
  let files = aside.files(&words).await;
  let said = match agency.push(session, &words, &files, &answers, now).await {
    Ok(said) => said,
    Err(why) => {
      eprintln!("session {session}: words for the working send did not go in: {why}");
      run_gone = matches!(
        why,
        PortFailure::Answered {
          status: 404 | 409 | 410,
          ..
        }
      );
      Said::Refused
    }
  };

  aside.settle(said.into()).await;

  Offered {
    said: Some(said),
    run_gone,
    unasked: false,
  }
}

impl Carry {
  // The backstop beside a send being carried: answers only once the named run has read as over for the whole of
  // the stall span with the round still going on, so whatever holds the round is let go. Another run going reads
  // as over, except while the agent's handoff is asked: the agency then lends the session to the handoff's sends
  // with the round's run still waiting. A read the agency did not answer says nothing either way.
  async fn outlived(&self, agent: &str, follower: &Follower) -> Failure {
    let receiver = &self.receiver;
    let agency = receiver.units().agency.clone();
    let (look, span) = receiver.stall_watch();
    let mut over: Option<(String, Instant)> = None;

    loop {
      tokio::time::sleep(look).await;

      let Some((session, run)) = follower.run() else {
        over = None;
        continue;
      };

      if over.as_ref().is_some_and(|(seen, _)| *seen != run) {
        over = None;
      }

      match reading(agency.as_ref(), &session, &run, receiver.answer_within()).await {
        Reading::Going => over = None,
        Reading::Elsewhere if handoff::Asking::under_way(agent) => over = None,
        Reading::Unanswered => {}
        Reading::Over | Reading::Elsewhere => {
          let since = over.get_or_insert_with(|| (run.clone(), Instant::now())).1;

          if since.elapsed() >= span {
            return Failure::Transport(format!(
              "session {session}'s run {run} has read as over for {} s with its round still going on",
              since.elapsed().as_secs()
            ));
          }
        }
      }
    }
  }
}

impl Carrying for Carry {
  fn carry<'a>(
    &'a self,
    asking: &'a Asking,
    held: &'a Held,
    follower: &'a Follower,
  ) -> BoxFuture<'a, Result<Reply, Failure>> {
    Box::pin(async move {
      tokio::select! {
        biased;
        ended = Box::pin(self.carries(asking, held, follower)) => ended,
        why = self.outlived(&held.lane, follower) => Err(why),
      }
    })
  }
}
