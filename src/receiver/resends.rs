//! A console account's message sent again where it did not go (docs/receiver.md, 「Sending again」): before its
//! first try one row for each chat service it is to go to, holding what is to go with a copy of its files, and after
//! each try what became of it. What certainly did not go waits and is tried again; what may have gone, or waited out
//! its tries, is held for its writer to send. A row goes where the message went.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bmo_chat_client::{ChatSend, FileBody, FileItem};
use futures_util::future::join_all;
use receiver_policy::resends::RESENDS;
use sea_orm::{DatabaseConnection, DbErr, QueryResult};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use super::files::{Source, placed};
use super::{News, Receiver};
use crate::data_root::DataRoot;
use crate::roads::providers::{self, Carried, Delivery, Outcome, SaidBy};
use crate::roads::{Road, Roads, archived};
use crate::{Fault, all, now_ms, one, run};

/// The reason on the row of a message whose first try has not answered yet, which no reader of the message is told.
pub const PENDING: &str = "pending";

// The code of a row that was not tried or whose try was cut short, as a chat service that did not answer has it.
const UNREACHED: &str = "unreached";

/// The sends under way, counted so a stopping service waits for them.
#[derive(Clone, Default)]
pub struct InFlight(Arc<watch::Sender<usize>>);

/// One send under way, until it is dropped.
pub struct Going(InFlight);

impl InFlight {
  pub fn going(&self) -> Going {
    self.0.send_modify(|count| *count += 1);

    Going(self.clone())
  }

  /// Ends once no send is under way.
  pub async fn done(&self) {
    let mut count = self.0.subscribe();

    // The sender is held by `self`, so the wait ends on the count alone.
    let _ = count.wait_for(|count| *count == 0).await;
  }
}

impl Drop for Going {
  fn drop(&mut self) {
    self.0.0.send_modify(|count| *count -= 1);
  }
}

/// What was to go, as it is kept: the send itself where it is words alone, else the names the files go under and
/// the names their copies have in the folder kept for them.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Kept {
  Send {
    send: ChatSend,
  },
  Files {
    files: Vec<KeptFile>,
    caption: String,
  },
  Voice {
    file: String,
    caption: String,
  },
}

#[derive(Debug, Serialize, Deserialize)]
pub struct KeptFile {
  name: String,
  mime: String,
  file: String,
}

impl Kept {
  // The words or caption the message was edited to since it was kept; a mention's place in the old words is let go.
  fn reworded(&mut self, words: String) {
    match self {
      Self::Send {
        send: ChatSend::Text { text, mentions, .. },
      } => {
        *text = words;
        mentions.clear();
      }
      Self::Send { .. } => {}
      Self::Files { caption, .. } | Self::Voice { caption, .. } => *caption = words,
    }
  }

  /// What goes, its files read from the folder they were kept in.
  pub fn carried(self, folder: &Path) -> Carried {
    let body = |file: String| FileBody::stored(folder.join(file));

    match self {
      Self::Send { send } => Carried::Send(send),
      Self::Files { files, caption } => Carried::Files {
        files: files
          .into_iter()
          .map(|one| FileItem {
            name: one.name,
            mime: one.mime,
            bytes: body(one.file),
          })
          .collect(),
        caption,
      },
      Self::Voice { file, caption } => Carried::Voice {
        audio: body(file),
        caption,
      },
    }
  }
}

// What one row holds beside the message and the messenger it is of.
#[derive(Clone)]
struct Held {
  state: &'static str,
  unsure: bool,
  tries: i64,
  next_at: Option<i64>,
  reason: &'static str,
  code: Option<String>,
  detail: Option<String>,
  files: String,
  carried: Option<String>,
  kept_in: Option<String>,
}

// One try of a row: which messenger's, what it keeps, the number of the try, and whether its row was written.
struct Try {
  key: String,
  account: i64,
  number: i64,
  written: bool,
  carried: Option<String>,
  kept_in: Option<String>,
}

// What a try left of its row.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Left {
  Gone,
  Waiting,
  Held,
}

// A row claimed to be tried again.
struct Claimed {
  chat_id: i64,
  message_id: i64,
  key: String,
  account: i64,
  tries: i64,
  carried: Option<String>,
  kept_in: Option<String>,
}

