//! Module Quản lý hợp đồng phòng (`/api/hop-dong-phong`).
//!
//! Chuyển từ `HopDongPhongController`, `HopDongPhongService`, `ContractScheduler`,
//! `EmailRentRoomService` và `NotificationService` (Kafka được thay bằng tác vụ nền `tokio::spawn`).

use std::collections::BTreeSet;

use axum::{
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
    Json, Router,
};
use chrono::{Local, NaiveDate};
use rust_decimal::{prelude::ToPrimitive, Decimal};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{FromRow, MySql, MySqlPool, Transaction};

use crate::{
    access::{own_contract, own_room, own_tenant},
    auth::AuthUser,
    error::{AppError, AppResult},
    extract::{opt_bool, opt_date, opt_decimal, opt_i32, opt_i32_vec, JsonBody},
    modules::{
        dich_vu::{self, HopDongDichVuRequest},
        hop_dong_khach_thue::{self as hdkt, ContractTenant},
        khach_thue::{find_khach_thue, KhachThue},
        phieu_thu::{apply_allocation, lock_open_invoices},
        phong::{find_phong, Phong},
        tai_khoan::{find_active_by_id, find_by_id, TaiKhoan},
    },
    rbac::audit,
    services::{
        docx::{self, ContractDocData, ContractServiceDoc, PersonInfo},
        email::{escape_html, render_raw, render_template},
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
    pub ngay_bat_dau: Option<NaiveDate>,
    pub ngay_ket_thuc: Option<NaiveDate>,
    pub ngay_tao: Option<NaiveDate>,
    pub trang_thai: Option<String>,
    /// Ngày thanh lý (đã quyết toán tiền cọc); `None` = chưa thanh lý.
    pub ngay_thanh_ly: Option<NaiveDate>,
}

async fn default_contract_services(
    db: &MySqlPool,
    manager_id: i32,
) -> AppResult<Vec<HopDongDichVuRequest>> {
    let services: Vec<i32> = sqlx::query_scalar(
        "SELECT ma_dich_vu FROM dich_vu \
         WHERE ma_quan_ly = ? AND trang_thai = 'hoatDong' AND ten_dich_vu IN ('Điện', 'Nước') \
         ORDER BY ma_dich_vu",
    )
    .bind(manager_id)
    .fetch_all(db)
    .await?;
    Ok(services
        .into_iter()
        .map(|ma_dich_vu| HopDongDichVuRequest {
            ma_dich_vu,
            don_gia_thoa_thuan: None,
            so_luong_mac_dinh: None,
        })
        .collect())
}

impl HopDongPhong {
    /// Ngày cuối cùng được tính tiền: ngày kết thúc, hoặc ngày thanh lý nếu sớm hơn.
    pub fn billing_end(&self) -> Option<NaiveDate> {
        match (self.ngay_ket_thuc, self.ngay_thanh_ly) {
            (Some(kt), Some(tl)) => Some(kt.min(tl)),
            (kt, tl) => kt.or(tl),
        }
    }
}

/// Khách đại diện = khách có `la_khach_dai_dien`, nếu không có thì khách đầu tiên theo tên.
const MAIN_TENANT_SUBQUERY: &str =
    "FROM hop_dong_khach_thue x JOIN khach_thue xk ON xk.ma_khach = x.ma_khach \
     WHERE x.ma_hop_dong_phong = hdp.ma_hop_dong_phong AND x.trang_thai = 'hoatDong' \
     ORDER BY x.la_khach_dai_dien DESC, xk.ho_ten ASC LIMIT 1";

fn contract_select() -> String {
    format!(
        "SELECT hdp.ma_hop_dong_phong, hdp.ma_quan_ly AS ma_tai_khoan, tk.ho_ten AS ten_tai_khoan, \
         (SELECT xk.ma_khach {MAIN_TENANT_SUBQUERY}) AS ma_khach_thue, \
         (SELECT xk.ho_ten {MAIN_TENANT_SUBQUERY}) AS ten_khach_thue, \
         hdp.ma_phong, p.ten_phong, hdp.tien_phong, hdp.tien_coc, \
         hdp.ngay_bat_dau, hdp.ngay_ket_thuc, hdp.ngay_tao, hdp.trang_thai, hdp.ngay_thanh_ly \
         FROM hop_dong_phong hdp \
         LEFT JOIN tai_khoan tk ON tk.ma_tai_khoan = hdp.ma_quan_ly \
         LEFT JOIN phong p ON p.ma_phong = hdp.ma_phong"
    )
}

pub async fn find_contract(db: &MySqlPool, id: i32) -> AppResult<Option<HopDongPhong>> {
    let sql = format!("{} WHERE hdp.ma_hop_dong_phong = ?", contract_select());
    Ok(sqlx::query_as::<_, HopDongPhong>(&sql)
        .bind(id)
        .fetch_optional(db)
        .await?)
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
    Ok(sqlx::query_as::<_, HopDongPhong>(&sql)
        .bind(user_id)
        .fetch_all(db)
        .await?)
}

/// Hợp đồng cần lập hóa đơn cho tháng `(thang, nam)`: chưa thanh lý, có hiệu lực trong tháng
/// và chưa có hóa đơn (không tính hóa đơn đã hủy).
///
/// Gồm cả hợp đồng đã hết hạn / chấm dứt sớm (`daXoa`) nhưng chưa thanh lý, để tháng cuối
/// vẫn được lập hóa đơn. `manager_id = None` dùng cho job tự động (mọi chủ trọ).
pub async fn contracts_without_invoice(
    db: &MySqlPool,
    thang: i32,
    nam: i32,
    manager_id: Option<i32>,
) -> AppResult<Vec<HopDongPhong>> {
    let sql = format!(
        "{} WHERE hdp.ngay_thanh_ly IS NULL AND (? IS NULL OR hdp.ma_quan_ly = ?) AND NOT EXISTS ( \
             SELECT 1 FROM hoa_don hd WHERE hd.ma_hop_dong_phong = hdp.ma_hop_dong_phong \
             AND hd.thang = ? AND hd.nam = ? AND hd.trang_thai <> 'DA_XOA') \
         ORDER BY hdp.ma_hop_dong_phong",
        contract_select()
    );
    let rows = sqlx::query_as::<_, HopDongPhong>(&sql)
        .bind(manager_id)
        .bind(manager_id)
        .bind(thang)
        .bind(nam)
        .fetch_all(db)
        .await?;
    Ok(rows
        .into_iter()
        .filter(|hd| contract_active_in_month(hd.ngay_bat_dau, hd.billing_end(), thang as u32, nam))
        .collect())
}

// ============================================================================
// Nghiệp vụ dùng chung (scheduler, các module khác)
// ============================================================================

/// Chuyển hợp đồng hết hạn sang `daXoa`, cho khách rời phòng và trả phòng (chạy hằng ngày lúc 00:30).
/// Không đặt `ngay_thanh_ly`: tháng cuối vẫn được lập hóa đơn và tiền cọc được quyết toán khi thanh lý.
///
/// `manager_id = None`: mọi chủ trọ (chỉ dành cho bộ lập lịch của hệ thống). Từ API luôn truyền
/// `Some(legacy_owner_id)` để một workspace không thể tác động tới workspace khác.
pub async fn update_expired_contracts(db: &MySqlPool, manager_id: Option<i32>) -> AppResult<u64> {
    let today = Local::now().date_naive();
    let mut tx = db.begin().await?;
    sqlx::query(
        "UPDATE hop_dong_khach_thue hdkt \
         JOIN hop_dong_phong hdp ON hdp.ma_hop_dong_phong = hdkt.ma_hop_dong_phong \
         SET hdkt.trang_thai = 'daRa', hdkt.ngay_ra_o = hdp.ngay_ket_thuc \
         WHERE hdp.trang_thai = 'hoatDong' AND hdp.ngay_ket_thuc < ? AND hdkt.trang_thai = 'hoatDong' \
           AND (? IS NULL OR hdp.ma_quan_ly = ?)",
    )
    .bind(today)
    .bind(manager_id)
    .bind(manager_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE phong p JOIN hop_dong_phong hdp ON hdp.ma_phong = p.ma_phong \
         SET p.trang_thai = 'phongTrong' \
         WHERE hdp.trang_thai = 'hoatDong' AND hdp.ngay_ket_thuc < ? AND p.trang_thai = 'hoatDong' \
           AND (? IS NULL OR hdp.ma_quan_ly = ?)",
    )
    .bind(today)
    .bind(manager_id)
    .bind(manager_id)
    .execute(&mut *tx)
    .await?;
    let updated = sqlx::query(
        "UPDATE hop_dong_phong SET trang_thai = 'daXoa' \
         WHERE trang_thai = 'hoatDong' AND ngay_ket_thuc < ? AND (? IS NULL OR ma_quan_ly = ?)",
    )
    .bind(today)
    .bind(manager_id)
    .bind(manager_id)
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
///
/// `manager_id = None`: mọi chủ trọ (chỉ bộ lập lịch); từ API luôn giới hạn theo workspace người gọi.
pub async fn sync_room_status_with_contracts(
    db: &MySqlPool,
    manager_id: Option<i32>,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE phong p SET p.trang_thai = 'hoatDong' \
         WHERE p.trang_thai <> 'daXoa' AND p.trang_thai <> 'hoatDong' AND EXISTS ( \
             SELECT 1 FROM hop_dong_phong hdp WHERE hdp.ma_phong = p.ma_phong AND hdp.trang_thai = 'hoatDong') \
           AND (? IS NULL OR p.ma_quan_ly = ?)",
    )
    .bind(manager_id)
    .bind(manager_id)
    .execute(db)
    .await?;
    sqlx::query(
        "UPDATE phong p SET p.trang_thai = 'phongTrong' \
         WHERE p.trang_thai = 'hoatDong' AND NOT EXISTS ( \
             SELECT 1 FROM hop_dong_phong hdp WHERE hdp.ma_phong = p.ma_phong AND hdp.trang_thai = 'hoatDong') \
           AND (? IS NULL OR p.ma_quan_ly = ?)",
    )
    .bind(manager_id)
    .bind(manager_id)
    .execute(db)
    .await?;
    tracing::info!("Đồng bộ trạng thái phòng hoàn tất");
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

/// Kết quả quyết toán tiền cọc với công nợ.
#[derive(Debug, PartialEq)]
pub struct Settlement {
    /// Phần cọc dùng để trừ nợ.
    pub offset: Decimal,
    /// Phần cọc trả lại khách.
    pub refund: Decimal,
    /// Nợ còn lại sau khi đã trừ hết cọc.
    pub remaining_debt: Decimal,
}

pub fn settle_deposit(deposit: Decimal, debt: Decimal) -> Settlement {
    let deposit = deposit.max(Decimal::ZERO);
    let debt = debt.max(Decimal::ZERO);
    let offset = deposit.min(debt);
    Settlement {
        offset,
        refund: deposit - offset,
        remaining_debt: debt - offset,
    }
}

fn dec_f64(d: Decimal) -> f64 {
    d.to_f64().unwrap_or(0.0)
}

/// Công nợ của hợp đồng (tổng `tien_con_no` các hóa đơn còn nợ) và khả năng thanh lý.
///
/// `canLiquidate = false` khi nợ lớn hơn tiền cọc: phải thu thêm, hoặc thanh lý với `?force=true`
/// (phần nợ vượt cọc vẫn giữ trên hóa đơn để thu sau).
pub async fn check_contract_debts(db: &MySqlPool, contract_id: i32) -> AppResult<Value> {
    let contract = find_contract(db, contract_id)
        .await?
        .ok_or_else(|| AppError::not_found(format!("Contract not found: {contract_id}")))?;
    let rows = sqlx::query_as::<_, DebtRow>(
        "SELECT ma_hoa_don, thang, nam, tien_con_no FROM hoa_don \
         WHERE ma_hop_dong_phong = ? AND trang_thai = 'CON_NO' AND tien_con_no > 0 \
         ORDER BY nam, thang",
    )
    .bind(contract_id)
    .fetch_all(db)
    .await?;

    let total: Decimal = rows.iter().filter_map(|r| r.tien_con_no).sum();
    let deposit = contract.tien_coc.unwrap_or_default();
    let st = settle_deposit(deposit, total);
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
        "totalDebt": dec_f64(total),
        "hasDebt": total > Decimal::ZERO,
        "debtDetails": details,
        "deposit": dec_f64(deposit),
        "remainingDebtAfterDeposit": dec_f64(st.remaining_debt),
        "canLiquidate": contract.ngay_thanh_ly.is_none() && st.remaining_debt == Decimal::ZERO,
        "alreadyLiquidated": contract.ngay_thanh_ly.is_some(),
    }))
}

