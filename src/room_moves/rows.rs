//! A moved room's rows in the receiver's own database (docs/receiver.md, 「A room given another number」): every row of
//! the old room becomes the new one's in one write, a message both rooms hold standing once. Which tables hold a room
//! is read off the schema, as the removal reads it; what a table is beside its `chat_id` (a message's number, a
//! session's name, a file's path) is declared here, and the tests fail on a column that names one undeclared.

use std::collections::HashSet;

use sea_orm::{ConnectionTrait, DatabaseConnection, TransactionTrait, Value};

use bmo_chat_client::{NumberSpan, RoomMove};
use serde::Serialize;

use super::files::Linked;
use crate::receiver::rows::stands_after;
use crate::room_record::setting::{self, RoomList};
use crate::{Fault, all, now_ms, one, run};

/// The columns holding a message's number in a room its row names, by their table: each takes the number that
/// message carries in the new room.
pub const MESSAGE_COLUMNS: &[(&str, &str)] = &[
  ("chat_reads", "last_read_message_id"),
  ("collected_items", "message_id"),
  ("federation_messages", "message_id"),
  ("message_file_asks", "message_id"),
  ("message_metadata", "message_id"),
  ("message_reactions", "message_id"),
  ("message_read_counts", "message_id"),
  ("message_undelivered", "message_id"),
  ("people_reads", "message_id"),
  ("random_draws", "message_id"),
  ("room_deliveries", "message_id"),
  ("say_relays", "reply_to"),
];

/// The columns holding the path of a file that stands in a room's folder.
pub const PATH_COLUMNS: &[(&str, &str)] =
  &[("messages", "image_path"), ("collected_items", "stored_path"), ("avatars", "path")];

/// The columns naming an agent's session, whose name ends in the room it answers where it is one room's alone.
pub const SESSION_COLUMNS: &[(&str, &str)] = &[
  ("bmo_session_rooms", "session_id"),
  ("instruction_rounds", "session"),
  ("instructions", "session"),
];

/// The tables of which a room's row is one of two opposites: a room standing in either says what the new room's word
/// on it is, whichever the new one held.
const OPPOSITES: [&str; 2] = ["allowed_chats", "denied_chats"];

/// Every column of a kept message beside its room and number, with what a message both rooms hold takes: the old
/// room's word or the new one's. `o` is the old room's row and `n` the new one's copy of it, and `own` is whether the
/// message is this side's own (an agent's, or one typed in the console), whose sender and words the old row alone
/// knows as they were said, the copy holding them as the platform shows them.
pub const MERGED: &[(&str, &str)] = &[
  (
    "sender_id",
    "CASE WHEN {own} THEN o.sender_id ELSE COALESCE(n.sender_id, o.sender_id) END",
  ),
  (
    "sender_name",
    "CASE WHEN {own} THEN o.sender_name ELSE COALESCE(n.sender_name, o.sender_name) END",
  ),
  ("sent_at", "COALESCE(n.sent_at, o.sent_at)"),
  ("text", "CASE WHEN {own} THEN o.text ELSE COALESCE(n.text, o.text) END"),
  ("image_path", "COALESCE(o.image_path, n.image_path)"),
  (
    "image_state",
    "CASE WHEN o.image_path IS NOT NULL THEN o.image_state ELSE COALESCE(n.image_state, o.image_state) END",
  ),
  ("reply_to_message_id", "COALESCE(n.reply_to_message_id, o.reply_to_message_id)"),
  ("quoted_passage", "COALESCE(n.quoted_passage, o.quoted_passage)"),
  ("caption", "CASE WHEN {own} THEN o.caption ELSE COALESCE(n.caption, o.caption) END"),
  ("answer_seconds", "COALESCE(o.answer_seconds, n.answer_seconds)"),
  ("round", "COALESCE(o.round, n.round)"),
  ("album", "COALESCE(n.album, o.album)"),
  ("via", "CASE WHEN {own} THEN o.via ELSE COALESCE(n.via, o.via) END"),
  ("agent_name", "COALESCE(o.agent_name, n.agent_name)"),
  ("voice", "CASE WHEN {own} THEN o.voice ELSE COALESCE(n.voice, o.voice) END"),
  ("kind", "COALESCE(o.kind, n.kind)"),
  ("edited_at", "GREATEST(o.edited_at, n.edited_at)"),
  ("deleted_at", "COALESCE(o.deleted_at, n.deleted_at)"),
  ("pinned_at", "COALESCE(o.pinned_at, n.pinned_at)"),
  ("forwarded_room", "COALESCE(o.forwarded_room, n.forwarded_room)"),
  ("forwarded_message", "COALESCE(o.forwarded_message, n.forwarded_message)"),
  ("forwarded_name", "COALESCE(o.forwarded_name, n.forwarded_name)"),
  ("transcript", "COALESCE(o.transcript, n.transcript)"),
  ("voice_seconds", "COALESCE(o.voice_seconds, n.voice_seconds)"),
  ("voice_state", "COALESCE(o.voice_state, n.voice_state)"),
  ("file_state", "COALESCE(o.file_state, n.file_state)"),
  ("situation", "COALESCE(o.situation, n.situation)"),
  ("situation_changed", "COALESCE(o.situation_changed, n.situation_changed)"),
  ("line", "COALESCE(o.line, n.line)"),
  ("place", "COALESCE(n.place, o.place)"),
  ("heard_speaker", "COALESCE(o.heard_speaker, n.heard_speaker)"),
  ("live", "COALESCE(o.live, n.live)"),
  ("heard_unknown", "COALESCE(o.heard_unknown, n.heard_unknown)"),
  (
    "reader_account",
    "COALESCE(n.reader_account, o.reader_account, CASE WHEN o.via = $3 THEN (SELECT MAX(r.reader_account)
       FROM messages r WHERE r.chat_id = $2 AND r.via = $3) END)",
  ),
];

