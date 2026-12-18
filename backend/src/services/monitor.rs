use crate::app::App;
use crate::db::{list, one, sql};
use crate::error::{bad, Result};
use axum::http::HeaderMap;
use sea_orm::{ConnectionTrait, TransactionTrait};
use serde_json::json;

use crate::entities::monitor::{Config, Filter};

pub(crate) async fn stats(app: App, headers: HeaderMap, filter: Filter) -> Result {
    let admin = filter.upstreams.unwrap_or(false);
    if admin {
        app.admin(&headers).await?;
    } else {
        app.user(&headers).await?;
    }
    // Return only aggregate counters. Hour 0 is the most recent rolling hour.
    list(&app.db,r#"
    WITH grouped AS (
      SELECT s.channel_id,s.model,s.protocol,
       CASE WHEN $1 THEN s.upstream_id END AS upstream_id,
       CASE WHEN $2::text IS NOT NULL THEN floor(extract(epoch FROM now()-s.finished_at)/3600)::int END AS hour,
       count(*) AS n,count(*) FILTER(WHERE success) AS ok,
       count(*) FILTER(WHERE source='active') AS probes,
       count(first_ms) FILTER(WHERE success) AS streamed,
       sum(first_ms) FILTER(WHERE success) AS first_total,
       sum(elapsed) FILTER(WHERE success) AS duration,
       sum(tokens) FILTER(WHERE success AND tokens>0 AND elapsed>0) AS tokens,
       sum(elapsed) FILTER(WHERE success AND tokens>0 AND elapsed>0) AS token_ms,
       max(finished_at) AS last_at
      FROM monitoring_samples s
      WHERE finished_at>now()-interval '24 hours' AND finished_at<=now()
       AND ($2 IS NULL OR s.model=$2) AND ($3::text IS NULL OR s.source=$3)
      GROUP BY 1,2,3,4,5
    )
    SELECT g.*,u.name AS upstream FROM grouped g
    JOIN channels c ON c.id=g.channel_id AND c.enabled
    LEFT JOIN upstreams u ON g.upstream_id=u.id
    WHERE $1 OR (EXISTS(SELECT 1 FROM model_prices WHERE model=g.model)
      AND EXISTS(SELECT 1 FROM upstreams r WHERE r.channel_id=g.channel_id AND r.enabled AND r.models ? g.model
      AND coalesce(r.model_protocols->g.model,r.protocols) ? replace(g.protocol,'.ws','')))
    ORDER BY last_at DESC"#,vec![admin.into(),filter.model.into(),filter.source.into()]).await
}

pub(crate) async fn stop(app: App, headers: HeaderMap) -> Result {
    app.admin(&headers).await?;
    app.db
        .execute_unprepared("UPDATE probe_config SET enabled=false")
        .await?;
    Ok(json!({"ok":true}))
}

pub(crate) async fn config(app: App, headers: HeaderMap) -> Result {
    app.admin(&headers).await?;
    one(&app.db,r#"SELECT to_jsonb(c)||jsonb_build_object('targets',
      coalesce((SELECT jsonb_agg(to_jsonb(t)||jsonb_build_object(
      'valid',EXISTS(SELECT 1 FROM probe_routes r WHERE (r.upstream_id,r.channel_id,r.model,r.protocol)=(t.upstream_id,t.channel_id,t.model,t.protocol)),
      'last',(SELECT jsonb_build_object('at',finished_at,'result',result,'elapsed',elapsed,'success',success)
      FROM probe_results p WHERE (p.upstream_id,p.channel_id,p.model,p.protocol)=(t.upstream_id,t.channel_id,t.model,t.protocol)
      ORDER BY finished_at DESC LIMIT 1)) ORDER BY t.upstream_id,t.model,t.protocol) FROM probe_targets t),'[]')) FROM probe_config c"#,vec![]).await
}

pub(crate) async fn save(app: App, headers: HeaderMap, input: Config) -> Result {
    app.admin(&headers).await?;
    if !(30..=86400).contains(&input.interval_seconds)
        || !(1..=300).contains(&input.timeout_seconds)
        || input.timeout_seconds > input.interval_seconds
        || input.targets.len() > 256
        || (input.enabled && input.targets.is_empty())
    {
        return Err(bad(
            "间隔需为 30–86400 秒，超时 1–300 秒且不超过间隔，启用时需选择 1–256 个目标",
        ));
    }
    let tx = app.db.begin().await?;
    tx.execute(sql(
        "UPDATE probe_config SET enabled=$1,interval_seconds=$2,timeout_seconds=$3",
        vec![
            input.enabled.into(),
            input.interval_seconds.into(),
            input.timeout_seconds.into(),
        ],
    ))
    .await?;
    let mut keep = Vec::new();
    for t in input.targets {
        super::probes::validate_body(&t.body)?;
        let key = json!([t.upstream_id, t.channel_id, t.model, t.protocol]);
        if keep.contains(&key) {
            return Err(bad("探测目标重复"));
        }
        keep.push(key);
        let result = tx
            .execute(sql(
                r#"INSERT INTO probe_targets(upstream_id,channel_id,model,protocol,body)
            SELECT upstream_id,channel_id,model,protocol,$5 FROM probe_routes
            WHERE upstream_id=$1 AND channel_id=$2 AND model=$3 AND protocol=$4
            ON CONFLICT(upstream_id,channel_id,model,protocol) DO UPDATE SET body=excluded.body,
            next_run=least(probe_targets.next_run, now()+make_interval(secs=>$6::int))"#,
                vec![
                    t.upstream_id.into(),
                    t.channel_id.into(),
                    t.model.into(),
                    t.protocol.into(),
                    t.body.into(),
                    input.interval_seconds.into(),
                ],
            ))
            .await?;
        if result.rows_affected() != 1 {
            return Err(bad("探测目标不可用，请检查渠道、上游、模型和协议"));
        }
    }
    tx.execute(sql(
        "DELETE FROM probe_targets WHERE NOT EXISTS(SELECT 1
         FROM jsonb_array_elements($1::jsonb) k WHERE k=jsonb_build_array(upstream_id,channel_id,
         model,protocol))",
        vec![json!(keep).into()],
    ))
    .await?;
    tx.commit().await?;
    Ok(json!({"ok":true}))
}
