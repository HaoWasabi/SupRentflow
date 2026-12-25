//! Danh mục quyền do hệ thống kiểm soát và ma trận quyền của vai trò mẫu.
//!
//! Vai trò tùy chỉnh chỉ được tổ hợp các mã có trong [`PERMISSIONS`]; không có wildcard.
//! Vai trò `OWNER` luôn có toàn bộ danh mục (tính khi chạy, không lưu trong CSDL) nên quyền mới
//! thêm vào danh mục tự động thuộc về chủ workspace.
//!
//! Khi sửa file này phải sửa `migrations/v4_workspace_rbac.sql` cho khớp
//! (test `migration_matches_catalog` kiểm tra).

pub struct PermissionDef {
    pub code: &'static str,
    pub group: &'static str,
    pub description: &'static str,
}

const fn p(code: &'static str, group: &'static str, description: &'static str) -> PermissionDef {
    PermissionDef {
        code,
        group,
        description,
    }
}

pub const PERMISSIONS: &[PermissionDef] = &[
    p("rooms.read", "rooms", "Xem phòng"),
    p("rooms.create", "rooms", "Tạo / nhập phòng"),
    p("rooms.update", "rooms", "Sửa phòng, tiện nghi, hình ảnh"),
    p("rooms.archive", "rooms", "Xóa (lưu trữ) phòng"),
    p("tenants.read", "tenants", "Xem khách thuê"),
    p("tenants.create", "tenants", "Thêm khách thuê"),
    p("tenants.update", "tenants", "Sửa khách thuê"),
    p("tenants.archive", "tenants", "Xóa / khôi phục khách thuê"),
    p("contracts.read", "contracts", "Xem hợp đồng"),
    p("contracts.create", "contracts", "Tạo hợp đồng"),
    p(
        "contracts.update",
        "contracts",
        "Sửa hợp đồng, khách trong hợp đồng",
    ),
    p(
        "contracts.terminate",
        "contracts",
        "Chấm dứt / thanh lý hợp đồng",
    ),
    p("services.read", "services", "Xem danh mục dịch vụ"),
    p("services.manage", "services", "Quản lý danh mục dịch vụ"),
    p("usage.read", "usage", "Xem chỉ số điện nước"),
    p("usage.create", "usage", "Nhập chỉ số điện nước"),
    p("usage.update", "usage", "Sửa / xóa chỉ số điện nước"),
    p("invoices.read", "invoices", "Xem hóa đơn"),
    p("invoices.create", "invoices", "Lập hóa đơn"),
    p("invoices.update", "invoices", "Sửa hóa đơn"),
    p("invoices.void", "invoices", "Hủy hóa đơn"),
    p("receipts.read", "receipts", "Xem phiếu thu"),
    p("receipts.create", "receipts", "Lập phiếu thu, thu nợ"),
    p("receipts.update", "receipts", "Sửa ghi chú phiếu thu"),
    p(
        "receipts.reconcile",
        "receipts",
        "Đối soát / hủy phiếu thu, cấn trừ cọc",
    ),
    p("reports.operations.read", "reports", "Xem báo cáo vận hành"),
    p("reports.financial.read", "reports", "Xem báo cáo tài chính"),
    p("reports.export", "reports", "Xuất file báo cáo / dữ liệu"),
    p("pricing.read", "pricing", "Xem đề xuất và lịch sử giá"),
    p("pricing.analyze", "pricing", "Chạy phân tích giá"),
    p("pricing.apply", "pricing", "Áp dụng giá đề xuất"),
    p(
        "workspace.members.read",
        "workspace",
        "Xem thành viên và lời mời",
    ),
    p("workspace.members.invite", "workspace", "Mời thành viên"),
    p(
        "workspace.members.deactivate",
        "workspace",
        "Khóa / mở khóa thành viên",
    ),
    p(
        "workspace.members.role.assign",
        "workspace",
        "Gán vai trò cho thành viên",
    ),
    p(
        "workspace.roles.read",
        "workspace",
        "Xem vai trò và danh mục quyền",
    ),
    p("workspace.roles.create", "workspace", "Tạo vai trò"),
    p(
        "workspace.roles.update",
        "workspace",
        "Sửa vai trò và quyền",
    ),
    p("workspace.roles.delete", "workspace", "Xóa vai trò"),
    p("audit.read", "audit", "Xem nhật ký kiểm toán"),
];