/// The columns of a kept message the merge leaves as the old room's row has them: what the move itself sets, and the
/// row's own number, by which the room's note says how far it has read.
pub const KEPT: &[&str] = &["chat_id", "message_id", "rowid"];

// What the moves keep of themselves, which no move takes along.
const OWN: [&str; 3] = ["room_moves", "room_move_messages", "room_move_rows"];

/// What one room's move came to, in messages: what each room held before, how many of the old room's stood in the new
/// one already, and what the new room holds now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Merged {
  pub old: i64,
  pub new: i64,
  pub twice: i64,
  pub now: i64,
}

// A number the chat service knew in the old room, as it reads in the new one, as a SQL expression.
fn renumbered(column: &str, numbers: &[NumberSpan]) -> String {
  let spans = numbers.iter().fold(String::new(), |spans, span| {
    let NumberSpan { first, last, add } = span;

    format!("{spans} WHEN {column} BETWEEN ({first}) AND ({last}) THEN {column} + ({add})")
  });

  if spans.is_empty() {
    column.to_owned()
  } else {
    format!("CASE{spans} ELSE {column} END")
  }
}

// The number a message named by a column carries in the new room.
fn carried(column: &str) -> String {
  format!(
    "COALESCE((SELECT c.to_message FROM room_move_messages c WHERE c.from_room = $1 AND c.from_message = {column}),
       {column})"
  )
}

async fn counted<C: ConnectionTrait>(conn: &C, sql: &str, values: Vec<Value>) -> Result<i64, Fault> {
  let row = one(conn, sql, values).await?;

  Ok(row.map(|row| row.try_get::<i64>("", "n")).transpose()?.unwrap_or(0))
}

async fn messages_of<C: ConnectionTrait>(conn: &C, room: i64) -> Result<i64, Fault> {
  let sql = r#"SELECT COUNT(*) AS "n" FROM "messages" WHERE "chat_id" = $1"#;

  counted(conn, sql, vec![room.into()]).await
}

/// A table as the move reads it: its name, the columns its rows are written by, in order, and whether its `rowid` is a
/// number of the row's own, which the move leaves as it is, rather than its room's.
pub struct Table {
  pub name: String,
  pub columns: Vec<String>,
  pub numbered: bool,
}

impl Table {
  /// Whether the table's rows name a room in the column the receiver names one in.
  pub fn of_a_room(&self) -> bool {
    self.columns.iter().any(|column| column == "chat_id")
  }

