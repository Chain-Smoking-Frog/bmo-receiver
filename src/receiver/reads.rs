//! What the receiver answers of a room: its messages, its title, the people that stood as a sender in it, and an
//! agent's read marks over it — read as another unit asks (`docs/api.md`, 「Rooms」 and
//! 「Messages」). Nothing here decides what becomes of a message; that is the receiver's own judgement
//! (`rows.rs`). A room's line is walked by when each message was sent and the order the record took it in, never
//! by its number, since a room carries two numberings and a number of one says nothing about where it stands
//! among the other's.

use receiver_policy::roads::ROADS;
use sea_orm::{DatabaseConnection, DbErr, QueryResult};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::resends;
use crate::Fault;
use crate::now_ms;

use crate::{all, one, run};

// A message of the room not in an agent's book yet, read over the room's rows as `m`. A thinking message is none:
// it is no part of the room's conversation, so no agent's book takes it.
const UNREAD: &str = r#""m"."kind" IS DISTINCT FROM 'thinking' AND NOT EXISTS (SELECT 1 FROM "people_reads" "r"
     WHERE "r"."agent" = $1 AND "r"."chat_id" = "m"."chat_id" AND "r"."message_id" = "m"."message_id")"#;

// Where a message stands after the cursor message the reader holds, or after its number where the room no
// longer holds that row.
const AFTER_CURSOR: &str = r#"(("m"."sent_at", "m"."rowid") > (SELECT "c"."sent_at", "c"."rowid" FROM "messages" "c"
     WHERE "c"."chat_id" = $1 AND "c"."message_id" = $2)
   OR (NOT EXISTS (SELECT 1 FROM "messages" "c" WHERE "c"."chat_id" = $1 AND "c"."message_id" = $2)
     AND "m"."message_id" > $2))"#;

// A message, read over the room's rows as `m`, that stored a picture and is no sticker: a sticker is drawn as one
// and never walked among the room's pictures (docs/pictures.md, 「The console's picture viewer」).
const PICTURED: &str = r#""m"."image_path" IS NOT NULL AND "m"."image_path" <> ''
     AND "m"."kind" IS DISTINCT FROM 'sticker'"#;

// Where a message stands before the cursor message the reader holds.
const BEFORE_CURSOR: &str = r#"("m"."sent_at", "m"."rowid") < (SELECT "c"."sent_at", "c"."rowid" FROM "messages" "c"
     WHERE "c"."chat_id" = $1 AND "c"."message_id" = $2)"#;

/// A message as every reader of a room is handed it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
  pub chat_id: i64,
  pub message_id: i64,
  pub sender_id: Option<i64>,
  pub sender_name: String,
  pub sent_at: i64,
  pub text: String,
  pub reply_to_message_id: Option<i64>,
  /// The part of the answered message the reply quotes, where its sender chose it; none for a reply to the whole
  /// message.
  pub quoted_passage: Option<String>,
  pub agent_name: Option<String>,
  pub voice: Option<String>,
}

impl Message {
  fn of(row: &QueryResult) -> Result<Self, DbErr> {
    Ok(Message {
      chat_id: row.try_get("", "chat_id")?,
      message_id: row.try_get("", "message_id")?,
      sender_id: row.try_get("", "sender_id")?,
      sender_name: row.try_get("", "sender_name")?,
      sent_at: row.try_get("", "sent_at")?,
      text: row.try_get("", "text")?,
      reply_to_message_id: row.try_get("", "reply_to_message_id")?,
      quoted_passage: row.try_get("", "quoted_passage")?,
      agent_name: row.try_get("", "agent_name")?,
      voice: row.try_get("", "voice")?,
    })
  }
}

/// A message as the console's screen stands it: the whole row the record keeps of it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
  pub chat_id: i64,
  pub message_id: i64,
  pub sender_id: Option<i64>,
  pub sender_name: String,
  pub sent_at: i64,
  pub text: String,
  pub image_path: Option<String>,
  pub transcript: Option<String>,
  pub voice_seconds: Option<f64>,
  pub voice_state: Option<String>,
  /// The shown name of the account whose voice a live talk took the speaker's for, none where it took none.
  pub heard_speaker: Option<String>,
  /// The number of an unrecognised voice within its live talk, none where it was none.
  pub heard_unknown: Option<i64>,
  /// `gathering` while the message's file is on its way, `failed` where it cannot arrive, none otherwise.
  pub file_state: Option<String>,
  pub reply_to_message_id: Option<i64>,
  /// The part of the answered message the reply quotes, where its sender chose it; none for a reply to the whole
  /// message.
  pub quoted_passage: Option<String>,
  pub answer_seconds: Option<i64>,
  pub round: Option<String>,
  pub album: Option<i64>,
  pub via: Option<String>,
  /// The person's account whose messenger account carried the line in; none for a line a service read through
  /// its own account (`docs/receiver.md`, 「A room read through a person's account」).
  pub reader_account: Option<i64>,
  pub agent_name: Option<String>,
  pub voice: Option<String>,
  /// `sticker` for a sticker kept on the record, `thinking` for a thinking block a record holds as a message,
  /// `fixed-line` for a fixed line the receiver said itself, none for any other.
  pub kind: Option<String>,
  /// The fixed line a message of kind `fixed-line` was said from, its `code` and `fields`; none on any other.
  pub line: Option<Value>,
  /// The place the message shares; none where it shares none.
  pub place: Option<Value>,
  pub edited_at: Option<i64>,
  pub deleted_at: Option<i64>,
  pub pinned_at: Option<i64>,
  /// The room, the message and the name of who said it, on a copy the owner forwarded.
  pub forwarded: Option<(i64, i64, String)>,
  /// The room's situation note as the round that judged this message read it, and whether that round changed it; none
  /// on a message no round has judged under a note (docs/instruction.md, 「The situation note」).
  pub situation: Option<Situation>,
}

/// A room's situation note as one round read it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Situation {
  pub text: String,
  /// Whether the round that judged the message wrote the note afresh.
  pub changed: bool,
}

/// A file a message carried, as the room's store kept it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptFile {
  pub kind: String,
  pub source: String,
  pub stored_path: Option<String>,
  pub summary: Option<String>,
  pub collected_at: i64,
}

