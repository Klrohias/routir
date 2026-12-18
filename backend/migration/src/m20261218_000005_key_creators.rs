use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(
            "ALTER TABLE api_keys ADD COLUMN created_by uuid REFERENCES users(id);
             UPDATE api_keys k SET created_by=p.user_id FROM projects p WHERE p.id=k.project_id;
             ALTER TABLE api_keys ALTER COLUMN created_by SET NOT NULL;
             CREATE INDEX creator_keys ON api_keys(created_by,project_id);
             CREATE FUNCTION key_creator_active(pid uuid, creator uuid) RETURNS boolean LANGUAGE sql STABLE AS $$
               SELECT EXISTS(SELECT 1 FROM projects p JOIN users u ON u.id=creator
                 WHERE p.id=pid AND NOT u.suspended AND (p.user_id=creator OR EXISTS(
                   SELECT 1 FROM project_members WHERE project_id=pid AND user_id=creator AND role='developer')))
             $$;
             CREATE FUNCTION disable_member_keys() RETURNS trigger LANGUAGE plpgsql AS $$
             BEGIN
               UPDATE api_keys SET enabled=false WHERE project_id=OLD.project_id
                 AND created_by=OLD.user_id AND enabled;
               RETURN OLD;
             END $$;
             CREATE TRIGGER member_keys_removed AFTER DELETE ON project_members
               FOR EACH ROW EXECUTE FUNCTION disable_member_keys();
             CREATE TRIGGER member_keys_demoted AFTER UPDATE OF role ON project_members
               FOR EACH ROW WHEN (OLD.role='developer' AND NEW.role='viewer')
               EXECUTE FUNCTION disable_member_keys();",
        ).await?;
        Ok(())
    }

    async fn down(&self, _: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Custom("不能丢弃密钥创建者记录".into()))
    }
}
