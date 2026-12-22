//! Module Quản lý hóa đơn (`/api/invoice`).
//!
//! Chuyển từ `HoaDonController`, `HoaDonService`, `EmailService` (hóa đơn), `HoaDonExporter`
//! và job Spring Batch `taoHoaDonJob` (xem `services::scheduler`).

use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::{Datelike, Local, NaiveDate};
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{FromRow, MySql, MySqlPool, QueryBuilder};

use crate::{
    auth::current_user,
    error::{AppError, AppResult},
    extract::{opt_i32, JsonBody},
    modules::{dich_vu::get_dich_vu, hop_dong_phong::find_contract, su_dung_dich_vu::find_usage_for_month},
    response::{v2, v2_status},
    services::{
        email::render_template,
        pdf::{invoice_pdf, InvoicePdfData},
    },
    state::AppState,
    utils::{days_in_month, decimal_to_i64, fmt_date, fmt_money},
};

const INVOICE_TEMPLATE: &str = include_str!("../../templates/invoice-notification-email.html");

// ============================================================================
// Model
// ============================================================================

#[derive(Debug, Clone, FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChiTietHoaDon {
    pub id: i32,
    pub ma_hoa_don: Option<i32>,
    pub ten_dich_vu: Option<String>,
    pub don_gia: Option<Decimal>,
    pub so_luong: Option<i64>,
    pub thanh_tien: Option<Decimal>,
    pub he_so: Option<Decimal>,
    pub tien_thuc_te: Option<Decimal>,
}

#[derive(Debug, Clone, FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HoaDon {
    pub ma_hoa_don: i32,
    pub tien_phong: Option<Decimal>,
    pub tien_dich_vu: Option<Decimal>,
    pub tong_tien: Option<Decimal>,
    pub tien_con_no: Option<Decimal>,
    pub ngay_tao: Option<NaiveDate>,
    pub cap_nhat_lan_cuoi: Option<NaiveDate>,
    pub trang_thai: Option<String>,
    pub noi_dung: Option<String>,
    pub ma_hop_dong_phong: i32,
    pub ma_phong: Option<i32>,
    pub ten_phong: Option<String>,
    pub ten_khach_thue: Option<String>,
    pub thang: Option<i32>,
    pub nam: Option<i32>,
    #[sqlx(skip)]
    pub chi_tiet_hoa_dons: Vec<ChiTietHoaDon>,
}

const HOA_DON_SELECT: &str = "SELECT hd.ma_hoa_don, hd.tien_phong, hd.tien_dich_vu, hd.tong_tien, hd.tien_con_no, \
     hd.ngay_tao, hd.cap_nhat_lan_cuoi, hd.trang_thai, hd.noi_dung, hd.ma_hop_dong_phong, hdp.ma_phong, \
     p.ten_phong, \
     (SELECT kt.ho_ten FROM hop_dong_khach_thue x JOIN khach_thue kt ON kt.ma_khach = x.ma_khach \
      WHERE x.ma_hop_dong_phong = hd.ma_hop_dong_phong AND x.la_khach_dai_dien = 1 \
      AND x.trang_thai = 'hoatDong' LIMIT 1) AS ten_khach_thue, \
     hd.thang, hd.nam \
     FROM hoa_don hd \
     LEFT JOIN hop_dong_phong hdp ON hdp.ma_hop_dong_phong = hd.ma_hop_dong_phong \
     LEFT JOIN phong p ON p.ma_phong = hdp.ma_phong";

/// Bổ sung chi tiết hóa đơn và tên khách mặc định.
async fn attach_details(db: &MySqlPool, mut list: Vec<HoaDon>) -> AppResult<Vec<HoaDon>> {
    if list.is_empty() {
        return Ok(list);
    }
    let mut qb = QueryBuilder::<MySql>::new(
        "SELECT id, ma_hoa_don, ten_dich_vu, don_gia, CAST(so_luong AS SIGNED) AS so_luong, \
         thanh_tien, he_so, tien_thuc_te FROM chi_tiet_hoa_don WHERE ma_hoa_don IN (",
    );
    let mut sep = qb.separated(", ");
    for hd in &list {
        sep.push_bind(hd.ma_hoa_don);
    }
    sep.push_unseparated(") ORDER BY id");
    let details = qb.build_query_as::<ChiTietHoaDon>().fetch_all(db).await?;

    for hd in &mut list {
        hd.chi_tiet_hoa_dons = details
            .iter()
            .filter(|d| d.ma_hoa_don == Some(hd.ma_hoa_don))
            .cloned()
            .collect();
        if hd.ten_khach_thue.is_none() {
            hd.ten_khach_thue = Some("Unknown Tenant".into());
        }
    }
    Ok(list)
}

