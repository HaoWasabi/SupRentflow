//! Bảng chính sách route: mỗi route nghiệp vụ -> quyền cần có.
//!
//! Nguyên tắc: **mặc định từ chối**. Middleware `require_auth` tra bảng bằng (method, đường dẫn route
//! đã khớp). Route không có trong bảng bị chặn 403 dù người dùng là chủ workspace, nên route mới
//! quên khai báo quyền sẽ không bao giờ vô tình mở.
//!
//! Phạm vi dữ liệu (workspace) không nằm ở bảng này: handler luôn lọc bằng `AuthUser.legacy_owner_id`
//! suy ra từ CSDL, không đọc từ request. Cột "phạm vi" trong `docs/rbac.md` mô tả từng nhóm route.

use std::{collections::HashMap, sync::OnceLock};

use axum::http::Method;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Chỉ cần là thành viên đang hoạt động của một workspace (không đụng dữ liệu nghiệp vụ).
    Authenticated,
    /// Chỉ chủ sở hữu workspace (tính năng có chi phí ngoài hoặc luồng đặc biệt chưa có quyền riêng).
    Owner,
    /// Phải có TẤT CẢ các quyền liệt kê.
    Permissions(&'static [&'static str]),
}

use Access::{Authenticated, Owner, Permissions as P};

/// Các route công khai (không qua `require_auth`). Giữ ngắn gọn: đăng nhập, đăng ký, OAuth,
/// khôi phục mật khẩu và nhận lời mời bằng token một lần. Danh sách này là tài liệu sống,
/// được test đối chiếu với router thật (`rbac_tests::routing_public_allowlist_*`).
#[cfg_attr(not(test), allow(dead_code))]
pub const PUBLIC_ROUTES: &[(&str, &str)] = &[
    ("GET", "/"),
    ("POST", "/api/auth/login"),
    ("POST", "/api/auth/register"),
    ("POST", "/api/auth/refresh"),
    ("POST", "/api/auth/request-password-reset"),
    ("GET", "/api/auth/validate-reset-token"),
    ("POST", "/api/auth/reset-password-with-token"),
    ("POST", "/api/auth/invitation-preview"),
    ("POST", "/api/auth/accept-invitation"),
    ("GET", "/oauth2/authorization/google"),
    ("GET", "/login/oauth2/code/google"),
];

