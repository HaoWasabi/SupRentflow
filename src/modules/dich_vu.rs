//! Module quản lý danh mục dịch vụ theo chủ trọ (`/api/service`).

use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{delete, get, post},
    Json, Router,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{FromRow, MySql, MySqlPool, Transaction};

use crate::{
    auth::AuthUser,
    error::{AppError, AppResult},
    extract::{opt_decimal, JsonBody},
    response::api,
    state::AppState,
};

#[derive(Debug, Clone, FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DichVu {
    pub ma_dich_vu: i32,
    pub ten_dich_vu: String,
    pub don_vi_tinh: String,
    pub don_gia: Decimal,
    pub kieu_tinh: String,
    pub trang_thai: String,
    pub ma_quan_ly: i32,
}

const SELECT: &str = "SELECT ma_dich_vu, ten_dich_vu, don_vi_tinh, don_gia, kieu_tinh, \
    trang_thai, ma_quan_ly FROM dich_vu";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DichVuRequest {
    ten_dich_vu: String,
    don_vi_tinh: String,
    #[serde(default, deserialize_with = "opt_decimal")]
    don_gia: Option<Decimal>,
    kieu_tinh: String,
    trang_thai: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HopDongDichVuRequest {
    pub ma_dich_vu: i32,
    #[serde(default, deserialize_with = "opt_decimal")]
    pub don_gia_thoa_thuan: Option<Decimal>,
    #[serde(default, deserialize_with = "opt_decimal")]
    pub so_luong_mac_dinh: Option<Decimal>,
}

#[derive(Debug, Clone, FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HopDongDichVu {
    pub ma_dich_vu: i32,
    pub ten_dich_vu: String,
    pub don_vi_tinh: String,
    pub kieu_tinh: String,
    pub don_gia_thoa_thuan: Decimal,
    pub so_luong_mac_dinh: Option<Decimal>,
    pub trang_thai: String,
    pub trang_thai_dich_vu: String,
}

fn validate_request(req: &DichVuRequest) -> AppResult<(String, String, Decimal, &'static str)> {
    let ten = req.ten_dich_vu.trim();
    let don_vi = req.don_vi_tinh.trim();
    if ten.is_empty() {
        return Err(AppError::bad_request("Tên dịch vụ không được để trống"));
    }
    if ten.chars().count() > 120 {
        return Err(AppError::bad_request(
            "Tên dịch vụ không được dài quá 120 ký tự",
        ));
    }
    if don_vi.is_empty() || don_vi.chars().count() > 40 {
        return Err(AppError::bad_request(
            "Đơn vị tính phải có từ 1 đến 40 ký tự",
        ));
    }
    let don_gia = req
        .don_gia
        .ok_or_else(|| AppError::bad_request("Đơn giá không được để trống"))?;
    if don_gia < Decimal::ZERO {
        return Err(AppError::bad_request("Đơn giá không được âm"));
    }
    let kieu_tinh = match req.kieu_tinh.as_str() {
        "CO_DINH" => "CO_DINH",
        "SO_LUONG" => "SO_LUONG",
        "CHI_SO" => "CHI_SO",
        _ => return Err(AppError::bad_request("Kiểu tính tiền không hợp lệ")),
    };
    match req.trang_thai.as_deref() {
        None | Some("hoatDong") | Some("daNgung") => {}
        Some(_) => return Err(AppError::bad_request("Trạng thái dịch vụ không hợp lệ")),
    }
    Ok((ten.to_string(), don_vi.to_string(), don_gia, kieu_tinh))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(get_all).post(create))
        .route("/:id", get(get_by_id).put(update).delete(deactivate))
        .route("/:id/permanent", delete(delete_service))
        .route("/:id/activate", post(activate))
}

pub async fn contract_services(db: &MySqlPool, contract_id: i32) -> AppResult<Vec<HopDongDichVu>> {
    Ok(sqlx::query_as::<_, HopDongDichVu>(
        "SELECT dv.ma_dich_vu, dv.ten_dich_vu, dv.don_vi_tinh, dv.kieu_tinh, \
         hdv.don_gia_thoa_thuan, hdv.so_luong_mac_dinh, hdv.trang_thai, dv.trang_thai AS trang_thai_dich_vu \
         FROM hop_dong_dich_vu hdv JOIN dich_vu dv ON dv.ma_dich_vu = hdv.ma_dich_vu \
         WHERE hdv.ma_hop_dong_phong = ? ORDER BY dv.ma_dich_vu",
    )
    .bind(contract_id)
    .fetch_all(db)
    .await?)
}

