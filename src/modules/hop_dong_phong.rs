//! Module Quản lý hợp đồng phòng (`/api/hop-dong-phong`).
//!
//! Chuyển từ `HopDongPhongController`, `HopDongPhongService`, `ContractScheduler`,
//! `EmailRentRoomService` và `NotificationService` (Kafka được thay bằng tác vụ nền `tokio::spawn`).

use std::collections::BTreeSet;

use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
    Json, Router,
};
use chrono::{Local, NaiveDate};
use rust_decimal::{prelude::ToPrimitive, Decimal};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{FromRow, MySqlPool};

use crate::{
    auth::current_user,
    error::{AppError, AppResult},
    extract::{opt_bool, opt_date, opt_decimal, opt_i32, opt_i32_vec, JsonBody},
    modules::{
        dich_vu::get_dich_vu,
        hop_dong_khach_thue::{self as hdkt, ContractTenant},
        khach_thue::{find_khach_thue, is_active_tenant, KhachThue},
        phong::{find_phong, Phong},
        tai_khoan::{find_active_by_id, find_by_id, TaiKhoan},
    },
    services::{
        docx::{self, ContractDocData, PersonInfo},
        email::{render_raw, render_template, escape_html},
    },
    state::AppState,
    utils::{contract_active_in_month, decimal_to_i64, fmt_date_vn, fmt_money},
};

const CONFIRM_TEMPLATE: &str = include_str!("../../templates/confirm-hdphong.html");

// ============================================================================
// Model
// ============================================================================

/// Bản ghi hợp đồng; serialize đúng cấu trúc `HopDongPhongResponse` của Java.
#[derive(Debug, Clone, FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HopDongPhong {
    pub ma_hop_dong_phong: i32,
    pub ma_tai_khoan: Option<i32>,
    pub ten_tai_khoan: Option<String>,
    pub ma_khach_thue: Option<i32>,
    pub ten_khach_thue: Option<String>,
    pub ma_phong: Option<i32>,
    pub ten_phong: Option<String>,
    pub tien_phong: Option<Decimal>,
    pub tien_coc: Option<Decimal>,
    pub dv_rac: Option<bool>,
    pub dv_wifi: Option<bool>,
    pub dv_cap: Option<bool>,
    pub dv_khac: Option<bool>,
    pub ngay_bat_dau: Option<NaiveDate>,
    pub ngay_ket_thuc: Option<NaiveDate>,
    pub ngay_tao: Option<NaiveDate>,
    pub trang_thai: Option<String>,
}

/// Khách đại diện = khách có `la_khach_dai_dien`, nếu không có thì khách đầu tiên theo tên.
const MAIN_TENANT_SUBQUERY: &str = "FROM hop_dong_khach_thue x JOIN khach_thue xk ON xk.ma_khach = x.ma_khach \
     WHERE x.ma_hop_dong_phong = hdp.ma_hop_dong_phong AND x.trang_thai = 'hoatDong' \
     ORDER BY x.la_khach_dai_dien DESC, xk.ho_ten ASC LIMIT 1";

fn contract_select() -> String {
    format!(
        "SELECT hdp.ma_hop_dong_phong, hdp.ma_quan_ly AS ma_tai_khoan, tk.ho_ten AS ten_tai_khoan, \
         (SELECT xk.ma_khach {MAIN_TENANT_SUBQUERY}) AS ma_khach_thue, \
         (SELECT xk.ho_ten {MAIN_TENANT_SUBQUERY}) AS ten_khach_thue, \
         hdp.ma_phong, p.ten_phong, hdp.tien_phong, hdp.tien_coc, hdp.dv_rac, hdp.dv_wifi, \
         hdp.dv_cap, hdp.dv_khac, hdp.ngay_bat_dau, hdp.ngay_ket_thuc, hdp.ngay_tao, hdp.trang_thai \
         FROM hop_dong_phong hdp \
         LEFT JOIN tai_khoan tk ON tk.ma_tai_khoan = hdp.ma_quan_ly \
         LEFT JOIN phong p ON p.ma_phong = hdp.ma_phong"
    )
}

pub async fn find_contract(db: &MySqlPool, id: i32) -> AppResult<Option<HopDongPhong>> {
    let sql = format!("{} WHERE hdp.ma_hop_dong_phong = ?", contract_select());
    Ok(sqlx::query_as::<_, HopDongPhong>(&sql).bind(id).fetch_optional(db).await?)
}

async fn find_active_contract(db: &MySqlPool, id: i32) -> AppResult<HopDongPhong> {
    find_contract(db, id)
        .await?
        .filter(|c| c.trang_thai.as_deref() == Some("hoatDong"))
        .ok_or_else(|| AppError::internal(format!("không tìm thấy hợp đồng phòng với id: {id}")))
}

