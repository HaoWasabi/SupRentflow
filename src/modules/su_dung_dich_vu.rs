//! Module chỉ số điện nước hằng tháng (`/api/service-using`).
//!
//! Chuyển từ `SuDungDichVuController`, `SuDungDichVuService`.

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{FromRow, MySqlPool};

use crate::{
    access::{own_room, own_usage},
    auth::{current_user, AuthUser},
    error::{AppError, AppResult},
    extract::{opt_date, opt_i32, JsonBody},
    modules::phong::find_phong,
    response::{v2, v2_status},
    state::AppState,
};

/// Serialize đúng cấu trúc `SuDungDichVuResponse` của Java.
#[derive(Debug, Clone, FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuDungDichVu {
    pub id: i32,
    pub ma_phong: Option<i32>,
    pub ten_phong: Option<String>,
    pub ma_quan_ly: Option<i32>,
    pub thang_nam: Option<NaiveDate>,
    pub chi_so_dien_cu: Option<i64>,
    pub chi_so_dien_moi: Option<i64>,
    pub chi_so_nuoc_cu: Option<i64>,
    pub chi_so_nuoc_moi: Option<i64>,
    pub trang_thai: Option<String>,
}

impl SuDungDichVu {
    pub fn so_dien(&self) -> i64 {
        self.chi_so_dien_moi.unwrap_or(0) - self.chi_so_dien_cu.unwrap_or(0)
    }

    pub fn so_nuoc(&self) -> i64 {
        self.chi_so_nuoc_moi.unwrap_or(0) - self.chi_so_nuoc_cu.unwrap_or(0)
    }
}

// Các cột chỉ số trong DB là DECIMAL nhưng entity Java dùng Integer -> ép về số nguyên.
const SELECT: &str = "SELECT s.id, s.phong_ma_phong AS ma_phong, p.ten_phong, s.ma_quan_ly, s.thang_nam, \
     CAST(s.chi_so_dien_cu AS SIGNED) AS chi_so_dien_cu, CAST(s.chi_so_dien_moi AS SIGNED) AS chi_so_dien_moi, \
     CAST(s.chi_so_nuoc_cu AS SIGNED) AS chi_so_nuoc_cu, CAST(s.chi_so_nuoc_moi AS SIGNED) AS chi_so_nuoc_moi, \
     s.trang_thai \
     FROM su_dung_dich_vu s LEFT JOIN phong p ON p.ma_phong = s.phong_ma_phong";

async fn fetch_all(db: &MySqlPool, sql: String, arg: Option<i32>) -> AppResult<Vec<SuDungDichVu>> {
    let q = sqlx::query_as::<_, SuDungDichVu>(&sql);
    let q = match arg {
        Some(a) => q.bind(a),
        None => q,
    };
    Ok(q.fetch_all(db).await?)
}

pub async fn find_usage(db: &MySqlPool, id: i32) -> AppResult<Option<SuDungDichVu>> {
    let sql = format!("{SELECT} WHERE s.id = ?");
    Ok(sqlx::query_as::<_, SuDungDichVu>(&sql).bind(id).fetch_optional(db).await?)
}

/// Chỉ số điện nước đang hiệu lực của phòng trong tháng (`findByPhongAndThangNam`).
pub async fn find_usage_for_month(db: &MySqlPool, room_id: i32, thang: u32, nam: i32) -> AppResult<Option<SuDungDichVu>> {
    let sql = format!(
        "{SELECT} WHERE s.phong_ma_phong = ? AND MONTH(s.thang_nam) = ? AND YEAR(s.thang_nam) = ? \
         AND s.trang_thai = 'hoatDong' ORDER BY s.id DESC LIMIT 1"
    );
    Ok(sqlx::query_as::<_, SuDungDichVu>(&sql)
        .bind(room_id)
        .bind(thang)
        .bind(nam)
        .fetch_optional(db)
        .await?)
}

