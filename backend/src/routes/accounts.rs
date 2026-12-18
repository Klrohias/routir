use crate::app::App;
use crate::error::Result;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde_json::Value as Data;
use uuid::Uuid;

use crate::entities::accounts::{Email, Login, Profile, Registration, Reset, Update};
use crate::services::accounts as service;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/auth/register", post(register))
        .route("/api/auth/code", post(send_code))
        .route("/api/auth/login", post(login))
        .route("/api/auth/logout", post(logout))
        .route("/api/me", get(me).put(profile))
        .route("/api/auth/reset-code", post(reset_code))
        .route("/api/auth/reset", post(reset))
        .route("/api/me/code", post(change_code))
        .route("/api/users", get(users).post(create_user))
        .route("/api/users/:id", put(update_user).delete(delete_user))
}

async fn send_code(State(app): State<App>, Json(input): Json<Email>) -> Result<Json<Data>> {
    service::send_code(app, input).await.map(Json)
}

async fn change_code(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Email>,
) -> Result<Json<Data>> {
    service::change_code(app, headers, input).await.map(Json)
}

async fn reset_code(State(app): State<App>, Json(input): Json<Email>) -> Result<Json<Data>> {
    service::reset_code(app, input).await.map(Json)
}

async fn register(State(app): State<App>, Json(input): Json<Registration>) -> Result<Json<Data>> {
    service::register(app, input).await.map(Json)
}

async fn login(State(app): State<App>, Json(input): Json<Login>) -> Result<Json<Data>> {
    service::login(app, input).await.map(Json)
}

async fn logout(State(app): State<App>, headers: HeaderMap) -> Result<Json<Data>> {
    service::logout(app, headers).await.map(Json)
}

async fn me(State(app): State<App>, headers: HeaderMap) -> Result<Json<Data>> {
    service::me(app, headers).await.map(Json)
}

async fn users(State(app): State<App>, headers: HeaderMap) -> Result<Json<Data>> {
    service::users(app, headers).await.map(Json)
}

async fn create_user(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Update>,
) -> Result<Json<Data>> {
    service::save_user(app, headers, None, input)
        .await
        .map(Json)
}

async fn delete_user(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Data>> {
    service::delete_user(app, headers, id).await.map(Json)
}

async fn update_user(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(input): Json<Update>,
) -> Result<Json<Data>> {
    service::save_user(app, headers, Some(id), input)
        .await
        .map(Json)
}

async fn reset(State(app): State<App>, Json(input): Json<Reset>) -> Result<Json<Data>> {
    service::reset(app, input).await.map(Json)
}

async fn profile(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Profile>,
) -> Result<Json<Data>> {
    service::profile(app, headers, input).await.map(Json)
}