impl Claimed {
  fn of(row: &QueryResult) -> Result<Self, DbErr> {
    Ok(Self {
      chat_id: row.try_get("", "chat_id")?,
      message_id: row.try_get("", "message_id")?,
      key: row.try_get("", "provider")?,
      account: row.try_get("", "account")?,
      tries: row.try_get("", "tries")?,
      carried: row.try_get("", "carried")?,
      kept_in: row.try_get("", "kept_in")?,
    })
  }
}

const CLAIMED: &str =
  r#"RETURNING "chat_id", "message_id", "provider", "account", "tries", "carried", "kept_in""#;

/// The first try of a console account's message on each chat service of its room, kept before it is made and settled
/// after it. The delivery answered is the one for the providers still to be handed the message, those of these
/// services standing on it.
pub async fn first(
  db: &DatabaseConnection,
  roads: &Roads,
  news: &dyn News,
  data_root: &DataRoot,
  delivery: Delivery,
) -> Delivery {
  let SaidBy::Account { account, .. } = delivery.said_by else {
    return delivery;
  };
  let at = (delivery.chat_id, delivery.message_id);
  let listed = match providers::listed(db, roads, at.0).await {
    Ok(listed) => listed,
    Err(why) => {
      eprintln!("chat {}: message {} is not kept to be sent again: {}", at.0, at.1, why.detail);

      return delivery;
    }
  };
  let root = data_root.resends();
  let mut tries = vec![];
  let mut visible = false;
  let mut rest = delivery.clone();

  for key in listed.providers {
    if key == Road::Record.key() || key == Road::Federation.key() || roads.chats().road(&key).is_none() {
      continue;
    }

    rest.standing.push(key.clone());

    let (carried, kept_in) = match keep(&root, &delivery.carried).await {
      Ok((carried, kept_in)) => (Some(carried), kept_in),
      Err(why) => {
        eprintln!("chat {}: message {} is not kept to be sent to {key} again: {why}", at.0, at.1);

        (None, None)
      }
    };
    // A message stands behind one still waiting for the same messenger, so the room reads them in order.
    let behind = carried.is_some()
      && waiting_before(db, at, &key, account).await.unwrap_or_else(|why| {
        eprintln!("chat {}: what waits for {key} was not read: {}", at.0, why.detail);

        false
      });
    let held = Held {
      state: if behind { "waiting" } else { "sending" },
      unsure: false,
      tries: 0,
      next_at: behind.then(now_ms),
      reason: if behind { "refused" } else { PENDING },
      code: behind.then(|| UNREACHED.to_owned()),
      detail: behind.then(|| "an earlier message to this service is still waiting".to_owned()),
      files: "[]".to_owned(),
      carried: carried.clone(),
      kept_in: kept_in.clone(),
    };
    let written = match write(db, at, &key, account, &held).await {
      Ok(()) => true,
      Err(why) => {
        eprintln!("chat {}: message {} was not kept before it went to {key}: {}", at.0, at.1, why.detail);

        false
      }
    };

    if written && behind {
      visible = true;

      continue;
    }

    tries.push(Try {
      key,
      account,
      number: 1,
      written,
      carried,
      kept_in,
    });
  }

  for one in tries {
    // The kept copy is what goes, so a later try sends what the first one did.
    let mut sent = delivery.clone();

    if let (Some(carried), Some(kept_in)) = (&one.carried, &one.kept_in) {
      match serde_json::from_str::<Kept>(carried) {
        Ok(kept) => sent.carried = kept.carried(&root.join(kept_in)),
        Err(why) => eprintln!("chat {}: what was kept of message {} does not read: {why}", at.0, at.1),
      }
    }

    visible |= attempt(db, roads, &root, &sent, one, now_ms()).await != Left::Gone;
  }

  if visible {
    news.publish(&crate::events::message_changed(at.0, at.1));
  }

  rest
}