pub fn is_valid_permission(code: &str) -> bool {
    PERMISSIONS.iter().any(|d| d.code == code)
}

pub fn all_permission_codes() -> impl Iterator<Item = &'static str> {
    PERMISSIONS.iter().map(|d| d.code)
}

/// Mã vai trò mẫu `OWNER` (xem [`ROLE_TEMPLATES`]).
pub const OWNER_TEMPLATE: &str = "OWNER";

pub struct RoleTemplate {
    pub code: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    /// `OWNER` hoặc `MAU` (giá trị cột `vai_tro.loai`).
    pub kind: &'static str,
    /// Rỗng với OWNER: OWNER luôn có toàn bộ danh mục.
    pub permissions: &'static [&'static str],
}

pub const ROLE_TEMPLATES: &[RoleTemplate] = &[
    RoleTemplate {
        code: OWNER_TEMPLATE,
        name: "Chủ sở hữu",
        description: "Toàn quyền workspace. Không thể sửa hoặc xóa.",
        kind: "OWNER",
        permissions: &[],
    },
    RoleTemplate {
        code: "OPERATIONS_MANAGER",
        name: "Quản lý vận hành",
        description: "Quản lý phòng, khách thuê, hợp đồng, dịch vụ và chỉ số. Không có quyền tài chính hay quản lý thành viên.",
        kind: "MAU",
        permissions: &[
            "rooms.read",
            "rooms.create",
            "rooms.update",
            "rooms.archive",
            "tenants.read",
            "tenants.create",
            "tenants.update",
            "tenants.archive",
            "contracts.read",
            "contracts.create",
            "contracts.update",
            "contracts.terminate",
            "services.read",
            "services.manage",
            "usage.read",
            "usage.create",
            "usage.update",
            "invoices.read",
            "invoices.create",
            "invoices.update",
            "receipts.read",
            "reports.operations.read",
            "pricing.read",
            "pricing.analyze",
        ],
    },
    RoleTemplate {
        code: "ACCOUNTANT_CASHIER",
        name: "Kế toán / Thu ngân",
        description: "Lập hóa đơn, thu tiền, đối soát phiếu thu và xem báo cáo tài chính.",
        kind: "MAU",
        permissions: &[
            "rooms.read",
            "tenants.read",
            "contracts.read",
            "services.read",
            "usage.read",
            "invoices.read",
            "invoices.create",
            "invoices.update",
            "invoices.void",
            "receipts.read",
            "receipts.create",
            "receipts.update",
            "receipts.reconcile",
            "reports.financial.read",
            "reports.export",
        ],
    },
    RoleTemplate {
        code: "RECEPTION",
        name: "Lễ tân",
        description: "Tiếp nhận khách thuê và nhập chỉ số. Không có quyền tài chính.",
        kind: "MAU",
        permissions: &[
            "rooms.read",
            "tenants.read",
            "tenants.create",
            "tenants.update",
            "contracts.read",
            "services.read",
            "usage.read",
            "usage.create",
        ],
    },
    RoleTemplate {
        code: "READ_ONLY",
        name: "Chỉ xem",
        description: "Chỉ đọc dữ liệu vận hành, không thao tác thay đổi.",
        kind: "MAU",
        permissions: &[
            "rooms.read",
            "tenants.read",
            "contracts.read",
            "services.read",
            "usage.read",
            "invoices.read",
            "receipts.read",
            "reports.operations.read",
            "pricing.read",
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn catalog_has_no_duplicates_or_wildcards() {
        let codes: BTreeSet<_> = all_permission_codes().collect();
        assert_eq!(codes.len(), PERMISSIONS.len());
        assert!(codes.iter().all(|c| !c.contains('*')));
        assert_eq!(PERMISSIONS.len(), 40);
    }

    #[test]
    fn templates_only_use_catalog_permissions() {
        for t in ROLE_TEMPLATES {
            for code in t.permissions {
                assert!(is_valid_permission(code), "{} dùng quyền lạ {code}", t.code);
            }
        }
    }

    #[test]
    fn exactly_one_owner_template_and_four_sample_roles() {
        assert_eq!(
            ROLE_TEMPLATES.iter().filter(|t| t.kind == "OWNER").count(),
            1
        );
        assert_eq!(ROLE_TEMPLATES.iter().filter(|t| t.kind == "MAU").count(), 4);
    }

    #[test]
    fn sample_roles_do_not_get_privileged_permissions_by_default() {
        let has = |role: &str, perm: &str| {
            ROLE_TEMPLATES
                .iter()
                .find(|t| t.code == role)
                .unwrap()
                .permissions
                .contains(&perm)
        };
        for role in [
            "OPERATIONS_MANAGER",
            "ACCOUNTANT_CASHIER",
            "RECEPTION",
            "READ_ONLY",
        ] {
            for perm in
                all_permission_codes().filter(|c| c.starts_with("workspace.") || *c == "audit.read")
            {
                assert!(!has(role, perm), "{role} không được có {perm}");
            }
        }
        // Quyền hủy / tài chính chỉ có ở vai trò cần chúng.
        for role in ["OPERATIONS_MANAGER", "RECEPTION", "READ_ONLY"] {
            for perm in [
                "invoices.void",
                "receipts.reconcile",
                "reports.financial.read",
                "pricing.apply",
            ] {
                assert!(!has(role, perm), "{role} không được có {perm}");
            }
        }
        assert!(!has("RECEPTION", "contracts.terminate"));
        assert!(!has("READ_ONLY", "rooms.create"));
        assert!(has("ACCOUNTANT_CASHIER", "invoices.void"));
        assert!(!has("ACCOUNTANT_CASHIER", "contracts.terminate"));
    }

    /// Ma trận trong migration SQL phải khớp catalog trong code.
    #[test]
    fn migration_matches_catalog() {
        let sql = include_str!("../../migrations/v4_workspace_rbac.sql");

        // 1) Danh mục quyền: ('ma.quyen', 'nhom', 'mo ta')
        // Các chuỗi trong dấu nháy đơn của một dòng SQL (không có nháy lồng trong file này).
        let quoted = |line: &str| -> Vec<String> {
            line.split('\'')
                .skip(1)
                .step_by(2)
                .map(str::to_string)
                .collect()
        };

        let mut sql_codes = BTreeSet::new();
        for line in sql.lines().map(str::trim) {
            if line.starts_with("('") {
                let q = quoted(line);
                if q.len() == 3 {
                    sql_codes.insert(q[0].clone());
                }
            }
        }
        let code_codes: BTreeSet<_> = all_permission_codes().map(str::to_string).collect();
        assert_eq!(
            sql_codes, code_codes,
            "danh mục quyền trong SQL lệch với code"
        );

        // 2) Ma trận vai trò mẫu: `UNION ALL SELECT 'ROLE', 'perm'` (+ dòng SELECT đầu có AS `ma_mau`)
        let mut sql_pairs = BTreeSet::new();
        for line in sql.lines().map(str::trim) {
            let is_pair_line = line.starts_with("UNION ALL SELECT '")
                || (line.starts_with("SELECT '") && line.contains("AS `ma_mau`, '"));
            if !is_pair_line {
                continue;
            }
            let q = quoted(line);
            if q.len() == 2 && is_valid_permission(&q[1]) {
                sql_pairs.insert((q[0].clone(), q[1].clone()));
            }
        }
        let mut code_pairs = BTreeSet::new();
        for t in ROLE_TEMPLATES.iter().filter(|t| t.kind == "MAU") {
            for perm in t.permissions {
                code_pairs.insert((t.code.to_string(), perm.to_string()));
            }
        }
        assert_eq!(
            sql_pairs, code_pairs,
            "ma trận vai trò mẫu trong SQL lệch với code"
        );
    }
}
