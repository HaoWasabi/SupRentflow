//! Quan hệ hợp đồng – khách thuê (`/api/hop-dong-khach-thue`).
//!
//! Chuyển từ `HopDongKhachThueController`, `HopDongKhachThueService`.

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Router,
};
use chrono::{Local, NaiveDate, NaiveDateTime};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::{FromRow, MySql, MySqlPool, Transaction};

use crate::{
    access::{own_contract, own_room, own_tenant},
    auth::AuthUser,
    error::{AppError, AppResult},
    extract::opt_i32,
    modules::hop_dong_phong,
    response::{normalize_page, v2},
    state::AppState,
    utils::fmt_date,
};

#[derive(Debug, Clone, FromRow)]
pub struct ContractTenant {
    pub ma_hop_dong_khach_thue: i32,
    pub ma_hop_dong_phong: i32,
    pub ma_khach: i32,
    pub ho_ten: Option<String>,
    pub ma_can_cuoc: Option<String>,
    pub dien_thoai: Option<String>,
    pub ngay_sinh: Option<NaiveDateTime>,
    pub thuong_tru: Option<String>,
    pub trang_thai_khach: Option<String>,
    pub email: Option<String>,
    pub ngay_vao_o: Option<NaiveDate>,
    pub ngay_ra_o: Option<NaiveDate>,
    pub la_khach_dai_dien: Option<bool>,
}

const CONTRACT_TENANT_SELECT: &str = "SELECT hdkt.ma_hop_dong_khach_thue, hdkt.ma_hop_dong_phong, \
     kt.ma_khach, kt.ho_ten, kt.ma_can_cuoc, kt.dien_thoai, kt.ngay_sinh, kt.thuong_tru, \
     kt.trang_thai AS trang_thai_khach, kt.email, hdkt.ngay_vao_o, hdkt.ngay_ra_o, hdkt.la_khach_dai_dien \
     FROM hop_dong_khach_thue hdkt JOIN khach_thue kt ON kt.ma_khach = hdkt.ma_khach";

impl ContractTenant {
    pub fn is_main(&self) -> bool {
        self.la_khach_dai_dien.unwrap_or(false)
    }

    /// Cấu trúc `mapTenantToResponse` của bản Java (key dạng snake_case).
    pub fn to_json(&self) -> Value {
        json!({
            "ma_khach": self.ma_khach,
            "ho_ten": self.ho_ten,
            "ma_can_cuoc": self.ma_can_cuoc,
            "dien_thoai": self.dien_thoai,
            "ngay_sinh": self.ngay_sinh.map(|d| fmt_date(&d.date())),
            "thuong_tru": self.thuong_tru,
            "trang_thai": self.trang_thai_khach,
            "ngay_vao_o": self.ngay_vao_o.as_ref().map(fmt_date),
            "ngay_ra_o": self.ngay_ra_o.as_ref().map(fmt_date),
            "is_main_tenant": self.la_khach_dai_dien,
            "email": self.email.clone().unwrap_or_default(),
        })
    }
}

/// Khách đang ở trong hợp đồng (đại diện trước, sau đó theo tên).
pub async fn contract_tenants(db: &MySqlPool, contract_id: i32) -> AppResult<Vec<ContractTenant>> {
    let sql = format!(
        "{CONTRACT_TENANT_SELECT} WHERE hdkt.ma_hop_dong_phong = ? AND hdkt.trang_thai = 'hoatDong' \
         ORDER BY hdkt.la_khach_dai_dien DESC, kt.ho_ten ASC"
    );
    Ok(sqlx::query_as::<_, ContractTenant>(&sql)
        .bind(contract_id)
        .fetch_all(db)
        .await?)
}

/// Khách đại diện (hoặc khách đầu tiên nếu chưa có đại diện).
pub async fn main_tenant(db: &MySqlPool, contract_id: i32) -> AppResult<Option<ContractTenant>> {
    let tenants = contract_tenants(db, contract_id).await?;
    let main = tenants.iter().find(|t| t.is_main()).cloned();
    Ok(main.or_else(|| tenants.into_iter().next()))
}

/// Số khách tối đa của hợp đồng = sức chứa của phòng (mặc định 4 nếu phòng chưa khai báo).
pub const DEFAULT_MAX_TENANTS: i32 = 4;

