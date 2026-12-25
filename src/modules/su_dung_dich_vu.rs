//! Module chỉ số điện nước hằng tháng (`/api/service-using`).
//!
//! Chuyển từ `SuDungDichVuController`, `SuDungDichVuService`.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{FromRow, MySql, MySqlPool, Transaction};

use crate::{
    access::{own_room, own_usage},
    auth::AuthUser,
    error::{AppError, AppResult},
    extract::{opt_date, opt_decimal, opt_i32, JsonBody},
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
    pub trang_thai: Option<String>,
    #[sqlx(skip)]
    pub chi_tiet_dich_vu: Vec<SuDungDichVuChiTiet>,
}

#[derive(Debug, Clone, FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuDungDichVuChiTiet {
    pub ma_dich_vu: i32,
    pub ten_dich_vu: String,
    pub don_vi_tinh: String,
    pub kieu_tinh: String,
    pub so_luong: Option<Decimal>,
    pub chi_so_cu: Option<Decimal>,
    pub chi_so_moi: Option<Decimal>,
    pub he_so: Decimal,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuDungDichVuChiTietRequest {
    ma_dich_vu: i32,
    #[serde(default, deserialize_with = "opt_decimal")]
    so_luong: Option<Decimal>,
    #[serde(default, deserialize_with = "opt_decimal")]
    chi_so_cu: Option<Decimal>,
    #[serde(default, deserialize_with = "opt_decimal")]
    chi_so_moi: Option<Decimal>,
    #[serde(default, deserialize_with = "opt_decimal")]
    he_so: Option<Decimal>,
}

#[derive(FromRow)]
struct UsageDetailRow {
    id_su_dung_dich_vu: i32,
    ma_dich_vu: i32,
    ten_dich_vu: String,
    don_vi_tinh: String,
    kieu_tinh: String,
    so_luong: Option<Decimal>,
    chi_so_cu: Option<Decimal>,
    chi_so_moi: Option<Decimal>,
    he_so: Decimal,
}

const SELECT: &str =
    "SELECT s.id, s.phong_ma_phong AS ma_phong, p.ten_phong, s.ma_quan_ly, s.thang_nam, \
     s.trang_thai \
     FROM su_dung_dich_vu s LEFT JOIN phong p ON p.ma_phong = s.phong_ma_phong";

async fn fetch_all(db: &MySqlPool, sql: String, arg: Option<i32>) -> AppResult<Vec<SuDungDichVu>> {
    let q = sqlx::query_as::<_, SuDungDichVu>(&sql);
    let q = match arg {
        Some(a) => q.bind(a),
        None => q,
    };
    attach_details(db, q.fetch_all(db).await?).await
}

pub async fn find_usage(db: &MySqlPool, id: i32) -> AppResult<Option<SuDungDichVu>> {
    let sql = format!("{SELECT} WHERE s.id = ?");
    let usage = sqlx::query_as::<_, SuDungDichVu>(&sql)
        .bind(id)
        .fetch_optional(db)
        .await?;
    match usage {
        Some(usage) => Ok(attach_details(db, vec![usage]).await?.into_iter().next()),
        None => Ok(None),
    }
}

async fn attach_details(
    db: &MySqlPool,
    mut usages: Vec<SuDungDichVu>,
) -> AppResult<Vec<SuDungDichVu>> {
    if usages.is_empty() {
        return Ok(usages);
    }
    let mut qb = sqlx::QueryBuilder::<MySql>::new(
        "SELECT sd.id_su_dung_dich_vu, sd.ma_dich_vu, dv.ten_dich_vu, dv.don_vi_tinh, dv.kieu_tinh, \
         sd.so_luong, sd.chi_so_cu, sd.chi_so_moi, sd.he_so \
         FROM su_dung_dich_vu_chi_tiet sd JOIN dich_vu dv ON dv.ma_dich_vu = sd.ma_dich_vu \
         WHERE sd.id_su_dung_dich_vu IN (",
    );
    let mut sep = qb.separated(", ");
    for usage in &usages {
        sep.push_bind(usage.id);
    }
    sep.push_unseparated(") ORDER BY id");
    let details: Vec<UsageDetailRow> = qb.build_query_as::<UsageDetailRow>().fetch_all(db).await?;
    for usage in &mut usages {
        usage.chi_tiet_dich_vu = details
            .iter()
            .filter(|detail| detail.id_su_dung_dich_vu == usage.id)
            .map(|detail| SuDungDichVuChiTiet {
                ma_dich_vu: detail.ma_dich_vu,
                ten_dich_vu: detail.ten_dich_vu.clone(),
                don_vi_tinh: detail.don_vi_tinh.clone(),
                kieu_tinh: detail.kieu_tinh.clone(),
                so_luong: detail.so_luong,
                chi_so_cu: detail.chi_so_cu,
                chi_so_moi: detail.chi_so_moi,
                he_so: detail.he_so,
            })
            .collect();
    }
    Ok(usages)
}

