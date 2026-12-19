use serde::Deserialize;

#[derive(Deserialize)]
pub(crate) struct Batch {
    pub(crate) count: usize,
    pub(crate) amount: f64,
}

#[derive(Deserialize)]
pub(crate) struct Redeem {
    pub(crate) code: String,
    pub(crate) turnstile_token: Option<String>,
}
