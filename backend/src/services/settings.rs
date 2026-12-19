use crate::app::App;
use crate::db::{one, sql};
use crate::error::{bad, Result, INTERNAL};
use axum::http::HeaderMap;
use sea_orm::{ConnectionTrait, TransactionTrait};
use serde_json::json;
use std::time::Duration;

use super::mail::{current, transport};
use crate::entities::settings::{Settings, Smtp};

fn web_address(value: &str, origin_only: bool) -> Result<String> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(String::new());
    }
    let invalid = || bad("请填写有效的 HTTP(S) 地址，站点 URL 只能包含域名和端口");
    let url = reqwest::Url::parse(value).map_err(|_| invalid())?;
    if value.len() > 2048
        || !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || (origin_only && (url.path() != "/" || url.query().is_some() || url.fragment().is_some()))
    {
        return Err(invalid());
    }
    Ok(if origin_only {
        url.origin().ascii_serialization()
    } else {
        url.to_string()
    })
}

pub(crate) async fn settings(app: App) -> Result {
    one(
            &app.db,
            "SELECT to_jsonb(public_settings) FROM (SELECT registration_enabled,verification_enabled,code_minutes,recovery_enabled,smtp IS NOT NULL AS smtp_ready,
                published_agreements(agreements) AS agreements,agreement_version(agreements) AS agreement_version,
                site_name,site_url,logo_url,site_description,
                jsonb_build_object('enabled',turnstile->'enabled','site_key',turnstile->'site_key','login',turnstile->'login','register',turnstile->'register','redeem',turnstile->'redeem') AS turnstile FROM settings) public_settings",
            vec![],
        )
        .await
}

pub(crate) async fn update_settings(app: App, headers: HeaderMap, input: Settings) -> Result {
    app.admin(&headers).await?;
    if !(1..=60).contains(&input.code_minutes) {
        return Err(bad("验证码有效期应为 1–60 分钟"));
    }
    let name = input.site_name.trim();
    if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
        return Err(bad("站点名称需为 1–64 个字符"));
    }
    if input.site_description.chars().count() > 160 {
        return Err(bad("站点介绍不能超过 160 个字符"));
    }
    let site_url = web_address(&input.site_url, true)?;
    let logo_url = web_address(&input.logo_url, false)?;
    let mut agreements = input.runtime.agreements;
    if let Some(docs) = &mut agreements {
        for doc in [&mut docs.terms, &mut docs.privacy] {
            if !matches!(doc.mode.as_str(), "url" | "markdown") || doc.content.len() > 256 * 1024 {
                return Err(bad("协议格式无效或正文超过 256 KiB"));
            }
            if doc.enabled {
                if doc.content.trim().is_empty() {
                    return Err(bad("请填写已启用的服务条款或隐私政策"));
                }
                if doc.mode == "url" {
                    doc.content = web_address(&doc.content, false)?;
                }
            }
        }
    }
    let level = input.runtime.log_level;
    let mut captcha = input.runtime.turnstile;
    if let Some(c) = &captcha {
        if c.enabled && (c.site_key.trim().is_empty() || c.secret_key.trim().is_empty()) {
            return Err(bad("Turnstile 开启时必须填写站点密钥和密钥"));
        }
    }
    if !matches!(
        level.as_str(),
        "error" | "warn" | "info" | "debug" | "trace"
    ) {
        return Err(bad("日志级别无效"));
    }
    let tx = app.db.begin().await?;
    if let Some(c) = &mut captcha {
        if c.secret_key.trim().is_empty() {
            let existing = one(
                &tx,
                "SELECT turnstile->>'secret_key' FROM settings FOR UPDATE",
                vec![],
            )
            .await?;
            c.secret_key = existing.as_str().unwrap_or_default().to_owned();
        }
    }
    let mail = if let Some(smtp) = input.runtime.smtp {
        let stored = one(
            &tx,
            "SELECT coalesce(smtp,'null'::jsonb) FROM settings FOR UPDATE",
            vec![],
        )
        .await?;
        Some(smtp.prepare(&app, &stored)?)
    } else {
        None
    };
    if mail.is_none() && (input.verification_enabled || input.recovery_enabled) {
        return Err(bad("启用邮箱验证或密码找回时必须配置 SMTP"));
    }
    if mail.is_none()
        && one(
            &tx,
            "SELECT config FROM operations_config FOR UPDATE",
            vec![],
        )
        .await?["email"]
            == true
    {
        return Err(bad("请先在网关策略与告警中关闭邮件通知"));
    }
    tx.execute(sql(
        "UPDATE settings SET registration_enabled=$1,verification_enabled=$2,code_minutes=$3,
                site_name=$4,site_url=$5,
                logo_url=$6,site_description=$7,recovery_enabled=$8,smtp=$9,log_level=$10,
                agreements=coalesce($11,agreements),turnstile=coalesce($12,turnstile)",
        vec![
            input.registration_enabled.into(),
            input.verification_enabled.into(),
            input.code_minutes.into(),
            name.into(),
            site_url.into(),
            logo_url.into(),
            input.site_description.into(),
            input.recovery_enabled.into(),
            mail.into(),
            level.clone().into(),
            agreements.map(|docs| json!(docs)).into(),
            captcha.map(|c| json!(c)).into(),
        ],
    ))
    .await?;
    tx.commit().await?;
    app.logging
        .reload(crate::app::filter(&level))
        .map_err(|_| INTERNAL)?;
    settings(app).await
}

pub(crate) async fn read(app: App, headers: HeaderMap) -> Result {
    app.admin(&headers).await?;
    let mut result = current(&app).await?;
    result["agreements"] = one(&app.db, "SELECT agreements FROM settings", vec![]).await?;
    let mut captcha = one(&app.db, "SELECT turnstile FROM settings", vec![]).await?;
    captcha.as_object_mut().map(|o| {
        o.remove("secret_key");
        o.insert("has_secret_key".into(), json!(true));
    });
    result["turnstile"] = captcha;
    if let Some(fields) = result["smtp"].as_object_mut() {
        let password = fields
            .remove("secret")
            .is_some_and(|value| value.is_string());
        fields.insert("has_password".into(), json!(password));
    }
    Ok(result)
}

pub(crate) async fn test(app: App, headers: HeaderMap, input: Smtp) -> Result {
    app.admin(&headers).await?;
    let data = input.prepare(&app, &current(&app).await?["smtp"])?;
    let (mailer, _) = transport(&app, &data)?;
    match tokio::time::timeout(Duration::from_secs(18), mailer.test_connection()).await {
        Ok(Ok(true)) => Ok(json!({"ok":true})),
        Err(_) => Err(bad("SMTP 连接超时，请检查地址与端口")),
        _ => Err(bad("SMTP 测试失败，请检查连接方式、证书和账号密码")),
    }
}