/// Every message that waits and is due tried again: those of one account for one messenger of one room in the order
/// they were said, the next only once the one before it is not waiting, and the groups beside each other.
pub async fn pass(receiver: &Receiver, now: i64) -> Result<(), Fault> {
  let rows = all(
    receiver.db(),
    r#"SELECT "u"."chat_id", "u"."message_id", "u"."provider", "u"."account", "u"."next_at"
       FROM "message_undelivered" "u"
       LEFT JOIN "messages" "m" ON "m"."chat_id" = "u"."chat_id" AND "m"."message_id" = "u"."message_id"
       WHERE "u"."state" = 'waiting' AND NOT EXISTS (SELECT 1 FROM "message_undelivered" "s"
         WHERE "s"."chat_id" = "u"."chat_id" AND "s"."provider" = "u"."provider" AND "s"."account" = "u"."account"
           AND "s"."state" = 'sending' AND "s"."tries" > 0)
       ORDER BY "u"."chat_id", "u"."provider", "u"."account", "m"."sent_at", "m"."rowid""#,
    vec![],
  )
  .await?;
  let mut waiting = vec![];

  for row in &rows {
    let group = (
      row.try_get::<i64>("", "chat_id")?,
      row.try_get::<String>("", "provider")?,
      row.try_get::<i64>("", "account")?,
    );
    let message_id = row.try_get::<i64>("", "message_id")?;

    waiting.push((group, message_id, row.try_get::<Option<i64>>("", "next_at")?));
  }

  join_all(waiting.chunk_by(|one, other| one.0 == other.0).map(|group| async move {
    for ((chat_id, key, _), message_id, next_at) in group {
      if receiver.stopping() || next_at.is_some_and(|due| due > now) {
        return;
      }

      let _going = receiver.sends().going();

      match claim_waiting(receiver.db(), (*chat_id, *message_id), key).await {
        Ok(Some(row)) => {
          if retry(receiver, row, now).await == Left::Waiting {
            return;
          }
        }
        Ok(None) => return,
        Err(why) => {
          eprintln!("chat {chat_id}: what waits for {key} was not taken up: {}", why.detail);

          return;
        }
      }
    }
  }))
  .await;

  Ok(())
}

/// What waits tried again for as long as the service runs.
pub fn keep_trying(receiver: Receiver) {
  tokio::spawn(async move {
    let mut ticks = tokio::time::interval(Duration::from_secs(RESENDS.every_seconds.max(1)));

    while !receiver.stopping() {
      tokio::select! {
        _ = ticks.tick() => {}
        _ = receiver.stopped() => return,
      }

      if let Err(why) = pass(&receiver, now_ms()).await {
        eprintln!("bmo-receiver: what waits to be sent again was not read: {}", why.detail);
      }
    }
  });
}

/// A message's held sends taken up again as its writer asks: each claimed once, and tried behind the answer.
pub async fn again(receiver: &Receiver, chat_id: i64, message_id: i64) -> Result<(), Fault> {
  let going = receiver.sends().going();
  let rows = all(
    receiver.db(),
    &format!(
      r#"UPDATE "message_undelivered" SET "state" = 'sending', "unsure" = FALSE, "tries" = 1
         WHERE "chat_id" = $1 AND "message_id" = $2 AND "state" = 'held' AND "carried" IS NOT NULL {CLAIMED}"#
    ),
    vec![chat_id.into(), message_id.into()],
  )
  .await?
  .iter()
  .map(Claimed::of)
  .collect::<Result<Vec<_>, _>>()?;

  if rows.is_empty() {
    return Ok(());
  }

  receiver.news().publish(&crate::events::message_changed(chat_id, message_id));

  let receiver = receiver.clone();

  tokio::spawn(async move {
    let _going = going;

    for row in rows {
      retry(&receiver, row, now_ms()).await;
    }
  });

  Ok(())
}

async fn claim_waiting(
  db: &DatabaseConnection,
  (chat_id, message_id): (i64, i64),
  key: &str,
) -> Result<Option<Claimed>, Fault> {
  Ok(
    one(
      db,
      &format!(
        r#"UPDATE "message_undelivered" SET "state" = 'sending', "tries" = "tries" + 1
           WHERE "chat_id" = $1 AND "message_id" = $2 AND "provider" = $3 AND "state" = 'waiting' {CLAIMED}"#
      ),
      vec![chat_id.into(), message_id.into(), key.into()],
    )
    .await?
    .map(|row| Claimed::of(&row))
    .transpose()?,
  )
}

