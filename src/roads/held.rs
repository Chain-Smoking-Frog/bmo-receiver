//! Which unit holds a room (`docs/api.md`, 「Rooms」): a held room is removed by its holder alone.

use crate::{Fault, one, run};
use sea_orm::ConnectionTrait;

/// The unit that holds a room; none for a room never held.
pub async fn holder<C: ConnectionTrait>(db: &C, chat_id: i64) -> Result<Option<String>, Fault> {
  one(db, r#"SELECT "holder" FROM "held_rooms" WHERE "chat_id" = $1"#, vec![chat_id.into()])
    .await?
    .map(|row| row.try_get("", "holder").map_err(|why| Fault::new(why.to_string())))
    .transpose()
}

/// A room held by a unit from a moment.
pub async fn set<C: ConnectionTrait>(db: &C, chat_id: i64, holder: &str, now: i64) -> Result<(), Fault> {
  run(
    db,
    r#"INSERT INTO "held_rooms" ("chat_id", "holder", "held_at") VALUES ($1, $2, $3)
       ON CONFLICT ("chat_id") DO UPDATE SET "holder" = excluded."holder", "held_at" = excluded."held_at""#,
    vec![chat_id.into(), holder.into(), now.into()],
  )
  .await?;

  Ok(())
}
