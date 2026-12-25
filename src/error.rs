//! Kiểu lỗi chung của ứng dụng.
//!
//! Bản Java dùng `GlobalExceptionHandle`: mọi `RuntimeException` không được bắt
//! sẽ trả về HTTP 500 với body `{"message": "...", "data": null}`.
//! `AppError::Message` giữ nguyên hành vi đó.

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};

#[derive(Debug)]
pub enum AppError {
    /// Lỗi dạng `ApiResponseV2`: `{"message": ..., "data": null}`.
    Message(StatusCode, String),
    /// Body JSON tùy ý (dùng khi controller Java trả cấu trúc riêng).
    #[allow(dead_code)]
    Json(StatusCode, Value),
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    /// Tương đương `throw new RuntimeException(msg)` trong Java (HTTP 500).
    pub fn internal(msg: impl Into<String>) -> Self {
        AppError::Message(StatusCode::INTERNAL_SERVER_ERROR, msg.into())
    }

    pub fn bad_request(msg: impl Into<String>) -> Self {
        AppError::Message(StatusCode::BAD_REQUEST, msg.into())
    }

    pub fn not_found(msg: impl Into<String>) -> Self {
        AppError::Message(StatusCode::NOT_FOUND, msg.into())
    }

    pub fn conflict(msg: impl Into<String>) -> Self {
        AppError::Message(StatusCode::CONFLICT, msg.into())
    }

    pub fn unauthorized(msg: impl Into<String>) -> Self {
        AppError::Message(StatusCode::UNAUTHORIZED, msg.into())
    }

    pub fn forbidden(msg: impl Into<String>) -> Self {
        AppError::Message(StatusCode::FORBIDDEN, msg.into())
    }

    #[allow(dead_code)]
    pub fn json(status: StatusCode, body: Value) -> Self {
        AppError::Json(status, body)
    }

    /// Thông điệp lỗi (dùng khi controller bọc lỗi vào cấu trúc riêng).
    pub fn message(&self) -> String {
        match self {
            AppError::Message(_, m) => m.clone(),
            AppError::Json(_, v) => v
                .get("message")
                .and_then(|m| m.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| v.to_string()),
        }
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message())
    }
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        if e.as_database_error()
            .is_some_and(|d| d.is_unique_violation())
        {
            tracing::warn!("Vi phạm ràng buộc duy nhất: {e}");
            return AppError::conflict("Dữ liệu bị trùng (vi phạm ràng buộc duy nhất)");
        }
        tracing::error!("Lỗi cơ sở dữ liệu: {e}");
        AppError::internal(format!("Lỗi cơ sở dữ liệu: {e}"))
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        match self {
            AppError::Message(status, message) => {
                (status, Json(json!({ "message": message, "data": null }))).into_response()
            }
            AppError::Json(status, body) => (status, Json(body)).into_response(),
        }
    }
}
