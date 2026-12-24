//! The wake (docs/wake.md, 「Who reaches the session」): which designated agents of the room a message wakes,
//! decided for every one of them by one rule, and each woken agent's round handed on to its conversations in the
//! one runner, every agent the same way. Everything else stops here, before any queue, so no gate and no round is
//! spent on it. A conversation already running in the room is no ground: an instruction or a skipped round keeps
//! one alive with no window, and a room is never listened to on that account. A read-only room wakes no agent at
//! all.

pub mod agents;
pub mod question;
pub mod rest;
pub mod standing;

use std::cmp::Reverse;

use futures_util::future::BoxFuture;

use receiver_policy::chat_round::CHAT_ROUND;
use receiver_policy::wake::WAKE;

use super::{How, Inbound, NotReceived, Receiver, Room, Wake, rows};
use crate::answer_watches;
use crate::chat::shape::line_sender;
use crate::roads::{Road, providers};
use agents::{Designated, group_room, holds_own, owned_by, room_designated, window_until};
use rest::{resting, road_answers};

/// How a message is woken on: the words its call is read from, a file's caption where it carries one, and
/// whether an agent filed it.
pub struct Basis<'a> {
  text: &'a str,
  by_agent: bool,
}

/// Why a message wakes one designated agent: it is called, answered, alone in the room, inside its window, or
/// from a sender it keeps an answer watch on.
// Declared in the order one ground outranks another where one agent alone takes a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Ground {
  Called,
  Answered,
  Alone,
  Window,
  Watched,
}

impl Ground {
  // A call or a reply to the agent's own words opens its window in the room, as an answer of its own does.
  fn opens_window(self) -> bool {
    matches!(self, Self::Called | Self::Answered)
  }
}

// A unit's answer that did not come is said once and read as no answer, so one unit that does not answer
// never stops a room another unit holds.
pub(crate) fn asked<T>(what: &str, answer: Result<T, impl std::fmt::Display>) -> Option<T> {
  answer.map_err(|why| eprintln!("bmo-receiver: the wake asked {what}: {why}")).ok()
}

/// The wake: the one rule every message is judged by.
pub struct Waking;

impl Wake for Waking {
  fn words<'a>(
    &'a self,
    receiver: &'a Receiver,
    inbound: &'a Inbound,
    room: Room,
    owner: bool,
    how: How,
  ) -> BoxFuture<'a, Result<(), NotReceived>> {
    Box::pin(async move {
      woken_on(
        receiver,
        inbound,
        room,
        owner,
        &Basis {
          text: &inbound.text,
          by_agent: how == How::Filed,
        },
      )
      .await
    })
  }

  fn file<'a>(
    &'a self,
    receiver: &'a Receiver,
    inbound: &'a Inbound,
    room: Room,
    owner: bool,
    caption: &'a str,
  ) -> BoxFuture<'a, Result<(), NotReceived>> {
    Box::pin(wake_file(receiver, inbound, room, owner, caption))
  }
}

