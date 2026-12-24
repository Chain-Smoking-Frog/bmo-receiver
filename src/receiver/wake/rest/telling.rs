//! The rest's lines in the rooms (docs/voiced-notices.md, 「Rest and a run's fall」), told by one task that wakes as
//! something is noted and on the rest policy's clock. A usage limit is told by each agent it silences, in its own
//! name: in every administrator's private room it answers, and in each room where it left a person's words
//! unanswered. The lifting is told where the limit was, once the deployment has answered for the policy's while, so
//! a limit that lifts and falls again is one limit to the rooms. What was told stands in the store before it is
//! said, so neither a restart nor a send that broke says a line twice. Each send writes what it came to as it ends,
//! however late, and no line goes out while an earlier one of the agent is on its way to the room.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures_util::future::join_all;
use receiver_codes::FixedLine;
use receiver_policy::chat_health::CHAT_HEALTH;
use receiver_policy::rest::REST;
use receiver_ports::agency::RestKind;
use tokio::sync::Notify;
use tokio::task::AbortHandle;

use super::{HELD_ROOM, HeldRoom, LIMIT, Limit, NOTICE, Stage, ahead, rest, road_answers};
use crate::accounts::{self, Privacy};
use crate::chat::instructions::why;
use crate::chat::notices::{Voiced, queue_notice_as};
use crate::chat::reply::{ReadyLine, ready_line_as};
use crate::chat::restart::{kick, notice_enabled};
use crate::listings::Asked;
use crate::receiver::chain::Barred;
use crate::receiver::wake::agents::Designated;
use crate::receiver::wake::{agents, calls, wakes_nobody};
use crate::receiver::{NotReceived, NotSaid, Receiver, Room};
use crate::roads::archived;
use crate::roads::providers::{self, Outcome};
use crate::run;
use crate::store::{Fault, settings};

// The setting the moment the deployment was first read answering again stands under, in epoch milliseconds, while a
// lifting is still to be told (docs/store.md, 「The settings」).
const OPEN_SINCE: &str = "rest_open_since";

/// What wakes the rest's telling, and its lines on their way, by room and agent.
#[derive(Default)]
pub struct RestTelling {
  noted: Notify,
  going: Mutex<HashMap<(i64, String), Going>>,
  unread: Mutex<HashMap<Asking, Unread>>,
}

// What is asked before a line.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Asking {
  // A room, of the agent that owes it a line.
  Line(i64, String),
  // Who answers a room.
  Answerers(i64),
  // Which room is the private one of an administrator, by account.
  PrivateRoom(i64),
  // Whether an agent may still voice a lifting queued for a room.
  QueuedLifting(i64, String),
}

impl fmt::Display for Asking {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Line(chat_id, agent) => write!(f, "chat {chat_id}: the rest's line of {agent}"),
      Self::Answerers(chat_id) => write!(f, "chat {chat_id}: the rest's line of whoever answers it"),
      Self::PrivateRoom(account) => write!(f, "the rest's line in the private room of account {account}"),
      Self::QueuedLifting(chat_id, agent) => write!(f, "chat {chat_id}: the lifting queued for {agent}"),
    }
  }
}

// How often in a row it could not be read, and before when it is not asked again, in epoch milliseconds.
struct Unread {
  times: u32,
  next_at: i64,
}

// A line on its way: the send itself, which may be cut off, and the task that writes what the send came to, which
// never is.
struct Going {
  send: AbortHandle,
  settling: AbortHandle,
}

impl RestTelling {
  /// Something was noted that a room may be owed a line for.
  pub fn notify_one(&self) {
    self.noted.notify_one();
  }

  async fn notified(&self) {
    self.noted.notified().await;
  }

  // What `with` makes of the lines still on their way, those that ended let go first.
  fn going<T>(&self, with: impl FnOnce(&mut HashMap<(i64, String), Going>) -> T) -> T {
    let mut going = self.going.lock().unwrap_or_else(PoisonError::into_inner);

    going.retain(|_, one| !one.settling.is_finished());
    with(&mut going)
  }

  fn any_going(&self) -> bool {
    self.going(|going| !going.is_empty())
  }

