//! Module Quản lý khách thuê (`/api/tenants`).
//!
//! Chuyển từ `KhachThueController`, `KhachThueService`, `KhachThueMapper`.

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use chrono::{Local, NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{FromRow, MySql, MySqlPool, QueryBuilder};

use crate::{
    access::own_tenant,
    auth::AuthUser,
    error::{AppError, AppResult},
    extract::{opt_i32, JsonBody},
    response::api,
    state::AppState,
    utils::{fmt_date, fmt_datetime},
};

const PAGE_SIZE: i64 = 6;

pub const KHACH_THUE_COLS: &str =
    "ma_khach, ma_can_cuoc, ho_ten, dien_thoai, thuong_tru, ngay_sinh, \
     ngay_tao, trang_thai, ma_nguoi_quan_ly, email";

#[derive(Debug, Clone, FromRow)]
pub struct KhachThue {
    pub ma_khach: i32,
    pub ma_can_cuoc: Option<String>,
    pub ho_ten: Option<String>,
    pub dien_thoai: Option<String>,
    pub thuong_tru: Option<String>,
    pub ngay_sinh: Option<NaiveDateTime>,
    pub ngay_tao: Option<NaiveDateTime>,
    pub trang_thai: Option<String>,
    pub ma_nguoi_quan_ly: Option<i32>,
    pub email: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KhachThueDto {
    pub ma_khach: i32,
    pub ma_can_cuoc: Option<String>,
    pub ho_ten: Option<String>,
    pub dien_thoai: Option<String>,
    pub thuong_tru: Option<String>,
    pub ngay_sinh: Option<String>,
    pub ngay_tao: Option<String>,
    pub trang_thai: Option<String>,
    pub ma_nguoi_quan_ly: Option<i32>,
    pub email: Option<String>,
}

impl From<&KhachThue> for KhachThueDto {
    fn from(k: &KhachThue) -> Self {
        KhachThueDto {
            ma_khach: k.ma_khach,
            ma_can_cuoc: k.ma_can_cuoc.clone(),
            ho_ten: k.ho_ten.clone(),
            dien_thoai: k.dien_thoai.clone(),
            thuong_tru: k.thuong_tru.clone(),
            ngay_sinh: k.ngay_sinh.map(|d| fmt_date(&d.date())),
            ngay_tao: k.ngay_tao.as_ref().map(fmt_datetime),
            trang_thai: k.trang_thai.clone(),
            ma_nguoi_quan_ly: k.ma_nguoi_quan_ly,
            email: k.email.clone(),
        }
    }
}

pub async fn find_khach_thue(db: &MySqlPool, id: i32) -> AppResult<Option<KhachThue>> {
    let sql = format!("SELECT {KHACH_THUE_COLS} FROM khach_thue WHERE ma_khach = ?");
    Ok(sqlx::query_as::<_, KhachThue>(&sql)
        .bind(id)
        .fetch_optional(db)
        .await?)
}

// ============================================================================
// Truy vấn có lọc / phân trang
// ============================================================================

#[derive(Clone, Copy, PartialEq)]
enum StatusFilter {
    All,
    Active,
    Deleted,
}

struct TenantFilter {
    manager_id: Option<i32>,
    status: StatusFilter,
    search: Option<String>,
}

fn push_filter(qb: &mut QueryBuilder<'_, MySql>, f: &TenantFilter) {
    qb.push(" WHERE 1 = 1");
    if let Some(m) = f.manager_id {
        qb.push(" AND ma_nguoi_quan_ly = ").push_bind(m);
    }
    match f.status {
        StatusFilter::All => {}
        StatusFilter::Active => {
            qb.push(" AND trang_thai <> 'daXoa'");
        }
        StatusFilter::Deleted => {
            qb.push(" AND trang_thai = 'daXoa'");
        }
    }
    if let Some(term) = &f.search {
        qb.push(" AND (LOWER(ho_ten) LIKE LOWER(CONCAT('%', ")
            .push_bind(term.clone())
            .push(", '%')) OR ma_can_cuoc LIKE CONCAT('%', ")
            .push_bind(term.clone())
            .push(", '%') OR CAST(ma_khach AS CHAR) LIKE CONCAT('%', ")
            .push_bind(term.clone())
            .push(", '%'))");
    }
}

struct Page {
    content: Vec<KhachThueDto>,
    total: i64,
    page: i64,
}

async fn query_page(db: &MySqlPool, f: &TenantFilter, page: i64) -> AppResult<Page> {
    let mut count_qb = QueryBuilder::<MySql>::new("SELECT COUNT(*) FROM khach_thue");
    push_filter(&mut count_qb, f);
    let total: i64 = count_qb.build_query_scalar().fetch_one(db).await?;

    let mut qb = QueryBuilder::<MySql>::new(format!("SELECT {KHACH_THUE_COLS} FROM khach_thue"));
    push_filter(&mut qb, f);
    qb.push(" ORDER BY ngay_tao DESC, ma_khach DESC LIMIT ")
        .push_bind(PAGE_SIZE)
        .push(" OFFSET ")
        .push_bind(page * PAGE_SIZE);
    let rows = qb.build_query_as::<KhachThue>().fetch_all(db).await?;

    Ok(Page {
        content: rows.iter().map(KhachThueDto::from).collect(),
        total,
        page,
    })
}

fn page_json(p: Page) -> Value {
    let total_pages = (p.total + PAGE_SIZE - 1) / PAGE_SIZE;
    json!({
        "content": p.content,
        "totalElements": p.total,
        "totalPages": total_pages,
        "currentPage": p.page,
        "size": PAGE_SIZE,
        "hasNext": p.page + 1 < total_pages,
        "hasPrevious": p.page > 0,
    })
}

// ============================================================================
// Request
// ============================================================================

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct KhachThueRequest {
    #[serde(default)]
    ma_can_cuoc: Option<String>,
    #[serde(default)]
    ho_ten: Option<String>,
    #[serde(default)]
    thuong_tru: Option<String>,
    #[serde(default)]
    ngay_sinh: Option<String>,
    #[serde(default)]
    dien_thoai: Option<String>,
    #[serde(default, deserialize_with = "opt_i32")]
    ma_nguoi_quan_ly: Option<i32>,
    #[serde(default)]
    email: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListQuery {
    #[serde(default, deserialize_with = "opt_i32")]
    page: Option<i32>,
    #[serde(default)]
    search: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default, deserialize_with = "opt_i32")]
    manager_id: Option<i32>,
}

fn trimmed(s: &Option<String>) -> Option<String> {
    s.as_ref()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn invalid(msg: &str) -> AppError {
    AppError::bad_request(msg)
}

/// Kiểm tra email đơn giản, tương đương regex `^[A-Za-z0-9+_.-]+@(.+)$`.
fn is_valid_email(email: &str) -> bool {
    match email.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty()
                && !domain.is_empty()
                && local
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '_' | '.' | '-'))
        }
        None => false,
    }
}

