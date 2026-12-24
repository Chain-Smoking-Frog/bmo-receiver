//! The receiver's database as its migrations make it, from the 1.0.0 baseline, an install from before it taken
//! as it stands, the settings rows, and a statement prepared before a migration moved its table run again on the
//! same pooled connection (`docs/store.md`).

use bmo_receiver::store::migration::{
  ADDED_BY, ADDED_ROOMS, ANSWER_WATCHES, AVATAR_ROOMS, BASELINE, BEFORE, BRAIN_SIGNALS, BRIEFED_ONCE,
  FEDERATION, FOLDED_ECHOES, HEARD_SPEAKER, HELD_ROOMS, INSTRUCTION_ATTEMPTS, INSTRUCTION_LANE,
  INSTRUCTION_TABLES_DROPPED, INSTRUCTION_WHISPER, INSTRUCTION_WHISPER_DROPPED, LISTINGS, LIVE_PARTS,
  MESSAGE_CAPTION, MESSAGE_FILE_STATE, MESSAGE_PLACE, MESSAGE_READER, Migrator, NO_ROOM_TONES,
  PERSON_ACCOUNTS, QUOTED_PASSAGE, READ_COUNTS, RECORD_TABLE, RESENDS, ROOM_CONTEXTS_DROPPED, ROOM_GRANTS,
  ROOM_KEEPING, ROOM_MOVES, ROOM_MOVES_BARE, ROOM_PROGRAM_LINKS, ROOM_PROGRAMS, ROOM_SUPERVISORS_OFF,
  SESSION_NOTES_DROPPED, SUPERVISOR_PROGRAMS, UNDELIVERED, UNDELIVERED_FILES, UNKEPT_FILES, UNLISTED_ROOMS,
  VOICE_LINKS, migrate,
};
use bmo_receiver::store::{all, one, pool, settings};
use sea_orm::{ConnectionTrait, DatabaseConnection, TransactionTrait};
use sea_orm_migration::MigratorTrait;

use crate::integration::common::Scratch;
use receiver_policy::roads::ROADS;

// The tables of the schema, the migrator's own record among them.
const SCHEMA_TABLES: &str = "SELECT table_name::text FROM information_schema.tables
  WHERE table_schema = current_schema() ORDER BY table_name";

// Each index no key stands on, by name.
const INDEXES: &str = "SELECT indexname::text FROM pg_indexes
  WHERE schemaname = current_schema() AND indexname NOT LIKE '%_pkey' AND indexname NOT LIKE '%_key'
  ORDER BY indexname";

// Every table of the schema, the migrator's own record among them.
const MADE: [&str; 74] = [
  "account_keeping",
  "added_rooms",
  "agent_avatar_sets",
  "allowed_chats",
  "answer_watches",
  "avatar_rooms",
  "avatar_sets",
  "avatars",
  "bmo_rooms",
  "bmo_session_rooms",
  "brain_signals",
  "chat_listings",
  "chat_notices",
  "chat_reads",
  "chat_titles",
  "collected_items",
  "denied_chats",
  "federation_epochs",
  "federation_events",
  "federation_invites",
  "federation_media",
  "federation_messages",
  "federation_outbox",
  "federation_peers",
  "federation_rooms",
  "held_rooms",
  "holidays",
  "instruction_rounds",
  "instructions",
  "message_file_asks",
  "message_metadata",
  "message_number_marks",
  "message_reactions",
  "message_read_counts",
  "message_undelivered",
  "messages",
  "muted_members",
  "news_briefs",
  "people_names",
  "people_reads",
  "photo_chats",
  "private_rooms",
  "provider_owner_users",
  "provider_private_rooms",
  "provider_rooms",
  "provider_users",
  "random_draw_rooms",
  "random_draws",
  "reload_pending",
  "reload_sent",
  "room_accounts",
  "room_archives",
  "room_briefs",
  "room_deliveries",
  "room_grants",
  "room_keeping",
  "room_move_messages",
  "room_move_rows",
  "room_moves",
  "room_own_programs",
  "room_program_links",
  "room_providers",
  "room_situations",
  "room_supervisor_programs",
  "room_supervisors",
  "room_supervisors_off",
  "room_windows",
  "run_records",
  "say_relays",
  "seaql_migrations",
  "service_keeping",
  "settings",
  "unlisted_rooms",
  "voice_links",
];

