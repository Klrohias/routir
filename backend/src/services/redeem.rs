use crate::app::App;
use crate::db::{list, sql};
use crate::error::{bad, Result, INTERNAL};
use crate::services::crypto::digest;
use axum::http::HeaderMap;
use sea_orm::ConnectionTrait;
use serde_json::{json, Value as Data};

use crate::entities::redeem::{Batch, Redeem};
use crate::services::turnstile;
use rand::{rngs::OsRng, Rng};

pub(crate) async fn generate(app: App, headers: HeaderMap, input: Batch) -> Result {
    app.admin(&headers).await?;
    if !(1..=10000).contains(&input.count) || !(0.00000001..1e12).contains(&input.amount) {
        return Err(bad("请输入正数额度，数量 1–10000"));
    }
    let mut rows = Vec::with_capacity(input.count);
    for _ in 0..input.count {
        let code = format!("RT-{}", hex::encode_upper(OsRng.gen::<[u8; 16]>()));
        rows.push(json!({"hash":digest(&code),"sealed":app.seal(&code,b"redeem")?}));
    }
    app.db
        .execute(sql(
            "INSERT INTO redeem_codes(code_hash,sealed_code,amount) SELECT hash,sealed,
         $2::text::numeric FROM jsonb_to_recordset($1) AS codes(hash text,sealed text)",
            vec![Data::Array(rows).into(), input.amount.to_string().into()],
        ))
        .await?;
    Ok(json!({"count":input.count}))
}

pub(crate) async fn codes(app: App, headers: HeaderMap) -> Result {
    app.admin(&headers).await?;
    let mut data = list(
        &app.db,
        "SELECT r.id,r.sealed_code AS code,r.amount,r.created_at,r.redeemed_at,u.username
         FROM redeem_codes r LEFT JOIN users u ON u.id=r.redeemed_by
         WHERE r.sealed_code IS NOT NULL ORDER BY r.created_at DESC",
        vec![],
    )
    .await?;
    for item in data.as_array_mut().ok_or(INTERNAL)? {
        item["code"] = json!(app.open(item["code"].as_str().ok_or(INTERNAL)?, b"redeem")?);
    }
    Ok(data)
}

pub(crate) async fn remove(app: App, headers: HeaderMap, id: Option<uuid::Uuid>) -> Result {
    app.admin(&headers).await?;
    let result = app
        .db
        .execute(sql(
            "UPDATE redeem_codes SET sealed_code=NULL,code_hash='removed:'||id::text
         WHERE sealed_code IS NOT NULL AND (id=$1 OR ($1 IS NULL AND redeemed_at IS NOT NULL))",
            vec![id.into()],
        ))
        .await?;
    Ok(json!({"count":result.rows_affected()}))
}

pub(crate) async fn redeem(app: App, headers: HeaderMap, input: Redeem) -> Result {
    turnstile::verify(&app, "redeem", input.turnstile_token.as_deref()).await?;
    let user = app.user(&headers).await?;
    let row = app
        .db
        .query_one(sql(
            "WITH claimed AS (UPDATE redeem_codes SET redeemed_by=$1,redeemed_at=now()
         WHERE code_hash=$2 AND redeemed_by IS NULL AND sealed_code IS NOT NULL
         RETURNING amount) UPDATE users SET balance=balance+claimed.amount
         FROM claimed WHERE users.id=$1 RETURNING jsonb_build_object('balance',balance,'amount',
         claimed.amount)",
            vec![
                user.id.into(),
                digest(&input.code.trim().to_uppercase()).into(),
            ],
        ))
        .await?
        .ok_or(bad("兑换码无效或已使用"))?;
    Ok(row.try_get_by(0)?)
}
