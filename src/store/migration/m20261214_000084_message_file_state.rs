//! Where a message's file stands while none is kept, on the message's row.

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20261214_000084_message_file_state";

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
      .execute_unprepared(include_str!("message_file_state.sql"))
      .await?;
    Ok(())
  }

  async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager
      .get_connection()
      .execute_unprepared(include_str!("message_file_state.down.sql"))
      .await?;
    Ok(())
  }
}
