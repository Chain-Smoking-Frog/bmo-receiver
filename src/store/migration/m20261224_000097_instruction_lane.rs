//! The lane an instruction row is addressed to (`docs/messages.md`, 「The live talk」): none for the lane the room's
//! rounds go on, `live` for the lane of the live talk standing in the room.

use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_orm::ConnectionTrait;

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
      .execute_unprepared(r#"ALTER TABLE "instructions" ADD COLUMN "lane" TEXT"#)
      .await?;

    Ok(())
  }

  async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager
      .get_connection()
      .execute_unprepared(r#"ALTER TABLE "instructions" DROP COLUMN "lane""#)
      .await?;

    Ok(())
  }
}
