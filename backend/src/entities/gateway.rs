use sea_orm::FromQueryResult;
use serde::Deserialize;
use serde_json::Value as Data;
use uuid::Uuid;

#[derive(FromQueryResult)]
pub(crate) struct Identity {
    pub(crate) user_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) key_id: Uuid,
    pub(crate) channel_id: Uuid,
    pub(crate) aliases: Data,
    pub(crate) allowed_models: Data,
    pub(crate) allowed_protocols: Data,
    pub(crate) actor: Option<Uuid>,
}

#[derive(FromQueryResult)]
pub(crate) struct Route {
    pub(crate) id: Uuid,
    pub(crate) api_base: String,
    pub(crate) api_key: String,
    pub(crate) model_mapping: Data,
    pub(crate) expression: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct ModelQuery {
    pub(crate) key: Uuid,
}
