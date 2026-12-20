use crate::app::App;
use crate::db::sql;
use crate::error::{bad, Error, Result, DENIED, INTERNAL};
use crate::services::pricing;
use axum::body::Bytes;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use sea_orm::{ConnectionTrait, FromQueryResult, TransactionTrait};
use serde::Deserialize;
use serde_json::{json, Value as Data};
use std::time::{Duration, Instant};
use uuid::Uuid;

use super::{
    meter::Meter,
    multipart::EditForm,
    usage::{content_bytes, estimate, Usage},
    UNAVAILABLE,
};
use crate::entities::gateway::{Identity, Route};

impl Route {
    pub(super) fn url(&self, protocol: &str, query: Option<&str>) -> String {
        let base = self.api_base.strip_suffix("/v1").unwrap_or(&self.api_base);
        let mut url = format!("{base}/v1/{protocol}");
        if let Some(query) = query {
            url.push('?');
            url.push_str(query)
        }
        url
    }
    fn business_headers(headers: &HeaderMap) -> HeaderMap {
        let hop: Vec<_> = headers
            .get_all("connection")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(','))
            .map(str::trim)
            .collect();
        let mut output = HeaderMap::new();
        for (name, value) in headers {
            let key = name.as_str();
            if matches!(
                key,
                "host"
                    | "authorization"
                    | "proxy-authorization"
                    | "connection"
                    | "upgrade"
                    | "keep-alive"
                    | "content-length"
                    | "transfer-encoding"
                    | "trailer"
                    | "te"
                    | "accept-encoding"
                    | "cookie"
                    | "x-api-key"
                    | "api-key"
                    | "x-auth-token"
                    | "x-goog-api-key"
                    | "x-real-ip"
                    | "origin"
                    | "referer"
                    | "forwarded"
                    | "proxy-connection"
                    | "proxy-authenticate"
            ) || key.starts_with("sec-")
                || key.starts_with("x-forwarded-")
                || hop.iter().any(|h| key.eq_ignore_ascii_case(h))
            {
                continue;
            }
            output.append(name, value.clone());
        }
        output
    }
    pub(super) fn headers(&self, app: &App, headers: &HeaderMap) -> Result<HeaderMap> {
        let mut output = Self::business_headers(headers);
        let token = app.open(&self.api_key, b"upstream")?;
        let mut auth =
            HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| UNAVAILABLE)?;
        auth.set_sensitive(true);
        output.insert(header::AUTHORIZATION, auth);
        Ok(output)
    }
}

pub(super) struct Request {
    pub(super) retries: u64,
    pub(super) route: Route,
    pub(super) body: Bytes,
    pub(super) meter: Meter,
    pub(super) model: String,
}
// Replace just the borrowed top-level JSON value. Keep unknown fields,
// numeric precision, whitespace, and nested "model" keys byte-for-byte.
fn map_model(raw: &[u8], routed: &str) -> Result<Bytes> {
    #[derive(Deserialize)]
    struct Envelope<'a> {
        #[serde(borrow)]
        model: Option<&'a serde_json::value::RawValue>,
    }
    let envelope: Envelope = serde_json::from_slice(raw).map_err(|_| bad("无效的模型字段"))?;
    let replacement = serde_json::to_vec(routed).map_err(|_| INTERNAL)?;
    let mut out = Vec::with_capacity(raw.len() + replacement.len() + 10);
    if let Some(value) = envelope.model {
        let start = value.get().as_ptr() as usize - raw.as_ptr() as usize;
        out.extend_from_slice(&raw[..start]);
        out.extend_from_slice(&replacement);
        out.extend_from_slice(&raw[start + value.get().len()..]);
    } else {
        // Subsequent Responses WebSocket frames can omit the sticky model.
        let mut object: Data = serde_json::from_slice(raw).map_err(|_| bad("无效的模型字段"))?;
        object["model"] = json!(routed);
        out = serde_json::to_vec(&object).map_err(|_| INTERNAL)?;
    }
    Ok(out.into())
}

