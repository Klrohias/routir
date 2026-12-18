use crate::{
    app::App,
    db::sql,
    entities::operations::*,
    error::Result,
    services::{operations, reports},
};
use axum::{
    extract::{Path, Query, Request, State},
    http::{HeaderMap, Method},
    middleware::Next,
    response::Response,
    routing::{get, post, put},
    Json, Router,
};
use sea_orm::ConnectionTrait;
use serde_json::{json, Value as Data};
use uuid::Uuid;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/ops/:page", get(report))
        .route("/api/ops/config", put(config))
        .route("/api/ops/rule", put(rule))
        .route("/api/ops/cost", put(cost))
        .route("/api/ops/resource", post(resource))
        .route("/api/ops/resolve", post(resolve))
        .route("/api/notices/read", post(read))
        .route("/api/projects/:project/keys/:key/rotate", post(rotate))
        .route("/api/projects/:project/keys/:key/guard", put(guard))
}

pub async fn audit(State(app): State<App>, request: Request, next: Next) -> Result<Response> {
    let path = request.uri().path().to_owned();
    let method = request.method().clone();
    let area = path.split('/').nth(2).unwrap_or_default();
    if method == Method::GET
        || !path.starts_with("/api/")
        || !matches!(
            area,
            "ops"
                | "users"
                | "channels"
                | "upstreams"
                | "prices"
                | "settings"
                | "monitor"
                | "redeem-codes"
        )
    {
        return Ok(next.run(request).await);
    }
    let actor = app.admin(request.headers()).await?;
    let id = Uuid::new_v4();
    let (parts, body) = request.into_parts();
    let bytes = axum::body::to_bytes(body, 2 * 1024 * 1024)
        .await
        .map_err(|_| crate::error::bad("管理请求过大"))?;
    let payload = serde_json::from_slice::<Data>(&bytes).unwrap_or_default();
    let target = [
        "action",
        "clear",
        "kind",
        "scope",
        "target",
        "id",
        "model",
        "upstream_id",
        "username",
        "name",
        "count",
        "amount",
        "balance",
        "refund",
        "reason",
        "rpm",
        "tpm",
        "daily",
        "concurrency",
        "input",
        "output",
        "failures",
        "cooldown",
        "retries",
        "budget_percent",
        "low_balance",
        "upstream_alerts",
        "reserve_factor",
        "role",
        "suspended",
        "enabled",
    ]
    .into_iter()
    .filter_map(|key| {
        payload
            .get(key)
            .filter(|value| {
                value.is_number()
                    || value.is_boolean()
                    || (value.is_string() && !matches!(key, "input" | "output"))
            })
            .map(|value| format!("{key}={value}"))
    })
    .collect::<Vec<_>>()
    .join(" ");
    app.db.execute(sql("INSERT INTO audit_events(id,actor,username,method,path,target) SELECT $1,id,username,$3,$4,left($5,1024) FROM users WHERE id=$2",
        vec![id.into(),actor.into(),method.to_string().into(),path.into(),target.into()])).await?;
    let response = next.run(Request::from_parts(parts, bytes.into())).await;
    if let Err(error) = app
        .db
        .execute(sql(
            "UPDATE audit_events SET status=$2 WHERE id=$1",
            vec![id.into(), i32::from(response.status().as_u16()).into()],
        ))
        .await
    {
        tracing::error!(%error,"audit result")
    }
    Ok(response)
}

async fn report(
    State(app): State<App>,
    headers: HeaderMap,
    Path(page): Path<String>,
    Query(filter): Query<Filter>,
) -> Result<Json<Data>> {
    let user = app.user(&headers).await?;
    reports::load(&app, user, &page, filter).await.map(Json)
}
async fn read(State(app): State<App>, headers: HeaderMap) -> Result<Json<Data>> {
    let user = app.user(&headers).await?;
    app.db
        .execute(sql(
            "UPDATE notices SET read_at=now() WHERE user_id=$1 AND read_at IS NULL",
            vec![user.id.into()],
        ))
        .await?;
    Ok(Json(json!({})))
}
async fn config(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Config>,
) -> Result<Json<Data>> {
    app.admin(&headers).await?;
    operations::config(&app, input).await.map(Json)
}
async fn rule(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Rule>,
) -> Result<Json<Data>> {
    app.admin(&headers).await?;
    operations::rule(&app, input).await.map(Json)
}
async fn cost(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Cost>,
) -> Result<Json<Data>> {
    app.admin(&headers).await?;
    operations::cost(&app, input).await.map(Json)
}
async fn resource(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Resource>,
) -> Result<Json<Data>> {
    app.admin(&headers).await?;
    operations::resource(&app, input).await.map(Json)
}
async fn resolve(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Resolution>,
) -> Result<Json<Data>> {
    let actor = app.admin(&headers).await?;
    operations::resolve(&app, actor, input).await.map(Json)
}
async fn rotate(
    State(app): State<App>,
    headers: HeaderMap,
    Path((project, key)): Path<(Uuid, Uuid)>,
) -> Result<Json<Data>> {
    let owner = app.user(&headers).await?;
    let secret = format!("rk_{}", crate::services::crypto::random());
    operations::update_key(&app, owner.id, project, key, Some(&secret), None).await?;
    Ok(Json(json!({"key":secret})))
}
async fn guard(
    State(app): State<App>,
    headers: HeaderMap,
    Path((project, key)): Path<(Uuid, Uuid)>,
    Json(input): Json<KeyGuard>,
) -> Result<Json<Data>> {
    let owner = app.user(&headers).await?;
    operations::update_key(&app, owner.id, project, key, None, Some(input))
        .await
        .map(Json)
}
