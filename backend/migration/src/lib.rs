pub use sea_orm_migration::prelude::*;

mod m20261218_000001_init;
mod m20261218_000002_revoke_keys;
mod m20261218_000003_management;
mod m20261218_000004_operations;
mod m20261218_000005_key_creators;
mod m20261218_000006_agreements;
mod m20261218_000007_turnstile;
mod m20261220_000008_pricing;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20261218_000001_init::Migration),
            Box::new(m20261218_000002_revoke_keys::Migration),
            Box::new(m20261218_000003_management::Migration),
            Box::new(m20261218_000004_operations::Migration),
            Box::new(m20261218_000005_key_creators::Migration),
            Box::new(m20261218_000006_agreements::Migration),
            Box::new(m20261218_000007_turnstile::Migration),
            Box::new(m20261220_000008_pricing::Migration),
        ]
    }
}
