use crate::app::App;
use crate::error::Result;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::Value as Data;

use crate::entities::settings::{Settings, Smtp};
use crate::services::settings as service;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/settings", get(settings).put(update_settings))
        .route("/api/settings/runtime", get(read))
        .route("/api/settings/smtp/test", post(test))
}

async fn settings(State(app): State<App>) -> Result<Json<Data>> {
    service::settings(app).await.map(Json)
}

async fn update_settings(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Settings>,
) -> Result<Json<Data>> {
    service::update_settings(app, headers, input)
        .await
        .map(Json)
}

async fn read(State(app): State<App>, headers: HeaderMap) -> Result<Json<Data>> {
    service::read(app, headers).await.map(Json)
}

async fn test(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Smtp>,
) -> Result<Json<Data>> {
    service::test(app, headers, input).await.map(Json)
}
