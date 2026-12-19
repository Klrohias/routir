use sea_orm::FromQueryResult;
use serde::Deserialize;
use uuid::Uuid;

#[derive(FromQueryResult)]
pub struct User {
    pub id: Uuid,
    pub admin: bool,
}

#[derive(Deserialize)]
pub(crate) struct Email {
    pub(crate) email: String,
}

#[derive(Deserialize)]
pub(crate) struct Registration {
    pub(crate) turnstile_token: Option<String>,
    pub(crate) accepted_version: Option<String>,
    pub(crate) username: String,
    pub(crate) email: String,
    pub(crate) password: String,
    pub(crate) code: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct Login {
    pub(crate) turnstile_token: Option<String>,
    pub(crate) identifier: String,
    pub(crate) password: String,
}

#[derive(Deserialize)]
pub(crate) struct Update {
    pub(crate) balance: Option<f64>,
    pub(crate) previous_balance: Option<f64>,
    pub(crate) username: String,
    pub(crate) email: String,
    pub(crate) password: Option<String>,
    pub(crate) role: String,
    pub(crate) suspended: bool,
}

#[derive(Deserialize)]
pub(crate) struct Reset {
    pub(crate) email: String,
    pub(crate) code: String,
    pub(crate) password: String,
}

#[derive(Deserialize)]
pub(crate) struct Profile {
    pub(crate) username: String,
    pub(crate) email: String,
    pub(crate) current_password: String,
    pub(crate) password: Option<String>,
    pub(crate) code: Option<String>,
}
