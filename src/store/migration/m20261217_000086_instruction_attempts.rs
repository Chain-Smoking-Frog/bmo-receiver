//! The count of attempts an instruction row was carried by, an earlier turn's column renamed off turns.

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20261217_000086_instruction_attempts";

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
      .execute_unprepared(include_str!("instruction_attempts.sql"))
      .await?;
    Ok(())
  }

  async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager
      .get_connection()
      .execute_unprepared(include_str!("instruction_attempts.down.sql"))
      .await?;
    Ok(())
  }
}
