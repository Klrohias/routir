use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(r#"
            ALTER TABLE settings ADD COLUMN agreements jsonb NOT NULL DEFAULT '{
              "terms":{"enabled":false,"mode":"markdown","content":""},
              "privacy":{"enabled":false,"mode":"markdown","content":""}
            }';
            CREATE FUNCTION published_agreements(docs jsonb) RETURNS jsonb LANGUAGE sql IMMUTABLE AS $$
              SELECT coalesce(jsonb_object_agg(key,value),'{}'::jsonb) FROM jsonb_each(docs)
              WHERE value->'enabled'='true'::jsonb
            $$;
            CREATE FUNCTION agreement_version(docs jsonb) RETURNS text LANGUAGE sql IMMUTABLE AS $$
              SELECT encode(sha256(convert_to(nullif(published_agreements(docs),'{}'::jsonb)::text,'UTF8')),'hex')
            $$;
            ALTER TABLE users ADD COLUMN accepted_version text, ADD COLUMN accepted_at timestamptz;
        "#).await?;
        Ok(())
    }

    async fn down(&self, _: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Custom("不能丢弃注册协议同意记录".into()))
    }
}
