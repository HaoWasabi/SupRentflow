//! API quản trị workspace (`/api/workspace`): thành viên, vai trò, lời mời, chuyển quyền sở hữu, nhật ký.
//!
//! Mọi truy vấn lọc theo `user.workspace_id` (suy ra từ CSDL). Id thành viên / vai trò / lời mời từ client
//! luôn được ghép với `ma_khong_gian`; id của workspace khác trả 404 như id không tồn tại.
//! Quy tắc chống nâng quyền nằm ở [`crate::rbac::guard`].

use std::collections::{BTreeMap, BTreeSet};

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{delete, get, post, put},
    Json, Router,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{Duration, Local, NaiveDateTime};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, MySql, Transaction};

use crate::{
    auth::{hash_password, verify_password, AuthUser},
    error::{AppError, AppResult},
    extract::JsonBody,
    modules::tai_khoan::{find_by_id, TaiKhoanDto},
    rbac::{
        audit,
        catalog::PERMISSIONS,
        guard::{self, Actor, RoleKind, RoleView},
        store,
    },
    response::{v2, v2_status},
    state::AppState,
};

/// Lời mời hết hạn sau 72 giờ.
const INVITATION_TTL_HOURS: i64 = 72;
const MIN_PASSWORD_LEN: usize = 8;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/me", get(me))
        .route("/permissions", get(list_permissions))
        .route("/roles", get(list_roles).post(create_role))
        .route(
            "/roles/:id",
            get(get_role).put(update_role).delete(delete_role),
        )
        .route("/members", get(list_members))
        .route("/members/:id/role", put(assign_role))
        .route("/members/:id/deactivate", post(deactivate_member))
        .route("/members/:id/activate", post(activate_member))
        .route(
            "/invitations",
            get(list_invitations).post(create_invitation),
        )
        .route("/invitations/:id", delete(revoke_invitation))
        .route("/ownership/transfer", post(transfer_ownership))
        .route("/audit", get(list_audit))
}

fn actor(user: &AuthUser) -> Actor<'_> {
    Actor {
        account_id: user.actor_id,
        member_id: user.member_id,
        is_owner: user.is_owner,
        permissions: &user.permissions,
    }
}

fn now() -> NaiveDateTime {
    Local::now().naive_local()
}

fn role_not_found() -> AppError {
    AppError::not_found("Không tìm thấy vai trò")
}

fn member_not_found() -> AppError {
    AppError::not_found("Không tìm thấy thành viên")
}

// ============================================================================
// Token lời mời: dùng một lần, chỉ lưu SHA-256
// ============================================================================

/// Sinh token 256-bit ngẫu nhiên (base64url) và bản băm SHA-256 (hex) để lưu.
pub fn new_invitation_token() -> (String, String) {
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    let token = URL_SAFE_NO_PAD.encode(bytes);
    let hash = hash_token(&token);
    (token, hash)
}

