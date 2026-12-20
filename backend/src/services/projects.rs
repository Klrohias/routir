use crate::app::App;
use crate::db::{list, one, sql};
use crate::error::{bad, Result, DENIED, MISSING};
use crate::services::crypto::{digest, random};
use crate::services::gateway;
use crate::services::validation::name;
use axum::http::HeaderMap;
use sea_orm::{ConnectionTrait, TransactionTrait};
use serde_json::json;
use uuid::Uuid;

use super::validation::amount;
use crate::entities::projects::{Key, KeyPolicy, Ledger, Member, Page, Policy, Project, Toggle};

pub(crate) async fn projects(app: App, headers: HeaderMap) -> Result {
    let user = app.user(&headers).await?;
    list(
        &app.db,
        "SELECT p.*,coalesce(m.role,'owner') AS access,owner.username AS owner_name,
        (SELECT coalesce(sum(CASE WHEN finished_at IS NULL THEN reserved ELSE cost END),0) FROM usage_logs WHERE project_id=p.id AND created_at>=date_trunc('month',now(),'UTC')) AS monthly_used,c.name AS channel,c.enabled AS channel_enabled,
        (SELECT count(*) FROM api_keys WHERE project_id=p.id AND enabled) AS key_count,
        activity.requests,activity.cost
        FROM projects p JOIN users owner ON owner.id=p.user_id LEFT JOIN project_members m ON m.project_id=p.id AND m.user_id=$1 JOIN channels c ON c.id=p.channel_id
        CROSS JOIN LATERAL (SELECT count(*) AS requests, coalesce(sum(cost),0) AS cost
            FROM usage_logs WHERE project_id=p.id AND created_at>now()-interval '24 hours') activity
        WHERE p.deleted_at IS NULL AND (p.user_id=$1 OR m.user_id IS NOT NULL) ORDER BY p.created_at DESC",
        vec![user.id.into()],
    )
    .await
}

pub(crate) async fn save(app: App, headers: HeaderMap, input: Project) -> Result {
    let user = app.user(&headers).await?;
    one(
        &app.db,
        "INSERT INTO projects(id,user_id,name,description,channel_id) SELECT $1,$2,$3,$4,id
         FROM channels WHERE id=$5 AND archived_at IS NULL AND (enabled OR EXISTS(SELECT 1 FROM projects WHERE id=$1 AND user_id=$2 AND channel_id=$5)) FOR SHARE ON CONFLICT(id) DO UPDATE
         SET name=$3,description=$4,channel_id=$5
         WHERE projects.user_id=$2 AND projects.deleted_at IS NULL RETURNING to_jsonb(projects)",
        vec![
            input.id.unwrap_or_else(Uuid::new_v4).into(),
            user.id.into(),
            name(&input.name)?.into(),
            input.description.into(),
            input.channel_id.into(),
        ],
    )
    .await
}

pub(crate) async fn toggle_project(
    app: App,
    headers: HeaderMap,
    project: Uuid,
    input: Toggle,
) -> Result {
    let user = app.user(&headers).await?;
    one(&app.db, "UPDATE projects SET enabled=$3 WHERE id=$1 AND user_id=$2 AND deleted_at IS NULL RETURNING to_jsonb(enabled)",
        vec![project.into(),user.id.into(),input.enabled.into()]).await
}

pub(crate) async fn delete_project(app: App, headers: HeaderMap, project: Uuid) -> Result {
    let user = app.user(&headers).await?;
    let tx = app.db.begin().await?;
    one(&tx,"UPDATE projects SET enabled=false,deleted_at=now(),aliases='{}' WHERE id=$1 AND user_id=$2 AND deleted_at IS NULL RETURNING to_jsonb(id)",vec![project.into(),user.id.into()]).await?;
    tx.execute(sql("UPDATE api_keys SET enabled=false,deleted_at=now(),key_hash='revoked:'||id::text WHERE project_id=$1 AND deleted_at IS NULL",vec![project.into()])).await?;
    tx.execute(sql(
        "DELETE FROM project_members WHERE project_id=$1",
        vec![project.into()],
    ))
    .await?;
    tx.commit().await?;
    Ok(json!({}))
}

