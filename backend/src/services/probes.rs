use crate::app::App;
use crate::db::sql;
use crate::error::{bad, Result};
use axum::http::{header, HeaderValue};
use sea_orm::{ConnectionTrait, FromQueryResult};
use serde_json::{json, Value as Data};
use std::time::{Duration, Instant};
use tokio::time::timeout;

use super::gateway::Usage;
use crate::entities::monitor::{Probe, Target};
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, Message as Frame},
};
pub(super) fn validate_body(body: &Data) -> Result<()> {
    if body.as_object().is_none_or(|obj| obj.is_empty())
        || body.to_string().len() > 65536
        || body.get("model").is_some()
    {
        return Err(bad("请填写不含 model 的 JSON 对象，最多 64 KiB"));
    }
    Ok(())
}

pub(crate) async fn manual(app: &App, target: Target) -> Result {
    validate_body(&target.body)?;
    let row = app
        .db
        .query_one(sql(
            "SELECT id AS upstream_id, channel_id, api_base, api_key, $3::text AS model,
                $4::text AS protocol, $5::jsonb AS body, 30::int AS timeout_seconds,
                coalesce(model_mapping->>$3::text,$3) AS routed
         FROM upstreams WHERE id=$1 AND archived_at IS NULL AND channel_id=$2 AND models ? $3::text
           AND coalesce(model_protocols->$3::text,protocols) ?
               (CASE WHEN $4='responses.ws' THEN 'responses' ELSE $4 END)",
            vec![
                target.upstream_id.into(),
                target.channel_id.into(),
                target.model.into(),
                target.protocol.into(),
                target.body.into(),
            ],
        ))
        .await?
        .ok_or(bad("上游未配置此模型或协议，请刷新后重试"))?;
    Probe::from_query_result(&row, "")?.run(app, false).await
}

pub async fn worker(app: App) {
    let mut cleanup = tokio::time::interval(Duration::from_secs(3600));
    let mut jobs = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            _=cleanup.tick()=>{if let Err(e)=app.db.execute_unprepared("DELETE FROM probe_results WHERE finished_at<now()-interval '48 hours'").await{tracing::warn!("monitor cleanup: {e}")}},
            _=tokio::time::sleep(Duration::from_secs(3))=>{},
            Some(_)=jobs.join_next()=>{}
        }
        while jobs.len() < 4 {
            // The claim and next deadline are committed before any network I/O.
            let row=app.db.query_one(sql(r#"WITH due AS (
              SELECT t.*,c.interval_seconds,c.timeout_seconds FROM probe_targets t
              JOIN probe_config c ON c.enabled
              JOIN probe_routes r USING(upstream_id,channel_id,model,protocol)
              WHERE t.next_run<=now() ORDER BY t.next_run LIMIT 1 FOR UPDATE OF t SKIP LOCKED
            ), claimed AS (
              UPDATE probe_targets t SET next_run=now()+make_interval(secs=>d.interval_seconds)
              FROM due d WHERE (t.upstream_id,t.channel_id,t.model,t.protocol)=(d.upstream_id,d.channel_id,d.model,d.protocol)
              RETURNING t.*,d.timeout_seconds
            ) SELECT c.*,u.api_base,u.api_key,coalesce(u.model_mapping->>c.model,c.model) AS routed
              FROM claimed c JOIN upstreams u ON u.id=c.upstream_id"#,vec![])).await;
            let job = match row {
                Ok(None) => break,
                Ok(Some(row)) => Probe::from_query_result(&row, ""),
                Err(err) => Err(err),
            };
            match job {
                Ok(job) => {
                    let app = app.clone();
                    jobs.spawn(async move {
                        if let Err(e) = job.run(&app, true).await {
                            tracing::warn!("monitor result: {e:?}")
                        }
                    });
                }
                Err(e) => {
                    tracing::warn!("monitor scheduling: {e}");
                    break;
                }
            }
        }
    }
}