impl Page {
  fn of(row: &QueryResult) -> Result<Self, DbErr> {
    Ok(Page {
      chat_id: row.try_get("", "chat_id")?,
      message_id: row.try_get("", "message_id")?,
      sender_id: row.try_get("", "sender_id")?,
      sender_name: row.try_get("", "sender_name")?,
      sent_at: row.try_get("", "sent_at")?,
      text: row.try_get("", "text")?,
      image_path: row.try_get("", "image_path")?,
      transcript: row.try_get("", "transcript")?,
      voice_seconds: row.try_get("", "voice_seconds")?,
      voice_state: row.try_get("", "voice_state")?,
      heard_speaker: row.try_get("", "heard_speaker")?,
      heard_unknown: row.try_get("", "heard_unknown")?,
      file_state: row.try_get("", "file_state")?,
      reply_to_message_id: row.try_get("", "reply_to_message_id")?,
      quoted_passage: row.try_get("", "quoted_passage")?,
      answer_seconds: row.try_get("", "answer_seconds")?,
      round: row.try_get("", "round")?,
      album: row.try_get("", "album")?,
      via: row.try_get::<Option<String>>("", "via")?,
      reader_account: row.try_get("", "reader_account")?,
      agent_name: row.try_get("", "agent_name")?,
      voice: row.try_get("", "voice")?,
      kind: row.try_get("", "kind").unwrap_or(None),
      line: row
        .try_get::<Option<String>>("", "line")
        .unwrap_or(None)
        .and_then(|line| serde_json::from_str(&line).ok()),
      place: row
        .try_get::<Option<String>>("", "place")
        .unwrap_or(None)
        .and_then(|place| serde_json::from_str(&place).ok()),
      edited_at: row.try_get("", "edited_at").unwrap_or(None),
      deleted_at: row.try_get("", "deleted_at").unwrap_or(None),
      pinned_at: row.try_get("", "pinned_at").unwrap_or(None),
      forwarded: match (
        row.try_get::<Option<i64>>("", "forwarded_room").unwrap_or(None),
        row.try_get::<Option<i64>>("", "forwarded_message").unwrap_or(None),
      ) {
        (Some(room), Some(message)) => Some((
          room,
          message,
          row.try_get::<Option<String>>("", "forwarded_name").unwrap_or(None).unwrap_or_default(),
        )),
        _ => None,
      },
      situation: row.try_get::<Option<String>>("", "situation").unwrap_or(None).map(|text| Situation {
        text,
        changed: row.try_get::<Option<bool>>("", "situation_changed").unwrap_or(None).unwrap_or(false),
      }),
    })
  }
}

/// The room's messages not in an agent's book yet, oldest first, sent at or after `since` where it is given.
pub async fn unread(
  db: &DatabaseConnection,
  agent: &str,
  chat_id: i64,
  since: Option<i64>,
  limit: i64,
) -> Result<Vec<Message>, Fault> {
  let (sql, values) = match since {
    Some(since) => (
      format!(
        r#"SELECT "m".* FROM "messages" "m" WHERE "m"."chat_id" = $2 AND {UNREAD} AND "m"."sent_at" >= $3
           ORDER BY "m"."sent_at" ASC, "m"."rowid" ASC LIMIT $4"#,
      ),
      vec![agent.into(), chat_id.into(), since.into(), limit.into()],
    ),
    None => (
      format!(
        r#"SELECT "m".* FROM "messages" "m" WHERE "m"."chat_id" = $2 AND {UNREAD}
           ORDER BY "m"."sent_at" ASC, "m"."rowid" ASC LIMIT $3"#,
      ),
      vec![agent.into(), chat_id.into(), limit.into()],
    ),
  };

  Ok(all(db, &sql, values).await?.iter().map(Message::of).collect::<Result<_, _>>()?)
}

/// Every room holding messages past an agent's marks, each with how many it holds; a room named in `since`
/// counts only the messages sent at or after its moment.
pub async fn unread_counts(
  db: &DatabaseConnection,
  agent: &str,
  since: Vec<(i64, i64)>,
) -> Result<Vec<(i64, i64)>, Fault> {
  let rows = all(
    db,
    &format!(
      r#"SELECT "chat_id", COUNT(*) AS "count" FROM "messages" "m" WHERE {UNREAD} GROUP BY "chat_id""#
    ),
    vec![agent.into()],
  )
  .await?;
  let mut held: Vec<(i64, i64)> = rows
    .iter()
    .map(|row| Ok((row.try_get::<i64>("", "chat_id")?, row.try_get::<i64>("", "count")?)))
    .collect::<Result<Vec<(i64, i64)>, Fault>>()?;

  for (chat_id, moment) in since {
    let counted = one(
      db,
      &format!(
        r#"SELECT COUNT(*) AS "count" FROM "messages" "m" WHERE "m"."chat_id" = $2 AND {UNREAD}
             AND "m"."sent_at" >= $3"#,
      ),
      vec![agent.into(), chat_id.into(), moment.into()],
    )
    .await?;
    let count = counted.map(|row| row.try_get::<i64>("", "count")).transpose()?;

    held.retain(|(room, _)| *room != chat_id);

    if count.is_some_and(|count| count > 0) {
      held.push((chat_id, count.unwrap()));
    }
  }

  held.sort_unstable();

  Ok(held)
}

/// The room's messages already folded into an agent's book, oldest first, after the message `from` in the room's
/// line; where that message is gone, with a number above it.
pub async fn read_messages(
  db: &DatabaseConnection,
  agent: &str,
  chat_id: i64,
  from: i64,
  limit: i64,
) -> Result<Vec<Message>, Fault> {
  Ok(
    all(
      db,
      &format!(
        r#"SELECT "m".* FROM "messages" "m" WHERE "m"."chat_id" = $1 AND EXISTS (SELECT 1 FROM "people_reads" "r"
             WHERE "r"."agent" = $3 AND "r"."chat_id" = "m"."chat_id" AND "r"."message_id" = "m"."message_id")
           AND {AFTER_CURSOR}
           ORDER BY "m"."sent_at" ASC, "m"."rowid" ASC LIMIT $4"#,
      ),
      vec![chat_id.into(), from.into(), agent.into(), limit.into()],
    )
    .await?
    .iter()
    .map(Message::of)
    .collect::<Result<_, _>>()?,
  )
}

