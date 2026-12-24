//! Module Quản lý phòng (`/api/rooms`).
//!
//! Chuyển từ `QuanLyPhongController`, `PhongService`, `PhongRepository`.

use axum::{
    extract::{Multipart, Path, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::{Datelike, Local, NaiveDate};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{FromRow, MySql, MySqlPool, QueryBuilder};

use crate::{
    access::{own_room, own_tenant},
    auth::AuthUser,
    error::{AppError, AppResult},
    extract::{opt_decimal, opt_i32, JsonBody},
    modules::tai_khoan::find_active_by_id,
    response::{normalize_page, v2, v2_status, PagedResponse},
    services::excel,
    state::AppState,
};

pub const TRANG_THAI_PHONG: [&str; 4] = ["phongTrong", "hoatDong", "baoTri", "daXoa"];

const PHONG_SELECT: &str =
    "SELECT p.ma_phong, tk.ho_ten AS ten_quan_ly, p.ma_quan_ly, p.ten_phong, \
     p.loai_phong, p.dia_chi, p.chieu_dai, p.chieu_rong, p.vat_dung, p.gia_thue_co_ban, \
     p.so_luong_khach_toi_da, p.trang_thai \
     FROM phong p LEFT JOIN tai_khoan tk ON tk.ma_tai_khoan = p.ma_quan_ly";

/// Bản ghi phòng; serialize đúng cấu trúc `RoomResponse` của Java.
#[derive(Debug, Clone, FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Phong {
    pub ma_phong: i32,
    pub ten_quan_ly: Option<String>,
    pub ma_quan_ly: Option<i32>,
    pub ten_phong: Option<String>,
    pub loai_phong: Option<String>,
    pub dia_chi: Option<String>,
    pub chieu_dai: Option<Decimal>,
    pub chieu_rong: Option<Decimal>,
    pub vat_dung: Option<String>,
    pub gia_thue_co_ban: Option<Decimal>,
    pub so_luong_khach_toi_da: Option<i32>,
    pub trang_thai: Option<String>,
}

pub async fn find_phong(db: &MySqlPool, id: i32) -> AppResult<Option<Phong>> {
    let sql = format!("{PHONG_SELECT} WHERE p.ma_phong = ?");
    Ok(sqlx::query_as::<_, Phong>(&sql)
        .bind(id)
        .fetch_optional(db)
        .await?)
}

// ============================================================================
// Lọc / phân trang
// ============================================================================

#[derive(Default, Clone)]
struct RoomFilter {
    manager_id: Option<i32>,
    exclude_deleted: bool,
    status: Option<String>,
    search: Option<String>,
}

fn push_filter(qb: &mut QueryBuilder<'_, MySql>, f: &RoomFilter) {
    qb.push(" WHERE 1 = 1");
    if let Some(m) = f.manager_id {
        qb.push(" AND p.ma_quan_ly = ").push_bind(m);
    }
    if let Some(s) = &f.status {
        qb.push(" AND p.trang_thai = ").push_bind(s.clone());
    }
    if f.exclude_deleted {
        qb.push(" AND p.trang_thai <> 'daXoa'");
    }
    if let Some(term) = &f.search {
        qb.push(" AND (LOWER(p.ten_phong) LIKE LOWER(CONCAT('%', ")
            .push_bind(term.clone())
            .push(", '%')) OR LOWER(p.loai_phong) LIKE LOWER(CONCAT('%', ")
            .push_bind(term.clone())
            .push(", '%')) OR LOWER(p.dia_chi) LIKE LOWER(CONCAT('%', ")
            .push_bind(term.clone())
            .push(", '%')) OR CAST(p.ma_phong AS CHAR) LIKE CONCAT('%', ")
            .push_bind(term.clone())
            .push(", '%'))");
    }
}

async fn list_rooms(
    db: &MySqlPool,
    f: &RoomFilter,
    limit: Option<(i64, i64)>,
) -> AppResult<Vec<Phong>> {
    let mut qb = QueryBuilder::<MySql>::new(PHONG_SELECT);
    push_filter(&mut qb, f);
    qb.push(" ORDER BY p.ma_phong");
    if let Some((limit, offset)) = limit {
        qb.push(" LIMIT ")
            .push_bind(limit)
            .push(" OFFSET ")
            .push_bind(offset);
    }
    Ok(qb.build_query_as::<Phong>().fetch_all(db).await?)
}

async fn count_rooms(db: &MySqlPool, f: &RoomFilter) -> AppResult<i64> {
    let mut qb = QueryBuilder::<MySql>::new(
        "SELECT COUNT(*) FROM phong p LEFT JOIN tai_khoan tk ON tk.ma_tai_khoan = p.ma_quan_ly",
    );
    push_filter(&mut qb, f);
    Ok(qb.build_query_scalar::<i64>().fetch_one(db).await?)
}

async fn paged_rooms(
    db: &MySqlPool,
    f: &RoomFilter,
    page: i64,
    size: i64,
) -> AppResult<PagedResponse<Phong>> {
    let total = count_rooms(db, f).await?;
    let content = list_rooms(db, f, Some((size, page * size))).await?;
    Ok(PagedResponse::new(content, page, size, total))
}

// ============================================================================
// Request
// ============================================================================

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListQuery {
    /// Bỏ qua: luôn lọc theo người đăng nhập.
    #[serde(default, deserialize_with = "opt_i32")]
    #[allow(dead_code)]
    manager_id: Option<i32>,
    #[serde(default, deserialize_with = "opt_i32")]
    page: Option<i32>,
    #[serde(default, deserialize_with = "opt_i32")]
    size: Option<i32>,
    #[serde(default)]
    search: Option<String>,
    #[serde(default)]
    status: Option<String>,
}

impl ListQuery {
    fn page_size(&self) -> (i64, i64) {
        normalize_page(self.page.map(i64::from), self.size.map(i64::from), 6)
    }

    fn search_term(&self) -> Option<String> {
        self.search
            .as_ref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomRequest {
    /// Bỏ qua: phòng luôn thuộc người đăng nhập.
    #[serde(default, deserialize_with = "opt_i32")]
    #[allow(dead_code)]
    ma_quan_ly: Option<i32>,
    #[serde(default)]
    ten_phong: Option<String>,
    #[serde(default)]
    loai_phong: Option<String>,
    #[serde(default)]
    dia_chi: Option<String>,
    #[serde(default, deserialize_with = "opt_decimal")]
    chieu_dai: Option<Decimal>,
    #[serde(default, deserialize_with = "opt_decimal")]
    chieu_rong: Option<Decimal>,
    #[serde(default)]
    vat_dung: Option<String>,
    #[serde(default, deserialize_with = "opt_decimal")]
    gia_thue_co_ban: Option<Decimal>,
    #[serde(default, deserialize_with = "opt_i32")]
    so_luong_khach_toi_da: Option<i32>,
    #[serde(default)]
    trang_thai: Option<String>,
}

fn parse_room_status(s: Option<&str>) -> AppResult<&'static str> {
    let s = s.unwrap_or_default();
    TRANG_THAI_PHONG
        .iter()
        .find(|v| **v == s)
        .copied()
        .ok_or_else(|| {
            AppError::internal(format!(
                "No enum constant com.so_tro_online.quan_ly_phong.entity.TrangThai.{s}"
            ))
        })
}

// ============================================================================
// Router
// ============================================================================

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", post(create_room))
        .route("/all", get(get_all))
        .route("/all/paged", get(get_all_paged))
        .route("/active", get(get_active))
        .route("/active/paged", get(get_active_paged))
        .route("/active/:id", get(get_active_by_id))
        .route("/import", post(import_excel))
        .route("/export", get(export_excel))
        .route("/search", get(search))
        .route("/search/paged", get(search_paged))
        .route("/:id", get(get_by_id).put(update_room).delete(delete_room))
        // Lưu ý: matchit yêu cầu cùng tên tham số ở cùng vị trí (`:id`)
        .route("/:id/tenants", get(room_tenants))
        .route(
            "/:id/tenants/:tenant_id",
            post(add_tenant_to_room).delete(remove_tenant_from_room),
        )
}

async fn get_all(
    State(s): State<AppState>,
    user: AuthUser,
    Query(_q): Query<ListQuery>,
) -> AppResult<Json<Value>> {
    let f = RoomFilter {
        manager_id: Some(user.id),
        ..Default::default()
    };
    Ok(v2("success", list_rooms(&s.db, &f, None).await?))
}

async fn get_all_paged(
    State(s): State<AppState>,
    user: AuthUser,
    Query(q): Query<ListQuery>,
) -> AppResult<Json<Value>> {
    let (page, size) = q.page_size();
    let f = RoomFilter {
        manager_id: Some(user.id),
        ..Default::default()
    };
    Ok(v2("success", paged_rooms(&s.db, &f, page, size).await?))
}

async fn get_active(
    State(s): State<AppState>,
    user: AuthUser,
    Query(_q): Query<ListQuery>,
) -> AppResult<Json<Value>> {
    let f = RoomFilter {
        manager_id: Some(user.id),
        exclude_deleted: true,
        ..Default::default()
    };
    Ok(v2("success", list_rooms(&s.db, &f, None).await?))
}

async fn get_active_paged(
    State(s): State<AppState>,
    user: AuthUser,
    Query(q): Query<ListQuery>,
) -> AppResult<Json<Value>> {
    let (page, size) = q.page_size();
    let f = RoomFilter {
        manager_id: Some(user.id),
        exclude_deleted: true,
        ..Default::default()
    };
    Ok(v2("success", paged_rooms(&s.db, &f, page, size).await?))
}

async fn get_by_id(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Json<Value>> {
    own_room(&s.db, user.id, id).await?;
    let room = find_phong(&s.db, id)
        .await?
        .ok_or_else(|| AppError::internal(format!("không tìm thấy phòng với id: {id}")))?;
    Ok(v2("success", room))
}

async fn find_active_room(db: &MySqlPool, id: i32) -> AppResult<Phong> {
    find_phong(db, id)
        .await?
        .filter(|p| p.trang_thai.as_deref() != Some("daXoa"))
        .ok_or_else(|| AppError::internal(format!("không tìm thấy phòng với id: {id}")))
}

async fn get_active_by_id(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Json<Value>> {
    own_room(&s.db, user.id, id).await?;
    Ok(v2("success", find_active_room(&s.db, id).await?))
}

async fn room_name_exists(
    db: &MySqlPool,
    ten_phong: &str,
    manager_id: i32,
    exclude_id: Option<i32>,
) -> AppResult<bool> {
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM phong WHERE ten_phong = ? AND ma_quan_ly = ? \
         AND trang_thai <> 'daXoa' AND (? IS NULL OR ma_phong <> ?)",
    )
    .bind(ten_phong)
    .bind(manager_id)
    .bind(exclude_id)
    .bind(exclude_id)
    .fetch_one(db)
    .await?;
    Ok(count > 0)
}

async fn create_room(
    State(s): State<AppState>,
    user: AuthUser,
    JsonBody(req): JsonBody<RoomRequest>,
) -> AppResult<(StatusCode, Json<Value>)> {
    // Phòng luôn thuộc người đăng nhập (bỏ qua `maQuanLy` trong body)
    let manager_id = user.id;

    let ten_phong = req.ten_phong.clone().unwrap_or_default();
    if room_name_exists(&s.db, &ten_phong, manager_id, None).await? {
        return Err(AppError::conflict(format!("phòng đã tồn tại: {ten_phong}")));
    }
    let status = parse_room_status(req.trang_thai.as_deref())?;
    if status == "hoatDong" {
        return Err(AppError::bad_request(
            "Phòng mới chỉ chuyển sang 'hoatDong' khi tạo hợp đồng thuê",
        ));
    }

    let result = sqlx::query(
        "INSERT INTO phong (ten_phong, loai_phong, dia_chi, chieu_dai, chieu_rong, vat_dung, \
         gia_thue_co_ban, so_luong_khach_toi_da, trang_thai, ma_quan_ly) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&req.ten_phong)
    .bind(&req.loai_phong)
    .bind(&req.dia_chi)
    .bind(req.chieu_dai)
    .bind(req.chieu_rong)
    .bind(&req.vat_dung)
    .bind(req.gia_thue_co_ban)
    .bind(req.so_luong_khach_toi_da.unwrap_or(4))
    .bind(status)
    .bind(manager_id)
    .execute(&s.db)
    .await?;

    let room = find_phong(&s.db, result.last_insert_id() as i32)
        .await?
        .ok_or_else(|| AppError::internal("Không đọc lại được phòng vừa tạo"))?;
    Ok(v2_status(StatusCode::CREATED, "success", room))
}

async fn update_room(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
    JsonBody(req): JsonBody<RoomRequest>,
) -> AppResult<Json<Value>> {
    own_room(&s.db, user.id, id).await?;
    let current = find_active_room(&s.db, id).await?;
    // Không cho chuyển phòng sang chủ trọ khác qua body
    let manager_id = user.id;
    let ten_phong = req.ten_phong.clone().unwrap_or_default();
    if room_name_exists(&s.db, &ten_phong, manager_id, Some(id)).await? {
        return Err(AppError::conflict(format!("phòng đã tồn tại: {ten_phong}")));
    }
    let status = parse_room_status(req.trang_thai.as_deref())?;
    // Trạng thái 'hoatDong' do hợp đồng quyết định: không tự đặt / gỡ bằng tay
    let has_contract: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM hop_dong_phong WHERE ma_phong = ? AND trang_thai = 'hoatDong'",
    )
    .bind(id)
    .fetch_one(&s.db)
    .await?;
    if has_contract > 0 && status != "hoatDong" {
        return Err(AppError::bad_request(
            "Phòng đang có hợp đồng hoạt động, không thể đổi trạng thái. Hãy thanh lý hợp đồng trước.",
        ));
    }
    if has_contract == 0
        && status == "hoatDong"
        && current.trang_thai.as_deref() != Some("hoatDong")
    {
        return Err(AppError::bad_request(
            "Phòng chỉ chuyển sang 'hoatDong' khi tạo hợp đồng thuê",
        ));
    }

    let mut tx = s.db.begin().await?;
    let (old_base_rent,): (Option<Decimal>,) = sqlx::query_as(
        "SELECT gia_thue_co_ban FROM phong \
         WHERE ma_phong = ? AND ma_quan_ly = ? AND COALESCE(trang_thai, '') <> 'daXoa' FOR UPDATE",
    )
    .bind(id)
    .bind(manager_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found(format!("không tìm thấy phòng với id: {id}")))?;

    if old_base_rent != req.gia_thue_co_ban {
        sqlx::query(
            "INSERT INTO lich_su_gia_phong \
             (ma_phong, ma_quan_ly, gia_cu, gia_moi, ly_do) \
             VALUES (?, ?, ?, ?, 'Cập nhật thủ công từ màn hình phòng')",
        )
        .bind(id)
        .bind(manager_id)
        .bind(old_base_rent)
        .bind(req.gia_thue_co_ban)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query(
        "UPDATE phong SET loai_phong = ?, ten_phong = ?, dia_chi = ?, chieu_dai = ?, chieu_rong = ?, \
         vat_dung = ?, gia_thue_co_ban = ?, so_luong_khach_toi_da = ?, trang_thai = ?, ma_quan_ly = ? \
         WHERE ma_phong = ? AND ma_quan_ly = ?",
    )
    .bind(&req.loai_phong)
    .bind(&req.ten_phong)
    .bind(&req.dia_chi)
    .bind(req.chieu_dai)
    .bind(req.chieu_rong)
    .bind(&req.vat_dung)
    .bind(req.gia_thue_co_ban)
    .bind(req.so_luong_khach_toi_da.unwrap_or(4))
    .bind(status)
    .bind(manager_id)
    .bind(id)
    .bind(manager_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    let room = find_phong(&s.db, id)
        .await?
        .ok_or_else(|| AppError::internal(format!("không tìm thấy phòng với id: {id}")))?;
    Ok(v2("success", room))
}

async fn delete_room(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Json<Value>> {
    own_room(&s.db, user.id, id).await?;
    let mut tx = s.db.begin().await?;
    let status = sqlx::query_scalar::<_, String>(
        "SELECT COALESCE(trang_thai, '') FROM phong WHERE ma_phong = ? FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found(format!("không tìm thấy phòng với id: {id}")))?;
    if status != "phongTrong" {
        let desc = match status.as_str() {
            "hoatDong" => "đang được thuê",
            "baoTri" => "đang trong tình trạng bảo trì",
            "daXoa" => "đã bị xóa",
            _ => "không ở trạng thái trống",
        };
        return Err(AppError::bad_request(format!(
            "Không thể xóa phòng vì phòng {desc} (trạng thái hiện tại: {status}). \
             Chỉ có thể xóa phòng khi phòng ở trạng thái 'phongTrong'."
        )));
    }

    let active_contracts: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM hop_dong_phong WHERE ma_phong = ? AND trang_thai = 'hoatDong'",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if active_contracts > 0 {
        return Err(AppError::conflict(
            "Không thể xóa phòng vì vẫn còn hợp đồng đang hoạt động. Hãy thanh lý hợp đồng trước.",
        ));
    }

    sqlx::query("UPDATE phong SET trang_thai = 'daXoa' WHERE ma_phong = ? AND ma_quan_ly = ?")
        .bind(id)
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(v2("success", Value::Null))
}

// ---------------------------------------------------------------------------
// Excel
// ---------------------------------------------------------------------------

async fn import_excel(
    State(s): State<AppState>,
    user: AuthUser,
    mut multipart: Multipart,
) -> AppResult<Json<Value>> {
    let mut bytes = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::internal(format!("Lỗi đọc file Excel: {e}")))?
    {
        if field.name() == Some("file") {
            bytes = Some(
                field
                    .bytes()
                    .await
                    .map_err(|e| AppError::internal(format!("Lỗi đọc file Excel: {e}")))?,
            );
            break;
        }
    }
    let bytes = bytes.ok_or_else(|| AppError::bad_request("Thiếu tham số 'file'"))?;

    let rows = excel::read_first_sheet(bytes.to_vec())
        .map_err(|e| AppError::internal(format!("Lỗi đọc file Excel: {e}")))?;

    let mut saved = 0;
    for row in rows.iter().skip(1) {
        match import_row(&s.db, row, user.id).await {
            Ok(()) => saved += 1,
            Err(e) => tracing::warn!("Bỏ qua dòng Excel: {e}"),
        }
    }
    Ok(v2(&format!("import success:{saved} record"), Value::Null))
}

/// Cột 0 (mã quản lý) trong file bị bỏ qua: phòng import luôn thuộc người đăng nhập.
async fn import_row(db: &MySqlPool, row: &[excel::Cell], manager_id: i32) -> AppResult<()> {
    let cell = |i: usize| row.get(i).cloned().unwrap_or(excel::Cell::Empty);

    let ten_phong = cell(1)
        .as_string()
        .ok_or_else(|| AppError::bad_request("tên phòng"))?;
    if room_name_exists(db, &ten_phong, manager_id, None).await? {
        return Err(AppError::internal(format!("phòng đã tồn tại: {ten_phong}")));
    }
    let to_dec = |v: Option<f64>| v.and_then(|f| Decimal::try_from(f).ok());
    let status = parse_room_status(cell(8).as_string().as_deref())?;
    if status == "hoatDong" {
        return Err(AppError::bad_request(
            "Phòng import không thể ở trạng thái 'hoatDong' khi chưa có hợp đồng",
        ));
    }

    sqlx::query(
        "INSERT INTO phong (ma_quan_ly, ten_phong, loai_phong, dia_chi, chieu_dai, chieu_rong, \
         vat_dung, gia_thue_co_ban, trang_thai, so_luong_khach_toi_da) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 4)",
    )
    .bind(manager_id)
    .bind(ten_phong)
    .bind(cell(2).as_string())
    .bind(cell(3).as_string())
    .bind(to_dec(cell(4).as_f64()))
    .bind(to_dec(cell(5).as_f64()))
    .bind(cell(6).as_string())
    .bind(to_dec(cell(7).as_f64()))
    .bind(status)
    .execute(db)
    .await?;
    Ok(())
}

async fn export_excel(State(s): State<AppState>, user: AuthUser) -> AppResult<Response> {
    let f = RoomFilter {
        manager_id: Some(user.id),
        ..Default::default()
    };
    let rooms = list_rooms(&s.db, &f, None).await?;
    let headers = [
        "Mã quản lý",
        "Tên phòng",
        "Loại phòng",
        "Địa chỉ",
        "Chiều dài",
        "Chiều rộng",
        "Vật dụng",
        "Giá thuê cơ bản",
        "Trạng thái",
    ];
    let to_f = |d: Option<Decimal>| {
        d.map(|v| v.to_string().parse::<f64>().unwrap_or(0.0))
            .unwrap_or(0.0)
    };
    let rows: Vec<Vec<excel::Cell>> = rooms
        .into_iter()
        .map(|p| {
            vec![
                excel::Cell::Number(p.ma_quan_ly.unwrap_or(0) as f64),
                excel::Cell::Text(p.ten_phong.unwrap_or_default()),
                excel::Cell::Text(p.loai_phong.unwrap_or_default()),
                excel::Cell::Text(p.dia_chi.unwrap_or_default()),
                excel::Cell::Number(to_f(p.chieu_dai)),
                excel::Cell::Number(to_f(p.chieu_rong)),
                excel::Cell::Text(p.vat_dung.unwrap_or_default()),
                excel::Cell::Number(to_f(p.gia_thue_co_ban)),
                excel::Cell::Text(p.trang_thai.unwrap_or_default()),
            ]
        })
        .collect();

    let bytes = excel::write_sheet("Phòng", &headers, &rows)
        .map_err(|e| AppError::internal(format!("Lỗi xuất file Excel: {e}")))?;

    Ok((
        [
            (
                header::CONTENT_TYPE,
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            ),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=phong.xlsx",
            ),
        ],
        bytes,
    )
        .into_response())
}

// ---------------------------------------------------------------------------
// Tìm kiếm
// ---------------------------------------------------------------------------

async fn search(
    State(s): State<AppState>,
    user: AuthUser,
    Query(q): Query<ListQuery>,
) -> AppResult<Json<Value>> {
    let f = RoomFilter {
        manager_id: Some(user.id),
        exclude_deleted: true,
        search: q.search_term(),
        ..Default::default()
    };
    Ok(v2("success", list_rooms(&s.db, &f, Some((100, 0))).await?))
}

async fn search_paged(
    State(s): State<AppState>,
    user: AuthUser,
    Query(q): Query<ListQuery>,
) -> AppResult<Json<Value>> {
    let (page, size) = q.page_size();
    // Trạng thái không hợp lệ thì bỏ qua (giống bản Java)
    let status = q
        .status
        .as_deref()
        .map(str::trim)
        .filter(|st| TRANG_THAI_PHONG.contains(st))
        .map(str::to_string);
    let search = q.search_term();

    let f = RoomFilter {
        manager_id: Some(user.id),
        // Lọc theo trạng thái mà không có từ khóa: không loại phòng đã xóa (giống Java)
        exclude_deleted: !(status.is_some() && search.is_none()),
        status,
        search,
    };
    Ok(v2("success", paged_rooms(&s.db, &f, page, size).await?))
}

// ---------------------------------------------------------------------------
// Khách thuê theo phòng
// ---------------------------------------------------------------------------

#[derive(FromRow, Serialize)]
struct RoomTenantRow {
    ma_khach_dai_dien: i32,
    ho_ten: Option<String>,
    dien_thoai: Option<String>,
    ma_can_cuoc: Option<String>,
    ngay_bat_dau: Option<NaiveDate>,
    ngay_ket_thuc: Option<NaiveDate>,
    contract_status: Option<String>,
}

fn room_error(prefix: &str, e: AppError) -> Response {
    (
        StatusCode::BAD_REQUEST,
        v2("error", format!("{prefix}: {}", e.message())),
    )
        .into_response()
}

/// Bản Java truy vấn cột `hop_dong_phong.ma_khach_dai_dien` (không có trong schema).
/// Bản Rust lấy khách đại diện qua bảng `hop_dong_khach_thue`.
async fn room_tenants(
    State(s): State<AppState>,
    user: AuthUser,
    Path(room_id): Path<i32>,
) -> Response {
    if let Err(e) = own_room(&s.db, user.id, room_id).await {
        return e.into_response();
    }
    let result = sqlx::query_as::<_, RoomTenantRow>(
        "SELECT kt.ma_khach AS ma_khach_dai_dien, kt.ho_ten, kt.dien_thoai, kt.ma_can_cuoc, \
                hdp.ngay_bat_dau, hdp.ngay_ket_thuc, hdp.trang_thai AS contract_status \
         FROM hop_dong_khach_thue hdkt \
         JOIN khach_thue kt ON kt.ma_khach = hdkt.ma_khach \
         JOIN hop_dong_phong hdp ON hdp.ma_hop_dong_phong = hdkt.ma_hop_dong_phong \
         WHERE hdp.ma_phong = ? AND hdp.trang_thai = 'hoatDong' \
           AND hdkt.trang_thai = 'hoatDong' AND hdkt.la_khach_dai_dien = 1 \
         ORDER BY hdp.ngay_bat_dau DESC",
    )
    .bind(room_id)
    .fetch_all(&s.db)
    .await;

    match result {
        Ok(rows) => v2("success", rows).into_response(),
        Err(e) => room_error("Failed to get room tenants", e.into()),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagerQuery {
    /// Giữ để tương thích API cũ; người quản lý luôn lấy từ token.
    #[serde(default, deserialize_with = "opt_i32")]
    #[allow(dead_code)]
    manager_id: Option<i32>,
}

async fn add_tenant_to_room(
    State(s): State<AppState>,
    user: AuthUser,
    Path((room_id, tenant_id)): Path<(i32, i32)>,
    Query(_q): Query<ManagerQuery>,
) -> Response {
    match do_add_tenant_to_room(&s, user.id, room_id, tenant_id).await {
        Ok(msg) => v2("success", msg).into_response(),
        Err(e) => room_error("Failed to add tenant to room", e),
    }
}

/// Tạo nhanh hợp đồng 1 năm cho một khách vào phòng trống.
async fn do_add_tenant_to_room(
    s: &AppState,
    manager_id: i32,
    room_id: i32,
    tenant_id: i32,
) -> AppResult<&'static str> {
    own_room(&s.db, manager_id, room_id).await?;
    own_tenant(&s.db, manager_id, tenant_id).await?;
    if find_active_by_id(&s.db, manager_id).await?.is_none() {
        return Err(AppError::not_found(format!(
            "Manager not found or inactive with ID: {manager_id}"
        )));
    }

    let mut tx = s.db.begin().await?;

    // Khóa dòng phòng để hai request đồng thời không cùng thuê một phòng
    let room: Option<(Option<String>, Option<Decimal>)> = sqlx::query_as(
        "SELECT trang_thai, gia_thue_co_ban FROM phong WHERE ma_phong = ? FOR UPDATE",
    )
    .bind(room_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((room_status, rent)) = room else {
        return Err(AppError::not_found(format!(
            "Room not found with ID: {room_id}"
        )));
    };
    if room_status.as_deref() != Some("phongTrong") {
        return Err(AppError::bad_request(format!(
            "Phòng không ở trạng thái trống (trạng thái hiện tại: {})",
            room_status.unwrap_or_default()
        )));
    }
    let room_contracts: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM hop_dong_phong WHERE ma_phong = ? AND trang_thai = 'hoatDong'",
    )
    .bind(room_id)
    .fetch_one(&mut *tx)
    .await?;
    if room_contracts > 0 {
        return Err(AppError::bad_request("phòng này đã được thuê"));
    }

    let tenant_status: Option<(Option<String>,)> =
        sqlx::query_as("SELECT trang_thai FROM khach_thue WHERE ma_khach = ? FOR UPDATE")
            .bind(tenant_id)
            .fetch_optional(&mut *tx)
            .await?;
    let Some((status,)) = tenant_status else {
        return Err(AppError::not_found(format!(
            "Tenant not found with ID: {tenant_id}"
        )));
    };
    if status.as_deref() != Some("hoatDong") {
        return Err(AppError::bad_request(format!(
            "Tenant is inactive (status: {}) with ID: {tenant_id}",
            status.unwrap_or_else(|| "null".into())
        )));
    }
    let tenant_contracts: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM hop_dong_khach_thue hdkt \
         JOIN hop_dong_phong hdp ON hdp.ma_hop_dong_phong = hdkt.ma_hop_dong_phong \
         WHERE hdkt.ma_khach = ? AND hdkt.trang_thai = 'hoatDong' AND hdp.trang_thai = 'hoatDong'",
    )
    .bind(tenant_id)
    .fetch_one(&mut *tx)
    .await?;
    if tenant_contracts > 0 {
        return Err(AppError::bad_request(
            "Khách thuê đang ở trong một hợp đồng khác",
        ));
    }

    let today = Local::now().date_naive();
    let next_year = today
        .with_year(today.year() + 1)
        .unwrap_or_else(|| today + chrono::Duration::days(365));
    let rent = rent.unwrap_or_default();

    let result = sqlx::query(
        "INSERT INTO hop_dong_phong (ngay_bat_dau, ngay_ket_thuc, ngay_tao, tien_coc, tien_phong, \
         trang_thai, ma_phong, ma_quan_ly) VALUES (?, ?, ?, ?, ?, 'hoatDong', ?, ?)",
    )
    .bind(today)
    .bind(next_year)
    .bind(today)
    .bind(rent * Decimal::from(2)) // cọc mặc định = 2 tháng tiền phòng
    .bind(rent)
    .bind(room_id)
    .bind(manager_id)
    .execute(&mut *tx)
    .await?;
    let contract_id = result.last_insert_id() as i32;

    sqlx::query(
        "INSERT INTO hop_dong_khach_thue (ma_hop_dong_phong, ma_khach, ngay_vao_o, la_khach_dai_dien, trang_thai) \
         VALUES (?, ?, ?, 1, 'hoatDong')",
    )
    .bind(contract_id)
    .bind(tenant_id)
    .bind(today)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE phong SET trang_thai = 'hoatDong' WHERE ma_phong = ?")
        .bind(room_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    Ok("Contract created successfully")
}

async fn remove_tenant_from_room(
    State(s): State<AppState>,
    user: AuthUser,
    Path((room_id, tenant_id)): Path<(i32, i32)>,
) -> Response {
    match do_remove_tenant_from_room(&s, user.id, room_id, tenant_id).await {
        Ok(()) => v2("success", "Tenant removed from room successfully").into_response(),
        Err(e) => room_error("Failed to remove tenant from room", e),
    }
}

/// Khách đại diện rời phòng: chấm dứt hợp đồng, đóng mọi quan hệ khách – hợp đồng
/// và trả phòng (trong một transaction).
async fn do_remove_tenant_from_room(
    s: &AppState,
    manager_id: i32,
    room_id: i32,
    tenant_id: i32,
) -> AppResult<()> {
    own_room(&s.db, manager_id, room_id).await?;
    let today = Local::now().date_naive();
    let mut tx = s.db.begin().await?;

    let contract_ids: Vec<i32> = sqlx::query_scalar(
        "SELECT hdp.ma_hop_dong_phong FROM hop_dong_phong hdp \
         JOIN hop_dong_khach_thue hdkt ON hdkt.ma_hop_dong_phong = hdp.ma_hop_dong_phong \
         WHERE hdp.ma_phong = ? AND hdkt.ma_khach = ? AND hdkt.la_khach_dai_dien = 1 \
           AND hdkt.trang_thai = 'hoatDong' AND hdp.trang_thai = 'hoatDong' FOR UPDATE",
    )
    .bind(room_id)
    .bind(tenant_id)
    .fetch_all(&mut *tx)
    .await?;
    if contract_ids.is_empty() {
        return Err(AppError::not_found(
            "No active contract found for tenant in this room",
        ));
    }

    for id in &contract_ids {
        sqlx::query(
            "UPDATE hop_dong_khach_thue SET trang_thai = 'daRa', ngay_ra_o = ? \
             WHERE ma_hop_dong_phong = ? AND trang_thai = 'hoatDong'",
        )
        .bind(today)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        // Chấm dứt sớm: cắt ngày kết thúc về hôm nay; tiền cọc quyết toán sau bằng thanh lý
        sqlx::query(
            "UPDATE hop_dong_phong SET trang_thai = 'daXoa', \
             ngay_ket_thuc = IF(ngay_ket_thuc IS NULL OR ngay_ket_thuc > ?, ?, ngay_ket_thuc) \
             WHERE ma_hop_dong_phong = ?",
        )
        .bind(today)
        .bind(today)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }

    let remaining: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM hop_dong_phong WHERE ma_phong = ? AND trang_thai = 'hoatDong'",
    )
    .bind(room_id)
    .fetch_one(&mut *tx)
    .await?;
    if remaining == 0 {
        sqlx::query("UPDATE phong SET trang_thai = 'phongTrong' WHERE ma_phong = ? AND trang_thai = 'hoatDong'")
            .bind(room_id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