// A claimed row tried: read against the room as it stands now, its message's words as they were edited since.
async fn retry(receiver: &Receiver, row: Claimed, now: i64) -> Left {
  let at = (row.chat_id, row.message_id);
  let left = match tried(receiver, &row, now).await {
    Ok(left) => left,
    Err(why) => {
      eprintln!("chat {}: message {} was not tried on {} again: {}", at.0, at.1, row.key, why.detail);
      put_back(receiver.db(), &row, now).await
    }
  };

  // A row that goes on waiting reads as it did.
  if left != Left::Waiting {
    receiver.news().publish(&crate::events::message_changed(at.0, at.1));
  }

  left
}

async fn tried(receiver: &Receiver, row: &Claimed, now: i64) -> Result<Left, Fault> {
  let db = receiver.db();
  let root = receiver.data_root().resends();
  let at = (row.chat_id, row.message_id);
  let message = one(
    db,
    r#"SELECT "text", "edited_at", "deleted_at", "reply_to_message_id", "quoted_passage", "sender_name"
       FROM "messages" WHERE "chat_id" = $1 AND "message_id" = $2"#,
    vec![at.0.into(), at.1.into()],
  )
  .await?;
  let Some(message) = message else { return dropped(db, &root, row).await };

  if message.try_get::<Option<i64>>("", "deleted_at")?.is_some() {
    return dropped(db, &root, row).await;
  }

  if archived::archived(db, at.0).await?.is_some() {
    return hold(db, row).await;
  }

  // Only a list someone set says a messenger was taken off the room: one read off the room's messages leaves out a
  // service that is merely away.
  let listed = providers::listed(db, receiver.roads(), at.0).await?;

  if listed.chosen && !listed.providers.contains(&row.key) {
    return dropped(db, &root, row).await;
  }

  let kept = row.carried.as_deref().and_then(|carried| serde_json::from_str::<Kept>(carried).ok());
  let Some(mut kept) = kept else { return hold(db, row).await };

  // A new caption may stand as a send of its own and move every file's place, so files of which a part went keep
  // the one they were kept with: the edit reaches the part that went as any act does.
  let shifts = matches!(kept, Kept::Files { .. }) && a_part_went(db, at, &row.key).await?;

  if !shifts && message.try_get::<Option<i64>>("", "edited_at")?.is_some() {
    kept.reworded(message.try_get("", "text")?);
  }

  let folder = root.join(row.kept_in.as_deref().unwrap_or_default());
  let delivery = Delivery {
    chat_id: at.0,
    message_id: at.1,
    reply_to: message.try_get("", "reply_to_message_id")?,
    said_by: SaidBy::Account {
      account: row.account,
      name: message.try_get("", "sender_name")?,
    },
    standing: vec![Road::Record.key().to_owned()],
    barred: vec![],
    carried: kept.carried(&folder),
    prefix: None,
    quoted_passage: message.try_get("", "quoted_passage")?,
  };
  let one = Try {
    key: row.key.clone(),
    account: row.account,
    number: row.tries,
    written: true,
    carried: row.carried.clone(),
    kept_in: row.kept_in.clone(),
  };

  Ok(attempt(db, receiver.roads(), &root, &delivery, one, now).await)
}

// The row taken away with its copy: there is nothing left to send.
async fn dropped(db: &DatabaseConnection, root: &Path, row: &Claimed) -> Result<Left, Fault> {
  remove(db, (row.chat_id, row.message_id), &row.key).await?;
  discard(root, row.kept_in.as_deref()).await;

  Ok(Left::Gone)
}

async fn hold(db: &DatabaseConnection, row: &Claimed) -> Result<Left, Fault> {
  run(
    db,
    r#"UPDATE "message_undelivered" SET "state" = 'held', "next_at" = NULL
       WHERE "chat_id" = $1 AND "message_id" = $2 AND "provider" = $3 AND "state" = 'sending'"#,
    vec![row.chat_id.into(), row.message_id.into(), row.key.clone().into()],
  )
  .await?;

  Ok(Left::Held)
}

