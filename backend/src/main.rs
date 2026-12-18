mod app;
mod db;
mod entities;
mod error;
mod routes;
mod services;
mod web;

use app::App;
use std::env;

#[tokio::main]
async fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut config = std::collections::HashMap::new();
    if std::path::Path::new(".env").exists() {
        for pair in dotenvy::from_path_iter(".env")? {
            let (key, value) = pair?;
            if matches!(key.as_str(), "DATABASE_URL" | "BIND_ADDR") {
                config.insert(key, value);
            }
        }
    }
    let setting = |name: &str| env::var(name).ok().or_else(|| config.get(name).cloned());
    let app = App::connect(setting("DATABASE_URL").ok_or("请设置 DATABASE_URL")?).await?;
    let addr = setting("BIND_ADDR").unwrap_or_else(|| "127.0.0.1:3000".into());
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    services::start_workers(&app);
    let router = routes::router(app);
    tracing::info!(%addr,"Routir listening");
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await?;
    Ok(())
}
