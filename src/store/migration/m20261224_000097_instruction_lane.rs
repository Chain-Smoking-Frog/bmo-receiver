//! The lane an instruction row is addressed to (`docs/messages.md`, 「The live talk」): none for the lane the room's
//! rounds go on, `live` for the lane of the live talk standing in the room. And who spoke what a row of a live talk
//! carries.

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20261224_000097_instruction_lane";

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
      .execute_unprepared(include_str!("instruction_lane.sql"))
      .await?;

    Ok(())
  }

  async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager
      .get_connection()
      .execute_unprepared(include_str!("instruction_lane.down.sql"))
      .await?;

    Ok(())
  }
}