/// The chat services a message said on this side did not go to, each with why (docs/api.md, 「Messages」).
pub async fn undelivered(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
) -> Result<Vec<Value>, Fault> {
  all(
    db,
    r#"SELECT "provider", "reason", "code", "detail", "files", "state", "unsure",
         "state" = 'held' AND "carried" IS NOT NULL AS "resend"
       FROM "message_undelivered"
       WHERE "chat_id" = $1 AND "message_id" = $2 AND "reason" <> $3 ORDER BY "provider""#,
    vec![chat_id.into(), message_id.into(), resends::PENDING.into()],
  )
  .await?
  .iter()
  .map(|row| {
    // The column is written only as the list's own JSON, so anything else here is a row this service did not write;
    // the record is read as naming no file, and the row is said out loud rather than passed over.
    let files: Vec<Value> = match serde_json::from_str(&row.try_get::<String>("", "files")?) {
      Ok(files) => files,
      Err(why) => {
        eprintln!("chat {chat_id}: message {message_id} kept unreadable file records: {why}");

        Vec::new()
      }
    };

    Ok(json!({
      "provider": row.try_get::<String>("", "provider")?,
      "reason": row.try_get::<String>("", "reason")?,
      "code": row.try_get::<Option<String>>("", "code")?,
      "detail": row.try_get::<Option<String>>("", "detail")?,
      "files": files,
      "state": row.try_get::<String>("", "state")?,
      "unsure": row.try_get::<bool>("", "unsure")?,
      "resend": row.try_get::<bool>("", "resend")?,
    }))
  })
  .collect()
}

/// How many people other than its sender have read a message, every key `telling` names counted together; none
/// where it names none or none of them told a count (docs/messages.md, 「Read counts」). `telling` is the room's
/// read tellers' keys — the chat services that tell reads, or the record's own key where the room is one account's
/// private room — so a count a service told before it stopped telling reads counts for nothing.
pub async fn readers(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
  telling: &[String],
) -> Result<Option<i64>, Fault> {
  Ok(
    one(
      db,
      r#"SELECT CAST(SUM("readers") AS bigint) AS "readers" FROM "message_read_counts"
         WHERE "chat_id" = $1 AND "message_id" = $2 AND "provider" = ANY($3::text[])"#,
      vec![chat_id.into(), message_id.into(), telling.to_vec().into()],
    )
    .await?
    .map(|row| row.try_get::<Option<i64>>("", "readers"))
    .transpose()?
    .flatten(),
  )
}

/// How many of a room's messages an agent has marked, of the ones that still stand.
pub async fn read_count(db: &DatabaseConnection, agent: &str, chat_id: i64) -> Result<i64, Fault> {
  Ok(
    one(
      db,
      r#"SELECT COUNT(*) AS "count" FROM "people_reads" "r" JOIN "messages" "m"
         ON "m"."chat_id" = "r"."chat_id" AND "m"."message_id" = "r"."message_id"
         WHERE "r"."agent" = $1 AND "r"."chat_id" = $2"#,
      vec![agent.into(), chat_id.into()],
    )
    .await?
    .map(|row| row.try_get::<i64>("", "count"))
    .transpose()?
    .unwrap_or(0),
  )
}

/// The room's messages marked as read into an agent's book.
pub async fn keep_marks(
  db: &DatabaseConnection,
  agent: &str,
  chat_id: i64,
  message_ids: &[i64],
) -> Result<(), Fault> {
  let now = now_ms();

  for message_id in message_ids {
    run(
      db,
      r#"INSERT INTO "people_reads" ("agent", "chat_id", "message_id", "read_at") VALUES ($1, $2, $3, $4)
         ON CONFLICT ("agent", "chat_id", "message_id") DO UPDATE SET "read_at" = excluded."read_at""#,
      vec![agent.into(), chat_id.into(), (*message_id).into(), now.into()],
    )
    .await?;
  }

  Ok(())
}

/// Every mark of an agent's book taken off a room's messages, or off every room's; how many were let go.
pub async fn forget_marks(
  db: &DatabaseConnection,
  agent: &str,
  chat_id: Option<i64>,
) -> Result<i64, Fault> {
  let (sql, values) = match chat_id {
    None => (r#"DELETE FROM "people_reads" WHERE "agent" = $1"#, vec![agent.into()]),
    Some(chat_id) => (
      r#"DELETE FROM "people_reads" WHERE "agent" = $1 AND "chat_id" = $2"#,
      vec![agent.into(), chat_id.into()],
    ),
  };

  Ok(i64::try_from(run(db, sql, values).await?).unwrap_or(0))
}

/// Every room the receiver has a record of: one it numbered, one it titled, or one a message was kept from.
pub async fn rooms(db: &DatabaseConnection) -> Result<Vec<i64>, Fault> {
  let rows = all(
    db,
    r#"SELECT "chat_id" FROM "chat_titles" "t" UNION SELECT "chat_id" FROM "messages" "m"
         UNION SELECT "chat_id" FROM "provider_rooms" "p""#,
    vec![],
  )
  .await?;

  Ok(rows.iter().map(|row| row.try_get::<i64>("", "chat_id")).collect::<Result<_, _>>()?)
}

/// Every room the record shows, with its title, how many messages it holds and when the last was sent.
pub async fn shown(db: &DatabaseConnection) -> Result<Vec<RoomLine>, Fault> {
  let rows = all(
    db,
    r#"WITH "s" AS MATERIALIZED (
           SELECT "chat_id", COUNT(*) AS "message_count", MAX("sent_at") AS "last_message_at"
           FROM "messages" GROUP BY "chat_id")
         SELECT "c"."chat_id" AS "chat_id", "t"."title" AS "title",
           COALESCE("s"."message_count", 0) AS "message_count", "s"."last_message_at" AS "last_message_at"
         FROM (SELECT "chat_id" FROM "chat_titles" UNION SELECT "chat_id" FROM "s"
               UNION SELECT "chat_id" FROM "added_rooms") "c"
         LEFT JOIN "chat_titles" "t" ON "t"."chat_id" = "c"."chat_id"
         LEFT JOIN "s" ON "s"."chat_id" = "c"."chat_id"
         ORDER BY "s"."last_message_at" IS NULL, "s"."last_message_at" DESC"#,
    vec![],
  )
  .await?;

  rows
    .iter()
    .map(|row| {
      Ok(RoomLine {
        chat_id: row.try_get("", "chat_id")?,
        title: row.try_get::<Option<String>>("", "title")?,
        message_count: row.try_get::<i64>("", "message_count")?,
        last_message_at: row.try_get::<Option<i64>>("", "last_message_at")?,
      })
    })
    .collect::<Result<Vec<RoomLine>, Fault>>()
}