fn parse_birth_date(s: &str) -> AppResult<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").map_err(|_| {
        invalid("Định dạng ngày sinh không hợp lệ. Vui lòng sử dụng định dạng YYYY-MM-DD")
    })
}

fn validate_create(req: &KhachThueRequest) -> AppResult<()> {
    if trimmed(&req.ho_ten).is_none() {
        return Err(invalid("Họ tên không được để trống"));
    }
    let Some(cccd) = trimmed(&req.ma_can_cuoc) else {
        return Err(invalid("Mã căn cước không được để trống"));
    };
    if cccd.chars().count() != 12 {
        return Err(invalid("Mã căn cước phải có 12 ký tự"));
    }
    if let Some(d) = trimmed(&req.ngay_sinh) {
        parse_birth_date(&d)?;
    }
    if let Some(phone) = trimmed(&req.dien_thoai) {
        let len = phone.chars().count();
        if !(10..=15).contains(&len) {
            return Err(invalid("Số điện thoại phải có từ 10 đến 15 ký tự"));
        }
    }
    if let Some(email) = trimmed(&req.email) {
        if !is_valid_email(&email) {
            return Err(invalid("Định dạng email không hợp lệ"));
        }
    }
    Ok(())
}

fn validate_update(req: &KhachThueRequest) -> AppResult<()> {
    if req.ho_ten.as_ref().is_some_and(|v| v.trim().is_empty()) {
        return Err(invalid("Họ tên không được để trống"));
    }
    if let Some(cccd) = &req.ma_can_cuoc {
        if cccd.trim().is_empty() || cccd.chars().count() != 12 {
            return Err(invalid("Mã căn cước phải có 12 ký tự"));
        }
    }
    if req.ngay_sinh.as_ref().is_some_and(|v| v.trim().is_empty()) {
        return Err(invalid("Ngày sinh không được để trống"));
    }
    if let Some(email) = trimmed(&req.email) {
        if !is_valid_email(&email) {
            return Err(invalid("Định dạng email không hợp lệ"));
        }
    }
    Ok(())
}

