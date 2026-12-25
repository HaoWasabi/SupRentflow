//! Quy tắc chống nâng quyền, thuần logic (không đụng CSDL) để dễ kiểm thử.
//!
//! Nguyên tắc chung: người thao tác chỉ quản lý được những gì không vượt quá quyền của chính họ.
//! Chủ sở hữu (vai trò OWNER) là ngoại lệ duy nhất.

use std::collections::BTreeSet;

use crate::{
    error::{AppError, AppResult},
    rbac::catalog::is_valid_permission,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoleKind {
    Owner,
    Sample,
    Custom,
}

impl RoleKind {
    pub fn parse(s: &str) -> Self {
        match s {
            "OWNER" => RoleKind::Owner,
            "MAU" => RoleKind::Sample,
            _ => RoleKind::Custom,
        }
    }
}

/// Người đang thao tác (suy ra từ CSDL, không từ request).
pub struct Actor<'a> {
    pub account_id: i32,
    pub member_id: i32,
    pub is_owner: bool,
    pub permissions: &'a BTreeSet<String>,
}

/// Vai trò đích với tập quyền đã nạp từ CSDL (OWNER: toàn bộ danh mục).
pub struct RoleView {
    pub id: i32,
    pub kind: RoleKind,
    pub permissions: BTreeSet<String>,
}

impl Actor<'_> {
    fn missing<'p>(&self, wanted: impl IntoIterator<Item = &'p String>) -> Vec<String> {
        if self.is_owner {
            return Vec::new();
        }
        wanted
            .into_iter()
            .filter(|p| !self.permissions.contains(*p))
            .cloned()
            .collect()
    }
}

fn escalation(missing: Vec<String>) -> AppError {
    AppError::forbidden(format!(
        "Bạn không thể cấp hoặc quản lý quyền mà chính bạn không có: {}",
        missing.join(", ")
    ))
}

/// Kiểm tra và chuẩn hóa danh sách quyền gửi lên: chỉ nhận mã có trong danh mục, bỏ trùng.
pub fn validate_permission_codes(codes: &[String]) -> AppResult<BTreeSet<String>> {
    let mut out = BTreeSet::new();
    for code in codes {
        let code = code.trim();
        if !is_valid_permission(code) {
            return Err(AppError::bad_request(format!(
                "Quyền không có trong danh mục: {code}"
            )));
        }
        out.insert(code.to_string());
    }
    Ok(out)
}

pub fn validate_role_name(name: &str) -> AppResult<String> {
    let name = name.trim();
    let len = name.chars().count();
    if len == 0 || len > 80 {
        return Err(AppError::bad_request("Tên vai trò phải từ 1 đến 80 ký tự"));
    }
    Ok(name.to_string())
}

/// Tạo vai trò hoặc đặt quyền cho vai trò: quyền mới phải nằm trong tập quyền của người thao tác.
pub fn ensure_can_grant(actor: &Actor, wanted: &BTreeSet<String>) -> AppResult<()> {
    let missing = actor.missing(wanted);
    if missing.is_empty() {
        Ok(())
    } else {
        Err(escalation(missing))
    }
}

/// Sửa / xóa vai trò: không được đụng OWNER, và vai trò hiện tại không được vượt quyền người thao tác
/// (nếu không, người có ít quyền hơn có thể hạ quyền của người cấp cao hơn).
pub fn ensure_can_modify_role(actor: &Actor, role: &RoleView) -> AppResult<()> {
    if role.kind == RoleKind::Owner {
        return Err(AppError::forbidden(
            "Vai trò Chủ sở hữu không thể sửa hoặc xóa",
        ));
    }
    ensure_can_grant(actor, &role.permissions)
}

