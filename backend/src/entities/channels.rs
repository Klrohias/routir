use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
pub(crate) struct Channel {
    pub(crate) id: Option<Uuid>,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) description: String,
    pub(crate) multiplier: f64,
    pub(crate) enabled: Option<bool>,
}
