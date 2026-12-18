use crate::app::App;
use crate::error::Result;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::Value as Data;

use crate::entities::channels::Channel;
use crate::services::channels as service;

pub fn routes() -> Router<App> {
    Router::new().route("/api/channels", get(channels).post(save_channel))
}

async fn channels(State(app): State<App>, headers: HeaderMap) -> Result<Json<Data>> {
    service::channels(app, headers).await.map(Json)
}

async fn save_channel(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Channel>,
) -> Result<Json<Data>> {
    service::save_channel(app, headers, input).await.map(Json)
}
