//! The lines a send's own copy had doubled, folded into one each (`docs/receiver.md`, 「A room's chat providers」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20261223_000095_folded_echoes";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("folded_echoes.sql")).await?;
    Ok(())
  }

  // A folded copy is gone, and nothing tells it apart from the message any more.
  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Ok(())
  }
}