  // The line of the agent on its way to the room cut off; whether there was one.
  fn cut(&self, chat_id: i64, agent: &str) -> bool {
    self.going(|going| going.get(&(chat_id, agent.to_owned())).map(|one| one.send.abort()).is_some())
  }
}

impl RestTelling {
  fn unread(&self) -> MutexGuard<'_, HashMap<Asking, Unread>> {
    self.unread.lock().unwrap_or_else(PoisonError::into_inner)
  }

  // What `reading` answers at `now`, or none where it could not be read or was not asked, since the wait after an
  // earlier failure has not passed. The wait doubles each time as a line's does, up to the longest of a line's; the
  // journal is told the first time alone.
  async fn read<T>(
    &self,
    asking: Asking,
    now: i64,
    reading: impl Future<Output = Result<T, NotReceived>>,
  ) -> Option<T> {
    if self.unread().get(&asking).is_some_and(|unread| unread.next_at > now) {
      return None;
    }

    let why = match reading.await {
      Ok(read) => {
        self.unread().remove(&asking);

        return Some(read);
      }
      Err(why) => why,
    };
    let mut held = self.unread();
    let times = held.get(&asking).map_or(0, |unread| unread.times);

    if times == 0 {
      eprintln!("{asking} waits, asked again at growing spans: {why}");
    }

    let wait = REST.say_again_seconds << times.min(REST.say_tries - 2);

    held.insert(
      asking,
      Unread {
        times: times + 1,
        next_at: now + wait * 1_000,
      },
    );

    None
  }
}

/// The telling for as long as the process stands: one pass at a time, as something is noted and on the rest
/// policy's clock.
pub fn keep(receiver: Receiver) {
  tokio::spawn(async move {
    loop {
      if let Err(why) = pass(&receiver, crate::now_ms()).await {
        eprintln!("bmo-receiver: the rest's lines in the rooms: {why}");
      }

      tokio::select! {
        () = receiver.rest_telling().notified() => {}
        () = tokio::time::sleep(Duration::from_secs(REST.lift_check_seconds)) => {}
      }
    }
  });
}

/// One pass at `now`, in epoch milliseconds: the limit told where it is still owed while the deployment rests for
/// one, the lifting once it has answered for long enough. The agency answers `limit` for a refused login too, so a
/// rest is told as a limit only while a limit it published stands.
pub async fn pass(receiver: &Receiver, now: i64) -> Result<(), NotReceived> {
  let db = receiver.db();
  // Read before the agency is asked, so what is noted meanwhile is never taken for part of a rest that is over.
  let limit = settings::get(db, LIMIT).await?;
  // Read before the records, so a line that comes back as owed between the two is not missed.
  let going = receiver.rest_telling().any_going();
  let records = records(receiver).await?;
  let standing = rest(receiver).await?;

  if !standing.resting {
    return opened(receiver, now, limit, records, going).await;
  }

  settings::forget(db, OPEN_SINCE).await?;

  let published = limit.as_deref().and_then(Limit::read).filter(|limit| limit.stands(now));

  match published {
    Some(limit) if standing.kind == Some(RestKind::Limit) => {
      // The published end is that of the last login that closed, the agency's answer the earliest reopening.
      let until = standing.until.filter(|until| ahead(*until, now)).or(limit.until);

      begun(receiver, now, &FixedLine::RestBegins { until }, records).await
    }
    _ => Ok(()),
  }
}

// Which of the rest's two lines a send says.
#[derive(Clone, Copy)]
enum Saying {
  Limit,
  // The limit said to a room that holds an earlier one still stands, its lifting withdrawn before a round took it.
  LaterLimit,
  Lifting,
}

impl Saying {
  fn named(self) -> &'static str {
    match self {
      Saying::Limit | Saying::LaterLimit => "the limit's line",
      Saying::Lifting => "the lifting",
    }
  }
}

// A line made ready to be said, none where no sentence can be made of it, or why it is refused.
type Ready = Result<Option<ReadyLine>, NotSaid>;

