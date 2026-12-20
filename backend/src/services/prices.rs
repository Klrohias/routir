use crate::app::App;
use crate::db::{list, sql};
use crate::error::{bad, Result};
use crate::services::pricing;
use axum::http::HeaderMap;
use sea_orm::{ConnectionTrait, TransactionTrait};
use serde_json::{json, Value as Data};
use std::time::Duration;

use crate::entities::prices::{Preview, Price};
const CATALOG: &str = "SELECT DISTINCT entry.model FROM upstreams u CROSS JOIN LATERAL jsonb_array_elements_text(u.models) entry(model)
 WHERE u.archived_at IS NULL AND NOT EXISTS(SELECT 1 FROM archived_prices a WHERE a.model=entry.model)";
pub(crate) async fn prices(app: App, headers: HeaderMap) -> Result {
    app.admin(&headers).await?;
    list(
        &app.db,
        &format!(
            "SELECT model,input_price,output_price,image_input_price,per_image,cached_price,tiers,extras,revision,
         expression,source,updated_at,catalog.model IS NOT NULL AS listed
         FROM ({CATALOG}) catalog FULL JOIN model_prices USING(model)
         ORDER BY source IS NULL DESC,model"
        ),
        vec![],
    )
    .await
    .map(pricing::describe_rows)
}

pub(crate) async fn preview(app: App, headers: HeaderMap, mut input: Preview) -> Result {
    app.admin(&headers).await?;
    input.context.headers = input
        .context
        .headers
        .into_iter()
        .map(|(k, v)| (k.to_ascii_lowercase(), v))
        .collect();
    let (usd, tier) =
        pricing::Rule::new(input.expression.trim(), input.context)?.quote(&input.tokens)?;
    Ok(json!({"usd":usd,"tier":tier}))
}

fn validate_expression(expr: &str) -> Result<()> {
    let rule = pricing::Rule::new(expr, Default::default())?;
    for p in [0, 1000, 250000] {
        rule.quote(&pricing::Tokens {
            p,
            c: p / 4,
            cr: p / 5,
            image_count: 1,
            ..Default::default()
        })?;
    }
    Ok(())
}

pub(crate) async fn tools(app: App, headers: HeaderMap) -> Result {
    app.admin(&headers).await?;
    crate::db::one(&app.db, "SELECT jsonb_build_object('defaults',prices,'models',coalesce((
        SELECT jsonb_agg(jsonb_build_object('model',model,'tools',coalesce(extras->'tools','{}'),
          'effective',effective_extras(extras)->'tools') ORDER BY model) FROM model_prices),'[]')) FROM tool_defaults",vec![]).await
}

#[derive(serde::Deserialize)]
#[serde(tag = "scope", rename_all = "lowercase")]
pub(crate) enum ToolUpdate {
    Global { prices: Data },
    Models { models: Vec<String>, prices: Data },
}

pub(crate) async fn update_tools(app: App, headers: HeaderMap, input: ToolUpdate) -> Result {
    app.admin(&headers).await?;
    let (models, patch) = match input {
        ToolUpdate::Global { prices } => (None, prices),
        ToolUpdate::Models { models, prices } if !models.is_empty() => (Some(models), prices),
        _ => return Err(bad("请选择模型")),
    };
    let invalid = || bad("工具单价无效，请检查金额和 Google 搜索计费方式");
    let fields = patch
        .as_object()
        .filter(|obj| !obj.is_empty())
        .ok_or_else(invalid)?;
    let check = |tools: Data| {
        let extra = serde_json::from_value(json!({"tools":tools})).map_err(|_| invalid())?;
        validate_extras(&extra)
    };
    let mut sample = patch.clone();
    for (key, value) in fields {
        if value.is_null() {
            sample[key] = json!(0);
        }
    }
    check(sample)?;
    let tx = app.db.begin().await?;
    let updated = if let Some(names) = models {
        let count = names.len();
        let rows = tx
            .query_all(sql(
                "UPDATE model_prices SET extras=jsonb_set(extras,'{tools}',
          jsonb_strip_nulls(coalesce(extras->'tools','{}') || $1::jsonb))
          WHERE model IN (SELECT jsonb_array_elements_text($2)) RETURNING extras->'tools' AS tools",
                vec![patch.into(), json!(names).into()],
            ))
            .await?;
        if rows.len() != count {
            return Err(bad("模型已变更，请刷新重试"));
        }
        for row in rows {
            check(row.try_get("", "tools")?)?;
        }
        count
    } else {
        check(crate::db::one(&tx,"UPDATE tool_defaults SET prices=jsonb_strip_nulls(prices || $1::jsonb) RETURNING prices",vec![patch.into()]).await?)?;
        1
    };
    tx.commit().await?;
    Ok(json!({"updated":updated}))
}

