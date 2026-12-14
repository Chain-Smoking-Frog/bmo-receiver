//! The words a person typed with a file, kept beside the sentence a message's row holds for the file.

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20261214_000083_message_caption";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("message_caption.sql")).await?;
    Ok(())
  }

  async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager
      .get_connection()
      .execute_unprepared(include_str!("message_caption.down.sql"))
      .await?;
    Ok(())
  }
}