// A try that could not be made: the row waits for the next, or is held where its tries are out.
async fn put_back(db: &DatabaseConnection, row: &Claimed, now: i64) -> Left {
  let next_at = due_after(row.tries, now);
  let state = if next_at.is_some() { "waiting" } else { "held" };
  let put = run(
    db,
    r#"UPDATE "message_undelivered" SET "state" = $4, "next_at" = $5
       WHERE "chat_id" = $1 AND "message_id" = $2 AND "provider" = $3 AND "state" = 'sending'"#,
    vec![
      row.chat_id.into(),
      row.message_id.into(),
      row.key.clone().into(),
      state.into(),
      next_at.into(),
    ],
  )
  .await;

  if let Err(why) = put {
    eprintln!(
      "chat {}: message {} was not put back to wait: {}",
      row.chat_id, row.message_id, why.detail
    );
  }

  if next_at.is_some() { Left::Waiting } else { Left::Held }
}

// When the try after this one is due; none once the tries are out.
fn due_after(tries: i64, now: i64) -> Option<i64> {
  let place = usize::try_from(tries.max(1) - 1).ok()?;
  let seconds = i64::try_from(*RESENDS.delays_seconds.get(place)?).ok()?;

  Some(now.saturating_add(seconds.saturating_mul(1000)))
}

// One try on one messenger and what its row holds after it.
async fn attempt(
  db: &DatabaseConnection,
  roads: &Roads,
  root: &Path,
  sent: &Delivery,
  one: Try,
  now: i64,
) -> Left {
  let at = (sent.chat_id, sent.message_id);
  let took = providers::carry_to(db, roads, sent, &one.key, one.written).await;
  let unsure = took.outcome() == Outcome::Unsure;
  // A send with no answer may have been heard back while it was out. Of files, a part that was never started has no
  // row to tell of it, so those are tried once more for whatever did not go.
  let heard = unsure
    && every_part_taken(db, at, &one.key).await.unwrap_or_else(|why| {
      eprintln!("chat {}: the parts of message {} were not read: {}", at.0, at.1, why.detail);

      false
    });
  let files = matches!(sent.carried, Carried::Files { .. });
  let settled = match took.reason() {
    Some(reason) if !heard || files => {
      // What went in part is told and never sent again.
      let partly = took.outcome() == Outcome::Taken;
      let (carried, kept_in) = if partly {
        discard(root, one.kept_in.as_deref()).await;

        (None, None)
      } else {
        (one.carried.clone(), one.kept_in.clone())
      };
      let due = if heard { Some(now) } else { due_after(one.number, now) };
      let next_at = due.filter(|_| (heard || took.outcome() == Outcome::Again) && carried.is_some());
      let held = Held {
        state: if next_at.is_some() { "waiting" } else { "held" },
        unsure: unsure && !heard,
        tries: one.number,
        next_at,
        reason,
        code: took.code().map(str::to_owned),
        detail: took.detail().map(str::to_owned),
        files: unsent_files(&took),
        carried,
        kept_in,
      };
      let left = if next_at.is_some() { Left::Waiting } else { Left::Held };

      if one.written {
        // A row that went while the send was out, the message deleted or heard back, stays gone.
        match settle(db, at, &one.key, &held).await {
          Ok(true) => Ok(left),
          Ok(false) => {
            discard(root, one.kept_in.as_deref()).await;

            Ok(Left::Gone)
          }
          Err(why) => Err(why),
        }
      } else {
        write(db, at, &one.key, one.account, &held).await.map(|()| left)
      }
    }
    _ => {
      let gone = remove(db, at, &one.key).await;

      discard(root, one.kept_in.as_deref()).await;
      gone.map(|()| Left::Gone)
    }
  };

  settled.unwrap_or_else(|why| {
    eprintln!("chat {}: what {} made of message {} was not kept: {}", at.0, one.key, at.1, why.detail);

    Left::Gone
  })
}

async fn settle(
  db: &DatabaseConnection,
  (chat_id, message_id): (i64, i64),
  key: &str,
  held: &Held,
) -> Result<bool, Fault> {
  let held = held.clone();

  Ok(
    one(
      db,
      r#"UPDATE "message_undelivered" SET "state" = $4, "unsure" = $5, "tries" = $6, "next_at" = $7, "reason" = $8,
           "code" = $9, "detail" = $10, "files" = $11, "carried" = $12, "kept_in" = $13, "at" = $14
         WHERE "chat_id" = $1 AND "message_id" = $2 AND "provider" = $3 AND "state" = 'sending'
         RETURNING 1 AS "one""#,
      vec![
        chat_id.into(),
        message_id.into(),
        key.into(),
        held.state.into(),
        held.unsure.into(),
        held.tries.into(),
        held.next_at.into(),
        held.reason.into(),
        held.code.into(),
        held.detail.into(),
        held.files.into(),
        held.carried.into(),
        held.kept_in.into(),
        now_ms().into(),
      ],
    )
    .await?
    .is_some(),
  )
}