pub async fn calculate_deposit_refund(db: &MySqlPool, contract_id: i32) -> AppResult<Value> {
    let contract = find_contract(db, contract_id)
        .await?
        .ok_or_else(|| AppError::not_found(format!("Contract not found: {contract_id}")))?;
    let total_debt: Decimal = sqlx::query_scalar::<_, Option<Decimal>>(
        "SELECT SUM(tien_con_no) FROM hoa_don \
         WHERE ma_hop_dong_phong = ? AND trang_thai = 'CON_NO' AND tien_con_no > 0",
    )
    .bind(contract_id)
    .fetch_one(db)
    .await?
    .unwrap_or_default();
    let deposit = contract.tien_coc.unwrap_or_default();
    let st = settle_deposit(deposit, total_debt);
    Ok(json!({
        "originalDeposit": dec_f64(deposit),
        "totalDebt": dec_f64(total_debt),
        "depositOffset": dec_f64(st.offset),
        "refundAmount": dec_f64(st.refund),
        "remainingDebtAfterDeposit": dec_f64(st.remaining_debt),
        "hasRefund": st.refund > Decimal::ZERO,
    }))
}

/// Kết thúc hợp đồng trong transaction đang mở: hợp đồng -> `daXoa`, ngày kết thúc
/// cắt về hôm nay nếu còn dài hơn, khách -> `daRa`, phòng -> `phongTrong`.
/// Không đụng tới hóa đơn / phiếu thu.
async fn end_contract_tx(
    tx: &mut Transaction<'_, MySql>,
    contract_id: i32,
    room_id: Option<i32>,
) -> AppResult<()> {
    let today = Local::now().date_naive();
    sqlx::query(
        "UPDATE hop_dong_phong SET trang_thai = 'daXoa', \
         ngay_ket_thuc = IF(ngay_ket_thuc IS NULL OR ngay_ket_thuc > ?, ?, ngay_ket_thuc) \
         WHERE ma_hop_dong_phong = ? AND trang_thai = 'hoatDong'",
    )
    .bind(today)
    .bind(today)
    .bind(contract_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "UPDATE hop_dong_khach_thue SET trang_thai = 'daRa', ngay_ra_o = ? \
         WHERE ma_hop_dong_phong = ? AND trang_thai = 'hoatDong'",
    )
    .bind(today)
    .bind(contract_id)
    .execute(&mut **tx)
    .await?;
    if let Some(room_id) = room_id {
        let others: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM hop_dong_phong WHERE ma_phong = ? AND trang_thai = 'hoatDong'",
        )
        .bind(room_id)
        .fetch_one(&mut **tx)
        .await?;
        if others == 0 {
            sqlx::query("UPDATE phong SET trang_thai = 'phongTrong' WHERE ma_phong = ? AND trang_thai = 'hoatDong'")
                .bind(room_id)
                .execute(&mut **tx)
                .await?;
        }
    }
    Ok(())
}

