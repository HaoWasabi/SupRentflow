//! Kiểm thử RBAC ở mức HTTP (router thật + middleware thật).
//!
//! - `routing_*`: không cần CSDL (pool lazy trỏ tới cổng đóng); kiểm tra route public/protected
//!   và mọi mục trong bảng chính sách đều khớp một route thật nằm sau `require_auth`.
//! - `db_*`: cần MySQL. Bị `#[ignore]`; chạy bằng
//!   `RBAC_TEST_DATABASE_URL=mysql://root:root@localhost:3306/so_tro_online_rbac_test cargo test -- --ignored`.
//!   Tên CSDL BẮT BUỘC kết thúc bằng `_test`: test xóa và nạp lại toàn bộ dữ liệu demo trong CSDL đó.

use std::{sync::Arc, time::Duration};

use axum::{
    body::{to_bytes, Body},
    http::{header, Method, Request, StatusCode},
    Router,
};
use rust_decimal::Decimal;
use serde_json::{json, Value};
use sqlx::{mysql::MySqlPoolOptions, MySqlPool};
use tower::ServiceExt;

use crate::{
    auth::generate_access_token,
    config::Config,
    rbac::policy::{PUBLIC_ROUTES, ROUTES},
    services::email::Mailer,
    state::AppState,
};

const SECRET: &str = "test-secret-0123456789-abcdefghijklmnopqrstuvwxyz";

fn test_config(database_url: &str) -> Config {
    Config {
        host: "127.0.0.1".into(),
        port: 0,
        database_url: database_url.into(),
        db_max_connections: 5,
        jwt_secret: SECRET.into(),
        frontend_url: "http://localhost:3000".into(),
        cors_origins: vec!["http://localhost:3000".into()],
        mail: None,
        openai_api_key: None,
        openai_base_url: "http://127.0.0.1:1".into(),
        openai_model: "none".into(),
        gemini_api_key: None,
        twilio: None,
        google: None,
        pdf_font_path: None,
        cloudinary: None,
        auto_invoice_enabled: false,
        pricing_min_comparables: 3,
        pricing_hold_threshold_percent: Decimal::from(5),
    }
}

fn app_with_pool(db: MySqlPool, url: &str) -> Router {
    crate::build_router(AppState {
        db,
        config: Arc::new(test_config(url)),
        http: reqwest::Client::new(),
        mailer: Mailer::new(None),
    })
}

fn concrete(path: &str) -> String {
    path.split('/')
        .map(|seg| if seg.starts_with(':') { "1" } else { seg })
        .collect::<Vec<_>>()
        .join("/")
}

async fn send(
    app: &Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        req = req.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    let req = match body {
        Some(b) => req
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(b.to_string())),
        None => req.body(Body::empty()),
    }
    .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), 50 * 1024 * 1024).await.unwrap();
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

// ============================================================================
// Không cần CSDL
// ============================================================================

fn offline_app() -> Router {
    let url = "mysql://nobody:none@127.0.0.1:1/none";
    let pool = MySqlPoolOptions::new()
        .acquire_timeout(Duration::from_millis(300))
        .connect_lazy(url)
        .unwrap();
    app_with_pool(pool, url)
}

/// Mọi route trong bảng chính sách phải tồn tại và nằm sau `require_auth` (không token -> 401).
/// Route không tồn tại trả 404 và method sai trả 405, nên test bắt được lỗi gõ sai đường dẫn.
#[tokio::test]
async fn routing_every_policy_entry_is_a_real_protected_route() {
    let app = offline_app();
    for (method, path, _) in ROUTES {
        let m = Method::from_bytes(method.as_bytes()).unwrap();
        let (status, body) = send(&app, m, &concrete(path), None, None).await;
        assert_eq!(
            status,
            StatusCode::UNAUTHORIZED,
            "{method} {path} phải tồn tại và yêu cầu đăng nhập (body: {body})"
        );
    }
}

