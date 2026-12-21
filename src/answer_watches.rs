//! The answer watches (docs/wake.md, 「Who reaches the session」): what a supervisor waits to hear from one person
//! in one room. While one stands, that person's words there wake the supervisor, and only the supervisor closes it.

use sea_orm::{DatabaseConnection, QueryResult};

use crate::{Fault, all, now_ms, one};

/// A watch as it is asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opening {
  pub agent: String,
  pub chat_id: i64,
  /// The sender the awaited person's lines stand under, as a round line writes it.
  pub person: String,
  pub asked: String,
  pub awaited: String,
  pub why: String,
  /// What the supervisor does once the awaited answer has come.
  pub then: String,
}

/// A watch that stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Watch {
  pub id: i64,
  pub agent: String,
  pub chat_id: i64,
  pub person: String,
  pub asked: String,
  pub awaited: String,
  pub why: String,
  pub then: String,
  pub made_at: i64,
}

const COLUMNS: &str = r#""id", "agent", "chat_id", "person", "asked", "awaited", "why", "then", "made_at""#;

/// A new watch, kept; its number.
pub async fn open(db: &DatabaseConnection, opening: &Opening) -> Result<i64, Fault> {
  let row = one(
    db,
    r#"INSERT INTO "answer_watches" ("agent", "chat_id", "person", "asked", "awaited", "why", "then", "made_at")
       VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING "id""#,
    vec![
      opening.agent.as_str().into(),
      opening.chat_id.into(),
      opening.person.as_str().into(),
      opening.asked.as_str().into(),
      opening.awaited.as_str().into(),
      opening.why.as_str().into(),
      opening.then.as_str().into(),
      now_ms().into(),
    ],
  )
  .await?
  .ok_or_else(|| Fault::new("the answer watch was not kept"))?;

  Ok(row.try_get("", "id")?)
}

/// An agent's watches, those of one room where one is named, oldest first.
pub async fn list(db: &DatabaseConnection, agent: &str, chat_id: Option<i64>) -> Result<Vec<Watch>, Fault> {
  let sql = format!(
    r#"SELECT {COLUMNS} FROM "answer_watches"
       WHERE "agent" = $1 AND ($2::bigint IS NULL OR "chat_id" = $2) ORDER BY "id""#
  );

  read(all(db, &sql, vec![agent.into(), chat_id.into()]).await?)
}

/// An agent's watch closed; whether one of that number stood.
pub async fn close(db: &DatabaseConnection, agent: &str, id: i64) -> Result<bool, Fault> {
  let row = one(
    db,
    r#"DELETE FROM "answer_watches" WHERE "id" = $1 AND "agent" = $2 RETURNING "id""#,
    vec![id.into(), agent.into()],
  )
  .await?;

  Ok(row.is_some())
}

/// The watches an agent keeps on a room.
pub async fn on(db: &DatabaseConnection, chat_id: i64, agent: &str) -> Result<Vec<Watch>, Fault> {
  list(db, agent, Some(chat_id)).await
}

fn read(rows: Vec<QueryResult>) -> Result<Vec<Watch>, Fault> {
  rows
    .iter()
    .map(|row| {
      Ok(Watch {
        id: row.try_get("", "id")?,
        agent: row.try_get("", "agent")?,
        chat_id: row.try_get("", "chat_id")?,
        person: row.try_get("", "person")?,
        asked: row.try_get("", "asked")?,
        awaited: row.try_get("", "awaited")?,
        why: row.try_get("", "why")?,
        then: row.try_get("", "then")?,
        made_at: row.try_get("", "made_at")?,
      })
    })
    .collect()
}
