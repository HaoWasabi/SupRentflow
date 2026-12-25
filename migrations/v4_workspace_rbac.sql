-- V4: workspace + phân quyền động (RBAC).
--
-- Dùng cho CSDL ĐANG CÓ DỮ LIỆU (đã chạy database.sql / v3_room_details.sql).
-- Script CHỈ THÊM bảng và dữ liệu mới; không sửa, không xóa, không đổi khóa của bảng cũ.
-- Mọi khóa `ma_quan_ly` / `ma_nguoi_quan_ly` hiện có được giữ nguyên: mỗi tài khoản hiện có
-- trở thành một workspace có `ma_chu_so_huu_cu` (legacy_owner_id) = `ma_tai_khoan` đó.
--
-- Sao lưu trước: mysqldump -u root -p so_tro_online > backup.sql
-- Chạy:          mysql -u root -p so_tro_online < migrations/v4_workspace_rbac.sql
--
-- Script chạy lại được (idempotent): CREATE TABLE IF NOT EXISTS, INSERT IGNORE và
-- INSERT ... WHERE NOT EXISTS. Chạy lần hai không thêm dòng nào. (DDL của MySQL tự commit nên
-- script không bọc trong transaction; nếu bị ngắt giữa chừng, chạy lại để hoàn tất.)
--
-- Lưu ý đồng bộ: danh mục quyền và ma trận quyền của vai trò mẫu bên dưới phải khớp
-- `src/rbac/catalog.rs`. Unit test `migration_matches_catalog` kiểm tra sự khớp này.

SET NAMES utf8mb4;