async fn remove(
  db: &DatabaseConnection,
  (chat_id, message_id): (i64, i64),
  key: &str,
) -> Result<(), Fault> {
  run(
    db,
    r#"DELETE FROM "message_undelivered" WHERE "chat_id" = $1 AND "message_id" = $2 AND "provider" = $3"#,
    vec![chat_id.into(), message_id.into(), key.into()],
  )
  .await
  .map(drop)
}

async fn a_part_went(
  db: &DatabaseConnection,
  (chat_id, message_id): (i64, i64),
  key: &str,
) -> Result<bool, Fault> {
  Ok(
    one(
      db,
      r#"SELECT 1 AS "one" FROM "room_deliveries" WHERE "chat_id" = $1 AND "message_id" = $2 AND "provider" = $3
         AND ("outcome" = 'taken' OR "provider_message_id" IS NOT NULL) LIMIT 1"#,
      vec![chat_id.into(), message_id.into(), key.into()],
    )
    .await?
    .is_some(),
  )
}

// Whether every send of the message on this messenger that was started is known to have gone.
async fn every_part_taken(
  db: &DatabaseConnection,
  (chat_id, message_id): (i64, i64),
  key: &str,
) -> Result<bool, Fault> {
  Ok(
    one(
      db,
      r#"SELECT 1 AS "one" FROM "room_deliveries" WHERE "chat_id" = $1 AND "message_id" = $2 AND "provider" = $3
         HAVING COUNT(*) > 0 AND COUNT(*) = COUNT(*) FILTER
           (WHERE "outcome" = 'taken' OR "provider_message_id" IS NOT NULL)"#,
      vec![chat_id.into(), message_id.into(), key.into()],
    )
    .await?
    .is_some(),
  )
}

/// A send heard back under its tag (docs/receiver.md, 「Sending again」): where every part of the message is now known
/// to have gone to that messenger, nothing is left to tell of it or to send.
pub async fn echoed(
  db: &DatabaseConnection,
  news: &dyn News,
  data_root: &DataRoot,
  chat_id: i64,
  key: &str,
  tag: i64,
) -> Result<(), Fault> {
  let row = one(
    db,
    r#"SELECT "u"."message_id", "u"."carried" FROM "room_deliveries" "d"
       JOIN "message_undelivered" "u" ON "u"."chat_id" = "d"."chat_id" AND "u"."message_id" = "d"."message_id"
         AND "u"."provider" = "d"."provider"
       WHERE "d"."id" = $1 AND "d"."chat_id" = $2 AND "d"."provider" = $3 AND "u"."state" <> 'sending'
         AND "u"."code" IS DISTINCT FROM 'partly'"#,
    vec![tag.into(), chat_id.into(), key.into()],
  )
  .await?;
  let Some(row) = row else { return Ok(()) };
  let at = (chat_id, row.try_get::<i64>("", "message_id")?);

  if !every_part_taken(db, at, key).await? {
    return Ok(());
  }

  let carried = row.try_get::<Option<String>>("", "carried")?;

  if matches!(
    carried.as_deref().and_then(|one| serde_json::from_str(one).ok()),
    Some(Kept::Files { .. })
  ) {
    run(
      db,
      r#"UPDATE "message_undelivered" SET "state" = 'waiting', "unsure" = FALSE, "next_at" = $4
         WHERE "chat_id" = $1 AND "message_id" = $2 AND "provider" = $3 AND "state" <> 'sending'"#,
      vec![at.0.into(), at.1.into(), key.into(), now_ms().into()],
    )
    .await?;
  } else {
    // A row its writer took up again meanwhile is that try's to settle.
    let gone = one(
      db,
      r#"DELETE FROM "message_undelivered" WHERE "chat_id" = $1 AND "message_id" = $2 AND "provider" = $3
         AND "state" <> 'sending' RETURNING "kept_in""#,
      vec![at.0.into(), at.1.into(), key.into()],
    )
    .await?;
    let Some(gone) = gone else { return Ok(()) };

    discard(&data_root.resends(), gone.try_get::<Option<String>>("", "kept_in")?.as_deref()).await;
  }

  news.publish(&crate::events::message_changed(at.0, at.1));

  Ok(())
}