/// One agent in one room, and what the store keeps of the two.
#[derive(Clone)]
struct Told {
  chat_id: i64,
  agent: String,
  record: HeldRoom,
  // The record as the store held it; none where it held none.
  stored: Option<String>,
}

impl Told {
  fn asking(&self) -> Asking {
    Asking::Line(self.chat_id, self.agent.clone())
  }

  fn key(&self) -> String {
    HELD_ROOM.key(self.chat_id, &[&self.agent])
  }

  async fn keep(&self, receiver: &Receiver, record: &HeldRoom) -> Result<(), Fault> {
    settings::set(receiver.db(), &self.key(), &record.kept()).await
  }

  async fn forget(&self, receiver: &Receiver) -> Result<(), Fault> {
    settings::forget(receiver.db(), &self.key()).await
  }

  // Whether the rest's line is kept from the room: one that is locked or switched off, an administrator's private
  // room that is only read, and any other where nothing wakes an agent or which is the infrastructure room. An
  // error where that turns on a chat service that did not answer.
  async fn kept_from(&self, receiver: &Receiver) -> Result<bool, NotReceived> {
    let (db, chat_id) = (receiver.db(), self.chat_id);
    let infrastructure = !self.record.voiced && Some(chat_id) == receiver.deployment().infra_room;

    if infrastructure
      || archived::archived(db, chat_id).await?.is_some()
      || !notice_enabled(db, chat_id, NOTICE).await
    {
      return Ok(true);
    }

    let strict = receiver.strictly();

    if self.record.voiced {
      return Ok(providers::read_only(db, strict.roads(), chat_id).await?);
    }

    Ok(wakes_nobody(&strict, chat_id).await?.is_some())
  }

  // The record with whether the agent answers the room settled, where it was not as the words were held; none where it
  // never did, the record gone and a one-to-one's own agent owing the line in its place.
  async fn settled(&self, receiver: &Receiver) -> Result<Option<Told>, NotReceived> {
    if self.record.unsettled.is_empty() {
      return Ok(Some(self.clone()));
    }

    let answerers = answerers(receiver, self.chat_id).await?;
    let mut called = false;

    if !answerers.holds(&self.agent)? {
      let Answerers {
        room, designated, ..
      } = &answerers;

      for message in &self.record.unsettled {
        called = calls(receiver, &self.agent, (self.chat_id, *message), *room, designated).await?;

        if called {
          break;
        }
      }

      if !called {
        self.hand_over(receiver, &answerers).await?;

        return Ok(None);
      }
    }

    Ok(Some(Told {
      record: HeldRoom {
        called,
        unsettled: vec![],
        ..self.record.clone()
      },
      ..self.clone()
    }))
  }

  // The record gone, each agent that does answer a one-to-one owing the line in its place.
  async fn hand_over(&self, receiver: &Receiver, answerers: &Answerers) -> Result<(), NotReceived> {
    if answerers.room.one_to_one() {
      answerers.all_read()?;

      for one in &answerers.designated {
        let key = HELD_ROOM.key(self.chat_id, &[&one.name]);

        settings::held_or_set(receiver.db(), &key, &HeldRoom::held().kept()).await?;
      }

      receiver.rest_telling().notify_one();
    }

    // One that took more words since it was read is judged by them at the next pass.
    match &self.stored {
      Some(stored) => Ok(settings::forget_as(receiver.db(), &self.key(), stored).await?),
      None => Ok(()),
    }
  }

  // Whether the agent still answers in the room: one the room designates, or one a person called into it by name
  // and the agency still registers and binds to no other room, whose account has not left. An error where that could
  // not be read.
  async fn answers(&self, receiver: &Receiver) -> Result<bool, NotReceived> {
    let stands = if self.record.called {
      agents::registered(receiver, &self.agent)
        .await?
        .is_some_and(|agent| agent.may_stand_in(self.chat_id))
    } else {
      answerers(receiver, self.chat_id).await?.holds(&self.agent)?
    };

    Ok(stands && agents::account_stands(receiver, &self.agent).await)
  }

  // The record of a room told of the limit, or being told.
  fn begun(&self) -> HeldRoom {
    HeldRoom {
      stage: Stage::Begun,
      tries: 0,
      next_at: None,
      ..self.record.clone()
    }
  }