pub async fn save_contract_services(
    tx: &mut Transaction<'_, MySql>,
    manager_id: i32,
    contract_id: i32,
    services: &[HopDongDichVuRequest],
) -> AppResult<()> {
    let mut seen = std::collections::BTreeSet::new();
    for request in services {
        if !seen.insert(request.ma_dich_vu) {
            return Err(AppError::bad_request(format!(
                "Dịch vụ {} bị chọn trùng",
                request.ma_dich_vu
            )));
        }
        if request
            .don_gia_thoa_thuan
            .is_some_and(|v| v < Decimal::ZERO)
            || request.so_luong_mac_dinh.is_some_and(|v| v < Decimal::ZERO)
        {
            return Err(AppError::bad_request("Đơn giá và số lượng không được âm"));
        }
    }

    sqlx::query("UPDATE hop_dong_dich_vu SET trang_thai = 'daNgung' WHERE ma_hop_dong_phong = ?")
        .bind(contract_id)
        .execute(&mut **tx)
        .await?;

    for request in services {
        let service: Option<(i32, String, Decimal, String)> = sqlx::query_as(
            "SELECT ma_quan_ly, trang_thai, don_gia, kieu_tinh FROM dich_vu \
             WHERE ma_dich_vu = ? FOR UPDATE",
        )
        .bind(request.ma_dich_vu)
        .fetch_optional(&mut **tx)
        .await?;
        let Some((owner_id, service_status, catalog_price, kind)) = service else {
            return Err(AppError::not_found(format!(
                "không tìm thấy dịch vụ với id: {}",
                request.ma_dich_vu
            )));
        };
        if owner_id != manager_id {
            return Err(AppError::not_found(format!(
                "không tìm thấy dịch vụ với id: {}",
                request.ma_dich_vu
            )));
        }

        let existing: Option<(Decimal, Option<Decimal>)> = sqlx::query_as(
            "SELECT don_gia_thoa_thuan, so_luong_mac_dinh FROM hop_dong_dich_vu \
             WHERE ma_hop_dong_phong = ? AND ma_dich_vu = ?",
        )
        .bind(contract_id)
        .bind(request.ma_dich_vu)
        .fetch_optional(&mut **tx)
        .await?;
        if service_status != "hoatDong" && existing.is_none() {
            return Err(AppError::bad_request(format!(
                "Dịch vụ {} đã ngừng hoạt động",
                request.ma_dich_vu
            )));
        }

        let agreed_price = request
            .don_gia_thoa_thuan
            .or_else(|| existing.as_ref().map(|value| value.0))
            .unwrap_or(catalog_price);
        let default_quantity = match kind.as_str() {
            "CO_DINH" => Some(Decimal::ONE),
            _ => request
                .so_luong_mac_dinh
                .or_else(|| existing.as_ref().and_then(|value| value.1)),
        };
        if kind == "SO_LUONG" && default_quantity.is_none() {
            return Err(AppError::bad_request(format!(
                "Phải nhập số lượng mặc định cho dịch vụ {}",
                request.ma_dich_vu
            )));
        }
        sqlx::query(
            "INSERT INTO hop_dong_dich_vu \
             (ma_hop_dong_phong, ma_dich_vu, don_gia_thoa_thuan, so_luong_mac_dinh, trang_thai) \
             VALUES (?, ?, ?, ?, 'hoatDong') \
             ON DUPLICATE KEY UPDATE don_gia_thoa_thuan = VALUES(don_gia_thoa_thuan), \
             so_luong_mac_dinh = VALUES(so_luong_mac_dinh), trang_thai = 'hoatDong'",
        )
        .bind(contract_id)
        .bind(request.ma_dich_vu)
        .bind(agreed_price)
        .bind(default_quantity)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

async fn get_all(
    State(s): State<AppState>,
    user: AuthUser,
) -> AppResult<(StatusCode, Json<Value>)> {
    let sql = format!("{SELECT} WHERE ma_quan_ly = ? ORDER BY ma_dich_vu");
    let services = sqlx::query_as::<_, DichVu>(&sql)
        .bind(user.legacy_owner_id)
        .fetch_all(&s.db)
        .await?;
    Ok(api(200, "success", services))
}

async fn get_by_id(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let sql = format!("{SELECT} WHERE ma_dich_vu = ? AND ma_quan_ly = ?");
    let service = sqlx::query_as::<_, DichVu>(&sql)
        .bind(id)
        .bind(user.legacy_owner_id)
        .fetch_optional(&s.db)
        .await?
        .ok_or_else(|| AppError::not_found(format!("không tìm thấy dịch vụ với id: {id}")))?;
    Ok(api(200, "success", service))
}

async fn create(
    State(s): State<AppState>,
    user: AuthUser,
    JsonBody(req): JsonBody<DichVuRequest>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let (ten, don_vi, don_gia, kieu_tinh) = validate_request(&req)?;
    let trang_thai = req.trang_thai.as_deref().unwrap_or("hoatDong");
    let result = sqlx::query(
        "INSERT INTO dich_vu (ten_dich_vu, don_vi_tinh, don_gia, kieu_tinh, trang_thai, ma_quan_ly) \
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(ten)
    .bind(don_vi)
    .bind(don_gia)
    .bind(kieu_tinh)
    .bind(trang_thai)
    .bind(user.legacy_owner_id)
    .execute(&s.db)
    .await?;
    let id = result.last_insert_id() as i32;
    get_by_id(State(s), user, Path(id)).await
}

async fn update(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
    JsonBody(req): JsonBody<DichVuRequest>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let (ten, don_vi, don_gia, kieu_tinh) = validate_request(&req)?;
    let trang_thai = req.trang_thai.as_deref().unwrap_or("hoatDong");
    let existing = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM dich_vu WHERE ma_dich_vu = ? AND ma_quan_ly = ?",
    )
    .bind(id)
    .bind(user.legacy_owner_id)
    .fetch_one(&s.db)
    .await?;
    if existing == 0 {
        return Err(AppError::not_found(format!(
            "không tìm thấy dịch vụ với id: {id}"
        )));
    }
    sqlx::query(
        "UPDATE dich_vu SET ten_dich_vu = ?, don_vi_tinh = ?, don_gia = ?, kieu_tinh = ?, \
         trang_thai = ? WHERE ma_dich_vu = ? AND ma_quan_ly = ?",
    )
    .bind(ten)
    .bind(don_vi)
    .bind(don_gia)
    .bind(kieu_tinh)
    .bind(trang_thai)
    .bind(id)
    .bind(user.legacy_owner_id)
    .execute(&s.db)
    .await?;
    get_by_id(State(s), user, Path(id)).await
}

async fn set_status(db: &MySqlPool, user_id: i32, id: i32, status: &str) -> AppResult<()> {
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM dich_vu WHERE ma_dich_vu = ? AND ma_quan_ly = ?")
            .bind(id)
            .bind(user_id)
            .fetch_one(db)
            .await?;
    if count == 0 {
        return Err(AppError::not_found(format!(
            "không tìm thấy dịch vụ với id: {id}"
        )));
    }
    sqlx::query("UPDATE dich_vu SET trang_thai = ? WHERE ma_dich_vu = ? AND ma_quan_ly = ?")
        .bind(status)
        .bind(id)
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(())
}

async fn deactivate(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Json<Value>> {
    set_status(&s.db, user.legacy_owner_id, id, "daNgung").await?;
    Ok(crate::response::v2("success", Value::Null))
}

async fn delete_service(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Json<Value>> {
    let mut tx = s.db.begin().await?;
    let owner_id = sqlx::query_scalar::<_, i32>(
        "SELECT ma_quan_ly FROM dich_vu WHERE ma_dich_vu = ? FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found(format!("không tìm thấy dịch vụ với id: {id}")))?;
    if owner_id != user.legacy_owner_id {
        return Err(AppError::not_found(format!(
            "không tìm thấy dịch vụ với id: {id}"
        )));
    }

    let contract_links: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM hop_dong_dich_vu WHERE ma_dich_vu = ?")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    let usage_records: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM su_dung_dich_vu_chi_tiet WHERE ma_dich_vu = ?")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    if contract_links > 0 || usage_records > 0 {
        return Err(AppError::conflict(
            "Không thể xóa dịch vụ đã được gắn vào hợp đồng hoặc có dữ liệu sử dụng. Hãy ngừng dịch vụ để giữ lịch sử.",
        ));
    }

    sqlx::query("DELETE FROM dich_vu WHERE ma_dich_vu = ? AND ma_quan_ly = ?")
        .bind(id)
        .bind(user.legacy_owner_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    crate::rbac::audit::record_business(
        &s.db,
        &user,
        "service.delete_permanent",
        "service",
        id,
        serde_json::json!({}),
    )
    .await;
    Ok(crate::response::v2("success", Value::Null))
}

async fn activate(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Json<Value>> {
    set_status(&s.db, user.legacy_owner_id, id, "hoatDong").await?;
    Ok(crate::response::v2("success", Value::Null))
}
