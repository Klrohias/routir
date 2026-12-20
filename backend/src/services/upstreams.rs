use crate::app::App;
use crate::db::{list, one, sql};
use crate::error::{bad, Result};
use crate::services::gateway;
use crate::services::validation::name;
use axum::http::HeaderMap;
use sea_orm::ConnectionTrait;
use serde_json::{json, Value as Data};
use std::time::Duration;
use uuid::Uuid;

use crate::entities::upstreams::{Connection, Upstream};

pub(crate) async fn upstreams(app: App, headers: HeaderMap) -> Result {
    app.admin(&headers).await?;
    list(
        &app.db,
        "SELECT id,name,channel_id,protocols,api_base,priority,weight,models,model_mapping,
         enabled,model_protocols,model_capabilities
         FROM upstreams WHERE archived_at IS NULL ORDER BY priority DESC,name",
        vec![],
    )
    .await
}

async fn connection(
    app: &App,
    id: Uuid,
    address: &str,
    secret: Option<&str>,
) -> Result<(reqwest::Url, String)> {
    let base = reqwest::Url::parse(address.trim()).map_err(|_| bad("API 地址无效"))?;
    if !matches!(base.scheme(), "https" | "http")
        || base.query().is_some()
        || base.fragment().is_some()
        || !base.username().is_empty()
        || base.password().is_some()
    {
        return Err(bad("请填写不含参数和凭据的 HTTP(S) 地址"));
    }
    let key = match secret.map(str::trim).filter(|key| !key.is_empty()) {
        Some(raw) => app.seal(raw, b"upstream")?,
        None => app
            .db
            .query_one(sql(
                "SELECT api_key FROM upstreams WHERE id=$1 AND api_base=$2 AND archived_at IS NULL",
                vec![id.into(), base.as_str().trim_end_matches('/').into()],
            ))
            .await?
            .ok_or(bad("新增或更改地址时须填写上游密钥"))?
            .try_get_by(0)?,
    };
    Ok((base, key))
}

pub(crate) async fn discover(app: App, headers: HeaderMap, input: Connection) -> Result {
    app.admin(&headers).await?;
    let (base, key) = connection(
        &app,
        input.id.unwrap_or_else(Uuid::new_v4),
        &input.api_base,
        input.api_key.as_deref(),
    )
    .await?;
    let root = base.as_str().trim_end_matches('/');
    let root = root
        .strip_suffix("/v1")
        .or_else(|| root.strip_suffix("/v1beta"))
        .unwrap_or(root);
    let failed = || bad("无法拉取模型，请检查上游地址、协议与密钥");
    let secret = app.open(&key, b"upstream")?;
    let request = match input.protocol.as_deref() {
        Some("messages") => app
            .http
            .get(format!("{root}/v1/models?limit=1000"))
            .header("x-api-key", secret)
            .header("anthropic-version", "2023-06-01"),
        Some("gemini") => app
            .http
            .get(format!("{root}/v1beta/models?pageSize=1000"))
            .header("x-goog-api-key", secret),
        _ => app
            .http
            .get(format!("{root}/v1/models"))
            .bearer_auth(secret),
    };
    let mut response = request
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|_| failed())?;
    if !response.status().is_success() {
        return Err(failed());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| failed())? {
        if bytes.len() + chunk.len() > 4 * 1024 * 1024 {
            return Err(bad("模型列表过大"));
        }
        bytes.extend_from_slice(&chunk);
    }
    let body: Data = serde_json::from_slice(&bytes).map_err(|_| failed())?;
    let ids: std::collections::BTreeSet<_> = body
        .get("data")
        .unwrap_or(&body["models"])
        .as_array()
        .ok_or_else(failed)?
        .iter()
        .filter_map(|entry| {
            entry["id"]
                .as_str()
                .or_else(|| entry["name"].as_str()?.strip_prefix("models/"))
        })
        .map(str::trim)
        .filter(|id| !id.is_empty() && id.len() <= 255)
        .collect();
    Ok(json!(ids))
}

pub(crate) async fn save_upstream(app: App, headers: HeaderMap, input: Upstream) -> Result {
    app.admin(&headers).await?;
    if input.model_capabilities.iter().any(|(model, flags)| {
        !input.models.contains(model)
            || flags.len() > 6
            || flags.iter().any(|s| {
                !matches!(
                    s.as_str(),
                    "图片输入" | "音频输入" | "音频输出" | "结构化输出" | "工具调用" | "推理"
                )
            })
    }) {
        return Err(bad("请检查模型能力标注"));
    }
    if input.model_protocols.iter().any(|(name, values)| {
        !input.models.contains(name)
            || values.is_empty()
            || values.iter().any(|value| !input.protocols.contains(value))
    }) || input.weight < 1
        || input.models.is_empty()
        || input
            .models
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len()
            != input.models.len()
        || input
            .model_mapping
            .keys()
            .any(|source| !input.models.contains(source))
        || input
            .models
            .iter()
            .chain(input.model_mapping.values())
            .any(|model| model.trim() != model || model.is_empty() || model.len() > 255)
        || input.protocols.is_empty()
        || input
            .protocols
            .iter()
            .any(|protocol| !gateway::PROTOCOLS.contains(&protocol.as_str()))
    {
        return Err(bad("请检查权重、模型和协议"));
    }
    let id = input.id.unwrap_or_else(Uuid::new_v4);
    let (base, key) = connection(&app, id, &input.api_base, input.api_key.as_deref()).await?;
    let values = vec![
        id.into(),
        name(&input.name)?.into(),
        input.channel_id.into(),
        json!(input.protocols).into(),
        base.as_str().trim_end_matches('/').into(),
        key.into(),
        input.priority.into(),
        input.weight.into(),
        json!(input.models).into(),
        json!(input.model_mapping).into(),
        input.enabled.unwrap_or(true).into(),
        json!(input.model_protocols).into(),
        json!(input.model_capabilities).into(),
    ];
    one(
        &app.db,
        "INSERT INTO upstreams(id,name,channel_id,protocols,api_base,api_key,priority,weight,
         models,model_mapping,enabled,model_protocols,model_capabilities) SELECT $1,$2,id,$4,$5,
         $6,$7,$8,$9,$10,$11,$12,$13 FROM channels WHERE id=$3 AND archived_at IS NULL FOR SHARE ON CONFLICT(id) DO UPDATE
         SET name=$2,channel_id=$3,protocols=$4,api_base=$5,api_key=$6,priority=$7,weight=$8,
         models=$9,model_mapping=$10,enabled=$11,model_protocols=$12,model_capabilities=$13
         WHERE upstreams.archived_at IS NULL RETURNING to_jsonb(upstreams)-'api_key'",
        values,
    )
    .await
}