  // The record after a send that certainly did not go: tried once more after a wait that doubles each time, counted
  // from the pass at `now` that sent it.
  fn failed(&self, stage: Stage, now: i64) -> HeldRoom {
    HeldRoom {
      stage,
      tries: self.record.tries + 1,
      next_at: Some(now + (REST.say_again_seconds << self.record.tries) * 1_000),
      ..self.record.clone()
    }
  }

  fn due(&self, now: i64) -> bool {
    self.record.tries < REST.say_tries && self.record.next_at.is_none_or(|next| next <= now)
  }

  // Whether a line may go out now by the record this pass read. An earlier one still on its way is cut off, and this
  // one waits for the next pass; a record written since, as a send that ended just now does, is judged at the next too.
  async fn clear(&self, receiver: &Receiver) -> Result<bool, Fault> {
    if receiver.rest_telling().cut(self.chat_id, &self.agent) {
      return Ok(false);
    }

    Ok(settings::get(receiver.db(), &self.key()).await? == self.stored)
  }

  // The line made ready to be said as the agent, a refusal within for `say` to settle; an error where what it turns on
  // could not be read, a chat service or a delegation chain that did not answer among it, so the room's record and its
  // count stay.
  async fn ready(&self, receiver: &Receiver, line: &FixedLine) -> Result<Ready, NotReceived> {
    match ready_line_as(&receiver.strictly(), &self.agent, self.chat_id, line).await {
      Err(NotSaid::Store(why)) => Err(why.into()),
      Err(NotSaid::Barred {
        why: Barred::Unread(why),
        ..
      }) => Err(why.into()),
      ready => Ok(ready),
    }
  }

  // The line made ready said as the agent by the pass at `now`. The send and the writing of what it came to go on in
  // tasks of their own past the policy's wait, so a service that never answers holds no other line.
  async fn say(&self, receiver: &Receiver, ready: Ready, saying: Saying, now: i64) {
    let speaking = receiver.clone();
    let send = tokio::spawn(async move {
      match ready? {
        Some(line) => line.say(&speaking).await,
        None => Ok(None),
      }
    });
    let cutting = send.abort_handle();
    let (told, keeping) = (self.clone(), receiver.clone());
    let settling = tokio::spawn(async move {
      let outcome = match send.await {
        Ok(Ok(_)) => Outcome::Taken,
        Ok(Err(why)) => {
          let outcome = why.outcome();

          told.unsaid(saying.named(), why);
          outcome
        }
        Err(why) => {
          told.unsaid(saying.named(), format!("its send broke off, so it counts as told: {why}"));
          Outcome::Unsure
        }
      };

      if let Err(why) = told.settle(&keeping, saying, outcome, now).await {
        told.unsaid(saying.named(), format!("what its send came to was not kept: {why}"));
      }
    });

    receiver.rest_telling().going(|going| {
      going.insert(
        (self.chat_id, self.agent.clone()),
        Going {
          send: cutting,
          settling: settling.abort_handle(),
        },
      )
    });

    if tokio::time::timeout(receiver.say_rest_within(), settling).await.is_err() {
      self.unsaid(saying.named(), "its send is not answered yet, and is settled as it ends");
    }
  }

  // The record a send leaves. The limit's stands as told already, the lifting's is gone already, so only a send that
  // did not go writes one, and never over a record written meanwhile. A later limit's stands however its send ended,
  // since the room is still to hear a lifting.
  async fn settle(
    &self,
    receiver: &Receiver,
    saying: Saying,
    outcome: Outcome,
    now: i64,
  ) -> Result<(), Fault> {
    let db = receiver.db();

    match (saying, outcome) {
      (_, Outcome::Taken | Outcome::Unsure)
      | (Saying::LaterLimit, _)
      | (Saying::Lifting, Outcome::Refused) => Ok(()),
      (Saying::Limit, Outcome::Refused | Outcome::Again) => {
        let owed = match outcome {
          Outcome::Again => self.failed(Stage::Held, now),
          // A refused line is not tried again under this limit.
          _ => HeldRoom {
            tries: REST.say_tries,
            ..self.record.clone()
          },
        };

        settings::set_as(db, &self.key(), &self.begun().kept(), &owed.kept()).await?;

        Ok(())
      }
      (Saying::Lifting, Outcome::Again) => {
        let ending = self.failed(Stage::Ending, now);

        if ending.tries < REST.say_tries {
          settings::held_or_set(db, &self.key(), &ending.kept()).await?;
        }

        Ok(())
      }
    }
  }

