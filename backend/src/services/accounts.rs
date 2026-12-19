use crate::app::App;
use crate::db::{list, one, sql};
use crate::error::{bad, Result, DENIED, INTERNAL, UNAUTHORIZED};
use crate::services::auth::bearer;
use crate::services::crypto::{digest, random};
use axum::http::HeaderMap;
use sea_orm::{ConnectionTrait, TransactionTrait};
use serde_json::json;
use uuid::Uuid;

use super::mail::smtp;
use super::turnstile;
use crate::entities::accounts::{Email, Login, Profile, Registration, Reset, Update};
use argon2::{
    password_hash::{PasswordHash, SaltString},
    Argon2, PasswordHasher, PasswordVerifier,
};
use lettre::{AsyncTransport, Message};
use rand::{rngs::OsRng, Rng};

fn normalize(email: &str) -> Result<String> {
    let email = email.trim().to_lowercase();
    if email.len() > 254 || email.parse::<lettre::Address>().is_err() {
        return Err(bad("邮箱格式不正确"));
    }
    Ok(email)
}

fn username(value: &str) -> Result<String> {
    let name = value.trim().to_lowercase();
    if !(3..=64).contains(&name.len())
        || name.contains('@')
        || name.contains(char::is_whitespace)
        || name.contains(char::is_control)
    {
        return Err(bad("用户名需 3–64 字节且不含 @ 或空白字符"));
    }
    Ok(name)
}

const EMAIL_CHANGE: &str = "verification_enabled AND smtp IS NOT NULL";

pub(crate) async fn send_code(app: App, input: Email) -> Result {
    let email = normalize(&input.email)?;
    issue(
        &app,
        &email,
        &email,
        "注册",
        "registration_enabled AND verification_enabled",
    )
    .await
}

pub(crate) async fn change_code(app: App, headers: HeaderMap, input: Email) -> Result {
    let user = app.user(&headers).await?;
    let email = normalize(&input.email)?;
    issue(
        &app,
        &email,
        &format!("change:{}:{email}", user.id),
        "更换邮箱",
        EMAIL_CHANGE,
    )
    .await
}

pub(crate) async fn reset_code(app: App, input: Email) -> Result {
    let email = normalize(&input.email)?;
    smtp(&app).await?;
    if one(
        &app.db,
        "SELECT to_jsonb(recovery_enabled) FROM settings",
        vec![],
    )
    .await?
        != true
    {
        return Err(bad("密码找回已关闭"));
    }
    if let Some(row) = app
        .db
        .query_one(sql(
            "SELECT id FROM users WHERE email=$1 AND NOT suspended",
            vec![email.clone().into()],
        ))
        .await?
    {
        let id: Uuid = row.try_get_by(0)?;
        tokio::spawn(async move {
            if issue(
                &app,
                &email,
                &format!("reset:{id}:{email}"),
                "重置密码",
                "recovery_enabled",
            )
            .await
            .is_err()
            {
                tracing::warn!("Password reset mail throttled or failed");
            }
        });
    }
    Ok(json!({"sent":true}))
}

async fn issue(app: &App, email: &str, scope: &str, purpose: &str, policy: &str) -> Result {
    let (mailer, from) = smtp(app).await?;
    let code = format!("{:06}", OsRng.gen_range(0..1_000_000));
    let hashed = digest(&format!("{scope}:{code}"));
    let sent = app
        .db
        .execute(sql(
            &format!(
                "INSERT INTO verification_codes(email,digest,expires_at) SELECT $1,$2,
         now()+code_minutes*interval '1 minute' FROM settings
         WHERE {policy} ON CONFLICT(email) DO UPDATE
         SET digest=$2,sent_at=now(),expires_at=excluded.expires_at,attempts=0
         WHERE verification_codes.sent_at<now()-interval '60 seconds'"
            ),
            vec![scope.into(), hashed.clone().into()],
        ))
        .await?;
    if sent.rows_affected() == 0 {
        return Err(bad("验证码已禁用或发送过于频繁"));
    }
    let brand: String = app
        .db
        .query_one(sql("SELECT site_name FROM settings", vec![]))
        .await?
        .ok_or(INTERNAL)?
        .try_get_by(0)?;
    let message = Message::builder()
        .from(from)
        .to(email.parse().map_err(|_| bad("邮箱格式不正确"))?)
        .subject(format!("{brand} {purpose}验证码"))
        .body(format!("你的验证码是 {code}。请勿转发给他人。"))
        .map_err(|_| INTERNAL)?;
    if mailer.send(message).await.is_err() {
        app.db
            .execute(sql(
                "DELETE FROM verification_codes WHERE email=$1 AND digest=$2",
                vec![scope.into(), hashed.into()],
            ))
            .await?;
        return Err(bad("邮件发送失败，请检查 SMTP 配置"));
    }
    Ok(json!({"sent":true}))
}