/// One room as the record shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomLine {
  pub chat_id: i64,
  pub title: Option<String>,
  pub message_count: i64,
  pub last_message_at: Option<i64>,
}

/// One room's line, read from that room's rows alone; a room the record holds nothing of reads as empty.
pub async fn line(db: &DatabaseConnection, chat_id: i64) -> Result<RoomLine, Fault> {
  let row = one(
    db,
    r#"SELECT (SELECT "title" FROM "chat_titles" WHERE "chat_id" = $1) AS "title",
           COUNT(*) AS "message_count", MAX("sent_at") AS "last_message_at"
         FROM "messages" WHERE "chat_id" = $1"#,
    vec![chat_id.into()],
  )
  .await?;
  let row = row.ok_or_else(|| DbErr::RecordNotFound("an aggregate answered no row".into()))?;

  Ok(RoomLine {
    chat_id,
    title: row.try_get::<Option<String>>("", "title")?,
    message_count: row.try_get::<i64>("", "message_count")?,
    last_message_at: row.try_get::<Option<i64>>("", "last_message_at")?,
  })
}

/// Whether the record holds a title or a message for the room.
pub async fn recorded(db: &DatabaseConnection, chat_id: i64) -> Result<bool, Fault> {
  let titled =
    one(db, r#"SELECT 1 AS "one" FROM "chat_titles" WHERE "chat_id" = $1"#, vec![chat_id.into()]).await?;

  if titled.is_some() {
    return Ok(true);
  }

  spoken(db, chat_id).await
}

/// Whether the record holds a message of the room.
pub async fn spoken(db: &DatabaseConnection, chat_id: i64) -> Result<bool, Fault> {
  let said = one(
    db,
    r#"SELECT 1 AS "one" FROM "messages" WHERE "chat_id" = $1 LIMIT 1"#,
    vec![chat_id.into()],
  )
  .await?;

  Ok(said.is_some())
}

/// A room's title, where it has one.
pub async fn title(db: &DatabaseConnection, chat_id: i64) -> Result<Option<String>, Fault> {
  Ok(
    one(db, r#"SELECT "title" FROM "chat_titles" WHERE "chat_id" = $1"#, vec![chat_id.into()])
      .await?
      .map(|row| row.try_get::<String>("", "title"))
      .transpose()?,
  )
}

/// The room's oldest message, by its number and its moment in the record's own epoch milliseconds.
pub async fn oldest(db: &DatabaseConnection, chat_id: i64) -> Result<Option<(i64, i64)>, Fault> {
  match one(
    db,
    r#"SELECT "message_id", "sent_at" FROM "messages" WHERE "chat_id" = $1
       ORDER BY "sent_at" ASC, "rowid" ASC LIMIT 1"#,
    vec![chat_id.into()],
  )
  .await?
  {
    Some(row) => Ok(Some((row.try_get::<i64>("", "message_id")?, row.try_get::<i64>("", "sent_at")?))),
    None => Ok(None),
  }
}

/// The room's latest messages, oldest first, at most `count` of them.
pub async fn latest(db: &DatabaseConnection, chat_id: i64, count: i64) -> Result<Vec<Page>, Fault> {
  Ok(
    all(
      db,
      r#"SELECT * FROM (SELECT * FROM "messages" "m" WHERE "m"."chat_id" = $1
         ORDER BY "m"."sent_at" DESC, "m"."rowid" DESC LIMIT $2) "l"
         ORDER BY "l"."sent_at", "l"."rowid""#,
      vec![chat_id.into(), count.into()],
    )
    .await?
    .iter()
    .map(Page::of)
    .collect::<Result<_, _>>()?,
  )
}

/// The messages of a room before the cursor message the reader holds, newest first, at most `count` of them.
/// The room's messages whose words carry a text, case set aside and the text read as given, before a message where
/// a cursor names one, at most `count` of the newest of them, oldest first.
pub async fn matching(
  db: &DatabaseConnection,
  chat_id: i64,
  text: &str,
  cursor: Option<i64>,
  count: i64,
) -> Result<Vec<Page>, Fault> {
  let cursor_clause = if cursor.is_some() { format!("AND {BEFORE_CURSOR}") } else { String::new() };
  let sql = format!(
    r#"SELECT * FROM (SELECT * FROM "messages" "m" WHERE "m"."chat_id" = $1 {cursor_clause}
         AND strpos(lower("m"."text"), lower($3)) > 0
         ORDER BY "m"."sent_at" DESC, "m"."rowid" DESC LIMIT $4) "l"
       ORDER BY "l"."sent_at", "l"."rowid""#
  );

  Ok(
    all(
      db,
      &sql,
      vec![chat_id.into(), cursor.unwrap_or_default().into(), text.into(), count.into()],
    )
    .await?
    .iter()
    .map(Page::of)
    .collect::<Result<_, _>>()?,
  )
}

/// Every message of the room that carries `text` in its words, its sender's name or the name that person goes by,
/// its agent's name, what was heard in it or a kept file's name, case set aside and the text read as given: each by
/// its number and its words, oldest first. A message whose words a deletion cleared is none of them.
pub async fn hits(db: &DatabaseConnection, chat_id: i64, text: &str) -> Result<Vec<(i64, String)>, Fault> {
  all(
    db,
    r#"SELECT "m"."message_id", "m"."text" FROM "messages" "m" WHERE "m"."chat_id" = $1
       AND NOT ("m"."deleted_at" IS NOT NULL AND "m"."text" = '')
       AND (strpos(lower("m"."text"), lower($2)) > 0
         OR strpos(lower("m"."sender_name"), lower($2)) > 0
         OR strpos(lower("m"."agent_name"), lower($2)) > 0
         OR strpos(lower("m"."transcript"), lower($2)) > 0
         OR EXISTS (SELECT 1 FROM "people_names" "n"
           WHERE "n"."sender_id" = "m"."sender_id" AND strpos(lower("n"."name"), lower($2)) > 0)
         OR EXISTS (SELECT 1 FROM "collected_items" "f"
           WHERE "f"."chat_id" = "m"."chat_id" AND "f"."message_id" = "m"."message_id"
             AND strpos(lower("f"."source"), lower($2)) > 0))
       ORDER BY "m"."sent_at", "m"."rowid""#,
    vec![chat_id.into(), text.into()],
  )
  .await?
  .iter()
  .map(|row| Ok((row.try_get::<i64>("", "message_id")?, row.try_get::<String>("", "text")?)))
  .collect()
}

