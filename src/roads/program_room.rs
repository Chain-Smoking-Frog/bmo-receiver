//! A room linked to another room's program (`docs/unified-bmo.md`, 「A room linked to another's program」): while
//! the link is in effect its rounds go on the lane the other room, its home, has for the supervisor.

use crate::room_record::{As, RoomHolding, Rows};
use crate::{Fault, all, one, run};
use sea_orm::{ConnectionTrait, DatabaseConnection, TransactionTrait};

/// A room's link: the room whose program answers it, and the brief its rounds carry meanwhile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
  pub home: i64,
  pub brief: Option<String>,
}

crate::room_holding!(RoomHolding::Goes {
  rows: Rows {
    table: "room_program_links",
    condition: "home_chat_id = $1",
    room: As::Number,
    reads: &[],
  },
  column: Some("home_chat_id"),
  files: None,
  why: "the links of other rooms to the room's program",
});

/// The link a room holds, in effect or not.
pub async fn link_of<C: ConnectionTrait>(db: &C, chat_id: i64) -> Result<Option<Link>, Fault> {
  one(
    db,
    r#"SELECT "home_chat_id", "brief" FROM "room_program_links" WHERE "chat_id" = $1"#,
    vec![chat_id.into()],
  )
  .await?
  .map(|row| read(&row))
  .transpose()
}

/// The link of a room as it is in effect for a supervisor: the home stands unarchived, and names the supervisor or
/// names none.
pub async fn in_effect<C: ConnectionTrait>(
  db: &C,
  supervisor: &str,
  chat_id: i64,
) -> Result<Option<Link>, Fault> {
  one(
    db,
    r#"SELECT l."home_chat_id", l."brief" FROM "room_program_links" l
       WHERE l."chat_id" = $1
         AND NOT EXISTS (SELECT 1 FROM "room_archives" a WHERE a."chat_id" = l."home_chat_id")
         AND (EXISTS (SELECT 1 FROM "room_supervisors" s
                      WHERE s."chat_id" = l."home_chat_id" AND s."supervisor" = $2)
           OR NOT EXISTS (SELECT 1 FROM "room_supervisors" s WHERE s."chat_id" = l."home_chat_id"))"#,
    vec![chat_id.into(), supervisor.into()],
  )
  .await?
  .map(|row| read(&row))
  .transpose()
}

/// The rooms linked to a home.
pub async fn linked_to<C: ConnectionTrait>(db: &C, home: i64) -> Result<Vec<i64>, Fault> {
  all(
    db,
    r#"SELECT "chat_id" FROM "room_program_links" WHERE "home_chat_id" = $1 ORDER BY "chat_id""#,
    vec![home.into()],
  )
  .await?
  .iter()
  .map(|row| Ok(row.try_get("", "chat_id")?))
  .collect()
}

/// A room linked to a home, or its brief set anew. False, and nothing written, where the room is linked to another
/// home or the home is itself linked.
pub async fn set(
  db: &DatabaseConnection,
  chat_id: i64,
  home: i64,
  brief: Option<&str>,
  now: i64,
) -> Result<bool, Fault> {
  let written = db.begin().await?;
  let linked = run(
    &written,
    r#"INSERT INTO "room_program_links" ("chat_id", "home_chat_id", "brief", "set_at")
       SELECT $1, $2, $3, $4
       WHERE NOT EXISTS (SELECT 1 FROM "room_program_links" WHERE "chat_id" = $2)
       ON CONFLICT ("chat_id") DO UPDATE SET "brief" = excluded."brief", "set_at" = excluded."set_at"
       WHERE "room_program_links"."home_chat_id" = excluded."home_chat_id""#,
    vec![chat_id.into(), home.into(), brief.into(), now.into()],
  )
  .await?
    > 0;

  if linked {
    forget_sessions(&written, chat_id).await?;
  }

  written.commit().await?;

  Ok(linked)
}

/// A room's link taken away.
pub async fn unset(db: &DatabaseConnection, chat_id: i64) -> Result<(), Fault> {
  let written = db.begin().await?;

  let held = run(
    &written,
    r#"DELETE FROM "room_program_links" WHERE "chat_id" = $1"#,
    vec![chat_id.into()],
  )
  .await?;

  if held > 0 {
    forget_sessions(&written, chat_id).await?;
  }

  written.commit().await?;

  Ok(())
}

/// Every room linked to a home read afresh by the session that answers it next, as the home's link comes into
/// effect or out of it.
pub async fn forget_linked_sessions<C: ConnectionTrait>(db: &C, home: i64) -> Result<(), Fault> {
  for room in linked_to(db, home).await? {
    forget_sessions(db, room).await?;
  }

  Ok(())
}

// No session has seen the room, so the next one to answer it reads its recent messages.
async fn forget_sessions<C: ConnectionTrait>(db: &C, chat_id: i64) -> Result<(), Fault> {
  run(db, r#"DELETE FROM "bmo_session_rooms" WHERE "chat_id" = $1"#, vec![chat_id.into()]).await?;

  Ok(())
}

fn read(row: &sea_orm::QueryResult) -> Result<Link, Fault> {
  Ok(Link {
    home: row.try_get("", "home_chat_id")?,
    brief: row.try_get("", "brief")?,
  })
}
