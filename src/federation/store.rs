//! The federated rooms' rows (docs/store.md, 「The tables」).

use ::federation::events::Event;
use ::federation::ids::{EventId, RoomId, ServerName};
use ::federation::keys::KeyDocument;
use sea_orm::{ConnectionTrait, Value};
use sha2::{Digest, Sha256};

use crate::store::{Fault, all, one, run};

fn unread(what: &str) -> Fault {
  Fault::new(format!("a federation row holds no {what}"))
}

/// The room is one this server holds from now on; `chat` is the number the receiver keeps it under, where it
/// has one.
pub async fn keep_room<C: ConnectionTrait>(
  db: &C,
  room: RoomId,
  chat: Option<i64>,
  now: i64,
) -> Result<(), Fault> {
  let sql = r#"INSERT INTO "federation_rooms" ("room_id", "chat_id", "created_at") VALUES ($1, $2, $3)
    ON CONFLICT ("room_id") DO UPDATE SET "chat_id" = COALESCE($2, "federation_rooms"."chat_id")"#;
  run(db, sql, vec![room.to_string().into(), chat.into(), now.into()]).await?;

  Ok(())
}

pub async fn rooms<C: ConnectionTrait>(db: &C) -> Result<Vec<RoomId>, Fault> {
  let rows = all(db, r#"SELECT "room_id" FROM "federation_rooms" ORDER BY "room_id""#, vec![]).await?;

  rows
    .into_iter()
    .map(|row| row.try_get::<String>("", "room_id")?.parse().map_err(|_| unread("room id")))
    .collect()
}

pub async fn holds<C: ConnectionTrait>(db: &C, room: RoomId) -> Result<bool, Fault> {
  let sql = r#"SELECT 1 FROM "federation_rooms" WHERE "room_id" = $1"#;

  Ok(one(db, sql, vec![room.to_string().into()]).await?.is_some())
}

/// Every copy of every event of a room, in the order they were kept.
pub async fn events<C: ConnectionTrait>(db: &C, room: RoomId) -> Result<Vec<Event>, Fault> {
  let sql = r#"SELECT "body" FROM "federation_events" WHERE "room_id" = $1 ORDER BY "rowid""#;
  let rows = all(db, sql, vec![room.to_string().into()]).await?;

  rows
    .into_iter()
    .map(|row| serde_json::from_str(&row.try_get::<String>("", "body")?).map_err(|_| unread("event")))
    .collect()
}

/// Keeps a copy of an event; copies that differ, as in who countersigned, are each kept.
pub async fn keep_event<C: ConnectionTrait>(
  db: &C,
  room: RoomId,
  event: &Event,
  now: i64,
) -> Result<(), Fault> {
  let body = serde_json::to_string(event).map_err(|_| unread("event"))?;
  let id = event.id().map_err(|_| unread("event id"))?;
  let copy = EventId(Sha256::digest(body.as_bytes()).into());
  let sql = r#"INSERT INTO "federation_events" ("room_id", "event_id", "copy", "body", "received_at")
    VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING"#;
  let values: Vec<Value> = vec![
    room.to_string().into(),
    id.to_string().into(),
    copy.to_string().into(),
    body.into(),
    now.into(),
  ];
  run(db, sql, values).await?;

  Ok(())
}

/// Queues an event for a server.
pub async fn queue<C: ConnectionTrait>(
  db: &C,
  server: &ServerName,
  room: RoomId,
  event: EventId,
  now: i64,
) -> Result<(), Fault> {
  let sql = r#"INSERT INTO "federation_outbox" ("server", "room_id", "event_id", "queued_at")
    VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING"#;
  let values: Vec<Value> =
    vec![server.to_string().into(), room.to_string().into(), event.to_string().into(), now.into()];
  run(db, sql, values).await?;

  Ok(())
}

/// The servers with events waiting whose next try has come.
pub async fn due<C: ConnectionTrait>(db: &C, now: i64) -> Result<Vec<ServerName>, Fault> {
  let sql = r#"SELECT DISTINCT o."server" FROM "federation_outbox" o
    LEFT JOIN "federation_peers" p ON p."server" = o."server"
    WHERE COALESCE(p."retry_at", 0) <= $1 ORDER BY o."server""#;
  let rows = all(db, sql, vec![now.into()]).await?;

  rows
    .into_iter()
    .map(|row| row.try_get::<String>("", "server")?.parse().map_err(|_| unread("server name")))
    .collect()
}

/// The oldest events waiting for a server, each with its room.
pub async fn waiting<C: ConnectionTrait>(
  db: &C,
  server: &ServerName,
  most: i64,
) -> Result<Vec<(RoomId, EventId)>, Fault> {
  let sql = r#"SELECT "room_id", "event_id" FROM "federation_outbox" WHERE "server" = $1
    ORDER BY "rowid" LIMIT $2"#;
  let rows = all(db, sql, vec![server.to_string().into(), most.into()]).await?;

  rows
    .into_iter()
    .map(|row| {
      Ok((
        row.try_get::<String>("", "room_id")?.parse().map_err(|_| unread("room id"))?,
        row.try_get::<String>("", "event_id")?.parse().map_err(|_| unread("event id"))?,
      ))
    })
    .collect()
}

pub async fn sent<C: ConnectionTrait>(
  db: &C,
  server: &ServerName,
  room: RoomId,
  event: EventId,
) -> Result<(), Fault> {
  let sql = r#"DELETE FROM "federation_outbox" WHERE "server" = $1 AND "room_id" = $2 AND "event_id" = $3"#;
  run(
    db,
    sql,
    vec![server.to_string().into(), room.to_string().into(), event.to_string().into()],
  )
  .await?;

  Ok(())
}

/// How long the last failure made a server wait; 0 where the last try reached it.
pub async fn delay<C: ConnectionTrait>(db: &C, server: &ServerName) -> Result<i64, Fault> {
  let sql = r#"SELECT "delay_ms" FROM "federation_peers" WHERE "server" = $1"#;
  let row = one(db, sql, vec![server.to_string().into()]).await?;

  Ok(row.map(|row| row.try_get::<i64>("", "delay_ms")).transpose()?.unwrap_or(0))
}

pub async fn wait<C: ConnectionTrait>(
  db: &C,
  server: &ServerName,
  delay_ms: i64,
  retry_at: i64,
) -> Result<(), Fault> {
  let sql = r#"INSERT INTO "federation_peers" ("server", "delay_ms", "retry_at") VALUES ($1, $2, $3)
    ON CONFLICT ("server") DO UPDATE SET "delay_ms" = $2, "retry_at" = $3"#;
  run(db, sql, vec![server.to_string().into(), delay_ms.into(), retry_at.into()]).await?;

  Ok(())
}

/// The key document last read from a server.
pub async fn document<C: ConnectionTrait>(
  db: &C,
  server: &ServerName,
) -> Result<Option<KeyDocument>, Fault> {
  let sql = r#"SELECT "document" FROM "federation_peers" WHERE "server" = $1"#;
  let row = one(db, sql, vec![server.to_string().into()]).await?;
  let text = row.map(|row| row.try_get::<Option<String>>("", "document")).transpose()?.flatten();

  Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
}

pub async fn keep_document<C: ConnectionTrait>(db: &C, document: &KeyDocument) -> Result<(), Fault> {
  let text = serde_json::to_string(document).map_err(|_| unread("key document"))?;
  let sql = r#"INSERT INTO "federation_peers" ("server", "document") VALUES ($1, $2)
    ON CONFLICT ("server") DO UPDATE SET "document" = $2"#;
  run(db, sql, vec![document.body.server.to_string().into(), text.into()]).await?;

  Ok(())
}

/// The rooms that serve the encrypted file `hash`.
pub async fn media_rooms<C: ConnectionTrait>(db: &C, hash: &str) -> Result<Vec<RoomId>, Fault> {
  let sql = r#"SELECT "room_id" FROM "federation_media" WHERE "hash" = $1"#;
  let rows = all(db, sql, vec![hash.into()]).await?;

  rows
    .into_iter()
    .map(|row| row.try_get::<String>("", "room_id")?.parse().map_err(|_| unread("room id")))
    .collect()
}

pub async fn keep_media<C: ConnectionTrait>(
  db: &C,
  room: RoomId,
  hash: &str,
  now: i64,
) -> Result<(), Fault> {
  let sql = r#"INSERT INTO "federation_media" ("room_id", "hash", "created_at") VALUES ($1, $2, $3)
    ON CONFLICT DO NOTHING"#;
  run(db, sql, vec![room.to_string().into(), hash.into(), now.into()]).await?;

  Ok(())
}
