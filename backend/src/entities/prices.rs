use chrono::Utc;
use serde::Deserialize;
use serde_json::Value as Data;
use std::collections::HashMap;

#[derive(Deserialize)]
pub(crate) struct Preview {
    pub(crate) expression: String,
    pub(crate) tokens: Tokens,
    #[serde(default)]
    pub(crate) context: Context,
}

#[derive(Deserialize)]
pub(crate) struct Price {
    #[serde(default)]
    pub(crate) extras: Extras,
    pub(crate) expression: Option<String>,
    pub(crate) model: String,
    pub(crate) input_price: Option<f64>,
    pub(crate) output_price: Option<f64>,
    pub(crate) image_input_price: Option<f64>,
    pub(crate) per_image: Option<f64>,
    pub(crate) cached_price: Option<f64>,
    #[serde(default)]
    pub(crate) tiers: Vec<Data>,
}

#[derive(Default, Deserialize, serde::Serialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Extras {
    pub write: Option<f64>,
    pub write_1h: Option<f64>,
    pub tools: std::collections::BTreeMap<String, f64>,
    pub images: std::collections::BTreeMap<String, f64>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Context {
    pub now: chrono::DateTime<Utc>,
    pub body: Data,
    pub headers: HashMap<String, String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Tokens {
    pub p: i64,
    pub c: i64,
    pub cr: i64,
    pub cc: i64,
    pub cc1h: i64,
    pub cc12h: i64,
    pub img: i64,
    pub img_cr: i64,
    pub img_o: i64,
    pub ai: i64,
    pub ao: i64,
    pub image_count: i64,
}