pub(crate) async fn register(app: App, input: Registration) -> Result {
    turnstile::verify(&app, "register", input.turnstile_token.as_deref()).await?;
    let email = normalize(&input.email)?;
    let name = username(&input.username)?;
    let password = hash_password(input.password).await?;
    let tx = app.db.begin().await?;
    let policy = one(
        &tx,
        "SELECT jsonb_build_object('registration_enabled',registration_enabled,
         'verification_enabled',verification_enabled,'version',agreement_version(agreements))
         FROM settings FOR UPDATE",
        vec![],
    )
    .await?;
    if policy["registration_enabled"] != true {
        return Err(bad("注册已关闭"));
    }
    let version = policy["version"].as_str();
    if version.is_some() && input.accepted_version.as_deref() != version {
        return Err(bad("请阅读并同意最新注册协议后再注册"));
    }
    if policy["verification_enabled"] == true
        && !verify_code(&tx, &email, &input.code.unwrap_or_default()).await?
    {
        tx.commit().await?;
        return Err(bad("验证码无效或已过期"));
    }
    let row = tx
        .query_one(sql(
            "INSERT INTO users(username,email,password_hash,role,accepted_version,accepted_at) VALUES($1,$2,$3,CASE WHEN
         EXISTS(SELECT 1 FROM users) THEN 'user' ELSE 'admin' END,$4,CASE WHEN $4::text IS NOT NULL THEN now() END)
         RETURNING id",
            vec![name.into(), email.into(), password.into(),version.into()],
        ))
        .await?
        .ok_or(INTERNAL)?;
    tx.commit().await?;
    session(&app, row.try_get_by(0)?).await
}

pub(crate) async fn login(app: App, input: Login) -> Result {
    turnstile::verify(&app, "login", input.turnstile_token.as_deref()).await?;
    let row = app
        .db
        .query_one(sql(
            "SELECT id,password_hash FROM users WHERE (username=$1 OR email=$1) AND NOT suspended",
            vec![input.identifier.trim().to_lowercase().into()],
        ))
        .await?
        .ok_or(UNAUTHORIZED)?;
    let hash: String = row.try_get_by(1)?;
    let valid = matches_password(hash, input.password).await?;
    if !valid {
        return Err(UNAUTHORIZED);
    }
    session(&app, row.try_get_by(0)?).await
}

async fn session(app: &App, id: Uuid) -> Result {
    let token = random();
    app.db
        .execute(sql(
            "INSERT INTO sessions(digest,user_id) VALUES($1,$2)",
            vec![digest(&token).into(), id.into()],
        ))
        .await?;
    Ok(json!({"token":token}))
}

pub(crate) async fn logout(app: App, headers: HeaderMap) -> Result {
    app.db
        .execute(sql(
            "DELETE FROM sessions WHERE digest=$1",
            vec![bearer(&headers)?.into()],
        ))
        .await?;
    Ok(json!({}))
}

pub(crate) async fn me(app: App, headers: HeaderMap) -> Result {
    let user = app.user(&headers).await?;
    one(
        &app.db,
        "SELECT (to_jsonb(users)-'password_hash') || jsonb_build_object('unread',(SELECT count(*) FROM notices WHERE user_id=$1 AND read_at IS NULL),'frozen',(SELECT
         coalesce(sum(reserved),0) FROM usage_logs
         WHERE user_id=$1 AND finished_at IS NULL))
         FROM users WHERE id=$1",
        vec![user.id.into()],
    )
    .await
}

pub(crate) async fn users(app: App, headers: HeaderMap) -> Result {
    app.admin(&headers).await?;
    list(
        &app.db,
        "SELECT id,username,email,role,balance,suspended,created_at,accepted_version,accepted_at
         FROM users ORDER BY created_at DESC,id DESC",
        vec![],
    )
    .await
}

