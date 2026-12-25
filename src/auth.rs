//! JWT, mã hóa mật khẩu và middleware xác thực.
//!
//! Tương đương `JwtService`, `JwtAuthenticationFilter`, `JwtAuthenticationEntryPoint`
//! và `BCryptPasswordEncoder(12)` của bản Java.

use std::{collections::BTreeSet, sync::Arc};

use axum::{
    async_trait,
    extract::{FromRequestParts, MatchedPath, Request, State},
    http::{header::AUTHORIZATION, request::Parts, HeaderMap, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use chrono::Utc;
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::MySqlPool;

use crate::{
    error::{AppError, AppResult},
    modules::tai_khoan::{find_active_by_id, find_all_active_by_email, TaiKhoan},
    rbac::{guard::RoleKind, policy, store},
    state::AppState,
};

/// Access token hết hạn sau 24 giờ (giống bản Java).
const ACCESS_TOKEN_TTL_SECS: i64 = 86_400;
/// Refresh token hết hạn sau 7 ngày.
const REFRESH_TOKEN_TTL_SECS: i64 = 7 * 86_400;
const BCRYPT_COST: u32 = 12;

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub iat: i64,
    pub exp: i64,
    /// `None` = access token, `Some("refresh")` = refresh token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typ: Option<String>,
    /// Mã tài khoản. Một email có thể có nhiều tài khoản (chủ trọ + nhân viên ở nhiều workspace)
    /// nên token phải chỉ rõ tài khoản. Token cũ không có trường này.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aid: Option<i32>,
}

/// Chủ thể của token: email và (nếu có) mã tài khoản.
#[derive(Debug, Clone)]
pub struct TokenSubject {
    pub email: String,
    pub account_id: Option<i32>,
}

fn sign(
    secret: &str,
    account_id: Option<i32>,
    email: &str,
    ttl: i64,
    typ: Option<&str>,
) -> AppResult<String> {
    let now = Utc::now().timestamp();
    let claims = Claims {
        sub: email.to_string(),
        iat: now,
        exp: now + ttl,
        typ: typ.map(str::to_string),
        aid: account_id,
    };
    encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|e| AppError::internal(format!("Không tạo được JWT: {e}")))
}

fn verify(secret: &str, token: &str) -> Option<Claims> {
    let mut validation = Validation::new(Algorithm::HS256);
    validation.leeway = 0;
    decode::<Claims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &validation,
    )
    .ok()
    .map(|d| d.claims)
}

/// Access token chỉ có email (không có mã tài khoản). Chỉ dùng trong test để giả lập token cũ.
#[allow(dead_code)]
pub fn generate_access_token(secret: &str, email: &str) -> AppResult<String> {
    sign(secret, None, email, ACCESS_TOKEN_TTL_SECS, None)
}

/// Refresh token chỉ có email. Chỉ dùng trong test.
#[allow(dead_code)]
pub fn generate_refresh_token(secret: &str, email: &str) -> AppResult<String> {
    sign(secret, None, email, REFRESH_TOKEN_TTL_SECS, Some("refresh"))
}

/// Access token gắn với một tài khoản cụ thể.
pub fn generate_access_token_for(secret: &str, account_id: i32, email: &str) -> AppResult<String> {
    sign(secret, Some(account_id), email, ACCESS_TOKEN_TTL_SECS, None)
}

/// Bản Java tạo refresh token dạng `refresh_<email>_<millis>` (không ký, ai cũng giả mạo được).
/// Bản Rust dùng JWT có ký với `typ = "refresh"`; frontend coi token là chuỗi mờ nên không ảnh hưởng.
pub fn generate_refresh_token_for(secret: &str, account_id: i32, email: &str) -> AppResult<String> {
    sign(
        secret,
        Some(account_id),
        email,
        REFRESH_TOKEN_TTL_SECS,
        Some("refresh"),
    )
}

fn subject(c: Claims) -> TokenSubject {
    TokenSubject {
        email: c.sub,
        account_id: c.aid,
    }
}

