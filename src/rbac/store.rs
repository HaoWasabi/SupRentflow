//! Truy cập CSDL dùng chung cho RBAC: nạp ngữ cảnh thành viên, tạo workspace, đồng bộ danh mục quyền.
//!
//! Quyền được đọc từ CSDL ở MỖI request (không cache, không đưa vào JWT) nên thu hồi quyền,
//! đổi vai trò hoặc khóa thành viên có hiệu lực ngay ở request kế tiếp.

use std::collections::BTreeSet;

use sqlx::{FromRow, MySql, MySqlConnection, MySqlPool, Transaction};

use crate::{
    error::{AppError, AppResult},
    rbac::{
        catalog::{all_permission_codes, is_valid_permission, PERMISSIONS, ROLE_TEMPLATES},
        guard::{RoleKind, RoleView},
    },
};

/// Ngữ cảnh của một thành viên đang hoạt động.
#[derive(Debug, Clone)]
pub struct MemberContext {
    pub member_id: i32,
    pub workspace_id: i32,
    /// `ma_quan_ly` / `ma_nguoi_quan_ly` của dữ liệu cũ thuộc workspace này.
    pub legacy_owner_id: i32,
    pub role_id: i32,
    pub role_name: String,
    pub role_kind: RoleKind,
    pub permissions: BTreeSet<String>,
}

#[derive(FromRow)]
struct MemberRow {
    ma_thanh_vien: i32,
    ma_khong_gian: i32,
    ma_chu_so_huu_cu: i32,
    ma_vai_tro: i32,
    ten: String,
    loai: String,
}

fn full_catalog() -> BTreeSet<String> {
    all_permission_codes().map(str::to_string).collect()
}

/// Quyền hiện có của một vai trò. OWNER luôn có toàn bộ danh mục; mã không còn trong danh mục bị bỏ qua.
pub async fn role_permissions(
    conn: &mut MySqlConnection,
    role_id: i32,
    kind: RoleKind,
) -> AppResult<BTreeSet<String>> {
    if kind == RoleKind::Owner {
        return Ok(full_catalog());
    }
    let codes: Vec<String> =
        sqlx::query_scalar("SELECT ma_quyen FROM vai_tro_quyen WHERE ma_vai_tro = ?")
            .bind(role_id)
            .fetch_all(&mut *conn)
            .await?;
    Ok(codes
        .into_iter()
        .filter(|c| is_valid_permission(c))
        .collect())
}

