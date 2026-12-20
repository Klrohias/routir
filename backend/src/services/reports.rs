use crate::{
    app::App,
    db::{list, one},
    entities::{accounts::User, operations::Filter},
    error::{Result, DENIED, MISSING},
};
use serde_json::json;

const REQUESTS:&str="SELECT l.id,l.created_at,l.user_id,u.username,p.name project,k.name key_name,k.key_prefix,c.name channel,s.name upstream,
 l.model,l.billable_model,l.routed_model,l.protocol,l.status,l.http_status,l.failure,l.estimated,l.input_tokens,l.output_tokens,l.cached_tokens,
 l.cost,l.supplier_cost,l.shortfall,l.reserved,l.first_token_ms,l.finished_at,l.attempts,l.review,l.reviewer,l.purchase,
 round(extract(epoch FROM coalesce(l.finished_at,clock_timestamp())-l.created_at)*1000) latency_ms,r.amount refund,
 l.shortfall>0 OR l.status IN ('incomplete','expired','interrupted') OR (l.estimated AND l.status='completed') AS abnormal
 FROM usage_logs l JOIN users u ON l.user_id=u.id JOIN projects p ON p.id=l.project_id JOIN api_keys k ON k.id=l.api_key_id
 JOIN channels c ON c.id=l.channel_id LEFT JOIN upstreams s ON s.id=l.upstream_id LEFT JOIN money_events r ON r.kind='refund' AND r.reference=l.id";

async fn overview(app: &App, days: u32) -> Result {
    let values = vec![i64::from(days.clamp(1, 365)).into()];
    let totals=one(&app.db,"SELECT jsonb_build_object('users',(SELECT count(*) FROM users),'active',(SELECT count(*) FROM usage_logs WHERE finished_at IS NULL),
        'frozen',(SELECT coalesce(sum(reserved),0) FROM usage_logs WHERE finished_at IS NULL),
        'count',count(*),'success',count(*) FILTER(WHERE status='completed'),'tokens',coalesce(sum(input_tokens+output_tokens),0),
        'revenue',coalesce(sum(cost-coalesce(r.amount,0)),0),'refunds',coalesce(sum(r.amount),0),'cost',coalesce(sum(supplier_cost),0),
        'profit',sum(cost-supplier_cost-coalesce(r.amount,0)),'unknown',count(*) FILTER(WHERE supplier_cost IS NULL AND status IN ('completed','incomplete','interrupted')),
        'shortfall',coalesce(sum(shortfall),0),'circuits',(SELECT count(*) FROM circuits WHERE retry_at IS NOT NULL))
        FROM usage_logs l LEFT JOIN money_events r ON r.reference=l.id AND r.kind='refund' WHERE l.created_at>now()-$1::bigint*interval '24 hours'",values.clone()).await?;
    let breakdown=list(&app.db,"SELECT s.name upstream,l.billable_model model,count(*) requests,sum(cost-coalesce(r.amount,0)) revenue,sum(supplier_cost) cost,
        sum(cost-coalesce(r.amount,0)-supplier_cost) profit,count(*) FILTER(WHERE supplier_cost IS NULL) missing
        FROM usage_logs l JOIN upstreams s ON l.upstream_id=s.id LEFT JOIN money_events r ON r.reference=l.id AND r.kind='refund'
        WHERE l.created_at>now()-$1::bigint*interval '24 hours' AND status IN ('completed','incomplete','interrupted') GROUP BY s.id,l.billable_model ORDER BY revenue DESC",values).await?;
    let circuits=list(&app.db,"SELECT s.name,model,failures,retry_at,trial FROM circuits JOIN upstreams s ON s.id=upstream_id WHERE retry_at IS NOT NULL ORDER BY retry_at DESC",vec![]).await?;
    let step = match days {
        1 => 300_i64,
        2..=7 => 3600,
        _ => 21600,
    };
    let series=list(&app.db,"WITH buckets AS (
        SELECT floor(extract(epoch FROM now()-l.created_at)/$1::bigint)::int age,
          count(*) requests,count(*) FILTER(WHERE status IN ('error','expired','interrupted','incomplete','rejected')) failures,
          sum(input_tokens+output_tokens) tokens,sum(cost-coalesce(r.amount,0)) revenue
        FROM usage_logs l LEFT JOIN money_events r ON r.reference=l.id AND r.kind='refund'
        WHERE l.created_at>now()-$2::bigint*interval '1 day' GROUP BY 1)
        SELECT now()-(age+1)*$1*interval '1 second' stamp,coalesce(requests,0) requests,
          coalesce(failures,0) failures,coalesce(tokens,0) tokens,coalesce(revenue,0) revenue
        FROM generate_series(0,($2*86400/$1)::int-1) age LEFT JOIN buckets USING(age) ORDER BY age DESC",
        vec![step.into(),i64::from(days.clamp(1,365)).into()]).await?;
    Ok(
        json!({"totals":totals,"breakdown":breakdown,"circuits":circuits,"series":series,"step":step}),
    )
}

