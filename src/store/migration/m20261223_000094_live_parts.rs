//! What a message said in a live talk keeps of how it was said (`docs/store.md`, 「The tables」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20261223_000094_live_parts";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("live_parts.sql")).await?;
    Ok(())
  }

  async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("live_parts.down.sql")).await?;
    Ok(())
  }
}
