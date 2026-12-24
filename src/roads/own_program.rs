//! A program of a room's own (`docs/unified-bmo.md`, 「A room with a program of its own」): a supervisor keeping one
//! there has its rounds there on a lane and a session of the room's own, beside its rounds in its other rooms. The
//! room's choice holds for every supervisor that has made none of its own.

use crate::{Fault, holds_room, one, run, set_room};
use sea_orm::ConnectionTrait;

/// Whether a room keeps a program of its own; a room never set keeps none.
pub async fn own_program<C: ConnectionTrait>(db: &C, chat_id: i64) -> Result<bool, Fault> {
  holds_room(db, "room_own_programs", chat_id).await
}

/// A room set to keep a program of its own, or to keep none, at a moment.
pub async fn set<C: ConnectionTrait>(db: &C, chat_id: i64, own: bool, now: i64) -> Result<(), Fault> {
  set_room(db, "room_own_programs", chat_id, own, now).await
}

/// Whether a supervisor keeps a program of its own in a room: its own choice, else the room's.
pub async fn supervisor_own_program<C: ConnectionTrait>(
  db: &C,
  supervisor: &str,
  chat_id: i64,
) -> Result<bool, Fault> {
  let chosen = one(
    db,
    r#"SELECT "own" FROM "room_supervisor_programs" WHERE "chat_id" = $1 AND "supervisor" = $2"#,
    vec![chat_id.into(), supervisor.into()],
  )
  .await?;

  match chosen {
    Some(row) => Ok(row.try_get("", "own")?),
    None => own_program(db, chat_id).await,
  }
}

/// A supervisor's own choice in a room, made at a moment.
pub async fn set_supervisor<C: ConnectionTrait>(
  db: &C,
  chat_id: i64,
  supervisor: &str,
  own: bool,
  now: i64,
) -> Result<(), Fault> {
  run(
    db,
    r#"INSERT INTO "room_supervisor_programs" ("chat_id", "supervisor", "own", "set_at") VALUES ($1, $2, $3, $4)
       ON CONFLICT ("chat_id", "supervisor") DO UPDATE SET "own" = excluded."own", "set_at" = excluded."set_at""#,
    vec![chat_id.into(), supervisor.into(), own.into(), now.into()],
  )
  .await?;

  Ok(())
}