/// Ngữ cảnh của tài khoản, hoặc `None` nếu không phải thành viên đang hoạt động của workspace đang hoạt động
/// (đóng theo mặc định: thiếu vai trò cũng là `None`).
pub async fn load_member_context(
    db: &MySqlPool,
    account_id: i32,
) -> AppResult<Option<MemberContext>> {
    let mut conn = db.acquire().await?;
    let row: Option<MemberRow> = sqlx::query_as(
        "SELECT m.ma_thanh_vien, m.ma_khong_gian, w.ma_chu_so_huu_cu, r.ma_vai_tro, r.ten, r.loai \
         FROM thanh_vien_khong_gian m \
         JOIN khong_gian_lam_viec w ON w.ma_khong_gian = m.ma_khong_gian \
         JOIN thanh_vien_vai_tro tv ON tv.ma_thanh_vien = m.ma_thanh_vien \
         JOIN vai_tro r ON r.ma_vai_tro = tv.ma_vai_tro AND r.ma_khong_gian = m.ma_khong_gian \
         WHERE m.ma_tai_khoan = ? AND m.trang_thai = 'hoatDong' AND w.trang_thai = 'hoatDong'",
    )
    .bind(account_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let kind = RoleKind::parse(&row.loai);
    let permissions = role_permissions(&mut conn, row.ma_vai_tro, kind).await?;
    Ok(Some(MemberContext {
        member_id: row.ma_thanh_vien,
        workspace_id: row.ma_khong_gian,
        legacy_owner_id: row.ma_chu_so_huu_cu,
        role_id: row.ma_vai_tro,
        role_name: row.ten,
        role_kind: kind,
        permissions,
    }))
}

/// Nạp vai trò theo id, CHỈ trong workspace chỉ định (id của workspace khác coi như không tồn tại).
pub async fn load_role(
    conn: &mut MySqlConnection,
    workspace_id: i32,
    role_id: i32,
) -> AppResult<Option<RoleView>> {
    let row: Option<(i32, String)> = sqlx::query_as(
        "SELECT ma_vai_tro, loai FROM vai_tro WHERE ma_vai_tro = ? AND ma_khong_gian = ?",
    )
    .bind(role_id)
    .bind(workspace_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((id, loai)) = row else {
        return Ok(None);
    };
    let kind = RoleKind::parse(&loai);
    let permissions = role_permissions(&mut *conn, id, kind).await?;
    Ok(Some(RoleView {
        id,
        kind,
        permissions,
    }))
}

/// Đặt toàn bộ quyền của vai trò (xóa rồi chèn lại) trong cùng transaction.
pub async fn replace_role_permissions(
    tx: &mut Transaction<'_, MySql>,
    role_id: i32,
    permissions: &BTreeSet<String>,
) -> AppResult<()> {
    sqlx::query("DELETE FROM vai_tro_quyen WHERE ma_vai_tro = ?")
        .bind(role_id)
        .execute(&mut **tx)
        .await?;
    for code in permissions {
        sqlx::query("INSERT INTO vai_tro_quyen (ma_vai_tro, ma_quyen) VALUES (?, ?)")
            .bind(role_id)
            .bind(code)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

/// Tạo workspace mới cho một tài khoản: workspace, vai trò OWNER + 4 vai trò mẫu,
/// thành viên Chủ sở hữu và gán vai trò OWNER. Dùng khi đăng ký / OAuth lần đầu.
/// `ma_chu_so_huu_cu` = `account_id` để mọi truy vấn cũ theo `ma_quan_ly` tiếp tục đúng.
pub async fn create_workspace_for_owner(
    tx: &mut Transaction<'_, MySql>,
    account_id: i32,
    name: &str,
) -> AppResult<i32> {
    let ws = sqlx::query(
        "INSERT INTO khong_gian_lam_viec (ten, ma_chu_so_huu_cu, ma_chu_so_huu) VALUES (?, ?, ?)",
    )
    .bind(name)
    .bind(account_id)
    .bind(account_id)
    .execute(&mut **tx)
    .await?
    .last_insert_id() as i32;

    let mut owner_role_id = 0;
    for t in ROLE_TEMPLATES {
        let role_id = sqlx::query(
            "INSERT INTO vai_tro (ma_khong_gian, ten, mo_ta, loai, ma_mau) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(ws)
        .bind(t.name)
        .bind(t.description)
        .bind(t.kind)
        .bind(t.code)
        .execute(&mut **tx)
        .await?
        .last_insert_id() as i32;
        if t.kind == "OWNER" {
            owner_role_id = role_id;
        }
        for code in t.permissions {
            sqlx::query("INSERT INTO vai_tro_quyen (ma_vai_tro, ma_quyen) VALUES (?, ?)")
                .bind(role_id)
                .bind(code)
                .execute(&mut **tx)
                .await?;
        }
    }

    let member_id = sqlx::query(
        "INSERT INTO thanh_vien_khong_gian (ma_khong_gian, ma_tai_khoan, trang_thai) \
         VALUES (?, ?, 'hoatDong')",
    )
    .bind(ws)
    .bind(account_id)
    .execute(&mut **tx)
    .await?
    .last_insert_id() as i32;
    sqlx::query(
        "INSERT INTO thanh_vien_vai_tro (ma_thanh_vien, ma_khong_gian, ma_vai_tro) VALUES (?, ?, ?)",
    )
    .bind(member_id)
    .bind(ws)
    .bind(owner_role_id)
    .execute(&mut **tx)
    .await?;
    Ok(ws)
}

/// Tên workspace mặc định từ thông tin tài khoản.
pub fn default_workspace_name(full_name: Option<&str>, email: &str) -> String {
    full_name
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(email)
        .chars()
        .take(255)
        .collect()
}

/// Kiểm tra migration V4 đã chạy, đồng bộ danh mục quyền và tạo workspace cho tài khoản còn thiếu.
/// Gọi một lần khi khởi động.
pub async fn bootstrap(db: &MySqlPool) -> AppResult<()> {
    sqlx::query("SELECT 1 FROM khong_gian_lam_viec LIMIT 1")
        .fetch_optional(db)
        .await
        .map_err(|e| {
            AppError::internal(format!(
                "Chưa có bảng workspace. Hãy chạy migrations/v4_workspace_rbac.sql trước khi khởi động ({e})"
            ))
        })?;

    for def in PERMISSIONS {
        sqlx::query(
            "INSERT INTO quyen (ma_quyen, nhom, mo_ta) VALUES (?, ?, ?) \
             ON DUPLICATE KEY UPDATE nhom = VALUES(nhom), mo_ta = VALUES(mo_ta)",
        )
        .bind(def.code)
        .bind(def.group)
        .bind(def.description)
        .execute(db)
        .await?;
    }

    // Tài khoản chưa có workspace (ví dụ tạo bởi bản cũ chạy song song lúc migrate).
    let orphans: Vec<(i32, Option<String>, String)> = sqlx::query_as(
        "SELECT tk.ma_tai_khoan, tk.ho_ten, tk.email FROM tai_khoan tk \
         WHERE NOT EXISTS (SELECT 1 FROM thanh_vien_khong_gian m WHERE m.ma_tai_khoan = tk.ma_tai_khoan) \
           AND NOT EXISTS (SELECT 1 FROM khong_gian_lam_viec w WHERE w.ma_chu_so_huu_cu = tk.ma_tai_khoan)",
    )
    .fetch_all(db)
    .await?;
    for (id, ho_ten, email) in orphans {
        let mut tx = db.begin().await?;
        let name = default_workspace_name(ho_ten.as_deref(), &email);
        create_workspace_for_owner(&mut tx, id, &name).await?;
        tx.commit().await?;
        tracing::info!("Đã tạo workspace cho tài khoản {id} còn thiếu");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_workspace_name_prefers_full_name() {
        assert_eq!(
            default_workspace_name(Some(" Nguyễn A "), "a@x.vn"),
            "Nguyễn A"
        );
        assert_eq!(default_workspace_name(Some("  "), "a@x.vn"), "a@x.vn");
        assert_eq!(default_workspace_name(None, "a@x.vn"), "a@x.vn");
    }
}
