use crate::app::App;
use crate::error::Result;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde_json::Value as Data;
use uuid::Uuid;

use crate::entities::redeem::{Batch, Redeem};
use crate::services::redeem as service;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/redeem-codes", get(codes).post(generate))
        .route("/api/redeem-codes/used", delete(clear_used))
        .route("/api/redeem-codes/:id", delete(remove))
        .route("/api/redeem", post(redeem))
}

async fn clear_used(State(app): State<App>, headers: HeaderMap) -> Result<Json<Data>> {
    service::remove(app, headers, None).await.map(Json)
}

async fn remove(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Data>> {
    service::remove(app, headers, Some(id)).await.map(Json)
}

async fn generate(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Batch>,
) -> Result<Json<Data>> {
    service::generate(app, headers, input).await.map(Json)
}

async fn codes(State(app): State<App>, headers: HeaderMap) -> Result<Json<Data>> {
    service::codes(app, headers).await.map(Json)
}

async fn redeem(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Redeem>,
) -> Result<Json<Data>> {
    service::redeem(app, headers, input).await.map(Json)
}
