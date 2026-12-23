//! A room given another number (docs/receiver.md, 「A room given another number」): a chat service tells that a chat the
//! receiver may hold under one number is another number now, and the two rooms become one, the new number's. The move
//! is kept as it is told and carried out beside the telling, again for as long as anything of it is owed: the
//! receiver's own rows and files, then each unit that holds rows of the room. The old number leads to the new room as
//! long as no chat stands under it, and an undoing puts both rooms back as they stood.

pub mod elsewhere;
pub mod files;
pub mod rows;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use bmo_chat_client::{NumberSpan, RoomMove};
use receiver_policy::room_moves::ROOM_MOVES;
use receiver_ports::room_moves::{MovedMessage, MovedRoom};
use sea_orm::QueryResult;
use tokio::sync::{Mutex, RwLock};

use crate::accounts::kept_private_rooms;
use crate::receiver::Receiver;
use crate::receiver::rows::is_registered;
use crate::room_record::forget::forget;
use crate::room_record::{As, RoomHolding, Rows};
use crate::{Fault, all, now_ms, one, run};

// What a move kept goes with the room it made, its messages and its rows as they stood with it.
crate::room_holding!(RoomHolding::Goes {
  rows: Rows {
    table: "room_moves",
    condition: "to_room = $1",
    room: As::Number,
    reads: &[],
  },
  column: None,
  files: None,
  why: "the rooms that became this one, as they stood before",
});

/// Where the receiver's moves stand: the rooms moved, as the old number leads by them, and the one move carried out at
/// a time.
#[derive(Default)]
pub struct Moves {
  moved: RwLock<Option<HashMap<i64, i64>>>,
  lock: Mutex<()>,
}

/// One move as the receiver keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Move {
  pub told: RoomMove,
  pub asked_at: i64,
  pub moved_at: Option<i64>,
  pub undone_at: Option<i64>,
  /// The units told of it as it stands, its undoing where it is undone.
  pub followed: Vec<String>,
  pub stopped: Option<String>,
  /// Whether the old room held nothing but its title and picture, so nothing of the new one was written.
  pub bare: bool,
}

impl Move {
  fn of(row: &QueryResult) -> Result<Self, Fault> {
    let unread = |why: serde_json::Error| Fault::new(format!("a kept move does not read: {why}"));
    let numbers: Vec<NumberSpan> =
      serde_json::from_str(&row.try_get::<String>("", "numbers")?).map_err(unread)?;

    Ok(Self {
      told: RoomMove {
        via: row.try_get("", "via")?,
        from_room_id: row.try_get("", "from_room")?,
        to_room_id: row.try_get("", "to_room")?,
        numbers,
      },
      asked_at: row.try_get("", "asked_at")?,
      moved_at: row.try_get("", "moved_at")?,
      undone_at: row.try_get("", "undone_at")?,
      followed: serde_json::from_str(&row.try_get::<String>("", "followed")?).map_err(unread)?,
      stopped: row.try_get("", "stopped")?,
      bare: row.try_get("", "bare")?,
    })
  }

  /// The units still owed the telling, of those given; none until the receiver's own rows moved.
  pub fn owed(&self, units: &[String]) -> Vec<String> {
    let told: HashSet<&String> = self.followed.iter().collect();

    if self.moved_at.is_none() {
      return vec![];
    }

    units.iter().filter(|unit| !told.contains(unit)).cloned().collect()
  }
}

