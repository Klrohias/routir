use super::mail::transport;
use crate::{
    app::App,
    db::sql,
    error::{Result, INTERNAL},
};
use lettre::{AsyncTransport, Message};
use sea_orm::ConnectionTrait;
use uuid::Uuid;

async fn send(app: &App, email: &str, message: String) -> Result<()> {
    let settings = crate::db::one(
        &app.db,
        "SELECT jsonb_build_object('smtp',smtp,'site_name',site_name) FROM settings",
        vec![],
    )
    .await?;
    let (sender, from) = transport(app, &settings["smtp"])?;
    let mail = Message::builder()
        .from(from)
        .to(email.parse().map_err(|_| INTERNAL)?)
        .subject(format!(
            "{} · 服务通知",
            settings["site_name"].as_str().unwrap_or("Routir")
        ))
        .body(message)
        .map_err(|_| INTERNAL)?;
    sender.send(mail).await.map_err(|_| INTERNAL)?;
    Ok(())
}

async fn deliver(app: &App) -> Result<bool> {
    let Some(row)=app.db.query_one(sql("WITH job AS (SELECT id FROM notices WHERE delivery='pending' AND next_try<=now()
        AND (SELECT (config->>'email')::boolean FROM operations_config) ORDER BY created_at LIMIT 1 FOR UPDATE SKIP LOCKED)
        UPDATE notices n SET next_try=now()+interval '5 minutes',attempts=attempts+1 FROM job,users u
        WHERE n.id=job.id AND n.user_id=u.id RETURNING n.id,u.email,n.message",vec![])).await? else{return Ok(false)};
    let id: Uuid = row.try_get_by(0)?;
    let email: String = row.try_get_by(1)?;
    let ok = send(app, &email, row.try_get_by(2)?).await.is_ok();
    app.db.execute(sql("UPDATE notices SET delivery=CASE WHEN $2 THEN 'sent' WHEN attempts>=3 THEN 'failed' ELSE 'pending' END WHERE id=$1 AND delivery='pending'",vec![id.into(),ok.into()])).await?;
    Ok(true)
}

pub async fn worker(app: App) {
    loop {
        match deliver(&app).await {
            Ok(true) => continue,
            Ok(false) => (),
            Err(error) => tracing::error!(?error, "notification delivery"),
        }
        tokio::time::sleep(std::time::Duration::from_secs(15)).await;
    }
}
