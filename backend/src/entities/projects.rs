use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
pub(crate) struct Project {
    pub(crate) id: Option<Uuid>,
    pub(crate) name: String,
    pub(crate) channel_id: Uuid,
    #[serde(default)]
    pub(crate) description: String,
}

#[derive(Deserialize)]
pub(crate) struct Key {
    pub(crate) name: String,
}

#[derive(Deserialize)]
pub(crate) struct Toggle {
    pub(crate) enabled: bool,
}

#[derive(Deserialize)]
pub(crate) struct Page {
    pub(crate) offset: Option<u32>,
    pub(crate) days: Option<i32>,
}

#[derive(Deserialize)]
pub(crate) struct Member {
    pub(crate) username: String,
    pub(crate) role: String,
}

#[derive(Deserialize)]
pub(crate) struct Policy {
    pub(crate) monthly_budget: Option<f64>,
    pub(crate) aliases: std::collections::HashMap<String, String>,
}

#[derive(Deserialize)]
pub(crate) struct KeyPolicy {
    pub(crate) name: Option<String>,
    pub(crate) enabled: Option<bool>,
    pub(crate) spending_limit: Option<f64>,
    pub(crate) expires_at: Option<chrono::DateTime<chrono::Utc>>,
    pub(crate) allowed_models: Vec<String>,
    pub(crate) allowed_protocols: Vec<String>,
}

#[derive(Deserialize)]
pub(crate) struct Ledger {
    pub(crate) project: Option<Uuid>,
    pub(crate) offset: Option<u32>,
    pub(crate) q: Option<String>,
    pub(crate) status: Option<String>,
}
