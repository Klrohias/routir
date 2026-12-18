use crate::app::App;
use crate::error::Result;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::Value as Data;

use crate::entities::prices::{Preview, Price};
use crate::services::prices as service;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/prices", get(prices).post(save_price))
        .route("/api/prices/preview", post(preview))
        .route("/api/prices/sync", post(sync))
}

async fn prices(State(app): State<App>, headers: HeaderMap) -> Result<Json<Data>> {
    service::prices(app, headers).await.map(Json)
}

async fn preview(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Preview>,
) -> Result<Json<Data>> {
    service::preview(app, headers, input).await.map(Json)
}

async fn save_price(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Price>,
) -> Result<Json<Data>> {
    service::save_price(app, headers, input).await.map(Json)
}

async fn sync(State(app): State<App>, headers: HeaderMap) -> Result<Json<Data>> {
    service::sync(app, headers).await.map(Json)
}