async fn controls(app: &App) -> Result {
    let config = one(&app.db, "SELECT config FROM operations_config", vec![]).await?;
    let rules = list(
        &app.db,
        "SELECT * FROM traffic_rules ORDER BY scope,target",
        vec![],
    )
    .await?;
    let targets=list(&app.db,"SELECT 'user' scope,id,username name FROM users UNION ALL
        SELECT 'project',p.id,u.username||' / '||p.name FROM projects p JOIN users u ON u.id=p.user_id WHERE p.deleted_at IS NULL UNION ALL
        SELECT 'key',k.id,u.username||' / '||p.name||' / '||k.name||' · '||k.key_prefix FROM api_keys k JOIN projects p ON p.id=k.project_id JOIN users u ON u.id=p.user_id WHERE k.deleted_at IS NULL UNION ALL
        SELECT 'upstream',id,name FROM upstreams WHERE archived_at IS NULL ORDER BY 1,3",vec![]).await?;
    Ok(json!({"config":config,"rules":rules,"targets":targets}))
}

pub async fn load(app: &App, user: User, page: &str, filter: Filter) -> Result {
    let offset = i64::from(filter.offset.unwrap_or(0));
    let query = filter.q.unwrap_or_default();
    if page == "notices" {
        return list(&app.db,"SELECT id,category,message,created_at,read_at,delivery FROM notices WHERE user_id=$1 ORDER BY created_at DESC,id LIMIT 51 OFFSET $2",vec![user.id.into(),offset.into()]).await;
    }
    if page == "wallet" {
        return list(&app.db,"SELECT id,kind,reference,amount,frozen,balance_after,frozen_after,created_at FROM money_events WHERE user_id=$1 ORDER BY seq DESC LIMIT 51 OFFSET $2",vec![user.id.into(),offset.into()]).await;
    }
    if !user.admin {
        return Err(DENIED);
    }
    let status = filter.status.unwrap_or_default();
    match page{
        "dashboard"=>overview(app,filter.days.unwrap_or(1)).await,
        "controls"=>controls(app).await,
        "costs"=>list(&app.db,"SELECT s.id upstream_id,s.name,m.model,p.input,p.output,p.cached,p.image,p.per_image FROM upstreams s CROSS JOIN LATERAL jsonb_array_elements_text(s.models) m(model) LEFT JOIN purchase_prices p ON p.upstream_id=s.id AND p.model=m.model WHERE s.archived_at IS NULL ORDER BY s.name,m.model",vec![]).await,
        "archive"=>list(&app.db,"SELECT 'channel' kind,id::text target,name,archived_at FROM channels WHERE archived_at IS NOT NULL AND NOT removed UNION ALL SELECT 'upstream',id::text,name,archived_at FROM upstreams WHERE archived_at IS NOT NULL AND NOT removed UNION ALL SELECT 'price',model,model,archived_at FROM archived_prices ORDER BY archived_at DESC",vec![]).await,
        "requests"=>list(&app.db,&format!("SELECT * FROM ({REQUESTS}) records WHERE ($1='' OR concat_ws(' ',id,username,project,key_name,key_prefix,channel,upstream,model,protocol) ILIKE '%'||$1||'%')
          AND ($3='' OR status=$3 OR ($3='active' AND finished_at IS NULL) OR ($3='abnormal' AND abnormal AND review IS NULL) OR ($3='reviewed' AND review IS NOT NULL)) ORDER BY created_at DESC,id LIMIT 51 OFFSET $2"),vec![query.into(),offset.into(),status.into()]).await,
        "funds"=>list(&app.db,"SELECT e.*,u.username FROM money_events e LEFT JOIN users u ON u.id=e.user_id WHERE ($1='' OR concat_ws(' ',username,e.id,e.user_id,reference) ILIKE '%'||$1||'%') AND ($3='' OR kind=$3) ORDER BY seq DESC LIMIT 51 OFFSET $2",vec![query.into(),offset.into(),status.into()]).await,
        "reconcile"=>list(&app.db,"SELECT * FROM reconciliation WHERE ($1='' OR username ILIKE '%'||$1||'%') AND ($3='' OR difference<>0 OR frozen_difference<>0) ORDER BY abs(difference)+abs(frozen_difference) DESC,username LIMIT 51 OFFSET $2",vec![query.into(),offset.into(),status.into()]).await,
        "audit"=>list(&app.db,"SELECT * FROM audit_events WHERE $1='' OR concat_ws(' ',actor,username,path,target) ILIKE '%'||$1||'%' ORDER BY created_at DESC,id LIMIT 51 OFFSET $2",vec![query.into(),offset.into()]).await,
        _=>Err(MISSING)
    }
}
