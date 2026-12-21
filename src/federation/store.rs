//! The federated rooms' rows (docs/store.md, 「The tables」).

use std::collections::BTreeMap;

use ::federation::crypto::RoomKey;
use ::federation::events::Event;
use ::federation::ids::{EventId, RoomId, ServerName, UserId};
use ::federation::keys::KeyDocument;
use ::federation::tokens::TokenId;
use sea_orm::{ConnectionTrait, Value};
use sha2::{Digest, Sha256};

use crate::room_record::{As, RoomHolding, Rows};
use crate::store::{Fault, all, one, run};

// A federated room removed here stays one this server is in: its row outlives the room's number, so its events
// are still kept and a later code shows them again.
crate::room_holding!(RoomHolding::Kept {
  rows: Rows {
    table: "federation_rooms",
    condition: "chat_id = $1",
    room: As::Number,
    reads: &[],
  },
  column: "chat_id",
  cleared: &["chat_id"],
  why: "the federated room this server stays in",
});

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

/// A room given up before this server came into it.
pub async fn drop_room<C: ConnectionTrait>(db: &C, room: RoomId) -> Result<(), Fault> {
  let sql = r#"DELETE FROM "federation_rooms" WHERE "room_id" = $1 AND "chat_id" IS NULL"#;
  run(db, sql, vec![room.to_string().into()]).await?;

  Ok(())
}

pub async fn keep_invite<C: ConnectionTrait>(
  db: &C,
  room: RoomId,
  token: TokenId,
  issuer: &UserId,
) -> Result<(), Fault> {
  let sql = r#"INSERT INTO "federation_invites" ("room_id", "token_id", "issuer") VALUES ($1, $2, $3)"#;
  run(
    db,
    sql,
    vec![room.to_string().into(), token_name(token)?.into(), issuer.to_string().into()],
  )
  .await?;

  Ok(())
}

/// Whether this server issued the invite for `issuer`.
pub async fn issued<C: ConnectionTrait>(
  db: &C,
  room: RoomId,
  token: TokenId,
  issuer: &UserId,
) -> Result<bool, Fault> {
  let sql = r#"SELECT 1 AS "n" FROM "federation_invites"
    WHERE "room_id" = $1 AND "token_id" = $2 AND "issuer" = $3"#;
  let values = vec![room.to_string().into(), token_name(token)?.into(), issuer.to_string().into()];

  Ok(one(db, sql, values).await?.is_some())
}

fn token_name(token: TokenId) -> Result<String, Fault> {
  match serde_json::to_value(token) {
    Ok(serde_json::Value::String(name)) => Ok(name),
    _ => Err(unread("token id")),
  }
}

/// The federated room kept under a number, where it is one.
pub async fn room_of<C: ConnectionTrait>(db: &C, chat: i64) -> Result<Option<RoomId>, Fault> {
  let sql = r#"SELECT "room_id" FROM "federation_rooms" WHERE "chat_id" = $1"#;
  let row = one(db, sql, vec![chat.into()]).await?;

  row
    .map(|row| row.try_get::<String>("", "room_id")?.parse().map_err(|_| unread("room id")))
    .transpose()
}

/// The number a federated room is kept under, where it has one.
pub async fn chat_of<C: ConnectionTrait>(db: &C, room: RoomId) -> Result<Option<i64>, Fault> {
  let sql = r#"SELECT "chat_id" FROM "federation_rooms" WHERE "room_id" = $1"#;
  let row = one(db, sql, vec![room.to_string().into()]).await?;

  Ok(row.map(|row| row.try_get::<Option<i64>>("", "chat_id")).transpose()?.flatten())
}

/// The message each of a room's events is kept as.
pub async fn mapped<C: ConnectionTrait>(db: &C, room: RoomId) -> Result<BTreeMap<EventId, i64>, Fault> {
  let sql = r#"SELECT "event_id", "message_id" FROM "federation_messages" WHERE "room_id" = $1"#;
  let rows = all(db, sql, vec![room.to_string().into()]).await?;

  rows
    .into_iter()
    .map(|row| {
      let event = row.try_get::<String>("", "event_id")?.parse().map_err(|_| unread("event id"))?;

      Ok((event, row.try_get::<i64>("", "message_id")?))
    })
    .collect()
}

/// The events a message was written as, in the order they were.
pub async fn events_of<C: ConnectionTrait>(db: &C, chat: i64, message: i64) -> Result<Vec<EventId>, Fault> {
  let sql = r#"SELECT "event_id" FROM "federation_messages" WHERE "chat_id" = $1 AND "message_id" = $2
    ORDER BY "rowid""#;
  let rows = all(db, sql, vec![chat.into(), message.into()]).await?;

  rows
    .into_iter()
    .map(|row| row.try_get::<String>("", "event_id")?.parse().map_err(|_| unread("event id")))
    .collect()
}

/// The event's message from now on: whether no other held it before.
pub async fn claim<C: ConnectionTrait>(
  db: &C,
  room: RoomId,
  event: EventId,
  chat: i64,
  message: i64,
) -> Result<bool, Fault> {
  let sql = r#"INSERT INTO "federation_messages" ("room_id", "event_id", "chat_id", "message_id")
    VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING"#;
  let values: Vec<Value> =
    vec![room.to_string().into(), event.to_string().into(), chat.into(), message.into()];

  Ok(run(db, sql, values).await? > 0)
}

/// An event whose message was not kept after all.
pub async fn unclaim<C: ConnectionTrait>(db: &C, room: RoomId, event: EventId) -> Result<(), Fault> {
  let sql = r#"DELETE FROM "federation_messages" WHERE "room_id" = $1 AND "event_id" = $2"#;
  run(db, sql, vec![room.to_string().into(), event.to_string().into()]).await?;

  Ok(())
}

pub async fn epoch_keys<C: ConnectionTrait>(
  db: &C,
  room: RoomId,
) -> Result<BTreeMap<EventId, RoomKey>, Fault> {
  let sql = r#"SELECT "epoch_id", "key" FROM "federation_epochs" WHERE "room_id" = $1"#;
  let rows = all(db, sql, vec![room.to_string().into()]).await?;

  rows
    .into_iter()
    .map(|row| {
      let epoch = row.try_get::<String>("", "epoch_id")?.parse().map_err(|_| unread("epoch id"))?;
      let key = row.try_get::<Vec<u8>>("", "key")?.try_into().map_err(|_| unread("epoch key"))?;

      Ok((epoch, RoomKey(key)))
    })
    .collect()
}

pub async fn keep_epoch<C: ConnectionTrait>(
  db: &C,
  room: RoomId,
  epoch: EventId,
  key: &RoomKey,
) -> Result<(), Fault> {
  let sql = r#"INSERT INTO "federation_epochs" ("room_id", "epoch_id", "key") VALUES ($1, $2, $3)
    ON CONFLICT DO NOTHING"#;
  let values: Vec<Value> = vec![room.to_string().into(), epoch.to_string().into(), key.0.to_vec().into()];
  run(db, sql, values).await?;

  Ok(())
}