fn validate_extras(extra: &crate::entities::prices::Extras) -> Result<()> {
    if extra.tools.len() > 256
        || extra.tools.keys().any(|name| {
            name.is_empty()
                || name.len() > 256
                || name.trim() != name
                || name.chars().any(char::is_control)
                || matches!(name.as_str(), "__proto__" | "constructor" | "prototype")
        })
        || (extra
            .tools
            .get("google_search")
            .copied()
            .unwrap_or_default()
            > 0.0
            && extra
                .tools
                .get("google_search_grounded_prompt")
                .copied()
                .unwrap_or_default()
                > 0.0)
        || extra.images.len() > 100
        || extra.images.keys().any(|key| {
            key.len() > 100
                || key.split(':').count() != 2
                || key.split(':').any(str::is_empty)
                || key == "*:*"
                || key.contains('\0')
        })
        || extra
            .tools
            .values()
            .chain(extra.images.values())
            .chain(extra.write.iter())
            .chain(extra.write_1h.iter())
            .any(|amount| !(0.0..1e9).contains(amount))
    {
        return Err(bad("请检查工具、缓存写入单价与图片规格"));
    }
    Ok(())
}

async fn set_price(db: &impl ConnectionTrait, price: Price, source: &str) -> Result<u64> {
    let extra = &price.extras;
    validate_extras(extra)?;
    let expression = price
        .expression
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let amounts = [
        price.input_price,
        price.output_price,
        price.image_input_price,
        price.per_image,
        price.cached_price,
    ];
    if let Some(expr) = expression {
        if amounts.iter().any(Option::is_some)
            || !price.tiers.is_empty()
            || !extra.images.is_empty()
            || extra.write.is_some()
            || extra.write_1h.is_some()
        {
            return Err(bad("计价表达式与基础单价只能选择一种"));
        }
        validate_expression(expr)?;
    } else if price.input_price.is_none() || price.output_price.is_none() {
        return Err(bad("请填写输入和输出单价"));
    }
    let mut last = 0;
    for tier in &price.tiers {
        let threshold = tier["threshold"].as_i64().unwrap_or_default();
        if threshold <= last
            || !tier["factor"]
                .as_f64()
                .is_some_and(|factor| (0.000001..=10000.).contains(&factor))
        {
            return Err(bad("阶梯起点须为递增正整数，倍率范围为 0.000001 到 10000"));
        }
        last = threshold;
    }
    if price.model.is_empty()
        || price.model.len() > 255
        || !amounts
            .iter()
            .flatten()
            .all(|value| (0.0..1e12).contains(value))
    {
        return Err(bad("模型或单价无效"));
    }
    let [input, output, image, per_image, cached] =
        amounts.map(|amount| amount.map(|v| v.to_string()));
    let result=db.execute(sql(
        "INSERT INTO model_prices(model,input_price,output_price,source,image_input_price,per_image,cached_price,tiers,expression,extras)
         SELECT $1,$2::text::numeric,$3::text::numeric,$4,$5::text::numeric,$6::text::numeric,$7::text::numeric,$8,$9,$10 WHERE NOT EXISTS(SELECT 1 FROM archived_prices WHERE model=$1)
         ON CONFLICT(model) DO UPDATE SET expression=excluded.expression,extras=excluded.extras,
            input_price=excluded.input_price,output_price=excluded.output_price,
            image_input_price=excluded.image_input_price,per_image=excluded.per_image,
            cached_price=excluded.cached_price,tiers=excluded.tiers,source=$4,updated_at=now()
         WHERE $4='manual' OR model_prices.source<>'manual'",
        vec![price.model.into(),input.into(),output.into(),source.into(),image.into(),
             per_image.into(),cached.into(),json!(price.tiers).into(),expression.into(),json!(extra).into()]
    )).await?;
    Ok(result.rows_affected())
}

pub(crate) async fn save_price(app: App, headers: HeaderMap, input: Price) -> Result {
    app.admin(&headers).await?;
    if set_price(&app.db, input, "manual").await? == 0 {
        return Err(bad("请先在资源归档中恢复或删除原定价"));
    }
    Ok(json!({}))
}

