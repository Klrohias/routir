use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared("
            ALTER TABLE projects ADD COLUMN enabled boolean NOT NULL DEFAULT true,
                ADD COLUMN deleted_at timestamptz CHECK (deleted_at IS NULL OR NOT enabled),
                DROP CONSTRAINT projects_user_id_name_key;
            CREATE UNIQUE INDEX live_project_names ON projects(user_id,name) WHERE deleted_at IS NULL;
            ALTER TABLE redeem_codes ALTER COLUMN sealed_code DROP NOT NULL;
            CREATE TABLE balance_adjustments (
                id uuid PRIMARY KEY DEFAULT gen_random_uuid(), user_id uuid NOT NULL REFERENCES users,
                admin_id uuid NOT NULL, amount numeric(26,10) NOT NULL,
                created_at timestamptz NOT NULL DEFAULT now()
            );
            CREATE INDEX adjustments_by_user ON balance_adjustments(user_id,created_at);
        ").await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared("
            DO $$ BEGIN
                IF EXISTS (SELECT FROM projects WHERE NOT enabled)
                    OR EXISTS (SELECT FROM balance_adjustments)
                    OR EXISTS (SELECT FROM redeem_codes WHERE sealed_code IS NULL)
                THEN RAISE EXCEPTION 'Cannot downgrade with management history'; END IF;
            END $$;
            DROP TABLE balance_adjustments;
            ALTER TABLE redeem_codes ALTER COLUMN sealed_code SET NOT NULL;
            DROP INDEX live_project_names;
            ALTER TABLE projects DROP COLUMN deleted_at, DROP COLUMN enabled, ADD UNIQUE(user_id,name);
        ").await?;
        Ok(())
    }
}
