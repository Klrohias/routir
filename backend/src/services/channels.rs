use crate::app::App;
use crate::db::{list, one};
use crate::error::{bad, Result};
use crate::services::validation::name;
use axum::http::HeaderMap;
use uuid::Uuid;

use crate::entities::channels::Channel;

pub(crate) async fn channels(app: App, headers: HeaderMap) -> Result {
    let user = app.user(&headers).await?;
    list(
        &app.db,
        "SELECT * FROM channels WHERE archived_at IS NULL AND (enabled OR $1) ORDER BY name",
        vec![user.admin.into()],
    )
    .await
}

pub(crate) async fn save_channel(app: App, headers: HeaderMap, input: Channel) -> Result {
    app.admin(&headers).await?;
    if !(0.000001..=999999.).contains(&input.multiplier) {
        return Err(bad("倍率超出范围"));
    }
    one(
        &app.db,
        "INSERT INTO channels(id,name,description,multiplier,enabled) VALUES($1,$2,$3,
         $4::text::numeric,$5) ON CONFLICT(id) DO UPDATE
         SET name=$2,description=$3,multiplier=excluded.multiplier,enabled=$5
         WHERE channels.archived_at IS NULL RETURNING to_jsonb(channels)",
        vec![
            input.id.unwrap_or_else(Uuid::new_v4).into(),
            name(&input.name)?.into(),
            input.description.into(),
            input.multiplier.to_string().into(),
            input.enabled.unwrap_or(true).into(),
        ],
    )
    .await
}
