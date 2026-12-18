use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE api_keys ADD COLUMN deleted_at timestamptz,
                ADD CONSTRAINT deleted_keys_disabled CHECK (deleted_at IS NULL OR NOT enabled)",
            )
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(
            "ALTER TABLE api_keys DROP CONSTRAINT deleted_keys_disabled, DROP COLUMN deleted_at",
        ).await?;
        Ok(())
    }
}