/// Chỉ số điện nước đang hiệu lực của phòng trong tháng (`findByPhongAndThangNam`).
pub async fn find_usage_for_month(
    db: &MySqlPool,
    room_id: i32,
    thang: u32,
    nam: i32,
) -> AppResult<Option<SuDungDichVu>> {
    let sql = format!(
        "{SELECT} WHERE s.phong_ma_phong = ? AND MONTH(s.thang_nam) = ? AND YEAR(s.thang_nam) = ? \
         AND s.trang_thai = 'hoatDong' ORDER BY s.id DESC LIMIT 1"
    );
    let usage = sqlx::query_as::<_, SuDungDichVu>(&sql)
        .bind(room_id)
        .bind(thang)
        .bind(nam)
        .fetch_optional(db)
        .await?;
    match usage {
        Some(usage) => Ok(attach_details(db, vec![usage]).await?.into_iter().next()),
        None => Ok(None),
    }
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
    #[serde(default)]
    trang_thai: Option<String>,
    chi_tiet_dich_vu: Option<Vec<SuDungDichVuChiTietRequest>>,
}

fn not_found(id: i32) -> AppError {
    AppError::not_found(format!("không tìm thấy sử dụng dịch vụ id: {id}"))
}

fn validate_index_reading(old: Option<Decimal>, new: Option<Decimal>) -> AppResult<()> {
    let (Some(old), Some(new)) = (old, new) else {
        return Err(AppError::bad_request(
            "Phải nhập đủ chỉ số cũ và chỉ số mới cho dịch vụ",
        ));
    };
    if old < Decimal::ZERO || new < Decimal::ZERO {
        return Err(AppError::bad_request("Chỉ số dịch vụ không được âm"));
    }
    if new < old {
        return Err(AppError::bad_request(
            "Chỉ số mới không được nhỏ hơn chỉ số cũ",
        ));
    }
    Ok(())
}

