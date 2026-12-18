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
            "SELECT model,input_price,output_price,image_input_price,per_image,cached_price,tiers,
         expression,source,updated_at,catalog.model IS NOT NULL AS listed
         FROM ({CATALOG}) catalog FULL JOIN model_prices USING(model)
         ORDER BY source IS NULL DESC,model"
        ),
        vec![],
    )
    .await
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

async fn set_price(db: &impl ConnectionTrait, price: Price, source: &str) -> Result<u64> {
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
        if amounts.iter().any(Option::is_some) || !price.tiers.is_empty() {
            return Err(bad("计价表达式与基础单价只能选择一种"));
        }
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
        "INSERT INTO model_prices(model,input_price,output_price,source,image_input_price,per_image,cached_price,tiers,expression)
         SELECT $1,$2::text::numeric,$3::text::numeric,$4,$5::text::numeric,$6::text::numeric,$7::text::numeric,$8,$9 WHERE NOT EXISTS(SELECT 1 FROM archived_prices WHERE model=$1)
         ON CONFLICT(model) DO UPDATE SET expression=excluded.expression,
            input_price=excluded.input_price,output_price=excluded.output_price,
            image_input_price=excluded.image_input_price,per_image=excluded.per_image,
            cached_price=excluded.cached_price,tiers=excluded.tiers,source=$4,updated_at=now()
         WHERE $4='manual' OR model_prices.source<>'manual'",
        vec![price.model.into(),input.into(),output.into(),source.into(),image.into(),
             per_image.into(),cached.into(),json!(price.tiers).into(),expression.into()]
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

pub(crate) async fn sync(app: App, headers: HeaderMap) -> Result {
    app.admin(&headers).await?;
    let failed = || bad("无法读取 models.dev 的 OpenAI 价格");
    let catalog: Data = app
        .http
        .get("https://models.dev/api.json")
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(|_| failed())?
        .json()
        .await
        .map_err(|_| failed())?;
    let models = catalog["openai"]["models"].as_object().ok_or_else(failed)?;
    let tx = app.db.begin().await?;
    let mut updated = 0;
    for row in tx.query_all(sql(CATALOG, vec![])).await? {
        let model: String = row.try_get_by(0)?;
        if let Some(entry) = models.get(&model) {
            if let (Some(input_price), Some(output_price)) = (
                entry["cost"]["input"].as_f64(),
                entry["cost"]["output"].as_f64(),
            ) {
                updated += set_price(
                    &tx,
                    Price {
                        model,
                        expression: None,
                        input_price: Some(input_price),
                        output_price: Some(output_price),
                        image_input_price: None,
                        per_image: None,
                        cached_price: entry["cost"]["cache_read"].as_f64(),
                        tiers: vec![],
                    },
                    "models.dev",
                )
                .await?;
            }
        }
    }
    tx.commit().await?;
    Ok(json!({"updated":updated}))
}
