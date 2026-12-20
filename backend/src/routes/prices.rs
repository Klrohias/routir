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
        .route("/api/prices/tools", get(tools).post(update_tools))
        .route("/api/prices/preview", post(preview))
        .route("/api/prices/sync", get(diff).post(sync))
        .route("/api/prices/batches", get(batches))
        .route("/api/prices/batches/:id/revert", post(revert))
        .route("/api/prices/versions", get(versions))
        .route("/api/prices/rollback/:revision", post(rollback))
}

async fn tools(State(app): State<App>, headers: HeaderMap) -> Result<Json<Data>> {
    service::tools(app, headers).await.map(Json)
}

async fn update_tools(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<service::ToolUpdate>,
) -> Result<Json<Data>> {
    service::update_tools(app, headers, input).await.map(Json)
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

#[derive(serde::Deserialize)]
struct SyncQuery {
    source: Option<String>,
}

async fn diff(
    State(app): State<App>,
    headers: HeaderMap,
    axum::extract::Query(query): axum::extract::Query<SyncQuery>,
) -> Result<Json<Data>> {
    service::sync(app, headers, query.source, None)
        .await
        .map(Json)
}

async fn batches(State(app): State<App>, headers: HeaderMap) -> Result<Json<Data>> {
    service::batches(app, headers).await.map(Json)
}
async fn revert(
    State(app): State<App>,
    headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<uuid::Uuid>,
) -> Result<Json<Data>> {
    service::revert(app, headers, id).await.map(Json)
}
async fn sync(
    State(app): State<App>,
    headers: HeaderMap,
    axum::extract::Query(query): axum::extract::Query<SyncQuery>,
    Json(input): Json<Data>,
) -> Result<Json<Data>> {
    service::sync(app, headers, query.source, Some(input))
        .await
        .map(Json)
}
async fn versions(
    State(app): State<App>,
    headers: HeaderMap,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Result<Json<Data>> {
    service::versions(
        app,
        headers,
        params.get("model").cloned().unwrap_or_default(),
    )
    .await
    .map(Json)
}
async fn rollback(
    State(app): State<App>,
    headers: HeaderMap,
    axum::extract::Path(revision): axum::extract::Path<uuid::Uuid>,
) -> Result<Json<Data>> {
    service::rollback(app, headers, revision).await.map(Json)
}
