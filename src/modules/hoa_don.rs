//! Module Quản lý hóa đơn (`/api/invoice`).
//!
//! Chuyển từ `HoaDonController`, `HoaDonService`, `EmailService` (hóa đơn), `HoaDonExporter`
//! và job Spring Batch `taoHoaDonJob` (xem `services::scheduler`).

use axum::{
    extract::{Path, Query, State},
    http::{header, StatusCode},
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
    access::{own_contract, own_invoice},
    auth::AuthUser,
    error::{AppError, AppResult},
    extract::{opt_i32, JsonBody},
    modules::{
        dich_vu::{self, HopDongDichVu},
        hop_dong_phong::find_contract,
        su_dung_dich_vu::find_usage_for_month,
    },
    rbac::audit,
    response::{v2, v2_status},
    services::{
        email::render_template,
        pdf::{invoice_pdf, InvoicePdfData},
    },
    state::AppState,
    utils::{days_in_month, decimal_to_i64, fmt_date, fmt_money},
};

const INVOICE_TEMPLATE: &str = include_str!("../../templates/invoice-notification-email.html");

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

// ============================================================================
// Model
// ============================================================================

#[derive(Debug, Clone, FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChiTietHoaDon {
    pub id: i32,
    pub ma_hoa_don: Option<i32>,
    pub ma_dich_vu: Option<i32>,
    pub don_vi_tinh: Option<String>,
    pub ten_dich_vu: Option<String>,
    pub don_gia: Option<Decimal>,
    pub so_luong: Option<Decimal>,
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
      ORDER BY x.trang_thai = 'hoatDong' DESC LIMIT 1) AS ten_khach_thue, \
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
        "SELECT id, ma_hoa_don, ma_dich_vu, don_vi_tinh, ten_dich_vu, don_gia, so_luong, \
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

async fn query_invoices(
    db: &MySqlPool,
    where_clause: &str,
    args: &[i32],
) -> AppResult<Vec<HoaDon>> {
    let sql = format!("{HOA_DON_SELECT} {where_clause}");
    let mut q = sqlx::query_as::<_, HoaDon>(&sql);
    for a in args {
        q = q.bind(*a);
    }
    let list = q.fetch_all(db).await?;
    attach_details(db, list).await
}

pub async fn find_invoice(db: &MySqlPool, id: i32) -> AppResult<Option<HoaDon>> {
    Ok(query_invoices(db, "WHERE hd.ma_hoa_don = ?", &[id])
        .await?
        .into_iter()
        .next())
}

// ============================================================================
// Tính tiền (hàm thuần, có unit test)
// ============================================================================

fn round0(d: Decimal) -> Decimal {
    d.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
}

