use crate::db::sql;
use crate::error::Result;
use crate::services::pricing;
use sea_orm::{ConnectionTrait, DatabaseConnection, Statement};
use std::time::{Duration, Instant};
use uuid::Uuid;

use super::usage::{estimate, Usage};

pub(super) struct Meter {
    pub(super) rule: Option<pricing::Rule>,
    pub(super) heartbeat: tokio::task::JoinHandle<()>,
    pub(super) http_status: Option<i32>,
    pub(super) db: DatabaseConnection,
    pub(super) id: Uuid,
    pub(super) usage: Usage,
    pub(super) last: Instant,
    pub(super) responding: bool,
    pub(super) settled: bool,
}

impl Meter {
    pub(super) async fn progress(&mut self) -> Result<()> {
        if !self.usage.started
            || (self.responding && self.last.elapsed() < Duration::from_millis(450))
        {
            return Ok(());
        }
        self.db
            .execute(sql(
                "UPDATE usage_logs SET status='streaming',streamed=true,
         first_token_ms=coalesce(first_token_ms,round(extract(epoch
         FROM clock_timestamp()-created_at)*1000)::bigint),output_tokens=$2
         WHERE id=$1 AND finished_at IS NULL",
                vec![self.id.into(), estimate(self.usage.bytes).into()],
            ))
            .await?;
        self.responding = true;
        self.last = Instant::now();
        Ok(())
    }
    fn settlement(&self, status: &str) -> Statement {
        let usage = &self.usage;
        let charge =
            status != "error" && (usage.output.is_some() || usage.started || status == "completed");
        let output = usage.output.unwrap_or_else(|| estimate(usage.bytes));
        let quote = self.rule.as_ref().filter(|_| charge).and_then(|rule| {
            rule.quote(&pricing::Tokens {
                p: usage.input.unwrap_or_default(),
                c: output,
                cr: usage.cached,
                img: usage.image_tokens,
                image_count: usage.image_count,
                ..usage.details
            })
            .inspect_err(|_| tracing::error!(request=%self.id,"pricing failed"))
            .ok()
        });
        sql(
            "SELECT settle_request($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11::text::numeric,$12,$13,$14,$15)",
            vec![
                self.id.into(),
                status.into(),
                usage.input.unwrap_or_default().into(),
                output.into(),
                usage.output.is_none().into(),
                charge.into(),
                usage.image_count.into(),
                usage.image_tokens.into(),
                usage.cached.into(),
                self.http_status.into(),
                quote.as_ref().map(|q| q.0.to_string()).into(),
                quote.map(|q| q.1).into(),
                serde_json::json!(usage.tools).into(),
                usage.details.cc.saturating_add(usage.details.cc1h).saturating_add(usage.details.cc12h).into(),
                usage.details.cc1h.into(),
            ],
        )
    }
    pub(super) async fn finish(&mut self, status: &str) -> Result<()> {
        self.db.execute(self.settlement(status)).await?;
        self.settled = true;
        Ok(())
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        self.heartbeat.abort();
        if self.settled {
            return;
        }
        let db = self.db.clone();
        let statement = self.settlement("interrupted");
        tokio::spawn(async move {
            if let Err(error) = db.execute(statement).await {
                tracing::error!("settlement: {error}")
            }
        });
    }
}