/// A message woken on: every designated agent of the room it wakes is handed it. A person's message no agent
/// takes says why in the journal, once (docs/wake.md, 「Who reaches the session」).
pub async fn woken_on(
  receiver: &Receiver,
  inbound: &Inbound,
  room: Room,
  owner: bool,
  basis: &Basis<'_>,
) -> Result<(), NotReceived> {
  let archive = receiver.db();
  let chat_id = inbound.chat_id;
  let now = crate::now_ms();
  let owed = owed_an_answer(receiver, inbound, basis).await;

  // The console reads a job's questions beside the queue, so a question settled here is news of the same kind
  // as a moved row, and so is one whose clock a talk has stopped.
  if owner
    && crate::accounts::private_to_administrator(receiver, chat_id).await
    && question::answered(receiver, inbound, basis.text).await?
  {
    asked("the queue's standing moved", receiver.units.job.queue_moved(None).await);

    return Ok(());
  }

  if let Some(why) = wakes_nobody(receiver, chat_id).await? {
    if owed {
      unanswered(inbound, why);
    }

    return Ok(());
  }

  // Dropped here even where it calls an agent, so it is said whoever wrote it: a road that filed a message too
  // early in the room's line is found in the journal, not taken for one never sent.
  if rows::is_read(archive, chat_id, inbound.message_id).await? {
    let position = rows::last_read(archive, chat_id).await?.unwrap_or_default();

    unanswered(inbound, &format!("it stands at or before the read position (message {position})"));

    return Ok(());
  }

  if !basis.by_agent
    && !owner
    && let Some(sender) = inbound.sender_id
    && standing::is_muted(receiver, chat_id, sender).await?
  {
    unanswered(inbound, "its sender is muted in the room");

    return Ok(());
  }

  // The owner's private chat is gated like any room: his words wait for the rest to lift rather than going into a
  // round that could only fail (docs/receiver.md, 「Where it stands」).
  let rest_gated = resting(receiver).await?;
  let (agents, alone) = room_designated(receiver, chat_id, room, crate::listings::Asked::Wake).await?;
  let mut kept_out = KeptOut::default();
  let own = called_own(receiver, inbound, room, &agents, basis).await?;
  let taker = sole_taker(receiver, inbound, &agents, own.as_ref(), alone, basis, now).await?;
  let passed_over = |name: &str| taker.as_deref().is_some_and(|taker| taker != name);

  for agent in &agents {
    if passed_over(&agent.name) {
      kept_out.say(&agent.name, "another agent takes the message");
      continue;
    }

    let ground = match weigh(receiver, agent, inbound, alone, basis, now).await? {
      Weighed::Woken(ground) => ground,
      Weighed::Own => {
        kept_out.own = true;
        continue;
      }
      Weighed::Unwoken => {
        kept_out.say(
          &agent.name,
          "no call, no reply to its words, its window closed and no answer watch on its sender",
        );
        continue;
      }
      Weighed::Barred(why) => {
        kept_out.say(&agent.name, &why);
        continue;
      }
    };
    let files = if !owner && !basis.by_agent {
      files_leading_up(receiver, inbound, &agents).await?
    } else {
      Vec::new()
    };

    // Every woken agent's round goes to its own conversations, which open and close its window in the room.
    let handed = hand(
      receiver,
      &agent.name,
      inbound,
      &files,
      ground.opens_window(),
      ground == Ground::Window,
      room,
      rest_gated,
    )
    .await;

    kept_out.handed(&agent.name, handed);
  }

  if let Some(own) = own.filter(|own| !passed_over(&own.name)) {
    if let Some(why) = barred(receiver, &own, inbound).await {
      kept_out.say(&own.name, &why);
    } else {
      let handed = hand(receiver, &own.name, inbound, &[], true, false, room, rest_gated).await;

      kept_out.handed(&own.name, handed);
    }
  }

  if owed && let Some(why) = kept_out.why() {
    unanswered(inbound, &why);
  }

  Ok(())
}

/// The one agent that takes a message in a room a supervisor of one room answers, so two never answer the same
/// words: of those a ground holds for, the first called, then the one replied to, then the one whose window opened
/// last, then one watching its sender. An agent's line is weighed with its writer among them, and where the writer
/// comes first it wakes nobody. None where the room is no such room, so every agent is weighed on its own, and
/// where no ground holds for any.
async fn sole_taker(
  receiver: &Receiver,
  inbound: &Inbound,
  agents: &[Designated],
  own: Option<&Designated>,
  alone: bool,
  basis: &Basis<'_>,
  now: i64,
) -> Result<Option<String>, NotReceived> {
  if !agents.iter().any(|agent| agent.bound_room.is_some()) {
    return Ok(None);
  }

  let writer = rows::kept_agent(receiver.db(), inbound.chat_id, inbound.message_id).await?;
  let mut ranked = Vec::new();

  for agent in agents.iter().chain(own) {
    // The writer's own name in its own line calls nobody.
    let words = if writer.as_deref() == Some(&agent.name) { "" } else { basis.text };
    let heard = Basis {
      text: words,
      by_agent: basis.by_agent,
    };
    // A person's own supervisor called into the room is here by that call alone.
    let ground = if own.is_some_and(|own| own.name == agent.name) {
      Some(Ground::Called)
    } else {
      ground_of(receiver, agent, inbound, alone, &heard, now).await?
    };
    let Some(ground) = ground else { continue };

    if barred(receiver, agent, inbound).await.is_some() {
      continue;
    }

    let called = match ground {
      Ground::Called => agent.called_at(words).map(|(at, length)| (at, Reverse(length))),
      _ => None,
    };
    let opened = match ground {
      Ground::Window => {
        let length = agent.window_seconds.unwrap_or(CHAT_ROUND.conversation.window_seconds);

        window_until(receiver.db(), inbound.chat_id, &agent.name).await? - length * 1_000
      }
      _ => 0,
    };

    ranked.push((ground, called, Reverse(opened), agent.name.clone()));
  }

  Ok(ranked.into_iter().min().map(|(.., name)| name))
}