async fn query_invoices(db: &MySqlPool, where_clause: &str, args: &[i32]) -> AppResult<Vec<HoaDon>> {
    let sql = format!("{HOA_DON_SELECT} {where_clause}");
    let mut q = sqlx::query_as::<_, HoaDon>(&sql);
    for a in args {
        q = q.bind(*a);
    }
    let list = q.fetch_all(db).await?;
    attach_details(db, list).await
}

pub async fn find_invoice(db: &MySqlPool, id: i32) -> AppResult<Option<HoaDon>> {
    Ok(query_invoices(db, "WHERE hd.ma_hoa_don = ?", &[id]).await?.into_iter().next())
}

// ============================================================================
// Tạo hóa đơn
// ============================================================================

fn round0(d: Decimal) -> Decimal {
    d.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
}

struct NewDetail {
    ten: &'static str,
    don_gia: Decimal,
    he_so: Decimal,
    so_luong: i64,
    tien_thuc_te: Decimal,
    thanh_tien: Decimal,
}

/// Tạo hóa đơn tháng cho hợp đồng (logic giống `HoaDonService.createHoaDon`).
///
/// `require_usage = true` dùng cho job tự động: bỏ qua nếu chưa nhập chỉ số điện nước
/// (giống `HopDongPhongProcessor`).
pub async fn create_invoice(
    state: &AppState,
    contract_id: i32,
    thang: i32,
    nam: i32,
    require_usage: bool,
) -> AppResult<HoaDon> {
    let db = &state.db;
    let contract = find_contract(db, contract_id)
        .await?
        .ok_or_else(|| AppError::internal(format!("Không tìm thấy hợp đồng với mã {contract_id}")))?;

    if !(1..=12).contains(&thang) {
        return Err(AppError::internal(format!("Tháng không hợp lệ: {thang}")));
    }
    let month = thang as u32;
    let (Some(bat_dau), Some(ket_thuc)) = (contract.ngay_bat_dau, contract.ngay_ket_thuc) else {
        return Err(AppError::internal(format!(
            "Hợp đồng {contract_id} không hoạt động trong tháng {thang}/{nam}"
        )));
    };
    let current = (nam, month);
    if !((bat_dau.year(), bat_dau.month()) <= current && (ket_thuc.year(), ket_thuc.month()) >= current) {
        return Err(AppError::internal(format!(
            "Hợp đồng {contract_id} không hoạt động trong tháng {thang}/{nam}"
        )));
    }

    let exists: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM hoa_don WHERE ma_hop_dong_phong = ? AND thang = ? AND nam = ?",
    )
    .bind(contract_id)
    .bind(thang)
    .bind(nam)
    .fetch_one(db)
    .await?;
    if exists > 0 {
        return Err(AppError::internal(format!(
            "Hóa đơn của hợp đồng {contract_id} trong tháng {thang}/{nam} đã tồn tại"
        )));
    }

    // Hệ số = số ngày ở thực tế / số ngày trong tháng (làm tròn 2 chữ số)
    let first_day = NaiveDate::from_ymd_opt(nam, month, 1)
        .ok_or_else(|| AppError::internal("Ngày không hợp lệ"))?;
    let total_days = days_in_month(nam, month);
    let last_day = NaiveDate::from_ymd_opt(nam, month, total_days).unwrap_or(first_day);
    let start = bat_dau.max(first_day);
    let end = ket_thuc.min(last_day);
    let so_ngay_o = (end - start).num_days() + 1;
    let he_so = (Decimal::from(so_ngay_o) / Decimal::from(total_days))
        .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);

    let gia_phong = contract.tien_phong.unwrap_or_default();
    let tien_phong = round0(gia_phong * he_so);

    let dich_vu = get_dich_vu(db).await?;
    let room_id = contract.ma_phong.unwrap_or(0);
    let usage = find_usage_for_month(db, room_id, month, nam).await?;
    let (so_nuoc, so_dien) = match &usage {
        Some(u) => (u.so_nuoc(), u.so_dien()),
        None if require_usage => {
            return Err(AppError::internal(format!(
                "Không tìm thấy chỉ số điện nước của phòng {} tháng {thang} năm {nam}",
                contract.ten_phong.clone().unwrap_or_default()
            )))
        }
        None => {
            tracing::warn!(
                "Không tìm thấy chỉ số điện nước của phòng {room_id} tháng {thang}/{nam}, dùng giá trị 0"
            );
            (0, 0)
        }
    };

    let price = |p: Option<Decimal>| p.unwrap_or_default();
    let fixed = |ten: &'static str, p: Option<Decimal>| NewDetail {
        ten,
        don_gia: price(p),
        he_so,
        so_luong: 1,
        tien_thuc_te: price(p),
        thanh_tien: round0(price(p) * he_so),
    };
    let metered = |ten: &'static str, p: Option<Decimal>, qty: i64| NewDetail {
        ten,
        don_gia: price(p),
        he_so: Decimal::ONE,
        so_luong: qty,
        tien_thuc_te: price(p) * Decimal::from(qty),
        thanh_tien: price(p) * Decimal::from(qty),
    };

    let details = vec![
        NewDetail {
            ten: "Tiền phòng",
            don_gia: gia_phong,
            he_so,
            so_luong: 1,
            tien_thuc_te: tien_phong,
            thanh_tien: tien_phong,
        },
        metered("Tiền nước", dich_vu.don_gia_nuoc, so_nuoc),
        metered("Tiền điện", dich_vu.don_gia_dien, so_dien),
        fixed("Tiền rác", dich_vu.don_gia_rac),
        fixed("Tiền wifi", dich_vu.don_gia_wifi),
        fixed("Tiền Cáp", dich_vu.don_gia_cap),
        fixed("Tiền Khác", dich_vu.don_gia_khac),
    ];
    let tien_dich_vu: Decimal = details.iter().skip(1).map(|d| d.thanh_tien).sum();
    let tong_tien = tien_phong + tien_dich_vu;

    let mut tx = db.begin().await?;
    let result = sqlx::query(
        "INSERT INTO hoa_don (ma_hop_dong_phong, ngay_tao, tien_phong, tien_dich_vu, tong_tien, \
         tien_con_no, trang_thai, noi_dung, thang, nam) VALUES (?, ?, ?, ?, ?, ?, 'CON_NO', ?, ?, ?)",
    )
    .bind(contract_id)
    .bind(Local::now().date_naive())
    .bind(tien_phong)
    .bind(tien_dich_vu)
    .bind(tong_tien)
    .bind(tong_tien)
    .bind(format!("Hoa don thang {thang}/{nam}"))
    .bind(thang)
    .bind(nam)
    .execute(&mut *tx)
    .await?;
    let invoice_id = result.last_insert_id() as i32;

    for d in &details {
        sqlx::query(
            "INSERT INTO chi_tiet_hoa_don (ma_hoa_don, ten_dich_vu, don_gia, he_so, so_luong, \
             tien_thuc_te, thanh_tien) VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(invoice_id)
        .bind(d.ten)
        .bind(d.don_gia)
        .bind(d.he_so)
        .bind(Decimal::from(d.so_luong))
        .bind(d.tien_thuc_te)
        .bind(d.thanh_tien)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    let invoice = find_invoice(db, invoice_id)
        .await?
        .ok_or_else(|| AppError::internal("Không đọc lại được hóa đơn vừa tạo"))?;

    // Gửi email thông báo ở nền (bản Java: InvoiceCreatedEvent -> InvoiceEventListener)
    let (st, inv) = (state.clone(), invoice.clone());
    tokio::spawn(async move {
        if let Err(e) = send_invoice_email(&st, &inv).await {
            tracing::error!("Gửi email hóa đơn {} thất bại: {e}", inv.ma_hoa_don);
        }
    });

    Ok(invoice)
}

#[derive(FromRow)]
struct TenantEmail {
    ho_ten: Option<String>,
    email: Option<String>,
}

async fn send_invoice_email(state: &AppState, hd: &HoaDon) -> AppResult<()> {
    if !state.mailer.is_enabled() {
        return Ok(());
    }
    let manager: Option<(Option<String>,)> = sqlx::query_as(
        "SELECT tk.ho_ten FROM hop_dong_phong hdp JOIN tai_khoan tk ON tk.ma_tai_khoan = hdp.ma_quan_ly \
         WHERE hdp.ma_hop_dong_phong = ?",
    )
    .bind(hd.ma_hop_dong_phong)
    .fetch_optional(&state.db)
    .await?;
    let manager_name = manager.and_then(|m| m.0).unwrap_or_default();

    let tenants = sqlx::query_as::<_, TenantEmail>(
        "SELECT kt.ho_ten, kt.email FROM hop_dong_khach_thue hdkt \
         JOIN khach_thue kt ON kt.ma_khach = hdkt.ma_khach WHERE hdkt.ma_hop_dong_phong = ?",
    )
    .bind(hd.ma_hop_dong_phong)
    .fetch_all(&state.db)
    .await?;

    for t in tenants {
        let Some(email) = t.email.filter(|e| !e.trim().is_empty()) else {
            continue;
        };
        let html = render_template(
            INVOICE_TEMPLATE,
            &[
                ("tenantName", t.ho_ten.unwrap_or_default()),
                ("invoiceCode", hd.ma_hoa_don.to_string()),
                ("roomCode", hd.ma_phong.map(|v| v.to_string()).unwrap_or_default()),
                ("managerName", manager_name.clone()),
                ("roomFee", fmt_money(decimal_to_i64(hd.tien_phong))),
                ("serviceFee", fmt_money(decimal_to_i64(hd.tien_dich_vu))),
                ("totalFee", fmt_money(decimal_to_i64(hd.tong_tien))),
                ("createdDate", hd.ngay_tao.as_ref().map(fmt_date).unwrap_or_default()),
            ],
        );
        if let Err(e) = state.mailer.send_html(&email, "New Invoice Created", html).await {
            tracing::error!("Gửi email hóa đơn tới {email} thất bại: {e}");
        }
    }
    Ok(())
}

/// Job tạo hóa đơn tự động cho tháng trước (thay `taoHoaDonJob` của Spring Batch).
pub async fn generate_invoices_for_previous_month(state: &AppState) -> AppResult<(usize, usize)> {
    let today = Local::now().date_naive();
    let (nam, thang) = if today.month() == 1 {
        (today.year() - 1, 12)
    } else {
        (today.year(), today.month() - 1)
    };
    let contracts =
        crate::modules::hop_dong_phong::contracts_without_invoice(&state.db, thang as i32, nam).await?;
    let (mut created, mut skipped) = (0, 0);
    for c in contracts {
        match create_invoice(state, c.ma_hop_dong_phong, thang as i32, nam, true).await {
            Ok(_) => created += 1,
            Err(e) => {
                skipped += 1;
                tracing::warn!("Bỏ qua hợp đồng {}: {e}", c.ma_hop_dong_phong);
            }
        }
    }
    Ok((created, skipped))
}

// ============================================================================
// Router
// ============================================================================

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", post(create))
        .route("/all", get(get_all))
        .route("/active", get(get_active))
        .route("/active/:id", get(get_active_by_id))
        .route("/contract/:id", get(get_by_contract))
        .route("/date", get(get_by_date))
        .route("/print/:id", get(print))
        .route("/:id", get(get_by_id).delete(remove))
}

