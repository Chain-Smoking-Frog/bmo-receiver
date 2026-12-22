//! What a console account's message is kept with to be sent again (docs/receiver.md, 「A room's chat
//! providers」): before its first try one row for each chat service it is to go to, holding what is to go with a copy
//! of its files, and after the try what became of it. A row goes where the message went.

use std::io;
use std::path::{Path, PathBuf};

use bmo_chat_client::{ChatSend, FileBody, FileItem};
use sea_orm::DatabaseConnection;
use serde::{Deserialize, Serialize};

use super::News;
use super::files::{Source, placed};
use crate::data_root::DataRoot;
use crate::roads::providers::{self, Carriage, Carried, Delivery, Outcome, SaidBy};
use crate::roads::{Road, Roads};
use crate::{Fault, now_ms, one, run};

/// The reason on the row of a message whose first try has not answered yet, which no reader of the message is told.
pub const PENDING: &str = "pending";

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

// One messenger's row and what its try sends: the kept copy, where one could be made.
struct Try {
  key: String,
  carried: Option<String>,
  kept_in: Option<String>,
}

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
      code: behind.then(|| "unreached".to_owned()),
      detail: behind.then(|| "an earlier message to this service is still waiting".to_owned()),
      files: "[]".to_owned(),
      carried: carried.clone(),
      kept_in: kept_in.clone(),
    };

    if let Err(why) = write(db, at, &key, account, &held).await {
      eprintln!("chat {}: message {} was not kept before it went to {key}: {}", at.0, at.1, why.detail);
    } else if behind {
      visible = true;

      continue;
    }

    tries.push(Try {
      key,
      carried,
      kept_in,
    });
  }

  for one in tries {
    visible |= attempt(db, roads, &root, &delivery, account, one).await;
  }

  if visible {
    news.publish(&crate::events::message_changed(at.0, at.1));
  }

  rest
}

// One try on one messenger and what its row holds after it: whether a row a reader is told of stands.
async fn attempt(
  db: &DatabaseConnection,
  roads: &Roads,
  root: &Path,
  delivery: &Delivery,
  account: i64,
  one: Try,
) -> bool {
  let at = (delivery.chat_id, delivery.message_id);
  let mut sent = delivery.clone();

  // The kept copy is what goes, so a later try sends what the first one did.
  if let (Some(carried), Some(kept_in)) = (&one.carried, &one.kept_in) {
    match serde_json::from_str::<Kept>(carried) {
      Ok(kept) => sent.carried = kept.carried(&root.join(kept_in)),
      Err(why) => eprintln!("chat {}: what was kept of message {} does not read: {why}", at.0, at.1),
    }
  }

  let took = providers::carry_to(db, roads, &sent, &one.key).await;
  let settled = match took.reason() {
    None => {
      let gone = run(
        db,
        r#"DELETE FROM "message_undelivered" WHERE "chat_id" = $1 AND "message_id" = $2 AND "provider" = $3"#,
        vec![at.0.into(), at.1.into(), one.key.clone().into()],
      )
      .await;

      discard(root, one.kept_in.as_deref()).await;
      gone.map(|_| false)
    }
    Some(reason) => {
      // What went in part is told and never sent again.
      let partly = took.outcome() == Outcome::Taken;
      let (carried, kept_in) = if partly {
        discard(root, one.kept_in.as_deref()).await;

        (None, None)
      } else {
        (one.carried, one.kept_in)
      };
      let again = took.outcome() == Outcome::Again && carried.is_some();
      let held = Held {
        state: if again { "waiting" } else { "held" },
        unsure: took.outcome() == Outcome::Unsure,
        tries: 1,
        next_at: again.then(now_ms),
        reason,
        code: took.code().map(str::to_owned),
        detail: took.detail().map(str::to_owned),
        files: unsent_files(&took),
        carried,
        kept_in,
      };

      write(db, at, &one.key, account, &held).await.map(|()| true)
    }
  };

  settled.unwrap_or_else(|why| {
    eprintln!("chat {}: what {} made of message {} was not kept: {}", at.0, one.key, at.1, why.detail);

    false
  })
}

fn unsent_files(took: &Carriage) -> String {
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