  fn unsaid(&self, what: &str, why: impl std::fmt::Display) {
    eprintln!("chat {}: {what} of {}: {why}", self.chat_id, self.agent);
  }
}

// Who answers a room, as far as its chat service said.
pub(super) struct Answerers {
  room: Room,
  designated: Vec<Designated>,
  // The agents of which it was not read whether they answer the room, by name.
  unread: Vec<String>,
}

impl Answerers {
  // Whether the agent is one of them; an error where that was not read.
  pub(super) fn holds(&self, agent: &str) -> Result<bool, String> {
    if self.unread.iter().any(|name| name == agent) {
      return Err(format!("whether {agent} stands in the room was not read"));
    }

    Ok(self.designated.iter().any(|one| one.name == agent))
  }

  // An error where one more may answer the room.
  fn all_read(&self) -> Result<(), String> {
    match self.unread.as_slice() {
      [] => Ok(()),
      unread => Err(format!("whether {} stand in the room was not read", unread.join(", "))),
    }
  }
}

// Who answers a room; an error where what decides it could not be read, a chat service that did not answer among it,
// so no record goes for a read that failed.
pub(super) async fn answerers(receiver: &Receiver, chat_id: i64) -> Result<Answerers, NotReceived> {
  let strict = receiver.strictly();
  let room = strict.roads().room_facts(chat_id).await?;
  let (designated, unread) = agents::room_designated_if_read(&strict, chat_id, room, Asked::Send).await?;

  Ok(Answerers {
    room,
    designated,
    unread,
  })
}

async fn records(receiver: &Receiver) -> Result<Vec<Told>, Fault> {
  let mut records = vec![];

  for (named, stored) in settings::named(receiver.db(), HELD_ROOM.prefix).await? {
    let read = named
      .split_once(':')
      .and_then(|(room, agent)| Some((room.parse::<i64>().ok()?, agent.to_owned())))
      .zip(serde_json::from_str::<HeldRoom>(&stored).ok());
    let Some(((chat_id, agent), record)) = read else {
      eprintln!("bmo-receiver: the record of a room the rest held, {named}, does not read");
      continue;
    };

    records.push(Told {
      chat_id,
      agent,
      record,
      stored: Some(stored),
    });
  }

  Ok(records)
}

// The private rooms of the platform administrators, and the accounts of those whose room could not be read.
#[derive(Default)]
struct Administrators {
  rooms: BTreeSet<i64>,
  unread: BTreeSet<i64>,
}

impl Administrators {
  // Each found on its own, so one whose chat service does not answer keeps no other waiting; an error where who they
  // are could not be read.
  async fn read(receiver: &Receiver, now: i64) -> Result<Self, NotReceived> {
    let strict = &receiver.strictly();
    let accounts: BTreeSet<i64> = crate::relations::platform_admins(receiver).await?.into_iter().collect();
    let found = join_all(accounts.into_iter().map(|account| async move {
      let reading = async { Ok(accounts::private_room_found(strict, account).await?) };

      (account, receiver.rest_telling().read(Asking::PrivateRoom(account), now, reading).await)
    }))
    .await;
    let mut administrators = Self::default();

    for (account, room) in found {
      match room {
        Some(room) => administrators.rooms.extend(room),
        None => {
          administrators.unread.insert(account);
        }
      }
    }

    Ok(administrators)
  }

  // Whether the room may be the private one of an administrator whose room could not be read.
  async fn may_hold(&self, receiver: &Receiver, chat_id: i64) -> Result<bool, NotReceived> {
    if self.unread.is_empty() || self.rooms.contains(&chat_id) {
      return Ok(false);
    }

    Ok(match accounts::privacy(&receiver.strictly(), chat_id).await? {
      Privacy::Of(account) => self.unread.contains(&account),
      Privacy::Sealed => true,
      Privacy::Shared => false,
    })
  }
}