async fn active_by_manager(db: &MySqlPool, manager_id: i32) -> AppResult<Vec<SuDungDichVu>> {
    fetch_all(
        db,
        format!("{SELECT} WHERE s.ma_quan_ly = ? AND s.trang_thai = 'hoatDong' ORDER BY s.thang_nam DESC"),
        Some(manager_id),
    )
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuDungDichVuRequest {
    #[serde(default, deserialize_with = "opt_i32")]
    ma_phong: Option<i32>,
    #[serde(default, deserialize_with = "opt_date")]
    thang_nam: Option<NaiveDate>,
    #[serde(default, deserialize_with = "opt_i32")]
    chi_so_dien_cu: Option<i32>,
    #[serde(default, deserialize_with = "opt_i32")]
    chi_so_dien_moi: Option<i32>,
    #[serde(default, deserialize_with = "opt_i32")]
    chi_so_nuoc_cu: Option<i32>,
    #[serde(default, deserialize_with = "opt_i32")]
    chi_so_nuoc_moi: Option<i32>,
    #[serde(default)]
    trang_thai: Option<String>,
}

fn not_found(id: i32) -> AppError {
    AppError::not_found(format!("không tìm thấy sử dụng dịch vụ id: {id}"))
}

/// Kiểm tra chỉ số: đủ 4 giá trị, không âm, chỉ số mới >= chỉ số cũ.
pub fn validate_readings(
    dien_cu: Option<i32>,
    dien_moi: Option<i32>,
    nuoc_cu: Option<i32>,
    nuoc_moi: Option<i32>,
) -> AppResult<()> {
    let (Some(dc), Some(dm), Some(nc), Some(nm)) = (dien_cu, dien_moi, nuoc_cu, nuoc_moi) else {
        return Err(AppError::bad_request(
            "Phải nhập đủ chỉ số điện cũ/mới và nước cũ/mới",
        ));
    };
    if dc < 0 || dm < 0 || nc < 0 || nm < 0 {
        return Err(AppError::bad_request("Chỉ số điện nước không được âm"));
    }
    if dm < dc {
        return Err(AppError::bad_request(format!(
            "Chỉ số điện mới ({dm}) nhỏ hơn chỉ số điện cũ ({dc})"
        )));
    }
    if nm < nc {
        return Err(AppError::bad_request(format!(
            "Chỉ số nước mới ({nm}) nhỏ hơn chỉ số nước cũ ({nc})"
        )));
    }
    Ok(())
}

/// Chỉ số gần nhất của phòng trước tháng `thang_nam` (dùng để điền chỉ số cũ còn thiếu).
async fn previous_usage(db: &MySqlPool, room_id: i32, thang_nam: NaiveDate) -> AppResult<Option<SuDungDichVu>> {
    let first_day = thang_nam.with_day(1).unwrap_or(thang_nam);
    let sql = format!(
        "{SELECT} WHERE s.phong_ma_phong = ? AND s.thang_nam < ? AND s.trang_thai = 'hoatDong' \
         ORDER BY s.thang_nam DESC, s.id DESC LIMIT 1"
    );
    Ok(sqlx::query_as::<_, SuDungDichVu>(&sql)
        .bind(room_id)
        .bind(first_day)
        .fetch_optional(db)
        .await?)
}

/// Không cho sửa / xóa chỉ số khi tháng đó đã có hóa đơn (chưa hủy), tránh lệch số liệu.
async fn ensure_not_invoiced(db: &MySqlPool, usage: &SuDungDichVu) -> AppResult<()> {
    let (Some(room_id), Some(tn)) = (usage.ma_phong, usage.thang_nam) else {
        return Ok(());
    };
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM hoa_don hd \
         JOIN hop_dong_phong hdp ON hdp.ma_hop_dong_phong = hd.ma_hop_dong_phong \
         WHERE hdp.ma_phong = ? AND hd.thang = ? AND hd.nam = ? AND hd.trang_thai <> 'DA_XOA'",
    )
    .bind(room_id)
    .bind(tn.month())
    .bind(tn.year())
    .fetch_one(db)
    .await?;
    if count > 0 {
        return Err(AppError::conflict(format!(
            "Tháng {}/{} đã có hóa đơn, hãy hủy hóa đơn trước khi sửa chỉ số",
            tn.month(),
            tn.year()
        )));
    }
    Ok(())
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", axum::routing::post(create))
        .route("/all", get(get_all))
        .route("/active", get(get_active))
        .route("/manager/:ma_quan_ly", get(get_by_manager))
        .route("/room/:ma_phong", get(get_by_room))
        .route("/:id", get(get_by_id).put(update).delete(remove))
}

