use crate::app::App;
use crate::error::Result;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::Value as Data;

use crate::entities::catalog::Estimate;
use crate::services::catalog as service;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/catalog", get(catalog))
        .route("/api/catalog/estimate", post(estimate_price))
}

async fn catalog(State(app): State<App>, headers: HeaderMap) -> Result<Json<Data>> {
    service::catalog(app, headers).await.map(Json)
}

async fn estimate_price(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Estimate>,
) -> Result<Json<Data>> {
    service::estimate_price(app, headers, input).await.map(Json)
}