// The limit told by every agent it silences, each room on its own so none waits for another's send. Where the
// administrators cannot be read nobody is told this time, since how a room hears the lifting depends on whether it
// is one of theirs; where one's room cannot be, only the rooms that may be it wait.
async fn begun(
  receiver: &Receiver,
  now: i64,
  line: &FixedLine,
  records: Vec<Told>,
) -> Result<(), NotReceived> {
  let administrators = Administrators::read(receiver, now).await?;
  let mut told: BTreeMap<(i64, String), Told> =
    records.into_iter().map(|told| ((told.chat_id, told.agent.clone()), told)).collect();
  let answered = join_all(administrators.rooms.iter().map(|&chat_id| async move {
    let reading = answerers(receiver, chat_id);

    (chat_id, receiver.rest_telling().read(Asking::Answerers(chat_id), now, reading).await)
  }))
  .await;

  for (chat_id, answerers) in answered {
    for agent in answerers.into_iter().flat_map(|answerers| answerers.designated) {
      told.entry((chat_id, agent.name.clone())).or_insert_with(|| Told {
        chat_id,
        agent: agent.name,
        record: HeldRoom::held(),
        stored: None,
      });
    }
  }

  let administrators = &administrators;
  let telling = told.into_values().map(|mut told| {
    if told.record.stage == Stage::Held {
      told.record.voiced = administrators.rooms.contains(&told.chat_id);
    }

    async move {
      let telling = async {
        if told.record.stage == Stage::Held && administrators.may_hold(receiver, told.chat_id).await? {
          return Ok(());
        }

        tell_begun(receiver, now, line, &told).await
      };

      receiver.rest_telling().read(told.asking(), now, telling).await;
    }
  });

  join_all(telling).await;

  Ok(())
}

async fn tell_begun(
  receiver: &Receiver,
  now: i64,
  line: &FixedLine,
  told: &Told,
) -> Result<(), NotReceived> {
  match told.record.stage {
    Stage::Begun => return Ok(()),
    // The lifting never arrived, so the room still holds that the limit stands.
    Stage::Ending => return Ok(told.keep(receiver, &told.begun()).await?),
    Stage::Held => {}
  }

  if !told.due(now) || told.kept_from(receiver).await? {
    return Ok(());
  }

  let Some(told) = told.settled(receiver).await? else {
    return Ok(());
  };

  if !told.answers(receiver).await? {
    return Ok(told.forget(receiver).await?);
  }

  if road_answers(receiver, &told.agent).await? {
    return Ok(());
  }

  let ready = told.ready(receiver, line).await?;

  if !told.clear(receiver).await? {
    return Ok(());
  }

  let saying = match withdraw_lifting(receiver, &told).await? {
    0 => Saying::Limit,
    _ => Saying::LaterLimit,
  };

  told.keep(receiver, &told.begun()).await?;
  told.say(receiver, ready, saying, now).await;

  Ok(())
}

// The deployment answers. What was held and never told is over at once; a room that was told hears the lifting once
// the deployment has answered for the policy's while.
async fn opened(
  receiver: &Receiver,
  now: i64,
  limit: Option<String>,
  records: Vec<Told>,
  going: bool,
) -> Result<(), NotReceived> {
  let db = receiver.db();

  if let Some(limit) = limit {
    settings::forget_as(db, LIMIT, &limit).await?;
  }

  let (held, told): (Vec<Told>, Vec<Told>) =
    records.into_iter().partition(|told| told.record.stage == Stage::Held);

  for held in held {
    if let Some(stored) = &held.stored {
      settings::forget_as(db, &held.key(), stored).await?;
    }
  }

  if told.is_empty() {
    // A lifting on its way may come back as owed, and has waited for the deployment already.
    if !going {
      settings::forget(db, OPEN_SINCE).await?;
      // A lifting already queued waits on past its record.
      receiver
        .rest_telling()
        .unread()
        .retain(|asking, _| matches!(asking, Asking::QueuedLifting(..)));
    }

    return Ok(());
  }

  let since: i64 = settings::held_or_set(db, OPEN_SINCE, &now.to_string())
    .await?
    .parse()
    .map_err(|why| Fault::new(format!("since when the deployment answers does not read: {why}")))?;

  if now - since < REST.lifted_after_seconds * 1_000 {
    return Ok(());
  }

  join_all(told.iter().map(|told| async move {
    receiver.rest_telling().read(told.asking(), now, tell_lifted(receiver, now, told)).await;
  }))
  .await;

  Ok(())
}