pub(super) async fn prepare(
    app: &App,
    user: Identity,
    raw: Bytes,
    protocol: &str,
    headers: &HeaderMap,
    sticky: Option<(Uuid, &str)>,
) -> Result<Request> {
    let mut requested = String::new();
    let result = prepare_inner(app, &user, raw, protocol, headers, sticky, &mut requested).await;
    if let Err(error) = &result {
        let label = requested
            .replace('\0', "")
            .chars()
            .take(255)
            .collect::<String>();
        let logged=app.db.execute(sql("INSERT INTO usage_logs(user_id,project_id,api_key_id,model,channel_id,protocol,finished_at,estimated,status,http_status,failure,actor_id)
            VALUES($1,$2,$3,$4,$5,$6,clock_timestamp(),false,'rejected',$7,$8,$9)",vec![user.user_id.into(),user.project_id.into(),user.key_id.into(),label.into(),user.channel_id.into(),protocol.into(),i32::from(error.0.as_u16()).into(),error.1.into(),user.actor.into()])).await;
        if let Err(reason) = logged {
            tracing::error!("request rejection log: {reason}")
        }
    }
    result
}

async fn prepare_inner(
    app: &App,
    user: &Identity,
    raw: Bytes,
    protocol: &str,
    headers: &HeaderMap,
    sticky: Option<(Uuid, &str)>,
    requested: &mut String,
) -> Result<Request> {
    let multipart = if protocol == "images/edits" {
        match headers
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .filter(|value| {
                value
                    .to_ascii_lowercase()
                    .starts_with("multipart/form-data")
            }) {
            Some(value) => Some(EditForm::parse(raw.clone(), value).await?),
            None => None,
        }
    } else {
        None
    };
    let body: Data = match &multipart {
        Some(form) => form.params.clone(),
        None => serde_json::from_slice(&raw).map_err(|_| bad("请求体必须是 JSON"))?,
    };
    let input = multipart.as_ref().map_or_else(
        || estimate(content_bytes(&body)),
        |form| estimate(form.prompt),
    );
    if protocol == "responses.ws" && body["type"] != "response.create" {
        return Err(bad("需发送 response.create 事件"));
    }
    let model = body["model"]
        .as_str()
        .or_else(|| sticky.map(|(_, model)| model))
        .filter(|model| !model.is_empty())
        .ok_or(bad("缺少 model"))?
        .to_owned();
    requested.clone_from(&model);
    if model.len() > 255 || model.contains('\0') {
        return Err(bad("模型名称无效"));
    }
    let kind = protocol.trim_end_matches(".ws");
    let canonical = user.aliases[&model].as_str().unwrap_or(&model);
    for (allowed, value) in [
        (&user.allowed_models, canonical),
        (&user.allowed_protocols, kind),
    ] {
        if allowed
            .as_array()
            .is_some_and(|list| !list.is_empty() && !list.iter().any(|entry| entry == value))
        {
            return Err(DENIED);
        }
    }
    let opts = crate::db::one(&app.db, "SELECT config FROM operations_config", vec![]).await?;
    let images = multipart
        .as_ref()
        .map(|form| form.count)
        .or_else(|| body["n"].as_i64())
        .unwrap_or(1);
    if !(1..=10000).contains(&images) {
        return Err(bad("n 超出范围"));
    }
    let expected = if matches!(kind, "embeddings" | "rerank") {
        0
    } else if kind.starts_with("images/") {
        opts["image_tokens"].as_i64().ok_or(INTERNAL)? * images
    } else {
        ["max_output_tokens", "max_completion_tokens", "max_tokens"]
            .iter()
            .find_map(|field| body[field].as_i64())
            .or_else(|| body["generationConfig"]["maxOutputTokens"].as_i64())
            .unwrap_or(opts["default_output"].as_i64().ok_or(INTERNAL)?)
            .clamp(1, 10000000)
            * images
    };
    let expected =
        (expected as f64 * opts["reserve_factor"].as_f64().ok_or(INTERNAL)?).ceil() as i64;
    let volume = input + expected;
    let tx = app.db.begin().await?;
    tx.query_one(sql(
        "SELECT id FROM users WHERE id=$1 FOR UPDATE",
        vec![user.user_id.into()],
    ))
    .await?
    .ok_or(DENIED)?;
    let allowed = tx
        .query_one(sql(
            "SELECT capacity('user',$1,$4) AND capacity('project',$2,$4) AND capacity('key',$3,$4)",
            vec![
                user.user_id.into(),
                user.project_id.into(),
                user.key_id.into(),
                volume.into(),
            ],
        ))
        .await?
        .ok_or(INTERNAL)?;
    if !allowed.try_get_by::<bool, _>(0)? {
        return Err(LIMITED);
    }
    let claim = Uuid::new_v4();
    let route = choose(
        &tx,
        user.channel_id,
        canonical,
        kind,
        sticky.map(|pair| pair.0),
        claim,
        volume,
    )
    .await?;
    let rule = route
        .expression
        .as_deref()
        .map(|source| {
            let ctx = pricing::Context {
                now: chrono::Utc::now(),
                headers: Route::business_headers(headers)
                    .iter()
                    .filter_map(|(k, v)| Some((k.to_string(), v.to_str().ok()?.to_owned())))
                    .collect(),
                body: if source.contains("param") {
                    body.clone()
                } else {
                    Data::Null
                },
            };
            pricing::Rule::new(source, ctx)
        })
        .transpose()?;
    let quote = rule
        .as_ref()
        .map(|r| {
            r.quote(&pricing::Tokens {
                p: input,
                c: expected,
                image_count: images,
                ..Default::default()
            })
        })
        .transpose()?;
    let routed = route.model_mapping[canonical].as_str().unwrap_or(canonical);
    let variant = kind.starts_with("images/").then(|| {
        format!(
            "{}:{}",
            body["size"].as_str().unwrap_or("auto"),
            body["quality"].as_str().unwrap_or("auto")
        )
    });
    if variant
        .as_ref()
        .is_some_and(|value| value.len() > 100 || value.contains('\0'))
    {
        return Err(bad("图片规格无效"));
    }
    let tools = super::usage::declared_tools(&body);
    let body = if routed == model {
        raw
    } else if let Some(form) = multipart {
        form.encode(routed)?
    } else {
        map_model(&raw, routed)?
    };

    let row = tx
        .query_one(sql(
            "SELECT CASE WHEN EXISTS(SELECT 1 FROM projects WHERE id=$2 AND enabled FOR SHARE)
             THEN reserve_request($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,
         $15::text::numeric,$16,$17) END",
            vec![
                user.user_id.into(),
                user.project_id.into(),
                user.key_id.into(),
                user.channel_id.into(),
                route.id.into(),
                model.clone().into(),
                canonical.into(),
                routed.into(),
                protocol.into(),
                input.into(),
                expected.into(),
                images.into(),
                user.actor.into(),
                route.expression.clone().into(),
                quote.map(|q| q.0.to_string()).into(),
                variant.into(),
                json!(tools).into(),
            ],
        ))
        .await?
        .ok_or(INTERNAL)?;
    let id = row.try_get_by::<Option<Uuid>, _>(0)?.ok_or(Error(
        StatusCode::PAYMENT_REQUIRED,
        "无法预冻结，请检查余额、项目预算、密钥额度及模型定价",
    ))?;
    tx.execute(sql(
        "UPDATE usage_logs SET expected_tokens=$2 WHERE id=$1",
        vec![id.into(), volume.into()],
    ))
    .await?;
    tx.execute(sql(
        "UPDATE circuits SET trial=$2 WHERE upstream_id=$1 AND model=$3 AND trial=$4",
        vec![route.id.into(), id.into(), canonical.into(), claim.into()],
    ))
    .await?;
    tx.commit().await?;
    let db = app.db.clone();
    let heartbeat = tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(120)).await;
            if db.execute(sql("UPDATE usage_logs SET heartbeat=clock_timestamp() WHERE id=$1 AND finished_at IS NULL",vec![id.into()])).await.is_ok_and(|result|result.rows_affected()==0){break}
        }
    });
    let meter = Meter {
        rule,
        db: app.db.clone(),
        id,
        heartbeat,
        http_status: None,
        usage: Usage {
            input: Some(input),
            input_only: matches!(kind, "embeddings" | "rerank"),
            ..Default::default()
        },
        last: Instant::now(),
        responding: false,
        settled: false,
    };
    Ok(Request {
        retries: opts["retries"].as_u64().unwrap_or(0),
        route,
        body,
        meter,
        model,
    })
}