  // The columns as a statement names them.
  fn listed(&self) -> String {
    self
      .columns
      .iter()
      .map(|column| format!(r#""{column}""#))
      .collect::<Vec<_>>()
      .join(", ")
  }
}

/// Every table, the migrator's own and what the moves themselves keep apart.
pub async fn tables<C: ConnectionTrait>(conn: &C) -> Result<Vec<Table>, Fault> {
  let rows = all(
    conn,
    r#"SELECT CAST(c.table_name AS TEXT) AS "t", CAST(c.column_name AS TEXT) AS "c",
         CAST(c.generation_expression AS TEXT) AS "g"
       FROM information_schema.columns c
       JOIN information_schema.tables b ON b.table_schema = c.table_schema AND b.table_name = c.table_name
       WHERE c.table_schema = current_schema() AND b.table_type = 'BASE TABLE'
       ORDER BY c.table_name, c.ordinal_position"#,
    vec![],
  )
  .await?;
  let mut tables: Vec<Table> = vec![];

  for row in rows {
    let (name, column): (String, String) = (row.try_get("", "t")?, row.try_get("", "c")?);
    let made: Option<String> = row.try_get("", "g")?;

    if tables.last().is_none_or(|table| table.name != name) {
      tables.push(Table {
        name,
        columns: vec![],
        numbered: false,
      });
    }

    let Some(table) = tables.last_mut() else { continue };

    table.numbered |= column == "rowid" && made.as_deref().is_none_or(|made| made == "id");

    if made.is_none() {
      table.columns.push(column);
    }
  }

  tables.retain(|table| !OWN.contains(&table.name.as_str()));

  Ok(tables)
}

// The columns a table's rows are told apart by.
async fn key_of<C: ConnectionTrait>(conn: &C, table: &str) -> Result<Vec<String>, Fault> {
  all(
    conn,
    r#"SELECT CAST(a.attname AS TEXT) AS "c" FROM pg_index i
       JOIN pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = ANY(i.indkey)
       WHERE i.indrelid = to_regclass(quote_ident($1)) AND i.indisprimary"#,
    vec![table.into()],
  )
  .await?
  .iter()
  .map(|row| row.try_get::<String>("", "c").map_err(Fault::from))
  .collect()
}

fn declared(columns: &[(&'static str, &'static str)], table: &str) -> Vec<&'static str> {
  columns.iter().filter(|(of, _)| *of == table).map(|(_, column)| *column).collect()
}

async fn back_up<C: ConnectionTrait>(
  conn: &C,
  table: &str,
  condition: &str,
  values: Vec<Value>,
) -> Result<(), Fault> {
  let sql = format!(
    r#"INSERT INTO "room_move_rows" ("from_room", "of_table", "held")
       SELECT $1, '{table}', to_jsonb(t) FROM "{table}" t WHERE {condition}"#
  );

  run(conn, &sql, values).await.map(drop)
}

/// The old room's rows made the new one's, in one write, every row of either as it stood kept beside them first. The
/// files were linked into the new room's folders before, so no row names a path that does not stand.
pub async fn merge(db: &DatabaseConnection, moved: &RoomMove, files: &[Linked]) -> Result<Merged, Fault> {
  let (from, to) = (moved.from_room_id, moved.to_room_id);
  let tables = tables(db).await?;
  let tx = db.begin().await.map_err(Fault::from)?;

  // Nothing is said in either room while its rows move: what is handed over meanwhile waits for the write.
  tx.execute_unprepared(
    r#"LOCK TABLE "messages", "room_deliveries", "message_metadata", "message_number_marks" IN SHARE ROW EXCLUSIVE MODE"#,
  )
  .await
  .map_err(Fault::from)?;

  let (old, new) = (messages_of(&tx, from).await?, messages_of(&tx, to).await?);

  run(&tx, r#"DELETE FROM "room_move_rows" WHERE "from_room" = $1"#, vec![from.into()]).await?;
  run(&tx, r#"DELETE FROM "room_move_messages" WHERE "from_room" = $1"#, vec![from.into()]).await?;

  for table in tables.iter().filter(|table| table.of_a_room()) {
    back_up(&tx, &table.name, "t.chat_id IN ($1, $2)", vec![from.into(), to.into()]).await?;
  }

  back_up(
    &tx,
    "messages",
    "t.forwarded_room = $1 AND t.chat_id NOT IN ($1, $2)",
    vec![from.into(), to.into()],
  )
  .await?;
  back_up(
    &tx,
    "avatars",
    "t.kind = 'room' AND t.subject_id IN ($1, $2)",
    vec![from.into(), to.into()],
  )
  .await?;

  number(&tx, moved).await?;
  paths(&tx, files).await?;
  messages(&tx, moved).await?;

  opposites(&tx, from, to).await?;

  for table in tables.iter().filter(|table| table.name != "messages" && table.of_a_room()) {
    rest(&tx, moved, table).await?;
  }

  run(
    &tx,
    &format!(
      r#"UPDATE "messages" SET "forwarded_room" = $2, "forwarded_message" = {}
         WHERE "forwarded_room" = $1"#,
      carried(r#""forwarded_message""#)
    ),
    vec![from.into(), to.into()],
  )
  .await?;
  picture(&tx, from, to).await?;
  settings(&tx, from, to).await?;

  let now = messages_of(&tx, to).await?;

  run(
    &tx,
    r#"UPDATE "room_moves" SET "moved_at" = $2, "stopped" = NULL WHERE "from_room" = $1"#,
    vec![from.into(), now_ms().into()],
  )
  .await?;
  tx.commit().await.map_err(Fault::from)?;

  Ok(Merged {
    old,
    new,
    twice: old + new - now,
    now,
  })
}

// The number each message of the old room carries in the new one: one the chat service handed over by how its numbers
// read there, one this side kept by the number its copy on the service has, and one no copy of stands there its own,
// or a free one where the new room gave that number to another message.
async fn number<C: ConnectionTrait>(tx: &C, moved: &RoomMove) -> Result<(), Fault> {
  let (from, to) = (moved.from_room_id, moved.to_room_id);
  let sql = format!(
    r#"INSERT INTO "room_move_messages" ("from_room", "from_message", "to_message")
       SELECT $1, m.message_id, CASE WHEN m.via = $2 THEN {own} ELSE COALESCE(
           (SELECT {copy} FROM room_deliveries d WHERE d.chat_id = $1 AND d.message_id = m.message_id AND d.provider = $2
              AND d.provider_message_id IS NOT NULL ORDER BY d.id LIMIT 1), m.message_id) END
       FROM messages m WHERE m.chat_id = $1"#,
    own = renumbered("m.message_id", &moved.numbers),
    copy = renumbered("d.provider_message_id", &moved.numbers),
  );

  run(tx, &sql, vec![from.into(), moved.via.clone().into()]).await?;

  // The numbers no message of either room has held, counted down from the lowest of them.
  run(
    tx,
    r#"WITH floor AS (
         SELECT LEAST(0, MIN(m.message_id), (SELECT MIN(k.lowest) FROM message_number_marks k WHERE k.chat_id IN ($1, $2)),
           (SELECT MIN(c.to_message) FROM room_move_messages c WHERE c.from_room = $1)) AS lowest
         FROM messages m WHERE m.chat_id IN ($1, $2)
       ), met AS (
         SELECT m.message_id, ROW_NUMBER() OVER (ORDER BY m.sent_at, m.rowid) AS place FROM messages m
         WHERE m.chat_id = $1 AND m.via IS DISTINCT FROM $3
           AND NOT EXISTS (SELECT 1 FROM room_deliveries d WHERE d.chat_id = $1 AND d.message_id = m.message_id
             AND d.provider = $3 AND d.provider_message_id IS NOT NULL)
           AND (EXISTS (SELECT 1 FROM messages n WHERE n.chat_id = $2 AND n.message_id = m.message_id)
             OR EXISTS (SELECT 1 FROM room_move_messages c WHERE c.from_room = $1 AND c.to_message = m.message_id
               AND c.from_message <> m.message_id))
       )
       UPDATE room_move_messages c SET to_message = floor.lowest - met.place FROM met, floor
       WHERE c.from_room = $1 AND c.from_message = met.message_id"#,
    vec![from.into(), to.into(), moved.via.clone().into()],
  )
  .await
  .map(drop)
}

// Each linked file's path in the rows, the new room's in place of the old one's.
async fn paths<C: ConnectionTrait>(tx: &C, files: &[Linked]) -> Result<(), Fault> {
  if files.is_empty() {
    return Ok(());
  }

  let pairs = serde_json::Value::from(
    files
      .iter()
      .map(|file| serde_json::json!({ "was": file.was.to_string_lossy(), "is": file.is.to_string_lossy() }))
      .collect::<Vec<_>>(),
  )
  .to_string();

  for (table, column) in PATH_COLUMNS {
    let sql = format!(
      r#"UPDATE "{table}" t SET "{column}" = f."is"
         FROM jsonb_to_recordset(CAST($1 AS jsonb)) AS f("was" text, "is" text) WHERE t."{column}" = f."was""#
    );

    run(tx, &sql, vec![pairs.clone().into()]).await?;
  }

  Ok(())
}

// The old room's messages made the new one's: each takes what its copy there knows beyond it, and the copy goes.
async fn messages<C: ConnectionTrait>(tx: &C, moved: &RoomMove) -> Result<(), Fault> {
  let (from, to, via) = (moved.from_room_id, moved.to_room_id, moved.via.clone());

  // Two of the old room's messages that are one on the chat service: the one said here stands, or the first kept.
  run(
    tx,
    r#"DELETE FROM messages m USING room_move_messages c, (
         SELECT DISTINCT ON (c.to_message) c.to_message, c.from_message FROM room_move_messages c
         JOIN messages m ON m.chat_id = c.from_room AND m.message_id = c.from_message WHERE c.from_room = $1
         ORDER BY c.to_message, (m.agent_name IS NULL), (m.via = $2), m.rowid
       ) stands
       WHERE c.from_room = $1 AND m.chat_id = $1 AND m.message_id = c.from_message
         AND stands.to_message = c.to_message AND stands.from_message <> c.from_message"#,
    vec![from.into(), via.clone().into()],
  )
  .await?;

  // A message this side sent in several parts stands on the chat service as several, each a copy of the one kept.
  let parts = format!(
    r#"SELECT {copy} AS part, c.to_message FROM room_deliveries d
       JOIN room_move_messages c ON c.from_room = $1 AND c.from_message = d.message_id
       WHERE d.chat_id = $1 AND d.provider = $3 AND d.provider_message_id IS NOT NULL AND {copy} <> c.to_message
         AND NOT EXISTS (SELECT 1 FROM room_move_messages o WHERE o.from_room = $1 AND o.to_message = {copy})"#,
    copy = renumbered("d.provider_message_id", &moved.numbers),
  );

  run(
    tx,
    &format!(
      r#"UPDATE messages n SET reply_to_message_id = p.to_message FROM ({parts}) p
         WHERE n.chat_id = $2 AND n.reply_to_message_id = p.part"#
    ),
    vec![from.into(), to.into(), via.clone().into()],
  )
  .await?;
  run(
    tx,
    &format!("DELETE FROM messages n USING ({parts}) p WHERE n.chat_id = $2 AND n.message_id = p.part"),
    vec![from.into(), to.into(), via.clone().into()],
  )
  .await?;

  let own = "(o.agent_name IS NOT NULL OR o.via IS DISTINCT FROM $3)";
  let merged: Vec<String> = MERGED.iter().map(|(_, said)| said.replace("{own}", own)).collect();
  let names: Vec<String> = MERGED.iter().map(|(column, _)| format!(r#""{column}""#)).collect();

  // A reply is the new room's where the new room says one, and the old room's own numbered as the new one's otherwise.
  run(
    tx,
    &format!(
      r#"UPDATE "messages" SET "reply_to_message_id" = {} WHERE "chat_id" = $1 AND "reply_to_message_id" IS NOT NULL"#,
      carried(r#""reply_to_message_id""#)
    ),
    vec![from.into()],
  )
  .await?;
  run(
    tx,
    &format!(
      r#"UPDATE "messages" t SET ({}) = (
           SELECT {} FROM messages o LEFT JOIN messages n ON n.chat_id = $2 AND n.message_id = (
             SELECT c.to_message FROM room_move_messages c WHERE c.from_room = $1 AND c.from_message = o.message_id)
           WHERE o.chat_id = $1 AND o.message_id = t.message_id)
         WHERE t.chat_id = $1"#,
      names.join(", "),
      merged.join(", ")
    ),
    vec![from.into(), to.into(), via.into()],
  )
  .await?;
  run(
    tx,
    r#"DELETE FROM messages n USING room_move_messages c
       WHERE c.from_room = $1 AND n.chat_id = $2 AND n.message_id = c.to_message"#,
    vec![from.into(), to.into()],
  )
  .await?;
  run(
    tx,
    r#"UPDATE messages m SET chat_id = $2, message_id = c.to_message FROM room_move_messages c
       WHERE c.from_room = $1 AND m.chat_id = $1 AND m.message_id = c.from_message"#,
    vec![from.into(), to.into()],
  )
  .await
  .map(drop)
}

// The old room's word on what one of two opposite tables says stands where it said one: the new room's own goes first.
async fn opposites<C: ConnectionTrait>(tx: &C, from: i64, to: i64) -> Result<(), Fault> {
  let says = OPPOSITES
    .map(|of| format!(r#"EXISTS (SELECT 1 FROM "{of}" WHERE "chat_id" = $1)"#))
    .join(" OR ");
  let said = one(tx, &format!(r#"SELECT 1 AS "one" WHERE {says}"#), vec![from.into()]).await?;

  if said.is_some() {
    for table in OPPOSITES {
      run(tx, &format!(r#"DELETE FROM "{table}" WHERE "chat_id" = $1"#), vec![to.into()]).await?;
    }
  }

  Ok(())
}

// One more table's rows made the new room's. A row the new room holds under the same key gives way where it is the
// room's own word (who answers there, its title, its switches), since the old room is the one people set; a row of a
// message both rooms hold stands as the new room has it.
async fn rest<C: ConnectionTrait>(tx: &C, moved: &RoomMove, of: &Table) -> Result<(), Fault> {
  let (from, to) = (moved.from_room_id, moved.to_room_id);
  let table = of.name.as_str();

  match table {
    "message_number_marks" => {
      run(
        tx,
        r#"UPDATE message_number_marks n SET lowest = LEAST(n.lowest, o.lowest), highest = GREATEST(n.highest, o.highest)
           FROM message_number_marks o WHERE n.chat_id = $2 AND o.chat_id = $1"#,
        vec![from.into(), to.into()],
      )
      .await?;
    }
    "chat_reads" => {
      // How far the room was read is the later of the two, as a read position counts lines; the messages are the new
      // room's already.
      run(
        tx,
        &format!(
          r#"DELETE FROM chat_reads r USING chat_reads o, chat_reads n
             WHERE o.chat_id = $1 AND n.chat_id = $2 AND r.chat_id = CASE WHEN EXISTS
               (SELECT 1 FROM messages nm WHERE nm.chat_id = $2 AND nm.message_id = n.last_read_message_id
                  AND NOT EXISTS (SELECT 1 FROM messages om WHERE om.chat_id = $2 AND om.message_id = {}
                    AND NOT {}))
               THEN $1 ELSE $2 END"#,
          carried("o.last_read_message_id"),
          stands_after("nm", "om")
        ),
        vec![from.into(), to.into()],
      )
      .await?;
    }
    _ => {}
  }

  let numbers = declared(MESSAGE_COLUMNS, table);
  let key = key_of(tx, table).await?;
  let of_a_message = key.iter().any(|column| numbers.contains(&column.as_str()));
  let sessions = declared(SESSION_COLUMNS, table);
  let names = of.listed();

  tx.execute_unprepared(&format!(
    r#"DROP TABLE IF EXISTS pg_temp.room_moving; CREATE TEMP TABLE room_moving ON COMMIT DROP AS SELECT {names} FROM "{table}" WHERE "chat_id" = {from}; DELETE FROM "{table}" WHERE "chat_id" = {from}"#
  ))
  .await
  .map_err(Fault::from)?;

  let mut set = vec!["chat_id = $2".to_owned()];

  set.extend(numbers.iter().map(|column| format!("{column} = {}", carried(column))));
  set.extend(sessions.iter().map(|column| format!("{column} = {}", session_of(column))));

  if table == "room_deliveries" {
    set.push(format!(
      "provider_message_id = CASE WHEN provider = $3 THEN {} ELSE provider_message_id END",
      renumbered("provider_message_id", &moved.numbers)
    ));
  }

  // Every value is named, so each statement binds the same three whichever it reads.
  run(
    tx,
    &format!(
      "UPDATE room_moving SET {} WHERE $1 = CAST($1 AS bigint) AND $3 = CAST($3 AS text)",
      set.join(", ")
    ),
    vec![from.into(), to.into(), moved.via.clone().into()],
  )
  .await?;

  if !of_a_message && !key.is_empty() && !key.iter().any(|column| column == "id") {
    let same: Vec<String> = key.iter().map(|column| format!(r#"t."{column}" = s."{column}""#)).collect();

    tx.execute_unprepared(&format!(
      r#"DELETE FROM "{table}" t USING room_moving s WHERE {}"#,
      same.join(" AND ")
    ))
    .await
    .map_err(Fault::from)?;
  }

  tx.execute_unprepared(&format!(
    r#"INSERT INTO "{table}" ({names}) OVERRIDING SYSTEM VALUE SELECT {names} FROM room_moving ON CONFLICT DO NOTHING; DROP TABLE room_moving"#
  ))
  .await
  .map_err(Fault::from)
  .map(drop)
}

// A session's name with the new room at its end where it is the old room's own.
fn session_of(column: &str) -> String {
  format!(
    "CASE WHEN {column} LIKE '%@' || CAST($1 AS bigint) THEN LEFT({column}, -LENGTH('@' || CAST($1 AS bigint)))
       || '@' || CAST($2 AS bigint) ELSE {column} END"
  )
}

// The picture the old room wore, where the new one wears none.
async fn picture<C: ConnectionTrait>(tx: &C, from: i64, to: i64) -> Result<(), Fault> {
  run(
    tx,
    r#"UPDATE avatars SET subject_id = $2 WHERE kind = 'room' AND subject_id = $1
       AND NOT EXISTS (SELECT 1 FROM avatars n WHERE n.kind = 'room' AND n.subject_id = $2)"#,
    vec![from.into(), to.into()],
  )
  .await?;
  run(tx, "DELETE FROM avatars WHERE kind = 'room' AND subject_id = $1", vec![from.into()])
    .await
    .map(drop)
}

/// A setting's key as the new room's, where the key names the old room: a declared kind of setting by its own shape,
/// an agent's transcript of the room, and what is kept of a session that is the room's own. A key holding the number
/// otherwise names a person.
pub fn key_moved(key: &str, from: i64, to: i64) -> Option<String> {
  if let Some(kind) = setting::declared().find(|kind| kind.matches(key, from)) {
    return Some(kind.moved(key, to));
  }

  let room = from.to_string();

  if let Some(head) = key.strip_suffix(&format!("@{room}")).filter(|head| head.contains(':')) {
    return Some(format!("{head}@{to}"));
  }

  let head = key.strip_suffix(&room)?;

  head.ends_with(crate::chat::cache::TRANSCRIPT).then(|| format!("{head}{to}"))
}

async fn settings<C: ConnectionTrait>(tx: &C, from: i64, to: i64) -> Result<(), Fault> {
  let held = all(
    tx,
    r#"SELECT "key", "value" FROM "settings" WHERE "key" LIKE $1 ORDER BY "key""#,
    vec![format!("%{from}%").into()],
  )
  .await?;

  for row in held {
    let key: String = row.try_get("", "key")?;
    let Some(now) = key_moved(&key, from, to) else { continue };
    let both = vec![from.into(), key.clone().into(), now.clone().into()];

    back_up(tx, "settings", r#"$1 = CAST($1 AS bigint) AND t."key" IN ($2, $3)"#, both).await?;
    run(tx, r#"DELETE FROM "settings" WHERE "key" = $1"#, vec![now.clone().into()]).await?;
    run(tx, r#"UPDATE "settings" SET "key" = $2 WHERE "key" = $1"#, vec![key.into(), now.into()]).await?;
  }

  // A setting whose value names a session of the room's own, as the route an agent last answered on does.
  let (named, name) = (format!("@{from}\""), format!("@{to}\""));
  let held = all(
    tx,
    r#"SELECT "key", "value" FROM "settings" WHERE "value" LIKE $1 ORDER BY "key""#,
    vec![format!("%{named}%").into()],
  )
  .await?;

  for row in held {
    let (key, value): (String, String) = (row.try_get("", "key")?, row.try_get("", "value")?);

    back_up(
      tx,
      "settings",
      r#"$1 = CAST($1 AS bigint) AND t."key" = $2"#,
      vec![from.into(), key.clone().into()],
    )
    .await?;
    run(
      tx,
      r#"UPDATE "settings" SET "value" = $2 WHERE "key" = $1"#,
      vec![key.into(), value.replace(&named, &name).into()],
    )
    .await?;
  }

  for list in setting::listed() {
    let held = one(tx, r#"SELECT "value" FROM "settings" WHERE "key" = $1"#, vec![list.key.into()]).await?;
    let Some(value) = held.map(|row| row.try_get::<String>("", "value")).transpose()? else {
      continue;
    };
    let rooms = RoomList::rooms(&value);

    if !rooms.contains(&from) {
      continue;
    }

    // The old room's place is the new one's, and the new room named twice stands once, at its first place.
    let mut seen = HashSet::new();
    let moved: Vec<i64> = rooms
      .into_iter()
      .map(|room| if room == from { to } else { room })
      .filter(|room| seen.insert(*room))
      .collect();

    back_up(
      tx,
      "settings",
      r#"$1 = CAST($1 AS bigint) AND t."key" = $2"#,
      vec![from.into(), list.key.into()],
    )
    .await?;
    run(
      tx,
      r#"UPDATE "settings" SET "value" = $2 WHERE "key" = $1"#,
      vec![list.key.into(), RoomList::value(&moved).into()],
    )
    .await?;
  }

  Ok(())
}

// The tables a room that holds nothing else may have a row in: what it is called, and the picture it wears.
const NAMED: [(&str, &str); 2] =
  [("chat_titles", "t.chat_id = $1"), ("avatars", "t.kind = 'room' AND t.subject_id = $1")];

/// Whether the receiver holds nothing of the room but what it is called and the picture it wears: no message, no word
/// people set there and no setting naming it.
pub async fn bare(db: &DatabaseConnection, room: i64) -> Result<bool, Fault> {
  if set_for(db, room).await? {
    return Ok(false);
  }

  let mut holds = vec![r#"EXISTS (SELECT 1 FROM "messages" WHERE "forwarded_room" = $1)"#.to_owned()];

  for table in tables(db).await?.iter().filter(|table| table.of_a_room()) {
    if NAMED.iter().all(|(name, _)| *name != table.name) {
      holds.push(format!(r#"EXISTS (SELECT 1 FROM "{}" WHERE "chat_id" = $1)"#, table.name));
    }
  }

  let sql = format!(
    r#"SELECT 1 AS "one" FROM (SELECT CAST($1 AS bigint)) AS room WHERE {}"#,
    holds.join(" OR ")
  );

  Ok(one(db, &sql, vec![room.into()]).await?.is_none())
}

// Whether a setting is the room's own, as `settings` moves them: by its key, by a session it names or by a list the room
// stands in. A number that only stands in words a setting keeps names no setting of the room's.
async fn set_for(db: &DatabaseConnection, room: i64) -> Result<bool, Fault> {
  let held = all(
    db,
    r#"SELECT "key", "value" FROM "settings" WHERE "key" LIKE $1 OR "value" LIKE $1"#,
    vec![format!("%{room}%").into()],
  )
  .await?;

  for row in held {
    let (key, value): (String, String) = (row.try_get("", "key")?, row.try_get("", "value")?);
    let listed = setting::listed().any(|list| list.key == key) && RoomList::rooms(&value).contains(&room);

    if listed || key_moved(&key, room, 0).is_some() || value.contains(&format!("@{room}\"")) {
      return Ok(true);
    }
  }

  Ok(false)
}

/// A bare room let go: what it was called is kept beside the move, and nothing of the new room is read or written.
pub async fn let_go(db: &DatabaseConnection, from: i64) -> Result<(), Fault> {
  let tx = db.begin().await.map_err(Fault::from)?;

  run(&tx, r#"DELETE FROM "room_move_rows" WHERE "from_room" = $1"#, vec![from.into()]).await?;

  for (table, condition) in NAMED {
    back_up(&tx, table, condition, vec![from.into()]).await?;
    run(&tx, &format!(r#"DELETE FROM "{table}" t WHERE {condition}"#), vec![from.into()]).await?;
  }

  run(
    &tx,
    r#"UPDATE "room_moves" SET "moved_at" = $2, "stopped" = NULL, "bare" = TRUE WHERE "from_room" = $1"#,
    vec![from.into(), now_ms().into()],
  )
  .await?;
  tx.commit().await.map_err(Fault::from)
}

/// A bare room put back beside the room it led to, which the move never wrote in. `followed` is as `restore` takes it.
pub async fn put_back(db: &DatabaseConnection, from: i64, followed: &str) -> Result<(), Fault> {
  let tx = db.begin().await.map_err(Fault::from)?;

  for table in tables(&tx)
    .await?
    .iter()
    .filter(|table| NAMED.iter().any(|(name, _)| *name == table.name))
  {
    back_in(&tx, table, from).await?;
  }

  undone(&tx, from, followed).await?;
  tx.commit().await.map_err(Fault::from)
}

// The rows a move kept of one table put in again.
async fn back_in<C: ConnectionTrait>(conn: &C, table: &Table, from: i64) -> Result<(), Fault> {
  let (name, names) = (&table.name, table.listed());
  let read: Vec<String> = table.columns.iter().map(|column| format!(r#"r."{column}""#)).collect();

  run(
    conn,
    &format!(
      r#"INSERT INTO "{name}" ({names}) OVERRIDING SYSTEM VALUE
         SELECT {} FROM "room_move_rows" k, jsonb_populate_record(NULL::"{name}", k."held") r
         WHERE k."from_room" = $1 AND k."of_table" = '{name}' ORDER BY k."id" ON CONFLICT DO NOTHING"#,
      read.join(", ")
    ),
    vec![from.into()],
  )
  .await
  .map(drop)
}

async fn undone<C: ConnectionTrait>(conn: &C, from: i64, followed: &str) -> Result<(), Fault> {
  run(
    conn,
    r#"UPDATE "room_moves" SET "undone_at" = $2, "followed" = $3 WHERE "from_room" = $1"#,
    vec![from.into(), now_ms().into(), followed.into()],
  )
  .await
  .map(drop)
}

/// Both rooms' rows put back as they stood before the move. What was said in the new room since stays there: a row
/// the move did not keep beside is nobody's to take back. `followed` is the units owed no word of the undoing, as the
/// move keeps them.
pub async fn restore(db: &DatabaseConnection, from: i64, to: i64, followed: &str) -> Result<(), Fault> {
  let tables = tables(db).await?;
  let tx = db.begin().await.map_err(Fault::from)?;

  for table in tables {
    let name = &table.name;

    if table.numbered {
      run(
        &tx,
        &format!(
          r#"DELETE FROM "{name}" t USING "room_move_rows" k WHERE k."from_room" = $1 AND k."of_table" = '{name}'
             AND t."rowid" = CAST(k."held"->>'rowid' AS bigint)"#
        ),
        vec![from.into()],
      )
      .await?;
    } else if table.of_a_room() {
      // A table whose rows carry no number of their own holds the room's one word, or one reaction a person.
      run(
        &tx,
        &format!(r#"DELETE FROM "{name}" WHERE "chat_id" IN ($1, $2)"#),
        vec![from.into(), to.into()],
      )
      .await?;
    } else if name == "settings" {
      settings_back(&tx, from, to).await?;
    } else if name == "avatars" {
      run(
        &tx,
        "DELETE FROM avatars WHERE kind = 'room' AND subject_id IN ($1, $2)",
        vec![from.into(), to.into()],
      )
      .await?;
    } else {
      continue;
    }

    back_in(&tx, &table, from).await?;
  }

  undone(&tx, from, followed).await?;
  tx.commit().await.map_err(Fault::from)
}

// Each setting the move wrote taken away, under the key it has now, before the ones kept are put back.
async fn settings_back<C: ConnectionTrait>(tx: &C, from: i64, to: i64) -> Result<(), Fault> {
  let kept = all(
    tx,
    r#"SELECT "held"->>'key' AS "key" FROM "room_move_rows" WHERE "from_room" = $1 AND "of_table" = 'settings'"#,
    vec![from.into()],
  )
  .await?;

  for row in kept {
    let key: String = row.try_get("", "key")?;

    for key in [key_moved(&key, from, to), Some(key)].into_iter().flatten() {
      run(tx, r#"DELETE FROM "settings" WHERE "key" = $1"#, vec![key.into()]).await?;
    }
  }

  Ok(())
}