/// Whether a message is a word owed an answer, so its waking nobody is said: not one an agent filed, nor
/// one the room's record keeps as an agent's line (docs/wake.md, 「Who reaches the session」).
async fn owed_an_answer(receiver: &Receiver, inbound: &Inbound, basis: &Basis<'_>) -> bool {
  if basis.by_agent {
    return false;
  }

  rows::kept_agent(receiver.db(), inbound.chat_id, inbound.message_id)
    .await
    .ok()
    .flatten()
    .is_none()
}

// The one journal line a kept message no agent takes is said in (docs/wake.md, 「Who reaches the session」).
fn unanswered(inbound: &Inbound, why: &str) {
  println!("chat {}: message {} wakes nobody: {why}", inbound.chat_id, inbound.message_id);
}

/// What kept each designated agent of a room from a message, gathered as the room is weighed agent by agent, so
/// a message nobody takes is said once with every agent's reason.
#[derive(Default)]
struct KeptOut {
  // Whether the message is one agent's own words, which is no word owed an answer.
  own: bool,
  // Whether any agent's conversations took it.
  taken: bool,
  reasons: Vec<String>,
}

impl KeptOut {
  fn say(&mut self, agent: &str, why: &str) {
    self.reasons.push(format!("{agent}: {why}"));
  }

  fn handed(&mut self, agent: &str, handed: Result<(), &'static str>) {
    match handed {
      Ok(()) => self.taken = true,
      Err(why) => self.say(agent, why),
    }
  }

  // Why nobody took the message, where nobody did and it is owed an answer.
  fn why(&self) -> Option<String> {
    if self.taken || self.own {
      return None;
    }

    if self.reasons.is_empty() {
      return Some("the room designates no agent".to_owned());
    }

    Some(self.reasons.join("; "))
  }
}

/// The caller's own supervisor a person calls by name into a group room that does not name it, where the person is a
/// member of the room and the room is no avatar room naming a narrower list of its own (docs/wake.md,
/// 「Who reaches the session」); none otherwise.
async fn called_own(
  receiver: &Receiver,
  inbound: &Inbound,
  room: Room,
  agents: &[Designated],
  basis: &Basis<'_>,
) -> Result<Option<Designated>, NotReceived> {
  if !group_room(room) || basis.by_agent {
    return Ok(None);
  }

  let Some(sender) = inbound.sender_id else {
    return Ok(None);
  };
  let Some(user) = receiver.units.web.user_of_sender(sender).await.ok().flatten() else {
    return Ok(None);
  };

  own_of(receiver, inbound, agents, basis.text, &user).await
}

// The supervisor `user` owns, where the words call it, the room does not name it and the user is a member there.
async fn own_of(
  receiver: &Receiver,
  inbound: &Inbound,
  agents: &[Designated],
  text: &str,
  user: &str,
) -> Result<Option<Designated>, NotReceived> {
  let Some(own) = owned_by(receiver, user).await? else {
    return Ok(None);
  };

  if agents.iter().any(|agent| agent.name == own.name) || !own.called_by(text) {
    return Ok(None);
  }

  Ok(member(receiver, inbound, user).await?.then_some(own))
}

// Whether a person's kept message calls the agent into the room, by the rule `called_own` judges it by as it comes,
// but an error where who wrote it cannot be read.
async fn calls(
  receiver: &Receiver,
  agent: &str,
  (chat_id, message_id): (i64, i64),
  room: Room,
  agents: &[Designated],
) -> Result<bool, NotReceived> {
  if !group_room(room) {
    return Ok(false);
  }

  let db = receiver.db();
  let Some(inbound) = rows::message(db, chat_id, message_id, Road::Record.key()).await? else {
    return Ok(false);
  };
  let Some(sender) = inbound.sender_id else {
    return Ok(false);
  };
  let Some(user) = receiver.units.web.user_of_sender(sender).await? else {
    return Ok(false);
  };
  let words = rows::wake_words(db, chat_id, message_id, &inbound.text).await?;
  let own = own_of(receiver, &inbound, agents, &words, &user).await?;

  Ok(own.is_some_and(|own| own.name == agent))
}

