//! Các cấu trúc response dùng chung (module `SoTroOnline-dungchung` của bản Java).

use axum::{http::StatusCode, Json};
use serde::Serialize;
use serde_json::{json, Value};

/// `ApiResponseV2`: `{"message": ..., "data": ...}`.
pub fn v2<T: Serialize>(message: &str, data: T) -> Json<Value> {
    Json(json!({ "message": message, "data": data }))
}

/// `ApiResponseV2` kèm mã HTTP.
pub fn v2_status<T: Serialize>(
    status: StatusCode,
    message: &str,
    data: T,
) -> (StatusCode, Json<Value>) {
    (status, v2(message, data))
}

/// `ApiResponse<T>`: `{"status": ..., "message": ..., "data": ...}`, mã HTTP = `status`.
pub fn api<T: Serialize>(status: u16, message: &str, data: T) -> (StatusCode, Json<Value>) {
    (
        StatusCode::from_u16(status).unwrap_or(StatusCode::OK),
        Json(json!({ "status": status, "message": message, "data": data })),
    )
}

/// `PagedResponse<T>` của bản Java (trang bắt đầu từ 0).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PagedResponse<T: Serialize> {
    pub content: Vec<T>,
    pub page: i64,
    pub size: i64,
    pub total_pages: i64,
    pub total_elements: i64,
    pub first: bool,
    pub last: bool,
    pub has_next: bool,
    pub has_previous: bool,
}

impl<T: Serialize> PagedResponse<T> {
    pub fn new(content: Vec<T>, page: i64, size: i64, total_elements: i64) -> Self {
        let total_pages = if size > 0 {
            (total_elements + size - 1) / size
        } else {
            0
        };
        PagedResponse {
            content,
            page,
            size,
            total_pages,
            total_elements,
            first: page == 0,
            last: page >= total_pages - 1,
            has_next: page < total_pages - 1,
            has_previous: page > 0,
        }
    }
}

/// Chuẩn hóa tham số phân trang (Spring `PageRequest.of` không chấp nhận số âm / size 0).
pub fn normalize_page(page: Option<i64>, size: Option<i64>, default_size: i64) -> (i64, i64) {
    let page = page.unwrap_or(0).max(0);
    let size = size.unwrap_or(default_size);
    let size = if size <= 0 { default_size } else { size };
    (page, size)
}