fn proposed_price(catalog: &Data, source: &str, row: &Data) -> Result<Option<Data>> {
    let model = row["model"].as_str().ok_or(bad("模型名称无效"))?;
    let tools = row["extras"]
        .get("tools")
        .cloned()
        .unwrap_or_else(|| json!({}));
    if source == "newapi" {
        let data = &catalog["data"];
        let Some(expr) = data["billing_expr"][model].as_str() else {
            return Ok(None);
        };
        if data["billing_mode"][model] != "tiered_expr" {
            return Err(bad("不支持的计价模式"));
        }
        validate_expression(expr)?;
        return Ok(Some(
            json!({"model":model,"expression":expr.trim(),"extras":{"tools":tools}}),
        ));
    }
    let Some(entry) = ["openai", "anthropic", "google"]
        .iter()
        .find_map(|provider| catalog[*provider]["models"].get(model))
    else {
        return Ok(None);
    };
    let cost = &entry["cost"];
    let (Some(input), Some(output)) = (cost["input"].as_f64(), cost["output"].as_f64()) else {
        return Ok(None);
    };
    Ok(Some(
        json!({"model":model,"input_price":input,"output_price":output,"cached_price":cost["cache_read"].as_f64(),"extras":{"tools":tools,"write":cost["cache_write"].as_f64()}}),
    ))
}

fn select_changes(changes: &mut Vec<Data>, models: &Data) -> Result<()> {
    let invalid = || bad("请勾选预览中有变化的模型");
    let models = models.as_array().ok_or_else(invalid)?;
    let selected: std::collections::HashSet<_> = models.iter().filter_map(Data::as_str).collect();
    changes.retain(|change| {
        change["after"]["model"]
            .as_str()
            .is_some_and(|name| selected.contains(name))
    });
    if changes.is_empty() || changes.len() != models.len() {
        return Err(invalid());
    }
    Ok(())
}