/// Gán vai trò cho thành viên.
pub fn ensure_can_assign_role(
    actor: &Actor,
    target_member_id: i32,
    target_account_id: i32,
    target_current: &RoleView,
    new_role: &RoleView,
) -> AppResult<()> {
    if target_member_id == actor.member_id || target_account_id == actor.account_id {
        return Err(AppError::forbidden("Bạn không thể tự đổi vai trò của mình"));
    }
    if new_role.kind == RoleKind::Owner {
        return Err(AppError::forbidden(
            "Không thể gán vai trò Chủ sở hữu. Hãy dùng luồng chuyển quyền sở hữu",
        ));
    }
    if target_current.kind == RoleKind::Owner {
        return Err(AppError::forbidden(
            "Không thể đổi vai trò của Chủ sở hữu. Hãy dùng luồng chuyển quyền sở hữu",
        ));
    }
    // Không được hạ / đổi vai trò của người có quyền cao hơn mình, và không được cấp quá quyền mình.
    ensure_can_grant(actor, &target_current.permissions)?;
    ensure_can_grant(actor, &new_role.permissions)
}

/// Khóa / mở khóa thành viên.
pub fn ensure_can_change_member_status(
    actor: &Actor,
    target_member_id: i32,
    target_account_id: i32,
    target_role: &RoleView,
) -> AppResult<()> {
    if target_member_id == actor.member_id || target_account_id == actor.account_id {
        return Err(AppError::forbidden("Bạn không thể tự khóa chính mình"));
    }
    if target_role.kind == RoleKind::Owner {
        return Err(AppError::forbidden("Không thể khóa Chủ sở hữu"));
    }
    ensure_can_grant(actor, &target_role.permissions)
}