/// What a message holds, as a room's messages are asked for by it (docs/api.md, 「Messages」; docs/room-files.md,
/// 「A room's files by kind」). A message holding several stands under each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Holding {
  /// A picture that is no sticker, a video or an animation, or a document whose name is a video's.
  Media,
  /// A document whose name is neither a video's nor a sound's.
  File,
  /// A sound that is no voice note, or a document whose name is a sound's.
  Music,
  /// A voice note.
  Voice,
  /// Words that carry a web address.
  Link,
}

impl Holding {
  // The condition a message, read over the room's rows as `m`, meets where it holds this; `$3` is the receiver's
  // voice mark and `$5` the name it gives a sound that came with none.
  fn condition(self) -> String {
    match self {
      Holding::Media => {
        format!("(({PICTURED}) OR {} OR {})", filed("'video', 'animation'"), named(Played::Video))
      }
      Holding::File => documented(&format!("NOT ({})", Played::Video.or(Played::Sound))),
      Holding::Music => {
        format!("(({} OR {}) AND NOT {VOICE_NOTE})", filed("'audio'"), named(Played::Sound))
      }
      Holding::Voice => format!("({} AND {VOICE_NOTE})", filed("'audio'")),
      Holding::Link => LINKED.to_owned(),
    }
  }
}

// A message, read over the room's rows as `m`, whose words carry a web address's scheme, case set aside. The store
// only tells such words; the reader reads the addresses out of them with its own link reading.
const LINKED: &str =
  r#"(strpos(lower("m"."text"), 'http://') > 0 OR strpos(lower("m"."text"), 'https://') > 0)"#;

// A message, read over the room's rows as `m`, that is a voice note: its hearing is marked on it, its words, leading
// whitespace set aside, open with the receiver's voice mark, bound as `$3`, or its sound came with no name of its own
// and stands under the name the receiver gives such a sound, bound as `$5` (`files::named`): a recording, where a
// sound somebody sent as a file carries its own name.
const VOICE_NOTE: &str = r#"("m"."voice_state" IS NOT NULL
     OR starts_with(regexp_replace("m"."text", '^\s+', ''), $3)
     OR EXISTS (SELECT 1 FROM "collected_items" "v"
       WHERE "v"."chat_id" = "m"."chat_id" AND "v"."message_id" = "m"."message_id" AND "v"."kind" = 'audio'
         AND starts_with("v"."source", $5 || '.')))"#;

// A message, read over the room's rows as `m`, that has a kept file of one of `kinds`, a list of SQL literals of
// the kinds a kept file's row names (`files::kept_kind`).
fn filed(kinds: &str) -> String {
  format!(
    r#"EXISTS (SELECT 1 FROM "collected_items" "f"
     WHERE "f"."chat_id" = "m"."chat_id" AND "f"."message_id" = "m"."message_id" AND "f"."kind" IN ({kinds}))"#
  )
}

// A message, read over the room's rows as `m`, that has a kept document meeting `condition`, read over the file's
// row as `f`.
fn documented(condition: &str) -> String {
  format!(
    r#"EXISTS (SELECT 1 FROM "collected_items" "f"
     WHERE "f"."chat_id" = "m"."chat_id" AND "f"."message_id" = "m"."message_id" AND "f"."kind" = 'document'
       AND {condition})"#
  )
}

// A message, read over the room's rows as `m`, that has a kept document whose name is of the `played` kind.
fn named(played: Played) -> String {
  documented(&played.condition())
}

/// What a kept document is played as, by the type its name implies, as the message's files are served with it
/// (`routes::message_files`): a document sent as a file is a video or a sound all the same where its name says so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Played {
  Video,
  Sound,
}

impl Played {
  fn top(self) -> &'static str {
    match self {
      Played::Video => "video",
      Played::Sound => "audio",
    }
  }

  // The name endings whose first implied type is this kind's, as `mime_guess` reads a name; every ending is letters
  // and figures alone, so it stands in the SQL as a literal of its own.
  fn endings(self) -> Vec<&'static str> {
    mime_guess::get_mime_extensions_str("*/*")
      .unwrap_or_default()
      .iter()
      .copied()
      .filter(|ending| ending.bytes().all(|byte| byte.is_ascii_alphanumeric()))
      .filter(|ending| {
        mime_guess::from_ext(ending)
          .first()
          .is_some_and(|guessed| guessed.type_() == self.top())
      })
      .collect()
  }

  // The condition a kept file, read over its row as `f`, meets where its name's ending is this kind's; a name with no
  // ending meets none.
  fn condition(self) -> String {
    let endings: Vec<String> = self
      .endings()
      .iter()
      .map(|ending| format!("'{}'", ending.to_ascii_lowercase()))
      .collect();

    format!(
      r#"coalesce(lower(substring("f"."source" from '\.([A-Za-z0-9]+)$')), '') IN ({})"#,
      endings.join(", ")
    )
  }

  // Either of two kinds' conditions.
  fn or(self, other: Played) -> String {
    format!("({} OR {})", self.condition(), other.condition())
  }
}

/// The room's messages holding `holding`, the newest `count` before the cursor message (the newest where there is
/// none), answered oldest first.
pub async fn holding(
  db: &DatabaseConnection,
  chat_id: i64,
  holding: Holding,
  cursor: Option<i64>,
  count: i64,
) -> Result<Vec<Page>, Fault> {
  let cursor_clause = if cursor.is_some() { format!("AND {BEFORE_CURSOR}") } else { String::new() };
  let condition = holding.condition();
  let sql = format!(
    r#"SELECT * FROM (SELECT * FROM "messages" "m" WHERE "m"."chat_id" = $1 {cursor_clause}
         AND {condition}
         ORDER BY "m"."sent_at" DESC, "m"."rowid" DESC LIMIT $4) "l"
       ORDER BY "l"."sent_at", "l"."rowid""#
  );

  Ok(
    all(
      db,
      &sql,
      vec![
        chat_id.into(),
        cursor.unwrap_or_default().into(),
        ROADS.marks.voice.as_str().into(),
        count.into(),
        ROADS.gathering.voice_name.as_str().into(),
      ],
    )
    .await?
    .iter()
    .map(Page::of)
    .collect::<Result<_, _>>()?,
  )
}