pub async fn authorize(app: &App, headers: &HeaderMap, project: Uuid) -> Result<Uuid> {
    let user = app.user(headers).await?;
    app.db
        .query_one(sql(
            "SELECT id FROM projects WHERE id=$1 AND deleted_at IS NULL AND (user_id=$2 OR EXISTS(SELECT 1
         FROM project_members WHERE project_id=$1 AND user_id=$2))",
            vec![project.into(), user.id.into()],
        ))
        .await?
        .ok_or(MISSING)?;
    Ok(user.id)
}

pub(crate) async fn keys(app: App, headers: HeaderMap, project: Uuid) -> Result {
    let actor = authorize(&app, &headers, project).await?;
    list(
        &app.db,
        "SELECT k.id,k.name,key_prefix,last_used_at,k.created_at,k.enabled,k.allowed_models,
                k.created_by,u.username AS creator,
                (p.user_id=$2 OR (k.created_by=$2 AND EXISTS(SELECT 1 FROM project_members
                  WHERE project_id=p.id AND user_id=$2 AND role='developer'))) AS can_manage,
                k.allowed_protocols,k.spending_limit,k.expires_at,k.networks,k.daily,
                (SELECT coalesce(sum(CASE WHEN finished_at IS NULL THEN reserved ELSE cost END),0)
                 FROM usage_logs WHERE api_key_id=k.id) AS spent
         FROM api_keys k JOIN users u ON u.id=k.created_by JOIN projects p ON p.id=k.project_id
         WHERE k.project_id=$1 AND k.deleted_at IS NULL ORDER BY k.created_at DESC",
        vec![project.into(), actor.into()],
    )
    .await
}

pub(super) async fn key_access(
    app: &App,
    actor: Uuid,
    project: Uuid,
    key: Option<Uuid>,
) -> Result<sea_orm::DatabaseTransaction> {
    let tx = app.db.begin().await?;
    let owner_id: Uuid = tx
        .query_one(sql(
            "SELECT user_id FROM projects WHERE id=$1 AND deleted_at IS NULL FOR SHARE",
            vec![project.into()],
        ))
        .await?
        .ok_or(DENIED)?
        .try_get_by(0)?;
    if actor != owner_id {
        tx.query_one(sql(
            "SELECT 1 FROM project_members WHERE project_id=$1 AND user_id=$2 AND role='developer' FOR SHARE",
            vec![project.into(),actor.into()],
        )).await?.ok_or(DENIED)?;
        if let Some(id) = key {
            tx.query_one(sql(
                "SELECT 1 FROM api_keys WHERE project_id=$1 AND id=$2 AND created_by=$3 AND deleted_at IS NULL FOR UPDATE",
                vec![project.into(),id.into(),actor.into()],
            )).await?.ok_or(DENIED)?;
        }
    }
    Ok(tx)
}

pub(crate) async fn create_key(app: App, headers: HeaderMap, project: Uuid, input: Key) -> Result {
    let actor = app.user(&headers).await?.id;
    let tx = key_access(&app, actor, project, None).await?;
    let key = format!("rk_{}", random());
    let mut data = one(
        &tx,
        "INSERT INTO api_keys(project_id,name,key_hash,key_prefix,created_by) VALUES ($1,$2,$3,$4,$5)
         RETURNING to_jsonb(api_keys)-'key_hash'",
        vec![
            project.into(),
            name(&input.name)?.into(),
            digest(&key).into(),
            key[..11].into(),
            actor.into(),
        ],
    )
    .await?;
    tx.commit().await?;
    data["key"] = json!(key);
    Ok(data)
}

pub(crate) async fn delete_key(app: App, headers: HeaderMap, project: Uuid, key: Uuid) -> Result {
    let tx = key_access(&app, app.user(&headers).await?.id, project, Some(key)).await?;
    one(
        &tx,
        "UPDATE api_keys SET enabled=false, deleted_at=now(), key_hash='revoked:' || id::text
         WHERE project_id=$1 AND id=$2 AND deleted_at IS NULL RETURNING to_jsonb(id)",
        vec![project.into(), key.into()],
    )
    .await?;
    tx.commit().await?;
    Ok(json!({}))
}