async fn active_contracts_by_user(db: &MySqlPool, user_id: i32) -> AppResult<Vec<HopDongPhong>> {
    let sql = format!(
        "{} WHERE hdp.ma_quan_ly = ? AND hdp.trang_thai = 'hoatDong' ORDER BY hdp.ma_hop_dong_phong",
        contract_select()
    );
    Ok(sqlx::query_as::<_, HopDongPhong>(&sql).bind(user_id).fetch_all(db).await?)
}

/// Hợp đồng đang hoạt động chưa có hóa đơn trong tháng và có hiệu lực trong tháng đó.
pub async fn contracts_without_invoice(db: &MySqlPool, thang: i32, nam: i32) -> AppResult<Vec<HopDongPhong>> {
    let sql = format!(
        "{} WHERE hdp.trang_thai = 'hoatDong' AND NOT EXISTS ( \
             SELECT 1 FROM hoa_don hd WHERE hd.ma_hop_dong_phong = hdp.ma_hop_dong_phong \
             AND hd.thang = ? AND hd.nam = ?) ORDER BY hdp.ma_hop_dong_phong",
        contract_select()
    );
    let rows = sqlx::query_as::<_, HopDongPhong>(&sql)
        .bind(thang)
        .bind(nam)
        .fetch_all(db)
        .await?;
    Ok(rows
        .into_iter()
        .filter(|hd| contract_active_in_month(hd.ngay_bat_dau, hd.ngay_ket_thuc, thang as u32, nam))
        .collect())
}

// ============================================================================
// Nghiệp vụ dùng chung (scheduler, các module khác)
// ============================================================================

/// Chuyển hợp đồng hết hạn sang `daXoa` và trả phòng (chạy hằng ngày lúc 00:30).
pub async fn update_expired_contracts(db: &MySqlPool) -> AppResult<u64> {
    let today = Local::now().date_naive();
    let mut tx = db.begin().await?;
    sqlx::query(
        "UPDATE phong p JOIN hop_dong_phong hdp ON hdp.ma_phong = p.ma_phong \
         SET p.trang_thai = 'phongTrong' \
         WHERE hdp.trang_thai = 'hoatDong' AND hdp.ngay_ket_thuc < ?",
    )
    .bind(today)
    .execute(&mut *tx)
    .await?;
    let updated = sqlx::query(
        "UPDATE hop_dong_phong SET trang_thai = 'daXoa' WHERE trang_thai = 'hoatDong' AND ngay_ket_thuc < ?",
    )
    .bind(today)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    if updated > 0 {
        tracing::info!("Đã cập nhật {updated} hợp đồng hết hạn");
    }
    Ok(updated)
}

/// Đồng bộ trạng thái phòng với hợp đồng (chạy hằng ngày lúc 01:00).
///
/// Khác bản Java: không đụng tới phòng `baoTri` / `daXoa` (bản Java ghi đè mọi phòng).
pub async fn sync_room_status_with_contracts(db: &MySqlPool) -> AppResult<()> {
    sqlx::query(
        "UPDATE phong p SET p.trang_thai = 'hoatDong' \
         WHERE p.trang_thai <> 'daXoa' AND p.trang_thai <> 'hoatDong' AND EXISTS ( \
             SELECT 1 FROM hop_dong_phong hdp WHERE hdp.ma_phong = p.ma_phong AND hdp.trang_thai = 'hoatDong')",
    )
    .execute(db)
    .await?;
    sqlx::query(
        "UPDATE phong p SET p.trang_thai = 'phongTrong' \
         WHERE p.trang_thai = 'hoatDong' AND NOT EXISTS ( \
             SELECT 1 FROM hop_dong_phong hdp WHERE hdp.ma_phong = p.ma_phong AND hdp.trang_thai = 'hoatDong')",
    )
    .execute(db)
    .await?;
    tracing::info!("Đồng bộ trạng thái phòng hoàn tất");
    Ok(())
}

/// Gọi khi khách cuối cùng rời hợp đồng: chấm dứt hợp đồng và trả phòng.
pub async fn terminate_contract_when_empty(db: &MySqlPool, contract_id: i32) -> AppResult<()> {
    let Some(contract) = find_contract(db, contract_id).await? else {
        return Err(AppError::internal(format!("Contract not found with id: {contract_id}")));
    };
    if contract.trang_thai.as_deref() != Some("hoatDong") {
        return Ok(());
    }
    sqlx::query("UPDATE hop_dong_phong SET trang_thai = 'daXoa' WHERE ma_hop_dong_phong = ?")
        .bind(contract_id)
        .execute(db)
        .await?;
    if let Some(room_id) = contract.ma_phong {
        sqlx::query("UPDATE phong SET trang_thai = 'phongTrong' WHERE ma_phong = ?")
            .bind(room_id)
            .execute(db)
            .await?;
    }
    Ok(())
}

