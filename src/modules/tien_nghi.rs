//! Danh mục tiện nghi phòng (`/api/rooms/amenities`) và liên kết phòng – tiện nghi.
//!
//! Danh mục "bán cố định": tiện nghi có `ma_quan_ly IS NULL` là mặc định của hệ thống,
//! mọi chủ trọ đều thấy và không xóa được; chủ trọ có thể thêm tiện nghi riêng.

use std::collections::{HashMap, HashSet};

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{FromRow, MySql, MySqlPool, QueryBuilder, Transaction};

use crate::{
    auth::AuthUser,
    error::{AppError, AppResult},
    extract::JsonBody,
    response::{v2, v2_status},
    state::AppState,
};

const MAX_NAME_CHARS: usize = 80;
/// Giới hạn số tiện nghi riêng mỗi chủ trọ để tránh lạm dụng.
const MAX_CUSTOM_PER_MANAGER: i64 = 100;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TienNghi {
    pub ma_tien_nghi: i32,
    pub ten_tien_nghi: String,
    /// `true` nếu là tiện nghi mặc định của hệ thống (không xóa được).
    pub mac_dinh: bool,
    pub thu_tu: i32,
}

#[derive(FromRow)]
struct TienNghiRow {
    ma_tien_nghi: i32,
    ten_tien_nghi: String,
    ma_quan_ly: Option<i32>,
    thu_tu: i32,
}

impl From<TienNghiRow> for TienNghi {
    fn from(r: TienNghiRow) -> Self {
        TienNghi {
            ma_tien_nghi: r.ma_tien_nghi,
            ten_tien_nghi: r.ten_tien_nghi,
            mac_dinh: r.ma_quan_ly.is_none(),
            thu_tu: r.thu_tu,
        }
    }
}

/// Tiện nghi gắn với một phòng (dùng trong response phòng).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TienNghiPhong {
    pub ma_tien_nghi: i32,
    pub ten_tien_nghi: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TienNghiRequest {
    #[serde(default)]
    ten_tien_nghi: Option<String>,
}

/// Tiện nghi mà chủ trọ được phép thấy / gắn vào phòng.
const VISIBLE: &str = "(tn.ma_quan_ly IS NULL OR tn.ma_quan_ly = ?)";

pub async fn list_amenities(State(s): State<AppState>, user: AuthUser) -> AppResult<Json<Value>> {
    let sql = format!(
        "SELECT tn.ma_tien_nghi, tn.ten_tien_nghi, tn.ma_quan_ly, tn.thu_tu \
         FROM tien_nghi tn WHERE {VISIBLE} \
         ORDER BY (tn.ma_quan_ly IS NULL) DESC, tn.thu_tu, tn.ten_tien_nghi"
    );
    let rows: Vec<TienNghi> = sqlx::query_as::<_, TienNghiRow>(&sql)
        .bind(user.legacy_owner_id)
        .fetch_all(&s.db)
        .await?
        .into_iter()
        .map(TienNghi::from)
        .collect();
    Ok(v2("success", rows))
}

pub async fn create_amenity(
    State(s): State<AppState>,
    user: AuthUser,
    JsonBody(req): JsonBody<TienNghiRequest>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let name = req
        .ten_tien_nghi
        .as_deref()
        .map(|n| n.split_whitespace().collect::<Vec<_>>().join(" "))
        .unwrap_or_default();
    if name.is_empty() {
        return Err(AppError::bad_request("Tên tiện nghi không được để trống"));
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(AppError::bad_request(format!(
            "Tên tiện nghi tối đa {MAX_NAME_CHARS} ký tự"
        )));
    }

    // Không cho trùng tên (không phân biệt hoa thường) với tiện nghi mặc định hoặc của chính mình.
    let sql = format!(
        "SELECT COUNT(*) FROM tien_nghi tn WHERE {VISIBLE} AND LOWER(tn.ten_tien_nghi) = LOWER(?)"
    );
    let duplicates: i64 = sqlx::query_scalar(&sql)
        .bind(user.legacy_owner_id)
        .bind(&name)
        .fetch_one(&s.db)
        .await?;
    if duplicates > 0 {
        return Err(AppError::conflict(format!("Tiện nghi đã tồn tại: {name}")));
    }
    let own_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tien_nghi WHERE ma_quan_ly = ?")
        .bind(user.legacy_owner_id)
        .fetch_one(&s.db)
        .await?;
    if own_count >= MAX_CUSTOM_PER_MANAGER {
        return Err(AppError::bad_request(format!(
            "Mỗi chủ trọ được thêm tối đa {MAX_CUSTOM_PER_MANAGER} tiện nghi riêng"
        )));
    }

    let result = sqlx::query(
        "INSERT INTO tien_nghi (ten_tien_nghi, ma_quan_ly, thu_tu) VALUES (?, ?, 1000)",
    )
    .bind(&name)
    .bind(user.legacy_owner_id)
    .execute(&s.db)
    .await?;
    let created = TienNghi {
        ma_tien_nghi: result.last_insert_id() as i32,
        ten_tien_nghi: name,
        mac_dinh: false,
        thu_tu: 1000,
    };
    Ok(v2_status(StatusCode::CREATED, "success", created))
}