async fn get_all(State(s): State<AppState>) -> AppResult<Json<Value>> {
    Ok(v2("success", query_invoices(&s.db, "ORDER BY hd.ma_hoa_don", &[]).await?))
}

async fn user_invoices(s: &AppState, headers: &HeaderMap) -> AppResult<Vec<HoaDon>> {
    let user = current_user(s, headers).await?;
    query_invoices(
        &s.db,
        "WHERE hdp.ma_quan_ly = ? AND hd.trang_thai <> 'DA_XOA' ORDER BY hd.ma_hoa_don",
        &[user.ma_tai_khoan],
    )
    .await
}

async fn get_active(State(s): State<AppState>, headers: HeaderMap) -> Response {
    match user_invoices(&s, &headers).await {
        Ok(list) => v2("success", list).into_response(),
        Err(e) => v2_status(StatusCode::BAD_REQUEST, "error", e.message()).into_response(),
    }
}

async fn get_by_id(State(s): State<AppState>, Path(id): Path<i32>) -> AppResult<Json<Value>> {
    let hd = find_invoice(&s.db, id)
        .await?
        .ok_or_else(|| AppError::internal(format!("Không tìm thấy hóa đơn với id: {id}")))?;
    Ok(v2("success", hd))
}

async fn get_active_by_id(State(s): State<AppState>, Path(id): Path<i32>) -> AppResult<Json<Value>> {
    let hd = query_invoices(&s.db, "WHERE hd.ma_hoa_don = ? AND hd.trang_thai <> 'DA_XOA'", &[id])
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::internal(format!("Không tìm thấy hóa đơn với id: {id}")))?;
    Ok(v2("success", hd))
}