/// Khách thuê của các hợp đồng đang hoạt động trong phòng.
pub async fn room_tenants(db: &MySqlPool, room_id: i32) -> AppResult<Vec<Value>> {
    let sql = format!(
        "{} WHERE hdp.ma_phong = ? AND hdp.trang_thai = 'hoatDong'",
        contract_select()
    );
    let contracts = sqlx::query_as::<_, HopDongPhong>(&sql)
        .bind(room_id)
        .fetch_all(db)
        .await?;

    let mut all = Vec::new();
    for c in contracts {
        for t in hdkt::contract_tenants(db, c.ma_hop_dong_phong).await? {
            let mut v = t.to_json();
            v["ma_hop_dong_phong"] = json!(c.ma_hop_dong_phong);
            v["ten_phong"] = json!(c.ten_phong);
            v["ngay_bat_dau_hop_dong"] = json!(c.ngay_bat_dau);
            v["ngay_ket_thuc_hop_dong"] = json!(c.ngay_ket_thuc);
            all.push(v);
        }
    }
    Ok(all)
}

#[derive(FromRow)]
struct DebtRow {
    ma_hoa_don: i32,
    thang: Option<i32>,
    nam: Option<i32>,
    tien_con_no: Option<Decimal>,
}

/// Công nợ của hợp đồng (tổng `tien_con_no` các hóa đơn còn nợ).
///
/// Bản Java trả dữ liệu giả (luôn 0); bản Rust tính từ bảng `hoa_don`.
pub async fn check_contract_debts(db: &MySqlPool, contract_id: i32) -> AppResult<Value> {
    let rows = sqlx::query_as::<_, DebtRow>(
        "SELECT ma_hoa_don, thang, nam, tien_con_no FROM hoa_don \
         WHERE ma_hop_dong_phong = ? AND trang_thai = 'CON_NO' AND tien_con_no > 0 \
         ORDER BY nam, thang",
    )
    .bind(contract_id)
    .fetch_all(db)
    .await?;

    let total: Decimal = rows.iter().filter_map(|r| r.tien_con_no).sum();
    let details: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "maHoaDon": r.ma_hoa_don,
                "thang": r.thang,
                "nam": r.nam,
                "tienConNo": r.tien_con_no,
            })
        })
        .collect();
    Ok(json!({
        "totalDebt": total.to_f64().unwrap_or(0.0),
        "hasDebt": total > Decimal::ZERO,
        "debtDetails": details,
        "canLiquidate": true,
    }))
}

pub async fn calculate_deposit_refund(db: &MySqlPool, contract_id: i32) -> AppResult<Value> {
    let contract = find_contract(db, contract_id)
        .await?
        .ok_or_else(|| AppError::internal(format!("Contract not found: {contract_id}")))?;
    let debts = check_contract_debts(db, contract_id).await?;
    let total_debt = debts["totalDebt"].as_f64().unwrap_or(0.0);
    let deposit = contract.tien_coc.and_then(|d| d.to_f64()).unwrap_or(0.0);
    let refund = (deposit - total_debt).max(0.0);
    Ok(json!({
        "originalDeposit": deposit,
        "totalDebt": total_debt,
        "refundAmount": refund,
        "hasRefund": refund > 0.0,
    }))
}