impl Probe {
    async fn run(mut self, app: &App, scheduled: bool) -> Result {
        self.body["model"] = json!(self.routed);
        let start = Instant::now();
        let mut usage = Usage::default();
        let mut first = None;
        let result = timeout(
            Duration::from_secs(self.timeout_seconds as u64),
            self.send(app, start, &mut usage, &mut first),
        )
        .await
        .unwrap_or(Err("超时".into()));
        let elapsed = start.elapsed().as_millis() as i64;
        let success = result.is_ok();
        let label = result.err().unwrap_or_else(|| "正常".into());
        if !scheduled {
            return Ok(
                json!({"success":success,"result":label,"elapsed":elapsed,"first_ms":first,"tokens":usage.output,"routed":self.routed}),
            );
        }
        app.db
            .execute(sql(
                "INSERT INTO probe_results(upstream_id,channel_id,model,protocol,success,elapsed,
         first_ms,tokens,result) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9)",
                vec![
                    self.upstream_id.into(),
                    self.channel_id.into(),
                    self.model.into(),
                    self.protocol.into(),
                    success.into(),
                    elapsed.into(),
                    first.into(),
                    usage.output.into(),
                    label.into(),
                ],
            ))
            .await?;
        Ok(Data::Null)
    }

    async fn send(
        &self,
        app: &App,
        start: Instant,
        usage: &mut Usage,
        first: &mut Option<i64>,
    ) -> std::result::Result<(), String> {
        let base = self.api_base.strip_suffix("/v1").unwrap_or(&self.api_base);
        let secret = app
            .open(&self.api_key, b"upstream")
            .map_err(|_| "密钥不可用")?;
        if self.protocol == "responses.ws" {
            let url = format!("{base}/v1/responses").replacen("http", "ws", 1);
            let mut request = url.into_client_request().map_err(|_| "地址无效")?;
            let mut auth =
                HeaderValue::from_str(&format!("Bearer {secret}")).map_err(|_| "密钥无效")?;
            auth.set_sensitive(true);
            request.headers_mut().insert(header::AUTHORIZATION, auth);
            let (mut socket, _) = connect_async(request).await.map_err(|_| "握手失败")?;
            let mut payload = self.body.clone();
            payload["type"] = json!("response.create");
            socket
                .send(Frame::Text(payload.to_string()))
                .await
                .map_err(|_| "发送失败")?;
            while let Some(packet) = socket.next().await {
                let msg = packet.map_err(|_| "连接中断")?;
                if !msg.is_text() && !msg.is_binary() {
                    continue;
                }
                usage.event(&serde_json::from_slice(&msg.into_data()).map_err(|_| "响应无效")?);
                if usage.started && first.is_none() {
                    *first = Some(start.elapsed().as_millis() as i64)
                }
                if usage.terminal.is_some() {
                    break;
                }
            }
            let _ = socket.close(None).await;
        } else {
            let request = if matches!(self.protocol.as_str(), "gemini" | "messages") {
                let mut headers = axum::http::HeaderMap::new();
                let (url, body) = super::gateway::native_request(
                    base,
                    &self.protocol,
                    self.body.to_string().into(),
                    &mut headers,
                    &secret,
                )
                .map_err(|_| "协议参数无效")?;
                app.http
                    .post(url)
                    .headers(headers)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(body)
            } else {
                app.http
                    .post(format!("{base}/v1/{}", self.protocol))
                    .bearer_auth(secret)
                    .json(&self.body)
            };
            let mut response = request.send().await.map_err(|_| "连接失败")?;
            if !response.status().is_success() {
                return Err(format!("HTTP {}", response.status().as_u16()));
            }
            let stream = response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| v.starts_with("text/event-stream"));
            let mut bytes = Vec::new();
            let mut size = 0;
            while let Some(chunk) = response.chunk().await.map_err(|_| "读取失败")? {
                size += chunk.len();
                if size > 32 * 1024 * 1024 {
                    return Err("响应超过 32 MiB".into());
                }
                if stream {
                    usage.chunk(&chunk);
                    if usage.started && first.is_none() {
                        *first = Some(start.elapsed().as_millis() as i64)
                    }
                    if usage.terminal.is_some_and(|s| s != "completed") {
                        return Err("上游返回异常事件".into());
                    }
                } else {
                    bytes.extend_from_slice(&chunk)
                }
            }
            if !stream {
                let data: Data = serde_json::from_slice(&bytes).map_err(|_| "响应无效")?;
                usage.event(&data);
                let nonempty = |key: &str| data[key].as_array().is_some_and(|a| !a.is_empty());
                let valid = match self.protocol.as_str() {
                    "chat/completions" => nonempty("choices"),
                    "messages" => nonempty("content"),
                    "gemini" => nonempty("candidates"),
                    "responses" => nonempty("output") || data["output_text"].is_string(),
                    "rerank" => nonempty("results") || nonempty("data"),
                    _ => nonempty("data"),
                };
                if valid
                    && data["error"].is_null()
                    && !matches!(
                        data["status"].as_str(),
                        Some("failed" | "incomplete" | "cancelled")
                    )
                {
                    return Ok(());
                }
                return Err("响应内容异常".into());
            }
            usage.chunk(b"\n");
        }
        if usage.terminal == Some("completed") {
            Ok(())
        } else {
            Err("未正常完成".into())
        }
    }
}