pub(crate) async fn toggle_key(
    app: App,
    headers: HeaderMap,
    (project, key): (Uuid, Uuid),
    input: Toggle,
) -> Result {
    let tx = key_access(&app, app.user(&headers).await?.id, project, Some(key)).await?;
    let result = one(
        &tx,
        "UPDATE api_keys SET enabled=$3 WHERE project_id=$1 AND id=$2 AND deleted_at IS NULL
         RETURNING to_jsonb(api_keys)-'key_hash'",
        vec![project.into(), key.into(), input.enabled.into()],
    )
    .await?;
    tx.commit().await?;
    Ok(result)
}

pub(crate) async fn monthly(app: App, headers: HeaderMap, project: Uuid, month: String) -> Result {
    authorize(&app, &headers, project).await?;
    let start = chrono::NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d")
        .map_err(|_| bad("请选择有效月份"))?;
    if month.len() != 7
        || month.as_str() < "1970-01"
        || month > chrono::Utc::now().format("%Y-%m").to_string()
    {
        return Err(bad("请选择有效月份"));
    }
    one(&app.db,"WITH entries AS (
       SELECT coalesce(l.actor_id,k.created_by) member_id,u.username member,k.id key_id,k.name key_name,k.key_prefix,
         coalesce(l.billable_model,l.model) model,l.cost,coalesce(r.amount,0) refund,
         l.input_tokens+l.output_tokens tokens,l.tool_cost, l.finished_at IS NULL pending,
         CASE WHEN l.finished_at IS NULL THEN l.reserved ELSE 0 END frozen
       FROM usage_logs l JOIN api_keys k ON k.id=l.api_key_id JOIN users u ON u.id=coalesce(l.actor_id,k.created_by)
       LEFT JOIN money_events r ON r.reference=l.id AND r.kind='refund'
       WHERE l.project_id=$1 AND l.created_at>=($2::date::timestamp AT TIME ZONE 'UTC')
         AND l.created_at<(($2::date+interval '1 month') AT TIME ZONE 'UTC')
    ), grouped AS (
       SELECT member_id,member,key_id,key_name,key_prefix,model,count(*) requests,sum(tokens) tokens,
         sum(cost) gross,sum(refund) refund,sum(cost-refund) net,sum(tool_cost) tool_cost,sum(frozen) frozen,count(*) FILTER(WHERE pending) pending
       FROM entries GROUP BY member_id,member,key_id,key_name,key_prefix,model
    ) SELECT jsonb_build_object('rows',coalesce(jsonb_agg(to_jsonb(grouped) ORDER BY member,key_name,model),'[]'),
       'gross',coalesce(sum(gross),0),'refund',coalesce(sum(refund),0),'net',coalesce(sum(net),0),
       'frozen',coalesce(sum(frozen),0),'pending',coalesce(sum(pending),0)) FROM grouped",vec![project.into(),start.into()]).await
}

pub(crate) async fn usage(app: App, headers: HeaderMap, project: Uuid, page: Page) -> Result {
    authorize(&app, &headers, project).await?;
    let days = page.days.unwrap_or(1);
    if !matches!(days, 1 | 7 | 30) {
        return Err(bad("统计周期应为 1、7 或 30 天"));
    }
    let now = chrono::Utc::now();
    let since = now - chrono::Duration::days(i64::from(days));
    let summary = one(&app.db, "SELECT jsonb_build_object(
        'requests',count(*),'tokens',coalesce(sum(input_tokens+output_tokens),0),
        'cost',coalesce(sum(cost),0),'avg_ms',round(avg(extract(epoch FROM finished_at-created_at)*1000)),
        'earlier', EXISTS(SELECT 1 FROM usage_logs WHERE project_id=$1 AND created_at <= $2))
        FROM usage_logs WHERE project_id=$1 AND created_at>$2 AND created_at<=$3",
        vec![project.into(),since.into(),now.into()]).await?;
    let series = list(&app.db, "SELECT floor(extract(epoch FROM $3::timestamptz-created_at)/3600)::int AS hours_ago,
        count(*) AS requests,sum(input_tokens) AS input,sum(output_tokens) AS output,sum(cost) AS cost,
        sum(extract(epoch FROM finished_at-created_at)*1000) AS elapsed,count(finished_at) AS finished
        FROM usage_logs WHERE project_id=$1 AND created_at>$2 AND created_at<=$3 GROUP BY 1",
        vec![project.into(), since.into(), now.into()]).await?;
    let select =
        "SELECT l.id,k.name AS key_name,k.key_prefix,l.model,l.routed_model,l.protocol,l.status,
         l.input_tokens,l.output_tokens,l.estimated,l.reserved,l.cached_tokens,l.http_status,
         l.shortfall,l.image_count,l.image_tokens,l.per_image,l.cost,l.created_at,
         l.first_token_ms,round(extract(epoch FROM coalesce(l.finished_at,
         clock_timestamp())-l.created_at)*1000) AS latency_ms
         FROM usage_logs l JOIN api_keys k ON k.id=l.api_key_id
         WHERE l.project_id=$1";
    let active = list(
        &app.db,
        &format!("{select} AND finished_at IS NULL ORDER BY l.created_at DESC"),
        vec![project.into()],
    )
    .await?;
    let mut history = list(
        &app.db,
        &format!(
            "{select} AND finished_at IS NOT NULL AND ($3::timestamptz IS NULL OR l.created_at>$3)
             AND l.created_at<=$4 ORDER BY l.created_at DESC LIMIT 51 OFFSET $2"
        ),
        vec![
            project.into(),
            i64::from(page.offset.unwrap_or_default()).into(),
            page.days.map(|_| since).into(),
            now.into(),
        ],
    )
    .await?;
    let more = history.as_array_mut().is_some_and(|rows| {
        let more = rows.len() > 50;
        rows.truncate(50);
        more
    });
    Ok(
        json!({"summary":summary,"series":series,"active":active,"history":history,"more":more,"as_of":now,"days":days}),
    )
}