/// Thanh lý hợp đồng: phiếu thu của hợp đồng -> `daXoa`, hợp đồng -> `daXoa`,
/// phòng -> `phongTrong`, khách -> `daRa`.
pub async fn delete_contract(db: &MySqlPool, id: i32) -> AppResult<()> {
    let contract = find_active_contract(db, id).await?;
    let today = Local::now().date_naive();

    let mut tx = db.begin().await?;
    // Tương đương PhieuThuEventListener xử lý HopDongPhongDeletedEvent
    let receipts = sqlx::query(
        "UPDATE phieu_thu pt JOIN hoa_don hd ON hd.ma_hoa_don = pt.ma_hoa_don \
         SET pt.trang_thai = 'daXoa' \
         WHERE hd.ma_hop_dong_phong = ? AND pt.trang_thai <> 'daXoa'",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();

    sqlx::query("UPDATE hop_dong_phong SET trang_thai = 'daXoa' WHERE ma_hop_dong_phong = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if let Some(room_id) = contract.ma_phong {
        sqlx::query("UPDATE phong SET trang_thai = 'phongTrong' WHERE ma_phong = ?")
            .bind(room_id)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query(
        "UPDATE hop_dong_khach_thue SET trang_thai = 'daRa', ngay_ra_o = ? \
         WHERE ma_hop_dong_phong = ? AND trang_thai = 'hoatDong'",
    )
    .bind(today)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    tracing::info!("Đã thanh lý hợp đồng {id} ({receipts} phiếu thu được đánh dấu daXoa)");
    Ok(())
}

// ============================================================================
// Tạo / cập nhật
// ============================================================================

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HopDongPhongRequest {
    #[serde(default, deserialize_with = "opt_i32")]
    ma_tai_khoan: Option<i32>,
    #[serde(default, deserialize_with = "opt_i32")]
    ma_quan_ly: Option<i32>,
    #[serde(default, deserialize_with = "opt_i32")]
    ma_khach_thue: Option<i32>,
    #[serde(default, deserialize_with = "opt_i32_vec")]
    additional_tenant_ids: Option<Vec<i32>>,
    #[serde(default, deserialize_with = "opt_i32")]
    #[allow(dead_code)]
    maximum_tenants: Option<i32>,
    #[serde(default, deserialize_with = "opt_i32")]
    ma_phong: Option<i32>,
    #[serde(default, deserialize_with = "opt_decimal")]
    tien_phong: Option<Decimal>,
    #[serde(default, deserialize_with = "opt_decimal")]
    tien_coc: Option<Decimal>,
    #[serde(default, deserialize_with = "opt_bool")]
    dv_rac: Option<bool>,
    #[serde(default, deserialize_with = "opt_bool")]
    dv_wifi: Option<bool>,
    #[serde(default, deserialize_with = "opt_bool")]
    dv_cap: Option<bool>,
    #[serde(default, deserialize_with = "opt_bool")]
    dv_khac: Option<bool>,
    #[serde(default, deserialize_with = "opt_date")]
    ngay_bat_dau: Option<NaiveDate>,
    #[serde(default, deserialize_with = "opt_date")]
    ngay_ket_thuc: Option<NaiveDate>,
    #[serde(default)]
    trang_thai: Option<String>,
}

fn parse_contract_status(s: Option<&str>) -> AppResult<Option<&'static str>> {
    match s.map(str::trim).filter(|v| !v.is_empty()) {
        None => Ok(None),
        Some("hoatDong") => Ok(Some("hoatDong")),
        Some("daXoa") => Ok(Some("daXoa")),
        Some(other) => Err(AppError::bad_request(format!(
            "No enum constant com.so_tro_online.quan_ly_hop_dong_phong.entity.TrangThai.{other}"
        ))),
    }
}

pub async fn create_contract(state: &AppState, req: HopDongPhongRequest) -> AppResult<HopDongPhong> {
    let db = &state.db;
    let user_id = req.ma_tai_khoan.or(req.ma_quan_ly).unwrap_or(0);
    let tai_khoan = find_active_by_id(db, user_id)
        .await?
        .ok_or_else(|| AppError::bad_request(format!("không tìm thấy người dùng với id: {user_id}")))?;

    let room_id = req.ma_phong.unwrap_or(0);
    let room = find_phong(db, room_id)
        .await?
        .filter(|p| p.trang_thai.as_deref() == Some("phongTrong"))
        .ok_or_else(|| AppError::bad_request(format!("không tìm thấy phòng trống với id: {room_id}")))?;

    let existing: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM hop_dong_phong WHERE ma_phong = ? AND trang_thai = 'hoatDong'",
    )
    .bind(room_id)
    .fetch_one(db)
    .await?;
    if existing > 0 {
        return Err(AppError::bad_request("phòng này đã được thuê"));
    }

    // Khách đại diện + khách đi kèm (không trùng lặp, giữ thứ tự)
    let mut tenant_ids: Vec<i32> = Vec::new();
    let mut seen = BTreeSet::new();
    for id in req
        .ma_khach_thue
        .into_iter()
        .chain(req.additional_tenant_ids.clone().unwrap_or_default())
    {
        if seen.insert(id) {
            tenant_ids.push(id);
        }
    }

    let max_tenants = room.so_luong_khach_toi_da.unwrap_or(4);
    if tenant_ids.len() as i32 > max_tenants {
        return Err(AppError::bad_request(format!(
            "Số lượng khách thuê ({}) vượt quá giới hạn tối đa của phòng ({max_tenants})",
            tenant_ids.len()
        )));
    }
    for id in &tenant_ids {
        if !is_active_tenant(db, *id).await? {
            return Err(AppError::bad_request(format!(
                "Khách thuê với ID {id} không tồn tại hoặc không hoạt động"
            )));
        }
    }

    let status = parse_contract_status(req.trang_thai.as_deref())?.unwrap_or("hoatDong");
    let tien_phong = req.tien_phong.or(room.gia_thue_co_ban);
    let today = Local::now().date_naive();

    let mut tx = db.begin().await?;
    let result = sqlx::query(
        "INSERT INTO hop_dong_phong (ma_phong, ma_quan_ly, tien_phong, tien_coc, dv_rac, dv_wifi, \
         dv_cap, dv_khac, ngay_bat_dau, ngay_ket_thuc, trang_thai, ngay_tao) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(room_id)
    .bind(tai_khoan.ma_tai_khoan)
    .bind(tien_phong)
    .bind(req.tien_coc)
    .bind(req.dv_rac)
    .bind(req.dv_wifi)
    .bind(req.dv_cap)
    .bind(req.dv_khac)
    .bind(req.ngay_bat_dau)
    .bind(req.ngay_ket_thuc)
    .bind(status)
    .bind(today)
    .execute(&mut *tx)
    .await?;
    let contract_id = result.last_insert_id() as i32;

    sqlx::query("UPDATE phong SET trang_thai = 'hoatDong' WHERE ma_phong = ?")
        .bind(room_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    tracing::info!("Đã tạo hợp đồng {contract_id} cho phòng {room_id}");

    // Thêm khách (khách đầu tiên thành đại diện); lỗi từng khách chỉ ghi log như bản Java
    for id in &tenant_ids {
        if let Err(e) = hdkt::add_tenant_to_contract(db, contract_id, *id, max_tenants).await {
            tracing::warn!("Không thêm được khách {id} vào hợp đồng {contract_id}: {e}");
        }
    }

    // Gửi email xác nhận ở nền (bản Java gửi qua Kafka)
    let mut tenants = Vec::new();
    for id in &tenant_ids {
        if let Some(k) = find_khach_thue(db, *id).await? {
            if k.trang_thai.as_deref() == Some("hoatDong") {
                tenants.push(k);
            }
        }
    }
    let contract = find_contract(db, contract_id)
        .await?
        .ok_or_else(|| AppError::internal("Không đọc lại được hợp đồng vừa tạo"))?;
    if !tenants.is_empty() {
        let state = state.clone();
        let (c, r, t) = (contract.clone(), room.clone(), tai_khoan.clone());
        tokio::spawn(async move {
            send_rent_confirmation(&state, &c, &r, &t, &tenants).await;
        });
    }
    Ok(contract)
}

async fn send_rent_confirmation(state: &AppState, c: &HopDongPhong, room: &Phong, tk: &TaiKhoan, tenants: &[KhachThue]) {
    if !state.mailer.is_enabled() {
        return;
    }
    let names: Vec<String> = tenants
        .iter()
        .map(|t| t.ho_ten.clone().unwrap_or_default())
        .collect();
    let list_html = if names.is_empty() {
        "<p><em>Chưa có thông tin khách thuê</em></p>".to_string()
    } else {
        names
            .iter()
            .enumerate()
            .map(|(i, n)| format!("<div class=\"tenant-item\"><strong>{}. {}</strong></div>", i + 1, escape_html(n)))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let vat_dung = room.vat_dung.clone().unwrap_or_default();
    let vat_dung_html = if vat_dung.trim().is_empty() {
        String::new()
    } else {
        format!(
            "<div class=\"highlight\"><h4 style=\"margin-top: 0;\">🛏️ Vật dụng trong phòng:</h4><p>{}</p></div>",
            escape_html(&vat_dung)
        )
    };

    let html = render_template(
        CONFIRM_TEMPLATE,
        &[
            ("maHopDongPhong", c.ma_hop_dong_phong.to_string()),
            ("taiKhoan", tk.ho_ten.clone().unwrap_or_default()),
            ("phong", room.ten_phong.clone().unwrap_or_default()),
            ("loaiPhong", room.loai_phong.clone().unwrap_or_default()),
            ("diaChi", room.dia_chi.clone().unwrap_or_default()),
            ("chieuDai", room.chieu_dai.map(|d| d.normalize().to_string()).unwrap_or_default()),
            ("chieuRong", room.chieu_rong.map(|d| d.normalize().to_string()).unwrap_or_default()),
            ("tienPhong", fmt_money(decimal_to_i64(c.tien_phong))),
            ("tienCoc", fmt_money(decimal_to_i64(c.tien_coc))),
            ("ngayBatDau", c.ngay_bat_dau.as_ref().map(fmt_date_vn).unwrap_or_default()),
            ("ngayKetThuc", c.ngay_ket_thuc.as_ref().map(fmt_date_vn).unwrap_or_default()),
        ],
    );
    let html = render_raw(&html, "khachThueList", &list_html);
    let html = render_raw(&html, "vatDungBlock", &vat_dung_html);
    let subject = format!("Xác nhận hợp đồng thuê phòng #{}", c.ma_hop_dong_phong);

    let mut emails: Vec<String> = tenants
        .iter()
        .filter_map(|t| t.email.as_ref())
        .map(|e| e.trim().to_string())
        .filter(|e| !e.is_empty())
        .collect();
    emails.sort();
    emails.dedup();

    for email in emails {
        match state.mailer.send_html(&email, &subject, html.clone()).await {
            Ok(()) => tracing::info!("Đã gửi email xác nhận hợp đồng {} tới {email}", c.ma_hop_dong_phong),
            Err(e) => tracing::error!("Gửi email tới {email} thất bại: {e}"),
        }
    }
}

async fn update_contract(db: &MySqlPool, id: i32, req: HopDongPhongRequest) -> AppResult<HopDongPhong> {
    let current = find_active_contract(db, id).await?;
    let status = parse_contract_status(req.trang_thai.as_deref())?
        .map(str::to_string)
        .or(current.trang_thai.clone());

    sqlx::query(
        "UPDATE hop_dong_phong SET tien_phong = ?, tien_coc = ?, ngay_ket_thuc = ?, trang_thai = ? \
         WHERE ma_hop_dong_phong = ?",
    )
    .bind(req.tien_phong.or(current.tien_phong))
    .bind(req.tien_coc.or(current.tien_coc))
    .bind(req.ngay_ket_thuc.or(current.ngay_ket_thuc))
    .bind(status)
    .bind(id)
    .execute(db)
    .await?;

    find_contract(db, id)
        .await?
        .ok_or_else(|| AppError::internal(format!("không tìm thấy hợp đồng phòng với id: {id}")))
}

// ============================================================================
// Router
// ============================================================================

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", post(create))
        .route("/active/paged", get(active_paged))
        .route("/all-active", get(all_active))
        .route("/no-invoice", get(no_invoice))
        .route("/update-expired", post(update_expired))
        .route("/room-status-summary", get(room_status_summary))
        .route("/sync-room-status", post(sync_room_status))
        .route("/available-tenants", get(available_tenants))
        .route("/room/:room_id/tenants", get(get_room_tenants))
        .route("/tenants/:tenant_id/active-contracts", get(tenant_active_contracts))
        .route("/:id", get(get_by_id).put(update).delete(remove))
        .route("/:id/print", get(print_contract))
        .route("/:id/professional-docx", get(print_contract))
        .route("/:id/debts", get(debts))
        .route("/:id/deposit-refund", get(deposit_refund))
        .route("/:id/tenants", get(contract_tenants))
        .route("/:id/tenants/:tenant_id", post(add_tenant).delete(remove_tenant))
        .route("/:id/liquidate", delete(liquidate))
}

/// `{"message": "success", "data": ...}`
fn ok_data<T: Serialize>(data: T) -> Response {
    Json(json!({ "message": "success", "data": data })).into_response()
}

/// `{"message": "error", "data": "<lỗi>"}` với HTTP 400.
fn err_data(msg: String) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "message": "error", "data": msg }))).into_response()
}