/// Token không hợp lệ cũng bị từ chối trước khi chạm CSDL.
#[tokio::test]
async fn routing_invalid_token_is_rejected() {
    let app = offline_app();
    let (status, _) = send(&app, Method::GET, "/api/rooms/all", Some("not-a-jwt"), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // Refresh token không dùng được như access token.
    let refresh = crate::auth::generate_refresh_token(SECRET, "chutro.demo@sotro.vn").unwrap();
    let (status, _) = send(&app, Method::GET, "/api/rooms/all", Some(&refresh), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

/// Route public không đi qua `require_auth`.
#[tokio::test]
async fn routing_public_allowlist_does_not_require_token() {
    let app = offline_app();
    for (method, path) in PUBLIC_ROUTES {
        let m = Method::from_bytes(method.as_bytes()).unwrap();
        let (status, body) = send(&app, m, path, None, None).await;
        assert_ne!(
            status,
            StatusCode::NOT_FOUND,
            "{method} {path} không tồn tại"
        );
        assert_ne!(
            status,
            StatusCode::METHOD_NOT_ALLOWED,
            "{method} {path} sai method"
        );
        assert!(
            body.get("path").is_none() || status != StatusCode::UNAUTHORIZED,
            "{method} {path} bị middleware xác thực chặn"
        );
    }
}

/// Route trước đây công khai (chatbot) nay phải đăng nhập.
#[tokio::test]
async fn routing_chatbot_and_admin_routes_are_protected() {
    let app = offline_app();
    for uri in [
        "/api/chatbot/chat?message=hi",
        "/api/workspace/roles",
        "/api/auth/me",
    ] {
        let (status, _) = send(&app, Method::GET, uri, None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri}");
    }
}

// ============================================================================
// Cần MySQL
// ============================================================================

async fn setup_db() -> (MySqlPool, String) {
    let url = std::env::var("RBAC_TEST_DATABASE_URL")
        .expect("Đặt RBAC_TEST_DATABASE_URL trỏ tới CSDL kiểm thử có tên kết thúc bằng _test");
    // Tạo CSDL kiểm thử nếu chưa có (chỉ khi tên kết thúc bằng _test).
    let (server, name) = url
        .split('?')
        .next()
        .unwrap()
        .rsplit_once('/')
        .expect("URL phải có tên CSDL");
    assert!(
        name.ends_with("_test") && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
        "Tên CSDL kiểm thử phải kết thúc bằng _test"
    );
    let admin = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(server)
        .await
        .expect("kết nối máy chủ MySQL");
    sqlx::raw_sql(&format!(
        "CREATE DATABASE IF NOT EXISTS `{name}` CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_ai_ci"
    ))
    .execute(&admin)
    .await
    .unwrap();
    admin.close().await;

    let pool = MySqlPoolOptions::new()
        .max_connections(5)
        .connect(&url)
        .await
        .expect("kết nối CSDL kiểm thử");
    let db_name: Option<String> = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let db_name = db_name.unwrap_or_default();
    assert!(
        db_name.ends_with("_test"),
        "Từ chối chạy trên CSDL '{db_name}': tên phải kết thúc bằng _test"
    );

    // Nạp dữ liệu demo (bỏ câu CREATE DATABASE để không đụng CSDL khác).
    let mut demo = include_str!("../migrations/database.sql").replace("\r\n", "\n");
    let start = demo
        .find("CREATE DATABASE")
        .expect("database.sql có CREATE DATABASE");
    let end = start + demo[start..].find(';').unwrap() + 1;
    demo.replace_range(start..end, "");
    sqlx::raw_sql(&demo)
        .execute(&pool)
        .await
        .expect("nạp database.sql");
    (pool, url)
}

async fn run_v4(pool: &MySqlPool) {
    sqlx::raw_sql(include_str!("../migrations/v4_workspace_rbac.sql"))
        .execute(pool)
        .await
        .expect("chạy v4_workspace_rbac.sql");
}

async fn count(pool: &MySqlPool, sql: &str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

fn token(email: &str) -> String {
    generate_access_token(SECRET, email).unwrap()
}

fn data_len(v: &Value) -> usize {
    v["data"].as_array().map(Vec::len).unwrap_or(0)
}

fn all_rooms_owned_by(v: &Value, owner: i64) -> bool {
    v["data"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["maQuanLy"].as_i64() == Some(owner))
}

async fn role_id(pool: &MySqlPool, ws_owner_legacy: i32, template: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT CAST(r.ma_vai_tro AS SIGNED) FROM vai_tro r \
         JOIN khong_gian_lam_viec w ON w.ma_khong_gian = r.ma_khong_gian \
         WHERE w.ma_chu_so_huu_cu = ? AND r.ma_mau = ?",
    )
    .bind(ws_owner_legacy)
    .bind(template)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Một kịch bản dài chạy tuần tự trên cùng CSDL (các bước phụ thuộc trạng thái của nhau).
#[tokio::test]
#[ignore = "cần MySQL: đặt RBAC_TEST_DATABASE_URL (tên CSDL kết thúc bằng _test)"]
async fn db_workspace_rbac_end_to_end() {
    let (pool, url) = setup_db().await;

    // ---------------- Migration: backfill + idempotent ----------------
    run_v4(&pool).await;
    let snapshot = |p: MySqlPool| async move {
        (
            count(&p, "SELECT COUNT(*) FROM khong_gian_lam_viec").await,
            count(&p, "SELECT COUNT(*) FROM thanh_vien_khong_gian").await,
            count(&p, "SELECT COUNT(*) FROM vai_tro").await,
            count(&p, "SELECT COUNT(*) FROM vai_tro_quyen").await,
            count(&p, "SELECT COUNT(*) FROM thanh_vien_vai_tro").await,
            count(&p, "SELECT COUNT(*) FROM quyen").await,
        )
    };
    let first = snapshot(pool.clone()).await;
    let per_ws_perms: i64 = crate::rbac::catalog::ROLE_TEMPLATES
        .iter()
        .map(|t| t.permissions.len() as i64)
        .sum();
    assert_eq!(
        first,
        (3, 3, 15, per_ws_perms * 3, 3, 40),
        "kết quả backfill"
    );
    run_v4(&pool).await;
    assert_eq!(
        snapshot(pool.clone()).await,
        first,
        "chạy lại migration không được thêm dòng"
    );
    // Dữ liệu nghiệp vụ không đổi
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM phong").await, 10);
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM hoa_don").await, 13);
    // legacy_owner_id = mã tài khoản cũ; tài khoản đã xóa có thành viên bị khóa
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM khong_gian_lam_viec WHERE ma_chu_so_huu_cu = ma_chu_so_huu"
        )
        .await,
        3
    );
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM thanh_vien_khong_gian m JOIN tai_khoan tk USING (ma_tai_khoan) \
             WHERE tk.email = 'taikhoan.daxoa@sotro.vn' AND m.trang_thai = 'biKhoa'"
        )
        .await,
        1
    );

    crate::rbac::store::bootstrap(&pool).await.unwrap();
    assert_eq!(
        snapshot(pool.clone()).await,
        first,
        "bootstrap không tạo trùng"
    );

    let app = app_with_pool(pool.clone(), &url);
    let a = token("chutro.demo@sotro.vn");
    let b = token("chutro2.demo@sotro.vn");

    // ---------------- Hai chủ trọ hiện hữu đọc đúng dữ liệu ----------------
    let (st, v) = send(&app, Method::GET, "/api/rooms/all", Some(&a), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(data_len(&v), 8);
    assert!(all_rooms_owned_by(&v, 1));
    let (st, v) = send(&app, Method::GET, "/api/rooms/all", Some(&b), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(data_len(&v), 2);
    assert!(all_rooms_owned_by(&v, 2));
    let (_, v) = send(&app, Method::GET, "/api/invoice/all", Some(&a), None).await;
    assert_eq!(data_len(&v), 11);
    let (_, v) = send(&app, Method::GET, "/api/invoice/all", Some(&b), None).await;
    assert_eq!(data_len(&v), 2);
    let (st, v) = send(&app, Method::GET, "/api/workspace/me", Some(&a), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(v["data"]["role"]["isOwner"], json!(true));
    assert_eq!(v["data"]["permissions"].as_array().unwrap().len(), 40);

    // Tài khoản đã xóa vẫn bị từ chối
    let deleted = token("taikhoan.daxoa@sotro.vn");
    let (st, _) = send(&app, Method::GET, "/api/rooms/all", Some(&deleted), None).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);

    // ---------------- Cô lập workspace: B không chạm được dữ liệu của A ----------------
    for uri in [
        "/api/rooms/1",
        "/api/rooms/active/1",
        "/api/rooms/1/images",
        "/api/tenants/1",
        "/api/hop-dong-phong/1",
        "/api/hop-dong-phong/1/print",
        "/api/hop-dong-phong/1/debts",
        "/api/invoice/1",
        "/api/invoice/print/1",
        "/api/invoice/contract/1",
        "/api/receipt/1",
        "/api/receipt/print/1",
        "/api/receipt/invoice/1",
        "/api/receipt/guest/1",
        "/api/service/1",
        "/api/service-using/1",
        "/api/service-using/room/1",
        "/api/room-pricing/rooms/1/history",
    ] {
        let (foreign, fv) = send(&app, Method::GET, uri, Some(&b), None).await;
        let missing_uri = uri.replacen("/1", "/99999", 1);
        let (missing, _) = send(&app, Method::GET, &missing_uri, Some(&b), None).await;
        assert_eq!(foreign, StatusCode::NOT_FOUND, "B đọc {uri}: {fv}");
        assert_eq!(
            foreign, missing,
            "{uri}: tài nguyên khác workspace phải trả giống không tồn tại"
        );
        assert!(
            !fv.to_string().contains("Nguyễn Văn Chủ"),
            "{uri} lộ dữ liệu"
        );
    }
    // Query param / path chứa mã chủ trọ khác
    let (st, _) = send(
        &app,
        Method::GET,
        "/api/service-using/manager/1",
        Some(&b),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, v) = send(
        &app,
        Method::GET,
        "/api/tenants?managerId=1",
        Some(&b),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(v["data"]["content"]
        .as_array()
        .unwrap()
        .iter()
        .all(|t| t["maNguoiQuanLy"].as_i64() == Some(2)));
    let (_, v) = send(
        &app,
        Method::GET,
        "/api/invoice/date?thang=12&nam=2026",
        Some(&b),
        None,
    )
    .await;
    assert!(v["data"]
        .as_array()
        .unwrap()
        .iter()
        .all(|i| i["maHopDongPhong"] == json!(6)));
    // Ghi: B hủy hóa đơn / sửa phòng / thu tiền của A -> 404, dữ liệu không đổi
    let before = count(
        &pool,
        "SELECT COUNT(*) FROM hoa_don WHERE trang_thai = 'DA_XOA'",
    )
    .await;
    let (st, _) = send(&app, Method::DELETE, "/api/invoice/7", Some(&b), None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, _) = send(
        &app,
        Method::POST,
        "/api/receipt",
        Some(&b),
        Some(json!({ "maHoaDon": 3, "maKhachHang": 1, "soTienThu": 1000 })),
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, _) = send(
        &app,
        Method::POST,
        "/api/receipt/debt-collection",
        Some(&b),
        Some(json!({ "maHopDongPhong": 1, "soTienThu": 1000 })),
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, _) = send(
        &app,
        Method::POST,
        "/api/room-pricing/rooms/analyze-many",
        Some(&b),
        Some(json!({ "roomIds": [9, 1] })),
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM hoa_don WHERE trang_thai = 'DA_XOA'"
        )
        .await,
        before
    );
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM phieu_thu").await, 13);
    // Tác vụ bảo trì chỉ chạy trong workspace của người gọi
    let (st, _) = send(
        &app,
        Method::POST,
        "/api/hop-dong-phong/sync-room-status",
        Some(&b),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    // Body cố gán dữ liệu sang chủ trọ khác bị bỏ qua
    let (st, v) = send(
        &app,
        Method::POST,
        "/api/rooms",
        Some(&b),
        Some(json!({ "tenPhong": "B-NEW", "maQuanLy": 1, "trangThai": "phongTrong" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(v["data"]["maQuanLy"], json!(2));
    // Role id / member id của workspace khác
    let a_readonly = role_id(&pool, 1, "READ_ONLY").await;
    let (st, _) = send(
        &app,
        Method::GET,
        &format!("/api/workspace/roles/{a_readonly}"),
        Some(&b),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, _) = send(
        &app,
        Method::POST,
        "/api/workspace/invitations",
        Some(&b),
        Some(json!({ "email": "x@x.vn", "roleId": a_readonly })),
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    // ---------------- Mời thành viên (token một lần, không tin workspace/role từ client) ----------------
    let (st, v) = send(
        &app,
        Method::POST,
        "/api/workspace/invitations",
        Some(&a),
        Some(json!({ "email": "Staff@Example.com", "roleId": a_readonly })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{v}");
    let invite_url = v["data"]["inviteUrl"].as_str().unwrap().to_string();
    let invite_token = invite_url.split("#token=").nth(1).unwrap().to_string();
    let stored: String = sqlx::query_scalar("SELECT token_hash FROM loi_moi_khong_gian LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_ne!(stored, invite_token, "CSDL chỉ lưu bản băm");
    let (_, v) = send(
        &app,
        Method::GET,
        "/api/workspace/invitations",
        Some(&a),
        None,
    )
    .await;
    assert!(!v.to_string().contains(&invite_token) && !v.to_string().contains(&stored));

    let (st, _) = send(
        &app,
        Method::POST,
        "/api/auth/accept-invitation",
        None,
        Some(json!({ "token": "sai-token", "matKhau": "Staff@12345" })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let b_owner_role = role_id(&pool, 2, "OWNER").await;
    let (st, v) = send(
        &app,
        Method::POST,
        "/api/auth/accept-invitation",
        None,
        Some(json!({
            "token": invite_token, "matKhau": "Staff@12345", "hoTen": "Nhân viên A",
            "workspaceId": 2, "roleId": b_owner_role, "email": "evil@x.vn"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{v}");
    assert_eq!(v["data"]["email"], json!("staff@example.com"));
    let (st, _) = send(
        &app,
        Method::POST,
        "/api/auth/accept-invitation",
        None,
        Some(json!({ "token": invite_token, "matKhau": "Staff@12345" })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "token chỉ dùng một lần");

    // Đăng nhập thật bằng mật khẩu
    let (st, v) = send(
        &app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({ "email": "staff@example.com", "password": "Staff@12345" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let staff = v["data"]["accessToken"].as_str().unwrap().to_string();
    let (_, me) = send(&app, Method::GET, "/api/workspace/me", Some(&staff), None).await;
    let staff_member = me["data"]["member"]["id"].as_i64().unwrap();
    assert_eq!(me["data"]["role"]["isOwner"], json!(false));

    // ---------------- Read-only: đọc dữ liệu của A, mọi thao tác ghi bị từ chối ----------------
    let (st, v) = send(&app, Method::GET, "/api/rooms/all", Some(&staff), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        data_len(&v),
        8,
        "nhân viên đọc dữ liệu theo legacy_owner_id của workspace"
    );
    assert!(all_rooms_owned_by(&v, 1));
    let rooms_before = count(&pool, "SELECT COUNT(*) FROM phong").await;
    for (m, uri, body) in [
        (
            Method::POST,
            "/api/rooms",
            Some(json!({ "tenPhong": "X", "trangThai": "phongTrong" })),
        ),
        (Method::DELETE, "/api/invoice/7", None),
        (Method::DELETE, "/api/receipt/1", None),
        (Method::GET, "/api/rooms/export", None),
        (Method::GET, "/api/workspace/members", None),
        (Method::GET, "/api/workspace/audit", None),
        (
            Method::POST,
            "/api/room-pricing/recommendations/1/apply",
            Some(json!({ "confirm": true })),
        ),
        (
            Method::POST,
            "/api/v1/voice/make-call",
            Some(json!({ "to": "0900000000" })),
        ),
    ] {
        let (st, v) = send(&app, m.clone(), uri, Some(&staff), body).await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{m} {uri}: {v}");
    }
    assert_eq!(
        count(&pool, "SELECT COUNT(*) FROM phong").await,
        rooms_before
    );
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM hoa_don WHERE ma_hoa_don = 7 AND trang_thai = 'CON_NO'"
        )
        .await,
        1
    );

    // ---------------- Đổi vai trò có hiệu lực ngay (cùng token) ----------------
    let accountant = role_id(&pool, 1, "ACCOUNTANT_CASHIER").await;
    let (st, v) = send(
        &app,
        Method::PUT,
        &format!("/api/workspace/members/{staff_member}/role"),
        Some(&a),
        Some(json!({ "roleId": accountant })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let (st, v) = send(&app, Method::DELETE, "/api/invoice/7", Some(&staff), None).await;
    assert_eq!(st, StatusCode::OK, "kế toán được hủy hóa đơn: {v}");
    let (st, _) = send(
        &app,
        Method::POST,
        "/api/rooms",
        Some(&staff),
        Some(json!({ "tenPhong": "Y" })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN, "kế toán không tạo phòng");

    // Custom role + thu hồi quyền
    let (st, v) = send(
        &app,
        Method::POST,
        "/api/workspace/roles",
        Some(&a),
        Some(json!({ "name": "Kiểm kho", "permissions": ["rooms.read", "rooms.read"] })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{v}");
    let custom = v["data"]["id"].as_i64().unwrap();
    assert_eq!(v["data"]["permissions"], json!(["rooms.read"]));
    send(
        &app,
        Method::PUT,
        &format!("/api/workspace/members/{staff_member}/role"),
        Some(&a),
        Some(json!({ "roleId": custom })),
    )
    .await;
    let (st, _) = send(&app, Method::GET, "/api/invoice/all", Some(&staff), None).await;
    assert_eq!(
        st,
        StatusCode::FORBIDDEN,
        "thu hồi quyền hóa đơn có hiệu lực ngay"
    );
    let (st, _) = send(&app, Method::GET, "/api/rooms/all", Some(&staff), None).await;
    assert_eq!(st, StatusCode::OK);
    // Sửa quyền vai trò -> có hiệu lực ngay
    let (st, _) = send(
        &app,
        Method::PUT,
        &format!("/api/workspace/roles/{custom}"),
        Some(&a),
        Some(json!({ "permissions": ["tenants.read"] })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, _) = send(&app, Method::GET, "/api/rooms/all", Some(&staff), None).await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Danh mục: không wildcard, không mã lạ
    for bad in [json!(["rooms.*"]), json!(["*"]), json!(["rooms.delete"])] {
        let (st, _) = send(
            &app,
            Method::POST,
            "/api/workspace/roles",
            Some(&a),
            Some(json!({ "name": "Bad", "permissions": bad })),
        )
        .await;
        assert_eq!(st, StatusCode::BAD_REQUEST);
    }

    // ---------------- Chống nâng quyền ----------------
    let a_owner_role = role_id(&pool, 1, "OWNER").await;
    // Chủ sở hữu cũng không được gán / sửa / xóa vai trò Owner
    let (st, _) = send(
        &app,
        Method::PUT,
        &format!("/api/workspace/members/{staff_member}/role"),
        Some(&a),
        Some(json!({ "roleId": a_owner_role })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = send(
        &app,
        Method::PUT,
        &format!("/api/workspace/roles/{a_owner_role}"),
        Some(&a),
        Some(json!({ "permissions": [] })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = send(
        &app,
        Method::DELETE,
        &format!("/api/workspace/roles/{a_owner_role}"),
        Some(&a),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = send(
        &app,
        Method::POST,
        "/api/workspace/invitations",
        Some(&a),
        Some(json!({ "email": "o@x.vn", "roleId": a_owner_role })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Nhân viên có quyền quản trị vai trò nhưng không có quyền tài chính
    let (_, v) = send(
        &app,
        Method::POST,
        "/api/workspace/roles",
        Some(&a),
        Some(json!({
            "name": "Quản trị nhân sự",
            "permissions": [
                "rooms.read", "workspace.roles.read", "workspace.roles.create", "workspace.roles.update",
                "workspace.members.read", "workspace.members.role.assign", "workspace.members.invite"
            ]
        })),
    )
    .await;
    let hr = v["data"]["id"].as_i64().unwrap();
    send(
        &app,
        Method::PUT,
        &format!("/api/workspace/members/{staff_member}/role"),
        Some(&a),
        Some(json!({ "roleId": hr })),
    )
    .await;
    let (st, _) = send(
        &app,
        Method::POST,
        "/api/workspace/roles",
        Some(&staff),
        Some(json!({ "name": "Leo thang", "permissions": ["invoices.void"] })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN, "không cấp quyền mình không có");
    let (st, _) = send(
        &app,
        Method::PUT,
        &format!("/api/workspace/roles/{hr}"),
        Some(&staff),
        Some(json!({ "permissions": ["rooms.read", "workspace.roles.update", "audit.read"] })),
    )
    .await;
    assert_eq!(
        st,
        StatusCode::FORBIDDEN,
        "không tự thêm quyền cho vai trò của mình"
    );
    let (st, _) = send(
        &app,
        Method::PUT,
        &format!("/api/workspace/roles/{a_owner_role}"),
        Some(&staff),
        Some(json!({ "name": "x" })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = send(
        &app,
        Method::PUT,
        &format!("/api/workspace/members/{staff_member}/role"),
        Some(&staff),
        Some(json!({ "roleId": accountant })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN, "không tự đổi vai trò");
    let (_, members) = send(
        &app,
        Method::GET,
        "/api/workspace/members",
        Some(&staff),
        None,
    )
    .await;
    let owner_member = members["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["isOwner"] == json!(true))
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    let (st, _) = send(
        &app,
        Method::PUT,
        &format!("/api/workspace/members/{owner_member}/role"),
        Some(&staff),
        Some(json!({ "roleId": a_readonly })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN, "không hạ quyền Chủ sở hữu");
    let (st, _) = send(
        &app,
        Method::POST,
        "/api/workspace/invitations",
        Some(&staff),
        Some(json!({ "email": "acc@x.vn", "roleId": accountant })),
    )
    .await;
    assert_eq!(
        st,
        StatusCode::FORBIDDEN,
        "không mời vào vai trò mạnh hơn mình"
    );
    let (st, _) = send(
        &app,
        Method::POST,
        "/api/workspace/ownership/transfer",
        Some(&staff),
        Some(json!({ "targetMemberId": staff_member, "previousOwnerRoleId": a_readonly, "password": "Staff@12345" })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM khong_gian_lam_viec WHERE ma_chu_so_huu = 1"
        )
        .await,
        1
    );

    // ---------------- Khóa thành viên ----------------
    let (st, _) = send(
        &app,
        Method::POST,
        &format!("/api/workspace/members/{owner_member}/deactivate"),
        Some(&a),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN, "không tự khóa");
    let (st, _) = send(
        &app,
        Method::POST,
        &format!("/api/workspace/members/{staff_member}/deactivate"),
        Some(&a),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, _) = send(&app, Method::GET, "/api/rooms/all", Some(&staff), None).await;
    assert_eq!(
        st,
        StatusCode::FORBIDDEN,
        "thành viên bị khóa mất quyền ngay"
    );
    let (st, _) = send(
        &app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({ "email": "staff@example.com", "password": "Staff@12345" })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    send(
        &app,
        Method::POST,
        &format!("/api/workspace/members/{staff_member}/activate"),
        Some(&a),
        None,
    )
    .await;

    // ---------------- Chuyển quyền sở hữu ----------------
    let ops = role_id(&pool, 1, "OPERATIONS_MANAGER").await;
    let transfer = |pw: &'static str| json!({ "targetMemberId": staff_member, "previousOwnerRoleId": ops, "password": pw });
    let (st, _) = send(
        &app,
        Method::POST,
        "/api/workspace/ownership/transfer",
        Some(&a),
        Some(transfer("sai")),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, v) = send(
        &app,
        Method::POST,
        "/api/workspace/ownership/transfer",
        Some(&a),
        Some(transfer("Demo@123456")),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let (_, me) = send(&app, Method::GET, "/api/workspace/me", Some(&staff), None).await;
    assert_eq!(me["data"]["role"]["isOwner"], json!(true));
    let (_, v) = send(&app, Method::GET, "/api/rooms/all", Some(&staff), None).await;
    assert!(
        all_rooms_owned_by(&v, 1),
        "legacy_owner_id không đổi khi chuyển quyền"
    );
    let (st, _) = send(&app, Method::GET, "/api/workspace/audit", Some(&a), None).await;
    assert_eq!(
        st,
        StatusCode::FORBIDDEN,
        "chủ cũ thành Quản lý vận hành, không xem nhật ký"
    );

    // ---------------- Nhật ký kiểm toán ----------------
    let (st, v) = send(
        &app,
        Method::GET,
        "/api/workspace/audit?size=100",
        Some(&staff),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let text = v.to_string();
    for action in [
        "member.invite",
        "member.invite_accept",
        "member.role_assign",
        "role.create",
        "role.update",
        "invoice.void",
        "member.deactivate",
        "member.activate",
        "ownership.transfer",
    ] {
        assert!(text.contains(action), "thiếu sự kiện {action}");
    }
    assert!(
        !text.contains(&invite_token) && !text.contains("Staff@12345") && !text.contains(&stored)
    );
    let (_, v) = send(&app, Method::GET, "/api/workspace/audit", Some(&b), None).await;
    assert!(
        !v.to_string().contains("ownership.transfer"),
        "nhật ký tách theo workspace"
    );

    // ---------------- Đăng ký mới tạo workspace riêng ----------------
    let (st, v) = send(
        &app,
        Method::POST,
        "/api/auth/register",
        None,
        Some(json!({ "email": "moi@x.vn", "matKhau": "Moi@123456", "hoTen": "Chủ mới" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{v}");
    let fresh = token("moi@x.vn");
    let (_, v) = send(&app, Method::GET, "/api/rooms/all", Some(&fresh), None).await;
    assert_eq!(data_len(&v), 0);
    let (_, v) = send(&app, Method::GET, "/api/workspace/me", Some(&fresh), None).await;
    assert_eq!(v["data"]["role"]["isOwner"], json!(true));
    assert_eq!(
        count(&pool, "SELECT COUNT(*) FROM khong_gian_lam_viec").await,
        4
    );

    // ---------------- Một email, nhiều tài khoản (V5) ----------------
    for _ in 0..2 {
        sqlx::raw_sql(include_str!("../migrations/v5_multi_account_email.sql"))
            .execute(&pool)
            .await
            .expect("chạy v5_multi_account_email.sql");
    }
    let (st, _) = send(
        &app,
        Method::POST,
        "/api/auth/register",
        None,
        Some(json!({ "email": "moi@x.vn", "matKhau": "Khac@123456" })),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT, "mỗi email chỉ một tài khoản Chủ trọ");

    // Chủ trọ B mời email đã có tài khoản Chủ trọ làm nhân viên.
    let b_readonly = role_id(&pool, 2, "READ_ONLY").await;
    let (st, v) = send(
        &app,
        Method::POST,
        "/api/workspace/invitations",
        Some(&b),
        Some(json!({ "email": "moi@x.vn", "roleId": b_readonly })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{v}");
    let url_b = v["data"]["inviteUrl"].as_str().unwrap().to_string();
    let token_b = url_b.split("#token=").nth(1).unwrap().to_string();
    let (st, v) = send(
        &app,
        Method::POST,
        "/api/auth/accept-invitation",
        None,
        Some(json!({ "token": token_b, "matKhau": "NhanVien@123" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "email đã có tài khoản vẫn nhận lời mời: {v}");
    assert_eq!(
        count(&pool, "SELECT COUNT(*) FROM tai_khoan WHERE email = 'moi@x.vn'").await,
        2
    );

    let login = |body: Value| send(&app, Method::POST, "/api/auth/login", None, Some(body));
    let (st, v) = login(json!({
        "email": "moi@x.vn", "password": "Moi@123456", "loginType": "owner"
    }))
    .await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(v["data"]["loginType"], json!("owner"));
    let owner_tok = v["data"]["accessToken"].as_str().unwrap().to_string();
    let (_, me) = send(&app, Method::GET, "/api/workspace/me", Some(&owner_tok), None).await;
    assert_eq!(me["data"]["role"]["isOwner"], json!(true));

    let (st, v) = login(json!({
        "email": "moi@x.vn", "password": "NhanVien@123", "loginType": "staff",
        "ownerEmail": "chutro2.demo@sotro.vn"
    }))
    .await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(v["data"]["loginType"], json!("staff"));
    let staff_tok = v["data"]["accessToken"].as_str().unwrap().to_string();
    let (_, me) = send(&app, Method::GET, "/api/workspace/me", Some(&staff_tok), None).await;
    assert_eq!(me["data"]["role"]["isOwner"], json!(false));
    let (st, v) = send(&app, Method::GET, "/api/rooms/all", Some(&staff_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(all_rooms_owned_by(&v, 2), "nhân viên chỉ thấy dữ liệu của chủ trọ B");
    let (st, _) = send(
        &app,
        Method::POST,
        "/api/rooms",
        Some(&staff_tok),
        Some(json!({ "tenPhong": "X", "trangThai": "phongTrong" })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN, "quyền bị giới hạn theo vai trò");

    // Sai tổ hợp: mật khẩu nhân viên cho Chủ trọ, email chủ trọ sai, thiếu email chủ trọ.
    for (body, expect) in [
        (
            json!({ "email": "moi@x.vn", "password": "NhanVien@123", "loginType": "owner" }),
            StatusCode::UNAUTHORIZED,
        ),
        (
            json!({ "email": "moi@x.vn", "password": "NhanVien@123", "loginType": "staff",
                    "ownerEmail": "chutro.demo@sotro.vn" }),
            StatusCode::UNAUTHORIZED,
        ),
        (
            json!({ "email": "moi@x.vn", "password": "NhanVien@123", "loginType": "staff" }),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let (st, v) = login(body.clone()).await;
        assert_eq!(st, expect, "{body}: {v}");
    }

    // Token cũ chỉ có email không xác định được tài khoản khi email dùng chung.
    let (st, _) = send(&app, Method::GET, "/api/rooms/all", Some(&fresh), None).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
}