/// Nothing more of a deleted message is sent: its rows and their copies go.
pub async fn forget(
  db: &DatabaseConnection,
  root: &Path,
  (chat_id, message_id): (i64, i64),
) -> Result<(), Fault> {
  let rows = all(
    db,
    r#"DELETE FROM "message_undelivered" WHERE "chat_id" = $1 AND "message_id" = $2 RETURNING "kept_in""#,
    vec![chat_id.into(), message_id.into()],
  )
  .await?;

  for row in rows {
    discard(root, row.try_get::<Option<String>>("", "kept_in")?.as_deref()).await;
  }

  Ok(())
}

/// The messengers a message still waits for, which hold no copy of it to act on yet.
pub async fn waiting_for(
  db: &DatabaseConnection,
  (chat_id, message_id): (i64, i64),
) -> Result<HashSet<String>, Fault> {
  Ok(
    all(
      db,
      r#"SELECT "provider" FROM "message_undelivered" WHERE "chat_id" = $1 AND "message_id" = $2
         AND "state" = 'waiting'"#,
      vec![chat_id.into(), message_id.into()],
    )
    .await?
    .iter()
    .map(|row| row.try_get::<String>("", "provider"))
    .collect::<Result<_, _>>()?,
  )
}

/// What a service that stopped left under way, settled before this one answers: a row whose send may have gone is
/// held, one that certainly did not go waits, and a copy no row names is removed.
pub async fn recover(db: &DatabaseConnection, data_root: &DataRoot) -> Result<(), Fault> {
  run(
    db,
    r#"WITH "parts" AS (
         SELECT "u"."chat_id", "u"."message_id", "u"."provider",
           COALESCE(BOOL_OR("d"."id" IS NOT NULL AND "d"."provider_message_id" IS NULL
             AND COALESCE("d"."outcome", 'unsure') = 'unsure'), FALSE) AS "unsure",
           COALESCE(BOOL_OR("d"."provider_message_id" IS NULL AND "d"."outcome" = 'refused'), FALSE) AS "refused"
         FROM "message_undelivered" "u" LEFT JOIN "room_deliveries" "d" ON "d"."chat_id" = "u"."chat_id"
           AND "d"."message_id" = "u"."message_id" AND "d"."provider" = "u"."provider"
         WHERE "u"."state" = 'sending' GROUP BY "u"."chat_id", "u"."message_id", "u"."provider")
       UPDATE "message_undelivered" "u" SET
         "state" = CASE WHEN "p"."unsure" OR "p"."refused" OR "u"."carried" IS NULL THEN 'held' ELSE 'waiting' END,
         "unsure" = "p"."unsure",
         "next_at" = CASE WHEN "p"."unsure" OR "p"."refused" OR "u"."carried" IS NULL THEN NULL
           ELSE CAST($1 AS bigint) END,
         "reason" = 'refused', "code" = $2, "detail" = 'the service stopped while this was going', "at" = $1
       FROM "parts" "p" WHERE "u"."chat_id" = "p"."chat_id" AND "u"."message_id" = "p"."message_id"
         AND "u"."provider" = "p"."provider""#,
    vec![now_ms().into(), UNREACHED.into()],
  )
  .await?;

  let named: HashSet<String> =
    all(db, r#"SELECT "kept_in" FROM "message_undelivered" WHERE "kept_in" IS NOT NULL"#, vec![])
      .await?
      .iter()
      .map(|row| row.try_get::<String>("", "kept_in"))
      .collect::<Result<_, _>>()?;
  let root = data_root.resends();
  let Ok(folders) = std::fs::read_dir(&root) else { return Ok(()) };

  for folder in folders.flatten() {
    let name = folder.file_name().to_string_lossy().into_owned();

    if !named.contains(&name) {
      discard(&root, Some(&name)).await;
    }
  }

  Ok(())
}

fn unsent_files(took: &providers::Carriage) -> String {
  serde_json::to_string(took.files()).unwrap_or_else(|_| "[]".to_owned())
}