fn status_ok<T: Serialize>(message: &str, data: T) -> Response {
    Json(json!({ "status": "success", "message": message, "data": data })).into_response()
}

fn status_err(message: String) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "status": "error", "message": message })),
    )
        .into_response()
}

#[derive(Deserialize)]
pub struct PageQuery {
    #[serde(default, deserialize_with = "opt_i32")]
    page: Option<i32>,
    #[serde(default, deserialize_with = "opt_i32")]
    size: Option<i32>,
}

async fn active_paged(State(s): State<AppState>, headers: HeaderMap, Query(q): Query<PageQuery>) -> Response {
    let page = i64::from(q.page.unwrap_or(0).max(0));
    let size = i64::from(q.size.unwrap_or(6)).max(1);
    match user_contracts(&s, &headers).await {
        Ok(contracts) => {
            let total = contracts.len() as i64;
            let start = (page * size).min(total) as usize;
            let end = ((page * size) + size).min(total) as usize;
            let content = &contracts[start..end];
            let total_pages = (total + size - 1) / size;
            ok_data(json!({
                "content": content,
                "page": page,
                "size": size,
                "totalElements": total,
                "totalPages": total_pages,
                "first": page == 0,
                "last": end as i64 >= total,
            }))
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "error", "error": e.message() })),
        )
            .into_response(),
    }
}