async fn tell_lifted(receiver: &Receiver, now: i64, told: &Told) -> Result<(), NotReceived> {
  if !told.due(now) {
    return Ok(());
  }

  // An agent that is gone altogether leaves nothing to wait for, whatever its room's chat service answers.
  if agents::registered(receiver, &told.agent).await?.is_none() || told.kept_from(receiver).await? {
    return Ok(told.forget(receiver).await?);
  }

  // The instruction pass lets go of a voiced notice whose agent answers the room no more.
  if !told.record.voiced && !told.answers(receiver).await? {
    return Ok(told.forget(receiver).await?);
  }

  if !road_answers(receiver, &told.agent).await? {
    return Ok(());
  }

  if told.record.voiced {
    return match told.clear(receiver).await? {
      true => voice_lifted(receiver, told).await,
      false => Ok(()),
    };
  }

  let ready = told.ready(receiver, &FixedLine::RestEnds).await?;

  if !told.clear(receiver).await? {
    return Ok(());
  }

  told.forget(receiver).await?;
  told.say(receiver, ready, Saying::Lifting, now).await;

  Ok(())
}

/// The kind of the row that has an agent voice the lifting. A row replaces a waiting one of its kind in the room,
/// whichever agent's it is, so the kind names the agent.
pub fn lifting_kind(agent: &str) -> String {
  format!("{}:{agent}", CHAT_HEALTH.rest_lifted.kind)
}

/// Whether an agent may still voice the lifting queued for a room, at `now` in epoch milliseconds: it answers the room
/// and the room is not read-only. None where that could not be read, a chat service that did not answer among it, or
/// was not asked again yet, the wait growing as a line's does (`RestTelling::read`).
pub async fn lifting_stands(receiver: &Receiver, agent: &str, chat_id: i64, now: i64) -> Option<bool> {
  let reading = async {
    if providers::read_only(receiver.db(), receiver.strictly().roads(), chat_id).await? {
      return Ok(false);
    }

    Ok(answerers(receiver, chat_id).await?.holds(agent)?)
  };

  receiver
    .rest_telling()
    .read(Asking::QueuedLifting(chat_id, agent.to_owned()), now, reading)
    .await
}

// An administrator's private room hears the lifting in the agent's own voice: a model answers again by then, and
// that round carries on the work the rest held. The record goes once the row stands, so a row not written is
// written at the next pass.
async fn voice_lifted(receiver: &Receiver, told: &Told) -> Result<(), NotReceived> {
  let notice = Voiced {
    fact: CHAT_HEALTH.rest_lifted.fact.clone(),
    kind: Some(lifting_kind(&told.agent)),
    events: vec![],
    rides: false,
  };

  queue_notice_as(receiver, &told.agent, told.chat_id, &notice).await?;
  told.forget(receiver).await?;
  kick(receiver);

  Ok(())
}

// The voiced lifting of an earlier limit withdrawn where no round has taken it, so the room hears one lifting, once the
// limit that stands now is over; how many rows went.
async fn withdraw_lifting(receiver: &Receiver, told: &Told) -> Result<u64, Fault> {
  run(
    receiver.db(),
    r#"UPDATE "instructions" SET "delivered_at" = $3, "let_go" = $4
       WHERE "chat_id" = $1 AND "kind" = $2 AND "handed_at" IS NULL AND "delivered_at" IS NULL"#,
    vec![
      told.chat_id.into(),
      lifting_kind(&told.agent).into(),
      crate::now_ms().into(),
      why::WITHDRAWN.into(),
    ],
  )
  .await
}
