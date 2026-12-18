use crate::{
    app::App,
    db::{one, sql},
    entities::operations::*,
    error::{bad, Result, MISSING},
    services::{crypto::digest, validation::amount},
};
use sea_orm::{ConnectionTrait, TransactionTrait};
use serde_json::json;
use uuid::Uuid;

fn networks(values: &[String]) -> Result<()> {
    let invalid = bad("请填写有效的 IP 或 CIDR 网段，最多 100 个");
    if values.len() > 100 {
        return Err(invalid);
    }
    for entry in values {
        let (address, mask) = entry
            .split_once('/')
            .map_or((entry.as_str(), None), |(ip, bits)| (ip, Some(bits)));
        let ip = address
            .parse::<std::net::IpAddr>()
            .map_err(|_| bad("IP 地址无效"))?;
        if let Some(mask) = mask {
            let bits = mask.parse::<u8>().map_err(|_| bad("CIDR 前缀无效"))?;
            if bits > if ip.is_ipv4() { 32 } else { 128 } {
                return Err(invalid);
            }
        }
    }
    Ok(())
}

pub async fn config(app: &App, input: Config) -> Result {
    networks(&input.proxies)?;
    amount(Some(input.low_balance))?;
    if input.failures > 1000
        || !(1..=86400).contains(&input.cooldown)
        || input.retries > 5
        || input.budget_percent > 100
        || !(1..=10080).contains(&input.alert_minutes)
        || !(1.0..=100.).contains(&input.reserve_factor)
        || !(1..=10000000).contains(&input.default_output)
        || !(1..=10000000).contains(&input.image_tokens)
    {
        return Err(bad("请检查熔断、预估或告警参数"));
    }
    let tx = app.db.begin().await?;
    let previous = one(
        &tx,
        "SELECT config FROM operations_config FOR UPDATE",
        vec![],
    )
    .await?;
    if input.email
        && one(
            &tx,
            "SELECT to_jsonb(smtp IS NOT NULL) FROM settings",
            vec![],
        )
        .await?
            != true
    {
        return Err(bad("请先配置 SMTP"));
    }
    if !input.email && previous["email"] == true {
        tx.execute_unprepared("UPDATE notices SET delivery=NULL WHERE delivery='pending'")
            .await?;
    }
    if previous["failures"] != input.failures {
        tx.execute_unprepared("DELETE FROM circuits").await?;
    }
    tx.execute(sql(
        "UPDATE operations_config SET config=$1",
        vec![json!(input).into()],
    ))
    .await?;
    tx.commit().await?;
    Ok(json!(input))
}

pub async fn rule(app: &App, input: Rule) -> Result {
    networks(&input.networks)?;
    if !matches!(
        input.scope.as_str(),
        "user" | "project" | "key" | "upstream"
    ) || (input.scope != "key" && (input.daily != 0. || !input.networks.is_empty()))
    {
        return Err(bad("仅密钥支持 IP 白名单和日限额"));
    }
    if input.rpm == 0
        && input.tpm == 0
        && input.concurrency == 0
        && input.daily == 0.
        && input.networks.is_empty()
    {
        app.db
            .execute(sql(
                "DELETE FROM traffic_rules WHERE scope=$1 AND target=$2",
                vec![input.scope.into(), input.target.into()],
            ))
            .await?;
    } else {
        app.db.execute(sql("INSERT INTO traffic_rules(scope,target,rpm,tpm,concurrency,daily,networks)
         VALUES($1,$2,$3,$4,$5,$6::text::numeric,ARRAY(SELECT value::inet::cidr FROM jsonb_array_elements_text($7)))
         ON CONFLICT(scope,target) DO UPDATE SET rpm=$3,tpm=$4,concurrency=$5,daily=excluded.daily,networks=excluded.networks",
         vec![input.scope.into(),input.target.into(),i64::from(input.rpm).into(),i64::from(input.tpm).into(),i64::from(input.concurrency).into(),amount(Some(input.daily))?.into(),json!(input.networks).into()])).await?;
    }
    Ok(json!({}))
}