/// Route cần xác thực. `(method, route khớp của axum, quyền)`.
pub const ROUTES: &[(&str, &str, Access)] = &[
    // ---- Phòng: /api/rooms --------------------------------------------------------------
    ("POST", "/api/rooms", P(&["rooms.create"])),
    ("GET", "/api/rooms/amenities", P(&["rooms.read"])),
    ("POST", "/api/rooms/amenities", P(&["rooms.update"])),
    ("DELETE", "/api/rooms/amenities/:id", P(&["rooms.update"])),
    ("GET", "/api/rooms/:id/images", P(&["rooms.read"])),
    ("POST", "/api/rooms/:id/images", P(&["rooms.update"])),
    (
        "DELETE",
        "/api/rooms/:id/images/:image_id",
        P(&["rooms.update"]),
    ),
    (
        "PUT",
        "/api/rooms/:id/images/:image_id/cover",
        P(&["rooms.update"]),
    ),
    ("GET", "/api/rooms/all", P(&["rooms.read"])),
    ("GET", "/api/rooms/all/paged", P(&["rooms.read"])),
    ("GET", "/api/rooms/active", P(&["rooms.read"])),
    ("GET", "/api/rooms/active/paged", P(&["rooms.read"])),
    ("GET", "/api/rooms/active/:id", P(&["rooms.read"])),
    ("POST", "/api/rooms/import", P(&["rooms.create"])),
    (
        "GET",
        "/api/rooms/export",
        P(&["rooms.read", "reports.export"]),
    ),
    ("GET", "/api/rooms/search", P(&["rooms.read"])),
    ("GET", "/api/rooms/search/paged", P(&["rooms.read"])),
    ("GET", "/api/rooms/:id", P(&["rooms.read"])),
    ("PUT", "/api/rooms/:id", P(&["rooms.update"])),
    ("DELETE", "/api/rooms/:id", P(&["rooms.archive"])),
    (
        "GET",
        "/api/rooms/:id/tenants",
        P(&["rooms.read", "tenants.read"]),
    ),
    (
        "POST",
        "/api/rooms/:id/tenants/:tenant_id",
        P(&["contracts.create"]),
    ),
    (
        "DELETE",
        "/api/rooms/:id/tenants/:tenant_id",
        P(&["contracts.terminate"]),
    ),
    // ---- Dịch vụ: /api/service ----------------------------------------------------------
    ("GET", "/api/service", P(&["services.read"])),
    ("POST", "/api/service", P(&["services.manage"])),
    ("GET", "/api/service/:id", P(&["services.read"])),
    ("PUT", "/api/service/:id", P(&["services.manage"])),
    ("DELETE", "/api/service/:id", P(&["services.manage"])),
    (
        "DELETE",
        "/api/service/:id/permanent",
        P(&["services.manage"]),
    ),
    ("POST", "/api/service/:id/activate", P(&["services.manage"])),
    // ---- Khách thuê: /api/tenants -------------------------------------------------------
    ("GET", "/api/tenants", P(&["tenants.read"])),
    ("POST", "/api/tenants/create", P(&["tenants.create"])),
    ("GET", "/api/tenants/deleted", P(&["tenants.read"])),
    ("GET", "/api/tenants/:id", P(&["tenants.read"])),
    ("PUT", "/api/tenants/:id", P(&["tenants.update"])),
    ("DELETE", "/api/tenants/:id", P(&["tenants.archive"])),
    ("PUT", "/api/tenants/:id/restore", P(&["tenants.archive"])),
    // ---- Hợp đồng phòng: /api/hop-dong-phong --------------------------------------------
    ("POST", "/api/hop-dong-phong", P(&["contracts.create"])),
    (
        "GET",
        "/api/hop-dong-phong/active/paged",
        P(&["contracts.read"]),
    ),
    (
        "GET",
        "/api/hop-dong-phong/all-active",
        P(&["contracts.read"]),
    ),
    (
        "GET",
        "/api/hop-dong-phong/no-invoice",
        P(&["contracts.read", "invoices.read"]),
    ),
    (
        "POST",
        "/api/hop-dong-phong/update-expired",
        P(&["contracts.terminate"]),
    ),
    (
        "GET",
        "/api/hop-dong-phong/room-status-summary",
        P(&["reports.operations.read"]),
    ),
    (
        "POST",
        "/api/hop-dong-phong/sync-room-status",
        P(&["rooms.update"]),
    ),
    (
        "GET",
        "/api/hop-dong-phong/available-tenants",
        P(&["tenants.read"]),
    ),
    (
        "GET",
        "/api/hop-dong-phong/room/:room_id/tenants",
        P(&["contracts.read", "tenants.read"]),
    ),
    (
        "GET",
        "/api/hop-dong-phong/tenants/:tenant_id/active-contracts",
        P(&["contracts.read", "tenants.read"]),
    ),
    ("GET", "/api/hop-dong-phong/:id", P(&["contracts.read"])),
    ("PUT", "/api/hop-dong-phong/:id", P(&["contracts.update"])),
    (
        "DELETE",
        "/api/hop-dong-phong/:id",
        P(&["contracts.terminate"]),
    ),
    (
        "GET",
        "/api/hop-dong-phong/:id/services",
        P(&["contracts.read", "services.read"]),
    ),
    (
        "GET",
        "/api/hop-dong-phong/:id/print",
        P(&["contracts.read"]),
    ),
    (
        "GET",
        "/api/hop-dong-phong/:id/professional-docx",
        P(&["contracts.read"]),
    ),
    (
        "GET",
        "/api/hop-dong-phong/:id/debts",
        P(&["contracts.read", "invoices.read"]),
    ),
    (
        "GET",
        "/api/hop-dong-phong/:id/deposit-refund",
        P(&["contracts.read", "invoices.read"]),
    ),
    (
        "GET",
        "/api/hop-dong-phong/:id/tenants",
        P(&["contracts.read", "tenants.read"]),
    ),
    (
        "POST",
        "/api/hop-dong-phong/:id/tenants/:tenant_id",
        P(&["contracts.update"]),
    ),
    (
        "DELETE",
        "/api/hop-dong-phong/:id/tenants/:tenant_id",
        P(&["contracts.update", "contracts.terminate"]),
    ),
    (
        "DELETE",
        "/api/hop-dong-phong/:id/liquidate",
        P(&["contracts.terminate", "receipts.reconcile"]),
    ),
    // ---- Khách trong hợp đồng: /api/hop-dong-khach-thue ---------------------------------
    (
        "GET",
        "/api/hop-dong-khach-thue/contract/:contract_id/tenants",
        P(&["contracts.read", "tenants.read"]),
    ),
    (
        "POST",
        "/api/hop-dong-khach-thue/contract/:contract_id/tenants/:tenant_id",
        P(&["contracts.update"]),
    ),
    (
        "DELETE",
        "/api/hop-dong-khach-thue/contract/:contract_id/tenants/:tenant_id",
        P(&["contracts.update", "contracts.terminate"]),
    ),
    (
        "PUT",
        "/api/hop-dong-khach-thue/contract/:contract_id/main-tenant/:tenant_id",
        P(&["contracts.update"]),
    ),
    (
        "GET",
        "/api/hop-dong-khach-thue/tenants/:tenant_id/active-contracts",
        P(&["contracts.read", "tenants.read"]),
    ),
    (
        "GET",
        "/api/hop-dong-khach-thue/available-tenants",
        P(&["tenants.read"]),
    ),
    (
        "GET",
        "/api/hop-dong-khach-thue/room/:room_id/tenants",
        P(&["contracts.read", "tenants.read"]),
    ),
    (
        "GET",
        "/api/hop-dong-khach-thue/all",
        P(&["contracts.read", "tenants.read"]),
    ),
    ("GET", "/api/hop-dong-khach-thue/test", Authenticated),
    // ---- Chỉ số dịch vụ: /api/service-using và đọc đồng hồ bằng AI ------------------------
    ("POST", "/api/service-using", P(&["usage.create"])),
    ("GET", "/api/service-using/all", P(&["usage.read"])),
    ("GET", "/api/service-using/active", P(&["usage.read"])),
    (
        "GET",
        "/api/service-using/manager/:ma_quan_ly",
        P(&["usage.read"]),
    ),
    (
        "GET",
        "/api/service-using/room/:ma_phong",
        P(&["usage.read"]),
    ),
    ("GET", "/api/service-using/:id", P(&["usage.read"])),
    ("PUT", "/api/service-using/:id", P(&["usage.update"])),
    ("DELETE", "/api/service-using/:id", P(&["usage.update"])),
    ("POST", "/api/read-water-watch", P(&["usage.create"])),
    ("POST", "/api/read-electric-watch", P(&["usage.create"])),
    // ---- Hóa đơn: /api/invoice ----------------------------------------------------------
    ("POST", "/api/invoice", P(&["invoices.create"])),
    ("GET", "/api/invoice/all", P(&["invoices.read"])),
    ("GET", "/api/invoice/active", P(&["invoices.read"])),
    ("GET", "/api/invoice/active/:id", P(&["invoices.read"])),
    ("GET", "/api/invoice/contract/:id", P(&["invoices.read"])),
    ("GET", "/api/invoice/date", P(&["invoices.read"])),
    ("GET", "/api/invoice/print/:id", P(&["invoices.read"])),
    ("GET", "/api/invoice/:id", P(&["invoices.read"])),
    ("DELETE", "/api/invoice/:id", P(&["invoices.void"])),
    // ---- Phiếu thu: /api/receipt --------------------------------------------------------
    ("POST", "/api/receipt", P(&["receipts.create"])),
    ("GET", "/api/receipt/all", P(&["receipts.read"])),
    ("GET", "/api/receipt/active", P(&["receipts.read"])),
    (
        "POST",
        "/api/receipt/debt-collection",
        P(&["receipts.create"]),
    ),
    ("GET", "/api/receipt/invoice/:id", P(&["receipts.read"])),
    (
        "GET",
        "/api/receipt/guest/:id",
        P(&["receipts.read", "tenants.read"]),
    ),
    ("GET", "/api/receipt/print/:id", P(&["receipts.read"])),
    ("GET", "/api/receipt/:id", P(&["receipts.read"])),
    ("PUT", "/api/receipt/:id", P(&["receipts.update"])),
    ("DELETE", "/api/receipt/:id", P(&["receipts.reconcile"])),
    // ---- Giá phòng: /api/room-pricing ---------------------------------------------------
    ("GET", "/api/room-pricing/model-info", P(&["pricing.read"])),
    (
        "POST",
        "/api/room-pricing/rooms/:room_id/analyze",
        P(&["pricing.analyze"]),
    ),
    (
        "POST",
        "/api/room-pricing/rooms/analyze-many",
        P(&["pricing.analyze"]),
    ),
    (
        "GET",
        "/api/room-pricing/rooms/:room_id/history",
        P(&["pricing.read"]),
    ),
    (
        "GET",
        "/api/room-pricing/rooms/:room_id/price-changes",
        P(&["pricing.read"]),
    ),
    (
        "POST",
        "/api/room-pricing/recommendations/:id/apply",
        P(&["pricing.apply"]),
    ),
    // ---- Gọi điện (Twilio, có chi phí ngoài): chỉ chủ sở hữu ----------------------------
    ("POST", "/api/v1/voice/make-call", Owner),
    ("GET", "/api/v1/voice/status/:call_id", Owner),
    ("POST", "/api/v1/voice/terminate/:call_id", Owner),
    // ---- Chatbot (OpenAI, có chi phí): phải đăng nhập ----------------------------------
    ("GET", "/api/chatbot/chat", Authenticated),
    ("POST", "/api/chatbot/chat-fallback", Authenticated),
    ("GET", "/api/chatbot/ai/chat/string", Authenticated),
    ("GET", "/api/chatbot/test-stream", Authenticated),
    ("GET", "/api/chatbot/test-rate-limit", Authenticated),
    // ---- Tài khoản của chính người dùng --------------------------------------------------
    ("GET", "/api/auth/me", Authenticated),
    ("GET", "/api/auth/user-info", Authenticated),
    ("PUT", "/api/auth/update-user-information", Authenticated),
    ("PUT", "/api/auth/change-password", Authenticated),
    // ---- Quản trị workspace: /api/workspace ---------------------------------------------
    ("GET", "/api/workspace/me", Authenticated),
    (
        "GET",
        "/api/workspace/permissions",
        P(&["workspace.roles.read"]),
    ),
    ("GET", "/api/workspace/roles", P(&["workspace.roles.read"])),
    (
        "POST",
        "/api/workspace/roles",
        P(&["workspace.roles.create"]),
    ),
    (
        "GET",
        "/api/workspace/roles/:id",
        P(&["workspace.roles.read"]),
    ),
    (
        "PUT",
        "/api/workspace/roles/:id",
        P(&["workspace.roles.update"]),
    ),
    (
        "DELETE",
        "/api/workspace/roles/:id",
        P(&["workspace.roles.delete"]),
    ),
    (
        "GET",
        "/api/workspace/members",
        P(&["workspace.members.read"]),
    ),
    (
        "PUT",
        "/api/workspace/members/:id/role",
        P(&["workspace.members.role.assign"]),
    ),
    (
        "POST",
        "/api/workspace/members/:id/deactivate",
        P(&["workspace.members.deactivate"]),
    ),
    (
        "POST",
        "/api/workspace/members/:id/activate",
        P(&["workspace.members.deactivate"]),
    ),
    (
        "GET",
        "/api/workspace/invitations",
        P(&["workspace.members.read"]),
    ),
    (
        "POST",
        "/api/workspace/invitations",
        P(&["workspace.members.invite"]),
    ),
    (
        "DELETE",
        "/api/workspace/invitations/:id",
        P(&["workspace.members.invite"]),
    ),
    ("POST", "/api/workspace/ownership/transfer", Owner),
    ("GET", "/api/workspace/audit", P(&["audit.read"])),
];