pub(crate) async fn save_user(
    app: App,
    headers: HeaderMap,
    id: Option<Uuid>,
    input: Update,
) -> Result {
    let admin = app.admin(&headers).await?;
    if !matches!(input.role.as_str(), "admin" | "user")
        || (Some(admin) == id && (input.role != "admin" || input.suspended))
    {
        return Err(DENIED);
    }
    let name = username(&input.username)?;
    let email = normalize(&input.email)?;
    let hash = match input.password.filter(|value| !value.is_empty()) {
        Some(password) => Some(hash_password(password).await?),
        None if id.is_none() => return Err(bad("请设置初始密码")),
        None => None,
    };
    let params = vec![
        name.into(),
        email.into(),
        hash.into(),
        input.role.into(),
        input.suspended.into(),
    ];
    let tx = app.db.begin().await?;
    let target = id.unwrap_or_else(Uuid::new_v4);
    let mut params = params;
    params.push(target.into());
    if id.is_none() {
        one(
            &tx,
            "INSERT INTO users(username,email,password_hash,role,suspended,id)
           VALUES($1,$2,$3,$4,$5,$6) RETURNING to_jsonb(id)",
            params,
        )
        .await?;
    } else {
        one(
            &tx,
            "UPDATE users SET username=$1,email=$2,password_hash=coalesce($3,password_hash),
        role=$4,suspended=$5 WHERE id=$6 RETURNING to_jsonb(id)",
            params,
        )
        .await?;
        let keep = if admin == target {
            Some(bearer(&headers)?)
        } else {
            None
        };
        revoke_access(&tx, target, keep).await?;
    }
    if let Some(balance) = super::validation::amount(input.balance)? {
        let result = tx.execute(sql(
            "WITH change AS (SELECT id, $2::text::numeric(26,10)-balance AS delta FROM users
             WHERE id=$1 AND ($4::float8 IS NULL OR balance::float8=$4)
             AND $2::text::numeric(26,10) >= coalesce((SELECT sum(reserved) FROM usage_logs WHERE user_id=$1 AND finished_at IS NULL),0)),
             recorded AS (INSERT INTO balance_adjustments(user_id,admin_id,amount)
             SELECT id,$3,delta FROM change WHERE delta<>0)
             UPDATE users SET balance=balance+delta FROM change WHERE users.id=change.id",
            vec![target.into(),balance.into(),admin.into(),input.previous_balance.into()],
        )).await?;
        if result.rows_affected() == 0 {
            return Err(bad("余额已变化或低于冻结额度，请刷新后重试"));
        }
    }
    let user = one(
        &tx,
        "SELECT to_jsonb(users)-'password_hash' FROM users WHERE id=$1",
        vec![target.into()],
    )
    .await?;
    tx.commit().await?;
    Ok(user)
}

async fn revoke_access(
    tx: &sea_orm::DatabaseTransaction,
    id: Uuid,
    keep: Option<String>,
) -> Result<()> {
    tx.execute(sql(
        "DELETE FROM sessions WHERE user_id=$1 AND digest IS DISTINCT FROM $2",
        vec![id.into(), keep.into()],
    ))
    .await?;
    tx.execute(sql(
        "DELETE FROM verification_codes WHERE email LIKE $1 OR email LIKE $2",
        vec![
            format!("reset:{id}:%").into(),
            format!("change:{id}:%").into(),
        ],
    ))
    .await?;
    Ok(())
}

pub(crate) async fn delete_user(app: App, headers: HeaderMap, id: Uuid) -> Result {
    if app.admin(&headers).await? == id {
        return Err(DENIED);
    }
    let tx = app.db.begin().await?;
    one(
        &tx,
        "SELECT to_jsonb(id) FROM users WHERE id=$1 FOR UPDATE",
        vec![id.into()],
    )
    .await?;
    revoke_access(&tx, id, None).await?;
    let removed = tx
        .execute(sql(
            "DELETE FROM users WHERE id=$1 AND balance=0
        AND NOT EXISTS(SELECT 1 FROM projects WHERE user_id=$1)
        AND NOT EXISTS(SELECT 1 FROM api_keys WHERE created_by=$1)
        AND NOT EXISTS(SELECT 1 FROM redeem_codes WHERE redeemed_by=$1)
        AND NOT EXISTS(SELECT 1 FROM balance_adjustments WHERE user_id=$1)
        AND NOT EXISTS(SELECT 1 FROM usage_logs WHERE user_id=$1 OR actor_id=$1)",
            vec![id.into()],
        ))
        .await?;
    if removed.rows_affected() == 0 {
        return Err(bad("账户有余额、项目、密钥、兑换或调用记录，请改用停用"));
    }
    tx.commit().await?;
    Ok(json!({}))
}