#[tokio::test]
async fn the_migrations_make_every_table_once_and_take_them_down_again() {
  let database = Scratch::blank().await;
  let db = database.db();

  assert_eq!(migrate(db).await.unwrap(), Migrator::migrations().len());
  assert_eq!(database.texts(SCHEMA_TABLES).await, MADE);
  assert_eq!(migrate(db).await.unwrap(), 0, "a migrated database has nothing left to run");
  assert_eq!(database.texts(RECORDED).await, VERSIONS);

  Migrator::down(db, None).await.unwrap();
  assert_eq!(database.texts(SCHEMA_TABLES).await, [RECORD_TABLE]);

  Migrator::up(db, None).await.unwrap();
  assert_eq!(database.texts(SCHEMA_TABLES).await, MADE);
}

// A room added for the user alone is kept denied on the listen list once the mode goes, and one answered as the user
// stays listened to as every added room is; neither keeps a mode (docs/wake.md, 「Who reaches the session」).
#[tokio::test]
async fn a_room_added_record_only_is_denied_once_rooms_carry_no_mode() {
  let database = Scratch::blank().await;
  let db = database.db();
  // Stood on the step before the one that takes the room modes away.
  let before =
    Migrator::migrations().iter().position(|step| step.name() == ROOM_KEEPING).unwrap() as u32 - 1;

  Migrator::up(db, Some(before)).await.unwrap();
  database
    .run(
      r#"INSERT INTO "room_modes" ("chat_id", "mode", "added_at") VALUES (-1, 'record-only', 1), (-2, 'avatar', 1)"#,
      vec![],
    )
    .await;
  database
    .run(r#"INSERT INTO "allowed_chats" ("chat_id") VALUES (-1), (-2)"#, vec![])
    .await;
  migrate(db).await.unwrap();

  assert_eq!(database.texts(r#"SELECT "chat_id"::text FROM "denied_chats""#).await, ["-1"]);
  assert_eq!(database.texts(r#"SELECT "chat_id"::text FROM "allowed_chats""#).await, ["-2"]);
  assert_eq!(
    database
      .texts(r#"SELECT "chat_id"::text FROM "added_rooms" ORDER BY "added_rooms"."chat_id""#)
      .await,
    ["-2", "-1"]
  );
}

// A room starts with its avatar switch on only where the record shows an agent speaking there in a person's own
// account and never in one of the service's own (docs/receiver.md, 「A room's avatar switch」).
#[tokio::test]
async fn a_room_starts_with_its_avatar_switch_on_only_where_agents_spoke_in_a_persons_account_alone() {
  let database = Scratch::blank().await;
  let db = database.db();
  let before =
    Migrator::migrations().iter().position(|step| step.name() == AVATAR_ROOMS).unwrap() as u32 - 1;

  Migrator::up(db, Some(before)).await.unwrap();
  database
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_name", "sent_at", "text", "agent_name", "voice")
         VALUES (-1, 1, 'a', 1, 't', 'agent-a', 'human-avatar'),
                (-1, 2, 'a', 1, 't', 'agent-a', 'human-avatar'),
                (-2, 1, 'a', 1, 't', 'agent-a', 'human-avatar'),
                (-2, 2, 'a', 1, 't', 'agent-a', 'bot-account'),
                (-3, 1, 'a', 1, 't', 'agent-a', NULL),
                (-4, 1, 'a', 1, 't', NULL, 'human-avatar')"#,
      vec![],
    )
    .await;
  migrate(db).await.unwrap();

  assert_eq!(
    database
      .texts(r#"SELECT "chat_id"::text || ' ' || "avatar"::text FROM "avatar_rooms""#)
      .await,
    ["-1 true"]
  );
}

// A line the record keeps and its send's copy kept beside it stand as one where the line was said from 2026-12-23
// 16:39 KST on (docs/receiver.md, 「A room's chat providers」).
#[tokio::test]
async fn the_lines_their_own_copies_doubled_since_the_fault_began_stand_once() {
  let database = Scratch::blank().await;
  let db = database.db();
  let before =
    Migrator::migrations().iter().position(|step| step.name() == FOLDED_ECHOES).unwrap() as u32 - 1;

  Migrator::up(db, Some(before)).await.unwrap();
  // Room -1: a pair inside the window, a reply to its copy and the read mark on it. Room -2: a pair before the
  // window. Room -3: the same words really sent twice.
  database
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_name", "sent_at", "text", "via", "reply_to_message_id")
         VALUES (-1, -1, 'a', 1798011540000, 't', 'record', NULL), (-1, 11, 'a', 1798011540001, 't', 'road-a', NULL),
                (-1, 12, 'b', 1798011540002, 'r', 'road-a', 11),
                (-2, -1, 'a', 1798011539999, 't', 'record', NULL), (-2, 21, 'a', 1798011540001, 't', 'road-a', NULL),
                (-3, -1, 'a', 1798011540000, 't', 'record', NULL), (-3, -2, 'a', 1798011540001, 't', 'record', NULL)"#,
      vec![],
    )
    .await;
  database
    .run(
      r#"INSERT INTO "room_deliveries" ("chat_id", "message_id", "provider", "provider_message_id", "delivered_at")
         VALUES (-1, -1, 'road-a', 11, 1), (-2, -1, 'road-a', 21, 1), (-3, -1, 'road-a', 31, 1),
                (-3, -2, 'road-a', 32, 1)"#,
      vec![],
    )
    .await;
  database
    .run(
      r#"INSERT INTO "chat_reads" ("chat_id", "last_read_message_id") VALUES (-1, 11)"#,
      vec![],
    )
    .await;
  migrate(db).await.unwrap();

  assert_eq!(
    database
      .texts(
        r#"SELECT "chat_id"::text || ' ' || "message_id"::text || ' ' || COALESCE("reply_to_message_id"::text, '-')
           FROM "messages" ORDER BY "messages"."chat_id" DESC, "rowid""#
      )
      .await,
    ["-1 -1 -", "-1 12 -1", "-2 -1 -", "-2 21 -", "-3 -1 -", "-3 -2 -"]
  );
  assert_eq!(database.texts(r#"SELECT "last_read_message_id"::text FROM "chat_reads""#).await, ["-1"]);
}

// Each agent keeps one moment of its briefing, the latest of its rooms' and its own, and no other setting moves.
#[tokio::test]
async fn the_briefing_moments_kept_by_room_fold_into_the_agents_one() {
  let database = Scratch::blank().await;
  let db = database.db();
  let before =
    Migrator::migrations().iter().position(|step| step.name() == BRIEFED_ONCE).unwrap() as u32 - 1;

  Migrator::up(db, Some(before)).await.unwrap();

  for (key, value) in [
    ("agent-a_briefed_at:7", "900"),
    ("agent-a_briefed_at:-8", "1000"),
    ("agent-b_briefed_at", "3000"),
    ("agent-b_briefed_at:7", "2000"),
    ("agent-c_briefed_at", "400"),
    ("agent-axbriefedxat:7", "5"),
  ] {
    settings::set(db, key, value).await.unwrap();
  }

  migrate(db).await.unwrap();

  assert_eq!(
    database
      .texts(r#"SELECT "key" || ' ' || "value" FROM "settings" WHERE "key" LIKE 'agent-%' ORDER BY "key""#)
      .await,
    [
      "agent-a_briefed_at 1000",
      "agent-axbriefedxat:7 5",
      "agent-b_briefed_at 3000",
      "agent-c_briefed_at 400"
    ]
  );
}

#[tokio::test]
async fn a_send_from_before_its_files_were_kept_says_they_cannot_arrive() {
  let database = Scratch::blank().await;
  let db = database.db();
  let before =
    Migrator::migrations().iter().position(|step| step.name() == UNKEPT_FILES).unwrap() as u32 - 1;
  let marked = format!("{} words", ROADS.marks.voice);
  let bare = ROADS.marks.picture.as_str();
  let since = 1_794_191_359_000_i64;

  Migrator::up(db, Some(before)).await.unwrap();
  // Lines 1 and 7 are the ones to say so: an agent's, and a person's bare head on the record. 2 is from after, 3
  // holds its file, 4 is a person's on a chat service, 5 was heard, 6 opens with no placeholder, and 8 is a
  // person's words on the record that open with one.
  database
    .run(
      r#"INSERT INTO "messages" ("chat_id", "message_id", "sender_name", "sent_at", "text", "via", "agent_name", "voice_state")
         VALUES (-1, 1, 'a', $2 - 1, $1, 'road-a', 'agent-a', NULL), (-1, 2, 'a', $2, $1, 'record', 'agent-a', NULL),
                (-1, 3, 'a', 1, $1, 'record', 'agent-a', NULL), (-1, 4, 'b', 1, $3, 'road-a', NULL, NULL),
                (-1, 5, 'a', 1, $1, 'record', 'agent-a', 'heard'),
                (-1, 6, 'a', 1, 'words', 'record', 'agent-a', NULL),
                (-1, 7, 'b', 1, $3 || chr(10), 'record', NULL, NULL), (-1, 8, 'b', 1, $1, 'record', NULL, NULL)"#,
      vec![marked.into(), since.into(), bare.into()],
    )
    .await;
  database
    .run(
      r#"INSERT INTO "collected_items" ("chat_id", "message_id", "sender_name", "kind", "source", "collected_at")
         VALUES (-1, 3, 'a', 'audio', 'file', 1)"#,
      vec![],
    )
    .await;
  migrate(db).await.unwrap();

  assert_eq!(
    database
      .texts(
        r#"SELECT "message_id"::text FROM "messages" WHERE "file_state" = 'failed' ORDER BY "message_id""#
      )
      .await,
    ["1", "7"]
  );
}

// The flag whether a quiet instruction was one the room heard nothing of goes; the rows stand, a row written under
// the flag included, and is read as an ordinary instruction (docs/bmo-window.md, 「Quiet instruction」).
#[tokio::test]
async fn a_row_written_under_the_dropped_flag_keeps_its_number_and_words_and_loses_only_the_flag() {
  let database = Scratch::blank().await;
  let db = database.db();
  let before = Migrator::migrations()
    .iter()
    .position(|step| step.name() == INSTRUCTION_WHISPER_DROPPED)
    .unwrap() as u32
    - 1;

  Migrator::up(db, Some(before)).await.unwrap();
  database
    .run(
      r#"INSERT INTO "instructions" ("agent", "chat_id", "text", "created_at", "whisper")
         VALUES ('agent-a', -5, 'a standing order', 1, true)"#,
      vec![],
    )
    .await;
  migrate(db).await.unwrap();

  assert_eq!(
    database.texts(r#"SELECT "id"::text || '|' || "text" FROM "instructions""#).await,
    ["1|a standing order"]
  );
  assert_eq!(
    database
      .texts(
        r#"SELECT COUNT(*)::text FROM information_schema.columns
           WHERE "table_name" = 'instructions' AND "column_name" = 'whisper'"#
      )
      .await,
    ["0"]
  );
}

const VERSIONS: [&str; 42] = [
  BASELINE,
  ROOM_GRANTS,
  NO_ROOM_TONES,
  ROOM_SUPERVISORS_OFF,
  ADDED_ROOMS,
  ROOM_KEEPING,
  MESSAGE_READER,
  PERSON_ACCOUNTS,
  ROOM_MOVES,
  UNDELIVERED,
  ROOM_MOVES_BARE,
  LISTINGS,
  UNDELIVERED_FILES,
  ROOM_PROGRAMS,
  READ_COUNTS,
  ADDED_BY,
  UNLISTED_ROOMS,
  AVATAR_ROOMS,
  QUOTED_PASSAGE,
  INSTRUCTION_WHISPER,
  ROOM_CONTEXTS_DROPPED,
  INSTRUCTION_TABLES_DROPPED,
  SESSION_NOTES_DROPPED,
  MESSAGE_CAPTION,
  MESSAGE_FILE_STATE,
  MESSAGE_PLACE,
  INSTRUCTION_ATTEMPTS,
  INSTRUCTION_WHISPER_DROPPED,
  HEARD_SPEAKER,
  VOICE_LINKS,
  HELD_ROOMS,
  FEDERATION,
  ANSWER_WATCHES,
  RESENDS,
  LIVE_PARTS,
  FOLDED_ECHOES,
  UNKEPT_FILES,
  INSTRUCTION_LANE,
  SUPERVISOR_PROGRAMS,
  BRIEFED_ONCE,
  BRAIN_SIGNALS,
  ROOM_PROGRAM_LINKS,
];

const RECORDED: &str = r#"SELECT "version" FROM "seaql_migrations" ORDER BY "version""#;

// Every column and index of the schema but the record's, in one line.
const SHAPE: &str = "SELECT COALESCE((SELECT string_agg(table_name || '.' || column_name || ' ' || data_type || ' ' || \
   is_nullable || ' ' || COALESCE(column_default, ''), ', ' ORDER BY table_name, ordinal_position) \
   FROM information_schema.columns WHERE table_schema = current_schema() AND table_name <> 'seaql_migrations'), '') \
   || ' / ' || COALESCE((SELECT string_agg(indexname || ' ' || replace(indexdef, current_schema() || '.', ''), ', ' \
   ORDER BY indexname) FROM pg_indexes WHERE schemaname = current_schema() AND tablename <> 'seaql_migrations'), '')";

// A blank schema holding the baseline's tables and a setting, recorded as an install from before 1.0.0 that ran
// the first `through` migrations of its last release.
async fn installed(through: usize) -> Scratch {
  let database = Scratch::blank().await;
  database
    .db()
    .execute_unprepared(include_str!("../../src/store/migration/baseline.sql"))
    .await
    .unwrap();
  database
    .run(
      r#"CREATE TABLE "seaql_migrations" ("version" varchar PRIMARY KEY, "applied_at" bigint NOT NULL)"#,
      vec![],
    )
    .await;
  for version in &BEFORE[..through] {
    database
      .run(
        r#"INSERT INTO "seaql_migrations" ("version", "applied_at") VALUES ($1, 1)"#,
        vec![(*version).into()],
      )
      .await;
  }
  settings::set(database.db(), "photos_look", "on").await.unwrap();
  database
}

#[tokio::test]
async fn an_install_at_the_last_release_before_the_baseline_only_has_its_record_rewritten() {
  let database = installed(BEFORE.len()).await;
  let db = database.db();

  // A schema laid down whole and a blank migrate to the same shape, migrations after the baseline included.
  let full = Scratch::blank().await;
  migrate(full.db()).await.unwrap();

  // Adoption rewrites the record to the baseline, then the migrations after it run on the standing schema.
  assert_eq!(migrate(db).await.unwrap(), 41);
  assert_eq!(database.texts(RECORDED).await, VERSIONS);
  assert_eq!(database.texts(SHAPE).await, full.texts(SHAPE).await);
  assert_eq!(database.texts(r#"SELECT "value" FROM "settings""#).await, ["on"]);

  // A second start finds every migration recorded and changes nothing.
  assert_eq!(migrate(db).await.unwrap(), 0);
  assert_eq!(database.texts(RECORDED).await, VERSIONS);
}

#[tokio::test]
async fn an_install_short_of_the_last_release_before_the_baseline_is_refused() {
  let database = installed(3).await;

  let refused = migrate(database.db()).await.unwrap_err().to_string();
  assert!(refused.contains(BEFORE[2]), "{refused}");
  assert_eq!(database.texts(RECORDED).await.len(), 3);
}

#[tokio::test]
async fn a_blank_schema_gets_the_baseline_as_it_is_laid_down_whole() {
  let migrated = Scratch::blank().await;
  migrate(migrated.db()).await.unwrap();
  let laid = Scratch::blank().await;
  for sql in [
    include_str!("../../src/store/migration/baseline.sql"),
    include_str!("../../src/store/migration/room_grants.sql"),
    include_str!("../../src/store/migration/no_room_tones.sql"),
    include_str!("../../src/store/migration/room_supervisors_off.sql"),
    include_str!("../../src/store/migration/added_rooms.sql"),
    include_str!("../../src/store/migration/room_keeping.sql"),
    include_str!("../../src/store/migration/message_reader.sql"),
    include_str!("../../src/store/migration/person_accounts.sql"),
    include_str!("../../src/store/migration/room_moves.sql"),
    include_str!("../../src/store/migration/undelivered.sql"),
    include_str!("../../src/store/migration/room_moves_bare.sql"),
    include_str!("../../src/store/migration/listings.sql"),
    include_str!("../../src/store/migration/undelivered_files.sql"),
    include_str!("../../src/store/migration/room_programs.sql"),
    include_str!("../../src/store/migration/read_counts.sql"),
    include_str!("../../src/store/migration/added_by.sql"),
    include_str!("../../src/store/migration/unlisted_rooms.sql"),
    include_str!("../../src/store/migration/avatar_rooms.sql"),
    include_str!("../../src/store/migration/quoted_passage.sql"),
    include_str!("../../src/store/migration/instruction_whisper.sql"),
    include_str!("../../src/store/migration/room_contexts_dropped.sql"),
    include_str!("../../src/store/migration/instruction_tables_dropped.sql"),
    include_str!("../../src/store/migration/session_notes_dropped.sql"),
    include_str!("../../src/store/migration/message_caption.sql"),
    include_str!("../../src/store/migration/message_file_state.sql"),
    include_str!("../../src/store/migration/message_place.sql"),
    include_str!("../../src/store/migration/instruction_attempts.sql"),
    include_str!("../../src/store/migration/instruction_whisper_dropped.sql"),
    include_str!("../../src/store/migration/heard_speaker.sql"),
    include_str!("../../src/store/migration/voice_links.sql"),
    include_str!("../../src/store/migration/held_rooms.sql"),
    include_str!("../../src/store/migration/federation.sql"),
    include_str!("../../src/store/migration/answer_watches.sql"),
    include_str!("../../src/store/migration/resends.sql"),
    include_str!("../../src/store/migration/live_parts.sql"),
    include_str!("../../src/store/migration/instruction_lane.sql"),
    include_str!("../../src/store/migration/supervisor_programs.sql"),
    include_str!("../../src/store/migration/brain_signals.sql"),
    include_str!("../../src/store/migration/room_program_links.sql"),
  ] {
    laid.db().execute_unprepared(sql).await.unwrap();
  }

  assert_eq!(migrated.texts(SHAPE).await, laid.texts(SHAPE).await);
}

#[tokio::test]
async fn the_tables_carry_their_indexes_and_an_instruction_names_its_agent() {
  let database = Scratch::new().await;

  assert_eq!(
    database.texts(INDEXES).await,
    [
      "answer_watches_room",
      "instruction_rounds_room",
      "instruction_rounds_round",
      "instruction_rounds_session",
      "instructions_kind",
      "instructions_pending",
      "instructions_round",
      "instructions_run",
      "messages_line",
      "messages_reader",
      "messages_round",
      "messages_sender",
      "messages_sender_latest",
      "messages_via",
      "private_rooms_account",
      "random_draws_chat",
      "room_accounts_account",
      "room_deliveries_copy",
      "room_deliveries_message",
      "room_grants_account",
      "room_move_rows_by_room",
      "room_program_links_home",
      "run_records_run",
      "say_relays_asker",
      "say_relays_chat",
    ]
  );

  let defaults = database
    .texts(
      "SELECT column_name || ' ' || is_nullable || ' ' || COALESCE(column_default, 'none')
         FROM information_schema.columns
        WHERE table_schema = current_schema() AND table_name = 'instructions'
          AND column_name IN ('agent', 'sort', 'summary', 'round', 'run_id')
        ORDER BY column_name",
    )
    .await;

  assert_eq!(
    defaults,
    [
      "agent NO none",
      "round YES none",
      "run_id YES none",
      "sort YES none",
      "summary YES none"
    ]
  );

  database
    .run(
      r#"INSERT INTO "instructions" ("chat_id", "text", "created_at", "agent") VALUES (-7, 'said', 1, 'agent-a')"#,
      vec![],
    )
    .await;

  let row = one(database.db(), r#"SELECT "rowid", "events", "rides" FROM "instructions""#, vec![])
    .await
    .unwrap()
    .unwrap();

  assert_eq!(row.try_get::<i64>("", "rowid").unwrap(), 1);
  assert_eq!(row.try_get::<String>("", "events").unwrap(), "");
  assert_eq!(row.try_get::<i64>("", "rides").unwrap(), 0);
}

// The indexes on `messages`, each as the database states it.
const MESSAGE_INDEXES: &str = "SELECT indexname::text || ': ' || indexdef FROM pg_indexes
  WHERE schemaname = current_schema() AND tablename = 'messages' AND indexname NOT LIKE '%_pkey'
  AND indexname NOT LIKE '%_key'
  ORDER BY indexname";

#[tokio::test]
async fn a_rooms_line_is_indexed_by_time_and_its_roads_by_the_messages_that_name_one() {
  let database = Scratch::new().await;
  let stated = |indexes: Vec<String>| -> Vec<String> {
    indexes
      .iter()
      .map(|index| {
        let (name, definition) = index.split_once(": ").unwrap();
        let columns = definition.split_once(" USING btree ").unwrap().1;

        format!("{name} {columns}")
      })
      .collect()
  };

  assert_eq!(
    stated(database.texts(MESSAGE_INDEXES).await),
    [
      "messages_line (chat_id, sent_at, rowid)",
      "messages_reader (reader_account, via, chat_id)",
      "messages_round (chat_id, round)",
      "messages_sender (sender_id, chat_id)",
      "messages_sender_latest (chat_id, sender_id, sent_at)",
      "messages_via (chat_id, via, rowid) WHERE (via IS NOT NULL)",
    ]
  );
}

#[tokio::test]
async fn a_setting_is_set_read_taken_and_forgotten() {
  let database = Scratch::new().await;
  let db = database.db();

  assert_eq!(settings::get(db, "mode").await.unwrap(), None);

  settings::set(db, "mode", "owner_only").await.unwrap();
  settings::set(db, "mode", "everyone").await.unwrap();
  assert_eq!(settings::get(db, "mode").await.unwrap().as_deref(), Some("everyone"));

  assert_eq!(settings::take(db, "mode").await.unwrap().as_deref(), Some("everyone"));
  assert_eq!(settings::take(db, "mode").await.unwrap(), None);

  settings::set(db, "photos_look", "on").await.unwrap();
  settings::forget(db, "photos_look").await.unwrap();
  assert_eq!(settings::get(db, "photos_look").await.unwrap(), None);
}

// The mark a stale plan leaves stands for the whole process and closes every connection opened before
// it, so these tests take turns rather than close each other's.
static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

// A pool of one connection, so every statement of the test stands on the connection the first one
// prepared on.
async fn single(database: &Scratch) -> DatabaseConnection {
  pool::connect(&database.address(), pool::pool(1)).await.unwrap()
}

#[tokio::test]
async fn a_statement_reading_every_column_survives_a_column_added_under_it() {
  let _lock = ONE_AT_A_TIME.lock().await;
  let database = Scratch::new().await;
  database.run("CREATE TABLE shape_probe (id BIGINT PRIMARY KEY)", vec![]).await;
  database.run("INSERT INTO shape_probe (id) VALUES (1)", vec![]).await;
  let db = single(&database).await;
  let read = "SELECT * FROM shape_probe ORDER BY id";

  let mut connection = db.get_postgres_connection_pool().acquire().await.unwrap();
  assert_eq!(sqlx::query(read).fetch_all(&mut *connection).await.unwrap().len(), 1);

  database
    .run("ALTER TABLE shape_probe ADD COLUMN added TEXT NOT NULL DEFAULT 'filled'", vec![])
    .await;

  // The plan the connection keeps is refused by the server as it stands.
  let refused = sqlx::query(read).fetch_all(&mut *connection).await.unwrap_err();
  assert_eq!(refused.as_database_error().and_then(|fault| fault.code()).as_deref(), Some("0A000"));
  drop(connection);

  let rows = all(&db, read, vec![]).await.unwrap();

  assert_eq!(rows.len(), 1);
  assert_eq!(rows[0].try_get::<String>("", "added").unwrap(), "filled");
}

#[tokio::test]
async fn a_transaction_that_met_the_old_plan_fails_alone() {
  let _lock = ONE_AT_A_TIME.lock().await;
  let database = Scratch::new().await;
  database.run("CREATE TABLE shape_probe (id BIGINT PRIMARY KEY)", vec![]).await;
  database.run("INSERT INTO shape_probe (id) VALUES (1)", vec![]).await;
  let db = single(&database).await;
  let read = "SELECT * FROM shape_probe WHERE id = $1";

  assert!(one(&db, read, vec![1i64.into()]).await.unwrap().is_some());

  database.run("ALTER TABLE shape_probe ADD COLUMN added TEXT", vec![]).await;

  let transaction = db.begin().await.unwrap();
  assert!(one(&transaction, read, vec![1i64.into()]).await.is_err());
  transaction.rollback().await.unwrap();

  assert!(one(&db, read, vec![1i64.into()]).await.unwrap().is_some());
}