async fn write_usage_details(
    tx: &mut Transaction<'_, MySql>,
    usage_id: i32,
    manager_id: i32,
    details: &[SuDungDichVuChiTietRequest],
) -> AppResult<()> {
    let usage: Option<(Option<i32>, Option<NaiveDate>)> =
        sqlx::query_as("SELECT phong_ma_phong, thang_nam FROM su_dung_dich_vu WHERE id = ?")
            .bind(usage_id)
            .fetch_optional(&mut **tx)
            .await?;
    let Some((Some(room_id), Some(month))) = usage else {
        return Err(AppError::bad_request(
            "Bản ghi sử dụng dịch vụ thiếu phòng hoặc kỳ tính",
        ));
    };
    let month_start = month.with_day(1).unwrap_or(month);

    let mut seen = std::collections::BTreeSet::new();
    for detail in details {
        if !seen.insert(detail.ma_dich_vu) {
            return Err(AppError::bad_request(format!(
                "Dịch vụ {} bị nhập trùng trong kỳ",
                detail.ma_dich_vu
            )));
        }
        if detail.so_luong.is_some_and(|value| value < Decimal::ZERO)
            || detail.he_so.is_some_and(|value| value < Decimal::ZERO)
        {
            return Err(AppError::bad_request("Số lượng và hệ số không được âm"));
        }
        let service: Option<(i32, String)> =
            sqlx::query_as("SELECT ma_quan_ly, kieu_tinh FROM dich_vu WHERE ma_dich_vu = ?")
                .bind(detail.ma_dich_vu)
                .fetch_optional(&mut **tx)
                .await?;
        let Some((owner_id, kind)) = service else {
            return Err(AppError::not_found(format!(
                "không tìm thấy dịch vụ với id: {}",
                detail.ma_dich_vu
            )));
        };
        if owner_id != manager_id {
            return Err(AppError::not_found(format!(
                "không tìm thấy dịch vụ với id: {}",
                detail.ma_dich_vu
            )));
        }
        let linked: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM hop_dong_dich_vu hdv \
             JOIN hop_dong_phong hdp ON hdp.ma_hop_dong_phong = hdv.ma_hop_dong_phong \
             WHERE hdp.ma_quan_ly = ? AND hdp.ma_phong = ? AND hdv.ma_dich_vu = ? \
               AND hdv.trang_thai = 'hoatDong' AND hdp.ngay_bat_dau <= LAST_DAY(?) \
               AND COALESCE(LEAST(hdp.ngay_ket_thuc, hdp.ngay_thanh_ly), \
                            hdp.ngay_ket_thuc, hdp.ngay_thanh_ly) >= ?",
        )
        .bind(manager_id)
        .bind(room_id)
        .bind(detail.ma_dich_vu)
        .bind(month_start)
        .bind(month_start)
        .fetch_one(&mut **tx)
        .await?;
        if linked == 0 {
            return Err(AppError::bad_request(format!(
                "Dịch vụ {} không thuộc hợp đồng của phòng trong kỳ này",
                detail.ma_dich_vu
            )));
        }
        match kind.as_str() {
            "CO_DINH" => {
                return Err(AppError::bad_request(
                    "Dịch vụ cố định không nhận dữ liệu sử dụng theo kỳ",
                ))
            }
            "SO_LUONG" if detail.so_luong.is_none() => {
                return Err(AppError::bad_request(format!(
                    "Phải nhập số lượng cho dịch vụ {}",
                    detail.ma_dich_vu
                )))
            }
            "CHI_SO" => {
                validate_index_reading(detail.chi_so_cu, detail.chi_so_moi)?;
            }
            "SO_LUONG" => {
                if detail.chi_so_cu.is_some() || detail.chi_so_moi.is_some() {
                    validate_index_reading(detail.chi_so_cu, detail.chi_so_moi)?;
                }
            }
            _ => return Err(AppError::bad_request("Kiểu tính tiền dịch vụ không hợp lệ")),
        }

        sqlx::query(
            "INSERT INTO su_dung_dich_vu_chi_tiet \
             (id_su_dung_dich_vu, ma_dich_vu, so_luong, chi_so_cu, chi_so_moi, he_so) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(usage_id)
        .bind(detail.ma_dich_vu)
        .bind(detail.so_luong)
        .bind(detail.chi_so_cu)
        .bind(detail.chi_so_moi)
        .bind(detail.he_so.unwrap_or(Decimal::ONE))
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// Chỉ số gần nhất của phòng trước tháng `thang_nam` (dùng để điền chỉ số cũ còn thiếu).
async fn previous_usage(
    db: &MySqlPool,
    room_id: i32,
    thang_nam: NaiveDate,
) -> AppResult<Option<SuDungDichVu>> {
    let first_day = thang_nam.with_day(1).unwrap_or(thang_nam);
    let sql = format!(
        "{SELECT} WHERE s.phong_ma_phong = ? AND s.thang_nam < ? AND s.trang_thai = 'hoatDong' \
         ORDER BY s.thang_nam DESC, s.id DESC LIMIT 1"
    );
    let usage = sqlx::query_as::<_, SuDungDichVu>(&sql)
        .bind(room_id)
        .bind(first_day)
        .fetch_optional(db)
        .await?;
    match usage {
        Some(usage) => Ok(attach_details(db, vec![usage]).await?.into_iter().next()),
        None => Ok(None),
    }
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
        fetch_all(
            &s.db,
            format!("{SELECT} WHERE p.ma_quan_ly = ? ORDER BY s.id"),
            Some(user.legacy_owner_id),
        )
        .await?,
    ))
}

async fn get_active(State(s): State<AppState>, user: AuthUser) -> Response {
    match active_by_manager(&s.db, user.legacy_owner_id).await {
        Ok(list) => v2("success", list).into_response(),
        Err(e) => v2_status(StatusCode::BAD_REQUEST, "error", e.message()).into_response(),
    }
}

/// Giữ tương thích API cũ: `ma_quan_ly` trên đường dẫn phải đúng chủ dữ liệu (legacy owner) của
/// workspace người gọi; giá trị khác (tồn tại hay không) đều bị từ chối như nhau.
async fn manager_usage(
    s: &AppState,
    user: &AuthUser,
    ma_quan_ly: i32,
) -> AppResult<Option<Vec<SuDungDichVu>>> {
    if user.legacy_owner_id != ma_quan_ly {
        return Ok(None);
    }
    Ok(Some(active_by_manager(&s.db, user.legacy_owner_id).await?))
}