async fn owner(app: &App, headers: &HeaderMap, project: Uuid) -> Result<Uuid> {
    let user = app.user(headers).await?;
    app.db
        .query_one(sql(
            "SELECT id FROM projects WHERE id=$1 AND user_id=$2 AND deleted_at IS NULL",
            vec![project.into(), user.id.into()],
        ))
        .await?
        .ok_or(DENIED)?;
    Ok(user.id)
}

pub(crate) async fn members(app: App, headers: HeaderMap, project: Uuid) -> Result {
    authorize(&app, &headers, project).await?;
    list(
        &app.db,
        "SELECT u.username,m.role FROM project_members m
         JOIN users u ON m.user_id=u.id WHERE project_id=$1
         ORDER BY u.username",
        vec![project.into()],
    )
    .await
}

pub(crate) async fn member(app: App, headers: HeaderMap, project: Uuid, input: Member) -> Result {
    let id = owner(&app, &headers, project).await?;
    let username = input.username.trim().to_lowercase();
    if input.role == "remove" {
        app.db
            .execute(sql(
                "DELETE FROM project_members WHERE project_id=$1 AND user_id=(SELECT id
         FROM users WHERE username=$2)",
                vec![project.into(), username.into()],
            ))
            .await?;
    } else {
        if !matches!(input.role.as_str(), "viewer" | "developer") {
            return Err(bad("成员角色无效"));
        }
        let result = app
            .db
            .execute(sql(
                "INSERT INTO project_members(project_id,user_id,role) SELECT p.id,u.id,$3
         FROM users u JOIN projects p ON p.id=$1 AND p.deleted_at IS NULL WHERE u.username=$2 AND u.id<>$4 AND NOT u.suspended FOR SHARE OF p
         ON CONFLICT(project_id,user_id) DO UPDATE
         SET role=$3",
                vec![
                    project.into(),
                    username.into(),
                    input.role.into(),
                    id.into(),
                ],
            ))
            .await?;
        if result.rows_affected() == 0 {
            return Err(bad("请选择其他已注册且启用的用户"));
        }
    }
    Ok(json!({}))
}

pub(crate) async fn policy(app: App, headers: HeaderMap, project: Uuid, input: Policy) -> Result {
    owner(&app, &headers, project).await?;
    for (alias, target) in &input.aliases {
        if alias.is_empty()
            || alias.len() > 255
            || alias.trim() != alias
            || input.aliases.contains_key(target)
        {
            return Err(bad("别名不能为空、指向自己或其他别名"));
        }
        app.db
            .query_one(sql(
                "SELECT 1 FROM projects p JOIN upstreams u
         ON u.channel_id=p.channel_id AND u.enabled
         JOIN model_prices mp ON mp.model=$2 AND u.models ? mp.model
         WHERE p.id=$1",
                vec![project.into(), target.as_str().into()],
            ))
            .await?
            .ok_or(bad("别名目标需要可用且已定价的上游"))?;
    }
    app.db
        .execute(sql(
            "UPDATE projects SET monthly_budget=$2::text::numeric,aliases=$3 WHERE id=$1 AND deleted_at IS NULL",
            vec![
                project.into(),
                amount(input.monthly_budget)?.into(),
                json!(input.aliases).into(),
            ],
        ))
        .await?;
    Ok(json!({}))
}