async fn user_contracts(s: &AppState, headers: &HeaderMap) -> AppResult<Vec<HopDongPhong>> {
    let user = current_user(s, headers).await?;
    active_contracts_by_user(&s.db, user.ma_tai_khoan).await
}

async fn all_active(State(s): State<AppState>, headers: HeaderMap) -> Response {
    match user_contracts(&s, &headers).await {
        Ok(list) => ok_data(list),
        Err(e) => err_data(e.message()),
    }
}

async fn get_by_id(State(s): State<AppState>, Path(id): Path<i32>) -> Response {
    match find_contract(&s.db, id).await {
        Ok(Some(c)) => ok_data(c),
        Ok(None) => err_data(format!("không tìm thấy hợp đồng phòng với id: {id}")),
        Err(e) => err_data(e.message()),
    }
}

async fn create(State(s): State<AppState>, JsonBody(req): JsonBody<HopDongPhongRequest>) -> Response {
    match create_contract(&s, req).await {
        Ok(c) => ok_data(c),
        Err(e) => err_data(e.message()),
    }
}

async fn update(
    State(s): State<AppState>,
    Path(id): Path<i32>,
    JsonBody(req): JsonBody<HopDongPhongRequest>,
) -> Response {
    match update_contract(&s.db, id, req).await {
        Ok(c) => ok_data(c),
        Err(e) => err_data(e.message()),
    }
}

async fn remove(State(s): State<AppState>, Path(id): Path<i32>) -> Response {
    match delete_contract(&s.db, id).await {
        Ok(()) => ok_data("Contract deleted successfully"),
        Err(e) => err_data(e.message()),
    }
}

#[derive(Deserialize)]
pub struct MonthQuery {
    #[serde(default, deserialize_with = "opt_i32")]
    thang: Option<i32>,
    #[serde(default, deserialize_with = "opt_i32")]
    nam: Option<i32>,
}