/// Chỉ trả dữ liệu của các phòng thuộc người đăng nhập.
async fn get_all(State(s): State<AppState>, user: AuthUser) -> AppResult<Json<Value>> {
    Ok(v2(
        "success",
        fetch_all(&s.db, format!("{SELECT} WHERE p.ma_quan_ly = ? ORDER BY s.id"), Some(user.id)).await?,
    ))
}

async fn user_usage(s: &AppState, headers: &HeaderMap) -> AppResult<Vec<SuDungDichVu>> {
    let user = current_user(s, headers).await?;
    active_by_manager(&s.db, user.ma_tai_khoan).await
}

async fn get_active(State(s): State<AppState>, headers: HeaderMap) -> Response {
    match user_usage(&s, &headers).await {
        Ok(list) => v2("success", list).into_response(),
        Err(e) => v2_status(StatusCode::BAD_REQUEST, "error", e.message()).into_response(),
    }
}

async fn manager_usage(s: &AppState, headers: &HeaderMap, ma_quan_ly: i32) -> AppResult<Option<Vec<SuDungDichVu>>> {
    let user = current_user(s, headers).await?;
    if user.ma_tai_khoan != ma_quan_ly {
        return Ok(None);
    }
    Ok(Some(active_by_manager(&s.db, ma_quan_ly).await?))
}

async fn get_by_manager(State(s): State<AppState>, headers: HeaderMap, Path(ma_quan_ly): Path<i32>) -> Response {
    match manager_usage(&s, &headers, ma_quan_ly).await {
        Ok(Some(list)) => v2("success", list).into_response(),
        Ok(None) => v2_status(
            StatusCode::FORBIDDEN,
            "error",
            "Access denied: You can only access your own service usage data",
        )
        .into_response(),
        Err(e) => v2_status(StatusCode::BAD_REQUEST, "error", e.message()).into_response(),
    }
}

async fn get_by_id(State(s): State<AppState>, user: AuthUser, Path(id): Path<i32>) -> AppResult<Json<Value>> {
    own_usage(&s.db, user.id, id).await?;
    let usage = find_usage(&s.db, id).await?.ok_or_else(|| not_found(id))?;
    Ok(v2("success", usage))
}

async fn get_by_room(State(s): State<AppState>, user: AuthUser, Path(ma_phong): Path<i32>) -> AppResult<Json<Value>> {
    own_room(&s.db, user.id, ma_phong).await?;
    let list = fetch_all(
        &s.db,
        format!("{SELECT} WHERE s.phong_ma_phong = ? AND s.trang_thai = 'hoatDong' ORDER BY s.thang_nam DESC"),
        Some(ma_phong),
    )
    .await?;
    Ok(v2("success", list))
}

