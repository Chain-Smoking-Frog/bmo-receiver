//! The record of the situation note a session held, which no round reads or writes any more.

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20261211_000082_session_notes_dropped";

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
      .execute_unprepared(include_str!("session_notes_dropped.sql"))
      .await?;
    Ok(())
  }

  async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager
      .get_connection()
      .execute_unprepared(include_str!("session_notes_dropped.down.sql"))
      .await?;
    Ok(())
  }
}
