//! The table of the room blocks a session read, which a round no longer carries (`docs/bmo-window.md`, 「What every round carries」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20261211_000080_room_contexts_dropped";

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
      .execute_unprepared(include_str!("room_contexts_dropped.sql"))
      .await?;
    Ok(())
  }

  async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager
      .get_connection()
      .execute_unprepared(include_str!("room_contexts_dropped.down.sql"))
      .await?;
    Ok(())
  }
}