pub async fn before(
  db: &DatabaseConnection,
  chat_id: i64,
  cursor: i64,
  count: i64,
) -> Result<Vec<Page>, Fault> {
  Ok(
    all(
      db,
      &format!(
        r#"SELECT * FROM (SELECT * FROM "messages" "m" WHERE "m"."chat_id" = $1 AND {BEFORE_CURSOR}
             ORDER BY "m"."sent_at" DESC, "m"."rowid" DESC LIMIT $3) "l"
           ORDER BY "l"."sent_at", "l"."rowid""#,
      ),
      vec![chat_id.into(), cursor.into(), count.into()],
    )
    .await?
    .iter()
    .map(Page::of)
    .collect::<Result<_, _>>()?,
  )
}

/// Which stretch of a room's pictures is asked for, by a picture the reader holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureWalk {
  /// The room's newest.
  Newest,
  /// That picture alone.
  At(i64),
  /// The stretch ending just before it.
  Before(i64),
  /// The stretch just past it.
  After(i64),
}

/// A stretch of the room's messages that stored a picture, oldest first, at most `count` of them.
pub async fn pictures(
  db: &DatabaseConnection,
  chat_id: i64,
  walk: PictureWalk,
  count: i64,
) -> Result<Vec<Page>, Fault> {
  let (sql, values) = match walk {
    PictureWalk::Newest => (
      format!(
        r#"SELECT * FROM (SELECT * FROM "messages" "m" WHERE "m"."chat_id" = $1 AND {PICTURED}
             ORDER BY "m"."sent_at" DESC, "m"."rowid" DESC LIMIT $2) "l"
           ORDER BY "l"."sent_at", "l"."rowid""#
      ),
      vec![chat_id.into(), count.into()],
    ),
    PictureWalk::At(message) => (
      format!(
        r#"SELECT * FROM "messages" "m" WHERE "m"."chat_id" = $1 AND {PICTURED} AND "m"."message_id" = $2"#
      ),
      vec![chat_id.into(), message.into()],
    ),
    PictureWalk::Before(message) => (
      format!(
        r#"SELECT * FROM (SELECT * FROM "messages" "m" WHERE "m"."chat_id" = $1 AND {PICTURED} AND {BEFORE_CURSOR}
             ORDER BY "m"."sent_at" DESC, "m"."rowid" DESC LIMIT $3) "l"
           ORDER BY "l"."sent_at", "l"."rowid""#
      ),
      vec![chat_id.into(), message.into(), count.into()],
    ),
    PictureWalk::After(message) => (
      format!(
        r#"SELECT "m".* FROM "messages" "m" WHERE "m"."chat_id" = $1 AND {PICTURED} AND {AFTER_CURSOR}
           ORDER BY "m"."sent_at" ASC, "m"."rowid" ASC LIMIT $3"#
      ),
      vec![chat_id.into(), message.into(), count.into()],
    ),
  };

  Ok(all(db, &sql, values).await?.iter().map(Page::of).collect::<Result<_, _>>()?)
}

/// How many of the room's pictures stand before the picture message given, and how many it holds: every picture of
/// a message of several counted, its later ones among them (docs/pictures.md, 「The console's picture viewer」).
pub async fn pictures_counted(
  db: &DatabaseConnection,
  chat_id: i64,
  first: Option<i64>,
) -> Result<(i64, i64), Fault> {
  let counted = |sql: String, values: Vec<sea_orm::Value>| async move {
    let mut count = 0;

    for row in all(db, &sql, values).await? {
      let message_id: i64 = row.try_get("", "message_id")?;
      let first: String = row.try_get("", "image_path")?;

      count += i64::try_from(crate::receiver::files::pictures_of(&first, message_id).len()).unwrap_or(1);
    }

    Ok::<i64, Fault>(count)
  };
  let total = counted(
    format!(r#"SELECT "m"."message_id", "m"."image_path" FROM "messages" "m" WHERE "m"."chat_id" = $1 AND {PICTURED}"#),
    vec![chat_id.into()],
  )
  .await?;
  let before = match first {
    Some(message) => {
      counted(
        format!(
          r#"SELECT "m"."message_id", "m"."image_path" FROM "messages" "m"
             WHERE "m"."chat_id" = $1 AND {PICTURED} AND {BEFORE_CURSOR}"#
        ),
        vec![chat_id.into(), message.into()],
      )
      .await?
    }
    None => 0,
  };

  Ok((before, total))
}

/// The messages of a room past the cursor message the reader holds, oldest first, at most `count` of them.
pub async fn after(
  db: &DatabaseConnection,
  chat_id: i64,
  cursor: i64,
  count: i64,
) -> Result<Vec<Page>, Fault> {
  Ok(
    all(
      db,
      &format!(
        r#"SELECT "m".* FROM "messages" "m" WHERE "m"."chat_id" = $1 AND {AFTER_CURSOR}
           ORDER BY "m"."sent_at" ASC, "m"."rowid" ASC LIMIT $3"#,
      ),
      vec![chat_id.into(), cursor.into(), count.into()],
    )
    .await?
    .iter()
    .map(Page::of)
    .collect::<Result<_, _>>()?,
  )
}

/// The first messages of a room sent at or after a moment, oldest first.
pub async fn from(
  db: &DatabaseConnection,
  chat_id: i64,
  since: i64,
  count: i64,
) -> Result<Vec<Page>, Fault> {
  Ok(
    all(
      db,
      r#"SELECT "m".* FROM "messages" "m" WHERE "m"."chat_id" = $1 AND "m"."sent_at" >= $2
         ORDER BY "m"."sent_at" ASC, "m"."rowid" ASC LIMIT $3"#,
      vec![chat_id.into(), since.into(), count.into()],
    )
    .await?
    .iter()
    .map(Page::of)
    .collect::<Result<_, _>>()?,
  )
}

/// The one message the room holds under that number, or nothing.
pub async fn message_of(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
) -> Result<Option<Page>, Fault> {
  Ok(
    one(
      db,
      r#"SELECT * FROM "messages" WHERE "chat_id" = $1 AND "message_id" = $2"#,
      vec![chat_id.into(), message_id.into()],
    )
    .await?
    .map(|row| Page::of(&row))
    .transpose()?,
  )
}

/// One profile picture the archive keeps: whose it is, where its file stands, when it was last taken and whether
/// it is the one set from the console rather than the one a chat service handed over.
#[derive(Debug, Clone, Serialize)]
pub struct Avatar {
  pub kind: String,
  pub subject_id: i64,
  pub path: Option<String>,
  pub taken_at: i64,
  pub set: bool,
}

impl Avatar {
  fn of(row: &QueryResult) -> Result<Self, DbErr> {
    Ok(Self {
      kind: row.try_get("", "kind")?,
      subject_id: row.try_get("", "subject_id")?,
      path: row.try_get("", "path")?,
      taken_at: row.try_get("", "updated_at")?,
      set: row.try_get("", "set")?,
    })
  }
}

/// The pictures kept with a file, oldest taken first, from after a moment, at most `limit` of them.
pub async fn avatars(
  db: &DatabaseConnection,
  after: Option<i64>,
  limit: i64,
) -> Result<Vec<Avatar>, Fault> {
  all(
    db,
    // Each subject once, its standing picture the newer of the one handed over and the one set from the console,
    // and the set one where both were taken at the same moment.
    r#"SELECT "kind", "subject_id", "path", "updated_at", "set" FROM (
         SELECT DISTINCT ON ("kind", "subject_id") "kind", "subject_id", "path", "updated_at", "set" FROM (
           SELECT "kind", "subject_id", "path", "updated_at", FALSE AS "set" FROM "avatars"
             WHERE "path" IS NOT NULL AND "path" <> ''
           UNION ALL SELECT "kind", "subject_id", "path", "set_at" AS "updated_at", TRUE AS "set" FROM "avatar_sets"
         ) AS "kept"
         ORDER BY "kind", "subject_id", "updated_at" DESC, "set" DESC
       ) AS "standing"
       WHERE "updated_at" > $1
       ORDER BY "updated_at", "kind", "subject_id" LIMIT $2"#,
    vec![after.unwrap_or(0).into(), limit.into()],
  )
  .await?
  .iter()
  .map(|row| Avatar::of(row).map_err(Fault::from))
  .collect()
}

