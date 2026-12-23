//! The lines the receiver wrote for a send before it kept what a send handed over, told their file cannot arrive
//! (`docs/room-files.md`, 「Message files」). A line of the record that names no agent may be a person's own words,
//! so it is one only where it is a placeholder head alone.

use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_orm::{ConnectionTrait, DbBackend, Statement};

use crate::receiver::file_fills;

pub const NAME: &str = "m20261223_000096_unkept_files";

/// The moment a send's files began to be kept under its line, in milliseconds.
pub const KEPT_SINCE: i64 = 1_794_191_359_000;

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    let mut values = vec![KEPT_SINCE.into()];
    let Some(opens) = file_fills::opens_with_a_head(&mut values) else {
      return Ok(());
    };
    let heads = (2..=values.len()).map(|at| format!("${at}")).collect::<Vec<_>>().join(", ");
    let sql = format!(
      r#"UPDATE "messages" m SET "file_state" = 'failed'
         WHERE m."sent_at" < $1 AND (m."agent_name" IS NOT NULL
                OR (m."via" = 'record' AND btrim(m."text", E' \t\r\n') IN ({heads})))
           AND m."file_state" IS NULL AND m."voice_state" IS NULL AND m."voice_seconds" IS NULL
           AND m."image_path" IS NULL AND m."deleted_at" IS NULL
           AND NOT EXISTS (SELECT 1 FROM "collected_items" c
                            WHERE c."chat_id" = m."chat_id" AND c."message_id" = m."message_id")
           AND {opens}"#
    );

    manager
      .get_connection()
      .execute(Statement::from_sql_and_values(DbBackend::Postgres, sql, values))
      .await?;

    Ok(())
  }

  // Which rows stood without a state before this ran is not kept.
  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Ok(())
  }
}