/// CCCD đã dùng bởi khách khác CỦA CÙNG chủ dữ liệu. Không kiểm tra toàn hệ thống: nếu không,
/// phản hồi trùng sẽ làm lộ khách thuê của workspace khác.
async fn cccd_in_use(db: &MySqlPool, owner_id: Option<i32>, cccd: &str) -> AppResult<bool> {
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM khach_thue \
         WHERE ma_can_cuoc = ? AND trang_thai <> 'daXoa' AND ma_nguoi_quan_ly <=> ?",
    )
    .bind(cccd)
    .bind(owner_id)
    .fetch_one(db)
    .await?;
    Ok(count > 0)
}

fn duplicate(cccd: &str) -> AppError {
    AppError::Message(
        StatusCode::CONFLICT,
        format!("Can cuoc {cccd} is already in use."),
    )
}

fn not_found(id: i32) -> AppError {
    AppError::not_found(format!("Tenant with id: {id} is not found."))
}

/// Chuyển lỗi sang `ApiResponse` (`status` trong body = mã HTTP).
fn error_reply(e: AppError, generic_prefix: &str, include_message: bool) -> Response {
    match e {
        AppError::Message(status, msg) if status != StatusCode::INTERNAL_SERVER_ERROR => {
            api(status.as_u16(), &msg, Value::Null).into_response()
        }
        other => {
            let msg = if include_message {
                format!("{generic_prefix}{}", other.message())
            } else {
                generic_prefix.to_string()
            };
            api(500, &msg, Value::Null).into_response()
        }
    }
}

// ============================================================================
// Router
// ============================================================================

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_tenants))
        .route("/create", post(create_tenant))
        .route("/deleted", get(list_deleted))
        .route(
            "/:id",
            get(get_tenant).put(update_tenant).delete(delete_tenant),
        )
        .route("/:id/restore", put(restore_tenant))
}

// POST /api/tenants/create
async fn create_tenant(
    State(s): State<AppState>,
    user: AuthUser,
    JsonBody(mut req): JsonBody<KhachThueRequest>,
) -> Response {
    // Khách thuê luôn thuộc người đăng nhập
    req.ma_nguoi_quan_ly = Some(user.legacy_owner_id);
    match do_create(&s.db, req).await {
        Ok(dto) => api(201, "Tenant created successfully", dto).into_response(),
        Err(e) => error_reply(e, "Internal server error: ", false),
    }
}

async fn do_create(db: &MySqlPool, req: KhachThueRequest) -> AppResult<KhachThueDto> {
    validate_create(&req)?;
    let cccd = trimmed(&req.ma_can_cuoc).unwrap_or_default();
    if cccd_in_use(db, req.ma_nguoi_quan_ly, &cccd).await? {
        return Err(duplicate(&cccd));
    }
    let ngay_sinh = match trimmed(&req.ngay_sinh) {
        Some(d) => parse_birth_date(&d)?.and_hms_opt(0, 0, 0),
        None => None,
    };

    let result = sqlx::query(
        "INSERT INTO khach_thue (ma_can_cuoc, ho_ten, dien_thoai, thuong_tru, email, trang_thai, \
         ngay_tao, ngay_sinh, ma_nguoi_quan_ly) VALUES (?, ?, ?, ?, ?, 'hoatDong', ?, ?, ?)",
    )
    .bind(&cccd)
    .bind(trimmed(&req.ho_ten))
    .bind(trimmed(&req.dien_thoai))
    .bind(trimmed(&req.thuong_tru))
    .bind(trimmed(&req.email))
    .bind(Local::now().naive_local())
    .bind(ngay_sinh)
    .bind(req.ma_nguoi_quan_ly)
    .execute(db)
    .await?;

    let kt = find_khach_thue(db, result.last_insert_id() as i32)
        .await?
        .ok_or_else(|| AppError::internal("Không đọc lại được khách thuê vừa tạo"))?;
    Ok(KhachThueDto::from(&kt))
}

