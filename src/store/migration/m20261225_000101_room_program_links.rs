//! The rooms linked to another room's program (`docs/unified-bmo.md`, 「A room linked to another's program」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20261225_000101_room_program_links";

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
      .execute_unprepared(include_str!("room_program_links.sql"))
      .await?;
    Ok(())
  }

  async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager
      .get_connection()
      .execute_unprepared(include_str!("room_program_links.down.sql"))
      .await?;
    Ok(())
  }
}
