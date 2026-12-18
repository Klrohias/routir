use super::crypto::digest;
use crate::app::App;
use crate::db::sql;
use crate::error::{Result, DENIED, UNAUTHORIZED};
use axum::http::{header, HeaderMap};
use sea_orm::{ConnectionTrait, FromQueryResult};
use uuid::Uuid;

use crate::entities::accounts::User;

pub(crate) fn bearer(headers: &HeaderMap) -> Result<String> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(digest)
        .ok_or(UNAUTHORIZED)
}

impl App {
    pub async fn user(&self, headers: &HeaderMap) -> Result<User> {
        let row = self
            .db
            .query_one(sql(
                "SELECT u.id,u.role='admin' AS admin FROM sessions s
         JOIN users u ON u.id=s.user_id WHERE s.digest=$1 AND s.expires_at>now() AND NOT
         u.suspended",
                vec![bearer(headers)?.into()],
            ))
            .await?
            .ok_or(UNAUTHORIZED)?;
        Ok(User::from_query_result(&row, "")?)
    }
    pub async fn admin(&self, headers: &HeaderMap) -> Result<Uuid> {
        let user = self.user(headers).await?;
        if !user.admin {
            return Err(DENIED);
        }
        Ok(user.id)
    }
}