/// Khóa dòng hợp đồng, trả về `(trang_thai, ma_phong, tien_coc, ngay_thanh_ly)`.
async fn lock_contract_row(
    tx: &mut Transaction<'_, MySql>,
    id: i32,
) -> AppResult<(
    Option<String>,
    Option<i32>,
    Option<Decimal>,
    Option<NaiveDate>,
)> {
    sqlx::query_as(
        "SELECT trang_thai, ma_phong, tien_coc, ngay_thanh_ly FROM hop_dong_phong \
         WHERE ma_hop_dong_phong = ? FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::not_found(format!("không tìm thấy hợp đồng phòng với id: {id}")))
}

/// Chấm dứt hợp đồng đang hoạt động (`DELETE /:id`). Không xóa phiếu thu, không đổi công nợ;
/// tiền cọc được quyết toán sau bằng thanh lý.
pub async fn delete_contract(db: &MySqlPool, id: i32) -> AppResult<()> {
    let mut tx = db.begin().await?;
    let (status, room_id, _, _) = lock_contract_row(&mut tx, id).await?;
    if status.as_deref() != Some("hoatDong") {
        return Err(AppError::bad_request(format!(
            "Hợp đồng {id} không còn hoạt động"
        )));
    }
    end_contract_tx(&mut tx, id, room_id).await?;
    tx.commit().await?;
    tracing::info!("Đã chấm dứt hợp đồng {id}");
    Ok(())
}

/// Thanh lý hợp đồng: dùng tiền cọc trừ nợ (tạo phiếu thu "Cấn trừ tiền cọc"),
/// chấm dứt hợp đồng nếu còn hoạt động và đánh dấu `ngay_thanh_ly`. Tất cả trong một transaction.
///
/// Nếu nợ vượt tiền cọc thì từ chối, trừ khi `force = true` (phần nợ vượt cọc giữ lại trên hóa đơn).
pub async fn liquidate_contract(db: &MySqlPool, id: i32, force: bool) -> AppResult<Value> {
    let tenant_id = hdkt::main_tenant(db, id).await?.map(|t| t.ma_khach);
    let mut tx = db.begin().await?;
    let (status, room_id, deposit, liquidated) = lock_contract_row(&mut tx, id).await?;
    if liquidated.is_some() {
        return Err(AppError::conflict(format!(
            "Hợp đồng {id} đã được thanh lý"
        )));
    }

    let invoices = lock_open_invoices(&mut tx, id).await?;
    let total_debt: Decimal = invoices.iter().filter_map(|h| h.tien_con_no).sum();
    let deposit = deposit.unwrap_or_default();
    let st = settle_deposit(deposit, total_debt);
    if st.remaining_debt > Decimal::ZERO && !force {
        return Err(AppError::conflict(format!(
            "Công nợ ({}) lớn hơn tiền cọc ({}). Hãy thu thêm {} trước khi thanh lý, \
             hoặc thanh lý với force=true để giữ lại phần nợ",
            fmt_money(decimal_to_i64(Some(total_debt))),
            fmt_money(decimal_to_i64(Some(deposit))),
            fmt_money(decimal_to_i64(Some(st.remaining_debt))),
        )));
    }

    let receipts = apply_allocation(
        &mut tx,
        &invoices,
        st.offset,
        tenant_id,
        Some("Cấn trừ tiền cọc khi thanh lý hợp đồng"),
    )
    .await?;
    if status.as_deref() == Some("hoatDong") {
        end_contract_tx(&mut tx, id, room_id).await?;
    }
    sqlx::query("UPDATE hop_dong_phong SET ngay_thanh_ly = ? WHERE ma_hop_dong_phong = ?")
        .bind(Local::now().date_naive())
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    tracing::info!(
        "Đã thanh lý hợp đồng {id}: cấn trừ {} từ tiền cọc",
        st.offset
    );

    Ok(json!({
        "debtInfo": {
            "totalDebt": dec_f64(total_debt),
            "hasDebt": total_debt > Decimal::ZERO,
            "remainingDebtAfterDeposit": dec_f64(st.remaining_debt),
        },
        "refundInfo": {
            "originalDeposit": dec_f64(deposit),
            "depositOffset": dec_f64(st.offset),
            "refundAmount": dec_f64(st.refund),
            "hasRefund": st.refund > Decimal::ZERO,
        },
        "offsetReceiptIds": receipts,
        "message": "Contract liquidated successfully",
    }))
}

// ============================================================================
// Tạo / cập nhật
// ============================================================================

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HopDongPhongRequest {
    /// Bỏ qua: người quản lý luôn lấy từ token (frontend cũ gửi cứng `maTaiKhoan: 1`).
    #[serde(default, deserialize_with = "opt_i32")]
    #[allow(dead_code)]
    ma_tai_khoan: Option<i32>,
    #[serde(default, deserialize_with = "opt_i32")]
    #[allow(dead_code)]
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
    #[serde(default)]
    dich_vus: Option<Vec<HopDongDichVuRequest>>,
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

/// Kiểm tra điều khoản hợp đồng: ngày hợp lệ, tiền không âm.
pub fn validate_contract_terms(
    ngay_bat_dau: Option<NaiveDate>,
    ngay_ket_thuc: Option<NaiveDate>,
    tien_phong: Option<Decimal>,
    tien_coc: Option<Decimal>,
) -> AppResult<()> {
    let (Some(bd), Some(kt)) = (ngay_bat_dau, ngay_ket_thuc) else {
        return Err(AppError::bad_request(
            "Ngày bắt đầu và ngày kết thúc là bắt buộc",
        ));
    };
    if kt < bd {
        return Err(AppError::bad_request(format!(
            "Ngày kết thúc ({kt}) phải sau hoặc bằng ngày bắt đầu ({bd})"
        )));
    }
    match tien_phong {
        None => return Err(AppError::bad_request("Tiền phòng là bắt buộc")),
        Some(v) if v < Decimal::ZERO => {
            return Err(AppError::bad_request("Tiền phòng không được âm"))
        }
        _ => {}
    }
    if tien_coc.is_some_and(|v| v < Decimal::ZERO) {
        return Err(AppError::bad_request("Tiền cọc không được âm"));
    }
    Ok(())
}

/// Tạo hợp đồng. Toàn bộ (khóa phòng, kiểm tra, ghi hợp đồng, ghi khách, cập nhật phòng)
/// chạy trong một transaction; lỗi ở bất kỳ bước nào đều hoàn tác.
pub async fn create_contract(
    state: &AppState,
    manager_id: i32,
    req: HopDongPhongRequest,
) -> AppResult<HopDongPhong> {
    let db = &state.db;
    let tai_khoan = find_active_by_id(db, manager_id).await?.ok_or_else(|| {
        AppError::bad_request(format!("không tìm thấy người dùng với id: {manager_id}"))
    })?;

    let room_id = req.ma_phong.unwrap_or(0);
    own_room(db, manager_id, room_id).await?;
    let room = find_phong(db, room_id)
        .await?
        .ok_or_else(|| AppError::not_found(format!("không tìm thấy phòng với id: {room_id}")))?;

    if parse_contract_status(req.trang_thai.as_deref())? == Some("daXoa") {
        return Err(AppError::bad_request(
            "Không thể tạo hợp đồng ở trạng thái đã xóa",
        ));
    }
    let tien_phong = req.tien_phong.or(room.gia_thue_co_ban);
    validate_contract_terms(
        req.ngay_bat_dau,
        req.ngay_ket_thuc,
        tien_phong,
        req.tien_coc,
    )?;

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
    if tenant_ids.is_empty() {
        return Err(AppError::bad_request(
            "Hợp đồng phải có ít nhất một khách thuê",
        ));
    }
    let services_to_save = match req.dich_vus.clone() {
        Some(services) => services,
        None => default_contract_services(db, manager_id).await?,
    };
    for id in &tenant_ids {
        own_tenant(db, manager_id, *id).await?;
    }

    let today = Local::now().date_naive();
    let mut tx = db.begin().await?;

    // Khóa dòng phòng: hai request đồng thời không thể cùng thuê một phòng
    let locked: (Option<String>, Option<i32>) = sqlx::query_as(
        "SELECT trang_thai, so_luong_khach_toi_da FROM phong WHERE ma_phong = ? FOR UPDATE",
    )
    .bind(room_id)
    .fetch_one(&mut *tx)
    .await?;
    if locked.0.as_deref() != Some("phongTrong") {
        return Err(AppError::bad_request(format!(
            "không tìm thấy phòng trống với id: {room_id}"
        )));
    }
    let existing: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM hop_dong_phong WHERE ma_phong = ? AND trang_thai = 'hoatDong'",
    )
    .bind(room_id)
    .fetch_one(&mut *tx)
    .await?;
    if existing > 0 {
        return Err(AppError::bad_request("phòng này đã được thuê"));
    }

    let max_tenants = locked
        .1
        .filter(|m| *m > 0)
        .unwrap_or(hdkt::DEFAULT_MAX_TENANTS);
    if tenant_ids.len() as i32 > max_tenants {
        return Err(AppError::bad_request(format!(
            "Số lượng khách thuê ({}) vượt quá giới hạn tối đa của phòng ({max_tenants})",
            tenant_ids.len()
        )));
    }
    for id in &tenant_ids {
        let status: Option<(Option<String>,)> =
            sqlx::query_as("SELECT trang_thai FROM khach_thue WHERE ma_khach = ? FOR UPDATE")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        if !status.is_some_and(|(st,)| st.as_deref() == Some("hoatDong")) {
            return Err(AppError::bad_request(format!(
                "Khách thuê với ID {id} không tồn tại hoặc không hoạt động"
            )));
        }
        if hdkt::tenant_in_other_contract(&mut *tx, *id, 0).await? {
            return Err(AppError::bad_request(format!(
                "Khách thuê với ID {id} đang ở trong một hợp đồng khác"
            )));
        }
    }

    let result = sqlx::query(
        "INSERT INTO hop_dong_phong (ma_phong, ma_quan_ly, tien_phong, tien_coc, \
         ngay_bat_dau, ngay_ket_thuc, trang_thai, ngay_tao) \
         VALUES (?, ?, ?, ?, ?, ?, 'hoatDong', ?)",
    )
    .bind(room_id)
    .bind(tai_khoan.ma_tai_khoan)
    .bind(tien_phong)
    .bind(req.tien_coc.unwrap_or_default())
    .bind(req.ngay_bat_dau)
    .bind(req.ngay_ket_thuc)
    .bind(today)
    .execute(&mut *tx)
    .await?;
    let contract_id = result.last_insert_id() as i32;

    dich_vu::save_contract_services(&mut tx, manager_id, contract_id, &services_to_save).await?;

    // Khách đầu tiên là khách đại diện
    for (i, id) in tenant_ids.iter().enumerate() {
        hdkt::insert_contract_tenant(&mut tx, contract_id, *id, i == 0).await?;
    }
    sqlx::query("UPDATE phong SET trang_thai = 'hoatDong' WHERE ma_phong = ?")
        .bind(room_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    tracing::info!("Đã tạo hợp đồng {contract_id} cho phòng {room_id}");

    // Gửi email xác nhận ở nền (bản Java gửi qua Kafka)
    let mut tenants = Vec::new();
    for id in &tenant_ids {
        if let Some(k) = find_khach_thue(db, *id).await? {
            tenants.push(k);
        }
    }
    let contract = find_contract(db, contract_id)
        .await?
        .ok_or_else(|| AppError::internal("Không đọc lại được hợp đồng vừa tạo"))?;
    let state = state.clone();
    let (c, r, t) = (contract.clone(), room.clone(), tai_khoan.clone());
    tokio::spawn(async move {
        send_rent_confirmation(&state, &c, &r, &t, &tenants).await;
    });
    Ok(contract)
}

async fn send_rent_confirmation(
    state: &AppState,
    c: &HopDongPhong,
    room: &Phong,
    tk: &TaiKhoan,
    tenants: &[KhachThue],
) {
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
            .map(|(i, n)| {
                format!(
                    "<div class=\"tenant-item\"><strong>{}. {}</strong></div>",
                    i + 1,
                    escape_html(n)
                )
            })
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
            (
                "chieuDai",
                room.chieu_dai
                    .map(|d| d.normalize().to_string())
                    .unwrap_or_default(),
            ),
            (
                "chieuRong",
                room.chieu_rong
                    .map(|d| d.normalize().to_string())
                    .unwrap_or_default(),
            ),
            ("tienPhong", fmt_money(decimal_to_i64(c.tien_phong))),
            ("tienCoc", fmt_money(decimal_to_i64(c.tien_coc))),
            (
                "ngayBatDau",
                c.ngay_bat_dau.as_ref().map(fmt_date_vn).unwrap_or_default(),
            ),
            (
                "ngayKetThuc",
                c.ngay_ket_thuc
                    .as_ref()
                    .map(fmt_date_vn)
                    .unwrap_or_default(),
            ),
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
            Ok(()) => tracing::info!(
                "Đã gửi email xác nhận hợp đồng {} tới {email}",
                c.ma_hop_dong_phong
            ),
            Err(e) => tracing::error!("Gửi email tới {email} thất bại: {e}"),
        }
    }
}