/// The picture kept for one room or person, or nothing.
pub async fn avatar_of(
  db: &DatabaseConnection,
  kind: &str,
  subject_id: i64,
) -> Result<Option<Avatar>, Fault> {
  Ok(
    one(
      db,
      // The standing picture, chosen as the page of them chooses it, so the two never name a different one.
      r#"SELECT "kind", "subject_id", "path", "updated_at", "set" FROM (
           SELECT "kind", "subject_id", "path", "updated_at", FALSE AS "set" FROM "avatars"
             WHERE "kind" = $1 AND "subject_id" = $2
           UNION ALL SELECT "kind", "subject_id", "path", "set_at" AS "updated_at", TRUE AS "set" FROM "avatar_sets"
             WHERE "kind" = $1 AND "subject_id" = $2
         ) AS "kept" ORDER BY "updated_at" DESC, "set" DESC LIMIT 1"#,
      vec![kind.into(), subject_id.into()],
    )
    .await?
    .map(|row| Avatar::of(&row))
    .transpose()?,
  )
}

/// A reaction kept on the record on a message: its emoji and who put it there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Reaction {
  pub emoji: String,
  pub by: String,
}

/// The reactions the record keeps on a message, in the order they were put there.
pub async fn reactions(
  db: &DatabaseConnection,
  chat_id: i64,
  message_id: i64,
) -> Result<Vec<Reaction>, Fault> {
  all(
    db,
    r#"SELECT "emoji", "by" FROM "message_reactions" WHERE "chat_id" = $1 AND "message_id" = $2 ORDER BY "at", "by""#,
    vec![chat_id.into(), message_id.into()],
  )
  .await?
  .iter()
  .map(|row| {
    Ok(Reaction {
      emoji: row.try_get("", "emoji")?,
      by: row.try_get("", "by")?,
    })
  })
  .collect::<Result<_, DbErr>>()
  .map_err(Fault::from)
}

/// The files a message carried, as the room's store kept them.
pub async fn files(db: &DatabaseConnection, chat_id: i64, message_id: i64) -> Result<Vec<KeptFile>, Fault> {
  all(
    db,
    r#"SELECT "kind", "source", "stored_path", "summary", "collected_at" FROM "collected_items"
       WHERE "chat_id" = $1 AND "message_id" = $2 ORDER BY "collected_at", "source""#,
    vec![chat_id.into(), message_id.into()],
  )
  .await?
  .iter()
  .map(|row| {
    Ok(KeptFile {
      kind: row.try_get("", "kind")?,
      source: row.try_get("", "source")?,
      stored_path: row.try_get::<Option<String>>("", "stored_path")?,
      summary: row.try_get::<Option<String>>("", "summary")?,
      collected_at: row.try_get("", "collected_at")?,
    })
  })
  .collect::<Result<Vec<KeptFile>, Fault>>()
}

/// How many pictures an album of a room holds: every picture of every message that went out in it, its first
/// message's later pictures among them (docs/pictures.md, 「Pictures received」).
pub async fn album_pictures(db: &DatabaseConnection, chat_id: i64, album: i64) -> Result<usize, Fault> {
  let rows = all(
    db,
    r#"SELECT "message_id", "image_path" FROM "messages"
       WHERE "chat_id" = $1 AND "album" = $2 AND "image_path" IS NOT NULL AND "image_path" <> ''"#,
    vec![chat_id.into(), album.into()],
  )
  .await?;
  let mut count = 0;

  for row in rows {
    let message_id: i64 = row.try_get("", "message_id")?;
    let first: String = row.try_get("", "image_path")?;

    count += crate::receiver::files::pictures_of(&first, message_id).len();
  }

  Ok(count)
}

/// The rooms any of these people has stood as a sender in, each once, in order.
pub async fn rooms_spoken_in(db: &DatabaseConnection, people: &[i64]) -> Result<Vec<i64>, Fault> {
  if people.is_empty() {
    return Ok(Vec::new());
  }

  let rows = all(
    db,
    r#"SELECT DISTINCT "chat_id" FROM "messages" WHERE "sender_id" = ANY($1::bigint[]) ORDER BY "chat_id""#,
    vec![people.to_vec().into()],
  )
  .await?;

  Ok(rows.iter().map(|row| row.try_get::<i64>("", "chat_id")).collect::<Result<_, _>>()?)
}

