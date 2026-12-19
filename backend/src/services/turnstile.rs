use crate::{
    app::App,
    db::one,
    error::{bad, Result},
};

pub(crate) async fn verify(app: &App, scene: &str, token: Option<&str>) -> Result<()> {
    let config = one(&app.db, "SELECT turnstile FROM settings", vec![]).await?;
    if config["enabled"] != true || config[scene] != true {
        return Ok(());
    }
    let token = token
        .filter(|v| !v.trim().is_empty())
        .ok_or(bad("请完成安全验证"))?;
    let secret = config["secret_key"].as_str().unwrap_or_default();
    if secret.is_empty() {
        return Err(bad("Turnstile 尚未配置完成"));
    }
    let response = reqwest::Client::new()
        .post("https://challenges.cloudflare.com/turnstile/v0/siteverify")
        .form(&[("secret", secret), ("response", token)])
        .send()
        .await
        .map_err(|_| bad("安全验证服务暂不可用"))?;
    let result: serde_json::Value = response.json().await.map_err(|_| bad("安全验证响应无效"))?;
    if result["success"] == true {
        Ok(())
    } else {
        Err(bad("安全验证未通过，请重试"))
    }
}