/// Sửa điều khoản hợp đồng đang hoạt động. Không cho đổi trạng thái qua `PUT`:
/// muốn kết thúc thì dùng `DELETE /:id` hoặc `/:id/liquidate` để phòng và khách được cập nhật đúng.
async fn update_contract(
    db: &MySqlPool,
    manager_id: i32,
    id: i32,
    req: HopDongPhongRequest,
) -> AppResult<HopDongPhong> {
    let current = find_active_contract(db, id).await?;
    if let Some(st) = parse_contract_status(req.trang_thai.as_deref())? {
        if Some(st) != current.trang_thai.as_deref() {
            return Err(AppError::bad_request(
                "Không đổi trạng thái hợp đồng qua cập nhật; hãy dùng chấm dứt hoặc thanh lý hợp đồng",
            ));
        }
    }
    let tien_phong = req.tien_phong.or(current.tien_phong);
    let tien_coc = req.tien_coc.or(current.tien_coc);
    let ngay_ket_thuc = req.ngay_ket_thuc.or(current.ngay_ket_thuc);
    validate_contract_terms(current.ngay_bat_dau, ngay_ket_thuc, tien_phong, tien_coc)?;

    let mut tx = db.begin().await?;
    sqlx::query(
        "SELECT ma_hop_dong_phong FROM hop_dong_phong WHERE ma_hop_dong_phong = ? FOR UPDATE",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE hop_dong_phong SET tien_phong = ?, tien_coc = ?, ngay_ket_thuc = ? \
         WHERE ma_hop_dong_phong = ? AND trang_thai = 'hoatDong'",
    )
    .bind(tien_phong)
    .bind(tien_coc)
    .bind(ngay_ket_thuc)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    if let Some(services) = req.dich_vus {
        dich_vu::save_contract_services(&mut tx, manager_id, id, &services).await?;
    }
    tx.commit().await?;

    find_contract(db, id)
        .await?
        .ok_or_else(|| AppError::not_found(format!("không tìm thấy hợp đồng phòng với id: {id}")))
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
        .route(
            "/tenants/:tenant_id/active-contracts",
            get(tenant_active_contracts),
        )
        .route("/:id", get(get_by_id).put(update).delete(remove))
        .route("/:id/services", get(get_contract_services))
        .route("/:id/print", get(print_contract))
        .route("/:id/professional-docx", get(print_contract))
        .route("/:id/debts", get(debts))
        .route("/:id/deposit-refund", get(deposit_refund))
        .route("/:id/tenants", get(contract_tenants))
        .route(
            "/:id/tenants/:tenant_id",
            post(add_tenant).delete(remove_tenant),
        )
        .route("/:id/liquidate", delete(liquidate))
}