/// Whether the person who said a message is a member of its room: one whose words a chat service carrying the room
/// handed over, which holds them among the room's people, or an account the room holds among its console members.
async fn member(receiver: &Receiver, inbound: &Inbound, user: &str) -> Result<bool, NotReceived> {
  if inbound.via != Road::Record.key() {
    return Ok(true);
  }

  let Ok(account) = user.trim().parse::<i64>() else {
    return Ok(false);
  };

  Ok(crate::accounts::member(receiver.db(), inbound.chat_id, account).await?.is_some())
}

/// A message carrying a file, once its file is gathered, woken on by the same rule as words, read off its
/// caption, whoever sent it: a picture with no caption in a group whose window is closed wakes nobody.
pub async fn wake_file(
  receiver: &Receiver,
  inbound: &Inbound,
  room: Room,
  owner: bool,
  caption: &str,
) -> Result<(), NotReceived> {
  woken_on(
    receiver,
    inbound,
    room,
    owner,
    &Basis {
      text: caption,
      by_agent: false,
    },
  )
  .await
}

/// Whether a message wakes one agent of its room, by the rule every message is judged by.
pub async fn wakes(
  receiver: &Receiver,
  agent: &str,
  inbound: &Inbound,
  room: Room,
) -> Result<bool, NotReceived> {
  if wakes_nobody(receiver, inbound.chat_id).await?.is_some() {
    return Ok(false);
  }

  let (agents, alone) =
    room_designated(receiver, inbound.chat_id, room, crate::listings::Asked::Wake).await?;
  let Some(agent) = agents.iter().find(|one| one.name == agent) else {
    return Ok(false);
  };

  let words = rows::wake_words(receiver.db(), inbound.chat_id, inbound.message_id, &inbound.text).await?;
  let basis = Basis {
    text: &words,
    by_agent: false,
  };
  let now = crate::now_ms();
  let own = called_own(receiver, inbound, room, &agents, &basis).await?;
  let taker = sole_taker(receiver, inbound, &agents, own.as_ref(), alone, &basis, now).await?;

  if taker.is_some_and(|taker| taker != agent.name) {
    return Ok(false);
  }

  let weighed = weigh(receiver, agent, inbound, alone, &basis, now).await?;

  Ok(matches!(weighed, Weighed::Woken(_)))
}

/// Whether a room is a person's one-to-one with a supervisor's own account: starting it called that supervisor, so
/// it is listened to as the room list's rooms are (docs/wake.md, 「Who reaches the session」).
pub async fn own_one_to_one(receiver: &Receiver, chat_id: i64) -> Result<bool, String> {
  if !receiver.roads().room_facts(chat_id).await?.one_to_one() {
    return Ok(false);
  }

  let Ok(awake) = agents::awake(receiver).await else { return Ok(false) };

  Ok(
    !agents::accounted_in(receiver, chat_id, &awake, crate::listings::Asked::Wake)
      .await?
      .is_empty(),
  )
}

// Why the room wakes no agent at all, where it wakes none: one the receiver does not listen to, one added for the
// user alone, an archived room, or a read-only room, which only the owner's account reads (docs/receiver.md, 「A
// read-only room」).
async fn wakes_nobody(receiver: &Receiver, chat_id: i64) -> Result<Option<&'static str>, NotReceived> {
  // A room the console's room list does not hold is kept and not listened to (docs/wake.md, 「Who reaches the
  // session」).
  if !receiver.listens(chat_id).await? && !own_one_to_one(receiver, chat_id).await? {
    return Ok(Some("the room is not listened to"));
  }

  // An archived room is locked: its record stands and nothing in it wakes an agent (docs/receiver.md, 「An archived
  // room」).
  if crate::roads::archived::archived(receiver.db(), chat_id).await?.is_some() {
    return Ok(Some("the room is archived"));
  }

  let read_only = providers::read_only(receiver.db(), receiver.roads(), chat_id).await?;

  Ok(read_only.then_some("the room is read-only"))
}

/// What weighing a message for one designated agent of its room came to.
enum Weighed {
  /// It wakes the agent, on this ground.
  Woken(Ground),
  /// It is the agent's own words, which never wake it.
  Own,
  /// No ground holds for it.
  Unwoken,
  /// A ground holds, and the delegation chain keeps the agent from the chat service the words came through, for
  /// this reason.
  Barred(String),
}

