//! The column that kept whether a quiet instruction was one the room heard nothing of, dropped: every notice is
//! one notice (`docs/store.md`, 「The tables」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20261217_000087_instruction_whisper_dropped";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager
      .get_connection()
      .execute_unprepared(include_str!("instruction_whisper_dropped.sql"))
      .await?;
    Ok(())
  }

  async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager
      .get_connection()
      .execute_unprepared(include_str!("instruction_whisper_dropped.down.sql"))
      .await?;
    Ok(())
  }
}