/// Chủ thể nếu access token hợp lệ và chưa hết hạn.
pub fn validate_access_token(secret: &str, token: &str) -> Option<TokenSubject> {
    verify(secret, token)
        .filter(|c| c.typ.is_none())
        .map(subject)
}

pub fn validate_refresh_token(secret: &str, token: &str) -> Option<TokenSubject> {
    verify(secret, token)
        .filter(|c| c.typ.as_deref() == Some("refresh"))
        .map(subject)
}

/// Tài khoản đang hoạt động ứng với token.
/// - Token có mã tài khoản: tải theo mã và kiểm tra email khớp (đổi email làm token cũ mất hiệu lực).
/// - Token cũ chỉ có email: chỉ chấp nhận khi email có đúng một tài khoản đang hoạt động,
///   tránh chọn nhầm tài khoản khi email dùng chung.
pub async fn resolve_account(db: &MySqlPool, sub: &TokenSubject) -> AppResult<Option<TaiKhoan>> {
    match sub.account_id {
        Some(id) => Ok(find_active_by_id(db, id)
            .await?
            .filter(|tk| tk.email == sub.email)),
        None => {
            let mut all = find_all_active_by_email(db, &sub.email).await?;
            Ok(if all.len() == 1 { all.pop() } else { None })
        }
    }
}

/// Lấy chuỗi token sau tiền tố `Bearer `.
pub fn bearer_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|t| t.trim().to_string())
}

/// Tương đương `TaiKhoanService.getCurrentUserInfo(token)`: đọc header Authorization,
/// kiểm tra JWT và tải tài khoản **đang hoạt động**. Lỗi trả về "Invalid token".
pub async fn current_user(state: &AppState, headers: &HeaderMap) -> AppResult<TaiKhoan> {
    let token = bearer_token(headers).ok_or_else(|| AppError::bad_request("Invalid token"))?;
    let sub = validate_access_token(&state.config.jwt_secret, &token)
        .ok_or_else(|| AppError::bad_request("Invalid token"))?;
    resolve_account(&state.db, &sub)
        .await?
        .ok_or_else(|| AppError::bad_request("Invalid token"))
}

/// Người dùng đã xác thực, được middleware `require_auth` gắn vào request extensions.
/// Dùng làm extractor trong handler: `user: AuthUser`.
///
/// Ba loại id KHÔNG được dùng thay nhau:
/// - `actor_id`: tài khoản đang thao tác (nhật ký, "người tạo", chống tự nâng quyền).
/// - `workspace_id`: workspace của actor (bảng RBAC, nhật ký kiểm toán).
/// - `legacy_owner_id`: giá trị `ma_quan_ly` / `ma_nguoi_quan_ly` của dữ liệu nghiệp vụ cũ.
///   Mọi truy vấn dữ liệu hiện có phải lọc bằng giá trị này, không dùng `actor_id`.
///
/// Cả ba suy ra từ CSDL theo tài khoản trong JWT, không bao giờ từ query/body/header do client gửi.
#[derive(Clone, Debug)]
pub struct AuthUser {
    pub actor_id: i32,
    #[allow(dead_code)]
    pub email: String,
    pub member_id: i32,
    pub workspace_id: i32,
    pub legacy_owner_id: i32,
    #[allow(dead_code)]
    pub role_id: i32,
    pub role_name: String,
    pub is_owner: bool,
    pub permissions: Arc<BTreeSet<String>>,
}

impl AuthUser {
    pub fn has(&self, permission: &str) -> bool {
        self.permissions.contains(permission)
    }

    /// Kiểm tra thêm trong handler khi một thao tác cần quyền phụ ngoài quyền của route.
    #[allow(dead_code)]
    pub fn require(&self, permission: &str) -> AppResult<()> {
        if self.has(permission) {
            Ok(())
        } else {
            Err(AppError::forbidden(
                "Bạn không có quyền thực hiện thao tác này",
            ))
        }
    }
}

#[async_trait]
impl<S: Send + Sync> FromRequestParts<S> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<AuthUser>()
            .cloned()
            .ok_or_else(|| AppError::unauthorized("Unauthorized - JWT token required"))
    }
}