pub(crate) async fn sync(
    app: App,
    headers: HeaderMap,
    source: Option<String>,
    confirm: Option<Data>,
) -> Result {
    app.admin(&headers).await?;
    let source = source.as_deref().unwrap_or("models.dev");
    let url = match source {
        "models.dev" => "https://models.dev/api.json",
        "newapi" => "https://basellm.github.io/llm-metadata/api/newapi/ratio_config-v1-base.json",
        _ => return Err(bad("未知定价源")),
    };
    let failed = || bad("无法读取定价源，请检查连接或数据格式");
    let catalog: Data = app
        .http
        .get(url)
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(|_| failed())?
        .json()
        .await
        .map_err(|_| failed())?;
    if source == "newapi" {
        if catalog["success"] != true
            || !catalog["data"]["billing_expr"].is_object()
            || !catalog["data"]["billing_mode"].is_object()
        {
            return Err(failed());
        }
    } else {
        catalog["openai"]["models"].as_object().ok_or_else(failed)?;
    }
    let tx = app.db.begin().await?;
    if confirm.is_some() {
        tx.execute_unprepared("LOCK TABLE model_prices IN SHARE ROW EXCLUSIVE MODE")
            .await?;
    }
    let mut changes = Vec::new();
    let mut skipped = Vec::new();
    let rows=list(&tx,&format!("SELECT catalog.model,mp.revision,mp.source,mp.expression,mp.input_price,mp.output_price,mp.cached_price,mp.extras FROM ({CATALOG}) catalog LEFT JOIN model_prices mp USING(model) WHERE mp.source IS DISTINCT FROM 'manual' ORDER BY catalog.model"),vec![]).await?;
    for row in rows.as_array().into_iter().flatten() {
        let next = match proposed_price(&catalog, source, row) {
            Ok(Some(price)) => price,
            Ok(None) => continue,
            Err(_) => {
                skipped.push(&row["model"]);
                continue;
            }
        };
        if row["expression"] != next["expression"]
            || ["input_price", "output_price", "cached_price"]
                .iter()
                .any(|field| row[*field].as_f64() != next[*field].as_f64())
            || row["extras"]["write"].as_f64() != next["extras"]["write"].as_f64()
        {
            changes.push(json!({"before":row,"after":next}));
        }
    }
    let fingerprint = super::crypto::digest(&json!([source, changes]).to_string());
    let Some(input) = confirm else {
        for change in &mut changes {
            for side in ["before", "after"] {
                if let Some(expr) = change[side]["expression"].as_str() {
                    change[side]["price_breakdown"] = pricing::describe(expr);
                }
            }
        }
        return Ok(json!({"changes":changes,"fingerprint":fingerprint,"skipped":skipped}));
    };
    if input["fingerprint"] != fingerprint {
        return Err(bad("价格已变化，请重新预览"));
    }
    select_changes(&mut changes, &input["models"])?;
    for change in &changes {
        let price = serde_json::from_value(change["after"].clone()).map_err(|_| failed())?;
        if set_price(&tx, price, source).await? != 1 {
            return Err(bad("模型已变更，请重新预览"));
        }
    }
    tx.execute(sql("INSERT INTO price_sync_batches(changes)
        SELECT jsonb_agg(jsonb_build_object('model',model,'previous',item->'before'->'revision','applied',revision))
        FROM jsonb_array_elements($1) item JOIN model_prices ON model=item->'after'->>'model'",vec![json!(changes).into()])).await?;
    tx.commit().await?;
    Ok(json!({"updated":changes.len()}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_requires_unique_preview_models() {
        let changes = vec![
            json!({"after":{"model":"a"}}),
            json!({"after":{"model":"b"}}),
        ];
        for models in [
            Data::Null,
            json!([]),
            json!(["a", "a"]),
            json!(["a", "other"]),
        ] {
            assert!(select_changes(&mut changes.clone(), &models).is_err());
        }
        let mut selected = changes;
        select_changes(&mut selected, &json!(["b"])).unwrap();
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0]["after"]["model"], "b");
    }

    #[test]
    fn newapi_preserves_tiers_and_local_tools() {
        let expr = r#"len <= 32000 ? tier("standard", p*2 + c*8) : tier("long", p*4 + c*16)"#;
        let mut catalog =
            json!({"data":{"billing_mode":{"test":"tiered_expr"},"billing_expr":{"test":expr}}});
        let row = json!({"model":"test","extras":{"tools":{"web_search":10},"write":1}});
        let next = proposed_price(&catalog, "newapi", &row).unwrap().unwrap();
        assert_eq!(next["expression"], expr);
        assert_eq!(next["extras"], json!({"tools":{"web_search":10}}));
        catalog["data"]["billing_expr"]["test"] = json!("invalid");
        assert!(proposed_price(&catalog, "newapi", &row).is_err());
    }
}

pub(crate) async fn versions(app: App, headers: HeaderMap, model: String) -> Result {
    app.admin(&headers).await?;
    list(&app.db,"SELECT revision,recorded_at,snapshot FROM price_versions WHERE model=$1 ORDER BY recorded_at DESC",vec![model.into()]).await
}

pub(crate) async fn batches(app: App, headers: HeaderMap) -> Result {
    app.admin(&headers).await?;
    list(&app.db,"SELECT id,created_at,rolled_back_at,jsonb_array_length(changes) models FROM price_sync_batches ORDER BY created_at DESC LIMIT 20",vec![]).await
}

pub(crate) async fn revert(app: App, headers: HeaderMap, id: uuid::Uuid) -> Result {
    app.admin(&headers).await?;
    let tx = app.db.begin().await?;
    let changes=crate::db::one(&tx,"UPDATE price_sync_batches SET rolled_back_at=now() WHERE id=$1 AND rolled_back_at IS NULL RETURNING changes",vec![id.into()]).await?;
    tx.execute_unprepared("LOCK TABLE model_prices IN SHARE ROW EXCLUSIVE MODE")
        .await?;
    let removed=tx.execute(sql("DELETE FROM model_prices mp USING jsonb_to_recordset($1) batch(model text,applied uuid)
        WHERE mp.model=batch.model AND mp.revision=batch.applied",vec![changes.clone().into()])).await?;
    if removed.rows_affected() as usize != changes.as_array().ok_or(bad("无效同步记录"))?.len()
    {
        return Err(bad("批次中有模型已修改或归档，请在模型定价中逐个回滚"));
    }
    tx.execute(sql("INSERT INTO model_prices SELECT (jsonb_populate_record(NULL::model_prices,v.snapshot)).*
        FROM jsonb_to_recordset($1) batch(previous uuid) JOIN price_versions v ON v.revision=batch.previous",vec![changes.into()])).await?;
    tx.commit().await?;
    Ok(json!({"reverted":removed.rows_affected()}))
}

pub(crate) async fn rollback(app: App, headers: HeaderMap, revision: uuid::Uuid) -> Result {
    app.admin(&headers).await?;
    let data = crate::db::one(
        &app.db,
        "SELECT snapshot FROM price_versions WHERE revision=$1",
        vec![revision.into()],
    )
    .await?;
    let price = serde_json::from_value(data).map_err(|_| bad("历史版本无效"))?;
    if set_price(&app.db, price, "manual").await? == 0 {
        return Err(bad("请先恢复归档模型"));
    }
    Ok(json!({}))
}
