//! Hình ảnh phòng (`/api/rooms/:id/images`).
//!
//! File ảnh lưu trên Cloudinary; bảng `phong_hinh_anh` lưu URL (công khai, tên ngẫu nhiên)
//! và `public_id` để xóa. Mỗi phòng có tối đa một ảnh đại diện.

use std::collections::HashMap;

use axum::{
    extract::{Multipart, Path, State},
    http::StatusCode,
    Json,
};
use chrono::NaiveDateTime;
use serde::Serialize;
use serde_json::Value;
use sqlx::{FromRow, MySql, MySqlPool, QueryBuilder};

use crate::{
    access::own_room,
    auth::AuthUser,
    config::CloudinaryConfig,
    error::{AppError, AppResult},
    response::{v2, v2_status},
    services::cloudinary::{self, UploadedImage},
    state::AppState,
};

/// Kích thước tối đa mỗi ảnh.
pub const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;
/// Số ảnh tối đa mỗi phòng.
pub const MAX_IMAGES_PER_ROOM: i64 = 10;

#[derive(Debug, Clone, FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HinhAnhPhong {
    pub ma_hinh_anh: i32,
    pub ma_phong: i32,
    pub duong_dan: String,
    pub la_anh_dai_dien: bool,
    pub thu_tu: i32,
    pub ngay_tao: NaiveDateTime,
}

const SELECT_IMAGES: &str =
    "SELECT ma_hinh_anh, ma_phong, duong_dan, la_anh_dai_dien, thu_tu, ngay_tao \
                             FROM phong_hinh_anh";

fn cloudinary_config(s: &AppState) -> AppResult<&CloudinaryConfig> {
    s.config.cloudinary.as_ref().ok_or_else(|| {
        AppError::Message(
            StatusCode::SERVICE_UNAVAILABLE,
            "Máy chủ chưa cấu hình Cloudinary (CLOUDINARY_URL) nên chưa tải được ảnh phòng".into(),
        )
    })
}

async fn room_images(db: &MySqlPool, room_id: i32) -> AppResult<Vec<HinhAnhPhong>> {
    let sql = format!(
        "{SELECT_IMAGES} WHERE ma_phong = ? ORDER BY la_anh_dai_dien DESC, thu_tu, ma_hinh_anh"
    );
    Ok(sqlx::query_as::<_, HinhAnhPhong>(&sql)
        .bind(room_id)
        .fetch_all(db)
        .await?)
}

pub async fn list_images(
    State(s): State<AppState>,
    user: AuthUser,
    Path(room_id): Path<i32>,
) -> AppResult<Json<Value>> {
    own_room(&s.db, user.legacy_owner_id, room_id).await?;
    Ok(v2("success", room_images(&s.db, room_id).await?))
}

struct PendingFile {
    bytes: Vec<u8>,
    mime: &'static str,
    name: String,
}

async fn read_files(multipart: &mut Multipart) -> AppResult<Vec<PendingFile>> {
    let mut files = Vec::new();
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::bad_request(format!("Không đọc được dữ liệu tải lên: {e}")))?
    {
        if !matches!(field.name(), Some("file") | Some("files")) {
            continue;
        }
        let name = field.file_name().unwrap_or("ảnh").to_string();
        let bytes = field
            .bytes()
            .await
            .map_err(|e| AppError::bad_request(format!("Không đọc được file {name}: {e}")))?;
        if bytes.is_empty() {
            continue;
        }
        if bytes.len() > MAX_IMAGE_BYTES {
            return Err(AppError::bad_request(format!(
                "Ảnh {name} vượt quá {} MB",
                MAX_IMAGE_BYTES / 1024 / 1024
            )));
        }
        let mime = cloudinary::detect_image_mime(&bytes).ok_or_else(|| {
            AppError::bad_request(format!(
                "File {name} không phải ảnh JPG, PNG, WEBP hoặc GIF"
            ))
        })?;
        files.push(PendingFile {
            bytes: bytes.to_vec(),
            mime,
            name,
        });
    }
    Ok(files)
}

async fn image_count(db: &MySqlPool, room_id: i32) -> AppResult<i64> {
    Ok(
        sqlx::query_scalar("SELECT COUNT(*) FROM phong_hinh_anh WHERE ma_phong = ?")
            .bind(room_id)
            .fetch_one(db)
            .await?,
    )
}

