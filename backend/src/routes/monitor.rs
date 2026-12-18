use crate::app::App;
use crate::error::Result;
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::Value as Data;

use crate::entities::monitor::{Config, Filter};
use crate::services::monitor as service;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/monitor", get(stats))
        .route("/api/monitor/stop", post(stop))
        .route("/api/monitor/config", get(config).put(save))
}

async fn stats(
    State(app): State<App>,
    headers: HeaderMap,
    Query(filter): Query<Filter>,
) -> Result<Json<Data>> {
    service::stats(app, headers, filter).await.map(Json)
}

async fn stop(State(app): State<App>, headers: HeaderMap) -> Result<Json<Data>> {
    service::stop(app, headers).await.map(Json)
}

async fn config(State(app): State<App>, headers: HeaderMap) -> Result<Json<Data>> {
    service::config(app, headers).await.map(Json)
}

async fn save(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Config>,
) -> Result<Json<Data>> {
    service::save(app, headers, input).await.map(Json)
}