async fn no_invoice(State(s): State<AppState>, Query(q): Query<MonthQuery>) -> Response {
    let (Some(thang), Some(nam)) = (q.thang, q.nam) else {
        return err_data("Thiếu tham số thang / nam".into());
    };
    match contracts_without_invoice(&s.db, thang, nam).await {
        Ok(list) => ok_data(list),
        Err(e) => err_data(e.message()),
    }
}

async fn get_room_tenants(State(s): State<AppState>, Path(room_id): Path<i32>) -> Response {
    match room_tenants(&s.db, room_id).await {
        Ok(list) => ok_data(list),
        Err(e) => err_data(format!("Error fetching room tenants: {}", e.message())),
    }
}

async fn update_expired(State(s): State<AppState>) -> Response {
    match update_expired_contracts(&s.db).await {
        Ok(_) => ok_data("Expired contracts updated successfully"),
        Err(e) => err_data(format!("Error updating expired contracts: {}", e.message())),
    }
}

async fn debts(State(s): State<AppState>, Path(id): Path<i32>) -> Response {
    match check_contract_debts(&s.db, id).await {
        Ok(v) => ok_data(v),
        Err(e) => err_data(format!("Error checking contract debts: {}", e.message())),
    }
}

async fn deposit_refund(State(s): State<AppState>, Path(id): Path<i32>) -> Response {
    match calculate_deposit_refund(&s.db, id).await {
        Ok(v) => ok_data(v),
        Err(e) => err_data(format!("Error calculating deposit refund: {}", e.message())),
    }
}

async fn room_status_summary_data(db: &MySqlPool) -> AppResult<Value> {
    let (total, available, occupied): (i64, Option<Decimal>, Option<Decimal>) = sqlx::query_as(
        "SELECT COUNT(*), SUM(trang_thai = 'phongTrong'), SUM(trang_thai = 'hoatDong') FROM phong",
    )
    .fetch_one(db)
    .await?;
    let available = available.and_then(|v| v.to_i64()).unwrap_or(0);
    let occupied = occupied.and_then(|v| v.to_i64()).unwrap_or(0);
    let rate = if total > 0 { occupied as f64 / total as f64 * 100.0 } else { 0.0 };
    Ok(json!({
        "totalRooms": total,
        "availableRooms": available,
        "occupiedRooms": occupied,
        "occupancyRate": rate,
    }))
}

async fn room_status_summary(State(s): State<AppState>) -> Response {
    match room_status_summary_data(&s.db).await {
        Ok(v) => ok_data(v),
        Err(e) => err_data(format!("Error getting room status summary: {}", e.message())),
    }
}

async fn sync_room_status(State(s): State<AppState>) -> Response {
    match sync_room_status_with_contracts(&s.db).await {
        Ok(()) => ok_data("Room statuses synced successfully"),
        Err(e) => err_data(format!("Error syncing room statuses: {}", e.message())),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaxTenantsQuery {
    #[serde(default, deserialize_with = "opt_i32")]
    max_tenants: Option<i32>,
}

async fn add_tenant(
    State(s): State<AppState>,
    Path((contract_id, tenant_id)): Path<(i32, i32)>,
    Query(q): Query<MaxTenantsQuery>,
) -> Response {
    let max = q.max_tenants.unwrap_or(5);
    match hdkt::add_tenant_to_contract(&s.db, contract_id, tenant_id, max).await {
        Ok(()) => status_ok(
            "Tenant added to contract successfully",
            json!({ "contractId": contract_id, "tenantId": tenant_id, "maxTenants": max }),
        ),
        Err(e) => status_err(format!("Error adding tenant to contract: {}", e.message())),
    }
}

async fn remove_tenant(State(s): State<AppState>, Path((contract_id, tenant_id)): Path<(i32, i32)>) -> Response {
    match hdkt::remove_tenant_from_contract(&s.db, contract_id, tenant_id).await {
        Ok(()) => status_ok(
            "Tenant removed from contract successfully",
            json!({ "contractId": contract_id, "tenantId": tenant_id }),
        ),
        Err(e) => status_err(format!("Error removing tenant from contract: {}", e.message())),
    }
}

async fn contract_tenants(State(s): State<AppState>, Path(contract_id): Path<i32>) -> Response {
    match hdkt::contract_tenants(&s.db, contract_id).await {
        Ok(list) => status_ok(
            "Contract tenants retrieved successfully",
            list.iter().map(ContractTenant::to_json).collect::<Vec<_>>(),
        ),
        Err(e) => status_err(format!("Error getting contract tenants: {}", e.message())),
    }
}

async fn available_tenants(State(s): State<AppState>) -> Response {
    match hdkt::available_tenants(&s.db).await {
        Ok(list) => status_ok("Available tenants retrieved successfully", list),
        Err(e) => status_err(format!("Error getting available tenants: {}", e.message())),
    }
}

async fn tenant_active_contracts(State(s): State<AppState>, Path(tenant_id): Path<i32>) -> Response {
    match hdkt::tenant_active_contracts(&s.db, tenant_id).await {
        Ok(list) => {
            let items: Vec<Value> = list.iter().map(ContractTenant::to_json).collect();
            Json(json!({
                "status": "success",
                "data": {
                    "tenantId": tenant_id,
                    "hasActiveContract": !items.is_empty(),
                    "activeContractCount": items.len(),
                    "activeContracts": items,
                }
            }))
            .into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "status": "error", "data": format!("Error checking tenant contracts: {}", e.message()) })),
        )
            .into_response(),
    }
}