/// Khóa dòng hợp đồng và trả về `(trang_thai, ma_phong, so_luong_khach_toi_da)`.
async fn lock_contract(
    tx: &mut Transaction<'_, MySql>,
    contract_id: i32,
) -> AppResult<(Option<String>, Option<i32>, i32)> {
    let row: Option<(Option<String>, Option<i32>, Option<i32>)> = sqlx::query_as(
        "SELECT hdp.trang_thai, hdp.ma_phong, p.so_luong_khach_toi_da FROM hop_dong_phong hdp \
         LEFT JOIN phong p ON p.ma_phong = hdp.ma_phong \
         WHERE hdp.ma_hop_dong_phong = ? FOR UPDATE",
    )
    .bind(contract_id)
    .fetch_optional(&mut **tx)
    .await?;
    let (status, room, max) = row
        .ok_or_else(|| AppError::not_found(format!("Contract not found with id: {contract_id}")))?;
    Ok((
        status,
        room,
        max.filter(|m| *m > 0).unwrap_or(DEFAULT_MAX_TENANTS),
    ))
}

async fn count_active_tx(tx: &mut Transaction<'_, MySql>, contract_id: i32) -> AppResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT COUNT(*) FROM hop_dong_khach_thue WHERE ma_hop_dong_phong = ? AND trang_thai = 'hoatDong'",
    )
    .bind(contract_id)
    .fetch_one(&mut **tx)
    .await?)
}

/// Khách đang ở trong một hợp đồng hoạt động khác (khác `except_contract`) hay không.
pub async fn tenant_in_other_contract<'e, E>(
    exec: E,
    tenant_id: i32,
    except_contract: i32,
) -> AppResult<bool>
where
    E: sqlx::Executor<'e, Database = MySql>,
{
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM hop_dong_khach_thue hdkt \
         JOIN hop_dong_phong hdp ON hdp.ma_hop_dong_phong = hdkt.ma_hop_dong_phong \
         WHERE hdkt.ma_khach = ? AND hdkt.trang_thai = 'hoatDong' AND hdp.trang_thai = 'hoatDong' \
           AND hdkt.ma_hop_dong_phong <> ?",
    )
    .bind(tenant_id)
    .bind(except_contract)
    .fetch_one(exec)
    .await?;
    Ok(count > 0)
}

/// Ghi quan hệ hợp đồng – khách (dùng chung cho tạo hợp đồng và thêm khách).
/// Cột (ma_hop_dong_phong, ma_khach) là UNIQUE: nếu khách từng rời hợp đồng này thì kích hoạt lại.
pub async fn insert_contract_tenant(
    tx: &mut Transaction<'_, MySql>,
    contract_id: i32,
    tenant_id: i32,
    is_main: bool,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO hop_dong_khach_thue (ma_hop_dong_phong, ma_khach, ngay_vao_o, ngay_ra_o, \
         la_khach_dai_dien, trang_thai) VALUES (?, ?, ?, NULL, ?, 'hoatDong') \
         ON DUPLICATE KEY UPDATE trang_thai = 'hoatDong', ngay_vao_o = VALUES(ngay_vao_o), \
         ngay_ra_o = NULL, la_khach_dai_dien = VALUES(la_khach_dai_dien)",
    )
    .bind(contract_id)
    .bind(tenant_id)
    .bind(Local::now().date_naive())
    .bind(is_main)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Thêm khách vào hợp đồng đang hoạt động; khách đầu tiên (hoặc khi chưa có đại diện)
