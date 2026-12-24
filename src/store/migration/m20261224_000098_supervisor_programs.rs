//! Each supervisor's own choice of a program of its own in a room (`docs/unified-bmo.md`, 「A room with a program of
//! its own」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20261224_000098_supervisor_programs";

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
      .execute_unprepared(include_str!("supervisor_programs.sql"))
      .await?;
    Ok(())
  }

  async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager
      .get_connection()
      .execute_unprepared(include_str!("supervisor_programs.down.sql"))
      .await?;
    Ok(())
  }
}