/// `{"message": "success", "data": ...}`
fn ok_data<T: Serialize>(data: T) -> Response {
    Json(json!({ "message": "success", "data": data })).into_response()
}

/// `{"message": "error", "data": "<lỗi>"}` với HTTP 400.
fn err_data(msg: String) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "message": "error", "data": msg })),
    )
        .into_response()
}

/// Lỗi giữ nguyên mã HTTP của `AppError` (404 khi không có quyền, 409 khi xung đột...).
fn err_status(e: AppError, prefix: &str) -> Response {
    let status = match &e {
        AppError::Message(st, _) if *st != StatusCode::INTERNAL_SERVER_ERROR => *st,
        _ => StatusCode::BAD_REQUEST,
    };
    (
        status,
        Json(json!({ "message": "error", "data": format!("{prefix}{}", e.message()) })),
    )
        .into_response()
}

fn status_ok<T: Serialize>(message: &str, data: T) -> Response {
    Json(json!({ "status": "success", "message": message, "data": data })).into_response()
}

fn status_err(e: AppError, prefix: &str) -> Response {
    let status = match &e {
        AppError::Message(st, _) if *st != StatusCode::INTERNAL_SERVER_ERROR => *st,
        _ => StatusCode::BAD_REQUEST,
    };
    (
        status,
        Json(json!({ "status": "error", "message": format!("{prefix}{}", e.message()) })),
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

async fn active_paged(
    State(s): State<AppState>,
    user: AuthUser,
    Query(q): Query<PageQuery>,
) -> Response {
    let page = i64::from(q.page.unwrap_or(0).max(0));
    let size = i64::from(q.size.unwrap_or(6)).max(1);
    match user_contracts(&s, &user).await {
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

async fn user_contracts(s: &AppState, user: &AuthUser) -> AppResult<Vec<HopDongPhong>> {
    active_contracts_by_user(&s.db, user.legacy_owner_id).await
}

async fn all_active(State(s): State<AppState>, user: AuthUser) -> Response {
    match user_contracts(&s, &user).await {
        Ok(list) => ok_data(list),
        Err(e) => err_data(e.message()),
    }
}

async fn get_by_id(State(s): State<AppState>, user: AuthUser, Path(id): Path<i32>) -> Response {
    if let Err(e) = own_contract(&s.db, user.legacy_owner_id, id).await {
        return err_status(e, "");
    }

    match find_contract(&s.db, id).await {
        Ok(Some(c)) => ok_data(c),
        Ok(None) => err_data(format!("không tìm thấy hợp đồng phòng với id: {id}")),
        Err(e) => err_data(e.message()),
    }
}

async fn get_contract_services(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> Response {
    if let Err(e) = own_contract(&s.db, user.legacy_owner_id, id).await {
        return err_status(e, "");
    }
    match dich_vu::contract_services(&s.db, id).await {
        Ok(services) => ok_data(services),
        Err(e) => err_status(e, ""),
    }
}

/// Hợp đồng luôn thuộc người đăng nhập (bỏ qua `maTaiKhoan` / `maQuanLy` trong body).
async fn create(
    State(s): State<AppState>,
    user: AuthUser,
    JsonBody(req): JsonBody<HopDongPhongRequest>,
) -> Response {
    match create_contract(&s, user.legacy_owner_id, req).await {
        Ok(c) => ok_data(c),
        Err(e) => err_status(e, ""),
    }
}

async fn update(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
    JsonBody(req): JsonBody<HopDongPhongRequest>,
) -> Response {
    if let Err(e) = own_contract(&s.db, user.legacy_owner_id, id).await {
        return err_status(e, "");
    }
    match update_contract(&s.db, user.legacy_owner_id, id, req).await {
        Ok(c) => ok_data(c),
        Err(e) => err_status(e, ""),
    }
}

async fn remove(State(s): State<AppState>, user: AuthUser, Path(id): Path<i32>) -> Response {
    if let Err(e) = own_contract(&s.db, user.legacy_owner_id, id).await {
        return err_status(e, "");
    }
    match delete_contract(&s.db, id).await {
        Ok(()) => {
            audit::record_business(
                &s.db,
                &user,
                "contract.terminate",
                "contract",
                id,
                json!({}),
            )
            .await;
            ok_data("Contract deleted successfully")
        }
        Err(e) => err_status(e, ""),
    }
}

#[derive(Deserialize)]
pub struct MonthQuery {
    #[serde(default, deserialize_with = "opt_i32")]
    thang: Option<i32>,
    #[serde(default, deserialize_with = "opt_i32")]
    nam: Option<i32>,
}

async fn no_invoice(
    State(s): State<AppState>,
    user: AuthUser,
    Query(q): Query<MonthQuery>,
) -> Response {
    let (Some(thang), Some(nam)) = (q.thang, q.nam) else {
        return err_data("Thiếu tham số thang / nam".into());
    };
    match contracts_without_invoice(&s.db, thang, nam, Some(user.legacy_owner_id)).await {
        Ok(list) => ok_data(list),
        Err(e) => err_data(e.message()),
    }
}

async fn get_room_tenants(
    State(s): State<AppState>,
    user: AuthUser,
    Path(room_id): Path<i32>,
) -> Response {
    if let Err(e) = own_room(&s.db, user.legacy_owner_id, room_id).await {
        return err_status(e, "Error fetching room tenants: ");
    }
    match room_tenants(&s.db, room_id).await {
        Ok(list) => ok_data(list),
        Err(e) => err_data(format!("Error fetching room tenants: {}", e.message())),
    }
}

/// Tác vụ bảo trì (idempotent) giới hạn trong workspace của người gọi; bộ lập lịch chạy cho mọi workspace.
async fn update_expired(State(s): State<AppState>, user: AuthUser) -> Response {
    match update_expired_contracts(&s.db, Some(user.legacy_owner_id)).await {
        Ok(_) => ok_data("Expired contracts updated successfully"),
        Err(e) => err_data(format!("Error updating expired contracts: {}", e.message())),
    }
}

async fn debts(State(s): State<AppState>, user: AuthUser, Path(id): Path<i32>) -> Response {
    if let Err(e) = own_contract(&s.db, user.legacy_owner_id, id).await {
        return err_status(e, "Error checking contract debts: ");
    }
    match check_contract_debts(&s.db, id).await {
        Ok(v) => ok_data(v),
        Err(e) => err_data(format!("Error checking contract debts: {}", e.message())),
    }
}

async fn deposit_refund(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> Response {
    if let Err(e) = own_contract(&s.db, user.legacy_owner_id, id).await {
        return err_status(e, "Error calculating deposit refund: ");
    }
    match calculate_deposit_refund(&s.db, id).await {
        Ok(v) => ok_data(v),
        Err(e) => err_data(format!("Error calculating deposit refund: {}", e.message())),
    }
}

async fn room_status_summary_data(db: &MySqlPool, manager_id: i32) -> AppResult<Value> {
    let (total, available, occupied): (i64, Option<Decimal>, Option<Decimal>) = sqlx::query_as(
        "SELECT COUNT(*), SUM(trang_thai = 'phongTrong'), SUM(trang_thai = 'hoatDong') FROM phong \
         WHERE ma_quan_ly = ? AND trang_thai <> 'daXoa'",
    )
    .bind(manager_id)
    .fetch_one(db)
    .await?;
    let available = available.and_then(|v| v.to_i64()).unwrap_or(0);
    let occupied = occupied.and_then(|v| v.to_i64()).unwrap_or(0);
    let rate = if total > 0 {
        occupied as f64 / total as f64 * 100.0
    } else {
        0.0
    };
    Ok(json!({
        "totalRooms": total,
        "availableRooms": available,
        "occupiedRooms": occupied,
        "occupancyRate": rate,
    }))
}

async fn room_status_summary(State(s): State<AppState>, user: AuthUser) -> Response {
    match room_status_summary_data(&s.db, user.legacy_owner_id).await {
        Ok(v) => ok_data(v),
        Err(e) => err_data(format!(
            "Error getting room status summary: {}",
            e.message()
        )),
    }
}

async fn sync_room_status(State(s): State<AppState>, user: AuthUser) -> Response {
    match sync_room_status_with_contracts(&s.db, Some(user.legacy_owner_id)).await {
        Ok(()) => ok_data("Room statuses synced successfully"),
        Err(e) => err_data(format!("Error syncing room statuses: {}", e.message())),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaxTenantsQuery {
    /// Bỏ qua: giới hạn luôn lấy từ sức chứa của phòng.
    #[serde(default, deserialize_with = "opt_i32")]
    #[allow(dead_code)]
    max_tenants: Option<i32>,
}

async fn add_tenant(
    State(s): State<AppState>,
    user: AuthUser,
    Path((contract_id, tenant_id)): Path<(i32, i32)>,
    Query(_q): Query<MaxTenantsQuery>,
) -> Response {
    let check = async {
        own_contract(&s.db, user.legacy_owner_id, contract_id).await?;
        own_tenant(&s.db, user.legacy_owner_id, tenant_id).await
    };
    if let Err(e) = check.await {
        return status_err(e, "Error adding tenant to contract: ");
    }
    match hdkt::add_tenant_to_contract(&s.db, contract_id, tenant_id).await {
        Ok(max) => status_ok(
            "Tenant added to contract successfully",
            json!({ "contractId": contract_id, "tenantId": tenant_id, "maxTenants": max }),
        ),
        Err(e) => status_err(e, "Error adding tenant to contract: "),
    }
}

async fn remove_tenant(
    State(s): State<AppState>,
    user: AuthUser,
    Path((contract_id, tenant_id)): Path<(i32, i32)>,
) -> Response {
    if let Err(e) = own_contract(&s.db, user.legacy_owner_id, contract_id).await {
        return status_err(e, "Error removing tenant from contract: ");
    }
    match hdkt::remove_tenant_from_contract(&s.db, contract_id, tenant_id).await {
        Ok(()) => status_ok(
            "Tenant removed from contract successfully",
            json!({ "contractId": contract_id, "tenantId": tenant_id }),
        ),
        Err(e) => status_err(e, "Error removing tenant from contract: "),
    }
}

async fn contract_tenants(
    State(s): State<AppState>,
    user: AuthUser,
    Path(contract_id): Path<i32>,
) -> Response {
    if let Err(e) = own_contract(&s.db, user.legacy_owner_id, contract_id).await {
        return status_err(e, "Error getting contract tenants: ");
    }
    match hdkt::contract_tenants(&s.db, contract_id).await {
        Ok(list) => status_ok(
            "Contract tenants retrieved successfully",
            list.iter().map(ContractTenant::to_json).collect::<Vec<_>>(),
        ),
        Err(e) => status_err(e, "Error getting contract tenants: "),
    }
}

async fn available_tenants(State(s): State<AppState>, user: AuthUser) -> Response {
    match hdkt::available_tenants(&s.db, user.legacy_owner_id).await {
        Ok(list) => status_ok("Available tenants retrieved successfully", list),
        Err(e) => status_err(e, "Error getting available tenants: "),
    }
}

async fn tenant_active_contracts(
    State(s): State<AppState>,
    user: AuthUser,
    Path(tenant_id): Path<i32>,
) -> Response {
    let result = match own_tenant(&s.db, user.legacy_owner_id, tenant_id).await {
        Ok(()) => hdkt::tenant_active_contracts(&s.db, tenant_id).await,
        Err(e) => Err(e),
    };
    match result {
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

#[derive(Deserialize)]
pub struct LiquidateQuery {
    #[serde(default, deserialize_with = "opt_bool")]
    force: Option<bool>,
}

async fn liquidate(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
    Query(q): Query<LiquidateQuery>,
) -> Response {
    if let Err(e) = own_contract(&s.db, user.legacy_owner_id, id).await {
        return err_status(e, "Error liquidating contract: ");
    }
    match liquidate_contract(&s.db, id, q.force.unwrap_or(false)).await {
        Ok(v) => {
            audit::record_business(
                &s.db,
                &user,
                "contract.liquidate",
                "contract",
                id,
                json!({ "force": q.force.unwrap_or(false), "result": v.get("refundInfo") }),
            )
            .await;
            ok_data(v)
        }
        Err(e) => err_status(e, "Error liquidating contract: "),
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
    let services = dich_vu::contract_services(&s.db, id)
        .await?
        .into_iter()
        .filter(|service| service.trang_thai == "hoatDong")
        .map(|service| ContractServiceDoc {
            ten: service.ten_dich_vu,
            don_vi_tinh: service.don_vi_tinh,
            don_gia: decimal_to_i64(Some(service.don_gia_thoa_thuan)),
        })
        .collect();

    let ben_a = PersonInfo {
        ho_ten: owner
            .as_ref()
            .and_then(|o| o.ho_ten.clone())
            .unwrap_or_default(),
        cccd: owner
            .as_ref()
            .and_then(|o| o.ma_can_cuoc.clone())
            .unwrap_or_default(),
        thuong_tru: owner
            .as_ref()
            .and_then(|o| o.thuong_tru.clone())
            .unwrap_or_default(),
        dien_thoai: owner
            .as_ref()
            .and_then(|o| o.dien_thoai.clone())
            .unwrap_or_default(),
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
        services,
        tien_coc: decimal_to_i64(contract.tien_coc),
        ngay_bat_dau: contract.ngay_bat_dau,
        ngay_ket_thuc: contract.ngay_ket_thuc,
        ngay_ky: contract.ngay_tao,
    };
    docx::contract_docx(&data)
        .map_err(|e| AppError::internal(format!("Error generating professional contract: {e}")))
}

async fn print_contract(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    own_contract(&s.db, user.legacy_owner_id, id).await?;
    let bytes = build_contract_doc(&s, id).await?;
    let disposition = format!("attachment; filename=\"hop-dong-{id}.docx\"");
    Ok((
        [
            (
                header::CONTENT_TYPE,
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
                    .to_string(),
            ),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        bytes,
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn deposit_settlement() {
        let dec = Decimal::from;
        assert_eq!(
            settle_deposit(dec(2_000_000), dec(500_000)),
            Settlement {
                offset: dec(500_000),
                refund: dec(1_500_000),
                remaining_debt: dec(0)
            }
        );
        assert_eq!(
            settle_deposit(dec(1_000_000), dec(1_800_000)),
            Settlement {
                offset: dec(1_000_000),
                refund: dec(0),
                remaining_debt: dec(800_000)
            }
        );
        assert_eq!(
            settle_deposit(dec(0), dec(0)),
            Settlement {
                offset: dec(0),
                refund: dec(0),
                remaining_debt: dec(0)
            }
        );
    }

    #[test]
    fn contract_terms_validation() {
        let p = Some(Decimal::from(1_000_000));
        assert!(validate_contract_terms(Some(d(2025, 1, 1)), Some(d(2025, 12, 31)), p, p).is_ok());
        assert!(validate_contract_terms(Some(d(2025, 1, 1)), Some(d(2025, 1, 1)), p, None).is_ok());
        assert!(validate_contract_terms(Some(d(2025, 2, 1)), Some(d(2025, 1, 31)), p, p).is_err());
        assert!(validate_contract_terms(None, Some(d(2025, 1, 31)), p, p).is_err());
        assert!(
            validate_contract_terms(Some(d(2025, 1, 1)), Some(d(2025, 2, 1)), None, p).is_err()
        );
        assert!(validate_contract_terms(
            Some(d(2025, 1, 1)),
            Some(d(2025, 2, 1)),
            p,
            Some(Decimal::from(-1))
        )
        .is_err());
    }
}