async fn hash_password(password: String) -> Result<String> {
    if !(8..=256).contains(&password.len()) {
        return Err(bad("密码需 8–256 字节"));
    }
    let password = tokio::task::spawn_blocking(move || {
        Argon2::default()
            .hash_password(password.as_bytes(), &SaltString::generate(&mut OsRng))
            .map(|hash| hash.to_string())
    })
    .await
    .map_err(|_| INTERNAL)?
    .map_err(|_| INTERNAL)?;
    Ok(password)
}

async fn verify_code(tx: &sea_orm::DatabaseTransaction, scope: &str, code: &str) -> Result<bool> {
    let hashed = digest(&format!("{scope}:{code}"));
    let removed = tx
        .execute(sql(
            "DELETE FROM verification_codes WHERE email=$1 AND digest=$2 AND expires_at>now() AND
         attempts<5",
            vec![scope.into(), hashed.into()],
        ))
        .await?;
    if removed.rows_affected() == 1 {
        return Ok(true);
    }
    tx.execute(sql(
        "UPDATE verification_codes SET attempts=attempts+1 WHERE email=$1 AND attempts<5",
        vec![scope.into()],
    ))
    .await?;
    Ok(false)
}

async fn matches_password(hash: String, password: String) -> Result<bool> {
    let valid = tokio::task::spawn_blocking(move || {
        PasswordHash::new(&hash).is_ok_and(|parsed| {
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok()
        })
    })
    .await
    .map_err(|_| INTERNAL)?;
    Ok(valid)
}

pub(crate) async fn reset(app: App, input: Reset) -> Result {
    smtp(&app).await?;
    let email = normalize(&input.email)?;
    let tx = app.db.begin().await?;
    let invalid = || bad("验证码无效或已过期");
    let row = tx
        .query_one(sql(
            "SELECT id FROM users WHERE email=$1 AND NOT suspended AND (SELECT recovery_enabled
         FROM settings) FOR UPDATE",
            vec![email.clone().into()],
        ))
        .await?
        .ok_or_else(invalid)?;
    let id: Uuid = row.try_get_by(0)?;
    if !verify_code(&tx, &format!("reset:{id}:{email}"), &input.code).await? {
        tx.commit().await?;
        return Err(invalid());
    }
    let hash = hash_password(input.password).await?;
    tx.execute(sql(
        "UPDATE users SET password_hash=$2 WHERE id=$1",
        vec![id.into(), hash.into()],
    ))
    .await?;
    tx.execute(sql(
        "DELETE FROM sessions WHERE user_id=$1",
        vec![id.into()],
    ))
    .await?;
    tx.commit().await?;
    Ok(json!({}))
}

pub(crate) async fn profile(app: App, headers: HeaderMap, input: Profile) -> Result {
    let id = app.user(&headers).await?.id;
    let email = normalize(&input.email)?;
    let name = username(&input.username)?;
    let tx = app.db.begin().await?;
    let row = tx
        .query_one(sql(
            &format!(
                "SELECT password_hash,email,(SELECT {EMAIL_CHANGE}
         FROM settings) FROM users WHERE id=$1 AND NOT suspended FOR UPDATE"
            ),
            vec![id.into()],
        ))
        .await?
        .ok_or(DENIED)?;
    if !matches_password(row.try_get_by(0)?, input.current_password).await? {
        return Err(bad("当前密码不正确"));
    }
    let old: String = row.try_get_by(1)?;
    if old != email && !row.try_get_by::<bool, _>(2)? {
        return Err(bad("未启用邮箱验证，请联系管理员修改邮箱"));
    }
    if old != email
        && !verify_code(
            &tx,
            &format!("change:{id}:{email}"),
            &input.code.unwrap_or_default(),
        )
        .await?
    {
        tx.commit().await?;
        return Err(bad("新邮箱验证码无效或已过期"));
    }
    let hash = match input.password.filter(|value| !value.is_empty()) {
        Some(password) => Some(hash_password(password).await?),
        None => None,
    };
    if hash.is_some() || old != email {
        tx.execute(sql(
            "DELETE FROM sessions WHERE user_id=$1 AND digest<>$2",
            vec![id.into(), bearer(&headers)?.into()],
        ))
        .await?;
        tx.execute(sql(
            "DELETE FROM verification_codes WHERE email=$1",
            vec![format!("reset:{id}:{old}").into()],
        ))
        .await?;
    }
    tx.execute(sql(
        "UPDATE users SET username=$2,email=$3,password_hash=coalesce($4,password_hash)
         WHERE id=$1",
        vec![id.into(), name.into(), email.into(), hash.into()],
    ))
    .await?;
    tx.commit().await?;
    me(app, headers).await
}