pub async fn update_key(
    app: &App,
    actor: Uuid,
    project: Uuid,
    key: Uuid,
    secret: Option<&str>,
    guard: Option<KeyGuard>,
) -> Result {
    let tx = super::projects::key_access(app, actor, project, Some(key)).await?;
    let params = vec![project.into(), key.into()];
    let (change, extra) = if let Some(input) = guard {
        networks(&input.networks)?;
        ("daily=$3::text::numeric,networks=ARRAY(SELECT value::inet::cidr FROM jsonb_array_elements_text($4))",vec![amount(input.daily)?.into(),json!(input.networks).into()])
    } else {
        let token = secret.ok_or(MISSING)?;
        (
            "key_hash=$3,key_prefix=$4",
            vec![digest(token).into(), token[..11].into()],
        )
    };
    let result = one(&tx,&format!("UPDATE api_keys SET {change} WHERE project_id=$1 AND id=$2 AND deleted_at IS NULL RETURNING to_jsonb(id)"),[params,extra].concat()).await?;
    tx.commit().await?;
    Ok(result)
}

pub async fn cost(app: &App, input: Cost) -> Result {
    if input.clear {
        return one(&app.db,"DELETE FROM purchase_prices WHERE upstream_id=$1 AND model=$2 RETURNING to_jsonb(model)",vec![input.upstream_id.into(),input.model.into()]).await;
    }
    one(&app.db,"INSERT INTO purchase_prices(upstream_id,model,input,output,cached,image,per_image)
        SELECT id,$2,$3::text::numeric,$4::text::numeric,$5::text::numeric,$6::text::numeric,$7::text::numeric FROM upstreams WHERE id=$1 AND archived_at IS NULL AND models ? $2
        ON CONFLICT(upstream_id,model) DO UPDATE SET input=excluded.input,output=excluded.output,cached=excluded.cached,image=excluded.image,per_image=excluded.per_image RETURNING to_jsonb(purchase_prices)",
        vec![input.upstream_id.into(),input.model.into(),amount(Some(input.input))?.into(),amount(Some(input.output))?.into(),amount(input.cached)?.into(),amount(input.image)?.into(),amount(input.per_image)?.into()]).await
}

pub async fn resolve(app: &App, actor: Uuid, input: Resolution) -> Result {
    let note = input.reason.trim();
    if note.is_empty() || note.len() > 1000 {
        return Err(bad("请填写处理说明（最多 1000 字节）"));
    }
    let tx = app.db.begin().await?;
    let owner=tx.query_one(sql("SELECT id FROM users WHERE id=(SELECT user_id FROM usage_logs WHERE id=$1 AND finished_at IS NOT NULL) FOR UPDATE",vec![input.id.into()])).await?.ok_or(MISSING)?.try_get_by::<Uuid,_>(0)?;
    if let Some(refund) = input.refund {
        let result=tx.execute(sql("UPDATE users SET balance=balance+$3::text::numeric(26,10) WHERE id=$1 AND $3::text::numeric(26,10)>0
            AND $3::text::numeric(26,10)<=(SELECT cost FROM usage_logs WHERE id=$2) AND NOT EXISTS(SELECT 1 FROM money_events WHERE reference=$2 AND kind='refund')",
            vec![owner.into(),input.id.into(),amount(Some(refund))?.into()])).await?;
        if result.rows_affected() != 1 {
            return Err(bad("退款超出实际扣款、金额无效或已退款"));
        }
        tx.execute(sql(
            "SELECT post_event($1,'refund',$2,$3::text::numeric(26,10),0,$4,$5)",
            vec![
                owner.into(),
                input.id.into(),
                refund.to_string().into(),
                actor.into(),
                note.into(),
            ],
        ))
        .await?;
    }
    tx.execute(sql(
        "UPDATE usage_logs SET review=$2,reviewer=$3 WHERE id=$1",
        vec![input.id.into(), note.into(), actor.into()],
    ))
    .await?;
    tx.commit().await?;
    Ok(json!({}))
}

