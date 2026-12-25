//! Module Quản lý phiếu thu (`/api/receipt`).
//!
//! Chuyển từ `PhieuThuController`, `PhieuThuService`, `PhieuThuExporter`.
//!
//! Quy tắc toàn vẹn tiền:
//! - Mọi thao tác thay đổi `hoa_don.tien_con_no` đều chạy trong transaction và khóa dòng
//!   hóa đơn bằng `SELECT ... FOR UPDATE`, nên hai request đồng thời không thể thu vượt nợ.
//! - Phiếu thu không bị xóa; hủy phiếu (`DELETE /:id`) đánh dấu `daXoa` và cộng lại nợ.

use axum::{
    extract::{Path, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::{Local, NaiveDate};
use rust_decimal::{prelude::ToPrimitive, Decimal};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{FromRow, MySql, MySqlPool, Transaction};

use crate::{
    access::{own_contract, own_invoice, own_receipt, own_tenant},
    auth::AuthUser,
    error::{AppError, AppResult},
    extract::{opt_decimal, opt_i32, JsonBody},
    modules::{
        hoa_don::find_invoice, hop_dong_khach_thue::main_tenant, hop_dong_phong::find_contract,
        khach_thue::find_khach_thue, phong::find_phong, tai_khoan::find_by_id,
    },
    rbac::audit,
    response::{v2, v2_status},
    services::pdf::{receipt_pdf, ReceiptPdfData},
    state::AppState,
    utils::decimal_to_i64,
};

/// Serialize đúng cấu trúc `PhieuThuResponse` của Java.
#[derive(Debug, Clone, FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhieuThu {
    pub ma_phieu_thu: i32,
    pub ma_hoa_don: Option<i32>,
    pub ma_khach_thue: Option<i32>,
    pub so_tien_thu: Option<Decimal>,
    pub ghi_chu: Option<String>,
    pub cap_nhat_lan_cuoi: Option<NaiveDate>,
    pub trang_thai: Option<String>,
    pub ngay_thu: Option<NaiveDate>,
}

const SELECT: &str =
    "SELECT pt.ma_phieu_thu, pt.ma_hoa_don, pt.ma_khach AS ma_khach_thue, pt.so_tien_thu, \
     pt.ghi_chu, pt.cap_nhat_lan_cuoi, pt.trang_thai, pt.ngay_thu FROM phieu_thu pt";

async fn query(db: &MySqlPool, where_clause: &str, arg: Option<i32>) -> AppResult<Vec<PhieuThu>> {
    let sql = format!("{SELECT} {where_clause}");
    let q = sqlx::query_as::<_, PhieuThu>(&sql);
    let q = match arg {
        Some(a) => q.bind(a),
        None => q,
    };
    Ok(q.fetch_all(db).await?)
}

async fn find_receipt(db: &MySqlPool, id: i32) -> AppResult<PhieuThu> {
    query(db, "WHERE pt.ma_phieu_thu = ?", Some(id))
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::not_found(format!("không tìm thấy phiếu thu với id:{id}")))
}

// ============================================================================
// Nghiệp vụ dùng chung: phân bổ tiền vào các hóa đơn còn nợ
// ============================================================================

#[derive(FromRow, Clone)]
pub struct InvoiceDebt {
    pub ma_hoa_don: i32,
    pub tien_con_no: Option<Decimal>,
    pub noi_dung: Option<String>,
}

/// Khóa và trả về các hóa đơn còn nợ của hợp đồng, kỳ cũ nhất trước.
pub async fn lock_open_invoices(
    tx: &mut Transaction<'_, MySql>,
    contract_id: i32,
) -> AppResult<Vec<InvoiceDebt>> {
    Ok(sqlx::query_as::<_, InvoiceDebt>(
        "SELECT ma_hoa_don, tien_con_no, noi_dung FROM hoa_don \
         WHERE ma_hop_dong_phong = ? AND tien_con_no > 0 AND trang_thai = 'CON_NO' \
         ORDER BY nam ASC, thang ASC, ma_hoa_don ASC FOR UPDATE",
    )
    .bind(contract_id)
    .fetch_all(&mut **tx)
    .await?)
}

/// Kết quả chia một khoản tiền vào danh sách hóa đơn: `(mã hóa đơn, số tiền trừ, nợ còn lại)`.
pub fn plan_allocation(invoices: &[InvoiceDebt], amount: Decimal) -> Vec<(i32, Decimal, Decimal)> {
    let mut remaining = amount;
    let mut plan = Vec::new();
    for hd in invoices {
        if remaining <= Decimal::ZERO {
            break;
        }
        let no = hd.tien_con_no.unwrap_or_default();
        if no <= Decimal::ZERO {
            continue;
        }
        let tru = remaining.min(no);
        plan.push((hd.ma_hoa_don, tru, no - tru));
        remaining -= tru;
    }
    plan
}