async fn get_by_manager(
    State(s): State<AppState>,
    user: AuthUser,
    Path(ma_quan_ly): Path<i32>,
) -> Response {
    match manager_usage(&s, &user, ma_quan_ly).await {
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

async fn get_by_id(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Json<Value>> {
    own_usage(&s.db, user.legacy_owner_id, id).await?;
    let usage = find_usage(&s.db, id).await?.ok_or_else(|| not_found(id))?;
    Ok(v2("success", usage))
}

async fn get_by_room(
    State(s): State<AppState>,
    user: AuthUser,
    Path(ma_phong): Path<i32>,
) -> AppResult<Json<Value>> {
    own_room(&s.db, user.legacy_owner_id, ma_phong).await?;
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
    own_room(&s.db, user.legacy_owner_id, room_id).await?;
    let room = find_phong(&s.db, room_id)
        .await?
        .ok_or_else(|| AppError::not_found(format!("không tìm thấy phòng id: {room_id}")))?;

    if find_usage_for_month(&s.db, room_id, thang_nam.month(), thang_nam.year())
        .await?
        .is_some()
    {
        return Err(AppError::conflict(
            "chỉ số điện nước ở tháng này đã tồn tại",
        ));
    }

    let mut service_details = req
        .chi_tiet_dich_vu
        .take()
        .ok_or_else(|| AppError::bad_request("chiTietDichVu không được để trống"))?;
    if service_details
        .iter()
        .any(|detail| detail.chi_so_cu.is_none())
    {
        if let Some(previous) = previous_usage(&s.db, room_id, thang_nam).await? {
            for detail in &mut service_details {
                if detail.chi_so_cu.is_none() {
                    detail.chi_so_cu = previous
                        .chi_tiet_dich_vu
                        .iter()
                        .find(|previous_detail| previous_detail.ma_dich_vu == detail.ma_dich_vu)
                        .and_then(|previous_detail| previous_detail.chi_so_moi);
                }
            }
        }
    }

    let trang_thai = match req.trang_thai.as_deref().map(str::trim) {
        None | Some("") => "hoatDong",
        Some("hoatDong") => "hoatDong",
        Some("daXoa") => "daXoa",
        Some(other) => {
            return Err(AppError::bad_request(format!(
                "Trạng thái không hợp lệ: {other}"
            )))
        }
    };

    let mut tx = s.db.begin().await?;
    let result = sqlx::query(
        "INSERT INTO su_dung_dich_vu (thang_nam, trang_thai, phong_ma_phong, ma_quan_ly) \
         VALUES (?, ?, ?, ?)",
    )
    .bind(thang_nam)
    .bind(trang_thai)
    .bind(room_id)
    .bind(room.ma_quan_ly)
    .execute(&mut *tx)
    .await?;

    let id = result.last_insert_id() as i32;
    write_usage_details(&mut tx, id, user.legacy_owner_id, &service_details).await?;
    tx.commit().await?;
    let usage = find_usage(&s.db, id).await?.ok_or_else(|| not_found(id))?;
    Ok(v2_status(StatusCode::CREATED, "success", usage))
}

async fn update(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
    JsonBody(mut req): JsonBody<SuDungDichVuRequest>,
) -> AppResult<Json<Value>> {
    own_usage(&s.db, user.legacy_owner_id, id).await?;
    let current = find_usage(&s.db, id).await?.ok_or_else(|| not_found(id))?;
    let details = req
        .chi_tiet_dich_vu
        .take()
        .ok_or_else(|| AppError::bad_request("chiTietDichVu không được để trống"))?;
    ensure_not_invoiced(&s.db, &current).await?;
    let mut tx = s.db.begin().await?;
    sqlx::query("DELETE FROM su_dung_dich_vu_chi_tiet WHERE id_su_dung_dich_vu = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    write_usage_details(&mut tx, id, user.legacy_owner_id, &details).await?;
    tx.commit().await?;
    let usage = find_usage(&s.db, id).await?.ok_or_else(|| not_found(id))?;
    Ok(v2("success", usage))
}

async fn remove(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Json<Value>> {
    own_usage(&s.db, user.legacy_owner_id, id).await?;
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
    use super::validate_index_reading;
    use rust_decimal::Decimal;

    #[test]
    fn service_readings_must_be_complete_non_negative_and_increasing() {
        let reading = |value| Some(Decimal::from(value));
        assert!(validate_index_reading(reading(100), reading(150)).is_ok());
        assert!(validate_index_reading(reading(100), reading(100)).is_ok());
        assert!(validate_index_reading(None, reading(150)).is_err());
        assert!(validate_index_reading(reading(100), reading(90)).is_err());
        assert!(validate_index_reading(reading(-1), reading(150)).is_err());
    }
}
