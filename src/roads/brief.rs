//! A room's brief (`docs/bmo-window.md`, 「What every round carries」): what the service holding the room says the
//! room is for, which rides that room's rounds alone.

use crate::{Fault, one, run};
use sea_orm::ConnectionTrait;

/// The room's brief, where it has one.
pub async fn brief<C: ConnectionTrait>(db: &C, chat_id: i64) -> Result<Option<String>, Fault> {
  let row =
    one(db, r#"SELECT "brief" FROM "room_briefs" WHERE "chat_id" = $1"#, vec![chat_id.into()]).await?;

  Ok(match row {
    Some(row) => Some(row.try_get("", "brief")?),
    None => None,
  })
}

/// A room's brief set at a moment, or taken away where none or a blank one is given; the brief as it now stands.
pub async fn set<C: ConnectionTrait>(
  db: &C,
  chat_id: i64,
  brief: Option<&str>,
  now: i64,
) -> Result<Option<String>, Fault> {
  let brief = brief.map(str::trim).filter(|brief| !brief.is_empty());

  match brief {
    Some(brief) => {
      run(
        db,
        r#"INSERT INTO "room_briefs" ("chat_id", "brief", "set_at") VALUES ($1, $2, $3)
           ON CONFLICT ("chat_id") DO UPDATE SET "brief" = excluded."brief", "set_at" = excluded."set_at""#,
        vec![chat_id.into(), brief.into(), now.into()],
      )
      .await?;
    }
    None => {
      run(db, r#"DELETE FROM "room_briefs" WHERE "chat_id" = $1"#, vec![chat_id.into()]).await?;
    }
  }

  Ok(brief.map(str::to_owned))
}