/// Ghi phiếu thu và trừ nợ theo kế hoạch phân bổ (trong transaction đang mở).
/// Trả về mã các phiếu thu đã tạo.
pub async fn apply_allocation(
    tx: &mut Transaction<'_, MySql>,
    invoices: &[InvoiceDebt],
    amount: Decimal,
    tenant_id: Option<i32>,
    ghi_chu: Option<&str>,
) -> AppResult<Vec<i32>> {
    let today = Local::now().date_naive();
    let mut created = Vec::new();
    for (invoice_id, tru, con_lai) in plan_allocation(invoices, amount) {
        sqlx::query(
            "UPDATE hoa_don SET tien_con_no = ?, trang_thai = ?, cap_nhat_lan_cuoi = ? WHERE ma_hoa_don = ?",
        )
        .bind(con_lai)
        .bind(if con_lai == Decimal::ZERO { "DA_THANH_TOAN" } else { "CON_NO" })
        .bind(today)
        .bind(invoice_id)
        .execute(&mut **tx)
        .await?;

        let noi_dung = invoices
            .iter()
            .find(|h| h.ma_hoa_don == invoice_id)
            .and_then(|h| h.noi_dung.clone())
            .unwrap_or_default();
        let result = sqlx::query(
            "INSERT INTO phieu_thu (ma_hoa_don, ma_khach, so_tien_thu, con_no, noi_dung_thu, ghi_chu, ngay_thu, \
             cap_nhat_lan_cuoi, trang_thai) VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'hoatDong')",
        )
        .bind(invoice_id)
        .bind(tenant_id)
        .bind(tru)
        .bind(con_lai)
        .bind(format!("Thu tiền phòng và dịch vụ của {noi_dung}"))
        .bind(ghi_chu)
        .bind(today)
        .bind(today)
        .execute(&mut **tx)
        .await?;
        created.push(result.last_insert_id() as i32);
    }
    Ok(created)
}

