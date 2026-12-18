use crate::{app::App, web};
use axum::{routing::get, Json, Router};
use serde_json::json;

mod accounts;
mod catalog;
mod channels;
mod gateway;
mod monitor;
mod operations;
mod prices;
mod projects;
mod redeem;
mod settings;
mod upstreams;

pub fn router(app: App) -> Router {
    Router::new()
        .route("/health", get(|| async { Json(json!({"ok":true})) }))
        .merge(accounts::routes())
        .merge(catalog::routes())
        .merge(channels::routes())
        .merge(gateway::routes())
        .merge(monitor::routes())
        .merge(prices::routes())
        .merge(projects::routes())
        .merge(redeem::routes())
        .merge(settings::routes())
        .merge(upstreams::routes())
        .merge(operations::routes())
        .route_layer(axum::middleware::from_fn_with_state(
            app.clone(),
            operations::audit,
        ))
        .fallback(web::serve)
        .with_state(app)
}