// GET /api/tenants/:id
async fn get_tenant(State(s): State<AppState>, user: AuthUser, Path(id): Path<i32>) -> Response {
    if own_tenant(&s.db, user.legacy_owner_id, id).await.is_err() {
        return error_reply(not_found(id), "", false);
    }
    match find_khach_thue(&s.db, id).await {
        Ok(Some(kt)) => api(
            200,
            "Retrieved tenant successfully",
            KhachThueDto::from(&kt),
        )
        .into_response(),
        Ok(None) => error_reply(not_found(id), "", false),
        Err(e) => error_reply(e, "Internal server error: ", true),
    }
}

// GET /api/tenants
async fn list_tenants(
    State(s): State<AppState>,
    user: AuthUser,
    Query(mut q): Query<ListQuery>,
) -> Response {
    // Chỉ liệt kê khách của người đăng nhập
    q.manager_id = Some(user.legacy_owner_id);
    let page = i64::from(q.page.unwrap_or(0).max(0));
    let search = trimmed(&q.search);
    let filter = if let Some(term) = search {
        // Có managerId: loại khách đã xóa; không có: tìm trong tất cả (giống Java)
        TenantFilter {
            manager_id: q.manager_id,
            status: if q.manager_id.is_some() {
                StatusFilter::Active
            } else {
                StatusFilter::All
            },
            search: Some(term),
        }
    } else {
        let status = match trimmed(&q.status).map(|v| v.to_lowercase()) {
            Some(v) if v == "active" || v == "hoatdong" => StatusFilter::Active,
            Some(v) if v == "deleted" || v == "daxoa" => StatusFilter::Deleted,
            _ => StatusFilter::All,
        };
        TenantFilter {
            manager_id: q.manager_id,
            status,
            search: None,
        }
    };

    list_response(
        &s.db,
        &filter,
        page,
        "Lấy danh sách tất cả khách thuê thành công",
    )
    .await
}

// GET /api/tenants/deleted
async fn list_deleted(
    State(s): State<AppState>,
    user: AuthUser,
    Query(q): Query<ListQuery>,
) -> Response {
    let page = i64::from(q.page.unwrap_or(0).max(0));
    let filter = TenantFilter {
        manager_id: Some(user.legacy_owner_id),
        status: StatusFilter::Deleted,
        search: None,
    };
    list_response(
        &s.db,
        &filter,
        page,
        "Lấy danh sách khách thuê đã xóa thành công",
    )
    .await
}

async fn list_response(db: &MySqlPool, f: &TenantFilter, page: i64, message: &str) -> Response {
    match query_page(db, f, page).await {
        Ok(p) => Json(json!({ "success": true, "message": message, "data": page_json(p) }))
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "message": format!("Lỗi hệ thống: {}", e.message()) })),
        )
            .into_response(),
    }
}

// PUT /api/tenants/:id
async fn update_tenant(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
    JsonBody(req): JsonBody<KhachThueRequest>,
) -> Response {
    if own_tenant(&s.db, user.legacy_owner_id, id).await.is_err() {
        return error_reply(not_found(id), "", false);
    }
    match do_update(&s.db, id, req).await {
        Ok(dto) => api(200, "Cập nhật khách thuê thành công", dto).into_response(),
        Err(e) => error_reply(e, "Lỗi hệ thống: ", true),
    }
}