async fn get_by_contract(State(s): State<AppState>, Path(id): Path<i32>) -> AppResult<Json<Value>> {
    find_contract(&s.db, id)
        .await?
        .ok_or_else(|| AppError::internal(format!("không tìm thấy hợp đồng với mã{id}")))?;
    let list = query_invoices(&s.db, "WHERE hd.ma_hop_dong_phong = ? ORDER BY hd.ma_hoa_don", &[id]).await?;
    Ok(v2("success", list))
}

#[derive(Deserialize)]
pub struct DateQuery {
    #[serde(default, deserialize_with = "opt_i32")]
    thang: Option<i32>,
    #[serde(default, deserialize_with = "opt_i32")]
    nam: Option<i32>,
}

/// Lọc theo tháng/năm của `ngay_tao` (giống truy vấn `findByMonthAndYear` của Java).
async fn get_by_date(State(s): State<AppState>, Query(q): Query<DateQuery>) -> AppResult<Json<Value>> {
    let (Some(thang), Some(nam)) = (q.thang, q.nam) else {
        return Err(AppError::bad_request("Thiếu tham số thang / nam"));
    };
    let list = query_invoices(
        &s.db,
        "WHERE MONTH(hd.ngay_tao) = ? AND YEAR(hd.ngay_tao) = ? ORDER BY hd.ma_hoa_don",
        &[thang, nam],
    )
    .await?;
    Ok(v2("success", list))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HoaDonRequest {
    #[serde(default, deserialize_with = "opt_i32")]
    ma_hop_dong_phong: Option<i32>,
    #[serde(default, deserialize_with = "opt_i32")]
    nam: Option<i32>,
    #[serde(default, deserialize_with = "opt_i32")]
    thang: Option<i32>,
}

async fn create(State(s): State<AppState>, JsonBody(req): JsonBody<HoaDonRequest>) -> AppResult<Json<Value>> {
    let (Some(contract_id), Some(thang), Some(nam)) = (req.ma_hop_dong_phong, req.thang, req.nam) else {
        return Err(AppError::internal("maHopDongPhong, thang, nam là bắt buộc"));
    };
    let hd = create_invoice(&s, contract_id, thang, nam, false).await?;
    Ok(v2("success", hd))
}

async fn remove(State(s): State<AppState>, Path(id): Path<i32>) -> AppResult<Json<Value>> {
    let updated = sqlx::query(
        "UPDATE hoa_don SET trang_thai = 'DA_XOA' WHERE ma_hoa_don = ? AND trang_thai <> 'DA_XOA'",
    )
    .bind(id)
    .execute(&s.db)
    .await?
    .rows_affected();
    if updated == 0 {
        return Err(AppError::internal(format!("không tìm thấy hợp đồng phòng với id: {id}")));
    }
    Ok(v2("success", Value::Null))
}

async fn print(State(s): State<AppState>, Path(id): Path<i32>) -> AppResult<Response> {
    let hd = find_invoice(&s.db, id)
        .await?
        .ok_or_else(|| AppError::internal(format!("không tìm thấy hoá đơn với id: {id}")))?;
    let dia_chi: Option<(Option<String>,)> = match hd.ma_phong {
        Some(rid) => sqlx::query_as("SELECT dia_chi FROM phong WHERE ma_phong = ?")
            .bind(rid)
            .fetch_optional(&s.db)
            .await?,
        None => None,
    };

    let data = InvoicePdfData {
        ma_hoa_don: hd.ma_hoa_don,
        ma_hop_dong_phong: hd.ma_hop_dong_phong,
        ten_phong: hd.ten_phong.clone().unwrap_or_default(),
        dia_chi: dia_chi.and_then(|d| d.0).unwrap_or_default(),
        thang: hd.thang,
        nam: hd.nam,
        ten_khach: hd.ten_khach_thue.clone().unwrap_or_else(|| "Khách thuê".into()),
        ngay_tao: hd.ngay_tao.as_ref().map(fmt_date).unwrap_or_default(),
        tien_phong: decimal_to_i64(hd.tien_phong),
        tien_dich_vu: decimal_to_i64(hd.tien_dich_vu),
        tien_con_no: decimal_to_i64(hd.tien_con_no),
        tong_tien: decimal_to_i64(hd.tong_tien),
    };
    let font = s.config.pdf_font_path.clone();
    let bytes = tokio::task::spawn_blocking(move || invoice_pdf(&data, font.as_deref()))
        .await
        .map_err(|e| AppError::internal(e.to_string()))?
        .map_err(|e| AppError::internal(format!("Lỗi khi xuất hóa đơn PDF: {e}")))?;

    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"HoaDon_{id}.pdf\""),
            ),
            (header::CACHE_CONTROL, "no-cache, no-store, must-revalidate".to_string()),
            (header::PRAGMA, "no-cache".to_string()),
            (header::EXPIRES, "0".to_string()),
        ],
        bytes,
    )
        .into_response())
}
