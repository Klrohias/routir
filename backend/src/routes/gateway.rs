use crate::app::App;
use crate::error::{Result, INTERNAL, MISSING};
use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocketUpgrade};
use axum::extract::{ConnectInfo, DefaultBodyLimit, OriginalUri, Path, State};
use axum::http::{header, HeaderMap};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value as Data};
use std::net::SocketAddr;
use uuid::Uuid;

use crate::{
    entities::gateway::ModelQuery,
    services::{
        gateway::{forward, identity, project_catalog, session, studio_identity},
        projects,
    },
};
pub fn routes() -> Router<App> {
    Router::new()
        .route("/v1/chat/completions", post(proxy))
        .route("/v1/responses", post(proxy).get(upgrade))
        .route("/v1/images/generations", post(proxy))
        .route("/v1/images/edits", post(proxy))
        .route("/v1/embeddings", post(proxy))
        .route("/v1/rerank", post(proxy))
        .route("/v1/models", get(models))
        .route("/api/projects/:project/models", get(project_models))
        .route("/api/projects/:project/studio/:key/:mode", post(studio))
        .layer(DefaultBodyLimit::max(32 * 1024 * 1024))
}

async fn models(
    State(app): State<App>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Result<Json<Data>> {
    let user = identity(&app, &headers, peer).await?;
    let entries = project_catalog(&app, user.project_id, user.key_id).await?;
    let data: Vec<_> = entries
        .as_array()
        .ok_or(INTERNAL)?
        .iter()
        .map(|item| json!({"id":item["model"],"object":"model","created":0,"owned_by":"routir"}))
        .collect();
    Ok(Json(json!({"object":"list","data":data})))
}

async fn proxy(
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    State(app): State<App>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
    raw: Bytes,
) -> Result<Response> {
    let user = identity(&app, &headers, peer).await?;
    forward(
        &app,
        user,
        &headers,
        raw,
        uri.path().trim_start_matches("/v1/"),
        uri.query(),
    )
    .await
}

async fn project_models(
    State(app): State<App>,
    headers: HeaderMap,
    Path(project): Path<Uuid>,
    axum::extract::Query(filter): axum::extract::Query<ModelQuery>,
) -> Result<Json<Data>> {
    projects::authorize(&app, &headers, project).await?;
    project_catalog(&app, project, filter.key).await.map(Json)
}

async fn studio(
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    State(app): State<App>,
    headers: HeaderMap,
    Path((project, key, mode)): Path<(Uuid, Uuid, String)>,
    raw: Bytes,
) -> Result<Response> {
    let user = app.user(&headers).await?;
    let protocol = match mode.as_str() {
        "chat" => "chat/completions",
        "responses" => "responses",
        "generate" => "images/generations",
        "embeddings" => "embeddings",
        "rerank" => "rerank",
        "edit" => "images/edits",
        _ => return Err(MISSING),
    };
    let actor = studio_identity(&app, user.id, project, key, peer, &headers).await?;
    let mut safe_headers = HeaderMap::new();
    if let Some(value) = headers.get(header::CONTENT_TYPE) {
        safe_headers.insert(header::CONTENT_TYPE, value.clone());
    }
    forward(&app, actor, &safe_headers, raw, protocol, None).await
}

async fn upgrade(
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    State(app): State<App>,
    headers: HeaderMap,
    OriginalUri(uri): OriginalUri,
    ws: WebSocketUpgrade,
) -> Result<Response> {
    identity(&app, &headers, peer).await?;
    Ok(ws
        .max_message_size(32 * 1024 * 1024)
        .on_upgrade(move |mut client| async move {
            if let Err(error) = session(&mut client, &app, &headers, uri.query(), peer).await {
                let event = json!({
                    "type": "error",
                    "status": error.0.as_u16(),
                    "error": {"message": error.1}
                });
                let _ = client.send(Message::Text(event.to_string())).await;
            }
            let _ = client.close().await;
        }))
}
