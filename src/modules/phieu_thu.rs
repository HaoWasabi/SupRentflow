//! Module Quản lý phiếu thu (`/api/receipt`).
//!
//! Chuyển từ `PhieuThuController`, `PhieuThuService`, `PhieuThuExporter`.

use axum::{
    extract::{Path, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::{Local, NaiveDate};
use rust_decimal::{prelude::ToPrimitive, Decimal};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{FromRow, MySqlPool};

use crate::{
    auth::current_user,
    error::{AppError, AppResult},
    extract::{opt_decimal, opt_i32, JsonBody},
    modules::{
        hoa_don::find_invoice, hop_dong_khach_thue::main_tenant, hop_dong_phong::find_contract,
        khach_thue::find_khach_thue, phong::find_phong, tai_khoan::find_by_id,
    },
    response::{v2, v2_status},
    services::docx::{receipt_docx, ReceiptDocData},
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

const SELECT: &str = "SELECT pt.ma_phieu_thu, pt.ma_hoa_don, pt.ma_khach AS ma_khach_thue, pt.so_tien_thu, \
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
        .ok_or_else(|| AppError::internal(format!("không tìm thấy phiếu thu với id:{id}")))
}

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
    #[serde(default)]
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
        .route("/:id", get(get_by_id).put(update))
}

async fn get_all(State(s): State<AppState>) -> AppResult<Json<Value>> {
    Ok(v2("success", query(&s.db, "ORDER BY pt.ma_phieu_thu", None).await?))
}

async fn user_receipts(s: &AppState, headers: &HeaderMap) -> AppResult<Vec<PhieuThu>> {
    let user = current_user(s, headers).await?;
    query(
        &s.db,
        "JOIN hoa_don hd ON hd.ma_hoa_don = pt.ma_hoa_don \
         JOIN hop_dong_phong hdp ON hdp.ma_hop_dong_phong = hd.ma_hop_dong_phong \
         WHERE hdp.ma_quan_ly = ? AND pt.trang_thai <> 'daXoa' ORDER BY pt.ma_phieu_thu",
        Some(user.ma_tai_khoan),
    )
    .await
}

async fn get_active(State(s): State<AppState>, headers: HeaderMap) -> Response {
    match user_receipts(&s, &headers).await {
        Ok(list) => v2("success", list).into_response(),
        Err(e) => v2_status(StatusCode::BAD_REQUEST, "error", e.message()).into_response(),
    }
}

async fn get_by_id(State(s): State<AppState>, Path(id): Path<i32>) -> AppResult<Json<Value>> {
    Ok(v2("success", find_receipt(&s.db, id).await?))
}

async fn by_invoice(State(s): State<AppState>, Path(id): Path<i32>) -> AppResult<Json<Value>> {
    find_invoice(&s.db, id)
        .await?
        .ok_or_else(|| AppError::internal(format!("không tìm thấy hóa đơn với id:{id}")))?;
    Ok(v2(
        "success",
        query(&s.db, "WHERE pt.ma_hoa_don = ? ORDER BY pt.ma_phieu_thu", Some(id)).await?,
    ))
}

async fn by_tenant(State(s): State<AppState>, Path(id): Path<i32>) -> AppResult<Json<Value>> {
    find_khach_thue(&s.db, id)
        .await?
        .ok_or_else(|| AppError::internal(format!("không tìm thấy khách thuê với id:{id}")))?;
    Ok(v2(
        "success",
        query(&s.db, "WHERE pt.ma_khach = ? ORDER BY pt.ma_phieu_thu", Some(id)).await?,
    ))
}

#[derive(FromRow)]
struct InvoiceDebt {
    ma_hoa_don: i32,
    tien_con_no: Option<Decimal>,
    noi_dung: Option<String>,
}

async fn create(
    State(s): State<AppState>,
    JsonBody(req): JsonBody<PhieuThuRequest>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let invoice_id = req.ma_hoa_don.unwrap_or(0);
    let invoice: InvoiceDebt = sqlx::query_as(
        "SELECT ma_hoa_don, tien_con_no, noi_dung FROM hoa_don WHERE ma_hoa_don = ?",
    )
    .bind(invoice_id)
    .fetch_optional(&s.db)
    .await?
    .ok_or_else(|| AppError::internal(format!("không tìm thấy hóa đơn với id:{invoice_id}")))?;

    let tenant_id = req.ma_khach_hang.unwrap_or(0);
    find_khach_thue(&s.db, tenant_id)
        .await?
        .ok_or_else(|| AppError::internal(format!("không tìm thấy khách thuê với id:{tenant_id}")))?;

    let so_tien = req
        .so_tien_thu
        .filter(|v| *v > Decimal::ZERO)
        .ok_or_else(|| AppError::internal("Số tiền thu phải lớn hơn 0"))?;
    let con_no = invoice.tien_con_no.unwrap_or_default();
    if con_no < so_tien {
        return Err(AppError::internal("Số tiền thu vượt quá số tiền còn nợ của hóa đơn"));
    }
    let trang_thai = match req.trang_thai.as_deref().map(str::trim) {
        Some("daXoa") => "daXoa",
        _ => "hoatDong",
    };
    let today = Local::now().date_naive();
    let remaining = con_no - so_tien;

    let mut tx = s.db.begin().await?;
    let result = sqlx::query(
        "INSERT INTO phieu_thu (ma_hoa_don, ma_khach, so_tien_thu, ngay_thu, ghi_chu, cap_nhat_lan_cuoi, \
         trang_thai, con_no, noi_dung_thu) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(invoice.ma_hoa_don)
    .bind(tenant_id)
    .bind(so_tien)
    .bind(today)
    .bind(&req.ghi_chu)
    .bind(today)
    .bind(trang_thai)
    .bind(remaining)
    .bind(format!(
        "Thu tiền phòng và dịch vụ của{}",
        invoice.noi_dung.clone().unwrap_or_default()
    ))
    .execute(&mut *tx)
    .await?;
    let receipt_id = result.last_insert_id() as i32;

    sqlx::query(
        "UPDATE hoa_don SET tien_con_no = ?, trang_thai = IF(? = 0, 'DA_THANH_TOAN', trang_thai) \
         WHERE ma_hoa_don = ?",
    )
    .bind(remaining)
    .bind(remaining)
    .bind(invoice.ma_hoa_don)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(v2_status(StatusCode::CREATED, "success", find_receipt(&s.db, receipt_id).await?))
}

async fn update(
    State(s): State<AppState>,
    Path(id): Path<i32>,
    JsonBody(req): JsonBody<PhieuThuRequest>,
) -> AppResult<Json<Value>> {
    let invoice_id = req.ma_hoa_don.unwrap_or(0);
    find_invoice(&s.db, invoice_id)
        .await?
        .ok_or_else(|| AppError::internal(format!("không tìm thấy hóa đơn với id:{invoice_id}")))?;
    find_receipt(&s.db, id).await?;

    sqlx::query("UPDATE phieu_thu SET ghi_chu = ?, cap_nhat_lan_cuoi = ? WHERE ma_phieu_thu = ?")
        .bind(&req.ghi_chu)
        .bind(Local::now().date_naive())
        .bind(id)
        .execute(&s.db)
        .await?;
    Ok(v2("success", find_receipt(&s.db, id).await?))
}

/// Thu nợ tự động: phân bổ số tiền vào các hóa đơn còn nợ (cũ nhất trước).
async fn debt_collection(
    State(s): State<AppState>,
    JsonBody(req): JsonBody<ThuNoRequest>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let contract_id = req.ma_hop_dong_phong.unwrap_or(0);
    find_contract(&s.db, contract_id)
        .await?
        .ok_or_else(|| AppError::internal("Không tìm thấy hợp đồng"))?;
    let so_tien = req
        .so_tien_thu
        .filter(|v| *v > Decimal::ZERO)
        .ok_or_else(|| AppError::internal("Số tiền thu phải lớn hơn 0"))?;

    let invoices = sqlx::query_as::<_, InvoiceDebt>(
        "SELECT ma_hoa_don, tien_con_no, noi_dung FROM hoa_don \
         WHERE ma_hop_dong_phong = ? AND tien_con_no > 0 AND trang_thai <> 'DA_XOA' \
         ORDER BY ngay_tao ASC, ma_hoa_don ASC",
    )
    .bind(contract_id)
    .fetch_all(&s.db)
    .await?;

    let tong_no: Decimal = invoices.iter().filter_map(|h| h.tien_con_no).sum();
    if so_tien > tong_no {
        let du = (so_tien - tong_no).to_f64().unwrap_or(0.0);
        return Err(AppError::internal(format!(
            "Khách nộp dư {du:.0} VNĐ so với tổng nợ {:.0} VNĐ",
            tong_no.to_f64().unwrap_or(0.0)
        )));
    }

    // Bản Java không gán khách cho phiếu thu (gây lỗi khi trả kết quả); bản Rust gán khách đại diện.
    let tenant_id = main_tenant(&s.db, contract_id).await?.map(|t| t.ma_khach);
    let today = Local::now().date_naive();
    let mut remaining = so_tien;
    let mut created = Vec::new();

    let mut tx = s.db.begin().await?;
    for hd in invoices {
        if remaining <= Decimal::ZERO {
            break;
        }
        let no = hd.tien_con_no.unwrap_or_default();
        let tru = remaining.min(no);
        let con_lai = no - tru;

        sqlx::query(
            "UPDATE hoa_don SET tien_con_no = ?, trang_thai = ?, cap_nhat_lan_cuoi = ? WHERE ma_hoa_don = ?",
        )
        .bind(con_lai)
        .bind(if con_lai == Decimal::ZERO { "DA_THANH_TOAN" } else { "CON_NO" })
        .bind(today)
        .bind(hd.ma_hoa_don)
        .execute(&mut *tx)
        .await?;

        let result = sqlx::query(
            "INSERT INTO phieu_thu (ma_hoa_don, ma_khach, so_tien_thu, con_no, noi_dung_thu, ngay_thu, \
             cap_nhat_lan_cuoi, trang_thai) VALUES (?, ?, ?, ?, ?, ?, ?, 'hoatDong')",
        )
        .bind(hd.ma_hoa_don)
        .bind(tenant_id)
        .bind(tru)
        .bind(con_lai)
        .bind(format!(
            "Thu tiền phòng và dịch vụ của {}",
            hd.noi_dung.clone().unwrap_or_default()
        ))
        .bind(today)
        .bind(today)
        .execute(&mut *tx)
        .await?;
        created.push(result.last_insert_id() as i32);
        remaining -= tru;
    }
    tx.commit().await?;

    let mut receipts = Vec::with_capacity(created.len());
    for id in created {
        receipts.push(find_receipt(&s.db, id).await?);
    }
    Ok(v2_status(StatusCode::CREATED, "success", receipts))
}

async fn print(State(s): State<AppState>, Path(id): Path<i32>) -> AppResult<Response> {
    let receipt = find_receipt(&s.db, id).await?;
    let invoice_id = receipt.ma_hoa_don.unwrap_or(0);
    let invoice = find_invoice(&s.db, invoice_id)
        .await?
        .ok_or_else(|| AppError::internal(format!("không tìm thấy hóa đơn với id: {invoice_id}")))?;
    let contract = find_contract(&s.db, invoice.ma_hop_dong_phong)
        .await?
        .ok_or_else(|| {
            AppError::internal(format!(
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

    let data = ReceiptDocData {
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
    let bytes = receipt_docx(&data).map_err(|e| AppError::internal(format!("Lỗi khi xuất phiếu thu: {e}")))?;

    Ok((
        [
            (
                header::CONTENT_TYPE,
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document".to_string(),
            ),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"PhieuThu_{id}.docx\""),
            ),
        ],
        bytes,
    )
        .into_response())
}
