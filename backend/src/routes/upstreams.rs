use crate::app::App;
use crate::error::Result;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::Value as Data;

use crate::entities::monitor::Target;
use crate::entities::upstreams::{Connection, Upstream};
use crate::services::upstreams as service;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/upstreams", get(upstreams).post(save_upstream))
        .route("/api/upstreams/models", post(discover))
        .route("/api/upstreams/probe", post(probe))
}

async fn probe(
    State(app): State<App>,
    headers: HeaderMap,
    Json(target): Json<Target>,
) -> Result<Json<Data>> {
    app.admin(&headers).await?;
    crate::services::probes::manual(&app, target)
        .await
        .map(Json)
}

async fn upstreams(State(app): State<App>, headers: HeaderMap) -> Result<Json<Data>> {
    service::upstreams(app, headers).await.map(Json)
}

async fn discover(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Connection>,
) -> Result<Json<Data>> {
    service::discover(app, headers, input).await.map(Json)
}

async fn save_upstream(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Upstream>,
) -> Result<Json<Data>> {
    service::save_upstream(app, headers, input).await.map(Json)
}
