use sea_orm_migration::prelude::*;
#[derive(DeriveMigrationName)]
pub struct Migration;
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared("ALTER TABLE settings ADD COLUMN turnstile jsonb NOT NULL DEFAULT '{\"enabled\":false,\"site_key\":\"\",\"secret_key\":\"\",\"login\":false,\"register\":false,\"redeem\":false}'").await?;
        Ok(())
    }
    async fn down(&self, _: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Custom("不能删除 Turnstile 配置".into()))
    }
}