-- ---------------------------------------------------------------------------
-- 1. Workspace. `ma_chu_so_huu_cu` là khóa dữ liệu cũ, KHÔNG đổi sau khi tạo.
--    `ma_chu_so_huu` là tài khoản đang giữ vai trò Chủ sở hữu (đổi qua luồng chuyển quyền).
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS `khong_gian_lam_viec` (
  `ma_khong_gian` int NOT NULL AUTO_INCREMENT,
  `ten` varchar(255) NOT NULL,
  `ma_chu_so_huu_cu` int NOT NULL COMMENT 'legacy_owner_id: giá trị ma_quan_ly / ma_nguoi_quan_ly của dữ liệu nghiệp vụ, không bao giờ đổi',
  `ma_chu_so_huu` int NOT NULL COMMENT 'Tài khoản đang là Chủ sở hữu workspace',
  `trang_thai` enum('hoatDong','tamKhoa') NOT NULL DEFAULT 'hoatDong',
  `ngay_tao` datetime(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
  PRIMARY KEY (`ma_khong_gian`),
  UNIQUE KEY `UK_khong_gian_chu_so_huu_cu` (`ma_chu_so_huu_cu`),
  KEY `IDX_khong_gian_chu_so_huu` (`ma_chu_so_huu`),
  CONSTRAINT `FK_khong_gian_chu_so_huu_cu` FOREIGN KEY (`ma_chu_so_huu_cu`) REFERENCES `tai_khoan` (`ma_tai_khoan`),
  CONSTRAINT `FK_khong_gian_chu_so_huu` FOREIGN KEY (`ma_chu_so_huu`) REFERENCES `tai_khoan` (`ma_tai_khoan`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

-- Thành viên workspace. Mỗi tài khoản thuộc tối đa MỘT workspace (UK_thanh_vien_tai_khoan):
-- server luôn suy ra workspace từ tài khoản, không có tham số chọn workspace do client gửi.
CREATE TABLE IF NOT EXISTS `thanh_vien_khong_gian` (
  `ma_thanh_vien` int NOT NULL AUTO_INCREMENT,
  `ma_khong_gian` int NOT NULL,
  `ma_tai_khoan` int NOT NULL,
  `trang_thai` enum('hoatDong','biKhoa') NOT NULL DEFAULT 'hoatDong',
  `ma_nguoi_moi` int DEFAULT NULL COMMENT 'Tài khoản đã mời (NULL với chủ sở hữu ban đầu)',
  `ngay_tham_gia` datetime(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
  `ngay_cap_nhat` datetime(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6) ON UPDATE CURRENT_TIMESTAMP(6),
  PRIMARY KEY (`ma_thanh_vien`),
  UNIQUE KEY `UK_thanh_vien_tai_khoan` (`ma_tai_khoan`),
  UNIQUE KEY `UK_thanh_vien_khong_gian` (`ma_thanh_vien`, `ma_khong_gian`),
  KEY `IDX_thanh_vien_khong_gian_ws` (`ma_khong_gian`, `trang_thai`),
  CONSTRAINT `FK_thanh_vien_khong_gian` FOREIGN KEY (`ma_khong_gian`) REFERENCES `khong_gian_lam_viec` (`ma_khong_gian`),
  CONSTRAINT `FK_thanh_vien_tai_khoan` FOREIGN KEY (`ma_tai_khoan`) REFERENCES `tai_khoan` (`ma_tai_khoan`),
  CONSTRAINT `FK_thanh_vien_nguoi_moi` FOREIGN KEY (`ma_nguoi_moi`) REFERENCES `tai_khoan` (`ma_tai_khoan`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

-- Vai trò theo workspace. loai: OWNER (đúng 1 vai trò mỗi workspace, bất biến),
-- MAU (vai trò mẫu tạo sẵn, chủ sở hữu được sửa/xóa), TUY_CHINH (do chủ workspace tạo).
CREATE TABLE IF NOT EXISTS `vai_tro` (
  `ma_vai_tro` int NOT NULL AUTO_INCREMENT,
  `ma_khong_gian` int NOT NULL,
  `ten` varchar(80) NOT NULL,
  `mo_ta` varchar(255) DEFAULT NULL,
  `loai` enum('OWNER','MAU','TUY_CHINH') NOT NULL,
  `ma_mau` varchar(40) DEFAULT NULL COMMENT 'Khóa vai trò mẫu: OWNER, OPERATIONS_MANAGER, ...',
  `owner_key` tinyint GENERATED ALWAYS AS (IF(`loai` = 'OWNER', 1, NULL)) STORED,
  `ngay_tao` datetime(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
  `ngay_cap_nhat` datetime(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6) ON UPDATE CURRENT_TIMESTAMP(6),
  PRIMARY KEY (`ma_vai_tro`),
  UNIQUE KEY `UK_vai_tro_ten` (`ma_khong_gian`, `ten`),
  UNIQUE KEY `UK_vai_tro_owner` (`ma_khong_gian`, `owner_key`),
  UNIQUE KEY `UK_vai_tro_khong_gian` (`ma_vai_tro`, `ma_khong_gian`),
  CONSTRAINT `FK_vai_tro_khong_gian` FOREIGN KEY (`ma_khong_gian`) REFERENCES `khong_gian_lam_viec` (`ma_khong_gian`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

-- Danh mục quyền do hệ thống quản lý (đồng bộ từ backend khi khởi động).
CREATE TABLE IF NOT EXISTS `quyen` (
  `ma_quyen` varchar(64) NOT NULL,
  `nhom` varchar(40) NOT NULL,
  `mo_ta` varchar(255) NOT NULL,
  PRIMARY KEY (`ma_quyen`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

-- Quyền của vai trò. Vai trò OWNER không có dòng ở đây: backend luôn cấp toàn bộ danh mục cho OWNER.
CREATE TABLE IF NOT EXISTS `vai_tro_quyen` (
  `ma_vai_tro` int NOT NULL,
  `ma_quyen` varchar(64) NOT NULL,
  PRIMARY KEY (`ma_vai_tro`, `ma_quyen`),
  KEY `IDX_vai_tro_quyen_quyen` (`ma_quyen`),
  CONSTRAINT `FK_vai_tro_quyen_vai_tro` FOREIGN KEY (`ma_vai_tro`) REFERENCES `vai_tro` (`ma_vai_tro`) ON DELETE CASCADE,
  CONSTRAINT `FK_vai_tro_quyen_quyen` FOREIGN KEY (`ma_quyen`) REFERENCES `quyen` (`ma_quyen`) ON UPDATE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

-- Vai trò của thành viên (1 vai trò / thành viên). Khóa ngoại ghép bắt buộc thành viên và vai trò
-- cùng workspace ngay ở mức CSDL.
CREATE TABLE IF NOT EXISTS `thanh_vien_vai_tro` (
  `ma_thanh_vien` int NOT NULL,
  `ma_khong_gian` int NOT NULL,
  `ma_vai_tro` int NOT NULL,
  `ngay_gan` datetime(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
  PRIMARY KEY (`ma_thanh_vien`),
  KEY `IDX_thanh_vien_vai_tro_vai_tro` (`ma_vai_tro`),
  CONSTRAINT `FK_tvvt_thanh_vien` FOREIGN KEY (`ma_thanh_vien`, `ma_khong_gian`)
    REFERENCES `thanh_vien_khong_gian` (`ma_thanh_vien`, `ma_khong_gian`) ON DELETE CASCADE,
  CONSTRAINT `FK_tvvt_vai_tro` FOREIGN KEY (`ma_vai_tro`, `ma_khong_gian`)
    REFERENCES `vai_tro` (`ma_vai_tro`, `ma_khong_gian`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

-- Lời mời: token dùng một lần, có hạn, chỉ lưu SHA-256 (hex) của token.
CREATE TABLE IF NOT EXISTS `loi_moi_khong_gian` (
  `ma_loi_moi` bigint NOT NULL AUTO_INCREMENT,
  `ma_khong_gian` int NOT NULL,
  `email` varchar(255) NOT NULL,
  `ma_vai_tro` int NOT NULL,
  `token_hash` char(64) NOT NULL,
  `het_han_luc` datetime(6) NOT NULL,
  `trang_thai` enum('choXuLy','daChapNhan','daThuHoi','hetHan') NOT NULL DEFAULT 'choXuLy',
  `ma_nguoi_moi` int NOT NULL,
  `ngay_tao` datetime(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
  `ngay_su_dung` datetime(6) DEFAULT NULL,
  `ma_tai_khoan_chap_nhan` int DEFAULT NULL,
  `pending_key` tinyint GENERATED ALWAYS AS (IF(`trang_thai` = 'choXuLy', 1, NULL)) STORED,
  PRIMARY KEY (`ma_loi_moi`),
  UNIQUE KEY `UK_loi_moi_token` (`token_hash`),
  UNIQUE KEY `UK_loi_moi_cho_xu_ly` (`ma_khong_gian`, `email`, `pending_key`),
  KEY `IDX_loi_moi_khong_gian` (`ma_khong_gian`, `trang_thai`),
  CONSTRAINT `FK_loi_moi_vai_tro` FOREIGN KEY (`ma_vai_tro`, `ma_khong_gian`)
    REFERENCES `vai_tro` (`ma_vai_tro`, `ma_khong_gian`),
  CONSTRAINT `FK_loi_moi_nguoi_moi` FOREIGN KEY (`ma_nguoi_moi`) REFERENCES `tai_khoan` (`ma_tai_khoan`),
  CONSTRAINT `FK_loi_moi_chap_nhan` FOREIGN KEY (`ma_tai_khoan_chap_nhan`) REFERENCES `tai_khoan` (`ma_tai_khoan`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

-- Nhật ký kiểm toán (chỉ thêm, không có API sửa/xóa). Không ghi token, mật khẩu hay dữ liệu bí mật.
CREATE TABLE IF NOT EXISTS `nhat_ky_kiem_toan` (
  `ma_nhat_ky` bigint NOT NULL AUTO_INCREMENT,
  `ma_khong_gian` int NOT NULL,
  `ma_nguoi_thuc_hien` int DEFAULT NULL COMMENT 'actor_id: tài khoản thao tác (NULL = hệ thống)',
  `hanh_dong` varchar(64) NOT NULL,
  `loai_doi_tuong` varchar(40) NOT NULL,
  `ma_doi_tuong` varchar(64) DEFAULT NULL,
  `chi_tiet` json DEFAULT NULL,
  `thoi_gian` datetime(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
  PRIMARY KEY (`ma_nhat_ky`),
  KEY `IDX_kiem_toan_khong_gian_thoi_gian` (`ma_khong_gian`, `thoi_gian`),
  KEY `IDX_kiem_toan_hanh_dong` (`ma_khong_gian`, `hanh_dong`),
  CONSTRAINT `FK_kiem_toan_khong_gian` FOREIGN KEY (`ma_khong_gian`) REFERENCES `khong_gian_lam_viec` (`ma_khong_gian`),
  CONSTRAINT `FK_kiem_toan_nguoi_thuc_hien` FOREIGN KEY (`ma_nguoi_thuc_hien`) REFERENCES `tai_khoan` (`ma_tai_khoan`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

-- ---------------------------------------------------------------------------
-- 2. Danh mục quyền (khớp src/rbac/catalog.rs)
-- ---------------------------------------------------------------------------
INSERT IGNORE INTO `quyen` (`ma_quyen`, `nhom`, `mo_ta`) VALUES
  ('rooms.read', 'rooms', 'Xem phòng'),
  ('rooms.create', 'rooms', 'Tạo / nhập phòng'),
  ('rooms.update', 'rooms', 'Sửa phòng, tiện nghi, hình ảnh'),
  ('rooms.archive', 'rooms', 'Xóa (lưu trữ) phòng'),
  ('tenants.read', 'tenants', 'Xem khách thuê'),
  ('tenants.create', 'tenants', 'Thêm khách thuê'),
  ('tenants.update', 'tenants', 'Sửa khách thuê'),
  ('tenants.archive', 'tenants', 'Xóa / khôi phục khách thuê'),
  ('contracts.read', 'contracts', 'Xem hợp đồng'),
  ('contracts.create', 'contracts', 'Tạo hợp đồng'),
  ('contracts.update', 'contracts', 'Sửa hợp đồng, khách trong hợp đồng'),
  ('contracts.terminate', 'contracts', 'Chấm dứt / thanh lý hợp đồng'),
  ('services.read', 'services', 'Xem danh mục dịch vụ'),
  ('services.manage', 'services', 'Quản lý danh mục dịch vụ'),
  ('usage.read', 'usage', 'Xem chỉ số điện nước'),
  ('usage.create', 'usage', 'Nhập chỉ số điện nước'),
  ('usage.update', 'usage', 'Sửa / xóa chỉ số điện nước'),
  ('invoices.read', 'invoices', 'Xem hóa đơn'),
  ('invoices.create', 'invoices', 'Lập hóa đơn'),
  ('invoices.update', 'invoices', 'Sửa hóa đơn'),
  ('invoices.void', 'invoices', 'Hủy hóa đơn'),
  ('receipts.read', 'receipts', 'Xem phiếu thu'),
  ('receipts.create', 'receipts', 'Lập phiếu thu, thu nợ'),
  ('receipts.update', 'receipts', 'Sửa ghi chú phiếu thu'),
  ('receipts.reconcile', 'receipts', 'Đối soát / hủy phiếu thu, cấn trừ cọc'),
  ('reports.operations.read', 'reports', 'Xem báo cáo vận hành'),
  ('reports.financial.read', 'reports', 'Xem báo cáo tài chính'),
  ('reports.export', 'reports', 'Xuất file báo cáo / dữ liệu'),
  ('pricing.read', 'pricing', 'Xem đề xuất và lịch sử giá'),
  ('pricing.analyze', 'pricing', 'Chạy phân tích giá'),
  ('pricing.apply', 'pricing', 'Áp dụng giá đề xuất'),
  ('workspace.members.read', 'workspace', 'Xem thành viên và lời mời'),
  ('workspace.members.invite', 'workspace', 'Mời thành viên'),
  ('workspace.members.deactivate', 'workspace', 'Khóa / mở khóa thành viên'),
  ('workspace.members.role.assign', 'workspace', 'Gán vai trò cho thành viên'),
  ('workspace.roles.read', 'workspace', 'Xem vai trò và danh mục quyền'),
  ('workspace.roles.create', 'workspace', 'Tạo vai trò'),
  ('workspace.roles.update', 'workspace', 'Sửa vai trò và quyền'),
  ('workspace.roles.delete', 'workspace', 'Xóa vai trò'),
  ('audit.read', 'audit', 'Xem nhật ký kiểm toán');

-- ---------------------------------------------------------------------------
-- 3. Backfill: mỗi tài khoản hiện có -> 1 workspace + thành viên Chủ sở hữu.
--    Tài khoản đã xóa (daXoa) vẫn có workspace để dữ liệu cũ còn ánh xạ, nhưng thành viên bị khóa.
-- ---------------------------------------------------------------------------
INSERT INTO `khong_gian_lam_viec` (`ten`, `ma_chu_so_huu_cu`, `ma_chu_so_huu`)
SELECT COALESCE(NULLIF(TRIM(tk.`ho_ten`), ''), tk.`email`), tk.`ma_tai_khoan`, tk.`ma_tai_khoan`
FROM `tai_khoan` tk
WHERE NOT EXISTS (
  SELECT 1 FROM `khong_gian_lam_viec` w WHERE w.`ma_chu_so_huu_cu` = tk.`ma_tai_khoan`
);

-- Vai trò OWNER + 4 vai trò mẫu cho mỗi workspace chưa có.
INSERT INTO `vai_tro` (`ma_khong_gian`, `ten`, `mo_ta`, `loai`, `ma_mau`)
SELECT w.`ma_khong_gian`, t.`ten`, t.`mo_ta`, t.`loai`, t.`ma_mau`
FROM `khong_gian_lam_viec` w
JOIN (
  SELECT 'OWNER' AS `ma_mau`, 'Chủ sở hữu' AS `ten`, 'Toàn quyền workspace. Không thể sửa hoặc xóa.' AS `mo_ta`, 'OWNER' AS `loai`
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'Quản lý vận hành', 'Quản lý phòng, khách thuê, hợp đồng, dịch vụ và chỉ số. Không có quyền tài chính hay quản lý thành viên.', 'MAU'
  UNION ALL SELECT 'ACCOUNTANT_CASHIER', 'Kế toán / Thu ngân', 'Lập hóa đơn, thu tiền, đối soát phiếu thu và xem báo cáo tài chính.', 'MAU'
  UNION ALL SELECT 'RECEPTION', 'Lễ tân', 'Tiếp nhận khách thuê và nhập chỉ số. Không có quyền tài chính.', 'MAU'
  UNION ALL SELECT 'READ_ONLY', 'Chỉ xem', 'Chỉ đọc dữ liệu vận hành, không thao tác thay đổi.', 'MAU'
) t
WHERE NOT EXISTS (
  SELECT 1 FROM `vai_tro` r WHERE r.`ma_khong_gian` = w.`ma_khong_gian` AND r.`ma_mau` = t.`ma_mau`
);

-- Quyền của vai trò mẫu (OWNER không lưu dòng nào). Mỗi dòng: (khóa vai trò mẫu, mã quyền).
INSERT IGNORE INTO `vai_tro_quyen` (`ma_vai_tro`, `ma_quyen`)
SELECT r.`ma_vai_tro`, m.`ma_quyen`
FROM `vai_tro` r
JOIN (
  SELECT 'OPERATIONS_MANAGER' AS `ma_mau`, 'rooms.read' AS `ma_quyen`
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'rooms.create'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'rooms.update'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'rooms.archive'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'tenants.read'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'tenants.create'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'tenants.update'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'tenants.archive'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'contracts.read'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'contracts.create'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'contracts.update'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'contracts.terminate'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'services.read'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'services.manage'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'usage.read'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'usage.create'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'usage.update'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'invoices.read'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'invoices.create'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'invoices.update'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'receipts.read'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'reports.operations.read'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'pricing.read'
  UNION ALL SELECT 'OPERATIONS_MANAGER', 'pricing.analyze'
  UNION ALL SELECT 'ACCOUNTANT_CASHIER', 'rooms.read'
  UNION ALL SELECT 'ACCOUNTANT_CASHIER', 'tenants.read'
  UNION ALL SELECT 'ACCOUNTANT_CASHIER', 'contracts.read'
  UNION ALL SELECT 'ACCOUNTANT_CASHIER', 'services.read'
  UNION ALL SELECT 'ACCOUNTANT_CASHIER', 'usage.read'
  UNION ALL SELECT 'ACCOUNTANT_CASHIER', 'invoices.read'
  UNION ALL SELECT 'ACCOUNTANT_CASHIER', 'invoices.create'
  UNION ALL SELECT 'ACCOUNTANT_CASHIER', 'invoices.update'
  UNION ALL SELECT 'ACCOUNTANT_CASHIER', 'invoices.void'
  UNION ALL SELECT 'ACCOUNTANT_CASHIER', 'receipts.read'
  UNION ALL SELECT 'ACCOUNTANT_CASHIER', 'receipts.create'
  UNION ALL SELECT 'ACCOUNTANT_CASHIER', 'receipts.update'
  UNION ALL SELECT 'ACCOUNTANT_CASHIER', 'receipts.reconcile'
  UNION ALL SELECT 'ACCOUNTANT_CASHIER', 'reports.financial.read'
  UNION ALL SELECT 'ACCOUNTANT_CASHIER', 'reports.export'
  UNION ALL SELECT 'RECEPTION', 'rooms.read'
  UNION ALL SELECT 'RECEPTION', 'tenants.read'
  UNION ALL SELECT 'RECEPTION', 'tenants.create'
  UNION ALL SELECT 'RECEPTION', 'tenants.update'
  UNION ALL SELECT 'RECEPTION', 'contracts.read'
  UNION ALL SELECT 'RECEPTION', 'services.read'
  UNION ALL SELECT 'RECEPTION', 'usage.read'
  UNION ALL SELECT 'RECEPTION', 'usage.create'
  UNION ALL SELECT 'READ_ONLY', 'rooms.read'
  UNION ALL SELECT 'READ_ONLY', 'tenants.read'
  UNION ALL SELECT 'READ_ONLY', 'contracts.read'
  UNION ALL SELECT 'READ_ONLY', 'services.read'
  UNION ALL SELECT 'READ_ONLY', 'usage.read'
  UNION ALL SELECT 'READ_ONLY', 'invoices.read'
  UNION ALL SELECT 'READ_ONLY', 'receipts.read'
  UNION ALL SELECT 'READ_ONLY', 'reports.operations.read'
  UNION ALL SELECT 'READ_ONLY', 'pricing.read'
) m ON m.`ma_mau` = r.`ma_mau`
WHERE r.`loai` = 'MAU'
  -- Chỉ nạp cho vai trò mẫu CHƯA có quyền nào: chạy lại không ghi đè chỉnh sửa của chủ workspace.
  AND NOT EXISTS (SELECT 1 FROM `vai_tro_quyen` x WHERE x.`ma_vai_tro` = r.`ma_vai_tro`);

-- Thành viên Chủ sở hữu ban đầu + gán vai trò OWNER.
INSERT INTO `thanh_vien_khong_gian` (`ma_khong_gian`, `ma_tai_khoan`, `trang_thai`)
SELECT w.`ma_khong_gian`, w.`ma_chu_so_huu`, IF(tk.`trang_thai` = 'hoatDong', 'hoatDong', 'biKhoa')
FROM `khong_gian_lam_viec` w
JOIN `tai_khoan` tk ON tk.`ma_tai_khoan` = w.`ma_chu_so_huu`
WHERE NOT EXISTS (
  SELECT 1 FROM `thanh_vien_khong_gian` m WHERE m.`ma_tai_khoan` = w.`ma_chu_so_huu`
);

INSERT INTO `thanh_vien_vai_tro` (`ma_thanh_vien`, `ma_khong_gian`, `ma_vai_tro`)
SELECT m.`ma_thanh_vien`, m.`ma_khong_gian`, r.`ma_vai_tro`
FROM `thanh_vien_khong_gian` m
JOIN `khong_gian_lam_viec` w ON w.`ma_khong_gian` = m.`ma_khong_gian` AND w.`ma_chu_so_huu` = m.`ma_tai_khoan`
JOIN `vai_tro` r ON r.`ma_khong_gian` = m.`ma_khong_gian` AND r.`loai` = 'OWNER'
WHERE NOT EXISTS (
  SELECT 1 FROM `thanh_vien_vai_tro` x WHERE x.`ma_thanh_vien` = m.`ma_thanh_vien`
);

-- ---------------------------------------------------------------------------
-- 4. Kiểm tra sau khi chạy (chạy tay): mọi tài khoản phải có đúng 1 workspace, 1 thành viên,
--    1 vai trò OWNER; các cột ma_quan_ly của dữ liệu cũ phải trỏ tới workspace tồn tại.
--      SELECT COUNT(*) FROM tai_khoan;                        -- = số workspace
--      SELECT COUNT(*) FROM khong_gian_lam_viec;
--      SELECT COUNT(*) FROM thanh_vien_vai_tro;               -- = số workspace
--      SELECT COUNT(*) FROM phong p LEFT JOIN khong_gian_lam_viec w
--        ON w.ma_chu_so_huu_cu = p.ma_quan_ly WHERE p.ma_quan_ly IS NOT NULL AND w.ma_khong_gian IS NULL;  -- = 0
-- ---------------------------------------------------------------------------