// Why a message wakes one agent of its room, or why it does not: a ground for it, which the delegation chain may
// still bar.
async fn weigh(
  receiver: &Receiver,
  agent: &Designated,
  inbound: &Inbound,
  alone: bool,
  basis: &Basis<'_>,
  now: i64,
) -> Result<Weighed, NotReceived> {
  let weighed = grounded(receiver, agent, inbound, alone, basis, now).await?;

  if matches!(weighed, Weighed::Woken(_))
    && let Some(why) = barred(receiver, agent, inbound).await
  {
    return Ok(Weighed::Barred(why));
  }

  Ok(weighed)
}

/// Why the delegation chain keeps an agent from words a chat service handed over (docs/wake.md, 「Who reaches the
/// session」).
async fn barred(receiver: &Receiver, agent: &Designated, inbound: &Inbound) -> Option<String> {
  super::chain::bars(receiver, agent.owner_account, &Road::of(&inbound.via))
    .await
    .map(|why| why.to_string())
}

// Whether a ground holds for a message to wake one agent of its room. One rule for every agent, whoever wrote the
// message: its own words never wake it, and whose words a line holds is read off the line, never its number.
async fn grounded(
  receiver: &Receiver,
  agent: &Designated,
  inbound: &Inbound,
  alone: bool,
  basis: &Basis<'_>,
  now: i64,
) -> Result<Weighed, NotReceived> {
  // Its own words are those the record keeps as its: whose a kept line is, the row's agent says, and in a room
  // read through a person's account the person's words and the agent's stand under one and the same number
  // (docs/wake.md, 「Who reaches the session」).
  if holds_own(receiver.db(), inbound.chat_id, inbound.message_id, &agent.name).await? {
    return Ok(Weighed::Own);
  }

  Ok(
    ground_of(receiver, agent, inbound, alone, basis, now)
      .await?
      .map_or(Weighed::Unwoken, Weighed::Woken),
  )
}

// The first ground that holds for a message to wake an agent, whoever wrote it.
async fn ground_of(
  receiver: &Receiver,
  agent: &Designated,
  inbound: &Inbound,
  alone: bool,
  basis: &Basis<'_>,
  now: i64,
) -> Result<Option<Ground>, NotReceived> {
  let archive = receiver.db();

  if agent.called_by(basis.text) {
    return Ok(Some(Ground::Called));
  }

  // A reply reaches the agent whose words the row it answers holds, never whoever its number says.
  if let Some(replied) = inbound.reply_to_message_id
    && holds_own(archive, inbound.chat_id, replied, &agent.name).await?
  {
    return Ok(Some(Ground::Answered));
  }

  // A private chat needs no name for a person's words alone, so two agents answering it do not wake each other on
  // every answer.
  if alone && !basis.by_agent {
    return Ok(Some(Ground::Alone));
  }

  if window_until(archive, inbound.chat_id, &agent.name).await? > now {
    return Ok(Some(Ground::Window));
  }

  let watches = answer_watches::on(archive, inbound.chat_id, &agent.name).await?;

  if !watches.is_empty() {
    let sender = line_sender(receiver, inbound).await;

    if watches.iter().any(|watch| watch.person == sender) {
      return Ok(Some(Ground::Watched));
    }
  }

  Ok(None)
}

/// The files a person posted just before words of theirs that woke the default answerer, which woke nobody
/// themselves: a file is held to the same grounds as words, so a member's file and the request typed after it
/// reach the session only where the request brings the file along.
async fn files_leading_up(
  receiver: &Receiver,
  inbound: &Inbound,
  agents: &[Designated],
) -> Result<Vec<Inbound>, NotReceived> {
  let archive = receiver.db();
  let Some(sender) = inbound.sender_id else {
    return Ok(Vec::new());
  };

  let earlier =
    rows::recent_messages(archive, inbound.chat_id, WAKE.file_lead_messages, &inbound.via).await?;
  let before = earlier
    .iter()
    .position(|one| one.message_id == inbound.message_id)
    .map_or(&earlier[..], |at| &earlier[..at]);
  let mut files = Vec::new();
  // The sound of a part said in a live talk is its own words, handed once, so it leads up to no later words.
  let spoken = crate::chat::live::live_lines(archive, inbound.chat_id, before).await?;

  for one in before {
    let leads = !spoken.contains(&one.message_id)
      && one.sender_id == Some(sender)
      && one.message_id != inbound.message_id
      && (inbound.sent_at - WAKE.file_lead_seconds * 1_000..=inbound.sent_at).contains(&one.sent_at);

    if !leads || !rows::carries_file(archive, one.chat_id, one.message_id).await? {
      continue;
    }

    let words = rows::wake_words(archive, one.chat_id, one.message_id, &one.text).await?;

    if !agents.iter().any(|agent| agent.called_by(&words)) {
      files.push(one.clone());
    }
  }

  Ok(files)
}