/// Middleware cho các route cần đăng nhập. Thứ tự kiểm tra (mỗi bước từ chối là dừng):
/// 1. JWT hợp lệ và tài khoản còn hoạt động -> 401.
/// 2. Là thành viên đang hoạt động của một workspace đang hoạt động, có vai trò -> 403.
/// 3. Route có trong bảng chính sách (mặc định từ chối) và người dùng có đủ quyền -> 403.
///
/// Quyền được nạp từ CSDL ở mỗi request nên thu hồi quyền có hiệu lực ngay.
pub async fn require_auth(State(state): State<AppState>, mut req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let sub = match bearer_token(req.headers())
        .and_then(|t| validate_access_token(&state.config.jwt_secret, &t))
    {
        Some(sub) => sub,
        None => return unauthorized(&path),
    };

    let tk = match resolve_account(&state.db, &sub).await {
        Ok(Some(tk)) => tk,
        Ok(None) => return unauthorized(&path),
        Err(e) => return e.into_response(),
    };

    let ctx = match store::load_member_context(&state.db, tk.ma_tai_khoan).await {
        Ok(Some(ctx)) => ctx,
        Ok(None) => {
            return forbidden(
                &path,
                "NO_WORKSPACE_ACCESS",
                "Tài khoản không còn quyền truy cập workspace",
            )
        }
        Err(e) => return e.into_response(),
    };
    let is_owner = ctx.role_kind == RoleKind::Owner;

    let matched = req
        .extensions()
        .get::<MatchedPath>()
        .map(|m| m.as_str().to_string());
    let access = matched
        .as_deref()
        .and_then(|p| policy::lookup(req.method(), p));
    let allowed = match access {
        None => {
            // Route chưa khai báo trong bảng chính sách: từ chối, kể cả chủ workspace.
            tracing::error!(
                "Route chưa khai báo quyền: {} {:?}",
                req.method(),
                matched.as_deref().unwrap_or(&path)
            );
            return forbidden(
                &path,
                "ROUTE_NOT_MAPPED",
                "Route chưa được cấp quyền truy cập",
            );
        }
        Some(policy::Access::Authenticated) => true,
        Some(policy::Access::Owner) => is_owner,
        Some(policy::Access::Permissions(required)) => {
            required.iter().all(|p| ctx.permissions.contains(*p))
        }
    };
    if !allowed {
        return forbidden(
            &path,
            "FORBIDDEN",
            "Bạn không có quyền thực hiện thao tác này",
        );
    }

    req.extensions_mut().insert(AuthUser {
        actor_id: tk.ma_tai_khoan,
        email: tk.email,
        member_id: ctx.member_id,
        workspace_id: ctx.workspace_id,
        legacy_owner_id: ctx.legacy_owner_id,
        role_id: ctx.role_id,
        role_name: ctx.role_name,
        is_owner,
        permissions: Arc::new(ctx.permissions),
    });
    next.run(req).await
}

fn forbidden(path: &str, code: &str, message: &str) -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(json!({
            "success": false,
            "status": 403,
            "code": code,
            "message": message,
            "data": null,
            "path": path,
            "timestamp": Utc::now().timestamp_millis(),
        })),
    )
        .into_response()
}

fn unauthorized(path: &str) -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({
            "success": false,
            "status": 401,
            "message": "Unauthorized - JWT token required",
            "path": path,
            "timestamp": Utc::now().timestamp_millis(),
        })),
    )
        .into_response()
}

/// BCrypt (cost 12) chạy trên thread pool riêng vì tốn CPU.
pub async fn hash_password(password: String) -> AppResult<String> {
    tokio::task::spawn_blocking(move || bcrypt::hash(password, BCRYPT_COST))
        .await
        .map_err(|e| AppError::internal(e.to_string()))?
        .map_err(|e| AppError::internal(format!("Không mã hóa được mật khẩu: {e}")))
}

pub async fn verify_password(password: String, hash: String) -> bool {
    tokio::task::spawn_blocking(move || bcrypt::verify(password, &hash).unwrap_or(false))
        .await
        .unwrap_or(false)
}