pub async fn resource(app: &App, input: Resource) -> Result {
    let action = input.action.as_str();
    let kind = input.kind.as_str();
    if kind == "price" {
        let query=match action{
            "archive"=>"WITH saved AS (DELETE FROM model_prices WHERE model=$1 RETURNING *) INSERT INTO archived_prices(model,snapshot) SELECT model,to_jsonb(saved) FROM saved",
            "restore"=>"WITH saved AS (DELETE FROM archived_prices WHERE model=$1 RETURNING snapshot) INSERT INTO model_prices SELECT (jsonb_populate_record(NULL::model_prices,snapshot)).* FROM saved",
            "delete"=>"DELETE FROM archived_prices WHERE model=$1",
            _=>return Err(MISSING),
        };
        if app
            .db
            .execute(sql(query, vec![input.target.into()]))
            .await?
            .rows_affected()
            == 0
        {
            return Err(MISSING);
        }
        return Ok(json!({}));
    }
    let id = input.target.parse::<Uuid>().map_err(|_| MISSING)?;
    let tx = app.db.begin().await?;
    let table = match kind {
        "channel" => "channels",
        "upstream" => "upstreams",
        _ => return Err(MISSING),
    };
    one(
        &tx,
        &format!("SELECT to_jsonb(id) FROM {table} WHERE id=$1 AND NOT removed FOR UPDATE"),
        vec![id.into()],
    )
    .await?;
    if kind=="channel" && action!="restore" && tx.query_one(sql("SELECT 1 FROM projects WHERE channel_id=$1 AND deleted_at IS NULL UNION ALL SELECT 1 FROM upstreams WHERE channel_id=$1 AND NOT removed AND (archived_at IS NULL OR $2)",vec![id.into(),(action=="delete").into()])).await?.is_some(){return Err(bad("该渠道仍有关联项目或上游，请先迁移或移除"))}
    if kind=="upstream" && action=="restore" && tx.query_one(sql("SELECT 1 FROM channels WHERE id=(SELECT channel_id FROM upstreams WHERE id=$1) AND archived_at IS NULL",vec![id.into()])).await?.is_none(){return Err(bad("请先恢复所属渠道"))}
    let change=match action{
        "archive"=>"enabled=false,archived_at=now() WHERE id=$1 AND archived_at IS NULL",
        "restore"=>"archived_at=NULL WHERE id=$1 AND archived_at IS NOT NULL",
        "delete" if kind=="upstream"=>"removed=true,api_key='',api_base='',model_mapping='{}',models='[]' WHERE id=$1 AND archived_at IS NOT NULL",
        "delete"=>"removed=true,name='deleted-'||id::text WHERE id=$1 AND archived_at IS NOT NULL",
        _=>return Err(MISSING),
    };
    if tx
        .execute(sql(
            &format!("UPDATE {table} SET {change}"),
            vec![id.into()],
        ))
        .await?
        .rows_affected()
        == 0
    {
        return Err(MISSING);
    }
    if kind == "upstream" && action != "restore" {
        tx.execute(sql(
            "DELETE FROM probe_targets WHERE upstream_id=$1",
            vec![id.into()],
        ))
        .await?;
        tx.execute(sql(
            "DELETE FROM circuits WHERE upstream_id=$1",
            vec![id.into()],
        ))
        .await?;
        if action == "delete" {
            tx.execute(sql(
                "DELETE FROM purchase_prices WHERE upstream_id=$1",
                vec![id.into()],
            ))
            .await?;
        }
    }
    tx.commit().await?;
    Ok(json!({}))
}
