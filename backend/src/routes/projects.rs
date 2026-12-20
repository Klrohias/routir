use crate::app::App;
use crate::error::Result;
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, put};
use axum::{Json, Router};
use serde_json::Value as Data;
use uuid::Uuid;

use crate::entities::projects::{Key, KeyPolicy, Ledger, Member, Page, Policy, Project, Toggle};
use crate::services::projects as service;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/ledger", get(ledger))
        .route("/api/projects/:project/members", get(members).post(member))
        .route("/api/projects/:project/policy", put(policy))
        .route("/api/projects/:project/keys/:key/policy", put(key_policy))
        .route("/api/projects", get(projects).post(save))
        .route(
            "/api/projects/:project",
            put(toggle_project).delete(delete_project),
        )
        .route("/api/projects/:project/keys", get(keys).post(create_key))
        .route(
            "/api/projects/:project/keys/:key",
            put(toggle_key).delete(delete_key),
        )
        .route("/api/projects/:project/usage", get(usage))
        .route("/api/projects/:project/months/:month", get(monthly))
}

async fn monthly(
    State(app): State<App>,
    headers: HeaderMap,
    Path((project, month)): Path<(Uuid, String)>,
) -> Result<Json<Data>> {
    service::monthly(app, headers, project, month)
        .await
        .map(Json)
}

async fn toggle_project(
    State(app): State<App>,
    headers: HeaderMap,
    Path(project): Path<Uuid>,
    Json(input): Json<Toggle>,
) -> Result<Json<Data>> {
    service::toggle_project(app, headers, project, input)
        .await
        .map(Json)
}

async fn delete_project(
    State(app): State<App>,
    headers: HeaderMap,
    Path(project): Path<Uuid>,
) -> Result<Json<Data>> {
    service::delete_project(app, headers, project)
        .await
        .map(Json)
}

async fn projects(State(app): State<App>, headers: HeaderMap) -> Result<Json<Data>> {
    service::projects(app, headers).await.map(Json)
}

async fn save(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Project>,
) -> Result<Json<Data>> {
    service::save(app, headers, input).await.map(Json)
}

async fn keys(
    State(app): State<App>,
    headers: HeaderMap,
    Path(project): Path<Uuid>,
) -> Result<Json<Data>> {
    service::keys(app, headers, project).await.map(Json)
}

async fn create_key(
    State(app): State<App>,
    headers: HeaderMap,
    Path(project): Path<Uuid>,
    Json(input): Json<Key>,
) -> Result<Json<Data>> {
    service::create_key(app, headers, project, input)
        .await
        .map(Json)
}

async fn delete_key(
    State(app): State<App>,
    headers: HeaderMap,
    Path((project, key)): Path<(Uuid, Uuid)>,
) -> Result<Json<Data>> {
    service::delete_key(app, headers, project, key)
        .await
        .map(Json)
}

async fn toggle_key(
    State(app): State<App>,
    headers: HeaderMap,
    Path((project, key)): Path<(Uuid, Uuid)>,
    Json(input): Json<Toggle>,
) -> Result<Json<Data>> {
    service::toggle_key(app, headers, (project, key), input)
        .await
        .map(Json)
}

async fn usage(
    State(app): State<App>,
    headers: HeaderMap,
    Path(project): Path<Uuid>,
    Query(page): Query<Page>,
) -> Result<Json<Data>> {
    service::usage(app, headers, project, page).await.map(Json)
}

async fn members(
    State(app): State<App>,
    headers: HeaderMap,
    Path(project): Path<Uuid>,
) -> Result<Json<Data>> {
    service::members(app, headers, project).await.map(Json)
}

async fn member(
    State(app): State<App>,
    headers: HeaderMap,
    Path(project): Path<Uuid>,
    Json(input): Json<Member>,
) -> Result<Json<Data>> {
    service::member(app, headers, project, input)
        .await
        .map(Json)
}

async fn policy(
    State(app): State<App>,
    headers: HeaderMap,
    Path(project): Path<Uuid>,
    Json(input): Json<Policy>,
) -> Result<Json<Data>> {
    service::policy(app, headers, project, input)
        .await
        .map(Json)
}

async fn key_policy(
    State(app): State<App>,
    headers: HeaderMap,
    Path((project, key)): Path<(Uuid, Uuid)>,
    Json(input): Json<KeyPolicy>,
) -> Result<Json<Data>> {
    service::key_policy(app, headers, (project, key), input)
        .await
        .map(Json)
}

async fn ledger(
    State(app): State<App>,
    headers: HeaderMap,
    Query(filter): Query<Ledger>,
) -> Result<Json<Data>> {
    service::ledger(app, headers, filter).await.map(Json)
}
