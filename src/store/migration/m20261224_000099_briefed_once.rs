//! One moment of the deployment briefing for each agent (`docs/store.md`, 「The settings」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20261224_000099_briefed_once";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("briefed_once.sql")).await?;
    Ok(())
  }

  // The rooms' moments are gone, and nothing tells them apart from the agent's one any more.
  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Ok(())
  }
}