/// thành khách đại diện. Giới hạn số khách lấy từ sức chứa của phòng.
/// Trả về số khách tối đa đã áp dụng.
pub async fn add_tenant_to_contract(
    db: &MySqlPool,
    contract_id: i32,
    tenant_id: i32,
) -> AppResult<i32> {
    let mut tx = db.begin().await?;
    let (status, _room, max_tenants) = lock_contract(&mut tx, contract_id).await?;
    if status.as_deref() != Some("hoatDong") {
        return Err(AppError::bad_request("Contract is not active"));
    }

    let tenant: Option<(Option<String>,)> =
        sqlx::query_as("SELECT trang_thai FROM khach_thue WHERE ma_khach = ? FOR UPDATE")
            .bind(tenant_id)
            .fetch_optional(&mut *tx)
            .await?;
    if !tenant.is_some_and(|(st,)| st.as_deref() == Some("hoatDong")) {
        return Err(AppError::bad_request(format!(
            "Active tenant not found with ID: {tenant_id}"
        )));
    }

    let already: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM hop_dong_khach_thue \
         WHERE ma_hop_dong_phong = ? AND ma_khach = ? AND trang_thai = 'hoatDong'",
    )
    .bind(contract_id)
    .bind(tenant_id)
    .fetch_one(&mut *tx)
    .await?;
    if already > 0 {
        return Err(AppError::bad_request("Tenant is already in this contract"));
    }
    if tenant_in_other_contract(&mut *tx, tenant_id, contract_id).await? {
        return Err(AppError::bad_request(
            "Tenant is already in another active contract",
        ));
    }
    if count_active_tx(&mut tx, contract_id).await? >= i64::from(max_tenants) {
        return Err(AppError::bad_request(format!(
            "Contract has reached maximum tenant limit: {max_tenants}"
        )));
    }

    let has_main: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM hop_dong_khach_thue \
         WHERE ma_hop_dong_phong = ? AND la_khach_dai_dien = 1 AND trang_thai = 'hoatDong'",
    )
    .bind(contract_id)
    .fetch_one(&mut *tx)
    .await?;

    insert_contract_tenant(&mut tx, contract_id, tenant_id, has_main == 0).await?;
    tx.commit().await?;
    Ok(max_tenants)
}

