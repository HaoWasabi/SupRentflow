//! Đăng nhập Google OAuth2 (thay cho Spring `oauth2Login`, `CustomOidcUserService`,
//! `OAuth2SuccessHandler`).
//!
//! - `GET /oauth2/authorization/google`  -> chuyển hướng sang Google
//! - `GET /login/oauth2/code/google`     -> Google gọi lại, tạo tài khoản nếu chưa có,
//!   rồi chuyển hướng về `FRONTEND_URL/auth/callback?accessToken=...&refreshToken=...`

use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, HeaderValue},
    response::{IntoResponse, Redirect, Response},
    routing::get,
    Router,
};
use rand::{distributions::Alphanumeric, Rng};
use serde::Deserialize;

use crate::{
    config::GoogleOAuthConfig,
    error::{AppError, AppResult},
    modules::tai_khoan::{
        build_login_response, find_by_id, find_owner_accounts, insert_tai_khoan, NewTaiKhoan,
    },
    state::AppState,
};

const STATE_COOKIE: &str = "oauth_state";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/oauth2/authorization/google", get(authorize))
        .route("/login/oauth2/code/google", get(callback))
}

fn login_error_redirect(state: &AppState) -> Response {
    Redirect::to(&format!(
        "{}/login-page?error=oauth2_failed",
        state.config.frontend_url
    ))
    .into_response()
}

async fn authorize(State(state): State<AppState>) -> Response {
    let Some(google) = state.config.google.as_ref() else {
        tracing::error!("Chưa cấu hình GOOGLE_CLIENT_ID / GOOGLE_CLIENT_SECRET");
        return login_error_redirect(&state);
    };

    let csrf: String = rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(32)
        .map(char::from)
        .collect();

    let url = match reqwest::Url::parse_with_params(
        "https://accounts.google.com/o/oauth2/v2/auth",
        &[
            ("client_id", google.client_id.as_str()),
            ("redirect_uri", google.redirect_uri.as_str()),
            ("response_type", "code"),
            ("scope", "openid email profile"),
            ("state", csrf.as_str()),
        ],
    ) {
        Ok(url) => url,
        Err(e) => {
            tracing::error!("Không tạo được URL Google OAuth: {e}");
            return login_error_redirect(&state);
        }
    };

    let mut resp = Redirect::to(url.as_str()).into_response();
    let cookie = format!("{STATE_COOKIE}={csrf}; Path=/; HttpOnly; SameSite=Lax; Max-Age=600");
    if let Ok(v) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, v);
    }
    resp
}

#[derive(Deserialize)]
pub struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

fn read_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| {
            let (k, v) = pair.trim().split_once('=')?;
            (k == name).then(|| v.to_string())
        })
        .next()
}

async fn callback(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<CallbackQuery>,
) -> Response {
    if let Some(err) = q.error {
        tracing::warn!("Google OAuth trả lỗi: {err}");
        return login_error_redirect(&state);
    }
    let expected = read_cookie(&headers, STATE_COOKIE);
    if expected.is_none() || expected != q.state {
        tracing::warn!("OAuth state không khớp");
        return login_error_redirect(&state);
    }
    let (Some(google), Some(code)) = (state.config.google.clone(), q.code) else {
        return login_error_redirect(&state);
    };

    match finish_login(&state, &google, &code).await {
        Ok(url) => {
            let mut resp = Redirect::to(&url).into_response();
            let clear = format!("{STATE_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0");
            if let Ok(v) = HeaderValue::from_str(&clear) {
                resp.headers_mut().insert(header::SET_COOKIE, v);
            }
            resp
        }
        Err(e) => {
            tracing::error!("OAuth2 lỗi: {e}");
            login_error_redirect(&state)
        }
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
}

#[derive(Deserialize)]
struct UserInfo {
    email: Option<String>,
    name: Option<String>,
}

async fn finish_login(
    state: &AppState,
    google: &GoogleOAuthConfig,
    code: &str,
) -> AppResult<String> {
    let token: TokenResponse = state
        .http
        .post("https://oauth2.googleapis.com/token")
        .form(&[
            ("code", code),
            ("client_id", google.client_id.as_str()),
            ("client_secret", google.client_secret.as_str()),
            ("redirect_uri", google.redirect_uri.as_str()),
            ("grant_type", "authorization_code"),
        ])
        .send()
        .await
        .map_err(|e| AppError::internal(e.to_string()))?
        .error_for_status()
        .map_err(|e| AppError::internal(e.to_string()))?
        .json()
        .await
        .map_err(|e| AppError::internal(e.to_string()))?;

    let info: UserInfo = state
        .http
        .get("https://openidconnect.googleapis.com/v1/userinfo")
        .bearer_auth(&token.access_token)
        .send()
        .await
        .map_err(|e| AppError::internal(e.to_string()))?
        .error_for_status()
        .map_err(|e| AppError::internal(e.to_string()))?
        .json()
        .await
        .map_err(|e| AppError::internal(e.to_string()))?;

    let email = info
        .email
        .filter(|e| !e.is_empty())
        .ok_or_else(|| AppError::internal("Google không trả về email"))?;
    let name = info.name.unwrap_or_default();
    tracing::info!("OAuth2 đăng nhập: {email}");

    // Đăng nhập Google luôn vào tài khoản Chủ trọ của email (tài khoản nhân viên dùng form đăng nhập).
    let tk = match find_owner_accounts(&state.db, &email).await?.into_iter().next() {
        Some(tk) => tk,
        None => {
            let ho_ten = if name.is_empty() {
                email.split('@').next().unwrap_or(&email).to_string()
            } else {
                name.clone()
            };
            // Không đặt CCCD giả vì cột `ma_can_cuoc` là UNIQUE (bản Java bị lỗi ở tài khoản Google thứ hai).
            let id = insert_tai_khoan(
                &state.db,
                NewTaiKhoan {
                    email: &email,
                    ma_can_cuoc: None,
                    ho_ten: Some(&ho_ten),
                    dien_thoai: Some("000000000"),
                    thuong_tru: None,
                    ngay_sinh: None,
                    mat_khau_hash: None,
                    trang_thai: "hoatDong",
                },
            )
            .await?;
            find_by_id(&state.db, id)
                .await?
                .ok_or_else(|| AppError::internal("Không tạo được tài khoản OAuth2"))?
        }
    };

    let login = build_login_response(state, &tk)?;
    Ok(format!(
        "{}/auth/callback?accessToken={}&refreshToken={}&email={}&name={}",
        state.config.frontend_url,
        urlencoding::encode(&login.access_token),
        urlencoding::encode(&login.refresh_token),
        urlencoding::encode(&email),
        urlencoding::encode(&name),
    ))
}