pub fn hash_token(token: &str) -> String {
    Sha256::digest(token.trim().as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn normalize_email(raw: &str) -> AppResult<String> {
    let email = raw.trim().to_lowercase();
    let valid = email.len() <= 255
        && !email.chars().any(char::is_whitespace)
        && email
            .split_once('@')
            .is_some_and(|(local, domain)| !local.is_empty() && domain.contains('.'));
    if valid {
        Ok(email)
    } else {
        Err(AppError::bad_request("Email không hợp lệ"))
    }
}

// ============================================================================
// GET /api/workspace/me, /permissions
// ============================================================================

/// Thông tin workspace + vai trò + quyền hiện tại. Frontend dùng để ẩn/hiện chức năng
/// (chỉ để trải nghiệm: backend vẫn kiểm tra từng request).
async fn me(State(s): State<AppState>, user: AuthUser) -> AppResult<Json<Value>> {
    let (name, owner_account): (String, i32) = sqlx::query_as(
        "SELECT ten, ma_chu_so_huu FROM khong_gian_lam_viec WHERE ma_khong_gian = ?",
    )
    .bind(user.workspace_id)
    .fetch_one(&s.db)
    .await?;
    Ok(v2(
        "success",
        json!({
            "workspace": { "id": user.workspace_id, "name": name, "ownerAccountId": owner_account },
            "member": { "id": user.member_id, "accountId": user.actor_id, "email": user.email },
            "role": { "id": user.role_id, "name": user.role_name, "isOwner": user.is_owner },
            "permissions": user.permissions.iter().collect::<Vec<_>>(),
        }),
    ))
}

async fn list_permissions() -> Json<Value> {
    v2(
        "success",
        PERMISSIONS
            .iter()
            .map(|d| json!({ "code": d.code, "group": d.group, "description": d.description }))
            .collect::<Vec<_>>(),
    )
}

// ============================================================================
// Vai trò
// ============================================================================

#[derive(FromRow)]
struct RoleRow {
    ma_vai_tro: i32,
    ten: String,
    mo_ta: Option<String>,
    loai: String,
    ma_mau: Option<String>,
    so_thanh_vien: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RoleDto {
    id: i32,
    name: String,
    description: Option<String>,
    kind: &'static str,
    template_code: Option<String>,
    member_count: i64,
    permissions: Vec<String>,
    /// Gợi ý cho giao diện; backend vẫn kiểm tra khi sửa/xóa.
    editable: bool,
}

fn kind_label(kind: RoleKind) -> &'static str {
    match kind {
        RoleKind::Owner => "owner",
        RoleKind::Sample => "sample",
        RoleKind::Custom => "custom",
    }
}

const ROLE_SELECT: &str = "SELECT r.ma_vai_tro, r.ten, r.mo_ta, r.loai, r.ma_mau, \
     (SELECT COUNT(*) FROM thanh_vien_vai_tro tv WHERE tv.ma_vai_tro = r.ma_vai_tro) AS so_thanh_vien \
     FROM vai_tro r";

async fn roles_with_permissions(
    s: &AppState,
    workspace_id: i32,
    only_role: Option<i32>,
) -> AppResult<Vec<RoleDto>> {
    let rows: Vec<RoleRow> = sqlx::query_as(&format!(
        "{ROLE_SELECT} WHERE r.ma_khong_gian = ? AND (? IS NULL OR r.ma_vai_tro = ?) \
         ORDER BY FIELD(r.loai, 'OWNER', 'MAU', 'TUY_CHINH'), r.ten"
    ))
    .bind(workspace_id)
    .bind(only_role)
    .bind(only_role)
    .fetch_all(&s.db)
    .await?;

    let perm_rows: Vec<(i32, String)> = sqlx::query_as(
        "SELECT vq.ma_vai_tro, vq.ma_quyen FROM vai_tro_quyen vq \
         JOIN vai_tro r ON r.ma_vai_tro = vq.ma_vai_tro WHERE r.ma_khong_gian = ?",
    )
    .bind(workspace_id)
    .fetch_all(&s.db)
    .await?;
    let mut by_role: BTreeMap<i32, BTreeSet<String>> = BTreeMap::new();
    for (role_id, code) in perm_rows {
        if crate::rbac::catalog::is_valid_permission(&code) {
            by_role.entry(role_id).or_default().insert(code);
        }
    }

    Ok(rows
        .into_iter()
        .map(|r| {
            let kind = RoleKind::parse(&r.loai);
            let permissions: Vec<String> = if kind == RoleKind::Owner {
                crate::rbac::catalog::all_permission_codes()
                    .map(str::to_string)
                    .collect()
            } else {
                by_role
                    .remove(&r.ma_vai_tro)
                    .unwrap_or_default()
                    .into_iter()
                    .collect()
            };
            RoleDto {
                id: r.ma_vai_tro,
                name: r.ten,
                description: r.mo_ta,
                kind: kind_label(kind),
                template_code: r.ma_mau,
                member_count: r.so_thanh_vien,
                permissions,
                editable: kind != RoleKind::Owner,
            }
        })
        .collect())
}

async fn list_roles(State(s): State<AppState>, user: AuthUser) -> AppResult<Json<Value>> {
    Ok(v2(
        "success",
        roles_with_permissions(&s, user.workspace_id, None).await?,
    ))
}

async fn get_role(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Json<Value>> {
    let role = roles_with_permissions(&s, user.workspace_id, Some(id))
        .await?
        .into_iter()
        .next()
        .ok_or_else(role_not_found)?;
    Ok(v2("success", role))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleRequest {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    permissions: Option<Vec<String>>,
}

fn clean_description(d: Option<String>) -> AppResult<Option<String>> {
    let d = d.map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    if d.as_ref().is_some_and(|v| v.chars().count() > 255) {
        return Err(AppError::bad_request("Mô tả tối đa 255 ký tự"));
    }
    Ok(d)
}

async fn create_role(
    State(s): State<AppState>,
    user: AuthUser,
    JsonBody(req): JsonBody<RoleRequest>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let name = guard::validate_role_name(req.name.as_deref().unwrap_or_default())?;
    let description = clean_description(req.description)?;
    let permissions = guard::validate_permission_codes(&req.permissions.unwrap_or_default())?;
    guard::ensure_can_grant(&actor(&user), &permissions)?;

    let mut tx = s.db.begin().await?;
    let role_id = sqlx::query(
        "INSERT INTO vai_tro (ma_khong_gian, ten, mo_ta, loai) VALUES (?, ?, ?, 'TUY_CHINH')",
    )
    .bind(user.workspace_id)
    .bind(&name)
    .bind(&description)
    .execute(&mut *tx)
    .await?
    .last_insert_id() as i32;
    store::replace_role_permissions(&mut tx, role_id, &permissions).await?;
    audit::record(
        &mut tx,
        user.workspace_id,
        Some(user.actor_id),
        "role.create",
        "role",
        Some(role_id.to_string()),
        json!({ "name": name, "permissions": permissions }),
    )
    .await?;
    tx.commit().await?;

    let role = roles_with_permissions(&s, user.workspace_id, Some(role_id))
        .await?
        .into_iter()
        .next()
        .ok_or_else(role_not_found)?;
    Ok(v2_status(StatusCode::CREATED, "success", role))
}

/// Khóa dòng vai trò trong workspace và trả `(RoleView, tên cũ)`; 404 nếu không thuộc workspace.
async fn lock_role(
    tx: &mut Transaction<'_, MySql>,
    workspace_id: i32,
    role_id: i32,
) -> AppResult<(RoleView, String)> {
    let name: Option<String> = sqlx::query_scalar(
        "SELECT ten FROM vai_tro WHERE ma_vai_tro = ? AND ma_khong_gian = ? FOR UPDATE",
    )
    .bind(role_id)
    .bind(workspace_id)
    .fetch_optional(&mut **tx)
    .await?;
    let name = name.ok_or_else(role_not_found)?;
    let view = store::load_role(tx, workspace_id, role_id)
        .await?
        .ok_or_else(role_not_found)?;
    Ok((view, name))
}

async fn update_role(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
    JsonBody(req): JsonBody<RoleRequest>,
) -> AppResult<Json<Value>> {
    let new_name = req
        .name
        .as_deref()
        .map(guard::validate_role_name)
        .transpose()?;
    let new_permissions = req
        .permissions
        .as_ref()
        .map(|p| guard::validate_permission_codes(p))
        .transpose()?;
    let description_given = req.description.is_some();
    let new_description = clean_description(req.description)?;

    let mut tx = s.db.begin().await?;
    let (current, old_name) = lock_role(&mut tx, user.workspace_id, id).await?;
    let me = actor(&user);
    guard::ensure_can_modify_role(&me, &current)?;
    if let Some(new) = &new_permissions {
        guard::ensure_can_grant(&me, new)?;
    }

    if new_name.is_some() || description_given {
        sqlx::query(
            "UPDATE vai_tro SET ten = COALESCE(?, ten), mo_ta = IF(?, ?, mo_ta) \
             WHERE ma_vai_tro = ? AND ma_khong_gian = ?",
        )
        .bind(&new_name)
        .bind(description_given)
        .bind(&new_description)
        .bind(id)
        .bind(user.workspace_id)
        .execute(&mut *tx)
        .await?;
    }
    let (added, removed) = match &new_permissions {
        Some(new) => {
            store::replace_role_permissions(&mut tx, id, new).await?;
            (
                new.difference(&current.permissions)
                    .cloned()
                    .collect::<Vec<_>>(),
                current
                    .permissions
                    .difference(new)
                    .cloned()
                    .collect::<Vec<_>>(),
            )
        }
        None => (Vec::new(), Vec::new()),
    };
    audit::record(
        &mut tx,
        user.workspace_id,
        Some(user.actor_id),
        "role.update",
        "role",
        Some(id.to_string()),
        json!({
            "oldName": old_name,
            "newName": new_name,
            "permissionsAdded": added,
            "permissionsRemoved": removed,
        }),
    )
    .await?;
    tx.commit().await?;

    let role = roles_with_permissions(&s, user.workspace_id, Some(id))
        .await?
        .into_iter()
        .next()
        .ok_or_else(role_not_found)?;
    Ok(v2("success", role))
}

async fn delete_role(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Json<Value>> {
    let mut tx = s.db.begin().await?;
    let (current, name) = lock_role(&mut tx, user.workspace_id, id).await?;
    guard::ensure_can_modify_role(&actor(&user), &current)?;

    let members: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM thanh_vien_vai_tro WHERE ma_vai_tro = ?")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    if members > 0 {
        return Err(AppError::conflict(format!(
            "Vai trò đang được gán cho {members} thành viên. Hãy đổi vai trò của họ trước khi xóa"
        )));
    }
    let pending: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM loi_moi_khong_gian WHERE ma_vai_tro = ? AND trang_thai = 'choXuLy'",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if pending > 0 {
        return Err(AppError::conflict(
            "Vai trò còn lời mời đang chờ. Hãy thu hồi lời mời trước khi xóa",
        ));
    }
    // Lời mời đã xử lý chỉ còn là lịch sử (sự kiện vẫn nằm trong nhật ký kiểm toán).
    sqlx::query("DELETE FROM loi_moi_khong_gian WHERE ma_vai_tro = ? AND ma_khong_gian = ?")
        .bind(id)
        .bind(user.workspace_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM vai_tro WHERE ma_vai_tro = ? AND ma_khong_gian = ?")
        .bind(id)
        .bind(user.workspace_id)
        .execute(&mut *tx)
        .await?;
    audit::record(
        &mut tx,
        user.workspace_id,
        Some(user.actor_id),
        "role.delete",
        "role",
        Some(id.to_string()),
        json!({ "name": name, "permissions": current.permissions }),
    )
    .await?;
    tx.commit().await?;
    Ok(v2("success", Value::Null))
}

// ============================================================================
// Thành viên
// ============================================================================

#[derive(FromRow)]
struct MemberRow {
    ma_thanh_vien: i32,
    ma_tai_khoan: i32,
    email: String,
    ho_ten: Option<String>,
    trang_thai: String,
    ngay_tham_gia: NaiveDateTime,
    ma_vai_tro: Option<i32>,
    ten_vai_tro: Option<String>,
    loai: Option<String>,
}

async fn list_members(State(s): State<AppState>, user: AuthUser) -> AppResult<Json<Value>> {
    let rows: Vec<MemberRow> = sqlx::query_as(
        "SELECT m.ma_thanh_vien, m.ma_tai_khoan, tk.email, tk.ho_ten, m.trang_thai, m.ngay_tham_gia, \
                r.ma_vai_tro, r.ten AS ten_vai_tro, r.loai \
         FROM thanh_vien_khong_gian m \
         JOIN tai_khoan tk ON tk.ma_tai_khoan = m.ma_tai_khoan \
         LEFT JOIN thanh_vien_vai_tro tv ON tv.ma_thanh_vien = m.ma_thanh_vien \
         LEFT JOIN vai_tro r ON r.ma_vai_tro = tv.ma_vai_tro \
         WHERE m.ma_khong_gian = ? \
         ORDER BY (r.loai = 'OWNER') DESC, tk.email",
    )
    .bind(user.workspace_id)
    .fetch_all(&s.db)
    .await?;
    let members: Vec<Value> = rows
        .into_iter()
        .map(|m| {
            json!({
                "id": m.ma_thanh_vien,
                "accountId": m.ma_tai_khoan,
                "email": m.email,
                "fullName": m.ho_ten,
                "status": m.trang_thai,
                "joinedAt": m.ngay_tham_gia,
                "isOwner": m.loai.as_deref() == Some("OWNER"),
                "isSelf": m.ma_thanh_vien == user.member_id,
                "role": m.ma_vai_tro.map(|id| json!({ "id": id, "name": m.ten_vai_tro })),
            })
        })
        .collect();
    Ok(v2("success", members))
}

#[derive(FromRow)]
struct LockedMember {
    ma_tai_khoan: i32,
    trang_thai: String,
}

/// Khóa dòng thành viên TRONG workspace người gọi và nạp vai trò hiện tại.
async fn lock_member(
    tx: &mut Transaction<'_, MySql>,
    workspace_id: i32,
    member_id: i32,
) -> AppResult<(LockedMember, RoleView)> {
    let member: LockedMember = sqlx::query_as(
        "SELECT ma_tai_khoan, trang_thai FROM thanh_vien_khong_gian \
         WHERE ma_thanh_vien = ? AND ma_khong_gian = ? FOR UPDATE",
    )
    .bind(member_id)
    .bind(workspace_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(member_not_found)?;
    let role_id: Option<i32> = sqlx::query_scalar(
        "SELECT ma_vai_tro FROM thanh_vien_vai_tro WHERE ma_thanh_vien = ? AND ma_khong_gian = ?",
    )
    .bind(member_id)
    .bind(workspace_id)
    .fetch_optional(&mut **tx)
    .await?;
    let role = match role_id {
        Some(id) => store::load_role(tx, workspace_id, id).await?,
        None => None,
    }
    // Thành viên không có vai trò: coi như không có quyền gì, nhưng vẫn quản lý được.
    .unwrap_or(RoleView {
        id: 0,
        kind: RoleKind::Custom,
        permissions: BTreeSet::new(),
    });
    Ok((member, role))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignRoleRequest {
    #[serde(default)]
    role_id: Option<i32>,
}

async fn assign_role(
    State(s): State<AppState>,
    user: AuthUser,
    Path(member_id): Path<i32>,
    JsonBody(req): JsonBody<AssignRoleRequest>,
) -> AppResult<Json<Value>> {
    let role_id = req
        .role_id
        .ok_or_else(|| AppError::bad_request("roleId là bắt buộc"))?;
    let mut tx = s.db.begin().await?;
    let (target, current) = lock_member(&mut tx, user.workspace_id, member_id).await?;
    let new_role = store::load_role(&mut tx, user.workspace_id, role_id)
        .await?
        .ok_or_else(role_not_found)?;
    guard::ensure_can_assign_role(
        &actor(&user),
        member_id,
        target.ma_tai_khoan,
        &current,
        &new_role,
    )?;

    sqlx::query(
        "INSERT INTO thanh_vien_vai_tro (ma_thanh_vien, ma_khong_gian, ma_vai_tro) VALUES (?, ?, ?) \
         ON DUPLICATE KEY UPDATE ma_vai_tro = VALUES(ma_vai_tro), ngay_gan = CURRENT_TIMESTAMP(6)",
    )
    .bind(member_id)
    .bind(user.workspace_id)
    .bind(role_id)
    .execute(&mut *tx)
    .await?;
    audit::record(
        &mut tx,
        user.workspace_id,
        Some(user.actor_id),
        "member.role_assign",
        "member",
        Some(member_id.to_string()),
        json!({
            "targetAccountId": target.ma_tai_khoan,
            "fromRoleId": current.id,
            "toRoleId": role_id,
        }),
    )
    .await?;
    tx.commit().await?;
    Ok(v2("success", Value::Null))
}

async fn set_member_status(
    s: &AppState,
    user: &AuthUser,
    member_id: i32,
    status: &'static str,
    action: &'static str,
) -> AppResult<Json<Value>> {
    let mut tx = s.db.begin().await?;
    let (target, role) = lock_member(&mut tx, user.workspace_id, member_id).await?;
    guard::ensure_can_change_member_status(&actor(user), member_id, target.ma_tai_khoan, &role)?;
    if target.trang_thai != status {
        sqlx::query(
            "UPDATE thanh_vien_khong_gian SET trang_thai = ? WHERE ma_thanh_vien = ? AND ma_khong_gian = ?",
        )
        .bind(status)
        .bind(member_id)
        .bind(user.workspace_id)
        .execute(&mut *tx)
        .await?;
    }
    audit::record(
        &mut tx,
        user.workspace_id,
        Some(user.actor_id),
        action,
        "member",
        Some(member_id.to_string()),
        json!({ "targetAccountId": target.ma_tai_khoan, "from": target.trang_thai, "to": status }),
    )
    .await?;
    tx.commit().await?;
    Ok(v2("success", Value::Null))
}

async fn deactivate_member(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Json<Value>> {
    set_member_status(&s, &user, id, "biKhoa", "member.deactivate").await
}

async fn activate_member(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> AppResult<Json<Value>> {
    set_member_status(&s, &user, id, "hoatDong", "member.activate").await
}

// ============================================================================
// Lời mời
// ============================================================================

#[derive(FromRow)]
struct InvitationRow {
    ma_loi_moi: i64,
    email: String,
    ma_vai_tro: i32,
    ten_vai_tro: String,
    trang_thai: String,
    het_han_luc: NaiveDateTime,
    ngay_tao: NaiveDateTime,
}

/// Danh sách lời mời. Không bao giờ trả token hay bản băm.
async fn list_invitations(State(s): State<AppState>, user: AuthUser) -> AppResult<Json<Value>> {
    let rows: Vec<InvitationRow> = sqlx::query_as(
        "SELECT i.ma_loi_moi, i.email, i.ma_vai_tro, r.ten AS ten_vai_tro, i.trang_thai, \
                i.het_han_luc, i.ngay_tao \
         FROM loi_moi_khong_gian i JOIN vai_tro r ON r.ma_vai_tro = i.ma_vai_tro \
         WHERE i.ma_khong_gian = ? ORDER BY i.ma_loi_moi DESC LIMIT 100",
    )
    .bind(user.workspace_id)
    .fetch_all(&s.db)
    .await?;
    let now = now();
    let items: Vec<Value> = rows
        .into_iter()
        .map(|i| {
            let status = if i.trang_thai == "choXuLy" && i.het_han_luc <= now {
                "hetHan".to_string()
            } else {
                i.trang_thai
            };
            json!({
                "id": i.ma_loi_moi,
                "email": i.email,
                "role": { "id": i.ma_vai_tro, "name": i.ten_vai_tro },
                "status": status,
                "expiresAt": i.het_han_luc,
                "createdAt": i.ngay_tao,
            })
        })
        .collect();
    Ok(v2("success", items))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvitationRequest {
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    role_id: Option<i32>,
}

async fn create_invitation(
    State(s): State<AppState>,
    user: AuthUser,
    JsonBody(req): JsonBody<InvitationRequest>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let email = normalize_email(req.email.as_deref().unwrap_or_default())?;
    let role_id = req
        .role_id
        .ok_or_else(|| AppError::bad_request("roleId là bắt buộc"))?;

    let mut tx = s.db.begin().await?;
    let role = store::load_role(&mut tx, user.workspace_id, role_id)
        .await?
        .ok_or_else(role_not_found)?;
    guard::ensure_can_invite(&actor(&user), &role)?;

    let already_member: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM thanh_vien_khong_gian m JOIN tai_khoan tk ON tk.ma_tai_khoan = m.ma_tai_khoan \
         WHERE m.ma_khong_gian = ? AND tk.email = ?",
    )
    .bind(user.workspace_id)
    .bind(&email)
    .fetch_one(&mut *tx)
    .await?;
    if already_member > 0 {
        return Err(AppError::conflict("Email này đã là thành viên workspace"));
    }

    // Gửi lại lời mời: thu hồi lời mời đang chờ trước đó của cùng email.
    sqlx::query(
        "UPDATE loi_moi_khong_gian SET trang_thai = 'daThuHoi' \
         WHERE ma_khong_gian = ? AND email = ? AND trang_thai = 'choXuLy'",
    )
    .bind(user.workspace_id)
    .bind(&email)
    .execute(&mut *tx)
    .await?;

    let (token, token_hash) = new_invitation_token();
    let created = now();
    let expires = created + Duration::hours(INVITATION_TTL_HOURS);
    let invitation_id = sqlx::query(
        "INSERT INTO loi_moi_khong_gian \
         (ma_khong_gian, email, ma_vai_tro, token_hash, het_han_luc, ma_nguoi_moi, ngay_tao) \
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(user.workspace_id)
    .bind(&email)
    .bind(role_id)
    .bind(&token_hash)
    .bind(expires)
    .bind(user.actor_id)
    .bind(created)
    .execute(&mut *tx)
    .await?
    .last_insert_id() as i64;
    audit::record(
        &mut tx,
        user.workspace_id,
        Some(user.actor_id),
        "member.invite",
        "invitation",
        Some(invitation_id.to_string()),
        json!({ "email": email, "roleId": role_id, "expiresAt": expires }),
    )
    .await?;
    tx.commit().await?;

    // Token dùng ở URL fragment (#token=...) để không đi vào log máy chủ / header Referer.
    let invite_url = format!("{}/accept-invitation#token={token}", s.config.frontend_url);
    if s.mailer.is_enabled() {
        let (mailer, to, url) = (s.mailer.clone(), email.clone(), invite_url.clone());
        tokio::spawn(async move {
            let body = format!(
                "Bạn được mời tham gia một workspace trên SoTroOnline.\n\n\
                 Mở liên kết sau để tạo tài khoản (hết hạn sau {INVITATION_TTL_HOURS} giờ, chỉ dùng một lần):\n\n{url}\n\n\
                 Nếu bạn không mong đợi email này, hãy bỏ qua."
            );
            if let Err(e) = mailer
                .send_text(&to, "Lời mời tham gia SoTroOnline", body)
                .await
            {
                tracing::error!("Gửi email lời mời thất bại: {e}");
            }
        });
    }

    Ok(v2_status(
        StatusCode::CREATED,
        "success",
        json!({
            "id": invitation_id,
            "email": email,
            "roleId": role_id,
            "expiresAt": expires,
            // Chỉ hiển thị một lần ở đây; CSDL chỉ giữ bản băm.
            "inviteUrl": invite_url,
        }),
    ))
}

async fn revoke_invitation(
    State(s): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    let mut tx = s.db.begin().await?;
    let revoked = sqlx::query(
        "UPDATE loi_moi_khong_gian SET trang_thai = 'daThuHoi' \
         WHERE ma_loi_moi = ? AND ma_khong_gian = ? AND trang_thai = 'choXuLy'",
    )
    .bind(id)
    .bind(user.workspace_id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if revoked == 0 {
        return Err(AppError::not_found("Không tìm thấy lời mời đang chờ"));
    }
    audit::record(
        &mut tx,
        user.workspace_id,
        Some(user.actor_id),
        "member.invite_revoke",
        "invitation",
        Some(id.to_string()),
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(v2("success", Value::Null))
}

// ---------------------------------------------------------------------------
// Công khai: xem trước / chấp nhận lời mời bằng token một lần
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenRequest {
    #[serde(default)]
    token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcceptInvitationRequest {
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    mat_khau: Option<String>,
    #[serde(default)]
    ho_ten: Option<String>,
    #[serde(default)]
    dien_thoai: Option<String>,
}

#[derive(FromRow)]
struct PendingInvitation {
    ma_loi_moi: i64,
    ma_khong_gian: i32,
    email: String,
    ma_vai_tro: i32,
    ma_nguoi_moi: i32,
    het_han_luc: NaiveDateTime,
    trang_thai: String,
    ten_khong_gian: String,
    khong_gian_trang_thai: String,
    ten_vai_tro: String,
    loai: String,
}

const INVITATION_LOOKUP: &str =
    "SELECT i.ma_loi_moi, i.ma_khong_gian, i.email, i.ma_vai_tro, i.ma_nguoi_moi, \
     i.het_han_luc, i.trang_thai, w.ten AS ten_khong_gian, w.trang_thai AS khong_gian_trang_thai, \
     r.ten AS ten_vai_tro, r.loai \
     FROM loi_moi_khong_gian i \
     JOIN khong_gian_lam_viec w ON w.ma_khong_gian = i.ma_khong_gian \
     JOIN vai_tro r ON r.ma_vai_tro = i.ma_vai_tro AND r.ma_khong_gian = i.ma_khong_gian \
     WHERE i.token_hash = ?";

fn invalid_invitation() -> AppError {
    // Một thông báo chung cho mọi lý do (sai, hết hạn, đã dùng, đã thu hồi) để không dò được trạng thái.
    AppError::bad_request("Lời mời không hợp lệ hoặc đã hết hạn")
}

fn ensure_usable(inv: &PendingInvitation) -> AppResult<()> {
    let usable = inv.trang_thai == "choXuLy"
        && inv.het_han_luc > now()
        && inv.khong_gian_trang_thai == "hoatDong"
        && RoleKind::parse(&inv.loai) != RoleKind::Owner;
    if usable {
        Ok(())
    } else {
        Err(invalid_invitation())
    }
}

pub async fn invitation_preview(
    State(s): State<AppState>,
    JsonBody(req): JsonBody<TokenRequest>,
) -> AppResult<Json<Value>> {
    let token = req.token.unwrap_or_default();
    if token.trim().is_empty() {
        return Err(invalid_invitation());
    }
    let inv: PendingInvitation = sqlx::query_as(INVITATION_LOOKUP)
        .bind(hash_token(&token))
        .fetch_optional(&s.db)
        .await?
        .ok_or_else(invalid_invitation)?;
    ensure_usable(&inv)?;
    Ok(v2(
        "success",
        json!({
            "email": inv.email,
            "workspaceName": inv.ten_khong_gian,
            "roleName": inv.ten_vai_tro,
            "expiresAt": inv.het_han_luc,
        }),
    ))
}

/// Tạo tài khoản mới cho người được mời. Workspace, vai trò và email lấy hoàn toàn từ bản ghi lời mời
/// trong CSDL; request chỉ mang token + thông tin cá nhân + mật khẩu.
pub async fn accept_invitation(
    State(s): State<AppState>,
    JsonBody(req): JsonBody<AcceptInvitationRequest>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let token = req.token.unwrap_or_default();
    if token.trim().is_empty() {
        return Err(invalid_invitation());
    }
    let password = req.mat_khau.unwrap_or_default();
    if password.chars().count() < MIN_PASSWORD_LEN {
        return Err(AppError::bad_request(format!(
            "Mật khẩu phải có ít nhất {MIN_PASSWORD_LEN} ký tự"
        )));
    }
    let token_hash = hash_token(&token);

    // Kiểm tra sớm (không khóa) để không tốn bcrypt cho token sai.
    let early: PendingInvitation = sqlx::query_as(INVITATION_LOOKUP)
        .bind(&token_hash)
        .fetch_optional(&s.db)
        .await?
        .ok_or_else(invalid_invitation)?;
    ensure_usable(&early)?;

    let hash = hash_password(password).await?;

    let mut tx = s.db.begin().await?;
    let inv: PendingInvitation = sqlx::query_as(&format!("{INVITATION_LOOKUP} FOR UPDATE"))
        .bind(&token_hash)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(invalid_invitation)?;
    ensure_usable(&inv)?;

    // Một email được có nhiều tài khoản, nhưng chỉ một tài khoản trong cùng workspace
    // (đăng nhập Nhân viên xác định tài khoản theo email + email chủ trọ).
    let taken: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM thanh_vien_khong_gian m JOIN tai_khoan tk ON tk.ma_tai_khoan = m.ma_tai_khoan \
         WHERE m.ma_khong_gian = ? AND tk.email = ?",
    )
    .bind(inv.ma_khong_gian)
    .bind(&inv.email)
    .fetch_one(&mut *tx)
    .await?;
    if taken > 0 {
        return Err(AppError::conflict("Email này đã là thành viên workspace"));
    }

    let ho_ten = req
        .ho_ten
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    let dien_thoai = req
        .dien_thoai
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    let account_id = crate::modules::tai_khoan::insert_tai_khoan_tx(
        &mut tx,
        crate::modules::tai_khoan::NewTaiKhoan {
            email: &inv.email,
            ma_can_cuoc: None,
            ho_ten: ho_ten.as_deref(),
            dien_thoai: dien_thoai.as_deref(),
            thuong_tru: None,
            ngay_sinh: None,
            mat_khau_hash: Some(&hash),
            trang_thai: "hoatDong",
        },
    )
    .await?;

    let member_id = sqlx::query(
        "INSERT INTO thanh_vien_khong_gian (ma_khong_gian, ma_tai_khoan, trang_thai, ma_nguoi_moi) \
         VALUES (?, ?, 'hoatDong', ?)",
    )
    .bind(inv.ma_khong_gian)
    .bind(account_id)
    .bind(inv.ma_nguoi_moi)
    .execute(&mut *tx)
    .await?
    .last_insert_id() as i32;
    sqlx::query(
        "INSERT INTO thanh_vien_vai_tro (ma_thanh_vien, ma_khong_gian, ma_vai_tro) VALUES (?, ?, ?)",
    )
    .bind(member_id)
    .bind(inv.ma_khong_gian)
    .bind(inv.ma_vai_tro)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE loi_moi_khong_gian SET trang_thai = 'daChapNhan', ngay_su_dung = ?, \
         ma_tai_khoan_chap_nhan = ? WHERE ma_loi_moi = ? AND trang_thai = 'choXuLy'",
    )
    .bind(now())
    .bind(account_id)
    .bind(inv.ma_loi_moi)
    .execute(&mut *tx)
    .await?;
    audit::record(
        &mut tx,
        inv.ma_khong_gian,
        Some(account_id),
        "member.invite_accept",
        "invitation",
        Some(inv.ma_loi_moi.to_string()),
        json!({ "memberId": member_id, "roleId": inv.ma_vai_tro }),
    )
    .await?;
    tx.commit().await?;

    let account = find_by_id(&s.db, account_id)
        .await?
        .ok_or_else(|| AppError::internal("Không đọc lại được tài khoản vừa tạo"))?;
    Ok(v2_status(
        StatusCode::CREATED,
        "success",
        TaiKhoanDto::from(&account),
    ))
}

// ============================================================================
// Chuyển quyền sở hữu (luồng riêng, có xác nhận mật khẩu và kiểm toán)
// ============================================================================

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferRequest {
    #[serde(default)]
    target_member_id: Option<i32>,
    /// Vai trò mới của chủ cũ (không được là Chủ sở hữu).
    #[serde(default)]
    previous_owner_role_id: Option<i32>,
    #[serde(default)]
    password: Option<String>,
}

async fn transfer_ownership(
    State(s): State<AppState>,
    user: AuthUser,
    JsonBody(req): JsonBody<TransferRequest>,
) -> AppResult<Json<Value>> {
    if !user.is_owner {
        return Err(AppError::forbidden(
            "Chỉ Chủ sở hữu mới chuyển được quyền sở hữu",
        ));
    }
    let target_member_id = req
        .target_member_id
        .ok_or_else(|| AppError::bad_request("targetMemberId là bắt buộc"))?;
    let prev_role_id = req
        .previous_owner_role_id
        .ok_or_else(|| AppError::bad_request("previousOwnerRoleId là bắt buộc"))?;
    let password = req
        .password
        .filter(|p| !p.is_empty())
        .ok_or_else(|| AppError::bad_request("Cần nhập mật khẩu để xác nhận"))?;

    // Xác nhận lại mật khẩu của chính người thao tác.
    let account = find_by_id(&s.db, user.actor_id)
        .await?
        .ok_or_else(|| AppError::forbidden("Không xác nhận được tài khoản"))?;
    let hash = account.mat_khau.ok_or_else(|| {
        AppError::forbidden("Tài khoản chưa đặt mật khẩu nên không thể xác nhận chuyển quyền")
    })?;
    if !verify_password(password, hash).await {
        return Err(AppError::forbidden("Mật khẩu xác nhận không đúng"));
    }

    let mut tx = s.db.begin().await?;
    // Khóa workspace để hai lần chuyển không chạy song song.
    let current_owner: i32 = sqlx::query_scalar(
        "SELECT ma_chu_so_huu FROM khong_gian_lam_viec WHERE ma_khong_gian = ? FOR UPDATE",
    )
    .bind(user.workspace_id)
    .fetch_one(&mut *tx)
    .await?;
    if current_owner != user.actor_id {
        return Err(AppError::forbidden("Bạn không còn là Chủ sở hữu workspace"));
    }
    if target_member_id == user.member_id {
        return Err(AppError::bad_request(
            "Không thể chuyển quyền cho chính mình",
        ));
    }
    let (target, _) = lock_member(&mut tx, user.workspace_id, target_member_id).await?;
    if target.trang_thai != "hoatDong" {
        return Err(AppError::bad_request(
            "Chỉ chuyển quyền cho thành viên đang hoạt động",
        ));
    }
    let prev_role = store::load_role(&mut tx, user.workspace_id, prev_role_id)
        .await?
        .ok_or_else(role_not_found)?;
    if prev_role.kind == RoleKind::Owner {
        return Err(AppError::bad_request(
            "Vai trò mới của chủ cũ không được là Chủ sở hữu",
        ));
    }
    let owner_role_id: i32 = sqlx::query_scalar(
        "SELECT ma_vai_tro FROM vai_tro WHERE ma_khong_gian = ? AND loai = 'OWNER'",
    )
    .bind(user.workspace_id)
    .fetch_one(&mut *tx)
    .await?;

    for (member, role) in [
        (target_member_id, owner_role_id),
        (user.member_id, prev_role_id),
    ] {
        sqlx::query(
            "UPDATE thanh_vien_vai_tro SET ma_vai_tro = ?, ngay_gan = CURRENT_TIMESTAMP(6) \
             WHERE ma_thanh_vien = ? AND ma_khong_gian = ?",
        )
        .bind(role)
        .bind(member)
        .bind(user.workspace_id)
        .execute(&mut *tx)
        .await?;
    }
    // Chỉ đổi người giữ vai trò Chủ sở hữu. `ma_chu_so_huu_cu` (legacy_owner_id) KHÔNG đổi
    // vì nó là khóa của dữ liệu nghiệp vụ đã có.
    sqlx::query("UPDATE khong_gian_lam_viec SET ma_chu_so_huu = ? WHERE ma_khong_gian = ?")
        .bind(target.ma_tai_khoan)
        .bind(user.workspace_id)
        .execute(&mut *tx)
        .await?;
    audit::record(
        &mut tx,
        user.workspace_id,
        Some(user.actor_id),
        "ownership.transfer",
        "workspace",
        Some(user.workspace_id.to_string()),
        json!({
            "fromAccountId": user.actor_id,
            "toAccountId": target.ma_tai_khoan,
            "previousOwnerRoleId": prev_role_id,
        }),
    )
    .await?;
    tx.commit().await?;
    Ok(v2("success", Value::Null))
}

// ============================================================================
// Nhật ký kiểm toán
// ============================================================================

#[derive(Deserialize)]
pub struct AuditQuery {
    #[serde(default)]
    page: Option<i64>,
    #[serde(default)]
    size: Option<i64>,
    #[serde(default)]
    action: Option<String>,
}

#[derive(FromRow)]
struct AuditRow {
    ma_nhat_ky: i64,
    ma_nguoi_thuc_hien: Option<i32>,
    email: Option<String>,
    hanh_dong: String,
    loai_doi_tuong: String,
    ma_doi_tuong: Option<String>,
    chi_tiet: Option<sqlx::types::Json<Value>>,
    thoi_gian: NaiveDateTime,
}

async fn list_audit(
    State(s): State<AppState>,
    user: AuthUser,
    Query(q): Query<AuditQuery>,
) -> AppResult<Json<Value>> {
    let page = q.page.unwrap_or(0).max(0);
    let size = q.size.unwrap_or(50).clamp(1, 100);
    let action = q
        .action
        .map(|a| a.trim().to_string())
        .filter(|a| !a.is_empty());

    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM nhat_ky_kiem_toan WHERE ma_khong_gian = ? AND (? IS NULL OR hanh_dong = ?)",
    )
    .bind(user.workspace_id)
    .bind(&action)
    .bind(&action)
    .fetch_one(&s.db)
    .await?;
    let rows: Vec<AuditRow> = sqlx::query_as(
        "SELECT a.ma_nhat_ky, a.ma_nguoi_thuc_hien, tk.email, a.hanh_dong, a.loai_doi_tuong, \
                a.ma_doi_tuong, a.chi_tiet, a.thoi_gian \
         FROM nhat_ky_kiem_toan a LEFT JOIN tai_khoan tk ON tk.ma_tai_khoan = a.ma_nguoi_thuc_hien \
         WHERE a.ma_khong_gian = ? AND (? IS NULL OR a.hanh_dong = ?) \
         ORDER BY a.ma_nhat_ky DESC LIMIT ? OFFSET ?",
    )
    .bind(user.workspace_id)
    .bind(&action)
    .bind(&action)
    .bind(size)
    .bind(page * size)
    .fetch_all(&s.db)
    .await?;

    let content: Vec<Value> = rows
        .into_iter()
        .map(|a| {
            json!({
                "id": a.ma_nhat_ky,
                "actorId": a.ma_nguoi_thuc_hien,
                "actorEmail": a.email,
                "action": a.hanh_dong,
                "objectType": a.loai_doi_tuong,
                "objectId": a.ma_doi_tuong,
                "detail": a.chi_tiet.map(|j| j.0),
                "at": a.thoi_gian,
            })
        })
        .collect();
    Ok(v2(
        "success",
        crate::response::PagedResponse::new(content, page, size, total),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invitation_token_is_random_urlsafe_and_only_hash_is_derivable() {
        let (t1, h1) = new_invitation_token();
        let (t2, h2) = new_invitation_token();
        assert_ne!(t1, t2);
        assert_ne!(h1, h2);
        // 32 byte -> 43 ký tự base64url, không có ký tự cần escape trong URL
        assert_eq!(t1.len(), 43);
        assert!(t1
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        // Băm SHA-256 dạng hex 64 ký tự, khác token và tái lập được từ token
        assert_eq!(h1.len(), 64);
        assert_ne!(h1, t1);
        assert_eq!(hash_token(&t1), h1);
        assert_eq!(hash_token(&format!("  {t1} ")), h1);
    }

    #[test]
    fn sha256_known_vector() {
        assert_eq!(
            hash_token("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn email_normalization() {
        assert_eq!(normalize_email("  A@B.vn ").unwrap(), "a@b.vn");
        assert!(normalize_email("abc").is_err());
        assert!(normalize_email("a b@c.vn").is_err());
        assert!(normalize_email("@c.vn").is_err());
        assert!(normalize_email("a@c").is_err());
    }

    fn invitation(status: &str, expires_in: i64, ws: &str, kind: &str) -> PendingInvitation {
        PendingInvitation {
            ma_loi_moi: 1,
            ma_khong_gian: 1,
            email: "x@y.vn".into(),
            ma_vai_tro: 2,
            ma_nguoi_moi: 1,
            het_han_luc: now() + Duration::hours(expires_in),
            trang_thai: status.into(),
            ten_khong_gian: "W".into(),
            khong_gian_trang_thai: ws.into(),
            ten_vai_tro: "R".into(),
            loai: kind.into(),
        }
    }

    #[test]
    fn invitation_is_usable_only_when_pending_unexpired_and_not_owner() {
        assert!(ensure_usable(&invitation("choXuLy", 1, "hoatDong", "TUY_CHINH")).is_ok());
        assert!(ensure_usable(&invitation("daChapNhan", 1, "hoatDong", "TUY_CHINH")).is_err());
        assert!(ensure_usable(&invitation("daThuHoi", 1, "hoatDong", "MAU")).is_err());
        assert!(ensure_usable(&invitation("choXuLy", -1, "hoatDong", "MAU")).is_err());
        assert!(ensure_usable(&invitation("choXuLy", 1, "tamKhoa", "MAU")).is_err());
        assert!(ensure_usable(&invitation("choXuLy", 1, "hoatDong", "OWNER")).is_err());
    }

    #[test]
    fn accept_request_has_no_workspace_or_role_fields() {
        // Client không thể chọn workspace/vai trò: các khóa này bị bỏ qua khi parse.
        let req: AcceptInvitationRequest = serde_json::from_value(json!({
            "token": "t", "matKhau": "12345678", "workspaceId": 999, "roleId": 1, "email": "evil@x.vn"
        }))
        .unwrap();
        assert_eq!(req.token.as_deref(), Some("t"));
        let _ = (req.mat_khau, req.ho_ten, req.dien_thoai);
    }
}