/// Xóa ảnh trên Cloudinary; lỗi chỉ ghi log vì bản ghi trong CSDL là nguồn chính.
async fn destroy_quietly(s: &AppState, cfg: &CloudinaryConfig, public_ids: &[String]) {
    for public_id in public_ids {
        if let Err(e) = cloudinary::destroy_image(&s.http, cfg, public_id).await {
            tracing::warn!("Không xóa được ảnh {public_id} trên Cloudinary: {e}");
        }
    }
}

pub async fn upload_images(
    State(s): State<AppState>,
    user: AuthUser,
    Path(room_id): Path<i32>,
    mut multipart: Multipart,
) -> AppResult<(StatusCode, Json<Value>)> {
    own_room(&s.db, user.legacy_owner_id, room_id).await?;
    let cfg = cloudinary_config(&s)?;
    let files = read_files(&mut multipart).await?;
    if files.is_empty() {
        return Err(AppError::bad_request("Chưa chọn ảnh nào (trường 'file')"));
    }
    // Kiểm tra sớm để khỏi tải lên Cloudinary rồi mới báo vượt giới hạn.
    let existing = image_count(&s.db, room_id).await?;
    if existing + files.len() as i64 > MAX_IMAGES_PER_ROOM {
        return Err(AppError::bad_request(format!(
            "Mỗi phòng tối đa {MAX_IMAGES_PER_ROOM} ảnh (hiện có {existing})"
        )));
    }

    let folder = format!("{}/rooms/{room_id}", cfg.folder);
    let mut uploaded: Vec<UploadedImage> = Vec::with_capacity(files.len());
    for file in &files {
        match cloudinary::upload_image(&s.http, cfg, &file.bytes, file.mime, &folder).await {
            Ok(image) => uploaded.push(image),
            Err(e) => {
                let ids: Vec<String> = uploaded.iter().map(|u| u.public_id.clone()).collect();
                destroy_quietly(&s, cfg, &ids).await;
                tracing::error!("Tải ảnh {} lên Cloudinary thất bại: {e}", file.name);
                return Err(AppError::Message(
                    StatusCode::BAD_GATEWAY,
                    format!("Không tải được ảnh {}: {e}", file.name),
                ));
            }
        }
    }

    let saved = save_uploaded(&s.db, room_id, &uploaded).await;
    if let Err(e) = saved {
        // CSDL không ghi được (vd. vượt giới hạn do tải đồng thời): dọn ảnh vừa tải lên.
        let ids: Vec<String> = uploaded.iter().map(|u| u.public_id.clone()).collect();
        destroy_quietly(&s, cfg, &ids).await;
        return Err(e);
    }
    Ok(v2_status(
        StatusCode::CREATED,
        "success",
        room_images(&s.db, room_id).await?,
    ))
}

