//! JWT, mã hóa mật khẩu và middleware xác thực.
//!
//! Tương đương `JwtService`, `JwtAuthenticationFilter`, `JwtAuthenticationEntryPoint`
//! và `BCryptPasswordEncoder(12)` của bản Java.

use axum::{
    extract::{Request, State},
    http::{header::AUTHORIZATION, HeaderMap, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use chrono::Utc;
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    error::{AppError, AppResult},
    modules::tai_khoan::{find_by_email, TaiKhoan},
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
}

fn sign(secret: &str, email: &str, ttl: i64, typ: Option<&str>) -> AppResult<String> {
    let now = Utc::now().timestamp();
    let claims = Claims {
        sub: email.to_string(),
        iat: now,
        exp: now + ttl,
        typ: typ.map(str::to_string),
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
    decode::<Claims>(token, &DecodingKey::from_secret(secret.as_bytes()), &validation)
        .ok()
        .map(|d| d.claims)
}

pub fn generate_access_token(secret: &str, email: &str) -> AppResult<String> {
    sign(secret, email, ACCESS_TOKEN_TTL_SECS, None)
}

/// Bản Java tạo refresh token dạng `refresh_<email>_<millis>` (không ký, ai cũng giả mạo được).
/// Bản Rust dùng JWT có ký với `typ = "refresh"`; frontend coi token là chuỗi mờ nên không ảnh hưởng.
pub fn generate_refresh_token(secret: &str, email: &str) -> AppResult<String> {
    sign(secret, email, REFRESH_TOKEN_TTL_SECS, Some("refresh"))
}

/// Trả về email nếu access token hợp lệ và chưa hết hạn.
pub fn validate_access_token(secret: &str, token: &str) -> Option<String> {
    verify(secret, token)
        .filter(|c| c.typ.is_none())
        .map(|c| c.sub)
}

pub fn validate_refresh_token(secret: &str, token: &str) -> Option<String> {
    verify(secret, token)
        .filter(|c| c.typ.as_deref() == Some("refresh"))
        .map(|c| c.sub)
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
/// kiểm tra JWT và tải tài khoản. Lỗi trả về "Invalid token".
pub async fn current_user(state: &AppState, headers: &HeaderMap) -> AppResult<TaiKhoan> {
    let token = bearer_token(headers).ok_or_else(|| AppError::bad_request("Invalid token"))?;
    let email = validate_access_token(&state.config.jwt_secret, &token)
        .ok_or_else(|| AppError::bad_request("Invalid token"))?;
    find_by_email(&state.db, &email)
        .await?
        .ok_or_else(|| AppError::bad_request("Invalid token"))
}

/// Email người dùng đã xác thực, được middleware gắn vào request extensions.
#[derive(Clone, Debug)]
pub struct AuthUser {
    pub email: String,
}

/// Middleware cho các route `/api/**` cần đăng nhập.
pub async fn require_auth(State(state): State<AppState>, mut req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let email = match bearer_token(req.headers())
        .and_then(|t| validate_access_token(&state.config.jwt_secret, &t))
    {
        Some(email) => email,
        None => return unauthorized(&path),
    };

    match find_by_email(&state.db, &email).await {
        Ok(Some(_)) => {
            req.extensions_mut().insert(AuthUser { email });
            next.run(req).await
        }
        Ok(None) => unauthorized(&path),
        Err(e) => e.into_response(), // AppError
    }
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
