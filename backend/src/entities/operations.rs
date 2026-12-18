use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Deserialize, Serialize)]
pub struct Config {
    pub failures: u32,
    pub cooldown: u32,
    pub retries: u32,
    pub low_balance: f64,
    pub budget_percent: u32,
    pub upstream_alerts: bool,
    pub email: bool,
    pub alert_minutes: u32,
    pub proxies: Vec<String>,
    pub reserve_factor: f64,
    pub default_output: u32,
    pub image_tokens: u32,
}

#[derive(Deserialize)]
pub struct Rule {
    pub scope: String,
    pub target: Uuid,
    pub rpm: u32,
    pub tpm: u32,
    pub concurrency: u32,
    pub daily: f64,
    pub networks: Vec<String>,
}

#[derive(Deserialize)]
pub struct Cost {
    #[serde(default)]
    pub clear: bool,
    pub upstream_id: Uuid,
    pub model: String,
    pub input: f64,
    pub output: f64,
    pub cached: Option<f64>,
    pub image: Option<f64>,
    pub per_image: Option<f64>,
}

#[derive(Deserialize)]
pub struct Resource {
    pub kind: String,
    pub target: String,
    pub action: String,
}

#[derive(Deserialize)]
pub struct Resolution {
    pub id: Uuid,
    pub reason: String,
    pub refund: Option<f64>,
}

#[derive(Deserialize)]
pub struct Filter {
    pub offset: Option<u32>,
    pub q: Option<String>,
    pub days: Option<u32>,
    pub status: Option<String>,
}

#[derive(Deserialize)]
pub struct KeyGuard {
    pub daily: Option<f64>,
    pub networks: Vec<String>,
}