/// Every move kept, in the order they were told.
pub async fn every(receiver: &Receiver) -> Result<Vec<Move>, Fault> {
  all(receiver.db(), r#"SELECT * FROM "room_moves" ORDER BY "asked_at", "from_room""#, vec![])
    .await?
    .iter()
    .map(Move::of)
    .collect()
}

async fn of_room(receiver: &Receiver, from: i64) -> Result<Option<Move>, Fault> {
  one(receiver.db(), r#"SELECT * FROM "room_moves" WHERE "from_room" = $1"#, vec![from.into()])
    .await?
    .as_ref()
    .map(Move::of)
    .transpose()
}

/// A move told, kept and taken up beside the telling. Nothing is kept where the receiver holds nothing under the old
/// number, or where the room was
/// moved or put back before.
pub async fn told(receiver: &Receiver, told: &RoomMove) -> Result<(), Fault> {
  let from = told.from_room_id;

  if !is_registered(receiver.db(), from).await? {
    return Ok(());
  }

  let numbers = serde_json::to_string(&told.numbers).unwrap_or_else(|_| "[]".to_owned());
  let kept = run(
    receiver.db(),
    r#"INSERT INTO "room_moves" ("from_room", "to_room", "via", "numbers", "asked_at") VALUES ($1, $2, $3, $4, $5)
       ON CONFLICT ("from_room") DO UPDATE SET "to_room" = excluded."to_room", "via" = excluded."via",
         "numbers" = excluded."numbers" WHERE "room_moves"."moved_at" IS NULL"#,
    vec![
      from.into(),
      told.to_room_id.into(),
      told.via.clone().into(),
      numbers.into(),
      now_ms().into(),
    ],
  )
  .await?;

  if kept > 0 {
    let receiver = receiver.clone();

    tokio::spawn(async move { pass(&receiver).await });
  }

  Ok(())
}

/// Every move still owed something taken up once, one at a time.
pub async fn pass(receiver: &Receiver) {
  let _lock = receiver.moves().lock.lock().await;
  let moves = match every(receiver).await {
    Ok(moves) => moves,
    Err(why) => return eprintln!("bmo-receiver: the moved rooms were not read: {}", why.detail),
  };

  for one in moves {
    let (from, to) = (one.told.from_room_id, one.told.to_room_id);

    if let Err(why) = carry(receiver, &one).await {
      eprintln!("bmo-receiver: the room {from} was not moved to {to}: {}", why.detail);
    }
  }
}

/// The clock every owed move is taken up again by, from the start on.
pub fn keep(receiver: Receiver) {
  tokio::spawn(async move {
    loop {
      pass(&receiver).await;
      tokio::time::sleep(Duration::from_secs(ROOM_MOVES.again_seconds.max(1))).await;
    }
  });
}

async fn carry(receiver: &Receiver, one: &Move) -> Result<(), Fault> {
  let from = one.told.from_room_id;

  if one.moved_at.is_none() && one.undone_at.is_none() && !own(receiver, one).await? {
    return Ok(());
  }

  let units = &receiver.units().followers;
  let Some(now) = of_room(receiver, from).await? else { return Ok(()) };
  let owed = now.owed(&units.units());

  if owed.is_empty() {
    return Ok(());
  }

  let told = as_told(receiver, &now).await?;
  let mut followed = now.followed.clone();

  for unit in owed {
    match units.tell(&unit, &told).await {
      Ok(rows) => {
        println!(
          "bmo-receiver: {unit} took the room {} as {}: {:?}",
          told.from_room_id, told.to_room_id, rows.moved
        );
        followed.push(unit);
      }
      Err(why) => eprintln!(
        "bmo-receiver: {unit} is owed the room {} as {}: {why}",
        told.from_room_id, told.to_room_id
      ),
    }
  }

  let written = serde_json::to_string(&followed).unwrap_or_else(|_| "[]".to_owned());

  run(
    receiver.db(),
    r#"UPDATE "room_moves" SET "followed" = $2 WHERE "from_room" = $1"#,
    vec![from.into(), written.into()],
  )
  .await
  .map(drop)
}

// The move as a unit is told it, the undoing as the move the other way.
async fn as_told(receiver: &Receiver, one: &Move) -> Result<MovedRoom, Fault> {
  let (from, to) = (one.told.from_room_id, one.told.to_room_id);
  let messages: Vec<MovedMessage> = all(
    receiver.db(),
    r#"SELECT "from_message", "to_message" FROM "room_move_messages"
       WHERE "from_room" = $1 AND "from_message" <> "to_message" ORDER BY "from_message""#,
    vec![from.into()],
  )
  .await?
  .iter()
  .map(|row| {
    Ok::<_, Fault>(MovedMessage {
      from: row.try_get("", "from_message")?,
      to: row.try_get("", "to_message")?,
    })
  })
  .collect::<Result<_, _>>()?;

  if one.undone_at.is_none() {
    return Ok(MovedRoom {
      from_room_id: from,
      to_room_id: to,
      messages,
    });
  }

  // Two messages that became one go back as the first of them, since a number is told once.
  let mut told = HashSet::new();
  let back = messages
    .into_iter()
    .filter(|message| told.insert(message.to))
    .map(|message| MovedMessage {
      from: message.to,
      to: message.from,
    });

  Ok(MovedRoom {
    from_room_id: to,
    to_room_id: from,
    messages: back.collect(),
  })
}

// The receiver's own rows and files moved, and whether they were: a room a round stands in, or one another unit's
// store holds rows of, waits. A bare room is let go with nothing of the new one touched, so it waits on no round there.
async fn own(receiver: &Receiver, one: &Move) -> Result<bool, Fault> {
  let (from, to) = (one.told.from_room_id, one.told.to_room_id);

  let bare = rows::bare(receiver.db(), from).await?;

  if at_work(receiver, from) || (!bare && at_work(receiver, to)) {
    return Ok(false);
  }

  if let Some(why) = stopping(receiver, from, to, bare).await? {
    if one.stopped.as_ref() != Some(&why) {
      eprintln!("bmo-receiver: the room {from} is not moved to {to}: {why}");
    }

    run(
      receiver.db(),
      r#"UPDATE "room_moves" SET "stopped" = $2 WHERE "from_room" = $1"#,
      vec![from.into(), why.into()],
    )
    .await?;

    return Ok(false);
  }

  if bare {
    rows::let_go(receiver.db(), from).await?;
    settled(receiver, from, to).await;
    receiver.news().room_moved(from, to);
    println!("bmo-receiver: the room {from} is {to}: it held nothing but its title");

    return Ok(true);
  }

  let root = receiver.data_root().clone();
  let linked = on_disk(move || files::link(&root, from, to)).await?;
  let merged = rows::merge(receiver.db(), &one.told, &linked).await?;
  let root = receiver.data_root().clone();

  // The rows name the new places by now, so what is left in the old ones is the undoing's alone.
  if let Err(why) = on_disk(move || files::put_away(&root, from)).await {
    eprintln!("bmo-receiver: the room {from}'s folders were not put away: {}", why.detail);
  }

  settled(receiver, from, to).await;
  receiver.news().room_moved(from, to);
  println!(
    "bmo-receiver: the room {from} is {to}: {} messages and {} there, {} of them one, {} now",
    merged.old, merged.new, merged.twice, merged.now
  );

  Ok(true)
}

// Nothing of either room stands in the process as it did before its rows moved.
async fn settled(receiver: &Receiver, from: i64, to: i64) {
  forget(receiver, from).await;
  forget(receiver, to).await;
  *receiver.moves().moved.write().await = None;

  // The move brings one room's people and words into the other.
  for room in [from, to] {
    crate::chat::loops::withdraw(receiver, room).judge_again(receiver);
  }
}

// Whether a round stands in the room.
pub fn at_work(receiver: &Receiver, room: i64) -> bool {
  receiver.runner().is_some_and(|runner| !runner.at_rest(room))
}

// Why the room is not to move: it holds words or settings and the new one is somebody's private room, which takes in no
// other room's, or another unit's store names it or could not be read.
async fn stopping(receiver: &Receiver, from: i64, to: i64, bare: bool) -> Result<Option<String>, Fault> {
  if !bare && kept_private_rooms(receiver.db()).await?.contains_key(&to) {
    return Ok(Some(
      "it holds more than its title, and a private room takes in no other room's".to_owned(),
    ));
  }

  let held = match receiver.units().elsewhere.held(from).await {
    Ok(held) => held,
    Err(why) => return Ok(Some(why)),
  };
  let named: Vec<String> = held
    .iter()
    .filter(|store| store.rows > 0)
    .map(|store| format!("{} holds {} row(s) of it", store.unit, store.rows))
    .collect();

  Ok((!named.is_empty()).then(|| format!("{}, which no move carries", named.join(", "))))
}

async fn on_disk<T, F>(work: F) -> Result<T, Fault>
where
  T: Send + 'static,
  F: FnOnce() -> std::io::Result<T> + Send + 'static,
{
  tokio::task::spawn_blocking(work)
    .await
    .map_err(|why| Fault::new(why.to_string()))?
    .map_err(|why| Fault::new(format!("the room's files: {why}")))
}

/// Why a move was not undone.
#[derive(Debug)]
pub enum NotUndone {
  /// No move of the room stands, or it is undone already.
  Absent,
  /// A round stands in one of the rooms.
  AtWork,
  Store(Fault),
}

impl From<Fault> for NotUndone {
  fn from(why: Fault) -> Self {
    Self::Store(why)
  }
}

/// A move undone: both rooms as they stood before it, with what was said in the new one since left there, and each
/// unit told of the move owed the way back.
pub async fn undo(receiver: &Receiver, from: i64) -> Result<Move, NotUndone> {
  let held = receiver.moves().lock.lock().await;
  let Some(one) = of_room(receiver, from).await? else { return Err(NotUndone::Absent) };
  let to = one.told.to_room_id;

  if one.moved_at.is_none() || one.undone_at.is_some() {
    return Err(NotUndone::Absent);
  }

  if at_work(receiver, from) || (!one.bare && at_work(receiver, to)) {
    return Err(NotUndone::AtWork);
  }

  let root = receiver.data_root().clone();

  on_disk(move || files::put_back(&root, from)).await?;

  // A unit the move never reached holds its rows as they were, and is owed nothing back.
  let untold = serde_json::to_string(&one.owed(&receiver.units().followers.units()))
    .unwrap_or_else(|_| "[]".to_owned());

  if one.bare {
    rows::put_back(receiver.db(), from, &untold).await?;
  } else {
    rows::restore(receiver.db(), from, to, &untold).await?;
  }

  settled(receiver, from, to).await;
  println!("bmo-receiver: the room {from} stands again beside {to}");
  drop(held);
  pass(receiver).await;

  of_room(receiver, from).await?.ok_or(NotUndone::Absent)
}

/// The room a number leads to, where a chat stood under it once and none does now: through every move since, and none
/// where the number is a room's own or never was one.
pub async fn led(receiver: &Receiver, room: i64) -> Result<Option<i64>, Fault> {
  Ok(steps(receiver, room).await?.last().copied())
}

/// Where a message of the old room stands now, with the room: the message itself where its number is the same.
pub async fn led_to(receiver: &Receiver, room: i64, message: i64) -> Result<Option<(i64, i64)>, Fault> {
  let (mut at, mut number) = (room, message);
  let steps = steps(receiver, room).await?;

  for to in &steps {
    let carried = one(
      receiver.db(),
      r#"SELECT "to_message" FROM "room_move_messages" WHERE "from_room" = $1 AND "from_message" = $2"#,
      vec![at.into(), number.into()],
    )
    .await?;

    if let Some(row) = carried {
      number = row.try_get("", "to_message")?;
    }

    at = *to;
  }

  Ok((!steps.is_empty()).then_some((at, number)))
}

/// Every number the room was under before the one given, itself first: what is named by a room as it was then, a
/// round's name among them, names one of these.
pub async fn under(receiver: &Receiver, room: i64) -> Result<Vec<i64>, Fault> {
  let moved = moved(receiver).await?;
  let mut under = vec![room];
  let mut at = 0;

  while let Some(to) = under.get(at).copied() {
    let before: Vec<i64> = moved
      .iter()
      .filter(|(from, into)| **into == to && !under.contains(from))
      .map(|(from, _)| *from)
      .collect();

    under.extend(before);
    at += 1;
  }

  Ok(under)
}

// The rooms a number leads through, the last of them where it stands now.
async fn steps(receiver: &Receiver, room: i64) -> Result<Vec<i64>, Fault> {
  let moved = moved(receiver).await?;
  let mut passed = vec![];
  let mut at = room;

  while let Some(to) = moved.get(&at)
    && *to != room
    && !passed.contains(to)
    && !is_registered(receiver.db(), at).await?
  {
    passed.push(*to);
    at = *to;
  }

  Ok(passed)
}

// Every room moved and not put back, kept in the process: every request naming a room asks it.
async fn moved(receiver: &Receiver) -> Result<HashMap<i64, i64>, Fault> {
  let moves: &Arc<Moves> = receiver.moves();

  if let Some(moved) = moves.moved.read().await.as_ref() {
    return Ok(moved.clone());
  }

  let mut held = moves.moved.write().await;
  let read: HashMap<i64, i64> = every(receiver)
    .await?
    .into_iter()
    .filter(|one| one.moved_at.is_some() && one.undone_at.is_none())
    .map(|one| (one.told.from_room_id, one.told.to_room_id))
    .collect();

  *held = Some(read.clone());

  Ok(read)
}