// ============================================================================
// Request
// ============================================================================

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhieuThuRequest {
    #[serde(default, deserialize_with = "opt_i32")]
    ma_hoa_don: Option<i32>,
    #[serde(default, deserialize_with = "opt_i32")]
    ma_khach_hang: Option<i32>,
    #[serde(default, deserialize_with = "opt_decimal")]
    so_tien_thu: Option<Decimal>,
    #[serde(default)]
    ghi_chu: Option<String>,
    /// Bỏ qua: phiếu thu mới luôn `hoatDong` (trước đây tạo được phiếu `daXoa` mà vẫn trừ nợ).
    #[serde(default)]
    #[allow(dead_code)]
    trang_thai: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThuNoRequest {
    #[serde(default, deserialize_with = "opt_i32")]
    ma_hop_dong_phong: Option<i32>,
    #[serde(default, deserialize_with = "opt_decimal")]
    so_tien_thu: Option<Decimal>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", post(create))
        .route("/all", get(get_all))
        .route("/active", get(get_active))
        .route("/debt-collection", post(debt_collection))
        .route("/invoice/:id", get(by_invoice))
        .route("/guest/:id", get(by_tenant))
        .route("/print/:id", get(print))
        .route("/:id", get(get_by_id).put(update).delete(cancel))
}

/// Phiếu thu (mọi trạng thái) của người đăng nhập.
async fn get_all(State(s): State<AppState>, user: AuthUser) -> AppResult<Json<Value>> {
    let list = query(
        &s.db,
        "JOIN hoa_don hd ON hd.ma_hoa_don = pt.ma_hoa_don \
         JOIN hop_dong_phong hdp ON hdp.ma_hop_dong_phong = hd.ma_hop_dong_phong \
         WHERE hdp.ma_quan_ly = ? ORDER BY pt.ma_phieu_thu",
        Some(user.legacy_owner_id),
    )
    .await?;
    Ok(v2("success", list))
}

async fn user_receipts(s: &AppState, user: &AuthUser) -> AppResult<Vec<PhieuThu>> {
    query(
        &s.db,
        "JOIN hoa_don hd ON hd.ma_hoa_don = pt.ma_hoa_don \
         JOIN hop_dong_phong hdp ON hdp.ma_hop_dong_phong = hd.ma_hop_dong_phong \
         WHERE hdp.ma_quan_ly = ? AND pt.trang_thai <> 'daXoa' ORDER BY pt.ma_phieu_thu",
        Some(user.legacy_owner_id),
    )
    .await
}

async fn get_active(State(s): State<AppState>, user: AuthUser) -> Response {
    match user_receipts(&s, &user).await {
        Ok(list) => v2("success", list).into_response(),
        Err(e) => v2_status(StatusCode::BAD_REQUEST, "error", e.message()).into_response(),
    }
}

async fn get_by_id(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Json<Value>> {
    own_receipt(&s.db, user.legacy_owner_id, id).await?;
    Ok(v2("success", find_receipt(&s.db, id).await?))
}

async fn by_invoice(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Json<Value>> {
    own_invoice(&s.db, user.legacy_owner_id, id).await?;
    Ok(v2(
        "success",
        query(
            &s.db,
            "WHERE pt.ma_hoa_don = ? ORDER BY pt.ma_phieu_thu",
            Some(id),
        )
        .await?,
    ))
}

async fn by_tenant(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Json<Value>> {
    own_tenant(&s.db, user.legacy_owner_id, id).await?;
    Ok(v2(
        "success",
        query(
            &s.db,
            "WHERE pt.ma_khach = ? ORDER BY pt.ma_phieu_thu",
            Some(id),
        )
        .await?,
    ))
}

#[derive(FromRow)]
struct LockedInvoice {
    ma_hoa_don: i32,
    ma_hop_dong_phong: i32,
    tien_con_no: Option<Decimal>,
    trang_thai: Option<String>,
    noi_dung: Option<String>,
}

/// Thu tiền cho một hóa đơn.
async fn create(
    State(s): State<AppState>,
    user: AuthUser,
    JsonBody(req): JsonBody<PhieuThuRequest>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let invoice_id = req.ma_hoa_don.unwrap_or(0);
    own_invoice(&s.db, user.legacy_owner_id, invoice_id).await?;
    let tenant_id = req.ma_khach_hang.unwrap_or(0);
    let so_tien = req
        .so_tien_thu
        .filter(|v| *v > Decimal::ZERO)
        .ok_or_else(|| AppError::bad_request("Số tiền thu phải lớn hơn 0"))?;

    let mut tx = s.db.begin().await?;
    let invoice: LockedInvoice = sqlx::query_as(
        "SELECT ma_hoa_don, ma_hop_dong_phong, tien_con_no, trang_thai, noi_dung FROM hoa_don \
         WHERE ma_hoa_don = ? FOR UPDATE",
    )
    .bind(invoice_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found(format!("không tìm thấy hóa đơn với id:{invoice_id}")))?;

    match invoice.trang_thai.as_deref() {
        Some("DA_XOA") => {
            return Err(AppError::bad_request(
                "Hóa đơn đã bị hủy, không thể thu tiền",
            ))
        }
        Some("DA_THANH_TOAN") => return Err(AppError::bad_request("Hóa đơn đã thanh toán đủ")),
        _ => {}
    }
    let con_no = invoice.tien_con_no.unwrap_or_default();
    if con_no < so_tien {
        return Err(AppError::bad_request(format!(
            "Số tiền thu vượt quá số tiền còn nợ của hóa đơn ({con_no})"
        )));
    }

    // Người nộp phải là khách (đang hoặc đã từng ở) của hợp đồng có hóa đơn này
    let in_contract: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM hop_dong_khach_thue WHERE ma_hop_dong_phong = ? AND ma_khach = ?",
    )
    .bind(invoice.ma_hop_dong_phong)
    .bind(tenant_id)
    .fetch_one(&mut *tx)
    .await?;
    if in_contract == 0 {
        return Err(AppError::bad_request(format!(
            "Khách thuê {tenant_id} không thuộc hợp đồng của hóa đơn {invoice_id}"
        )));
    }

    let today = Local::now().date_naive();
    let remaining = con_no - so_tien;
    let result = sqlx::query(
        "INSERT INTO phieu_thu (ma_hoa_don, ma_khach, so_tien_thu, ngay_thu, ghi_chu, cap_nhat_lan_cuoi, \
         trang_thai, con_no, noi_dung_thu) VALUES (?, ?, ?, ?, ?, ?, 'hoatDong', ?, ?)",
    )
    .bind(invoice.ma_hoa_don)
    .bind(tenant_id)
    .bind(so_tien)
    .bind(today)
    .bind(&req.ghi_chu)
    .bind(today)
    .bind(remaining)
    .bind(format!(
        "Thu tiền phòng và dịch vụ của {}",
        invoice.noi_dung.clone().unwrap_or_default()
    ))
    .execute(&mut *tx)
    .await?;
    let receipt_id = result.last_insert_id() as i32;

    sqlx::query(
        "UPDATE hoa_don SET tien_con_no = ?, cap_nhat_lan_cuoi = ?, \
         trang_thai = IF(? = 0, 'DA_THANH_TOAN', 'CON_NO') WHERE ma_hoa_don = ?",
    )
    .bind(remaining)
    .bind(today)
    .bind(remaining)
    .bind(invoice.ma_hoa_don)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(v2_status(
        StatusCode::CREATED,
        "success",
        find_receipt(&s.db, receipt_id).await?,
    ))
}

/// Chỉ cho sửa ghi chú; số tiền muốn đổi thì hủy phiếu và tạo phiếu mới.
async fn update(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
    JsonBody(req): JsonBody<PhieuThuRequest>,
) -> AppResult<Json<Value>> {
    own_receipt(&s.db, user.legacy_owner_id, id).await?;
    sqlx::query("UPDATE phieu_thu SET ghi_chu = ?, cap_nhat_lan_cuoi = ? WHERE ma_phieu_thu = ?")
        .bind(&req.ghi_chu)
        .bind(Local::now().date_naive())
        .bind(id)
        .execute(&s.db)
        .await?;
    Ok(v2("success", find_receipt(&s.db, id).await?))
}

/// Hủy phiếu thu: đánh dấu `daXoa` và cộng lại số tiền vào nợ của hóa đơn.
async fn cancel(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Json<Value>> {
    own_receipt(&s.db, user.legacy_owner_id, id).await?;
    let mut tx = s.db.begin().await?;

    let receipt: (Option<i32>, Option<Decimal>, Option<String>) = sqlx::query_as(
        "SELECT ma_hoa_don, so_tien_thu, trang_thai FROM phieu_thu WHERE ma_phieu_thu = ? FOR UPDATE",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    let (invoice_id, so_tien, status) = receipt;
    if status.as_deref() == Some("daXoa") {
        return Err(AppError::conflict("Phiếu thu đã bị hủy trước đó"));
    }
    let so_tien = so_tien.unwrap_or_default();
    let today = Local::now().date_naive();

    if let Some(invoice_id) = invoice_id {
        // Khóa hóa đơn trước khi cộng lại nợ
        sqlx::query("SELECT ma_hoa_don FROM hoa_don WHERE ma_hoa_don = ? FOR UPDATE")
            .bind(invoice_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE hoa_don SET tien_con_no = COALESCE(tien_con_no, 0) + ?, cap_nhat_lan_cuoi = ?, \
             trang_thai = IF(trang_thai = 'DA_XOA', 'DA_XOA', 'CON_NO') WHERE ma_hoa_don = ?",
        )
        .bind(so_tien)
        .bind(today)
        .bind(invoice_id)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query(
        "UPDATE phieu_thu SET trang_thai = 'daXoa', cap_nhat_lan_cuoi = ? WHERE ma_phieu_thu = ?",
    )
    .bind(today)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    audit::record_business(
        &s.db,
        &user,
        "receipt.cancel",
        "receipt",
        id,
        serde_json::json!({ "invoiceId": invoice_id, "amount": so_tien.to_string() }),
    )
    .await;
    Ok(v2("success", find_receipt(&s.db, id).await?))
}

/// Thu nợ tự động: phân bổ số tiền vào các hóa đơn còn nợ (kỳ cũ nhất trước).
async fn debt_collection(
    State(s): State<AppState>,
    user: AuthUser,
    JsonBody(req): JsonBody<ThuNoRequest>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let contract_id = req.ma_hop_dong_phong.unwrap_or(0);
    own_contract(&s.db, user.legacy_owner_id, contract_id).await?;
    let so_tien = req
        .so_tien_thu
        .filter(|v| *v > Decimal::ZERO)
        .ok_or_else(|| AppError::bad_request("Số tiền thu phải lớn hơn 0"))?;

    // Bản Java không gán khách cho phiếu thu (gây lỗi khi trả kết quả); bản Rust gán khách đại diện.
    let tenant_id = main_tenant(&s.db, contract_id).await?.map(|t| t.ma_khach);

    let mut tx = s.db.begin().await?;
    let invoices = lock_open_invoices(&mut tx, contract_id).await?;
    let tong_no: Decimal = invoices.iter().filter_map(|h| h.tien_con_no).sum();
    if so_tien > tong_no {
        let du = (so_tien - tong_no).to_f64().unwrap_or(0.0);
        return Err(AppError::bad_request(format!(
            "Khách nộp dư {du:.0} VNĐ so với tổng nợ {:.0} VNĐ",
            tong_no.to_f64().unwrap_or(0.0)
        )));
    }
    let created = apply_allocation(&mut tx, &invoices, so_tien, tenant_id, None).await?;
    tx.commit().await?;
    audit::record_business(
        &s.db,
        &user,
        "receipt.debt_collection",
        "contract",
        contract_id,
        serde_json::json!({ "amount": so_tien.to_string(), "receiptIds": created }),
    )
    .await;

    let mut receipts = Vec::with_capacity(created.len());
    for id in created {
        receipts.push(find_receipt(&s.db, id).await?);
    }
    Ok(v2_status(StatusCode::CREATED, "success", receipts))
}

async fn print(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    own_receipt(&s.db, user.legacy_owner_id, id).await?;
    let receipt = find_receipt(&s.db, id).await?;
    let invoice_id = receipt.ma_hoa_don.unwrap_or(0);
    let invoice = find_invoice(&s.db, invoice_id).await?.ok_or_else(|| {
        AppError::not_found(format!("không tìm thấy hóa đơn với id: {invoice_id}"))
    })?;
    let contract = find_contract(&s.db, invoice.ma_hop_dong_phong)
        .await?
        .ok_or_else(|| {
            AppError::not_found(format!(
                "không tìm thấy hợp đồng phòng với id: {}",
                invoice.ma_hop_dong_phong
            ))
        })?;
    let room = match contract.ma_phong {
        Some(rid) => find_phong(&s.db, rid).await?,
        None => None,
    };
    let owner = match contract.ma_tai_khoan {
        Some(uid) => find_by_id(&s.db, uid).await?,
        None => None,
    };
    let tenant = match receipt.ma_khach_thue {
        Some(kid) => find_khach_thue(&s.db, kid).await?,
        None => None,
    };

    let data = ReceiptPdfData {
        ma_phieu_thu: receipt.ma_phieu_thu,
        ma_hoa_don: invoice.ma_hoa_don,
        ma_khach_thue: receipt.ma_khach_thue,
        ten_khach_thue: tenant.and_then(|t| t.ho_ten).unwrap_or_default(),
        ten_chu_tro: owner.and_then(|o| o.ho_ten).unwrap_or_default(),
        dia_chi_phong: room.and_then(|r| r.dia_chi).unwrap_or_default(),
        ngay_thu: receipt.ngay_thu,
        so_tien_thu: decimal_to_i64(receipt.so_tien_thu),
        tong_tien_hoa_don: decimal_to_i64(invoice.tong_tien),
        thang: invoice.thang,
        nam: invoice.nam,
    };
    // Dựng PDF tốn CPU (đọc font, nhúng font) nên chạy ngoài luồng async.
    let font = s.config.pdf_font_path.clone();
    let bytes = tokio::task::spawn_blocking(move || receipt_pdf(&data, font.as_deref()))
        .await
        .map_err(|e| AppError::internal(e.to_string()))?
        .map_err(|e| AppError::internal(format!("Lỗi khi xuất phiếu thu PDF: {e}")))?;

    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"PhieuThu_{id}.pdf\""),
            ),
            (
                header::CACHE_CONTROL,
                "no-cache, no-store, must-revalidate".to_string(),
            ),
        ],
        bytes,
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inv(id: i32, no: i64) -> InvoiceDebt {
        InvoiceDebt {
            ma_hoa_don: id,
            tien_con_no: Some(Decimal::from(no)),
            noi_dung: None,
        }
    }

    #[test]
    fn allocation_pays_oldest_first_and_stops() {
        let list = [inv(1, 100), inv(2, 200), inv(3, 300)];
        let plan = plan_allocation(&list, Decimal::from(250));
        assert_eq!(
            plan,
            vec![
                (1, Decimal::from(100), Decimal::ZERO),
                (2, Decimal::from(150), Decimal::from(50)),
            ]
        );
    }

    #[test]
    fn allocation_skips_zero_debt_and_handles_exact_amount() {
        let list = [inv(1, 0), inv(2, 200)];
        let plan = plan_allocation(&list, Decimal::from(200));
        assert_eq!(plan, vec![(2, Decimal::from(200), Decimal::ZERO)]);
        assert!(plan_allocation(&list, Decimal::ZERO).is_empty());
    }
}