async fn liquidate_data(db: &MySqlPool, id: i32) -> AppResult<Value> {
    let debt_info = check_contract_debts(db, id).await?;
    let refund_info = calculate_deposit_refund(db, id).await?;
    delete_contract(db, id).await?;
    Ok(json!({
        "debtInfo": debt_info,
        "refundInfo": refund_info,
        "message": "Contract liquidated successfully",
    }))
}

async fn liquidate(State(s): State<AppState>, Path(id): Path<i32>) -> Response {
    match liquidate_data(&s.db, id).await {
        Ok(v) => ok_data(v),
        Err(e) => err_data(format!("Error liquidating contract: {}", e.message())),
    }
}

// ---------------------------------------------------------------------------
// In hợp đồng (DOCX)
// ---------------------------------------------------------------------------

async fn build_contract_doc(s: &AppState, id: i32) -> AppResult<Vec<u8>> {
    let contract = find_contract(&s.db, id)
        .await?
        .ok_or_else(|| AppError::internal("Không tìm thấy hợp đồng"))?;
    let owner = match contract.ma_tai_khoan {
        Some(uid) => find_by_id(&s.db, uid).await?,
        None => None,
    };
    let room = match contract.ma_phong {
        Some(rid) => find_phong(&s.db, rid).await?,
        None => None,
    };
    let tenant = hdkt::main_tenant(&s.db, id).await?;
    let dich_vu = get_dich_vu(&s.db).await.ok();

    let fee = |v: Option<Decimal>, default: i64| v.map(|d| decimal_to_i64(Some(d))).unwrap_or(default);

    let ben_a = PersonInfo {
        ho_ten: owner.as_ref().and_then(|o| o.ho_ten.clone()).unwrap_or_default(),
        cccd: owner.as_ref().and_then(|o| o.ma_can_cuoc.clone()).unwrap_or_default(),
        thuong_tru: owner.as_ref().and_then(|o| o.thuong_tru.clone()).unwrap_or_default(),
        dien_thoai: owner.as_ref().and_then(|o| o.dien_thoai.clone()).unwrap_or_default(),
        ngay_sinh: owner.as_ref().and_then(|o| o.ngay_sinh).map(|d| d.date()),
    };
    let ben_b = match &tenant {
        Some(t) => PersonInfo {
            ho_ten: t.ho_ten.clone().unwrap_or_else(|| "Chưa có tên".into()),
            cccd: t.ma_can_cuoc.clone().unwrap_or_default(),
            thuong_tru: t.thuong_tru.clone().unwrap_or_default(),
            dien_thoai: t.dien_thoai.clone().unwrap_or_default(),
            ngay_sinh: t.ngay_sinh.map(|d| d.date()),
        },
        None => PersonInfo {
            ho_ten: "Chưa có khách thuê".into(),
            ..Default::default()
        },
    };

    let data = ContractDocData {
        ben_a,
        ben_b,
        dia_chi_phong: room.and_then(|r| r.dia_chi).unwrap_or_default(),
        gia_thue: decimal_to_i64(contract.tien_phong),
        dv_rac: contract.dv_rac.unwrap_or(false),
        dv_wifi: contract.dv_wifi.unwrap_or(false),
        dv_cap: contract.dv_cap.unwrap_or(false),
        dv_khac: contract.dv_khac.unwrap_or(false),
        tien_rac: fee(dich_vu.as_ref().and_then(|d| d.don_gia_rac), 50_000),
        tien_wifi: fee(dich_vu.as_ref().and_then(|d| d.don_gia_wifi), 100_000),
        tien_cap: fee(dich_vu.as_ref().and_then(|d| d.don_gia_cap), 150_000),
        tien_khac: fee(dich_vu.as_ref().and_then(|d| d.don_gia_khac), 0),
        tien_coc: decimal_to_i64(contract.tien_coc),
        ngay_bat_dau: contract.ngay_bat_dau,
        ngay_ket_thuc: contract.ngay_ket_thuc,
        ngay_ky: contract.ngay_tao,
    };
    docx::contract_docx(&data).map_err(|e| AppError::internal(format!("Error generating professional contract: {e}")))
}

async fn print_contract(State(s): State<AppState>, Path(id): Path<i32>) -> AppResult<Response> {
    let bytes = build_contract_doc(&s, id).await?;
    let disposition = format!("attachment; filename=\"hop-dong-{id}.docx\"");
    Ok((
        [
            (
                header::CONTENT_TYPE,
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document".to_string(),
            ),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        bytes,
    )
        .into_response())
}