fn table() -> &'static HashMap<(&'static str, &'static str), Access> {
    static TABLE: OnceLock<HashMap<(&'static str, &'static str), Access>> = OnceLock::new();
    TABLE.get_or_init(|| ROUTES.iter().map(|(m, p, a)| ((*m, *p), *a)).collect())
}

/// Bỏ dấu `/` cuối (trừ route gốc) để `/api/rooms` và `/api/rooms/` cùng một khóa.
pub fn normalize(path: &str) -> &str {
    if path.len() > 1 {
        path.trim_end_matches('/')
    } else {
        path
    }
}

/// Quyền cần có cho (method, route đã khớp). `None` = chưa khai báo = từ chối.
pub fn lookup(method: &Method, matched_path: &str) -> Option<Access> {
    table()
        .get(&(method.as_str(), normalize(matched_path)))
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rbac::catalog::is_valid_permission;
    use std::collections::HashSet;

    #[test]
    fn every_permission_in_policy_exists_in_catalog() {
        for (method, path, access) in ROUTES {
            if let Access::Permissions(perms) = access {
                assert!(!perms.is_empty(), "{method} {path}: danh sách quyền rỗng");
                for perm in *perms {
                    assert!(
                        is_valid_permission(perm),
                        "{method} {path}: quyền lạ {perm}"
                    );
                }
            }
        }
    }

    #[test]
    fn no_duplicate_routes_and_no_overlap_with_public() {
        let mut seen = HashSet::new();
        for (m, p, _) in ROUTES {
            assert!(seen.insert((*m, *p)), "trùng route {m} {p}");
            assert!(
                !PUBLIC_ROUTES.contains(&(*m, *p)),
                "{m} {p} vừa public vừa protected"
            );
            assert_eq!(normalize(p), *p, "{p} không được kết thúc bằng '/'");
        }
    }

    #[test]
    fn public_allowlist_is_small_and_explicit() {
        assert!(PUBLIC_ROUTES.len() <= 12);
        for (_, path) in PUBLIC_ROUTES {
            assert!(
                path.starts_with("/api/auth/")
                    || path.starts_with("/oauth2/")
                    || path.starts_with("/login/oauth2/")
                    || *path == "/",
                "route public ngoài allowlist: {path}"
            );
        }
    }

    #[test]
    fn unknown_route_has_no_policy() {
        assert_eq!(lookup(&Method::GET, "/api/not-declared"), None);
        // Method khác với method đã khai báo cũng bị từ chối.
        assert_eq!(lookup(&Method::PATCH, "/api/rooms/:id"), None);
    }

    #[test]
    fn destructive_routes_require_dedicated_permissions() {
        let need = |m: &Method, p: &str| lookup(m, p).unwrap();
        assert_eq!(
            need(&Method::DELETE, "/api/invoice/:id"),
            Access::Permissions(&["invoices.void"])
        );
        assert_eq!(
            need(&Method::DELETE, "/api/receipt/:id"),
            Access::Permissions(&["receipts.reconcile"])
        );
        assert_eq!(
            need(&Method::POST, "/api/room-pricing/recommendations/:id/apply"),
            Access::Permissions(&["pricing.apply"])
        );
        assert_eq!(
            need(&Method::POST, "/api/workspace/ownership/transfer"),
            Access::Owner
        );
    }

    #[test]
    fn trailing_slash_is_normalized() {
        assert_eq!(
            lookup(&Method::POST, "/api/rooms/"),
            Some(Access::Permissions(&["rooms.create"]))
        );
    }
}
