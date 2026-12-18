use crate::error::{Result, MISSING};
use sea_orm::{ConnectionTrait, DatabaseBackend, DbErr, Statement, Value};
use serde_json::Value as Data;

pub(crate) fn sql(query: &str, params: Vec<Value>) -> Statement {
    Statement::from_sql_and_values(DatabaseBackend::Postgres, query, params)
}

pub(crate) async fn one(
    db: &impl ConnectionTrait,
    query: &str,
    params: Vec<Value>,
) -> Result<Data> {
    Ok(db
        .query_one(sql(query, params))
        .await?
        .ok_or(MISSING)?
        .try_get_by(0)?)
}

pub(crate) async fn list(db: &impl ConnectionTrait, query: &str, params: Vec<Value>) -> Result {
    let rows = db
        .query_all(sql(
            &format!("SELECT to_jsonb(items) FROM ({query}) items"),
            params,
        ))
        .await?;
    Ok(Data::Array(
        rows.into_iter()
            .map(|row| row.try_get_by(0))
            .collect::<std::result::Result<_, DbErr>>()?,
    ))
}
