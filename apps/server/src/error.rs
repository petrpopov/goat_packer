use axum::{
    Json,
    http::StatusCode as S,
    response::{IntoResponse, Response},
};
use serde_json::json;
#[derive(Debug)]
pub struct Error(pub S, pub &'static str, pub String);
pub type Result<T> = std::result::Result<T, Error>;
impl Error {
    pub fn bad(msg: impl ToString) -> Self {
        Self(S::BAD_REQUEST, "BAD_REQUEST", msg.to_string())
    }
    pub fn missing() -> Self {
        Self(S::NOT_FOUND, "NOT_FOUND", "Не найдено".into())
    }
    pub fn auth() -> Self {
        Self(S::UNAUTHORIZED, "UNAUTHORIZED", "Нужна сессия".into())
    }
    pub fn denied() -> Self {
        Self(S::FORBIDDEN, "FORBIDDEN", "Доступ запрещён".into())
    }
    pub fn conflict(msg: &str) -> Self {
        Self(S::CONFLICT, "CONFLICT", msg.into())
    }
    pub fn quota(msg: &str) -> Self {
        Self(S::TOO_MANY_REQUESTS, "QUOTA_EXCEEDED", msg.into())
    }
    pub fn big() -> Self {
        Self(
            S::PAYLOAD_TOO_LARGE,
            "FILE_TOO_LARGE",
            "Слишком большой файл".into(),
        )
    }
    pub fn internal(e: impl std::fmt::Display) -> Self {
        tracing::error!(error=%e,"request failed");
        Self(
            S::INTERNAL_SERVER_ERROR,
            "INTERNAL",
            "Внутренняя ошибка сервиса".into(),
        )
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.2)
    }
}
impl std::error::Error for Error {}
impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        if matches!(e, sqlx::Error::RowNotFound) {
            Self::missing()
        } else {
            Self::internal(e)
        }
    }
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::internal(e)
    }
}
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"code":self.1,"message":self.2}))).into_response()
    }
}
