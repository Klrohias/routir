use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use sea_orm::DbErr;
use serde_json::{json, Value as Data};

#[derive(Debug)]
pub(crate) struct Error(pub StatusCode, pub &'static str);
pub(crate) type Result<T = Data> = std::result::Result<T, Error>;
pub(crate) const DENIED: Error = Error(StatusCode::FORBIDDEN, "无权操作或账号已停用");
pub(crate) const UNAUTHORIZED: Error = Error(StatusCode::UNAUTHORIZED, "凭据无效或已过期");
pub(crate) const MISSING: Error = Error(StatusCode::NOT_FOUND, "资源不存在或已停用");
pub(crate) const INTERNAL: Error = Error(
    StatusCode::INTERNAL_SERVER_ERROR,
    "操作失败，请查看服务端日志",
);
pub(crate) const fn bad(message: &'static str) -> Error {
    Error(StatusCode::BAD_REQUEST, message)
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (
            self.0,
            Json(json!({"error":{"message":self.1,"code":self.0.as_u16()}})),
        )
            .into_response()
    }
}

impl From<DbErr> for Error {
    fn from(err: DbErr) -> Self {
        if err.sql_err().is_some() {
            return bad("数据重复或引用的资源不存在");
        }
        tracing::error!("database: {err}");
        INTERNAL
    }
}
