use crate::app::App;
use crate::db::{list, one};
use crate::error::{bad, Result, INTERNAL};
use crate::services::pricing;
use axum::http::HeaderMap;
use serde_json::json;

use crate::entities::catalog::Estimate;

pub(crate) async fn catalog(app: App, headers: HeaderMap) -> Result {
    app.user(&headers).await?;
    list(&app.db,"SELECT c.id AS channel_id,c.name AS channel,c.multiplier,mp.model,mp.input_price,mp.output_price,mp.cached_price,mp.image_input_price,mp.per_image,mp.tiers,mp.expression,
    array_remove(ARRAY[
        CASE WHEN bool_and(coalesce(u.model_capabilities->mp.model ? '图片输入',false)) THEN '图片输入' END,
        CASE WHEN bool_and(coalesce(u.model_capabilities->mp.model ? '音频输入',false)) THEN '音频输入' END,
        CASE WHEN bool_and(coalesce(u.model_capabilities->mp.model ? '音频输出',false)) THEN '音频输出' END,
        CASE WHEN bool_and(coalesce(u.model_capabilities->mp.model ? '结构化输出',false)) THEN '结构化输出' END,
        CASE WHEN bool_and(coalesce(u.model_capabilities->mp.model ? '工具调用',false)) THEN '工具调用' END,
        CASE WHEN bool_and(coalesce(u.model_capabilities->mp.model ? '推理',false)) THEN '推理' END
    ],NULL) AS capabilities, jsonb_agg(DISTINCT protocol) AS protocols
    FROM channels c JOIN upstreams u ON u.channel_id=c.id JOIN model_prices mp ON u.models ? mp.model
    CROSS JOIN LATERAL jsonb_array_elements_text(coalesce(u.model_protocols->mp.model,u.protocols)) protocol
    WHERE c.enabled AND u.enabled GROUP BY c.id,mp.model ORDER BY mp.model,c.name",vec![]).await
}

pub(crate) async fn estimate_price(app: App, headers: HeaderMap, input: Estimate) -> Result {
    app.user(&headers).await?;
    let t = input.tokens;
    if [t.p, t.c, t.cr, t.img, t.image_count]
        .iter()
        .any(|n| !(0..=1_000_000_000).contains(n))
        || t.cr > t.p
    {
        return Err(bad("请检查用量"));
    }
    let row=one(&app.db,r#"SELECT jsonb_build_object('expression',expression,'rate',multiplier,
        'usd',multiplier*CASE WHEN $3 LIKE 'images/%' AND per_image IS NOT NULL THEN per_image*$4::bigint
        ELSE tier_rate(tiers,$5::bigint)*(input_price*($5-$6::bigint-$7::bigint)
        +coalesce(cached_price,input_price)*$6+coalesce(image_input_price,input_price)*$7
        +output_price*$8::bigint)/1000000 END)
        FROM model_prices JOIN channels ON channels.id=$1 AND enabled WHERE model=$2
        AND EXISTS(SELECT 1 FROM probe_routes WHERE channel_id=$1 AND model=$2 AND protocol=$3)"#,
        vec![input.channel_id.into(),input.model.into(),input.protocol.into(),t.image_count.into(),t.p.into(),t.cr.into(),t.img.min(t.p-t.cr).into(),t.c.into()]).await?;
    if let Some(expr) = row["expression"].as_str() {
        let (cost, tier) = pricing::Rule::new(expr, Default::default())?.quote(&t)?;
        Ok(json!({"usd":cost*row["rate"].as_f64().ok_or(INTERNAL)?,"tier":tier}))
    } else {
        Ok(json!({"usd":row["usd"]}))
    }
}
