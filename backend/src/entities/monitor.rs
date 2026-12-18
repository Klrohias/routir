use sea_orm::FromQueryResult;
use serde::Deserialize;
use serde_json::Value as Data;
use uuid::Uuid;

#[derive(Deserialize)]
pub(crate) struct Filter {
    pub(crate) model: Option<String>,
    pub(crate) source: Option<String>,
    pub(crate) upstreams: Option<bool>,
}

#[derive(Deserialize)]
pub(crate) struct Config {
    pub(crate) enabled: bool,
    pub(crate) interval_seconds: i32,
    pub(crate) timeout_seconds: i32,
    pub(crate) targets: Vec<Target>,
}

#[derive(Deserialize)]
pub(crate) struct Target {
    pub(crate) upstream_id: Uuid,
    pub(crate) channel_id: Uuid,
    pub(crate) model: String,
    pub(crate) protocol: String,
    pub(crate) body: Data,
}

#[derive(FromQueryResult)]
pub(crate) struct Probe {
    pub(crate) upstream_id: Uuid,
    pub(crate) channel_id: Uuid,
    pub(crate) model: String,
    pub(crate) protocol: String,
    pub(crate) body: Data,
    pub(crate) timeout_seconds: i32,
    pub(crate) api_base: String,
    pub(crate) api_key: String,
    pub(crate) routed: String,
}