// Whether an earlier message of the account waits, or is being tried again, for this messenger in this room.
async fn waiting_before(
  db: &DatabaseConnection,
  (chat_id, message_id): (i64, i64),
  key: &str,
  account: i64,
) -> Result<bool, Fault> {
  Ok(
    one(
      db,
      r#"SELECT 1 AS "one" FROM "message_undelivered" WHERE "chat_id" = $1 AND "provider" = $2 AND "account" = $3
         AND "message_id" <> $4 AND ("state" = 'waiting' OR ("state" = 'sending' AND "tries" > 0)) LIMIT 1"#,
      vec![chat_id.into(), key.into(), account.into(), message_id.into()],
    )
    .await?
    .is_some(),
  )
}

async fn write(
  db: &DatabaseConnection,
  (chat_id, message_id): (i64, i64),
  key: &str,
  account: i64,
  held: &Held,
) -> Result<(), Fault> {
  let held = held.clone();

  run(
    db,
    r#"INSERT INTO "message_undelivered" ("chat_id", "message_id", "provider", "account", "state", "unsure", "tries",
         "next_at", "reason", "code", "detail", "files", "carried", "kept_in", "at")
       VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)
       ON CONFLICT ("chat_id", "message_id", "provider") DO UPDATE SET "account" = excluded."account",
         "state" = excluded."state", "unsure" = excluded."unsure", "tries" = excluded."tries",
         "next_at" = excluded."next_at", "reason" = excluded."reason", "code" = excluded."code",
         "detail" = excluded."detail", "files" = excluded."files", "carried" = excluded."carried",
         "kept_in" = excluded."kept_in", "at" = excluded."at""#,
    vec![
      chat_id.into(),
      message_id.into(),
      key.into(),
      account.into(),
      held.state.into(),
      held.unsure.into(),
      held.tries.into(),
      held.next_at.into(),
      held.reason.into(),
      held.code.into(),
      held.detail.into(),
      held.files.into(),
      held.carried.into(),
      held.kept_in.into(),
      now_ms().into(),
    ],
  )
  .await
  .map(drop)
}

// What is to go as it is kept, and the folder made for its files where it has any: one folder to one row, since each
// messenger's copy goes when that messenger has the message.
async fn keep(root: &Path, carried: &Carried) -> io::Result<(String, Option<String>)> {
  let (kept, files) = match carried {
    Carried::Send(send) => return Ok((json(&Kept::Send { send: send.clone() })?, None)),
    Carried::Files { files, caption } => (
      Kept::Files {
        files: files
          .iter()
          .enumerate()
          .map(|(at, one)| KeptFile {
            name: one.name.clone(),
            mime: one.mime.clone(),
            file: at.to_string(),
          })
          .collect(),
        caption: caption.clone(),
      },
      files.iter().map(|file| &file.bytes).collect::<Vec<_>>(),
    ),
    Carried::Voice { audio, caption } => (
      Kept::Voice {
        file: "0".to_owned(),
        caption: caption.clone(),
      },
      vec![audio],
    ),
  };

  tokio::fs::create_dir_all(root).await?;

  let folder: PathBuf = tempfile::Builder::new().prefix("").tempdir_in(root)?.keep();
  let kept_in = folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();

  if let Err(why) = copied(&folder, &files).await {
    discard(root, Some(&kept_in)).await;

    return Err(why);
  }

  Ok((json(&kept)?, Some(kept_in)))
}

// Each file under its place in the list, never under the name a person gave it.
async fn copied(folder: &Path, files: &[&FileBody]) -> io::Result<()> {
  for (at, body) in files.iter().enumerate() {
    let path = folder.join(at.to_string());

    match body {
      FileBody::Stored(stored) => placed(&path, Source::Linked(stored.path())).await?,
      held => placed(&path, Source::Bytes(&held.read().await?)).await?,
    }
  }

  Ok(())
}

fn json(kept: &Kept) -> io::Result<String> {
  serde_json::to_string(kept).map_err(io::Error::other)
}

async fn discard(root: &Path, kept_in: Option<&str>) {
  let Some(kept_in) = kept_in.filter(|name| !name.is_empty()) else { return };

  if let Err(why) = tokio::fs::remove_dir_all(root.join(kept_in)).await {
    eprintln!("bmo-receiver: the folder {kept_in} kept to send a message again was not removed: {why}");
  }
}
