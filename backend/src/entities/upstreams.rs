use serde::Deserialize;
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Deserialize)]
pub(crate) struct Upstream {
    pub(crate) id: Option<Uuid>,
    pub(crate) name: String,
    pub(crate) channel_id: Uuid,
    pub(crate) protocols: Vec<String>,
    pub(crate) api_base: String,
    pub(crate) api_key: Option<String>,
    pub(crate) priority: i32,
    pub(crate) weight: i32,
    pub(crate) models: Vec<String>,
    #[serde(default)]
    pub(crate) model_mapping: HashMap<String, String>,
    #[serde(default)]
    pub(crate) model_protocols: HashMap<String, Vec<String>>,
    #[serde(default)]
    pub(crate) model_capabilities: HashMap<String, Vec<String>>,
    pub(crate) enabled: Option<bool>,
}

#[derive(Deserialize)]
pub(crate) struct Connection {
    pub(crate) protocol: Option<String>,
    pub(crate) id: Option<Uuid>,
    pub(crate) api_base: String,
    pub(crate) api_key: Option<String>,
}
