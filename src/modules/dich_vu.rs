//! Module Quản lý dịch vụ phòng (`/api/service`) – bảng đơn giá điện, nước, rác, wifi, cáp, khác.
//!
//! Chuyển từ `DichVuController`, `DichVuService`.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, put},
    Json, Router,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{FromRow, MySqlPool};

use crate::{
    error::{AppError, AppResult},
    extract::{opt_decimal, JsonBody},
    response::api,
    state::AppState,
};

#[derive(Debug, Clone, FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DichVu {
    pub ma_dich_vu: i32,
    pub don_gia_dien: Option<Decimal>,
    pub don_gia_nuoc: Option<Decimal>,
    pub don_gia_rac: Option<Decimal>,
    pub don_gia_wifi: Option<Decimal>,
    pub don_gia_cap: Option<Decimal>,
    pub don_gia_khac: Option<Decimal>,
}

/// Bảng giá dùng chung (bản ghi đầu tiên, giống `findFirst()` của Java).
pub async fn get_dich_vu(db: &MySqlPool) -> AppResult<DichVu> {
    sqlx::query_as::<_, DichVu>(
        "SELECT ma_dich_vu, don_gia_dien, don_gia_nuoc, don_gia_rac, don_gia_wifi, don_gia_cap, \
         don_gia_khac FROM dich_vu ORDER BY ma_dich_vu LIMIT 1",
    )
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::internal("Dich vu not found"))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DichVuRequest {
    #[serde(default, deserialize_with = "opt_decimal")]
    don_gia_dien: Option<Decimal>,
    #[serde(default, deserialize_with = "opt_decimal")]
    don_gia_nuoc: Option<Decimal>,
    #[serde(default, deserialize_with = "opt_decimal")]
    don_gia_rac: Option<Decimal>,
    #[serde(default, deserialize_with = "opt_decimal")]
    don_gia_wifi: Option<Decimal>,
    #[serde(default, deserialize_with = "opt_decimal")]
    don_gia_cap: Option<Decimal>,
    #[serde(default, deserialize_with = "opt_decimal")]
    don_gia_khac: Option<Decimal>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(get_service))
        .route("/:id", put(update_service))
}

async fn get_service(State(s): State<AppState>) -> AppResult<(StatusCode, Json<Value>)> {
    Ok(api(200, "success", get_dich_vu(&s.db).await?))
}

/// Luôn cập nhật bản ghi đầu tiên (bỏ qua `id`), giống bản Java.
async fn update_service(
    State(s): State<AppState>,
    Path(_id): Path<i32>,
    JsonBody(req): JsonBody<DichVuRequest>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let current = get_dich_vu(&s.db).await?;
    sqlx::query(
        "UPDATE dich_vu SET don_gia_dien = ?, don_gia_nuoc = ?, don_gia_rac = ?, don_gia_cap = ?, \
         don_gia_wifi = ?, don_gia_khac = ? WHERE ma_dich_vu = ?",
    )
    .bind(req.don_gia_dien)
    .bind(req.don_gia_nuoc)
    .bind(req.don_gia_rac)
    .bind(req.don_gia_cap)
    .bind(req.don_gia_wifi)
    .bind(req.don_gia_khac)
    .bind(current.ma_dich_vu)
    .execute(&s.db)
    .await?;
    Ok(api(200, "success", get_dich_vu(&s.db).await?))
}