async fn save_uploaded(db: &MySqlPool, room_id: i32, uploaded: &[UploadedImage]) -> AppResult<()> {
    let mut tx = db.begin().await?;
    // Khóa dòng phòng để hai lượt tải đồng thời không vượt giới hạn số ảnh.
    sqlx::query("SELECT ma_phong FROM phong WHERE ma_phong = ? FOR UPDATE")
        .bind(room_id)
        .execute(&mut *tx)
        .await?;
    let (count, max_order, has_cover): (i64, Option<i32>, Option<i64>) = sqlx::query_as(
        "SELECT COUNT(*), MAX(thu_tu), CAST(SUM(la_anh_dai_dien) AS SIGNED) \
         FROM phong_hinh_anh WHERE ma_phong = ?",
    )
    .bind(room_id)
    .fetch_one(&mut *tx)
    .await?;
    if count + uploaded.len() as i64 > MAX_IMAGES_PER_ROOM {
        return Err(AppError::bad_request(format!(
            "Mỗi phòng tối đa {MAX_IMAGES_PER_ROOM} ảnh (hiện có {count})"
        )));
    }
    let mut next_order = max_order.unwrap_or(0);
    let mut need_cover = has_cover.unwrap_or(0) == 0;
    let mut qb = QueryBuilder::<MySql>::new(
        "INSERT INTO phong_hinh_anh (ma_phong, duong_dan, public_id, la_anh_dai_dien, thu_tu) ",
    );
    qb.push_values(uploaded, |mut row, image| {
        next_order += 1;
        row.push_bind(room_id)
            .push_bind(image.secure_url.clone())
            .push_bind(image.public_id.clone())
            .push_bind(need_cover)
            .push_bind(next_order);
        need_cover = false;
    });
    qb.build().execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

pub async fn delete_image(
    State(s): State<AppState>,
    user: AuthUser,
    Path((room_id, image_id)): Path<(i32, i32)>,
) -> AppResult<Json<Value>> {
    own_room(&s.db, user.legacy_owner_id, room_id).await?;
    let mut tx = s.db.begin().await?;
    let row: Option<(String, bool)> = sqlx::query_as(
        "SELECT public_id, la_anh_dai_dien FROM phong_hinh_anh \
         WHERE ma_hinh_anh = ? AND ma_phong = ? FOR UPDATE",
    )
    .bind(image_id)
    .bind(room_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((public_id, was_cover)) = row else {
        return Err(AppError::not_found(format!(
            "không tìm thấy ảnh với id: {image_id}"
        )));
    };
    sqlx::query("DELETE FROM phong_hinh_anh WHERE ma_hinh_anh = ?")
        .bind(image_id)
        .execute(&mut *tx)
        .await?;
    if was_cover {
        // Chọn ảnh kế tiếp làm ảnh đại diện để phòng không mất ảnh hiển thị.
        sqlx::query(
            "UPDATE phong_hinh_anh SET la_anh_dai_dien = 1 WHERE ma_phong = ? \
             ORDER BY thu_tu, ma_hinh_anh LIMIT 1",
        )
        .bind(room_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    if let Some(cfg) = s.config.cloudinary.as_ref() {
        destroy_quietly(&s, cfg, &[public_id]).await;
    } else {
        tracing::warn!("Chưa cấu hình Cloudinary, ảnh {public_id} chưa được xóa trên Cloudinary");
    }
    Ok(v2("success", room_images(&s.db, room_id).await?))
}

pub async fn set_cover(
    State(s): State<AppState>,
    user: AuthUser,
    Path((room_id, image_id)): Path<(i32, i32)>,
) -> AppResult<Json<Value>> {
    own_room(&s.db, user.legacy_owner_id, room_id).await?;
    let mut tx = s.db.begin().await?;
    let exists: Option<i32> = sqlx::query_scalar(
        "SELECT ma_hinh_anh FROM phong_hinh_anh WHERE ma_hinh_anh = ? AND ma_phong = ? FOR UPDATE",
    )
    .bind(image_id)
    .bind(room_id)
    .fetch_optional(&mut *tx)
    .await?;
    if exists.is_none() {
        return Err(AppError::not_found(format!(
            "không tìm thấy ảnh với id: {image_id}"
        )));
    }
    sqlx::query("UPDATE phong_hinh_anh SET la_anh_dai_dien = (ma_hinh_anh = ?) WHERE ma_phong = ?")
        .bind(image_id)
        .bind(room_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(v2("success", room_images(&s.db, room_id).await?))
}

/// Ảnh đại diện và số ảnh của nhiều phòng (dùng khi liệt kê phòng).
pub async fn covers_for_rooms(
    db: &MySqlPool,
    room_ids: &[i32],
) -> AppResult<HashMap<i32, (Option<String>, i64)>> {
    let mut map = HashMap::new();
    if room_ids.is_empty() {
        return Ok(map);
    }
    let mut qb = QueryBuilder::<MySql>::new(
        "SELECT ma_phong, \
                MAX(CASE WHEN la_anh_dai_dien = 1 THEN duong_dan END) AS anh_dai_dien, \
                COUNT(*) AS so_anh \
         FROM phong_hinh_anh WHERE ma_phong IN (",
    );
    let mut sep = qb.separated(", ");
    for id in room_ids {
        sep.push_bind(*id);
    }
    sep.push_unseparated(") GROUP BY ma_phong");
    let rows: Vec<(i32, Option<String>, i64)> = qb.build_query_as().fetch_all(db).await?;
    for (room_id, cover, count) in rows {
        map.insert(room_id, (cover, count));
    }
    Ok(map)
}
