//! A room that keeps a program of its own (`docs/unified-bmo.md`, 「A room with a program of its own」): every
//! supervisor's rounds there go on a lane and a session of the room's own, beside its rounds in its other rooms.

use crate::{Fault, one, run};
use sea_orm::ConnectionTrait;

/// Whether a room keeps a program of its own; a room never set keeps none.
pub async fn own_program<C: ConnectionTrait>(db: &C, chat_id: i64) -> Result<bool, Fault> {
  Ok(
    one(
      db,
      r#"SELECT 1 AS "one" FROM "room_own_programs" WHERE "chat_id" = $1"#,
      vec![chat_id.into()],
    )
    .await?
    .is_some(),
  )
}

/// A room set to keep a program of its own, or to keep none, at a moment.
pub async fn set<C: ConnectionTrait>(db: &C, chat_id: i64, own: bool, now: i64) -> Result<(), Fault> {
  if own {
    run(
      db,
      r#"INSERT INTO "room_own_programs" ("chat_id", "set_at") VALUES ($1, $2) ON CONFLICT ("chat_id") DO NOTHING"#,
      vec![chat_id.into(), now.into()],
    )
    .await?;
  } else {
    run(db, r#"DELETE FROM "room_own_programs" WHERE "chat_id" = $1"#, vec![chat_id.into()]).await?;
  }

  Ok(())
}
