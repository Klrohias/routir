use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
pub(crate) struct Agreements {
    pub terms: Document,
    pub privacy: Document,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Document {
    pub enabled: bool,
    pub mode: String,
    pub content: String,
}

#[derive(Deserialize)]
pub(crate) struct Settings {
    pub(crate) runtime: Runtime,
    pub(crate) registration_enabled: bool,
    pub(crate) verification_enabled: bool,
    pub(crate) recovery_enabled: bool,
    pub(crate) code_minutes: i32,
    pub(crate) site_name: String,
    pub(crate) site_url: String,
    pub(crate) logo_url: String,
    pub(crate) site_description: String,
}

#[derive(Deserialize)]
pub struct Runtime {
    pub(crate) agreements: Option<Agreements>,
    pub(crate) turnstile: Option<Turnstile>,
    pub log_level: String,
    // Clearing SMTP requires an explicit null.
    #[serde(deserialize_with = "Option::deserialize")]
    pub smtp: Option<Smtp>,
}

#[derive(Deserialize, Serialize, Clone)]
pub(crate) struct Turnstile {
    pub enabled: bool,
    pub site_key: String,
    pub secret_key: String,
    pub login: bool,
    pub register: bool,
    pub redeem: bool,
}

#[derive(Deserialize)]
pub struct Smtp {
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) mode: String,
    pub(crate) username: String,
    pub(crate) from: String,
    #[serde(default)]
    pub(crate) password: String,
}
