use crate::app::App;
use crate::db::one;
use crate::error::{bad, Result, INTERNAL};
use serde_json::{json, Value as Data};
use std::time::Duration;

use crate::entities::settings::Smtp;
use lettre::{
    message::Mailbox, transport::smtp::authentication::Credentials, AsyncSmtpTransport,
    Tokio1Executor,
};

pub(super) type Transport = AsyncSmtpTransport<Tokio1Executor>;

impl Smtp {
    pub fn prepare(self, app: &App, stored: &Data) -> Result<Data> {
        let host = self.host.trim().to_lowercase();
        let username = self.username.trim();
        let from = self.from.trim();
        if host.is_empty()
            || host.len() > 253
            || !host
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'))
            || self.port == 0
            || from.len() > 320
            || username.len() > 320
            || self.password.len() > 4096
        {
            return Err(bad("请检查 SMTP 主机、端口及凭据格式"));
        }
        let secret = if self.mode == "local" {
            if !matches!(host.as_str(), "127.0.0.1" | "localhost")
                || !username.is_empty()
                || !self.password.is_empty()
            {
                return Err(bad(
                    "本地中继只允许 localhost 或 127.0.0.1，且不发送账号密码",
                ));
            }
            None
        } else if username.is_empty() {
            return Err(bad("请填写 SMTP 用户名"));
        } else if self.password.is_empty() {
            if stored["host"] != host
                || stored["port"] != self.port
                || stored["mode"] != self.mode
                || stored["username"] != username
            {
                return Err(bad("首次配置或变更 SMTP 连接信息后，请重新输入密码"));
            }
            Some(
                stored["secret"]
                    .as_str()
                    .ok_or(bad("请填写 SMTP 密码"))?
                    .to_owned(),
            )
        } else {
            Some(app.seal(&self.password, b"smtp")?)
        };
        let data = json!({"host":host,"port":self.port,"mode":self.mode,"username":username,"from":from,"secret":secret});
        transport(app, &data)?;
        Ok(data)
    }
}

pub(super) fn transport(app: &App, data: &Data) -> Result<(Transport, Mailbox)> {
    let host = data["host"]
        .as_str()
        .ok_or(bad("请先在系统设置中配置 SMTP 服务"))?;
    let port = data["port"]
        .as_u64()
        .and_then(|value| u16::try_from(value).ok())
        .ok_or(INTERNAL)?;
    let from = data["from"]
        .as_str()
        .ok_or(INTERNAL)?
        .parse()
        .map_err(|_| bad("发件人邮箱无效"))?;
    let builder = match data["mode"].as_str() {
        Some("local") if matches!(host, "localhost" | "127.0.0.1") => {
            Transport::builder_dangerous("127.0.0.1")
        }
        Some(mode @ ("tls" | "starttls")) => {
            let username = data["username"].as_str().ok_or(INTERNAL)?;
            let password = app.open(data["secret"].as_str().ok_or(INTERNAL)?, b"smtp")?;
            let builder = if mode == "tls" {
                Transport::relay(host)
            } else {
                Transport::starttls_relay(host)
            };
            builder
                .map_err(|_| bad("SMTP 地址无效"))?
                .credentials(Credentials::new(username.to_owned(), password))
        }
        _ => return Err(bad("SMTP 连接方式无效")),
    };
    Ok((
        builder
            .port(port)
            .timeout(Some(Duration::from_secs(15)))
            .build(),
        from,
    ))
}

pub(super) async fn current(app: &App) -> Result<Data> {
    one(
        &app.db,
        "SELECT jsonb_build_object('smtp',smtp,'log_level',log_level) FROM settings",
        vec![],
    )
    .await
}

pub async fn smtp(app: &App) -> Result<(Transport, Mailbox)> {
    transport(app, &current(app).await?["smtp"])
}
