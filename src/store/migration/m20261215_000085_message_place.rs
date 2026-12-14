//! The place a message shares, kept beside the words its row holds for it.

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20261215_000085_message_place";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("message_place.sql")).await?;
    Ok(())
  }

  async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager
      .get_connection()
      .execute_unprepared(include_str!("message_place.down.sql"))
      .await?;
    Ok(())
  }
}