/// The people that have stood as a sender in a room.
pub async fn senders(db: &DatabaseConnection, chat_id: i64) -> Result<Vec<i64>, Fault> {
  let rows = all(
    db,
    r#"WITH RECURSIVE "s" AS (
           (SELECT "sender_id" FROM "messages" WHERE "chat_id" = $1 AND "sender_id" IS NOT NULL
              ORDER BY "sender_id" LIMIT 1)
           UNION ALL
           SELECT (SELECT "m"."sender_id" FROM "messages" "m"
                     WHERE "m"."chat_id" = $1 AND "m"."sender_id" > "s"."sender_id"
                     ORDER BY "m"."sender_id" LIMIT 1)
           FROM "s" WHERE "s"."sender_id" IS NOT NULL)
         SELECT "sender_id" FROM "s" WHERE "sender_id" IS NOT NULL"#,
    vec![chat_id.into()],
  )
  .await?;

  Ok(rows.iter().map(|row| row.try_get::<i64>("", "sender_id")).collect::<Result<_, _>>()?)
}

/// The sender numbers the room's record keeps words of on one road, each once, in order: who the receiver knows
/// handed words over in the room there. It is a wider set than the members that road lists, since one who left the
/// room stands in it, so it answers only a reading that carries words into a room whose members were never listed,
/// the wake and the send answering it. It gives nobody the leading, the governing or the reading of a room
/// (`docs/receiver.md`, 「A listing is read beside the call」).
pub async fn senders_on(db: &DatabaseConnection, chat_id: i64, road: &str) -> Result<Vec<i64>, Fault> {
  let rows = all(
    db,
    r#"SELECT DISTINCT "sender_id" FROM "messages"
       WHERE "chat_id" = $1 AND "via" = $2 AND "sender_id" IS NOT NULL
       ORDER BY "sender_id""#,
    vec![chat_id.into(), road.into()],
  )
  .await?;

  Ok(rows.iter().filter_map(|row| row.try_get::<i64>("", "sender_id").ok()).collect())
}

/// The people that have stood as a sender in a room, of those asked.
pub async fn spoken_in(db: &DatabaseConnection, chat_id: i64, people: &[i64]) -> Result<Vec<i64>, Fault> {
  let stood = senders(db, chat_id).await?;

  Ok(
    people
      .iter()
      .filter(|person| stood.iter().any(|sender| sender == *person))
      .cloned()
      .collect(),
  )
}

/// Whether a person sent a message in a room between two moments, both included, in epoch milliseconds.
pub async fn spoke_between(
  db: &DatabaseConnection,
  chat_id: i64,
  person: i64,
  from: i64,
  to: i64,
) -> Result<bool, Fault> {
  Ok(
    one(
      db,
      r#"SELECT 1 AS "one" FROM "messages" "m" WHERE "m"."chat_id" = $1 AND "m"."sender_id" = $2
         AND "m"."sent_at" BETWEEN $3 AND $4 LIMIT 1"#,
      vec![chat_id.into(), person.into(), from.into(), to.into()],
    )
    .await?
    .is_some(),
  )
}

/// The name a person last went by: the name they were given to go by (`people_names`) where one stands, kept current
/// by every call that names them, else the name their words last carried, a room where the owner goes by a name of
/// that room alone read last; none where they were given none and never spoke or spoke under no name.
pub async fn display_name(db: &DatabaseConnection, person: i64) -> Result<Option<String>, Fault> {
  let given =
    one(db, r#"SELECT "name" FROM "people_names" WHERE "sender_id" = $1"#, vec![person.into()]).await?;
  let name = match given {
    Some(row) => Some(row),
    None => {
      one(
        db,
        r#"SELECT "sender_name" AS "name" FROM "messages" "m" WHERE "m"."sender_id" = $1
           ORDER BY "m"."chat_id" IN (SELECT "chat_id" FROM "provider_owner_users"), "m"."sent_at" DESC LIMIT 1"#,
        vec![person.into()],
      )
      .await?
    }
  };

  Ok(
    name
      .map(|row| row.try_get::<String>("", "name"))
      .transpose()?
      .filter(|name| !name.trim().is_empty()),
  )
}

/// Whether a sender is the owner in a room: a road gave the sender a number out of a user id that stands as
/// that room's owner.
pub async fn owner_of_sender(
  db: &DatabaseConnection,
  via: &str,
  chat_id: i64,
  sender: i64,
) -> Result<bool, Fault> {
  Ok(
    one(
      db,
      r#"SELECT 1 AS "one" WHERE EXISTS (SELECT 1 FROM "provider_users" "u" WHERE "u"."provider" = $1
         AND "u"."sender_id" = $3
         AND EXISTS (SELECT 1 FROM "provider_owner_users" "o" WHERE "o"."provider" = "u"."provider"
           AND "o"."chat_id" = $2 AND "o"."user_id" = "u"."user_id"))"#,
      vec![via.into(), chat_id.into(), sender.into()],
    )
    .await?
    .is_some(),
  )
}

/// Whether the message the room holds under that number was said by the owner.
pub async fn sender_is_owner(
  db: &DatabaseConnection,
  via: &str,
  chat_id: i64,
  message_id: i64,
) -> Result<bool, Fault> {
  let Some(message) = message_of(db, chat_id, message_id).await? else {
    return Ok(false);
  };
  let Some(sender) = message.sender_id else { return Ok(false) };

  owner_of_sender(db, via, chat_id, sender).await
}

/// The sender numbers a road gave any of the agents named: the numbers an agent's own words stand under.
pub async fn agent_numbers(db: &DatabaseConnection, agents: &[String]) -> Result<Vec<i64>, Fault> {
  if agents.is_empty() {
    return Ok(vec![]);
  }

  let named = (1..=agents.len()).map(|at| format!("${at}")).collect::<Vec<_>>();
  let sql = format!(
    r#"SELECT DISTINCT "sender_id" FROM "provider_users" "u" WHERE "u"."user_id" IN ({})"#,
    named.join(","),
  );

  Ok(
    all(db, &sql, agents.iter().map(|agent| agent.into()).collect())
      .await?
      .iter()
      .map(|row| row.try_get::<i64>("", "sender_id"))
      .collect::<Result<_, _>>()?,
  )
}