const LIMITED: Error = Error(
    StatusCode::TOO_MANY_REQUESTS,
    "请求频率、Token 或并发超过限制",
);

async fn choose(
    tx: &sea_orm::DatabaseTransaction,
    channel: Uuid,
    model: &str,
    kind: &str,
    sticky: Option<Uuid>,
    request: Uuid,
    tokens: i64,
) -> Result<Route> {
    let rows=tx.query_all(sql("SELECT id,api_base,api_key,model_mapping,(SELECT expression FROM model_prices WHERE model=$2) AS expression
        FROM upstreams WHERE channel_id=$1 AND enabled AND models ? $2 AND coalesce(model_protocols->($2::text),protocols) ? $3
        AND ($4::uuid IS NULL OR id=$4) AND NOT EXISTS(SELECT 1 FROM usage_logs l WHERE l.id=$5 AND (l.upstream_id=upstreams.id OR l.attempts ? upstreams.id::text))
        ORDER BY priority DESC,-ln(1-random())/weight",vec![channel.into(),model.into(),kind.into(),sticky.into(),request.into()])).await?;
    if rows.is_empty() {
        return Err(bad("当前渠道无可用的模型或协议"));
    }
    let mut rejection = Error(
        StatusCode::SERVICE_UNAVAILABLE,
        "模型上游暂不可用，请稍后再试",
    );
    for row in rows {
        let route = Route::from_query_result(&row, "")?;
        let candidate = tx.begin().await?;
        let available = candidate
            .query_one(sql(
                "SELECT claim_route($1,$2,$3,$4)",
                vec![route.id.into(), model.into(), request.into(), tokens.into()],
            ))
            .await?
            .ok_or(INTERNAL)?;
        match available.try_get_by::<String, _>(0)?.as_str() {
            "accepted" => {
                candidate.commit().await?;
                return Ok(route);
            }
            "limited" => rejection = LIMITED,
            _ => (),
        }
        candidate.rollback().await?;
    }
    Err(rejection)
}

pub(super) async fn failover(
    app: &App,
    request: Uuid,
    raw: Bytes,
    headers: &HeaderMap,
    protocol: &str,
) -> Result<(Route, Bytes)> {
    let tx = app.db.begin().await?;
    let row=tx.query_one(sql("SELECT channel_id,billable_model,expected_tokens,model FROM usage_logs WHERE id=$1 AND finished_at IS NULL FOR UPDATE",vec![request.into()])).await?.ok_or(UNAVAILABLE)?;
    let canonical: String = row.try_get_by(1)?;
    let route = choose(
        &tx,
        row.try_get_by(0)?,
        &canonical,
        protocol,
        None,
        request,
        row.try_get_by(2)?,
    )
    .await?;
    let routed = route.model_mapping[&canonical]
        .as_str()
        .unwrap_or(&canonical);
    let content = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    let body = if routed == row.try_get_by::<String, _>(3)? {
        raw
    } else if protocol == "images/edits"
        && content
            .to_ascii_lowercase()
            .starts_with("multipart/form-data")
    {
        EditForm::parse(raw, content).await?.encode(routed)?
    } else {
        map_model(&raw, routed)?
    };
    tx.execute(sql(
        "SELECT observe_route(upstream_id,billable_model,false,id) FROM usage_logs WHERE id=$1",
        vec![request.into()],
    ))
    .await?;
    tx.execute(sql("UPDATE usage_logs SET attempts=attempts||jsonb_build_array(upstream_id::text),upstream_id=$2,routed_model=$3 WHERE id=$1",vec![request.into(),route.id.into(),routed.into()])).await?;
    tx.commit().await?;
    Ok((route, body))
}
