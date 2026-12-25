//! Module Quản lý tài khoản (`/api/auth`).
//!
//! Chuyển từ `QuanLyTaiKhoanController`, `TaiKhoanService`, `EmailService`.

use axum::{
    extract::{Query, State},
    http::{header::AUTHORIZATION, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use chrono::{Duration, Local, NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{FromRow, MySql, MySqlPool, Transaction};

use crate::{
    auth::{
        bearer_token, current_user, generate_access_token, generate_refresh_token, hash_password,
        validate_access_token, validate_refresh_token, verify_password,
    },
    error::{AppError, AppResult},
    extract::{opt_date, opt_i32, JsonBody},
    modules::workspace,
    rbac::store::{create_workspace_for_owner, default_workspace_name, load_member_context},
    response::api,
    state::AppState,
    utils::{fmt_date, fmt_datetime},
};

// ============================================================================
// Model
// ============================================================================

pub const TAI_KHOAN_COLS: &str =
    "ma_tai_khoan, ma_can_cuoc, email, ho_ten, dien_thoai, thuong_tru, \
     ngay_sinh, mat_khau, ngay_tao, trang_thai";

#[derive(Debug, Clone, FromRow)]
pub struct TaiKhoan {
    pub ma_tai_khoan: i32,
    pub ma_can_cuoc: Option<String>,
    pub email: String,
    pub ho_ten: Option<String>,
    pub dien_thoai: Option<String>,
    pub thuong_tru: Option<String>,
    pub ngay_sinh: Option<NaiveDateTime>,
    pub mat_khau: Option<String>,
    pub ngay_tao: Option<NaiveDateTime>,
    pub trang_thai: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaiKhoanDto {
    pub ma_tai_khoan: i32,
    pub ma_can_cuoc: Option<String>,
    pub email: String,
    pub ho_ten: Option<String>,
    pub dien_thoai: Option<String>,
    pub thuong_tru: Option<String>,
    pub ngay_sinh: Option<String>,
    pub ngay_tao: Option<String>,
    pub trang_thai: Option<String>,
    /// Luôn `null` (bản Java cũng serialize trường này nhưng không gán giá trị).
    pub mat_khau: Option<String>,
}

impl From<&TaiKhoan> for TaiKhoanDto {
    fn from(t: &TaiKhoan) -> Self {
        TaiKhoanDto {
            ma_tai_khoan: t.ma_tai_khoan,
            ma_can_cuoc: t.ma_can_cuoc.clone(),
            email: t.email.clone(),
            ho_ten: t.ho_ten.clone(),
            dien_thoai: t.dien_thoai.clone(),
            thuong_tru: t.thuong_tru.clone(),
            ngay_sinh: t.ngay_sinh.map(|d| fmt_date(&d.date())),
            ngay_tao: t.ngay_tao.as_ref().map(fmt_datetime),
            trang_thai: t.trang_thai.clone(),
            mat_khau: None,
        }
    }
}

pub async fn find_by_email(db: &MySqlPool, email: &str) -> AppResult<Option<TaiKhoan>> {
    let sql = format!("SELECT {TAI_KHOAN_COLS} FROM tai_khoan WHERE email = ? LIMIT 1");
    Ok(sqlx::query_as::<_, TaiKhoan>(&sql)
        .bind(email)
        .fetch_optional(db)
        .await?)
}

/// Tài khoản theo email, chỉ khi đang hoạt động (dùng cho xác thực).
pub async fn find_active_by_email(db: &MySqlPool, email: &str) -> AppResult<Option<TaiKhoan>> {
    let sql = format!(
        "SELECT {TAI_KHOAN_COLS} FROM tai_khoan WHERE email = ? AND trang_thai = 'hoatDong' LIMIT 1"
    );
    Ok(sqlx::query_as::<_, TaiKhoan>(&sql)
        .bind(email)
        .fetch_optional(db)
        .await?)
}

pub async fn find_by_id(db: &MySqlPool, id: i32) -> AppResult<Option<TaiKhoan>> {
    let sql = format!("SELECT {TAI_KHOAN_COLS} FROM tai_khoan WHERE ma_tai_khoan = ?");
    Ok(sqlx::query_as::<_, TaiKhoan>(&sql)
        .bind(id)
        .fetch_optional(db)
        .await?)
}

/// `findByMaTaiKhoanAndTrangThai(id, hoatDong)`.
pub async fn find_active_by_id(db: &MySqlPool, id: i32) -> AppResult<Option<TaiKhoan>> {
    let sql = format!(
        "SELECT {TAI_KHOAN_COLS} FROM tai_khoan WHERE ma_tai_khoan = ? AND trang_thai = 'hoatDong'"
    );
    Ok(sqlx::query_as::<_, TaiKhoan>(&sql)
        .bind(id)
        .fetch_optional(db)
        .await?)
}

/// Dữ liệu tạo tài khoản mới.
pub struct NewTaiKhoan<'a> {
    pub email: &'a str,
    pub ma_can_cuoc: Option<&'a str>,
    pub ho_ten: Option<&'a str>,
    pub dien_thoai: Option<&'a str>,
    pub thuong_tru: Option<&'a str>,
    pub ngay_sinh: Option<NaiveDateTime>,
    pub mat_khau_hash: Option<&'a str>,
    pub trang_thai: &'a str,
}

/// Chèn tài khoản trong transaction của người gọi, KHÔNG tạo workspace
/// (dùng khi chấp nhận lời mời: tài khoản gia nhập workspace có sẵn).
pub async fn insert_tai_khoan_tx(
    tx: &mut Transaction<'_, MySql>,
    tk: NewTaiKhoan<'_>,
) -> AppResult<i32> {
    let result = sqlx::query(
        "INSERT INTO tai_khoan (ma_can_cuoc, email, ho_ten, dien_thoai, thuong_tru, ngay_sinh, \
         mat_khau, ngay_tao, trang_thai) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(tk.ma_can_cuoc)
    .bind(tk.email)
    .bind(tk.ho_ten)
    .bind(tk.dien_thoai)
    .bind(tk.thuong_tru)
    .bind(tk.ngay_sinh)
    .bind(tk.mat_khau_hash)
    .bind(Local::now().naive_local())
    .bind(tk.trang_thai)
    .execute(&mut **tx)
    .await?;
    Ok(result.last_insert_id() as i32)
}

/// Tạo tài khoản mới (đăng ký / OAuth lần đầu) kèm workspace riêng: tài khoản là Chủ sở hữu và
/// `legacy_owner_id` = mã tài khoản, trong cùng một transaction. Trả về mã tài khoản.
pub async fn insert_tai_khoan(db: &MySqlPool, tk: NewTaiKhoan<'_>) -> AppResult<i32> {
    let workspace_name = default_workspace_name(tk.ho_ten, tk.email);
    let mut tx = db.begin().await?;
    let id = insert_tai_khoan_tx(&mut tx, tk).await?;
    create_workspace_for_owner(&mut tx, id, &workspace_name).await?;
    tx.commit().await?;
    Ok(id)
}

// ============================================================================
// DTO request / response
// ============================================================================

#[derive(Deserialize)]
pub struct LoginRequest {
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    password: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignUpRequest {
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    ma_can_cuoc: Option<String>,
    #[serde(default)]
    mat_khau: Option<String>,
    #[serde(default)]
    ho_ten: Option<String>,
    #[serde(default)]
    dien_thoai: Option<String>,
    #[serde(default)]
    thuong_tru: Option<String>,
    #[serde(default, deserialize_with = "opt_date")]
    ngay_sinh: Option<NaiveDate>,
    #[serde(default)]
    trang_thai: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateUserRequest {
    #[serde(default, deserialize_with = "opt_i32")]
    ma_tai_khoan: Option<i32>,
    #[serde(default)]
    ma_can_cuoc: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    ho_ten: Option<String>,
    #[serde(default)]
    dien_thoai: Option<String>,
    #[serde(default)]
    thuong_tru: Option<String>,
    #[serde(default)]
    ngay_sinh: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangePasswordRequest {
    #[serde(default, deserialize_with = "opt_i32")]
    ma_tai_khoan: Option<i32>,
    #[serde(default)]
    mat_khau_moi: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResetPasswordRequest {
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    new_password: Option<String>,
}

#[derive(Deserialize)]
pub struct EmailBody {
    #[serde(default)]
    email: Option<String>,
}

#[derive(Deserialize)]
pub struct TokenQuery {
    #[serde(default)]
    token: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: &'static str,
    pub expires_in: i64,
    #[serde(rename = "taiKhoanDTO")]
    pub tai_khoan_dto: TaiKhoanDto,
}

pub fn build_login_response(state: &AppState, tk: &TaiKhoan) -> AppResult<LoginResponse> {
    Ok(LoginResponse {
        access_token: generate_access_token(&state.config.jwt_secret, &tk.email)?,
        refresh_token: generate_refresh_token(&state.config.jwt_secret, &tk.email)?,
        token_type: "Bearer",
        expires_in: 3600,
        tai_khoan_dto: TaiKhoanDto::from(tk),
    })
}

// ============================================================================
// Router
// ============================================================================

/// Route công khai (allowlist): đăng nhập, đăng ký, làm mới token, khôi phục mật khẩu, nhận lời mời.
/// Khớp `rbac::policy::PUBLIC_ROUTES`.
pub fn public_router() -> Router<AppState> {
    Router::new()
        .route("/login", post(login))
        .route("/register", post(register))
        .route("/refresh", post(refresh))
        .route("/request-password-reset", post(request_password_reset))
        .route("/validate-reset-token", get(validate_reset_token))
        .route(
            "/reset-password-with-token",
            post(reset_password_with_token),
        )
        .route("/invitation-preview", post(workspace::invitation_preview))
        .route("/accept-invitation", post(workspace::accept_invitation))
}

/// Route tài khoản của chính người dùng: phải qua `require_auth` (xem `rbac::policy::ROUTES`).
pub fn protected_router() -> Router<AppState> {
    Router::new()
        .route("/me", get(me))
        .route("/user-info", get(user_info))
        .route("/update-user-information", put(update_user_information))
        .route("/change-password", put(change_password))
}

fn empty_to_none(s: Option<String>) -> Option<String> {
    s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn reply(status: u16, message: &str) -> Response {
    api(status, message, Value::Null).into_response()
}

// ---------------------------------------------------------------------------
// POST /api/auth/login
// ---------------------------------------------------------------------------
async fn login(State(state): State<AppState>, JsonBody(req): JsonBody<LoginRequest>) -> Response {
    let email = req.email.unwrap_or_default();
    tracing::info!("Login attempt for email: {email}");

    match authenticate(&state, &email, req.password).await {
        Ok(resp) => api(200, "Login successful", resp).into_response(),
        Err(AppError::Message(StatusCode::FORBIDDEN, msg)) => {
            tracing::warn!("Login refused for email {email}: {msg}");
            reply(403, &msg)
        }
        Err(e) => {
            tracing::warn!("Login failed for email {email}: {e}");
            reply(401, "Invalid credentials")
        }
    }
}

async fn authenticate(
    state: &AppState,
    email: &str,
    password: Option<String>,
) -> AppResult<LoginResponse> {
    let tk = find_active_by_email(&state.db, email)
        .await?
        .ok_or_else(|| AppError::bad_request("Email not found or account disabled"))?;
    let ok = match (tk.mat_khau.clone(), password) {
        (Some(hash), Some(pw)) => verify_password(pw, hash).await,
        _ => false,
    };
    if !ok {
        return Err(AppError::bad_request("Invalid password"));
    }
    // Thành viên bị khóa / workspace bị khóa không nhận được token (chỉ báo sau khi mật khẩu đúng).
    if load_member_context(&state.db, tk.ma_tai_khoan)
        .await?
        .is_none()
    {
        return Err(AppError::forbidden(
            "Tài khoản không còn quyền truy cập workspace",
        ));
    }
    build_login_response(state, &tk)
}

// ---------------------------------------------------------------------------
// POST /api/auth/register
// ---------------------------------------------------------------------------
async fn register(
    State(state): State<AppState>,
    body: Result<JsonBody<SignUpRequest>, AppError>,
) -> Response {
    let Ok(JsonBody(req)) = body else {
        return reply(400, "Error JSON format");
    };
    match do_register(&state, req).await {
        Ok(Some(dto)) => api(201, "Registration successful", dto).into_response(),
        Ok(None) => reply(409, "Account with this email is already exist!"),
        Err(e) => {
            tracing::error!("Registration failed: {e}");
            match e {
                AppError::Message(status, _) if status == StatusCode::BAD_REQUEST => {
                    reply(400, "Error JSON format")
                }
                _ => reply(500, "Internal server error"),
            }
        }
    }
}

/// `Ok(None)` khi email đã tồn tại.
async fn do_register(state: &AppState, req: SignUpRequest) -> AppResult<Option<TaiKhoanDto>> {
    let email =
        empty_to_none(req.email).ok_or_else(|| AppError::bad_request("email is required"))?;
    let password =
        empty_to_none(req.mat_khau).ok_or_else(|| AppError::bad_request("password is required"))?;
    tracing::info!("Registration attempt for email: {email}");

    if find_by_email(&state.db, &email).await?.is_some() {
        return Ok(None);
    }

    let hash = hash_password(password).await?;
    let trang_thai = empty_to_none(req.trang_thai).unwrap_or_else(|| "hoatDong".into());
    let ma_can_cuoc = empty_to_none(req.ma_can_cuoc);
    let id = insert_tai_khoan(
        &state.db,
        NewTaiKhoan {
            email: &email,
            ma_can_cuoc: ma_can_cuoc.as_deref(),
            ho_ten: req.ho_ten.as_deref(),
            dien_thoai: req.dien_thoai.as_deref(),
            thuong_tru: req.thuong_tru.as_deref(),
            ngay_sinh: req.ngay_sinh.and_then(|d| d.and_hms_opt(0, 0, 0)),
            mat_khau_hash: Some(&hash),
            trang_thai: &trang_thai,
        },
    )
    .await?;

    let tk = find_by_id(&state.db, id)
        .await?
        .ok_or_else(|| AppError::internal("Không đọc lại được tài khoản vừa tạo"))?;
    Ok(Some(TaiKhoanDto::from(&tk)))
}

// ---------------------------------------------------------------------------
// POST /api/auth/refresh
// ---------------------------------------------------------------------------
async fn refresh(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let raw = headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let token = raw.strip_prefix("Bearer ").unwrap_or(raw).trim();

    // Không cấp token mới cho tài khoản đã bị xóa
    let email = match validate_refresh_token(&state.config.jwt_secret, token) {
        Some(email) => match find_active_by_email(&state.db, &email).await {
            // Thành viên bị khóa không làm mới được token.
            Ok(Some(tk)) => match load_member_context(&state.db, tk.ma_tai_khoan).await {
                Ok(Some(_)) => Some(email),
                _ => None,
            },
            _ => None,
        },
        None => None,
    };
    let new_token =
        email.and_then(|email| generate_access_token(&state.config.jwt_secret, &email).ok());

    match new_token {
        Some(access_token) => Json(json!({
            "success": true,
            "message": "Token refreshed successfully",
            "data": { "accessToken": access_token },
        }))
        .into_response(),
        None => (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "message": "Invalid refresh token", "data": null })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// GET /api/auth/me
// ---------------------------------------------------------------------------
async fn me(State(state): State<AppState>, headers: HeaderMap) -> Response {
    match current_user(&state, &headers).await {
        Ok(tk) => Json(json!({
            "success": true,
            "message": "User info retrieved successfully",
            "data": TaiKhoanDto::from(&tk),
        }))
        .into_response(),
        Err(_) => (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "message": "Unable to retrieve user info", "data": null })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// GET /api/auth/user-info
// ---------------------------------------------------------------------------
async fn user_info(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let raw = headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if !raw.starts_with("Bearer ") {
        return reply(401, "Authorization header must start with 'Bearer '");
    }
    let Some(email) =
        bearer_token(&headers).and_then(|t| validate_access_token(&state.config.jwt_secret, &t))
    else {
        return reply(401, "Token is invalid or expired");
    };

    match find_active_by_email(&state.db, &email).await {
        Ok(Some(tk)) => api(
            200,
            "User information retrieved successfully",
            TaiKhoanDto::from(&tk),
        )
        .into_response(),
        Ok(None) => reply(404, "User not found"),
        Err(e) => reply(401, &format!("Invalid or expired token: {e}")),
    }
}

// ---------------------------------------------------------------------------
// POST /api/auth/request-password-reset
// ---------------------------------------------------------------------------
async fn request_password_reset(
    State(state): State<AppState>,
    JsonBody(body): JsonBody<EmailBody>,
) -> Response {
    let email = body.email.unwrap_or_default();
    match do_request_password_reset(&state, &email).await {
        Ok(true) => reply(200, "Password reset link has been sent to your email"),
        Ok(false) => reply(404, "Email not found"),
        Err(e) => {
            tracing::error!("request-password-reset lỗi: {e}");
            reply(500, "Internal server error")
        }
    }
}

/// `Ok(false)` khi email không tồn tại.
async fn do_request_password_reset(state: &AppState, email: &str) -> AppResult<bool> {
    if find_by_email(&state.db, email).await?.is_none() {
        return Ok(false);
    }

    // Vô hiệu các token cũ của email này
    sqlx::query("UPDATE khoi_phuc_mat_khau SET da_su_dung = 1 WHERE email = ? AND da_su_dung = 0")
        .bind(email)
        .execute(&state.db)
        .await?;

    let token = uuid::Uuid::new_v4().to_string();
    let now = Local::now().naive_local();
    sqlx::query(
        "INSERT INTO khoi_phuc_mat_khau (token, email, het_han_luc, da_su_dung, duoc_tao_luc) \
         VALUES (?, ?, ?, 0, ?)",
    )
    .bind(&token)
    .bind(email)
    .bind(now + Duration::hours(1))
    .bind(now)
    .execute(&state.db)
    .await?;

    let link = format!(
        "{}/reset-password?token={}",
        state.config.frontend_url, token
    );
    let text = format!(
        "Dear User,\n\n\
         You have requested to reset your password. Please click the link below to reset your password:\n\n\
         {link}\n\n\
         This link will expire in 1 hour.\n\n\
         If you did not request this password reset, please ignore this email.\n\n\
         Best regards,\n\
         SoTroOnline Team"
    );
    state
        .mailer
        .send_text(email, "Password Reset Request", text)
        .await
        .map_err(AppError::internal)?;
    Ok(true)
}

async fn find_valid_reset_email(db: &MySqlPool, token: &str) -> AppResult<Option<String>> {
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT email FROM khoi_phuc_mat_khau \
         WHERE token = ? AND da_su_dung = 0 AND het_han_luc > ? LIMIT 1",
    )
    .bind(token)
    .bind(Local::now().naive_local())
    .fetch_optional(db)
    .await?;
    Ok(row.map(|r| r.0))
}

// ---------------------------------------------------------------------------
// GET /api/auth/validate-reset-token?token=
// ---------------------------------------------------------------------------
async fn validate_reset_token(
    State(state): State<AppState>,
    Query(q): Query<TokenQuery>,
) -> Response {
    let token = q.token.unwrap_or_default();
    match find_valid_reset_email(&state.db, &token).await {
        Ok(Some(_)) => reply(200, "Token is valid"),
        Ok(None) => reply(400, "Invalid or expired token"),
        Err(_) => reply(500, "Internal server error"),
    }
}

// ---------------------------------------------------------------------------
// POST /api/auth/reset-password-with-token
// ---------------------------------------------------------------------------
async fn reset_password_with_token(
    State(state): State<AppState>,
    JsonBody(req): JsonBody<ResetPasswordRequest>,
) -> Response {
    match do_reset_password(&state, req).await {
        Ok(()) => reply(200, "Password reset successfully"),
        Err(e) => reply(400, &e.message()),
    }
}

async fn do_reset_password(state: &AppState, req: ResetPasswordRequest) -> AppResult<()> {
    let token = req.token.unwrap_or_default();
    let email = find_valid_reset_email(&state.db, &token)
        .await?
        .ok_or_else(|| AppError::bad_request("Invalid or expired token"))?;
    let new_password = empty_to_none(req.new_password)
        .ok_or_else(|| AppError::bad_request("Mật khẩu mới không được để trống"))?;
    if find_by_email(&state.db, &email).await?.is_none() {
        return Err(AppError::bad_request("Email not found"));
    }

    let hash = hash_password(new_password).await?;
    sqlx::query("UPDATE tai_khoan SET mat_khau = ? WHERE email = ?")
        .bind(&hash)
        .bind(&email)
        .execute(&state.db)
        .await?;
    sqlx::query("UPDATE khoi_phuc_mat_khau SET da_su_dung = 1 WHERE token = ?")
        .bind(&token)
        .execute(&state.db)
        .await?;
    tracing::info!("Password reset successfully for email: {email}");
    Ok(())
}

// ---------------------------------------------------------------------------
// PUT /api/auth/update-user-information
// ---------------------------------------------------------------------------
async fn update_user_information(
    State(state): State<AppState>,
    headers: HeaderMap,
    JsonBody(req): JsonBody<UpdateUserRequest>,
) -> Response {
    // Chỉ được sửa tài khoản của chính mình (xác định qua token, không tin `maTaiKhoan` trong body)
    let Ok(me) = current_user(&state, &headers).await else {
        return reply(401, "Unauthorized - JWT token required");
    };
    if req.ma_tai_khoan.is_some_and(|id| id != me.ma_tai_khoan) {
        return reply(403, "You can only update your own account");
    }
    match do_update_user(&state, me, req).await {
        Ok(()) => reply(200, "Updated information successfully"),
        Err(AppError::Message(status, msg)) if status != StatusCode::INTERNAL_SERVER_ERROR => {
            reply(status.as_u16(), &msg)
        }
        Err(e) => {
            tracing::error!("update-user-information lỗi: {e}");
            reply(500, "Internal server error")
        }
    }
}

async fn do_update_user(state: &AppState, tk: TaiKhoan, req: UpdateUserRequest) -> AppResult<()> {
    // Giống `Date.valueOf(ngaySinh)`: bắt buộc định dạng yyyy-MM-dd
    let ngay_sinh_raw = req.ngay_sinh.unwrap_or_default();
    let head: String = ngay_sinh_raw.trim().chars().take(10).collect();
    let ngay_sinh = NaiveDate::parse_from_str(&head, "%Y-%m-%d")
        .map_err(|_| AppError::bad_request("Ngày sinh không hợp lệ"))?
        .and_hms_opt(0, 0, 0);
    let email = empty_to_none(req.email).unwrap_or(tk.email);

    sqlx::query(
        "UPDATE tai_khoan SET ma_can_cuoc = ?, email = ?, ho_ten = ?, dien_thoai = ?, \
         thuong_tru = ?, ngay_sinh = ? WHERE ma_tai_khoan = ?",
    )
    .bind(empty_to_none(req.ma_can_cuoc))
    .bind(email)
    .bind(req.ho_ten)
    .bind(req.dien_thoai)
    .bind(req.thuong_tru)
    .bind(ngay_sinh)
    .bind(tk.ma_tai_khoan)
    .execute(&state.db)
    .await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// PUT /api/auth/change-password
// ---------------------------------------------------------------------------
enum ChangePwOutcome {
    Done,
    SamePassword,
}

async fn change_password(
    State(state): State<AppState>,
    headers: HeaderMap,
    JsonBody(req): JsonBody<ChangePasswordRequest>,
) -> Response {
    let Ok(me) = current_user(&state, &headers).await else {
        return reply(401, "Unauthorized - JWT token required");
    };
    if req.ma_tai_khoan.is_some_and(|id| id != me.ma_tai_khoan) {
        return reply(403, "You can only change your own password");
    }
    match do_change_password(&state, me, req).await {
        Ok(ChangePwOutcome::Done) => reply(200, "Updated password successfully"),
        Ok(ChangePwOutcome::SamePassword) => {
            reply(409, "New password must be different from old password")
        }
        Err(AppError::Message(status, msg)) if status != StatusCode::INTERNAL_SERVER_ERROR => {
            reply(status.as_u16(), &msg)
        }
        Err(e) => {
            tracing::error!("change-password lỗi: {e}");
            reply(500, "Internal server error")
        }
    }
}

async fn do_change_password(
    state: &AppState,
    tk: TaiKhoan,
    req: ChangePasswordRequest,
) -> AppResult<ChangePwOutcome> {
    let new_password = empty_to_none(req.mat_khau_moi)
        .ok_or_else(|| AppError::bad_request("Mật khẩu mới không được để trống"))?;
    if let Some(old_hash) = tk.mat_khau.clone() {
        if verify_password(new_password.clone(), old_hash).await {
            return Ok(ChangePwOutcome::SamePassword);
        }
    }
    let hash = hash_password(new_password).await?;
    sqlx::query("UPDATE tai_khoan SET mat_khau = ? WHERE ma_tai_khoan = ?")
        .bind(hash)
        .bind(tk.ma_tai_khoan)
        .execute(&state.db)
        .await?;
    Ok(ChangePwOutcome::Done)
}