async fn create(
    State(s): State<AppState>,
    user: AuthUser,
    JsonBody(mut req): JsonBody<SuDungDichVuRequest>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let thang_nam = req
        .thang_nam
        .ok_or_else(|| AppError::bad_request("thangNam không được để trống"))?;
    let room_id = req.ma_phong.unwrap_or(0);
    own_room(&s.db, user.id, room_id).await?;
    let room = find_phong(&s.db, room_id)
        .await?
        .ok_or_else(|| AppError::not_found(format!("không tìm thấy phòng id: {room_id}")))?;

    if find_usage_for_month(&s.db, room_id, thang_nam.month(), thang_nam.year())
        .await?
        .is_some()
    {
        return Err(AppError::conflict("chỉ số điện nước ở tháng này đã tồn tại"));
    }

    // Thiếu chỉ số cũ thì lấy chỉ số mới của tháng gần nhất trước đó
    if req.chi_so_dien_cu.is_none() || req.chi_so_nuoc_cu.is_none() {
        if let Some(prev) = previous_usage(&s.db, room_id, thang_nam).await? {
            let to_i32 = |v: Option<i64>| v.and_then(|x| i32::try_from(x).ok());
            req.chi_so_dien_cu = req.chi_so_dien_cu.or(to_i32(prev.chi_so_dien_moi));
            req.chi_so_nuoc_cu = req.chi_so_nuoc_cu.or(to_i32(prev.chi_so_nuoc_moi));
        }
    }
    validate_readings(req.chi_so_dien_cu, req.chi_so_dien_moi, req.chi_so_nuoc_cu, req.chi_so_nuoc_moi)?;

    let trang_thai = match req.trang_thai.as_deref().map(str::trim) {
        None | Some("") => "hoatDong",
        Some("hoatDong") => "hoatDong",
        Some("daXoa") => "daXoa",
        Some(other) => {
            return Err(AppError::internal(format!(
                "No enum constant com.so_tro_online.quan_ly_hop_dong_dich_vu.entity.TrangThai.{other}"
            )))
        }
    };

    let result = sqlx::query(
        "INSERT INTO su_dung_dich_vu (thang_nam, chi_so_dien_cu, chi_so_dien_moi, chi_so_nuoc_cu, \
         chi_so_nuoc_moi, trang_thai, phong_ma_phong, ma_quan_ly) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(thang_nam)
    .bind(req.chi_so_dien_cu)
    .bind(req.chi_so_dien_moi)
    .bind(req.chi_so_nuoc_cu)
    .bind(req.chi_so_nuoc_moi)
    .bind(trang_thai)
    .bind(room_id)
    .bind(room.ma_quan_ly)
    .execute(&s.db)
    .await?;

    let id = result.last_insert_id() as i32;
    let usage = find_usage(&s.db, id).await?.ok_or_else(|| not_found(id))?;
    Ok(v2_status(StatusCode::CREATED, "success", usage))
}

async fn update(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
    JsonBody(req): JsonBody<SuDungDichVuRequest>,
) -> AppResult<Json<Value>> {
    own_usage(&s.db, user.id, id).await?;
    let current = find_usage(&s.db, id).await?.ok_or_else(|| not_found(id))?;
    validate_readings(req.chi_so_dien_cu, req.chi_so_dien_moi, req.chi_so_nuoc_cu, req.chi_so_nuoc_moi)?;
    ensure_not_invoiced(&s.db, &current).await?;
    sqlx::query(
        "UPDATE su_dung_dich_vu SET chi_so_dien_cu = ?, chi_so_dien_moi = ?, chi_so_nuoc_cu = ?, \
         chi_so_nuoc_moi = ? WHERE id = ?",
    )
    .bind(req.chi_so_dien_cu)
    .bind(req.chi_so_dien_moi)
    .bind(req.chi_so_nuoc_cu)
    .bind(req.chi_so_nuoc_moi)
    .bind(id)
    .execute(&s.db)
    .await?;
    let usage = find_usage(&s.db, id).await?.ok_or_else(|| not_found(id))?;
    Ok(v2("success", usage))
}

async fn remove(State(s): State<AppState>, user: AuthUser, Path(id): Path<i32>) -> AppResult<Json<Value>> {
    own_usage(&s.db, user.id, id).await?;
    let current = find_usage(&s.db, id).await?.ok_or_else(|| not_found(id))?;
    ensure_not_invoiced(&s.db, &current).await?;
    sqlx::query("UPDATE su_dung_dich_vu SET trang_thai = 'daXoa' WHERE id = ?")
        .bind(id)
        .execute(&s.db)
        .await?;
    Ok(v2("success", Value::Null))
}

#[cfg(test)]
mod tests {
    use super::validate_readings;

    #[test]
    fn readings_must_be_complete_non_negative_and_increasing() {
        assert!(validate_readings(Some(100), Some(150), Some(10), Some(12)).is_ok());
        assert!(validate_readings(Some(100), Some(100), Some(10), Some(10)).is_ok());
        assert!(validate_readings(None, Some(150), Some(10), Some(12)).is_err());
        assert!(validate_readings(Some(100), Some(90), Some(10), Some(12)).is_err());
        assert!(validate_readings(Some(100), Some(150), Some(10), Some(9)).is_err());
        assert!(validate_readings(Some(-1), Some(150), Some(10), Some(12)).is_err());
    }
}