/// Mời thành viên vào vai trò `role`.
pub fn ensure_can_invite(actor: &Actor, role: &RoleView) -> AppResult<()> {
    if role.kind == RoleKind::Owner {
        return Err(AppError::forbidden(
            "Không thể mời với vai trò Chủ sở hữu. Hãy dùng luồng chuyển quyền sở hữu",
        ));
    }
    ensure_can_grant(actor, &role.permissions)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    fn role(id: i32, kind: RoleKind, perms: &[&str]) -> RoleView {
        RoleView {
            id,
            kind,
            permissions: set(perms),
        }
    }

    fn actor<'a>(perms: &'a BTreeSet<String>, is_owner: bool) -> Actor<'a> {
        Actor {
            account_id: 10,
            member_id: 100,
            is_owner,
            permissions: perms,
        }
    }

    #[test]
    fn permission_codes_must_be_in_catalog_and_no_wildcards() {
        assert!(
            validate_permission_codes(&["rooms.read".into(), "rooms.read".into()])
                .is_ok_and(|s| s.len() == 1)
        );
        assert!(validate_permission_codes(&["rooms.*".into()]).is_err());
        assert!(validate_permission_codes(&["*".into()]).is_err());
        assert!(validate_permission_codes(&["rooms.delete".into()]).is_err());
        assert!(validate_permission_codes(&[]).is_ok_and(|s| s.is_empty()));
    }

    #[test]
    fn role_name_is_trimmed_and_bounded() {
        assert_eq!(validate_role_name("  Kế toán  ").unwrap(), "Kế toán");
        assert!(validate_role_name("   ").is_err());
        assert!(validate_role_name(&"a".repeat(81)).is_err());
    }

    #[test]
    fn non_owner_cannot_grant_permissions_they_do_not_hold() {
        let mine = set(&["rooms.read", "workspace.roles.create"]);
        let me = actor(&mine, false);
        assert!(ensure_can_grant(&me, &set(&["rooms.read"])).is_ok());
        let err = ensure_can_grant(&me, &set(&["rooms.read", "invoices.void"])).unwrap_err();
        assert!(err.message().contains("invoices.void"));
        // Chủ sở hữu cấp được mọi quyền trong danh mục.
        let none = set(&[]);
        assert!(ensure_can_grant(&actor(&none, true), &set(&["invoices.void"])).is_ok());
    }

    #[test]
    fn owner_role_cannot_be_modified() {
        let none = set(&[]);
        let owner = actor(&none, true);
        assert!(ensure_can_modify_role(&owner, &role(1, RoleKind::Owner, &[])).is_err());
        assert!(
            ensure_can_modify_role(&owner, &role(2, RoleKind::Custom, &["rooms.read"])).is_ok()
        );
    }

    #[test]
    fn cannot_edit_role_stronger_than_self() {
        let mine = set(&["workspace.roles.update", "rooms.read"]);
        let me = actor(&mine, false);
        let stronger = role(5, RoleKind::Custom, &["rooms.read", "invoices.void"]);
        assert!(ensure_can_modify_role(&me, &stronger).is_err());
        let weaker = role(6, RoleKind::Custom, &["rooms.read"]);
        assert!(ensure_can_modify_role(&me, &weaker).is_ok());
    }

    #[test]
    fn cannot_assign_owner_role_even_as_owner() {
        let none = set(&[]);
        let owner = actor(&none, true);
        let target_role = role(2, RoleKind::Custom, &["rooms.read"]);
        let owner_role = role(1, RoleKind::Owner, &[]);
        assert!(ensure_can_assign_role(&owner, 200, 20, &target_role, &owner_role).is_err());
    }

    #[test]
    fn cannot_self_assign_or_touch_owner_member() {
        let mine = set(&["workspace.members.role.assign", "rooms.read"]);
        let me = actor(&mine, false);
        let r = role(2, RoleKind::Custom, &["rooms.read"]);
        // Tự gán
        assert!(ensure_can_assign_role(&me, 100, 10, &r, &r).is_err());
        // Đổi vai trò của Chủ sở hữu
        let owner_role = role(1, RoleKind::Owner, &[]);
        assert!(ensure_can_assign_role(&me, 200, 20, &owner_role, &r).is_err());
    }

    #[test]
    fn assign_cannot_exceed_actor_permissions() {
        let mine = set(&["workspace.members.role.assign", "rooms.read"]);
        let me = actor(&mine, false);
        let current = role(2, RoleKind::Custom, &["rooms.read"]);
        let too_strong = role(3, RoleKind::Custom, &["rooms.read", "invoices.void"]);
        assert!(ensure_can_assign_role(&me, 200, 20, &current, &too_strong).is_err());
        let ok = role(4, RoleKind::Custom, &["rooms.read"]);
        assert!(ensure_can_assign_role(&me, 200, 20, &current, &ok).is_ok());
        // Không được đổi vai trò của người mạnh hơn mình.
        let strong_target = role(5, RoleKind::Custom, &["invoices.void"]);
        assert!(ensure_can_assign_role(&me, 200, 20, &strong_target, &ok).is_err());
    }

    #[test]
    fn status_change_protects_owner_and_self() {
        let mine = set(&["workspace.members.deactivate", "rooms.read"]);
        let me = actor(&mine, false);
        let r = role(2, RoleKind::Custom, &["rooms.read"]);
        assert!(ensure_can_change_member_status(&me, 100, 10, &r).is_err());
        assert!(
            ensure_can_change_member_status(&me, 200, 20, &role(1, RoleKind::Owner, &[])).is_err()
        );
        assert!(ensure_can_change_member_status(&me, 200, 20, &r).is_ok());
        let strong = role(3, RoleKind::Custom, &["invoices.void"]);
        assert!(ensure_can_change_member_status(&me, 200, 20, &strong).is_err());
    }

    #[test]
    fn invite_rejects_owner_role_and_over_grant() {
        let mine = set(&["workspace.members.invite", "rooms.read"]);
        let me = actor(&mine, false);
        assert!(ensure_can_invite(&me, &role(1, RoleKind::Owner, &[])).is_err());
        assert!(ensure_can_invite(&me, &role(2, RoleKind::Custom, &["invoices.void"])).is_err());
        assert!(ensure_can_invite(&me, &role(3, RoleKind::Custom, &["rooms.read"])).is_ok());
    }

    #[test]
    fn role_kind_parsing() {
        assert_eq!(RoleKind::parse("OWNER"), RoleKind::Owner);
        assert_eq!(RoleKind::parse("MAU"), RoleKind::Sample);
        assert_eq!(RoleKind::parse("TUY_CHINH"), RoleKind::Custom);
        let _ = role(0, RoleKind::Custom, &[]).id;
    }
}