pub(crate) async fn key_policy(
    app: App,
    headers: HeaderMap,
    (project, key): (Uuid, Uuid),
    input: KeyPolicy,
) -> Result {
    let tx = key_access(&app, app.user(&headers).await?.id, project, Some(key)).await?;
    if input
        .allowed_protocols
        .iter()
        .any(|protocol| !gateway::PROTOCOLS.contains(&protocol.as_str()))
        || input
            .allowed_models
            .iter()
            .any(|model| model.trim().is_empty() || model.len() > 255)
    {
        return Err(bad("请检查协议或模型权限"));
    }
    let result = tx
        .execute(sql(
            "UPDATE api_keys SET spending_limit=$3::text::numeric,expires_at=$4,allowed_models=$5,
         allowed_protocols=$6,name=coalesce($7,name),enabled=coalesce($8,enabled)
         WHERE project_id=$1 AND id=$2 AND deleted_at IS NULL",
            vec![
                project.into(),
                key.into(),
                amount(input.spending_limit)?.into(),
                input.expires_at.into(),
                json!(input.allowed_models).into(),
                json!(input.allowed_protocols).into(),
                input.name.as_deref().map(name).transpose()?.into(),
                input.enabled.into(),
            ],
        ))
        .await?;
    if result.rows_affected() == 0 {
        return Err(MISSING);
    }
    tx.commit().await?;
    Ok(json!({}))
}

pub(crate) async fn ledger(app: App, headers: HeaderMap, filter: Ledger) -> Result {
    let user = app.user(&headers).await?;
    if let Some(project) = filter.project {
        authorize(&app, &headers, project).await?;
    }
    list(&app.db,"WITH entries AS (
        SELECT l.created_at,l.id,l.status, (to_jsonb(l)-'upstream_id'-'user_id'-'heartbeat'-'review'-'reviewer'-'attempts'-'purchase'-'supplier_cost'-'expected_tokens')||
          jsonb_build_object('project',p.name,'key_name',k.name,'key_prefix',k.key_prefix,'actor',a.username) AS detail
        FROM usage_logs l JOIN projects p ON p.id=l.project_id JOIN api_keys k ON k.id=l.api_key_id LEFT JOIN users a ON l.actor_id=a.id
        WHERE (($2::uuid IS NULL AND l.user_id=$1) OR (l.project_id=$2 AND (p.user_id=$1 OR EXISTS(SELECT 1 FROM project_members WHERE project_id=$2 AND user_id=$1))))
        UNION ALL SELECT redeemed_at,id,'redeemed',jsonb_build_object('amount',amount,'id',id,'created_at',redeemed_at,'status','redeemed')
        FROM redeem_codes WHERE redeemed_by=$1 AND $2 IS NULL
        UNION ALL SELECT created_at,id,'adjusted',jsonb_build_object('amount',amount,'id',id,'created_at',created_at,'status','adjusted')
        FROM balance_adjustments WHERE user_id=$1 AND $2 IS NULL
        UNION ALL SELECT created_at,id,'refund',jsonb_build_object('amount',amount,'id',id,'created_at',created_at,'status','refund','request_id',reference)
        FROM money_events WHERE user_id=$1 AND kind='refund' AND $2 IS NULL
    ) SELECT detail FROM entries WHERE ($3::text IS NULL OR status=$3 OR ($3='failed' AND status IN ('incomplete','error','interrupted','expired','rejected')))
    AND ($4::text IS NULL OR concat_ws(' ',id::text,detail->>'request_id',detail->>'project',detail->>'model',detail->>'billable_model',detail->>'key_name',detail->>'key_prefix',detail->>'protocol') ILIKE '%'||$4||'%')
    ORDER BY created_at DESC,id DESC LIMIT 51 OFFSET $5",vec![user.id.into(),filter.project.into(),filter.status.into(),filter.q.into(),i64::from(filter.offset.unwrap_or_default()).into()]).await.map(super::pricing::describe_rows)
}