/// A woken agent's round handed to its conversations: the files leading up to the message first, then the
/// message, opening the window where its ground does, each read through a reader where it came by a mode its
/// road cannot pin an answer to; taken, or why not. A round the rest's gate closed is taken only where the agent's
/// one road answers through the rest.
#[allow(clippy::too_many_arguments)]
pub async fn hand(
  receiver: &Receiver,
  agent: &str,
  inbound: &Inbound,
  files: &[Inbound],
  opens_window: bool,
  window_only: bool,
  room: Room,
  rest_gated: bool,
) -> Result<(), &'static str> {
  if rest_gated
    && asked("whether the agent's road answers", road_answers(receiver, agent).await) != Some(true)
  {
    rest::note_held(receiver, agent, inbound.chat_id, std::slice::from_ref(inbound)).await;

    return Err("its road is closed by the rest");
  }

  let Some(runner) = receiver.runner() else {
    return Err("no conversations stand to take it");
  };

  // An agent of an account that has left is woken nowhere (docs/wake.md, 「Who reaches the session」).
  if !agents::account_stands(receiver, agent).await {
    return Err("its account has left");
  }

  // An agent whose words could go out in no account the room's services take is woken nowhere there, and the
  // journal says why (docs/wake.md, 「Who reaches the session」).
  if let Err(why) = speaks_in(receiver, agent, inbound.chat_id).await {
    eprintln!("chat {}: {agent} has no voice there: {why}", inbound.chat_id);

    return Err("it has no voice in the room that the room's services take");
  }

  let pinnable = receiver.roads().pinnable(&inbound.via, inbound.mode.as_deref()).await;
  let read_through = inbound.via_reader.unwrap_or(!pinnable);
  // Whose every handed line the record keeps it as, read off the rows once and stamped onto the lines, so the
  // round's readings never fall back on a sender number (docs/messages.md, 「The archive」).
  let mut words = files.to_vec();
  words.push(inbound.clone());
  let agents = rows::agent_message_ids(receiver.db(), inbound.chat_id, &words)
    .await
    .unwrap_or_default();
  let carried = |message: &Inbound| Inbound {
    via_reader: Some(read_through),
    agents_own: Some(agents.contains(&message.message_id)),
    ..message.clone()
  };
  let carried_files = files.iter().map(carried).collect::<Vec<Inbound>>();
  let taken = runner
    .hand(agent, &carried_files, &carried(inbound), room, opens_window, window_only)
    .await;

  if taken { Ok(()) } else { Err("its conversations did not take it") }
}

/// Whether an agent's words can go out in a room: anywhere on the record, and on a chat service's room where it
/// has a voice there, its words going in its owner's account only where the room's services take that account;
/// why not where they cannot.
async fn speaks_in(receiver: &Receiver, agent: &str, chat_id: i64) -> Result<(), String> {
  let Some(crate::roads::Road::Service(key)) = receiver.roads().own(chat_id).await? else {
    return Ok(());
  };

  match crate::chat::reply::speaking(receiver, &key, agent, chat_id, crate::listings::Asked::Wake).await? {
    crate::chat::reply::Speaking::Voiceless(why) => Err(crate::chat::reply::voiceless(agent, chat_id, why)),
    crate::chat::reply::Speaking::Owners(account) => {
      match crate::roads::added::owner_voice(receiver.db(), receiver.roads(), chat_id).await {
        Ok(Some(blocked)) => Err(format!(
          "its words go in its owner's account {account}, which {} does not take there ({})",
          blocked.label, blocked.code
        )),
        _ => Ok(()),
      }
    }
    _ => Ok(()),
  }
}
