pub mod accounts;
pub mod auth;
pub mod catalog;
pub mod channels;
pub mod crypto;
pub mod gateway;
pub mod mail;
pub mod monitor;
mod notifications;
pub mod operations;
pub mod prices;
pub mod pricing;
pub mod probes;
pub mod projects;
pub mod redeem;
pub mod reports;
pub mod settings;
pub mod turnstile;
pub mod upstreams;
mod validation;

pub fn start_workers(app: &crate::app::App) {
    tokio::spawn(notifications::worker(app.clone()));
    tokio::spawn(probes::worker(app.clone()));
    tokio::spawn(gateway::cleanup(app.db.clone()));
}
