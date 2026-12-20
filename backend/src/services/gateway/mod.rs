use crate::app::App;
use crate::db::{list, sql};
use crate::error::{bad, Error, Result, UNAUTHORIZED};
use crate::services::auth::bearer;
use axum::http::{HeaderMap, StatusCode};
use sea_orm::{ConnectionTrait, DatabaseConnection, FromQueryResult};
use std::time::Duration;
use uuid::Uuid;

use crate::entities::gateway::Identity;

mod http;
mod meter;
mod multipart;
mod routing;
#[cfg(test)]
mod tests;
mod usage;
mod websocket;
pub(crate) use http::forward;
pub(super) use http::native_request;
pub(super) use usage::Usage;
pub(crate) use websocket::session;
pub const PROTOCOLS: [&str; 8] = [
    "messages",
    "gemini",
    "embeddings",
    "rerank",
    "chat/completions",
    "responses",
    "images/generations",
    "images/edits",
];
const UNAVAILABLE: Error = Error(StatusCode::BAD_GATEWAY, "上游不可用");
const IDLE: Duration = Duration::from_secs(180);
fn forwarded(headers: &HeaderMap) -> Option<String> {
    headers
        .get("x-real-ip")?
        .to_str()
        .ok()?
        .parse::<std::net::IpAddr>()
        .ok()
        .map(|ip| ip.to_canonical().to_string())
}
pub(crate) async fn identity(
    app: &App,
    headers: &HeaderMap,
    peer: std::net::SocketAddr,
) -> Result<Identity> {
    let row = app
        .db
        .query_one(sql(
            "SELECT u.id AS user_id,p.id AS project_id,k.id AS key_id,c.id AS channel_id,p.aliases,
         k.allowed_models,k.allowed_protocols,NULL::uuid AS actor
         FROM api_keys k JOIN projects p ON p.id=k.project_id
         JOIN users u ON p.user_id=u.id JOIN channels c
         ON c.id=p.channel_id WHERE k.key_hash=$1 AND key_creator_active(k.project_id,k.created_by) AND (k.expires_at IS NULL OR
         k.expires_at>now()) AND p.enabled AND k.enabled AND NOT u.suspended AND c.enabled AND key_ip_ok(k.id,$2,$3)",
            vec![bearer(headers)?.into(),peer.ip().to_canonical().to_string().into(),forwarded(headers).into()],
        ))
        .await?
        .ok_or(UNAUTHORIZED)?;
    Ok(Identity::from_query_result(&row, "")?)
}

pub(crate) async fn studio_identity(
    app: &App,
    actor: Uuid,
    project: Uuid,
    key: Uuid,
    peer: std::net::SocketAddr,
    headers: &HeaderMap,
) -> Result<Identity> {
    let row = app
        .db
        .query_one(sql(
            "SELECT u.id AS user_id, p.id AS project_id, k.id AS key_id, c.id AS channel_id,
                p.aliases, k.allowed_models, k.allowed_protocols, $1::uuid AS actor
         FROM api_keys k JOIN projects p ON p.id=k.project_id
         JOIN users u ON p.user_id=u.id JOIN channels c ON c.id=p.channel_id
         WHERE (u.id=$1 OR EXISTS(SELECT 1 FROM project_members
                WHERE project_id=p.id AND user_id=$1 AND role='developer'))
           AND p.id=$2 AND k.id=$3 AND key_creator_active(k.project_id,k.created_by) AND (k.expires_at IS NULL OR k.expires_at>now())
           AND p.enabled AND k.enabled AND NOT u.suspended AND c.enabled AND key_ip_ok(k.id,$4,$5)",
            vec![
                actor.into(),
                project.into(),
                key.into(),
                peer.ip().to_canonical().to_string().into(),
                forwarded(headers).into(),
            ],
        ))
        .await?
        .ok_or(bad("请检查项目、密钥与渠道状态"))?;
    Ok(Identity::from_query_result(&row, "")?)
}

pub(crate) async fn project_catalog(app: &App, project: Uuid, key: Uuid) -> Result {
    list(&app.db,"SELECT names.label AS model,jsonb_agg(DISTINCT protocol) AS protocols FROM projects p
    JOIN channels c ON c.id=p.channel_id AND c.enabled AND p.enabled
    JOIN upstreams u ON u.channel_id=c.id AND u.enabled
    JOIN model_prices mp ON u.models ? mp.model
    JOIN api_keys k ON k.project_id=p.id AND k.id=$2 AND k.enabled AND (k.expires_at IS NULL OR k.expires_at>now())
    CROSS JOIN LATERAL jsonb_array_elements_text(coalesce(u.model_protocols->mp.model,u.protocols)) protocol
    CROSS JOIN LATERAL (SELECT mp.model AS label WHERE NOT p.aliases ? mp.model UNION ALL SELECT key FROM jsonb_each_text(p.aliases) WHERE value=mp.model) names
    WHERE p.id=$1 AND (k.allowed_models='[]' OR k.allowed_models ? mp.model) AND (k.allowed_protocols='[]' OR k.allowed_protocols ? protocol)
    GROUP BY names.label ORDER BY names.label",vec![project.into(),key.into()]).await
}

pub(super) async fn cleanup(cleanup: DatabaseConnection) {
    loop {
        if let Err(error) = cleanup
            .execute_unprepared(
                "SELECT settle_request(id,'expired',0,0,true,false,0,0,0,NULL,NULL,NULL)
         FROM usage_logs WHERE finished_at IS NULL AND heartbeat<clock_timestamp()-interval
         '15 minutes' ORDER BY user_id LIMIT 100",
            )
            .await
        {
            tracing::error!("hold cleanup: {error}");
        }
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}