/// Số tiền theo số ngày ở thực tế: `round(amount * days / total_days)`.
/// Không làm tròn hệ số trước khi nhân (17/30 ngày của 1.000.000đ = 566.667đ, không phải 570.000đ).
pub fn prorate(amount: Decimal, days: i64, total_days: u32) -> Decimal {
    if total_days == 0 {
        return Decimal::ZERO;
    }
    round0(amount * Decimal::from(days) / Decimal::from(total_days))
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewDetail {
    pub ma_dich_vu: Option<i32>,
    pub ten: String,
    pub don_vi_tinh: Option<String>,
    pub don_gia: Decimal,
    pub he_so: Decimal,
    pub so_luong: Decimal,
    pub tien_thuc_te: Decimal,
    pub thanh_tien: Decimal,
}

#[derive(Debug)]
pub struct InvoiceCalc {
    pub details: Vec<NewDetail>,
    pub tien_phong: Decimal,
    pub tien_dich_vu: Decimal,
    pub tong_tien: Decimal,
}

/// Số ngày ở trong tháng của khoảng `[start, end]`; `None` nếu không giao nhau.
pub fn days_in_period(
    start: NaiveDate,
    end: NaiveDate,
    thang: u32,
    nam: i32,
) -> Option<(i64, u32)> {
    let first_day = NaiveDate::from_ymd_opt(nam, thang, 1)?;
    let total_days = days_in_month(nam, thang);
    let last_day = NaiveDate::from_ymd_opt(nam, thang, total_days)?;
    let from = start.max(first_day);
    let to = end.min(last_day);
    if to < from {
        return None;
    }
    Some(((to - from).num_days() + 1, total_days))
}

fn service_detail(
    service: &HopDongDichVu,
    quantity: Decimal,
    old_reading: Option<Decimal>,
    new_reading: Option<Decimal>,
    factor: Decimal,
    days: i64,
    total_days: u32,
) -> AppResult<NewDetail> {
    if service.don_gia_thoa_thuan < Decimal::ZERO
        || quantity < Decimal::ZERO
        || factor < Decimal::ZERO
    {
        return Err(AppError::bad_request(
            "Đơn giá, số lượng và hệ số không được âm",
        ));
    }
    let (actual, amount) = match service.kieu_tinh.as_str() {
        "CO_DINH" => (
            service.don_gia_thoa_thuan,
            prorate(service.don_gia_thoa_thuan, days, total_days),
        ),
        "SO_LUONG" => {
            let actual = service.don_gia_thoa_thuan * quantity;
            (actual, actual)
        }
        "CHI_SO" => {
            let (Some(old), Some(new)) = (old_reading, new_reading) else {
                return Err(AppError::bad_request(format!(
                    "Thiếu chỉ số sử dụng cho dịch vụ {}",
                    service.ten_dich_vu
                )));
            };
            if new < old {
                return Err(AppError::bad_request(format!(
                    "Chỉ số mới nhỏ hơn chỉ số cũ của dịch vụ {}",
                    service.ten_dich_vu
                )));
            }
            let used = new - old;
            let actual = service.don_gia_thoa_thuan * used * factor;
            (actual, actual)
        }
        _ => return Err(AppError::bad_request("Kiểu tính tiền dịch vụ không hợp lệ")),
    };
    Ok(NewDetail {
        ma_dich_vu: Some(service.ma_dich_vu),
        ten: service.ten_dich_vu.clone(),
        don_vi_tinh: Some(service.don_vi_tinh.clone()),
        don_gia: service.don_gia_thoa_thuan,
        he_so: factor,
        so_luong: if service.kieu_tinh == "CHI_SO" {
            new_reading.unwrap_or_default() - old_reading.unwrap_or_default()
        } else {
            quantity
        },
        tien_thuc_te: actual,
        thanh_tien: amount,
    })
}

// ============================================================================
// Tạo hóa đơn
// ============================================================================

/// Tạo hóa đơn tháng cho hợp đồng. Bắt buộc có dữ liệu sử dụng cho các dịch vụ cần chỉ số.
///
/// Chống trùng hai lớp: khóa dòng hợp đồng (`FOR UPDATE`) khi kiểm tra + chèn, và unique index
/// `(ma_hop_dong_phong, thang, nam, active_key)` trong CSDL (xem `migrations/upgrade_v2_integrity.sql`).
pub async fn create_invoice(
    state: &AppState,
    contract_id: i32,
    thang: i32,
    nam: i32,
) -> AppResult<HoaDon> {
    let db = &state.db;
    let contract = find_contract(db, contract_id).await?.ok_or_else(|| {
        AppError::not_found(format!("Không tìm thấy hợp đồng với mã {contract_id}"))
    })?;

    if !(1..=12).contains(&thang) {
        return Err(AppError::bad_request(format!(
            "Tháng không hợp lệ: {thang}"
        )));
    }
    let month = thang as u32;
    let not_active = || {
        AppError::bad_request(format!(
            "Hợp đồng {contract_id} không có hiệu lực trong tháng {thang}/{nam}"
        ))
    };
    let (Some(bat_dau), Some(ket_thuc)) = (contract.ngay_bat_dau, contract.billing_end()) else {
        return Err(not_active());
    };
    let (so_ngay_o, total_days) =
        days_in_period(bat_dau, ket_thuc, month, nam).ok_or_else(not_active)?;

    let room_id = contract.ma_phong.unwrap_or(0);
    let services: Vec<HopDongDichVu> = dich_vu::contract_services(db, contract_id)
        .await?
        .into_iter()
        .filter(|service| service.trang_thai == "hoatDong")
        .collect();
    let needs_usage = services
        .iter()
        .any(|service| service.kieu_tinh != "CO_DINH");
    let usage = if needs_usage {
        find_usage_for_month(db, room_id, month, nam).await?
    } else {
        None
    };
    let mut details = Vec::new();
    let rent = contract.tien_phong.unwrap_or_default();
    let rent_factor = (Decimal::from(so_ngay_o) / Decimal::from(total_days.max(1)))
        .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
    let tien_phong = prorate(rent, so_ngay_o, total_days);
    details.push(NewDetail {
        ma_dich_vu: None,
        ten: "Tiền phòng".into(),
        don_vi_tinh: Some("tháng".into()),
        don_gia: rent,
        he_so: rent_factor,
        so_luong: Decimal::ONE,
        tien_thuc_te: tien_phong,
        thanh_tien: tien_phong,
    });

    for service in &services {
        let usage_detail = usage.as_ref().and_then(|record| {
            record
                .chi_tiet_dich_vu
                .iter()
                .find(|detail| detail.ma_dich_vu == service.ma_dich_vu)
        });
        let quantity = match service.kieu_tinh.as_str() {
            "CO_DINH" => Decimal::ONE,
            "SO_LUONG" => usage_detail
                .and_then(|detail| detail.so_luong)
                .or(service.so_luong_mac_dinh)
                .ok_or_else(|| {
                    AppError::bad_request(format!(
                        "Chưa nhập số lượng cho dịch vụ {} tháng {thang}/{nam}",
                        service.ten_dich_vu
                    ))
                })?,
            "CHI_SO" => {
                if usage_detail.is_none() {
                    return Err(AppError::bad_request(format!(
                        "Chưa nhập chỉ số cho dịch vụ {} phòng {} tháng {thang}/{nam}",
                        service.ten_dich_vu,
                        contract.ten_phong.clone().unwrap_or_default()
                    )));
                }
                Decimal::ZERO
            }
            _ => return Err(AppError::bad_request("Kiểu tính tiền dịch vụ không hợp lệ")),
        };
        let factor = usage_detail
            .map(|detail| detail.he_so)
            .unwrap_or(Decimal::ONE);
        details.push(service_detail(
            service,
            quantity,
            usage_detail.and_then(|detail| detail.chi_so_cu),
            usage_detail.and_then(|detail| detail.chi_so_moi),
            if service.kieu_tinh == "CO_DINH" {
                rent_factor
            } else {
                factor
            },
            so_ngay_o,
            total_days,
        )?);
    }
    let tien_dich_vu: Decimal = details.iter().skip(1).map(|detail| detail.thanh_tien).sum();
    let calc = InvoiceCalc {
        tong_tien: tien_phong + tien_dich_vu,
        details,
        tien_phong,
        tien_dich_vu,
    };

    let mut tx = db.begin().await?;
    // Khóa hợp đồng để hai request tạo hóa đơn cùng tháng không chạy song song
    sqlx::query(
        "SELECT ma_hop_dong_phong FROM hop_dong_phong WHERE ma_hop_dong_phong = ? FOR UPDATE",
    )
    .bind(contract_id)
    .execute(&mut *tx)
    .await?;
    let exists: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM hoa_don WHERE ma_hop_dong_phong = ? AND thang = ? AND nam = ? \
         AND trang_thai <> 'DA_XOA'",
    )
    .bind(contract_id)
    .bind(thang)
    .bind(nam)
    .fetch_one(&mut *tx)
    .await?;
    if exists > 0 {
        return Err(AppError::conflict(format!(
            "Hóa đơn của hợp đồng {contract_id} trong tháng {thang}/{nam} đã tồn tại"
        )));
    }

    let result = sqlx::query(
        "INSERT INTO hoa_don (ma_hop_dong_phong, ngay_tao, tien_phong, tien_dich_vu, tong_tien, \
         tien_con_no, trang_thai, noi_dung, thang, nam) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(contract_id)
    .bind(Local::now().date_naive())
    .bind(calc.tien_phong)
    .bind(calc.tien_dich_vu)
    .bind(calc.tong_tien)
    .bind(calc.tong_tien)
    .bind(if calc.tong_tien > Decimal::ZERO {
        "CON_NO"
    } else {
        "DA_THANH_TOAN"
    })
    .bind(format!("Hoa don thang {thang}/{nam}"))
    .bind(thang)
    .bind(nam)
    .execute(&mut *tx)
    .await?;
    let invoice_id = result.last_insert_id() as i32;

    for d in &calc.details {
        sqlx::query(
            "INSERT INTO chi_tiet_hoa_don \
             (ma_hoa_don, ma_dich_vu, ten_dich_vu, don_vi_tinh, don_gia, he_so, so_luong, \
              tien_thuc_te, thanh_tien) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(invoice_id)
        .bind(d.ma_dich_vu)
        .bind(&d.ten)
        .bind(d.don_vi_tinh.as_deref())
        .bind(d.don_gia)
        .bind(d.he_so)
        .bind(d.so_luong)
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

    // Chỉ gửi cho khách đang ở (khách đã rời không nhận hóa đơn mới)
    let tenants = sqlx::query_as::<_, TenantEmail>(
        "SELECT kt.ho_ten, kt.email FROM hop_dong_khach_thue hdkt \
         JOIN khach_thue kt ON kt.ma_khach = hdkt.ma_khach \
         WHERE hdkt.ma_hop_dong_phong = ? AND hdkt.trang_thai = 'hoatDong'",
    )
    .bind(hd.ma_hop_dong_phong)
    .fetch_all(&state.db)
    .await?;

    let service_lines = hd
        .chi_tiet_hoa_dons
        .iter()
        .map(|detail| {
            let name = escape_html(detail.ten_dich_vu.as_deref().unwrap_or("Dịch vụ"));
            let unit = escape_html(detail.don_vi_tinh.as_deref().unwrap_or(""));
            let quantity = detail
                .so_luong
                .map(|value| value.normalize().to_string())
                .unwrap_or_else(|| "1".into());
            format!(
                "<tr><td>{name}</td><td>{quantity} {unit}</td><td>{}</td></tr>",
                fmt_money(decimal_to_i64(detail.thanh_tien))
            )
        })
        .collect::<String>();

    for t in tenants {
        let Some(email) = t.email.filter(|e| !e.trim().is_empty()) else {
            continue;
        };
        let html = render_template(
            INVOICE_TEMPLATE,
            &[
                ("tenantName", t.ho_ten.unwrap_or_default()),
                ("invoiceCode", hd.ma_hoa_don.to_string()),
                (
                    "roomCode",
                    hd.ma_phong.map(|v| v.to_string()).unwrap_or_default(),
                ),
                ("managerName", manager_name.clone()),
                ("roomFee", fmt_money(decimal_to_i64(hd.tien_phong))),
                ("serviceFee", fmt_money(decimal_to_i64(hd.tien_dich_vu))),
                ("serviceLines", service_lines.clone()),
                ("totalFee", fmt_money(decimal_to_i64(hd.tong_tien))),
                (
                    "createdDate",
                    hd.ngay_tao.as_ref().map(fmt_date).unwrap_or_default(),
                ),
            ],
        );
        if let Err(e) = state
            .mailer
            .send_html(&email, "New Invoice Created", html)
            .await
        {
            tracing::error!("Gửi email hóa đơn tới {email} thất bại: {e}");
        }
    }
    Ok(())
}

/// Job tạo hóa đơn tự động cho tháng trước (thay `taoHoaDonJob` của Spring Batch).
/// Gồm cả hợp đồng đã hết hạn trong tháng trước nhưng chưa thanh lý.
pub async fn generate_invoices_for_previous_month(state: &AppState) -> AppResult<(usize, usize)> {
    let today = Local::now().date_naive();
    let (nam, thang) = if today.month() == 1 {
        (today.year() - 1, 12)
    } else {
        (today.year(), today.month() - 1)
    };
    let contracts = crate::modules::hop_dong_phong::contracts_without_invoice(
        &state.db,
        thang as i32,
        nam,
        None,
    )
    .await?;
    let (mut created, mut skipped) = (0, 0);
    for c in contracts {
        match create_invoice(state, c.ma_hop_dong_phong, thang as i32, nam).await {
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

/// Hóa đơn (mọi trạng thái) của người đăng nhập.
async fn get_all(State(s): State<AppState>, user: AuthUser) -> AppResult<Json<Value>> {
    Ok(v2(
        "success",
        query_invoices(
            &s.db,
            "WHERE hdp.ma_quan_ly = ? ORDER BY hd.ma_hoa_don",
            &[user.legacy_owner_id],
        )
        .await?,
    ))
}

async fn user_invoices(s: &AppState, user: &AuthUser) -> AppResult<Vec<HoaDon>> {
    query_invoices(
        &s.db,
        "WHERE hdp.ma_quan_ly = ? AND hd.trang_thai <> 'DA_XOA' ORDER BY hd.ma_hoa_don",
        &[user.legacy_owner_id],
    )
    .await
}

async fn get_active(State(s): State<AppState>, user: AuthUser) -> Response {
    match user_invoices(&s, &user).await {
        Ok(list) => v2("success", list).into_response(),
        Err(e) => v2_status(StatusCode::BAD_REQUEST, "error", e.message()).into_response(),
    }
}

async fn get_by_id(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Json<Value>> {
    own_invoice(&s.db, user.legacy_owner_id, id).await?;
    let hd = find_invoice(&s.db, id)
        .await?
        .ok_or_else(|| AppError::not_found(format!("Không tìm thấy hóa đơn với id: {id}")))?;
    Ok(v2("success", hd))
}

async fn get_active_by_id(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Json<Value>> {
    own_invoice(&s.db, user.legacy_owner_id, id).await?;
    let hd = query_invoices(
        &s.db,
        "WHERE hd.ma_hoa_don = ? AND hd.trang_thai <> 'DA_XOA'",
        &[id],
    )
    .await?
    .into_iter()
    .next()
    .ok_or_else(|| AppError::not_found(format!("Không tìm thấy hóa đơn với id: {id}")))?;
    Ok(v2("success", hd))
}

async fn get_by_contract(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Json<Value>> {
    own_contract(&s.db, user.legacy_owner_id, id).await?;
    let list = query_invoices(
        &s.db,
        "WHERE hd.ma_hop_dong_phong = ? ORDER BY hd.ma_hoa_don",
        &[id],
    )
    .await?;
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
async fn get_by_date(
    State(s): State<AppState>,
    user: AuthUser,
    Query(q): Query<DateQuery>,
) -> AppResult<Json<Value>> {
    let (Some(thang), Some(nam)) = (q.thang, q.nam) else {
        return Err(AppError::bad_request("Thiếu tham số thang / nam"));
    };
    let list = query_invoices(
        &s.db,
        "WHERE MONTH(hd.ngay_tao) = ? AND YEAR(hd.ngay_tao) = ? AND hdp.ma_quan_ly = ? ORDER BY hd.ma_hoa_don",
        &[thang, nam, user.legacy_owner_id],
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

async fn create(
    State(s): State<AppState>,
    user: AuthUser,
    JsonBody(req): JsonBody<HoaDonRequest>,
) -> AppResult<Json<Value>> {
    let (Some(contract_id), Some(thang), Some(nam)) = (req.ma_hop_dong_phong, req.thang, req.nam)
    else {
        return Err(AppError::bad_request(
            "maHopDongPhong, thang, nam là bắt buộc",
        ));
    };
    own_contract(&s.db, user.legacy_owner_id, contract_id).await?;
    let hd = create_invoice(&s, contract_id, thang, nam).await?;
    Ok(v2("success", hd))
}

/// Hủy hóa đơn. Không cho hủy khi còn phiếu thu hiệu lực (phải hủy phiếu thu trước),
/// để tiền đã thu không bị "treo" trên hóa đơn đã hủy.
async fn remove(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Json<Value>> {
    own_invoice(&s.db, user.legacy_owner_id, id).await?;
    let mut tx = s.db.begin().await?;
    let status: Option<(Option<String>,)> =
        sqlx::query_as("SELECT trang_thai FROM hoa_don WHERE ma_hoa_don = ? FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    if !status.is_some_and(|(st,)| st.as_deref() != Some("DA_XOA")) {
        return Err(AppError::not_found(format!(
            "không tìm thấy hóa đơn với id: {id}"
        )));
    }
    let receipts: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM phieu_thu WHERE ma_hoa_don = ? AND trang_thai = 'hoatDong'",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if receipts > 0 {
        return Err(AppError::conflict(format!(
            "Hóa đơn {id} đã có {receipts} phiếu thu, hãy hủy phiếu thu trước khi hủy hóa đơn"
        )));
    }
    sqlx::query(
        "UPDATE hoa_don SET trang_thai = 'DA_XOA', cap_nhat_lan_cuoi = ? WHERE ma_hoa_don = ?",
    )
    .bind(Local::now().date_naive())
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    audit::record_business(
        &s.db,
        &user,
        "invoice.void",
        "invoice",
        id,
        serde_json::json!({}),
    )
    .await;
    Ok(v2("success", Value::Null))
}

async fn print(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Response> {
    own_invoice(&s.db, user.legacy_owner_id, id).await?;
    let hd = find_invoice(&s.db, id)
        .await?
        .ok_or_else(|| AppError::not_found(format!("không tìm thấy hoá đơn với id: {id}")))?;
    let dia_chi = match hd.ma_phong {
        Some(room_id) => {
            sqlx::query_scalar::<_, Option<String>>("SELECT dia_chi FROM phong WHERE ma_phong = ?")
                .bind(room_id)
                .fetch_optional(&s.db)
                .await?
                .flatten()
                .unwrap_or_default()
        }
        None => String::new(),
    };
    let no_thang_truoc = match (hd.nam, hd.thang) {
        (Some(year), Some(month)) => {
            sqlx::query_scalar::<_, Decimal>(
                "SELECT COALESCE(SUM(tien_con_no), 0) FROM hoa_don \
                 WHERE ma_hop_dong_phong = ? AND trang_thai = 'CON_NO' AND tien_con_no > 0 \
                   AND (nam < ? OR (nam = ? AND thang < ?))",
            )
            .bind(hd.ma_hop_dong_phong)
            .bind(year)
            .bind(year)
            .bind(month)
            .fetch_one(&s.db)
            .await?
        }
        _ => Decimal::ZERO,
    };
    let usage_details = match (hd.ma_phong, hd.thang, hd.nam) {
        (Some(room_id), Some(month), Some(year)) if (1..=12).contains(&month) => {
            crate::modules::su_dung_dich_vu::find_usage_for_month(
                &s.db,
                room_id,
                month as u32,
                year,
            )
            .await?
            .map(|usage| usage.chi_tiet_dich_vu)
            .unwrap_or_default()
        }
        _ => Vec::new(),
    };
    let tam_tinh = decimal_to_i64(hd.tong_tien);
    let giam_gia = 0;
    let no_thang_truoc = decimal_to_i64(Some(no_thang_truoc));

    let data = InvoicePdfData {
        ma_hoa_don: hd.ma_hoa_don,
        dia_chi,
        ten_khach: hd.ten_khach_thue.clone().unwrap_or_default(),
        ten_phong: hd.ten_phong.clone().unwrap_or_default(),
        ngay_lap_phieu: hd
            .ngay_tao
            .as_ref()
            .map(|date| date.format("%d/%m/%Y").to_string())
            .unwrap_or_default(),
        tam_tinh,
        giam_gia,
        no_thang_truoc,
        tong_thanh_toan: tam_tinh - giam_gia + no_thang_truoc,
        chi_tiet: hd
            .chi_tiet_hoa_dons
            .iter()
            .map(|detail| {
                let usage_detail = detail.ma_dich_vu.and_then(|service_id| {
                    usage_details
                        .iter()
                        .find(|usage| usage.ma_dich_vu == service_id)
                });
                let ten_dich_vu = detail
                    .ten_dich_vu
                    .clone()
                    .unwrap_or_else(|| "Dịch vụ".into());
                crate::services::pdf::InvoicePdfDetail {
                    ten_dich_vu: if ten_dich_vu == "Tiền phòng" {
                        "Tiền nhà".into()
                    } else {
                        ten_dich_vu
                    },
                    don_vi_tinh: detail.don_vi_tinh.clone().unwrap_or_default(),
                    don_gia: decimal_to_i64(detail.don_gia),
                    so_luong: detail.so_luong.unwrap_or_default(),
                    thanh_tien: decimal_to_i64(detail.thanh_tien),
                    chi_so_cu: usage_detail.and_then(|usage| usage.chi_so_cu),
                    chi_so_moi: usage_detail.and_then(|usage| usage.chi_so_moi),
                }
            })
            .collect(),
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
            (
                header::CACHE_CONTROL,
                "no-cache, no-store, must-revalidate".to_string(),
            ),
            (header::PRAGMA, "no-cache".to_string()),
            (header::EXPIRES, "0".to_string()),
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

    fn service(kind: &str, price: i64) -> HopDongDichVu {
        HopDongDichVu {
            ma_dich_vu: 1,
            ten_dich_vu: "Service".into(),
            don_vi_tinh: "unit".into(),
            kieu_tinh: kind.into(),
            don_gia_thoa_thuan: Decimal::from(price),
            so_luong_mac_dinh: None,
            trang_thai: "hoatDong".into(),
            trang_thai_dich_vu: "hoatDong".into(),
        }
    }

    #[test]
    fn prorate_uses_exact_days() {
        assert_eq!(
            prorate(Decimal::from(1_000_000), 17, 30),
            Decimal::from(566_667)
        );
        assert_eq!(
            prorate(Decimal::from(1_000_000), 30, 30),
            Decimal::from(1_000_000)
        );
        assert_eq!(
            prorate(Decimal::from(3_000_000), 1, 31),
            Decimal::from(96_774)
        );
        assert_eq!(prorate(Decimal::from(100), 1, 0), Decimal::ZERO);
    }

    #[test]
    fn days_in_period_clips_to_month() {
        assert_eq!(
            days_in_period(d(2024, 2, 14), d(2025, 2, 13), 2, 2024),
            Some((16, 29))
        );
        assert_eq!(
            days_in_period(d(2024, 1, 1), d(2024, 3, 10), 3, 2024),
            Some((10, 31))
        );
        assert_eq!(
            days_in_period(d(2024, 1, 1), d(2024, 12, 31), 4, 2024),
            Some((30, 30))
        );
        assert_eq!(
            days_in_period(d(2024, 5, 1), d(2024, 12, 31), 4, 2024),
            None
        );
    }

    #[test]
    fn service_charges_follow_contract_price_and_usage_type() {
        let fixed = service_detail(
            &service("CO_DINH", 50_000),
            Decimal::ONE,
            None,
            None,
            Decimal::from(17) / Decimal::from(30),
            17,
            30,
        )
        .unwrap();
        assert_eq!(fixed.thanh_tien, Decimal::from(28_333));

        let quantity = service_detail(
            &service("SO_LUONG", 100_000),
            Decimal::from(2),
            None,
            None,
            Decimal::ONE,
            30,
            30,
        )
        .unwrap();
        assert_eq!(quantity.thanh_tien, Decimal::from(200_000));

        let meter = service_detail(
            &service("CHI_SO", 3_500),
            Decimal::ZERO,
            Some(Decimal::from(100)),
            Some(Decimal::from(200)),
            Decimal::ONE,
            30,
            30,
        )
        .unwrap();
        assert_eq!(meter.so_luong, Decimal::from(100));
        assert_eq!(meter.thanh_tien, Decimal::from(350_000));
    }

    #[test]
    fn metered_service_requires_both_readings() {
        assert!(service_detail(
            &service("CHI_SO", 3_500),
            Decimal::ZERO,
            None,
            Some(Decimal::from(200)),
            Decimal::ONE,
            30,
            30,
        )
        .is_err());
    }
}
