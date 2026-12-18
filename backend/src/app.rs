use crate::{db::one, services::crypto::encryption_key};
use ring::aead::{LessSafeKey, UnboundKey, AES_256_GCM};
use routir_migration::{Migrator, MigratorTrait};
use sea_orm::{Database, DatabaseConnection};
use std::{sync::Arc, time::Duration};
use tracing_subscriber::{prelude::*, reload, EnvFilter, Registry};

#[derive(Clone)]
pub(crate) struct App {
    pub(crate) db: DatabaseConnection,
    pub(crate) key: Arc<LessSafeKey>,
    pub(crate) http: reqwest::Client,
    pub(crate) logging: reload::Handle<EnvFilter, Registry>,
}

pub fn filter(level: &str) -> EnvFilter {
    EnvFilter::new(format!("off,routir={level}"))
}

impl App {
    pub async fn connect(
        database_url: String,
    ) -> std::result::Result<Self, Box<dyn std::error::Error>> {
        let (filter, logging) = reload::Layer::new(crate::app::filter("info"));
        tracing_subscriber::registry()
            .with(filter)
            .with(tracing_subscriber::fmt::layer())
            .init();
        let db = Database::connect(database_url).await?;
        Migrator::up(&db, None).await?;
        let setup = one(
            &db,
            "SELECT jsonb_build_object('level',log_level,'upstream',(SELECT api_key
         FROM upstreams WHERE NOT removed LIMIT 1),'redeem',(SELECT sealed_code
         FROM redeem_codes WHERE sealed_code IS NOT NULL LIMIT 1),'smtp',smtp->>'secret')
         FROM settings",
            vec![],
        )
        .await
        .map_err(|_| "无法读取系统配置")?;
        let contexts = [
            ("upstream", "upstream"),
            ("redeem", "redeem"),
            ("smtp", "smtp"),
        ];
        let key = UnboundKey::new(
            &AES_256_GCM,
            &encryption_key(contexts.iter().any(|(field, _)| setup[field].is_string()))?,
        )
        .map_err(|_| ".routir-key 必须为 32 字节")?;
        logging.reload(crate::app::filter(
            setup["level"].as_str().unwrap_or("info"),
        ))?;
        let app = App {
            db,
            logging,
            key: Arc::new(LessSafeKey::new(key)),
            http: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(12))
                .read_timeout(Duration::from_secs(180))
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
        };
        for (field, context) in contexts {
            if let Some(ciphertext) = setup[field].as_str() {
                app.open(ciphertext, context.as_bytes())
                    .map_err(|_| "无法解密已有数据，请检查 .routir-key 是否与数据库匹配")?;
            }
        }

        Ok(app)
    }
}
