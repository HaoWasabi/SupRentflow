//! Kiểm tra quyền sở hữu dữ liệu theo chủ trọ (người quản lý).
//!
//! Mọi bản ghi nghiệp vụ đều thuộc về một tài khoản quản lý:
//! - `phong.ma_quan_ly`
//! - `khach_thue.ma_nguoi_quan_ly`
//! - `hop_dong_phong.ma_quan_ly`
//! - `hoa_don` -> `hop_dong_phong.ma_quan_ly`
//! - `phieu_thu` -> `hoa_don` -> `hop_dong_phong.ma_quan_ly`
//! - `su_dung_dich_vu` -> `phong.ma_quan_ly`
//!
//! Khi bản ghi không tồn tại hoặc thuộc người khác, trả về 404 giống nhau
//! để không lộ thông tin bản ghi của chủ trọ khác.

use sqlx::MySqlPool;

use crate::error::{AppError, AppResult};

async fn exists(db: &MySqlPool, sql: &str, id: i32, user_id: i32) -> AppResult<bool> {
    let count: i64 = sqlx::query_scalar(sql)
        .bind(id)
        .bind(user_id)
        .fetch_one(db)
        .await?;
    Ok(count > 0)
}

async fn ensure(db: &MySqlPool, sql: &str, id: i32, user_id: i32, what: &str) -> AppResult<()> {
    if exists(db, sql, id, user_id).await? {
        Ok(())
    } else {
        Err(AppError::not_found(format!(
            "không tìm thấy {what} với id: {id}"
        )))
    }
}

pub async fn own_room(db: &MySqlPool, user_id: i32, room_id: i32) -> AppResult<()> {
    ensure(
        db,
        "SELECT COUNT(*) FROM phong WHERE ma_phong = ? AND ma_quan_ly = ?",
        room_id,
        user_id,
        "phòng",
    )
    .await
}

pub async fn own_tenant(db: &MySqlPool, user_id: i32, tenant_id: i32) -> AppResult<()> {
    ensure(
        db,
        "SELECT COUNT(*) FROM khach_thue WHERE ma_khach = ? AND ma_nguoi_quan_ly = ?",
        tenant_id,
        user_id,
        "khách thuê",
    )
    .await
}

pub async fn own_contract(db: &MySqlPool, user_id: i32, contract_id: i32) -> AppResult<()> {
    ensure(
        db,
        "SELECT COUNT(*) FROM hop_dong_phong WHERE ma_hop_dong_phong = ? AND ma_quan_ly = ?",
        contract_id,
        user_id,
        "hợp đồng phòng",
    )
    .await
}

pub async fn own_invoice(db: &MySqlPool, user_id: i32, invoice_id: i32) -> AppResult<()> {
    ensure(
        db,
        "SELECT COUNT(*) FROM hoa_don hd \
         JOIN hop_dong_phong hdp ON hdp.ma_hop_dong_phong = hd.ma_hop_dong_phong \
         WHERE hd.ma_hoa_don = ? AND hdp.ma_quan_ly = ?",
        invoice_id,
        user_id,
        "hóa đơn",
    )
    .await
}

pub async fn own_receipt(db: &MySqlPool, user_id: i32, receipt_id: i32) -> AppResult<()> {
    ensure(
        db,
        "SELECT COUNT(*) FROM phieu_thu pt \
         JOIN hoa_don hd ON hd.ma_hoa_don = pt.ma_hoa_don \
         JOIN hop_dong_phong hdp ON hdp.ma_hop_dong_phong = hd.ma_hop_dong_phong \
         WHERE pt.ma_phieu_thu = ? AND hdp.ma_quan_ly = ?",
        receipt_id,
        user_id,
        "phiếu thu",
    )
    .await
}

pub async fn own_usage(db: &MySqlPool, user_id: i32, usage_id: i32) -> AppResult<()> {
    ensure(
        db,
        "SELECT COUNT(*) FROM su_dung_dich_vu s JOIN phong p ON p.ma_phong = s.phong_ma_phong \
         WHERE s.id = ? AND p.ma_quan_ly = ?",
        usage_id,
        user_id,
        "sử dụng dịch vụ",
    )
    .await
}
