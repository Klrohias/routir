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
        .route("/v1/messages", post(proxy))
        .route("/v1beta/models/:operation", post(gemini))
        .route("/v1beta/models", get(gemini_models))
        .route("/v1/models/:operation", post(gemini))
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
    mut headers: HeaderMap,
) -> Result<Json<Data>> {
    let anthropic = headers.contains_key("x-api-key") || headers.contains_key("anthropic-version");
    native_auth(&mut headers, "x-api-key", None)?;
    let user = identity(&app, &headers, peer).await?;
    let entries = project_catalog(&app, user.project_id, user.key_id).await?;
    if anthropic {
        let data:Vec<_>=entries.as_array().ok_or(INTERNAL)?.iter().filter(|item|supports(item,"messages"))
            .map(|item|json!({"id":item["model"],"display_name":item["model"],"type":"model","created_at":"1970-01-01T00:00:00Z"})).collect();
        return Ok(Json(
            json!({"data":data,"has_more":false,"first_id":data.first().map(|row|&row["id"]),"last_id":data.last().map(|row|&row["id"])}),
        ));
    }
    let data: Vec<_> = entries
        .as_array()
        .ok_or(INTERNAL)?
        .iter()
        .map(|item| json!({"id":item["model"],"object":"model","created":0,"owned_by":"routir"}))
        .collect();
    Ok(Json(json!({"object":"list","data":data})))
}

fn supports(item: &Data, protocol: &str) -> bool {
    item["protocols"]
        .as_array()
        .is_some_and(|items| items.iter().any(|value| value == protocol))
}

async fn gemini_models(
    State(app): State<App>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
    mut headers: HeaderMap,
) -> Result<Json<Data>> {
    native_auth(&mut headers, "x-goog-api-key", params.get("key").cloned())?;
    let user = identity(&app, &headers, peer).await?;
    let entries = project_catalog(&app, user.project_id, user.key_id).await?;
    let models:Vec<_>=entries.as_array().ok_or(INTERNAL)?.iter().filter(|item|supports(item,"gemini"))
        .map(|item|json!({"name":format!("models/{}",item["model"].as_str().unwrap_or_default()),"displayName":item["model"],"supportedGenerationMethods":["generateContent","streamGenerateContent"]})).collect();
    Ok(Json(json!({"models":models})))
}

async fn proxy(
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    State(app): State<App>,
    OriginalUri(uri): OriginalUri,
    mut headers: HeaderMap,
    raw: Bytes,
) -> Result<Response> {
    if uri.path() == "/v1/messages" {
        native_auth(&mut headers, "x-api-key", None)?;
    }
    let user = identity(&app, &headers, peer).await?;
    forward(
        &app,
        user,
        &headers,
        raw,
        uri.path().trim_start_matches("/v1/"),
        if uri.path() == "/v1/messages" {
            None
        } else {
            uri.query()
        },
    )
    .await
}

fn native_auth(headers: &mut HeaderMap, field: &'static str, query: Option<String>) -> Result<()> {
    let key = headers.remove(field);
    if let Some(value) = key
        .as_ref()
        .and_then(|value| value.to_str().ok())
        .or(query.as_deref())
    {
        headers.insert(
            header::AUTHORIZATION,
            format!("Bearer {value}")
                .parse()
                .map_err(|_| crate::error::UNAUTHORIZED)?,
        );
    }
    Ok(())
}

async fn gemini(
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    State(app): State<App>,
    Path(operation): Path<String>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
    mut headers: HeaderMap,
    Json(mut body): Json<Data>,
) -> Result<Response> {
    let (model, method) = operation.rsplit_once(':').ok_or(MISSING)?;
    if !matches!(method, "generateContent" | "streamGenerateContent") {
        return Err(MISSING);
    }
    native_auth(&mut headers, "x-goog-api-key", params.get("key").cloned())?;
    let user = identity(&app, &headers, peer).await?;
    let object = body
        .as_object_mut()
        .ok_or(crate::error::bad("请求体必须是 JSON 对象"))?;
    object.insert("model".into(), json!(model));
    object.insert("stream".into(), json!(method == "streamGenerateContent"));
    forward(
        &app,
        user,
        &headers,
        body.to_string().into(),
        "gemini",
        None,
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
        "messages" => "messages",
        "gemini" => "gemini",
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