/// Xóa tiện nghi riêng; liên kết với các phòng bị xóa theo (ON DELETE CASCADE).
pub async fn delete_amenity(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Json<Value>> {
    let owner: Option<Option<i32>> =
        sqlx::query_scalar("SELECT ma_quan_ly FROM tien_nghi WHERE ma_tien_nghi = ?")
            .bind(id)
            .fetch_optional(&s.db)
            .await?;
    match owner {
        Some(Some(owner)) if owner == user.legacy_owner_id => {}
        Some(None) => {
            return Err(AppError::bad_request(
                "Không thể xóa tiện nghi mặc định của hệ thống",
            ))
        }
        _ => {
            return Err(AppError::not_found(format!(
                "không tìm thấy tiện nghi với id: {id}"
            )))
        }
    }
    sqlx::query("DELETE FROM tien_nghi WHERE ma_tien_nghi = ? AND ma_quan_ly = ?")
        .bind(id)
        .bind(user.legacy_owner_id)
        .execute(&s.db)
        .await?;
    Ok(v2("success", Value::Null))
}

/// Ghi lại toàn bộ tiện nghi của phòng. Bỏ qua id trùng; id không thuộc quyền chủ trọ thì báo lỗi.
pub async fn replace_room_amenities(
    tx: &mut Transaction<'_, MySql>,
    manager_id: i32,
    room_id: i32,
    ids: &[i32],
) -> AppResult<()> {
    let unique: Vec<i32> = ids
        .iter()
        .copied()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();

    if !unique.is_empty() {
        let mut qb = QueryBuilder::<MySql>::new(
            "SELECT COUNT(*) FROM tien_nghi tn WHERE (tn.ma_quan_ly IS NULL OR tn.ma_quan_ly = ",
        );
        qb.push_bind(manager_id).push(") AND tn.ma_tien_nghi IN (");
        let mut sep = qb.separated(", ");
        for id in &unique {
            sep.push_bind(*id);
        }
        sep.push_unseparated(")");
        let valid: i64 = qb.build_query_scalar().fetch_one(&mut **tx).await?;
        if valid != unique.len() as i64 {
            return Err(AppError::bad_request(
                "Danh sách tiện nghi có mục không tồn tại hoặc không thuộc quyền của bạn",
            ));
        }
    }

    sqlx::query("DELETE FROM phong_tien_nghi WHERE ma_phong = ?")
        .bind(room_id)
        .execute(&mut **tx)
        .await?;
    if !unique.is_empty() {
        let mut qb =
            QueryBuilder::<MySql>::new("INSERT INTO phong_tien_nghi (ma_phong, ma_tien_nghi) ");
        qb.push_values(&unique, |mut row, id| {
            row.push_bind(room_id).push_bind(*id);
        });
        qb.build().execute(&mut **tx).await?;
    }
    Ok(())
}

#[derive(FromRow)]
struct RoomAmenityRow {
    ma_phong: i32,
    ma_tien_nghi: i32,
    ten_tien_nghi: String,
}

/// Tiện nghi của nhiều phòng trong một truy vấn (tránh N+1 khi liệt kê phòng).
pub async fn amenities_for_rooms(
    db: &MySqlPool,
    room_ids: &[i32],
) -> AppResult<HashMap<i32, Vec<TienNghiPhong>>> {
    let mut map: HashMap<i32, Vec<TienNghiPhong>> = HashMap::new();
    if room_ids.is_empty() {
        return Ok(map);
    }
    let mut qb = QueryBuilder::<MySql>::new(
        "SELECT ptn.ma_phong, tn.ma_tien_nghi, tn.ten_tien_nghi \
         FROM phong_tien_nghi ptn JOIN tien_nghi tn ON tn.ma_tien_nghi = ptn.ma_tien_nghi \
         WHERE ptn.ma_phong IN (",
    );
    let mut sep = qb.separated(", ");
    for id in room_ids {
        sep.push_bind(*id);
    }
    sep.push_unseparated(") ORDER BY (tn.ma_quan_ly IS NULL) DESC, tn.thu_tu, tn.ten_tien_nghi");
    let rows = qb.build_query_as::<RoomAmenityRow>().fetch_all(db).await?;
    for row in rows {
        map.entry(row.ma_phong).or_default().push(TienNghiPhong {
            ma_tien_nghi: row.ma_tien_nghi,
            ten_tien_nghi: row.ten_tien_nghi,
        });
    }
    Ok(map)
}
