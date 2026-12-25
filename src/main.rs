//! SoTroOnline - hệ thống quản lý sổ trọ trực tuyến (bản Rust).
//!
//! Chuyển từ backend Spring Boot (`SoTroOnline_java/backend`), giữ nguyên các endpoint REST
//! để frontend Next.js hiện tại chạy được mà không cần sửa.

mod access;
mod auth;
mod config;
mod error;
mod extract;
mod modules;
mod rbac;
#[cfg(test)]
mod rbac_tests;
mod response;
mod services;
mod state;
mod utils;

use std::{sync::Arc, time::Duration};

use axum::{
    extract::DefaultBodyLimit,
    http::{header, HeaderName, HeaderValue, Method},
    middleware,
    routing::get,
    Json, Router,
};
use serde_json::json;
use sqlx::mysql::MySqlPoolOptions;
use tower_http::{
    cors::{AllowOrigin, CorsLayer},
    trace::TraceLayer,
};
use tracing_subscriber::EnvFilter;

use crate::{config::Config, modules::*, services::email::Mailer, state::AppState};

/// Giới hạn kích thước request (ảnh đồng hồ tối đa 20MB, file Excel).
const MAX_BODY_BYTES: usize = 25 * 1024 * 1024;

fn cors_layer(cfg: &Config) -> CorsLayer {
    let origins: Vec<HeaderValue> = cfg
        .cors_origins
        .iter()
        .filter_map(|o| HeaderValue::from_str(o).ok())
        .collect();
    CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_credentials(true)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::ACCEPT,
            header::CACHE_CONTROL,
            header::CONNECTION,
            HeaderName::from_static("x-requested-with"),
        ])
        .expose_headers([
            header::CONTENT_TYPE,
            header::CACHE_CONTROL,
            header::CONNECTION,
            header::CONTENT_DISPOSITION,
        ])
}

pub fn build_router(state: AppState) -> Router {
    // Mọi route nghiệp vụ đi qua `require_auth`: JWT -> thành viên workspace -> bảng chính sách
    // `rbac::policy::ROUTES` (mặc định từ chối). Route mới PHẢI được khai báo ở bảng đó.
    let protected = Router::new()
        .nest("/api/rooms", phong::router())
        .nest("/api/service", dich_vu::router())
        .nest("/api/tenants", khach_thue::router())
        .nest("/api/hop-dong-phong", hop_dong_phong::router())
        .nest("/api/hop-dong-khach-thue", hop_dong_khach_thue::router())
        .nest("/api/service-using", su_dung_dich_vu::router())
        .nest("/api/invoice", hoa_don::router())
        .nest("/api/receipt", phieu_thu::router())
        .nest("/api/room-pricing", room_pricing::router())
        .nest("/api/v1/voice", voice::router())
        .nest("/api/chatbot", chatbot::router())
        .nest("/api/auth", tai_khoan::protected_router())
        .nest("/api/workspace", workspace::router())
        .merge(doc_dong_ho::router())
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            auth::require_auth,
        ));

    // Allowlist công khai (xem `rbac::policy::PUBLIC_ROUTES`): đăng nhập, đăng ký, khôi phục mật khẩu,
    // nhận lời mời bằng token một lần, OAuth2 và kiểm tra sống.
    let public = Router::new()
        .nest("/api/auth", tai_khoan::public_router())
        .merge(oauth::router())
        .route(
            "/",
            get(|| async { Json(json!({ "app": "so_tro_online", "status": "ok" })) }),
        );

    Router::new()
        .merge(public)
        .merge(protected)
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(cors_layer(&state.config))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn shutdown_signal() {
    if let Err(e) = tokio::signal::ctrl_c().await {
        tracing::error!("Không lắng nghe được tín hiệu dừng: {e}");
    }
    tracing::info!("Đang dừng máy chủ...");
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("so_tro_online=info,tower_http=info")),
        )
        .init();

    let config = Config::from_env()?;

    let db = MySqlPoolOptions::new()
        .max_connections(config.db_max_connections)
        .acquire_timeout(Duration::from_secs(30))
        .connect(&config.database_url)
        .await?;
    tracing::info!("Đã kết nối MySQL");

    // Kiểm tra migration V4, đồng bộ danh mục quyền, tạo workspace cho tài khoản còn thiếu.
    rbac::store::bootstrap(&db).await.map_err(|e| e.message())?;

    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .build()?;

    let state = AppState {
        mailer: Mailer::new(config.mail.as_ref()),
        db,
        http,
        config: Arc::new(config),
    };

    services::scheduler::start(state.clone());

    let addr = format!("{}:{}", state.config.host, state.config.port);
    let app = build_router(state);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("SoTroOnline đang chạy tại http://{addr}");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}