/// Cho khách rời hợp đồng. Nếu là đại diện thì chuyển đại diện sang khách khác;
/// nếu là khách cuối cùng thì chấm dứt hợp đồng và trả phòng. Tất cả trong một transaction.
pub async fn remove_tenant_from_contract(
    db: &MySqlPool,
    contract_id: i32,
    tenant_id: i32,
) -> AppResult<()> {
    let mut tx = db.begin().await?;
    let (status, room_id, _) = lock_contract(&mut tx, contract_id).await?;

    let sql = format!(
        "{CONTRACT_TENANT_SELECT} WHERE hdkt.ma_hop_dong_phong = ? AND hdkt.trang_thai = 'hoatDong' \
         ORDER BY hdkt.la_khach_dai_dien DESC, kt.ho_ten ASC"
    );
    let tenants = sqlx::query_as::<_, ContractTenant>(&sql)
        .bind(contract_id)
        .fetch_all(&mut *tx)
        .await?;
    let current = tenants
        .iter()
        .find(|t| t.ma_khach == tenant_id)
        .cloned()
        .ok_or_else(|| AppError::bad_request("Tenant not found in this contract"))?;
    let today = Local::now().date_naive();

    sqlx::query(
        "UPDATE hop_dong_khach_thue SET trang_thai = 'daRa', ngay_ra_o = ?, la_khach_dai_dien = 0 \
         WHERE ma_hop_dong_khach_thue = ?",
    )
    .bind(today)
    .bind(current.ma_hop_dong_khach_thue)
    .execute(&mut *tx)
    .await?;

    if current.is_main() {
        if let Some(next) = tenants.iter().find(|t| t.ma_khach != tenant_id) {
            sqlx::query("UPDATE hop_dong_khach_thue SET la_khach_dai_dien = 1 WHERE ma_hop_dong_khach_thue = ?")
                .bind(next.ma_hop_dong_khach_thue)
                .execute(&mut *tx)
                .await?;
        }
    }

    if count_active_tx(&mut tx, contract_id).await? == 0 && status.as_deref() == Some("hoatDong") {
        tracing::info!(
            "Khách cuối cùng rời hợp đồng {contract_id}: chấm dứt hợp đồng và trả phòng"
        );
        // Chấm dứt sớm: cắt ngày kết thúc về hôm nay; tiền cọc quyết toán sau bằng thanh lý
        sqlx::query(
            "UPDATE hop_dong_phong SET trang_thai = 'daXoa', \
             ngay_ket_thuc = IF(ngay_ket_thuc IS NULL OR ngay_ket_thuc > ?, ?, ngay_ket_thuc) \
             WHERE ma_hop_dong_phong = ?",
        )
        .bind(today)
        .bind(today)
        .bind(contract_id)
        .execute(&mut *tx)
        .await?;
        if let Some(room_id) = room_id {
            sqlx::query("UPDATE phong SET trang_thai = 'phongTrong' WHERE ma_phong = ? AND trang_thai = 'hoatDong'")
                .bind(room_id)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

/// Danh sách quan hệ hợp đồng đang hiệu lực của một khách.
pub async fn tenant_active_contracts(
    db: &MySqlPool,
    tenant_id: i32,
) -> AppResult<Vec<ContractTenant>> {
    let sql = format!(
        "{CONTRACT_TENANT_SELECT} JOIN hop_dong_phong hdp ON hdp.ma_hop_dong_phong = hdkt.ma_hop_dong_phong \
         WHERE hdkt.ma_khach = ? AND hdkt.trang_thai = 'hoatDong' AND hdp.trang_thai = 'hoatDong'"
    );
    Ok(sqlx::query_as::<_, ContractTenant>(&sql)
        .bind(tenant_id)
        .fetch_all(db)
        .await?)
}

#[derive(FromRow)]
struct AvailableTenant {
    ma_khach: i32,
    ho_ten: Option<String>,
    ma_can_cuoc: Option<String>,
    dien_thoai: Option<String>,
    ngay_sinh: Option<NaiveDateTime>,
    thuong_tru: Option<String>,
    trang_thai: Option<String>,
    email: Option<String>,
}

/// Khách (của người quản lý) chưa ở hợp đồng nào đang hiệu lực.
pub async fn available_tenants(db: &MySqlPool, manager_id: i32) -> AppResult<Vec<Value>> {
    let rows = sqlx::query_as::<_, AvailableTenant>(
        "SELECT kt.ma_khach, kt.ho_ten, kt.ma_can_cuoc, kt.dien_thoai, kt.ngay_sinh, kt.thuong_tru, \
                kt.trang_thai, kt.email \
         FROM khach_thue kt \
         WHERE kt.ma_nguoi_quan_ly = ? AND kt.trang_thai <> 'daXoa' AND NOT EXISTS ( \
             SELECT 1 FROM hop_dong_khach_thue hdkt \
             JOIN hop_dong_phong hdp ON hdp.ma_hop_dong_phong = hdkt.ma_hop_dong_phong \
             WHERE hdkt.ma_khach = kt.ma_khach AND hdkt.trang_thai = 'hoatDong' \
               AND hdp.trang_thai = 'hoatDong') \
         ORDER BY kt.ngay_tao DESC",
    )
    .bind(manager_id)
    .fetch_all(db)
    .await?;

    Ok(rows
        .into_iter()
        .map(|k| {
            json!({
                "ma_khach": k.ma_khach,
                "ho_ten": k.ho_ten,
                "ma_can_cuoc": k.ma_can_cuoc,
                "dien_thoai": k.dien_thoai,
                "ngay_sinh": k.ngay_sinh.map(|d| fmt_date(&d.date())),
                "thuong_tru": k.thuong_tru,
                "trang_thai": k.trang_thai,
                "email": k.email.unwrap_or_default(),
            })
        })
        .collect())
}

/// Đổi khách đại diện (trong một transaction).
pub async fn update_main_tenant(db: &MySqlPool, contract_id: i32, tenant_id: i32) -> AppResult<()> {
    let mut tx = db.begin().await?;
    lock_contract(&mut tx, contract_id).await?;
    let target: Option<(i32,)> = sqlx::query_as(
        "SELECT ma_hop_dong_khach_thue FROM hop_dong_khach_thue \
         WHERE ma_hop_dong_phong = ? AND ma_khach = ? AND trang_thai = 'hoatDong'",
    )
    .bind(contract_id)
    .bind(tenant_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (target_id,) =
        target.ok_or_else(|| AppError::bad_request("Tenant not found in this contract"))?;

    sqlx::query(
        "UPDATE hop_dong_khach_thue SET la_khach_dai_dien = (ma_hop_dong_khach_thue = ?) \
         WHERE ma_hop_dong_phong = ? AND trang_thai = 'hoatDong'",
    )
    .bind(target_id)
    .bind(contract_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

// ============================================================================
// Router
// ============================================================================

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/contract/:contract_id/tenants", get(get_contract_tenants))
        .route(
            "/contract/:contract_id/tenants/:tenant_id",
            post(add_tenant).delete(remove_tenant),
        )
        .route(
            "/contract/:contract_id/main-tenant/:tenant_id",
            put(set_main_tenant),
        )
        .route(
            "/tenants/:tenant_id/active-contracts",
            get(check_tenant_contracts),
        )
        .route("/available-tenants", get(get_available_tenants))
        .route("/room/:room_id/tenants", get(get_room_tenants))
        .route("/all", get(get_all))
        .route("/test", get(test))
}

fn error(status: StatusCode, msg: String) -> Response {
    (status, v2("error", msg)).into_response()
}

fn access_error(e: AppError) -> Response {
    error(StatusCode::NOT_FOUND, e.message())
}

async fn get_contract_tenants(
    State(s): State<AppState>,
    user: AuthUser,
    Path(contract_id): Path<i32>,
) -> Response {
    if let Err(e) = own_contract(&s.db, user.legacy_owner_id, contract_id).await {
        return access_error(e);
    }
    match contract_tenants(&s.db, contract_id).await {
        Ok(list) => v2(
            "success",
            list.iter().map(ContractTenant::to_json).collect::<Vec<_>>(),
        )
        .into_response(),
        Err(e) => error(
            StatusCode::BAD_REQUEST,
            format!("Error fetching contract tenants: {}", e.message()),
        ),
    }
}

async fn add_tenant(
    State(s): State<AppState>,
    user: AuthUser,
    Path((contract_id, tenant_id)): Path<(i32, i32)>,
) -> Response {
    let check = async {
        own_contract(&s.db, user.legacy_owner_id, contract_id).await?;
        own_tenant(&s.db, user.legacy_owner_id, tenant_id).await
    };
    if let Err(e) = check.await {
        return access_error(e);
    }
    match add_tenant_to_contract(&s.db, contract_id, tenant_id).await {
        Ok(_) => v2("success", "Tenant added to contract successfully").into_response(),
        Err(e) => error(StatusCode::BAD_REQUEST, e.message()),
    }
}

async fn remove_tenant(
    State(s): State<AppState>,
    user: AuthUser,
    Path((contract_id, tenant_id)): Path<(i32, i32)>,
) -> Response {
    if let Err(e) = own_contract(&s.db, user.legacy_owner_id, contract_id).await {
        return access_error(e);
    }
    match remove_tenant_from_contract(&s.db, contract_id, tenant_id).await {
        Ok(()) => v2("success", "Tenant removed from contract successfully").into_response(),
        Err(e) => error(StatusCode::BAD_REQUEST, e.message()),
    }
}

async fn set_main_tenant(
    State(s): State<AppState>,
    user: AuthUser,
    Path((contract_id, tenant_id)): Path<(i32, i32)>,
) -> Response {
    if let Err(e) = own_contract(&s.db, user.legacy_owner_id, contract_id).await {
        return access_error(e);
    }
    match update_main_tenant(&s.db, contract_id, tenant_id).await {
        Ok(()) => v2("success", "Main tenant updated successfully").into_response(),
        Err(e) => error(StatusCode::BAD_REQUEST, e.message()),
    }
}

async fn check_tenant_contracts(
    State(s): State<AppState>,
    user: AuthUser,
    Path(tenant_id): Path<i32>,
) -> Response {
    if let Err(e) = own_tenant(&s.db, user.legacy_owner_id, tenant_id).await {
        return access_error(e);
    }
    match tenant_active_contracts(&s.db, tenant_id).await {
        Ok(list) => {
            let mut result = json!({
                "hasActiveContract": !list.is_empty(),
                "activeContractCount": list.len(),
            });
            if !list.is_empty() {
                result["contracts"] = Value::Array(
                    list.iter()
                        .map(|t| {
                            json!({
                                "ma_hop_dong_phong": t.ma_hop_dong_phong,
                                "tenant_type": if t.is_main() { "main_tenant" } else { "member_tenant" },
                            })
                        })
                        .collect(),
                );
            }
            v2("success", result).into_response()
        }
        Err(e) => error(
            StatusCode::BAD_REQUEST,
            format!("Error checking tenant contracts: {}", e.message()),
        ),
    }
}

async fn get_available_tenants(State(s): State<AppState>, user: AuthUser) -> Response {
    match available_tenants(&s.db, user.legacy_owner_id).await {
        Ok(list) => v2("success", list).into_response(),
        Err(e) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Error fetching available tenants: {}", e.message()),
        ),
    }
}

/// Bản Java trả danh sách rỗng ở endpoint này; bản Rust trả dữ liệu thật.
async fn get_room_tenants(
    State(s): State<AppState>,
    user: AuthUser,
    Path(room_id): Path<i32>,
) -> Response {
    if let Err(e) = own_room(&s.db, user.legacy_owner_id, room_id).await {
        return access_error(e);
    }
    match hop_dong_phong::room_tenants(&s.db, room_id).await {
        Ok(list) => v2("success", list).into_response(),
        Err(e) => error(
            StatusCode::BAD_REQUEST,
            format!("Error fetching room tenants: {}", e.message()),
        ),
    }
}

#[derive(Deserialize)]
pub struct PageQuery {
    #[serde(default, deserialize_with = "opt_i32")]
    page: Option<i32>,
    #[serde(default, deserialize_with = "opt_i32")]
    size: Option<i32>,
}

#[derive(FromRow)]
struct DetailRow {
    ma_hop_dong_khach_thue: i32,
    ma_hop_dong_phong: i32,
    ma_khach: i32,
    ten_khach: Option<String>,
    ten_phong: Option<String>,
    ten_quan_ly: Option<String>,
    ngay_vao_o: Option<NaiveDate>,
    ngay_ra_o: Option<NaiveDate>,
    la_khach_dai_dien: Option<bool>,
    trang_thai: Option<String>,
}

async fn get_all(
    State(s): State<AppState>,
    user: AuthUser,
    Query(q): Query<PageQuery>,
) -> Response {
    let (page, size) = normalize_page(q.page.map(i64::from), q.size.map(i64::from), 10);
    match all_with_details(&s.db, user.legacy_owner_id, page, size).await {
        Ok(v) => v2("success", v).into_response(),
        Err(e) => error(
            StatusCode::BAD_REQUEST,
            format!("Error fetching tenant contracts: {}", e.message()),
        ),
    }
}

async fn all_with_details(
    db: &MySqlPool,
    manager_id: i32,
    page: i64,
    size: i64,
) -> AppResult<Value> {
    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM hop_dong_khach_thue hdkt \
         JOIN hop_dong_phong hdp ON hdp.ma_hop_dong_phong = hdkt.ma_hop_dong_phong \
         WHERE hdkt.trang_thai = 'hoatDong' AND hdp.ma_quan_ly = ?",
    )
    .bind(manager_id)
    .fetch_one(db)
    .await?;
    let rows = sqlx::query_as::<_, DetailRow>(
        "SELECT hdkt.ma_hop_dong_khach_thue, hdkt.ma_hop_dong_phong, kt.ma_khach, kt.ho_ten AS ten_khach, \
                p.ten_phong, tk.ho_ten AS ten_quan_ly, hdkt.ngay_vao_o, hdkt.ngay_ra_o, \
                hdkt.la_khach_dai_dien, hdkt.trang_thai \
         FROM hop_dong_khach_thue hdkt \
         JOIN khach_thue kt ON kt.ma_khach = hdkt.ma_khach \
         JOIN hop_dong_phong hdp ON hdp.ma_hop_dong_phong = hdkt.ma_hop_dong_phong \
         LEFT JOIN phong p ON p.ma_phong = hdp.ma_phong \
         LEFT JOIN tai_khoan tk ON tk.ma_tai_khoan = hdp.ma_quan_ly \
         WHERE hdkt.trang_thai = 'hoatDong' AND hdp.ma_quan_ly = ? \
         ORDER BY hdkt.ma_hop_dong_khach_thue LIMIT ? OFFSET ?",
    )
    .bind(manager_id)
    .bind(size)
    .bind(page * size)
    .fetch_all(db)
    .await?;

    let content: Vec<Value> = rows
        .into_iter()
        .map(|r| {
            json!({
                "ma_hop_dong_khach_thue": r.ma_hop_dong_khach_thue,
                "ma_hop_dong_phong": r.ma_hop_dong_phong,
                "ma_khach": r.ma_khach,
                "ten_khach": r.ten_khach,
                "ten_phong": r.ten_phong,
                "ten_quan_ly": r.ten_quan_ly,
                "ngay_vao_o": r.ngay_vao_o.as_ref().map(fmt_date),
                "ngay_ra_o": r.ngay_ra_o.as_ref().map(fmt_date),
                "la_khach_dai_dien": r.la_khach_dai_dien,
                "trang_thai": r.trang_thai,
            })
        })
        .collect();
    let total_pages = (total + size - 1) / size;
    Ok(json!({
        "content": content,
        "totalElements": total,
        "totalPages": total_pages,
        "number": page,
        "size": size,
        "first": page == 0,
        "last": page >= total_pages - 1,
        "empty": total == 0,
    }))
}

async fn test() -> Response {
    v2("success", "HopDongKhachThueController is working!").into_response()
}
