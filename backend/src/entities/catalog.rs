use super::prices::Tokens;
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
pub(crate) struct Estimate {
    pub(crate) channel_id: Uuid,
    pub(crate) model: String,
    pub(crate) protocol: String,
    pub(crate) tokens: Tokens,
}