async fn do_update(db: &MySqlPool, id: i32, req: KhachThueRequest) -> AppResult<KhachThueDto> {
    let existing = find_khach_thue(db, id)
        .await?
        .ok_or_else(|| not_found(id))?;
    validate_update(&req)?;

    if let Some(cccd) = &req.ma_can_cuoc {
        if Some(cccd) != existing.ma_can_cuoc.as_ref()
            && cccd_in_use(db, existing.ma_nguoi_quan_ly, cccd).await?
        {
            return Err(duplicate(cccd));
        }
    }

    let mut kt = existing;
    if let Some(v) = trimmed(&req.ho_ten) {
        kt.ho_ten = Some(v);
    }
    if let Some(v) = trimmed(&req.ma_can_cuoc) {
        kt.ma_can_cuoc = Some(v);
    }
    if let Some(v) = trimmed(&req.dien_thoai) {
        kt.dien_thoai = Some(v);
    }
    if let Some(v) = trimmed(&req.thuong_tru) {
        kt.thuong_tru = Some(v);
    }
    if let Some(v) = trimmed(&req.ngay_sinh) {
        kt.ngay_sinh = parse_birth_date(&v)?.and_hms_opt(0, 0, 0);
    }
    if let Some(v) = trimmed(&req.email) {
        kt.email = Some(v);
    }

    sqlx::query(
        "UPDATE khach_thue SET ho_ten = ?, ma_can_cuoc = ?, dien_thoai = ?, thuong_tru = ?, \
         ngay_sinh = ?, email = ? WHERE ma_khach = ?",
    )
    .bind(&kt.ho_ten)
    .bind(&kt.ma_can_cuoc)
    .bind(&kt.dien_thoai)
    .bind(&kt.thuong_tru)
    .bind(kt.ngay_sinh)
    .bind(&kt.email)
    .bind(id)
    .execute(db)
    .await?;

    Ok(KhachThueDto::from(&kt))
}

// DELETE /api/tenants/:id (xóa mềm)
async fn delete_tenant(State(s): State<AppState>, user: AuthUser, Path(id): Path<i32>) -> Response {
    let result = match own_tenant(&s.db, user.legacy_owner_id, id).await {
        Ok(()) => do_delete(&s.db, id).await,
        Err(_) => Err(not_found(id)),
    };
    match result {
        Ok(()) => {
            crate::rbac::audit::record_business(
                &s.db,
                &user,
                "tenant.archive",
                "tenant",
                id,
                json!({}),
            )
            .await;
            Json(json!({
                "success": true,
                "message": "Khách thuê đã được đánh dấu xóa thành công",
            }))
            .into_response()
        }
        Err(AppError::Message(status, msg)) if status == StatusCode::NOT_FOUND => {
            (status, Json(json!({ "success": false, "message": msg }))).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "message": format!("Lỗi hệ thống: {}", e.message()) })),
        )
            .into_response(),
    }
}

async fn do_delete(db: &MySqlPool, id: i32) -> AppResult<()> {
    find_khach_thue(db, id)
        .await?
        .ok_or_else(|| not_found(id))?;

    let active: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM hop_dong_khach_thue WHERE ma_khach = ? AND trang_thai = 'hoatDong'",
    )
    .bind(id)
    .fetch_one(db)
    .await?;
    if active > 0 {
        return Err(AppError::internal(
            "Lỗi khi xóa khách thuê: Không thể xóa khách thuê vì đang có hợp đồng hoạt động. \
             Vui lòng kết thúc hợp đồng trước khi xóa.",
        ));
    }

    sqlx::query("UPDATE khach_thue SET trang_thai = 'daXoa' WHERE ma_khach = ?")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

// PUT /api/tenants/:id/restore
async fn restore_tenant(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> Response {
    if own_tenant(&s.db, user.legacy_owner_id, id).await.is_err() {
        return error_reply(not_found(id), "", false);
    }
    match do_restore(&s.db, id).await {
        Ok(dto) => api(200, "Khôi phục khách thuê thành công", dto).into_response(),
        Err(e) => error_reply(e, "Lỗi hệ thống: ", true),
    }
}

async fn do_restore(db: &MySqlPool, id: i32) -> AppResult<KhachThueDto> {
    let mut kt = find_khach_thue(db, id)
        .await?
        .ok_or_else(|| not_found(id))?;
    if kt.trang_thai.as_deref() != Some("daXoa") {
        return Err(AppError::bad_request("Khách thuê này chưa bị xóa"));
    }
    sqlx::query("UPDATE khach_thue SET trang_thai = 'hoatDong' WHERE ma_khach = ?")
        .bind(id)
        .execute(db)
        .await?;
    kt.trang_thai = Some("hoatDong".into());
    Ok(KhachThueDto::from(&kt))
}
