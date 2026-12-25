-- Script MySQL 8.0.16+ dựng schema mới và nạp dữ liệu demo.
-- CẢNH BÁO: script xóa toàn bộ dữ liệu trong 18 bảng nghiệp vụ và 8 bảng workspace/RBAC bên dưới.
-- CSDL đang có dữ liệu: dùng migrations/v3_room_details.sql, v4_workspace_rbac.sql thay vì script này.
-- Dựng mới: chạy script này rồi chạy migrations/v4_workspace_rbac.sql.
-- Sao lưu trước: mysqldump -u root -p so_tro_online > backup.sql
-- Tạo CSDL nếu chưa có: mysql -u root -p -e "CREATE DATABASE IF NOT EXISTS so_tro_online CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_ai_ci"
-- Chạy: mysql -u root -p so_tro_online < migrations/database.sql
-- Chạy với CSDL đã chọn là so_tro_online; script không chứa câu lệnh USE.
--
-- Tài khoản demo (mật khẩu chung: Demo@123456):
--   chutro.demo@sotro.vn - chủ trọ chính, có đủ dữ liệu
--   chutro2.demo@sotro.vn - chủ trọ thứ hai, kiểm tra phân quyền
--   taikhoan.daxoa@sotro.vn - tài khoản đã xóa, đăng nhập phải bị từ chối
--
-- Kịch bản kiểm thử (kỳ hiện tại 12/2026):
--   * P101 (HĐ 1): bắt đầu giữa tháng 9/2026; hóa đơn 10/2026 trả một phần,
--     tháng 11/2026 còn nợ; đã có chỉ số tháng 12/2026 để thử lập hóa đơn.
--   * P102 (HĐ 2): đã trả đủ; hóa đơn 11/2026 có một phiếu thu đã hủy.
--   * P103 (HĐ 3): 3 khách vào ở ngày 15/11; hóa đơn tính theo ngày, chưa trả.
--   * P201 (HĐ 4): có chỉ số tháng 11/2026 nhưng chưa lập hóa đơn.
--   * P203 (HĐ 5): hợp đồng hết hạn, đã thanh lý; tháng cuối cấn trừ tiền cọc.
--   * P301 đang bảo trì; P202/P302 trống; khách Mai Thị Kim đã xóa.

SET NAMES utf8mb4;

-- Bảng V4 (workspace/RBAC) tham chiếu tai_khoan nên phải xóa trước. Sau khi chạy script này,
-- chạy tiếp migrations/v4_workspace_rbac.sql để tạo lại workspace cho các tài khoản demo.
DROP TABLE IF EXISTS `nhat_ky_kiem_toan`;
DROP TABLE IF EXISTS `loi_moi_khong_gian`;
DROP TABLE IF EXISTS `thanh_vien_vai_tro`;
DROP TABLE IF EXISTS `vai_tro_quyen`;
DROP TABLE IF EXISTS `quyen`;
DROP TABLE IF EXISTS `vai_tro`;
DROP TABLE IF EXISTS `thanh_vien_khong_gian`;
DROP TABLE IF EXISTS `khong_gian_lam_viec`;

DROP TABLE IF EXISTS `phieu_thu`;
DROP TABLE IF EXISTS `chi_tiet_hoa_don`;
DROP TABLE IF EXISTS `hoa_don`;
DROP TABLE IF EXISTS `su_dung_dich_vu_chi_tiet`;
DROP TABLE IF EXISTS `hop_dong_dich_vu`;
DROP TABLE IF EXISTS `hop_dong_khach_thue`;
DROP TABLE IF EXISTS `su_dung_dich_vu`;
DROP TABLE IF EXISTS `hop_dong_phong`;
DROP TABLE IF EXISTS `lich_su_gia_phong`;
DROP TABLE IF EXISTS `lich_su_du_doan_gia`;
DROP TABLE IF EXISTS `dich_vu`;
DROP TABLE IF EXISTS `khach_thue`;
DROP TABLE IF EXISTS `phong_hinh_anh`;
DROP TABLE IF EXISTS `phong_tien_nghi`;
DROP TABLE IF EXISTS `tien_nghi`;
DROP TABLE IF EXISTS `phong`;
DROP TABLE IF EXISTS `khoi_phuc_mat_khau`;
DROP TABLE IF EXISTS `tai_khoan`;

CREATE DATABASE IF NOT EXISTS `so_tro_online`
  CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_ai_ci;

CREATE TABLE `tai_khoan` (
  `ma_tai_khoan` int NOT NULL AUTO_INCREMENT,
  `dien_thoai` varchar(255),
  `email` varchar(255) NOT NULL,
  `ho_ten` varchar(255),
  `ma_can_cuoc` varchar(255),
  `mat_khau` varchar(255),
  `ngay_sinh` datetime(6),
  `ngay_tao` datetime(6) DEFAULT NULL,
  `thuong_tru` varchar(255),
  `trang_thai` enum('daXoa','hoatDong') DEFAULT NULL,
  PRIMARY KEY (`ma_tai_khoan`),
  UNIQUE KEY `UK_tai_khoan_email` (`email`),
  UNIQUE KEY `UK_tai_khoan_ma_can_cuoc` (`ma_can_cuoc`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;
CREATE TABLE `khoi_phuc_mat_khau` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `token` varchar(255) NOT NULL,
  `email` varchar(255) NOT NULL,
  `het_han_luc` datetime(6) NOT NULL,
  `da_su_dung` tinyint(1) NOT NULL DEFAULT 0,
  `duoc_tao_luc` datetime(6) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `UK_khoi_phuc_mat_khau_token` (`token`),
  KEY `IDX_khoi_phuc_mat_khau_email` (`email`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;
CREATE TABLE `phong` (
  `ma_phong` int NOT NULL AUTO_INCREMENT,
  `chieu_dai` decimal(38,2) DEFAULT NULL,
  `chieu_rong` decimal(38,2) DEFAULT NULL,
  `dia_chi` varchar(255) DEFAULT NULL,
  `gia_thue_co_ban` decimal(38,2) DEFAULT NULL,
  `loai_phong` varchar(255) DEFAULT NULL,
  `ten_phong` varchar(255) DEFAULT NULL,
  `trang_thai` enum('baoTri','daXoa','hoatDong','phongTrong') DEFAULT NULL,
  `vat_dung` varchar(255) DEFAULT NULL,
  `ma_quan_ly` int DEFAULT NULL,
  `so_luong_khach_toi_da` int DEFAULT NULL,
  `vi_tri_tang` int DEFAULT NULL COMMENT '0 = tầng trệt, 1 = lầu 1, ...',
  `so_luong_xe` int DEFAULT NULL,
  `toilet` varchar(20) DEFAULT NULL COMMENT 'rieng | chung | khong',
  `de_xe` varchar(20) DEFAULT NULL COMMENT 'rieng | chung | khong',
  `san_phoi` varchar(20) DEFAULT NULL COMMENT 'rieng | chung | khong',
  `khoa_cong` varchar(20) DEFAULT NULL COMMENT 'vanTay | theTu | chiaKhoa | khong',
  `gio_giac` varchar(100) DEFAULT NULL,
  `nuoi_thu_cung` tinyint(1) DEFAULT NULL,
  `nhan_xe_dien` tinyint(1) DEFAULT NULL,
  `chung_chu` tinyint(1) DEFAULT NULL,
  `coc_giu_cho` decimal(38,2) DEFAULT NULL,
  `hen_don_vao_ngay` int DEFAULT NULL COMMENT 'Số ngày tối đa giữ chỗ trước khi dọn vào',
  `link_google_map` varchar(500) DEFAULT NULL,
  `tien_ich_xung_quanh` text DEFAULT NULL,
  `ghi_chu` text DEFAULT NULL,
  PRIMARY KEY (`ma_phong`),
  KEY `FK_phong_quan_ly` (`ma_quan_ly`),
  KEY `IDX_phong_vi_tri_tang` (`ma_quan_ly`, `vi_tri_tang`),
  CONSTRAINT `CK_phong_vi_tri_tang` CHECK (`vi_tri_tang` IS NULL OR `vi_tri_tang` BETWEEN 0 AND 200),
  CONSTRAINT `CK_phong_so_luong_xe` CHECK (`so_luong_xe` IS NULL OR `so_luong_xe` >= 0),
  CONSTRAINT `CK_phong_coc_giu_cho` CHECK (`coc_giu_cho` IS NULL OR `coc_giu_cho` >= 0),
  CONSTRAINT `CK_phong_hen_don_vao` CHECK (`hen_don_vao_ngay` IS NULL OR `hen_don_vao_ngay` >= 0),
  CONSTRAINT `FK_phong_quan_ly` FOREIGN KEY (`ma_quan_ly`) REFERENCES `tai_khoan` (`ma_tai_khoan`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `khach_thue` (
  `ma_khach` int NOT NULL AUTO_INCREMENT,
  `ho_ten` varchar(255) DEFAULT NULL,
  `ma_can_cuoc` varchar(255) DEFAULT NULL,
  `dien_thoai` varchar(255) DEFAULT NULL,
  `ngay_sinh` datetime(6) DEFAULT NULL,
  `ngay_tao` datetime(6) DEFAULT NULL,
  `thuong_tru` varchar(255) DEFAULT NULL,
  `trang_thai` enum('daXoa','hoatDong') DEFAULT NULL,
  `email` varchar(255) UNIQUE,
  `ma_nguoi_quan_ly` int DEFAULT NULL,
  PRIMARY KEY (`ma_khach`),
  KEY `FK_khach_thue_nguoi_quan_ly` (`ma_nguoi_quan_ly`),
  CONSTRAINT `FK_khach_thue_nguoi_quan_ly` FOREIGN KEY (`ma_nguoi_quan_ly`) REFERENCES `tai_khoan` (`ma_tai_khoan`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `dich_vu` (
  `ma_dich_vu` int NOT NULL AUTO_INCREMENT,
  `ten_dich_vu` varchar(120) NOT NULL,
  `don_vi_tinh` varchar(40) NOT NULL,
  `don_gia` decimal(38,2) NOT NULL,
  `kieu_tinh` varchar(24) NOT NULL,
  `trang_thai` varchar(24) NOT NULL DEFAULT 'hoatDong',
  `ma_quan_ly` int NOT NULL,
  `ngay_tao` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `ngay_cap_nhat` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  PRIMARY KEY (`ma_dich_vu`),
  KEY `IDX_dich_vu_quan_ly_trang_thai` (`ma_quan_ly`, `trang_thai`),
  CONSTRAINT `CK_dich_vu_don_gia` CHECK (`don_gia` >= 0),
  CONSTRAINT `CK_dich_vu_kieu_tinh` CHECK (`kieu_tinh` IN ('CO_DINH', 'SO_LUONG', 'CHI_SO')),
  CONSTRAINT `CK_dich_vu_trang_thai` CHECK (`trang_thai` IN ('hoatDong', 'daNgung')),
  CONSTRAINT `FK_dich_vu_quan_ly` FOREIGN KEY (`ma_quan_ly`) REFERENCES `tai_khoan` (`ma_tai_khoan`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `hop_dong_phong` (
  `ma_hop_dong_phong` int NOT NULL AUTO_INCREMENT,
  `ngay_bat_dau` date DEFAULT NULL,
  `ngay_ket_thuc` date DEFAULT NULL,
  `ngay_tao` date DEFAULT NULL,
  `tien_coc` decimal(38,2) DEFAULT NULL,
  `tien_phong` decimal(38,2) DEFAULT NULL,
  `trang_thai` enum('daXoa','hoatDong') DEFAULT NULL,
  `ma_phong` int DEFAULT NULL,
  `ma_quan_ly` int DEFAULT NULL,
  `ngay_thanh_ly` date DEFAULT NULL,
  PRIMARY KEY (`ma_hop_dong_phong`),
  CONSTRAINT `CK_hdp_ngay` CHECK (`ngay_ket_thuc` IS NULL OR `ngay_bat_dau` IS NULL OR `ngay_ket_thuc` >= `ngay_bat_dau`),
  CONSTRAINT `CK_hdp_tien` CHECK ((`tien_phong` IS NULL OR `tien_phong` >= 0) AND (`tien_coc` IS NULL OR `tien_coc` >= 0)),
  KEY `FK_hop_dong_phong_phong` (`ma_phong`),
  KEY `FK_hop_dong_phong_quan_ly` (`ma_quan_ly`),
  CONSTRAINT `FK_hop_dong_phong_quan_ly` FOREIGN KEY (`ma_quan_ly`) REFERENCES `tai_khoan` (`ma_tai_khoan`),
  CONSTRAINT `FK_hop_dong_phong_phong` FOREIGN KEY (`ma_phong`) REFERENCES `phong` (`ma_phong`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `hop_dong_dich_vu` (
  `id` int NOT NULL AUTO_INCREMENT,
  `ma_hop_dong_phong` int NOT NULL,
  `ma_dich_vu` int NOT NULL,
  `don_gia_thoa_thuan` decimal(38,2) NOT NULL,
  `so_luong_mac_dinh` decimal(38,2) DEFAULT NULL,
  `trang_thai` varchar(24) NOT NULL DEFAULT 'hoatDong',
  `ngay_tao` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `ngay_cap_nhat` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `UK_hop_dong_dich_vu` (`ma_hop_dong_phong`, `ma_dich_vu`),
  KEY `IDX_hop_dong_dich_vu_dich_vu` (`ma_dich_vu`),
  CONSTRAINT `CK_hop_dong_dich_vu_gia` CHECK (`don_gia_thoa_thuan` >= 0),
  CONSTRAINT `CK_hop_dong_dich_vu_so_luong` CHECK (`so_luong_mac_dinh` IS NULL OR `so_luong_mac_dinh` >= 0),
  CONSTRAINT `CK_hop_dong_dich_vu_trang_thai` CHECK (`trang_thai` IN ('hoatDong', 'daNgung')),
  CONSTRAINT `FK_hop_dong_dich_vu_hop_dong`
    FOREIGN KEY (`ma_hop_dong_phong`) REFERENCES `hop_dong_phong` (`ma_hop_dong_phong`),
  CONSTRAINT `FK_hop_dong_dich_vu_dich_vu`
    FOREIGN KEY (`ma_dich_vu`) REFERENCES `dich_vu` (`ma_dich_vu`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `hop_dong_khach_thue` (
  `ma_hop_dong_khach_thue` int NOT NULL AUTO_INCREMENT,
  `ma_hop_dong_phong` int NOT NULL,
  `ma_khach` int NOT NULL,
  `ngay_vao_o` date DEFAULT NULL,
  `ngay_ra_o` date DEFAULT NULL,
  `la_khach_dai_dien` boolean DEFAULT FALSE,
  `trang_thai` enum('hoatDong', 'daRa', 'tamNghi') DEFAULT 'hoatDong',
  `ngay_tao` timestamp DEFAULT CURRENT_TIMESTAMP,
  `ngay_cap_nhat` timestamp DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  PRIMARY KEY (`ma_hop_dong_khach_thue`),
  UNIQUE KEY `unique_contract_tenant` (`ma_hop_dong_phong`, `ma_khach`),
  KEY `FK_hop_dong_khach_thue_khach` (`ma_khach`),
  CONSTRAINT `FK_hop_dong_khach_thue_hop_dong`
    FOREIGN KEY (`ma_hop_dong_phong`) REFERENCES `hop_dong_phong` (`ma_hop_dong_phong`)
    ON DELETE CASCADE ON UPDATE CASCADE,
  CONSTRAINT `FK_hop_dong_khach_thue_khach`
    FOREIGN KEY (`ma_khach`) REFERENCES `khach_thue` (`ma_khach`)
    ON DELETE CASCADE ON UPDATE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `su_dung_dich_vu` (
  `id` int NOT NULL AUTO_INCREMENT,
  `thang_nam` date DEFAULT NULL,
  `trang_thai` enum('daXoa','hoatDong') DEFAULT NULL,
  `phong_ma_phong` int DEFAULT NULL,
  `ma_quan_ly` int DEFAULT NULL,
  `active_key` tinyint GENERATED ALWAYS AS (IF(`trang_thai` = 'daXoa', NULL, 1)) STORED,
  PRIMARY KEY (`id`),
  UNIQUE KEY `UK_su_dung_dich_vu_phong_thang` (`phong_ma_phong`, `thang_nam`, `active_key`),
  KEY `FK_su_dung_dich_vu_phong` (`phong_ma_phong`),
  CONSTRAINT `FK_su_dung_dich_vu_phong` FOREIGN KEY (`phong_ma_phong`) REFERENCES `phong` (`ma_phong`),
  CONSTRAINT `FK_su_dung_dich_vu_quan_ly` FOREIGN KEY (`ma_quan_ly`) REFERENCES `tai_khoan` (`ma_tai_khoan`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `su_dung_dich_vu_chi_tiet` (
  `id` int NOT NULL AUTO_INCREMENT,
  `id_su_dung_dich_vu` int NOT NULL,
  `ma_dich_vu` int NOT NULL,
  `so_luong` decimal(38,2) DEFAULT NULL,
  `chi_so_cu` decimal(38,2) DEFAULT NULL,
  `chi_so_moi` decimal(38,2) DEFAULT NULL,
  `he_so` decimal(38,2) NOT NULL DEFAULT 1,
  PRIMARY KEY (`id`),
  UNIQUE KEY `UK_sddv_chi_tiet_dich_vu` (`id_su_dung_dich_vu`, `ma_dich_vu`),
  KEY `IDX_sddv_chi_tiet_dich_vu` (`ma_dich_vu`),
  CONSTRAINT `CK_sddv_chi_tiet_so_luong` CHECK (`so_luong` IS NULL OR `so_luong` >= 0),
  CONSTRAINT `CK_sddv_chi_tiet_chi_so` CHECK (`chi_so_moi` IS NULL OR `chi_so_cu` IS NULL OR `chi_so_moi` >= `chi_so_cu`),
  CONSTRAINT `CK_sddv_chi_tiet_he_so` CHECK (`he_so` >= 0),
  CONSTRAINT `FK_sddv_chi_tiet_su_dung`
    FOREIGN KEY (`id_su_dung_dich_vu`) REFERENCES `su_dung_dich_vu` (`id`) ON DELETE CASCADE,
  CONSTRAINT `FK_sddv_chi_tiet_dich_vu`
    FOREIGN KEY (`ma_dich_vu`) REFERENCES `dich_vu` (`ma_dich_vu`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `hoa_don` (
  `ma_hoa_don` int NOT NULL AUTO_INCREMENT,
  `cap_nhat_lan_cuoi` date DEFAULT NULL,
  `nam` int DEFAULT NULL,
  `ngay_tao` date DEFAULT NULL,
  `noi_dung` varchar(255) DEFAULT NULL,
  `thang` int DEFAULT NULL,
  `tien_con_no` decimal(38,2) DEFAULT NULL,
  `tien_dich_vu` decimal(38,2) DEFAULT NULL,
  `tien_phong` decimal(38,2) DEFAULT NULL,
  `tong_tien` decimal(38,2) DEFAULT NULL,
  `trang_thai` enum('CON_NO','DA_THANH_TOAN','DA_XOA') DEFAULT NULL,
  `ma_hop_dong_phong` int NOT NULL,
  -- 1 với hóa đơn chưa hủy, NULL với hóa đơn đã hủy: mỗi hợp đồng chỉ có 1 hóa đơn hiệu lực / tháng
  `active_key` tinyint GENERATED ALWAYS AS (IF(`trang_thai` = 'DA_XOA', NULL, 1)) STORED,
  PRIMARY KEY (`ma_hoa_don`),
  UNIQUE KEY `UK_hoa_don_hop_dong_thang` (`ma_hop_dong_phong`, `thang`, `nam`, `active_key`),
  CONSTRAINT `CK_hoa_don_con_no` CHECK (`tien_con_no` IS NULL OR (`tien_con_no` >= 0 AND (`tong_tien` IS NULL OR `tien_con_no` <= `tong_tien`))),
  KEY `FK_hoa_don_hop_dong` (`ma_hop_dong_phong`),
  CONSTRAINT `FK_hoa_don_hop_dong` FOREIGN KEY (`ma_hop_dong_phong`) REFERENCES `hop_dong_phong` (`ma_hop_dong_phong`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `chi_tiet_hoa_don` (
  `id` int NOT NULL AUTO_INCREMENT,
  `don_gia` decimal(38,2) DEFAULT NULL,
  `he_so` decimal(38,2) DEFAULT NULL,
  `so_luong` decimal(38,2) DEFAULT NULL,
  `ten_dich_vu` varchar(255) DEFAULT NULL,
  `thanh_tien` decimal(38,2) DEFAULT NULL,
  `tien_thuc_te` decimal(38,2) DEFAULT NULL,
  `ma_dich_vu` int DEFAULT NULL,
  `don_vi_tinh` varchar(40) DEFAULT NULL,
  `ma_hoa_don` int DEFAULT NULL,
  PRIMARY KEY (`id`),
  KEY `FK_chi_tiet_hoa_don_hoa_don` (`ma_hoa_don`),
  KEY `IDX_chi_tiet_hoa_don_dich_vu` (`ma_dich_vu`),
  CONSTRAINT `FK_chi_tiet_hoa_don_dich_vu`
    FOREIGN KEY (`ma_dich_vu`) REFERENCES `dich_vu` (`ma_dich_vu`) ON DELETE SET NULL,
  CONSTRAINT `FK_chi_tiet_hoa_don_hoa_don` FOREIGN KEY (`ma_hoa_don`) REFERENCES `hoa_don` (`ma_hoa_don`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `phieu_thu` (
  `ma_phieu_thu` int NOT NULL AUTO_INCREMENT,
  `ma_hoa_don` int DEFAULT NULL,
  `ma_khach` int DEFAULT NULL,
  `so_tien_thu` decimal(38,2) DEFAULT NULL,
  `con_no` decimal(38,2) DEFAULT NULL,
  `noi_dung_thu` varchar(255) DEFAULT NULL,
  `ghi_chu` varchar(255) DEFAULT NULL,
  `ngay_thu` date DEFAULT NULL,
  `cap_nhat_lan_cuoi` date DEFAULT NULL,
  `trang_thai` enum('hoatDong','daXoa') DEFAULT 'hoatDong',
  PRIMARY KEY (`ma_phieu_thu`),
  CONSTRAINT `CK_phieu_thu_so_tien` CHECK (`so_tien_thu` IS NULL OR `so_tien_thu` > 0),
  KEY `FK_phieu_thu_hoa_don` (`ma_hoa_don`),
  KEY `FK_phieu_thu_khach_thue` (`ma_khach`),
  CONSTRAINT `FK_phieu_thu_hoa_don` FOREIGN KEY (`ma_hoa_don`) REFERENCES `hoa_don` (`ma_hoa_don`),
  CONSTRAINT `FK_phieu_thu_khach_thue` FOREIGN KEY (`ma_khach`) REFERENCES `khach_thue` (`ma_khach`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `lich_su_du_doan_gia` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `ma_phong` int NOT NULL,
  `ma_quan_ly` int NOT NULL,
  `gia_hien_tai` decimal(38,2) DEFAULT NULL,
  `gia_co_ban_tai_thoi_diem` decimal(38,2) DEFAULT NULL,
  `gia_tham_chieu` decimal(38,2) DEFAULT NULL,
  `gia_de_xuat` decimal(38,2) DEFAULT NULL,
  `gia_thap` decimal(38,2) DEFAULT NULL,
  `gia_cao` decimal(38,2) DEFAULT NULL,
  `chenh_lech` decimal(38,2) DEFAULT NULL,
  `chenh_lech_phan_tram` decimal(12,2) DEFAULT NULL,
  `so_mau` int NOT NULL,
  `mau_toi_thieu` int NOT NULL,
  `nguong_giu_gia_phan_tram` decimal(8,2) NOT NULL,
  `hanh_dong` varchar(24) NOT NULL,
  `do_tin_cay` varchar(16) NOT NULL,
  `pham_vi_du_lieu` varchar(48) NOT NULL,
  `phuong_phap` varchar(48) NOT NULL,
  `phien_ban_mo_hinh` varchar(32) NOT NULL,
  `ty_le_lap_day_du_doan` decimal(5,2) DEFAULT NULL,
  `insights` json NOT NULL,
  `thoi_gian` datetime(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
  PRIMARY KEY (`id`),
  KEY `IDX_lich_su_du_doan_gia_room_time` (`ma_quan_ly`, `ma_phong`, `thoi_gian`),
  CONSTRAINT `FK_lich_su_du_doan_gia_phong`
    FOREIGN KEY (`ma_phong`) REFERENCES `phong` (`ma_phong`),
  CONSTRAINT `FK_lich_su_du_doan_gia_quan_ly`
    FOREIGN KEY (`ma_quan_ly`) REFERENCES `tai_khoan` (`ma_tai_khoan`),
  CONSTRAINT `CK_lich_su_du_doan_gia_so_mau` CHECK (`so_mau` >= 0 AND `mau_toi_thieu` > 0)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `lich_su_gia_phong` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `ma_phong` int NOT NULL,
  `ma_quan_ly` int NOT NULL,
  `ma_lich_su_du_doan_gia` bigint DEFAULT NULL,
  `gia_cu` decimal(38,2) DEFAULT NULL,
  `gia_moi` decimal(38,2) DEFAULT NULL,
  `ly_do` varchar(255) NOT NULL,
  `thoi_gian` datetime(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
  PRIMARY KEY (`id`),
  KEY `IDX_lich_su_gia_phong_owner_room_time` (`ma_quan_ly`, `ma_phong`, `thoi_gian`),
  KEY `IDX_lich_su_gia_phong_recommendation` (`ma_lich_su_du_doan_gia`),
  CONSTRAINT `FK_lich_su_gia_phong_phong`
    FOREIGN KEY (`ma_phong`) REFERENCES `phong` (`ma_phong`),
  CONSTRAINT `FK_lich_su_gia_phong_quan_ly`
    FOREIGN KEY (`ma_quan_ly`) REFERENCES `tai_khoan` (`ma_tai_khoan`),
  CONSTRAINT `FK_lich_su_gia_phong_du_doan`
    FOREIGN KEY (`ma_lich_su_du_doan_gia`) REFERENCES `lich_su_du_doan_gia` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

-- Danh mục tiện nghi: ma_quan_ly NULL = mặc định hệ thống, có giá trị = chủ trọ tự thêm.
CREATE TABLE `tien_nghi` (
  `ma_tien_nghi` int NOT NULL AUTO_INCREMENT,
  `ten_tien_nghi` varchar(80) NOT NULL,
  `ma_quan_ly` int DEFAULT NULL,
  `thu_tu` int NOT NULL DEFAULT 0,
  PRIMARY KEY (`ma_tien_nghi`),
  UNIQUE KEY `UK_tien_nghi_quan_ly_ten` (`ma_quan_ly`, `ten_tien_nghi`),
  CONSTRAINT `FK_tien_nghi_quan_ly`
    FOREIGN KEY (`ma_quan_ly`) REFERENCES `tai_khoan` (`ma_tai_khoan`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE `phong_tien_nghi` (
  `ma_phong` int NOT NULL,
  `ma_tien_nghi` int NOT NULL,
  PRIMARY KEY (`ma_phong`, `ma_tien_nghi`),
  KEY `IDX_phong_tien_nghi_tien_nghi` (`ma_tien_nghi`),
  CONSTRAINT `FK_phong_tien_nghi_phong`
    FOREIGN KEY (`ma_phong`) REFERENCES `phong` (`ma_phong`),
  CONSTRAINT `FK_phong_tien_nghi_tien_nghi`
    FOREIGN KEY (`ma_tien_nghi`) REFERENCES `tien_nghi` (`ma_tien_nghi`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

-- Hình ảnh phòng: file nằm trên Cloudinary, bảng chỉ lưu URL và public_id (để xóa).
CREATE TABLE `phong_hinh_anh` (
  `ma_hinh_anh` int NOT NULL AUTO_INCREMENT,
  `ma_phong` int NOT NULL,
  `duong_dan` varchar(500) NOT NULL,
  `public_id` varchar(255) NOT NULL,
  `la_anh_dai_dien` tinyint(1) NOT NULL DEFAULT 0,
  `thu_tu` int NOT NULL DEFAULT 0,
  `ngay_tao` datetime(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
  PRIMARY KEY (`ma_hinh_anh`),
  KEY `IDX_phong_hinh_anh_phong` (`ma_phong`, `la_anh_dai_dien`),
  CONSTRAINT `FK_phong_hinh_anh_phong`
    FOREIGN KEY (`ma_phong`) REFERENCES `phong` (`ma_phong`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

-- Demo rows
START TRANSACTION;

INSERT INTO `tai_khoan` (`ma_tai_khoan`, `dien_thoai`, `email`, `ho_ten`, `ma_can_cuoc`, `mat_khau`, `ngay_sinh`, `ngay_tao`, `thuong_tru`, `trang_thai`) VALUES
  (1, '0901234567', 'chutro.demo@sotro.vn', 'Nguyễn Văn Chủ', '079085001234', '$2b$12$8REJ6YvnLN3albpVYyxRSuJkiL8iCD7grEpYn5X3Mkmlk1kAUCgde', '1985-03-12 00:00:00', '2026-04-01 08:00:00', '12 Nguyễn Trãi, Quận 1, TP.HCM', 'hoatDong'),
  (2, '0912345678', 'chutro2.demo@sotro.vn', 'Trần Thị Hai', '079088005678', '$2b$12$8REJ6YvnLN3albpVYyxRSuJkiL8iCD7grEpYn5X3Mkmlk1kAUCgde', '1988-07-21 00:00:00', '2026-06-01 09:00:00', '45 Lê Lợi, Quận 3, TP.HCM', 'hoatDong'),
  (3, '0923456789', 'taikhoan.daxoa@sotro.vn', 'Lê Văn Đã Xóa', '079090009999', '$2b$12$8REJ6YvnLN3albpVYyxRSuJkiL8iCD7grEpYn5X3Mkmlk1kAUCgde', '1990-01-01 00:00:00', '2026-06-01 10:00:00', 'Hà Nội', 'daXoa');

INSERT INTO `dich_vu` (`ma_dich_vu`, `ten_dich_vu`, `don_vi_tinh`, `don_gia`, `kieu_tinh`, `trang_thai`, `ma_quan_ly`) VALUES
  (1, 'Điện', 'kWh', 3500, 'CHI_SO', 'hoatDong', 1),
  (2, 'Nước', 'm³', 15000, 'CHI_SO', 'hoatDong', 1),
  (3, 'Rác', 'tháng', 50000, 'CO_DINH', 'hoatDong', 1),
  (4, 'Wi-Fi', 'tháng', 100000, 'CO_DINH', 'hoatDong', 1),
  (5, 'Cáp', 'tháng', 150000, 'CO_DINH', 'hoatDong', 1),
  (6, 'Dịch vụ khác', 'tháng', 0, 'CO_DINH', 'hoatDong', 1),
  (7, 'Điện', 'kWh', 3500, 'CHI_SO', 'hoatDong', 2),
  (8, 'Nước', 'm³', 15000, 'CHI_SO', 'hoatDong', 2),
  (9, 'Rác', 'tháng', 50000, 'CO_DINH', 'hoatDong', 2),
  (10, 'Wi-Fi', 'tháng', 100000, 'CO_DINH', 'hoatDong', 2),
  (11, 'Cáp', 'tháng', 150000, 'CO_DINH', 'hoatDong', 2),
  (12, 'Dịch vụ khác', 'tháng', 0, 'CO_DINH', 'hoatDong', 2);

INSERT INTO `phong` (`ma_phong`, `chieu_dai`, `chieu_rong`, `dia_chi`, `gia_thue_co_ban`, `loai_phong`, `ten_phong`, `trang_thai`, `vat_dung`, `ma_quan_ly`, `so_luong_khach_toi_da`) VALUES
  (1, 5.0, 4.0, '12/3 Nguyễn Trãi, P. Bến Thành, Q.1', 3500000, 'Phòng đơn', 'P101', 'hoatDong', 'Giường, tủ quần áo, máy lạnh', 1, 2),
  (2, 6.0, 4.5, '12/3 Nguyễn Trãi, P. Bến Thành, Q.1', 4200000, 'Phòng đôi', 'P102', 'hoatDong', 'Giường, tủ, máy lạnh, nóng lạnh', 1, 3),
  (3, 7.0, 5.0, '12/3 Nguyễn Trãi, P. Bến Thành, Q.1', 5000000, 'Phòng gia đình', 'P103', 'hoatDong', '2 giường, tủ, máy lạnh, bếp', 1, 4),
  (4, 5.0, 4.0, '12/3 Nguyễn Trãi, P. Bến Thành, Q.1', 3200000, 'Phòng đơn', 'P201', 'hoatDong', 'Giường, quạt trần', 1, 2),
  (5, 5.5, 4.0, '12/3 Nguyễn Trãi, P. Bến Thành, Q.1', 3600000, 'Phòng đơn', 'P202', 'phongTrong', 'Giường, tủ, máy lạnh', 1, 2),
  (6, 6.0, 4.5, '12/3 Nguyễn Trãi, P. Bến Thành, Q.1', 4000000, 'Phòng đôi', 'P203', 'phongTrong', 'Giường, tủ, máy lạnh', 1, 3),
  (7, 5.0, 4.0, '12/3 Nguyễn Trãi, P. Bến Thành, Q.1', 3000000, 'Phòng đơn', 'P301', 'baoTri', 'Đang sửa trần', 1, 2),
  (8, 8.0, 5.0, '12/3 Nguyễn Trãi, P. Bến Thành, Q.1', 6000000, 'Phòng gia đình', 'P302', 'phongTrong', '2 giường, bếp, ban công', 1, 4),
  (9, 5.0, 4.0, '88 Võ Văn Tần, P.6, Q.3', 3000000, 'Phòng đơn', 'A01', 'hoatDong', 'Giường, tủ', 2, 2),
  (10, 6.0, 4.0, '88 Võ Văn Tần, P.6, Q.3', 3800000, 'Phòng đôi', 'A02', 'phongTrong', 'Giường, tủ, máy lạnh', 2, 3);

INSERT INTO `tien_nghi` (`ma_tien_nghi`, `ten_tien_nghi`, `ma_quan_ly`, `thu_tu`) VALUES
  (1, 'Gác', NULL, 1),
  (2, 'Cửa sổ', NULL, 2),
  (3, 'Ban công', NULL, 3),
  (4, 'Tủ lạnh', NULL, 4),
  (5, 'Tivi', NULL, 5),
  (6, 'Máy giặt', NULL, 6),
  (7, 'Kệ bếp', NULL, 7),
  (8, 'Bồn rửa chén', NULL, 8),
  (9, 'Nước nóng', NULL, 9),
  (10, 'Giường', NULL, 10),
  (11, 'Nệm', NULL, 11),
  (12, 'Tủ quần áo', NULL, 12),
  (13, 'Máy lạnh', NULL, 13),
  (14, 'Thang máy', NULL, 14),
  (15, 'Giếng trời', NULL, 15),
  (16, 'Bảo vệ', NULL, 16),
  (17, 'Camera an ninh', NULL, 17),
  (18, 'Wifi', NULL, 18),
  (19, 'Chỗ để xe hơi', 1, 100);

-- Chi tiết demo cho một số phòng của chủ trọ 1
UPDATE `phong` SET `vi_tri_tang` = 1, `so_luong_xe` = 2, `toilet` = 'rieng', `de_xe` = 'chung', `san_phoi` = 'chung',
  `khoa_cong` = 'vanTay', `gio_giac` = 'Tự do', `nuoi_thu_cung` = 0, `nhan_xe_dien` = 1, `chung_chu` = 0,
  `coc_giu_cho` = 500000, `hen_don_vao_ngay` = 7,
  `link_google_map` = 'https://maps.google.com/?q=12+Nguyen+Trai+Quan+1',
  `tien_ich_xung_quanh` = 'Gần chợ Bến Thành (5 phút), siêu thị, trạm xe buýt.',
  `ghi_chu` = 'Cọc 1 tháng, hợp đồng tối thiểu 6 tháng.'
  WHERE `ma_phong` IN (1, 2, 3);
UPDATE `phong` SET `vi_tri_tang` = 2, `so_luong_xe` = 1, `toilet` = 'rieng', `de_xe` = 'chung', `san_phoi` = 'chung',
  `khoa_cong` = 'theTu', `gio_giac` = 'Đóng cổng 23h', `nuoi_thu_cung` = 1, `nhan_xe_dien` = 0, `chung_chu` = 0,
  `coc_giu_cho` = 300000, `hen_don_vao_ngay` = 5
  WHERE `ma_phong` IN (4, 5, 6);
UPDATE `phong` SET `vi_tri_tang` = 3, `so_luong_xe` = 2, `toilet` = 'rieng', `de_xe` = 'chung', `san_phoi` = 'rieng',
  `khoa_cong` = 'vanTay', `gio_giac` = 'Tự do', `nuoi_thu_cung` = 1, `nhan_xe_dien` = 1, `chung_chu` = 0
  WHERE `ma_phong` IN (7, 8);
UPDATE `phong` SET `vi_tri_tang` = 0, `so_luong_xe` = 1, `toilet` = 'chung', `de_xe` = 'chung', `san_phoi` = 'chung',
  `khoa_cong` = 'chiaKhoa', `gio_giac` = 'Đóng cổng 22h', `nuoi_thu_cung` = 0, `nhan_xe_dien` = 0, `chung_chu` = 1
  WHERE `ma_phong` IN (9, 10);

INSERT INTO `phong_tien_nghi` (`ma_phong`, `ma_tien_nghi`) VALUES
  (1, 2), (1, 4), (1, 10), (1, 11), (1, 12), (1, 13), (1, 18),
  (2, 2), (2, 6), (2, 9), (2, 10), (2, 12), (2, 13), (2, 18),
  (3, 1), (3, 3), (3, 7), (3, 8), (3, 9), (3, 10), (3, 12), (3, 13), (3, 18),
  (5, 2), (5, 10), (5, 13), (8, 1), (8, 3), (8, 7), (8, 13), (8, 19),
  (9, 10), (9, 12), (10, 10), (10, 13);

INSERT INTO `khach_thue` (`ma_khach`, `ho_ten`, `ma_can_cuoc`, `dien_thoai`, `ngay_sinh`, `ngay_tao`, `thuong_tru`, `trang_thai`, `email`, `ma_nguoi_quan_ly`) VALUES
  (1, 'Phạm Minh Anh', '079201000101', '0931000101', '2000-05-14 00:00:00', '2026-06-01 09:00:00', 'Q. Bình Thạnh, TP.HCM', 'hoatDong', 'khach01@example.com', 1),
  (2, 'Võ Thị Bích', '079201000102', '0931000102', '2001-08-02 00:00:00', '2026-06-01 09:00:00', 'Q. Bình Thạnh, TP.HCM', 'hoatDong', 'khach02@example.com', 1),
  (3, 'Đặng Quốc Cường', '079199000103', '0931000103', '1999-11-23 00:00:00', '2026-06-01 09:00:00', 'Biên Hòa, Đồng Nai', 'hoatDong', 'khach03@example.com', 1),
  (4, 'Hoàng Gia Dũng', '079195000104', '0931000104', '1995-02-17 00:00:00', '2026-06-01 09:00:00', 'Thủ Đức, TP.HCM', 'hoatDong', 'khach04@example.com', 1),
  (5, 'Hoàng Thị Em', '079197000105', '0931000105', '1997-09-30 00:00:00', '2026-06-01 09:00:00', 'Thủ Đức, TP.HCM', 'hoatDong', 'khach05@example.com', 1),
  (6, 'Hoàng Gia Phúc', '079220000106', '0931000106', '2015-06-01 00:00:00', '2026-06-01 09:00:00', 'Thủ Đức, TP.HCM', 'hoatDong', 'khach06@example.com', 1),
  (7, 'Bùi Thanh Giang', '079202000107', '0931000107', '2002-12-12 00:00:00', '2026-06-01 09:00:00', 'Long An', 'hoatDong', 'khach07@example.com', 1),
  (8, 'Lý Văn Hùng', '079198000108', '0931000108', '1998-04-08 00:00:00', '2026-06-01 09:00:00', 'Cần Thơ', 'hoatDong', 'khach08@example.com', 1),
  (9, 'Ngô Thị Lan', '079203000109', '0931000109', '2003-03-03 00:00:00', '2026-06-01 09:00:00', 'Tiền Giang', 'hoatDong', 'khach09@example.com', 1),
  (10, 'Trịnh Văn Khoa', '079196000110', '0931000110', '1996-10-10 00:00:00', '2026-06-01 09:00:00', 'Vũng Tàu', 'hoatDong', 'khach10@example.com', 1),
  (11, 'Mai Thị Kim', '079200000111', '0931000111', '2000-01-20 00:00:00', '2026-06-01 09:00:00', 'Huế', 'daXoa', 'khach11@example.com', 1),
  (12, 'Đỗ Văn Long', '079194000201', '0932000201', '1994-07-07 00:00:00', '2026-06-01 09:00:00', 'Q.3, TP.HCM', 'hoatDong', 'khach12@example.com', 2),
  (13, 'Châu Thị Mỹ', '079199000202', '0932000202', '1999-09-09 00:00:00', '2026-06-01 09:00:00', 'Q.10, TP.HCM', 'hoatDong', 'khach13@example.com', 2);

INSERT INTO `hop_dong_phong` (`ma_hop_dong_phong`, `ngay_bat_dau`, `ngay_ket_thuc`, `ngay_tao`, `tien_coc`, `tien_phong`, `trang_thai`, `ma_phong`, `ma_quan_ly`, `ngay_thanh_ly`) VALUES
  (1, '2026-09-10', '2027-09-09', '2026-09-08', 7000000, 3500000, 'hoatDong', 1, 1, NULL),
  (2, '2026-09-01', '2027-08-31', '2026-08-30', 8400000, 4200000, 'hoatDong', 2, 1, NULL),
  (3, '2026-11-15', '2027-11-14', '2026-11-13', 10000000, 5000000, 'hoatDong', 3, 1, NULL),
  (4, '2026-10-01', '2027-09-30', '2026-09-29', 3200000, 3200000, 'hoatDong', 4, 1, NULL),
  (5, '2026-08-01', '2026-10-31', '2026-07-30', 4000000, 4000000, 'daXoa', 6, 1, '2026-11-03'),
  (6, '2026-10-01', '2027-09-30', '2026-09-29', 6000000, 3000000, 'hoatDong', 9, 2, NULL);

INSERT INTO `hop_dong_khach_thue` (`ma_hop_dong_khach_thue`, `ma_hop_dong_phong`, `ma_khach`, `ngay_vao_o`, `ngay_ra_o`, `la_khach_dai_dien`, `trang_thai`) VALUES
  (1, 1, 1, '2026-09-10', NULL, 1, 'hoatDong'),
  (2, 1, 2, '2026-09-10', NULL, 0, 'hoatDong'),
  (3, 2, 3, '2026-09-01', NULL, 1, 'hoatDong'),
  (4, 3, 4, '2026-11-15', NULL, 1, 'hoatDong'),
  (5, 3, 5, '2026-11-15', NULL, 0, 'hoatDong'),
  (6, 3, 6, '2026-11-15', NULL, 0, 'hoatDong'),
  (7, 4, 7, '2026-10-01', NULL, 1, 'hoatDong'),
  (8, 5, 8, '2026-08-01', '2026-10-31', 1, 'daRa'),
  (9, 5, 9, '2026-08-01', '2026-10-31', 0, 'daRa'),
  (10, 6, 12, '2026-10-01', NULL, 1, 'hoatDong');

INSERT INTO `hop_dong_dich_vu` (`id`, `ma_hop_dong_phong`, `ma_dich_vu`, `don_gia_thoa_thuan`, `so_luong_mac_dinh`) VALUES
  (1, 1, 1, 3500, 1),
  (2, 1, 2, 15000, 1),
  (3, 1, 3, 50000, 1),
  (4, 1, 4, 100000, 1),
  (5, 2, 1, 3500, 1),
  (6, 2, 2, 15000, 1),
  (7, 2, 3, 50000, 1),
  (8, 2, 4, 100000, 1),
  (9, 2, 5, 150000, 1),
  (10, 3, 1, 3500, 1),
  (11, 3, 2, 15000, 1),
  (12, 3, 3, 50000, 1),
  (13, 3, 4, 100000, 1),
  (14, 3, 5, 150000, 1),
  (15, 4, 1, 3500, 1),
  (16, 4, 2, 15000, 1),
  (17, 4, 3, 50000, 1),
  (18, 5, 1, 3500, 1),
  (19, 5, 2, 15000, 1),
  (20, 5, 3, 50000, 1),
  (21, 5, 4, 100000, 1),
  (22, 6, 7, 3500, 1),
  (23, 6, 8, 15000, 1),
  (24, 6, 9, 50000, 1),
  (25, 6, 10, 100000, 1);

INSERT INTO `su_dung_dich_vu` (`id`, `thang_nam`, `trang_thai`, `phong_ma_phong`, `ma_quan_ly`) VALUES
  (1, '2026-09-01', 'hoatDong', 1, 1),
  (2, '2026-10-01', 'hoatDong', 1, 1),
  (3, '2026-11-01', 'hoatDong', 1, 1),
  (4, '2026-12-01', 'hoatDong', 1, 1),
  (5, '2026-09-01', 'hoatDong', 2, 1),
  (6, '2026-10-01', 'hoatDong', 2, 1),
  (7, '2026-11-01', 'hoatDong', 2, 1),
  (8, '2026-11-01', 'hoatDong', 3, 1),
  (9, '2026-10-01', 'hoatDong', 4, 1),
  (10, '2026-11-01', 'hoatDong', 4, 1),
  (11, '2026-08-01', 'hoatDong', 6, 1),
  (12, '2026-09-01', 'hoatDong', 6, 1),
  (13, '2026-10-01', 'hoatDong', 6, 1),
  (14, '2026-10-01', 'hoatDong', 9, 2),
  (15, '2026-11-01', 'hoatDong', 9, 2);

INSERT INTO `su_dung_dich_vu_chi_tiet` (`id`, `id_su_dung_dich_vu`, `ma_dich_vu`, `so_luong`, `chi_so_cu`, `chi_so_moi`, `he_so`) VALUES
  (1, 1, 1, NULL, 1200, 1285, 1),
  (2, 1, 2, NULL, 340, 346, 1),
  (3, 2, 1, NULL, 1285, 1427, 1),
  (4, 2, 2, NULL, 346, 355, 1),
  (5, 3, 1, NULL, 1427, 1583, 1),
  (6, 3, 2, NULL, 355, 365, 1),
  (7, 4, 1, NULL, 1583, 1643, 1),
  (8, 4, 2, NULL, 365, 369, 1),
  (9, 5, 1, NULL, 2310, 2490, 1),
  (10, 5, 2, NULL, 512, 526, 1),
  (11, 6, 1, NULL, 2490, 2665, 1),
  (12, 6, 2, NULL, 526, 539, 1),
  (13, 7, 1, NULL, 2665, 2855, 1),
  (14, 7, 2, NULL, 539, 554, 1),
  (15, 8, 1, NULL, 860, 980, 1),
  (16, 8, 2, NULL, 120, 131, 1),
  (17, 9, 1, NULL, 3050, 3148, 1),
  (18, 9, 2, NULL, 701, 708, 1),
  (19, 10, 1, NULL, 3148, 3258, 1),
  (20, 10, 2, NULL, 708, 716, 1),
  (21, 11, 1, NULL, 4100, 4230, 1),
  (22, 11, 2, NULL, 905, 915, 1),
  (23, 12, 1, NULL, 4230, 4355, 1),
  (24, 12, 2, NULL, 915, 926, 1),
  (25, 13, 1, NULL, 4355, 4495, 1),
  (26, 13, 2, NULL, 926, 938, 1),
  (27, 14, 7, NULL, 500, 600, 1),
  (28, 14, 8, NULL, 60, 68, 1),
  (29, 15, 7, NULL, 600, 705, 1),
  (30, 15, 8, NULL, 68, 77, 1);

INSERT INTO `hoa_don` (`ma_hoa_don`, `cap_nhat_lan_cuoi`, `nam`, `ngay_tao`, `noi_dung`, `thang`, `tien_con_no`, `tien_dich_vu`, `tien_phong`, `tong_tien`, `trang_thai`, `ma_hop_dong_phong`) VALUES
  (1, '2026-10-06', 2026, '2026-10-02', 'Hoa don thang 9/2026', 9, 0, 492500, 2450000, 2942500, 'DA_THANH_TOAN', 1),
  (2, '2026-11-06', 2026, '2026-11-02', 'Hoa don thang 10/2026', 10, 2182000, 782000, 3500000, 4282000, 'CON_NO', 1),
  (3, '2026-12-02', 2026, '2026-12-02', 'Hoa don thang 11/2026', 11, 4346000, 846000, 3500000, 4346000, 'CON_NO', 1),
  (4, '2026-10-06', 2026, '2026-10-02', 'Hoa don thang 9/2026', 9, 0, 1140000, 4200000, 5340000, 'DA_THANH_TOAN', 2),
  (5, '2026-11-06', 2026, '2026-11-02', 'Hoa don thang 10/2026', 10, 0, 1107500, 4200000, 5307500, 'DA_THANH_TOAN', 2),
  (6, '2026-12-07', 2026, '2026-12-02', 'Hoa don thang 11/2026', 11, 0, 1190000, 4200000, 5390000, 'DA_THANH_TOAN', 2),
  (7, '2026-12-02', 2026, '2026-12-02', 'Hoa don thang 11/2026', 11, 3411667, 745000, 2666667, 3411667, 'CON_NO', 3),
  (8, '2026-11-06', 2026, '2026-11-02', 'Hoa don thang 10/2026', 10, 0, 498000, 3200000, 3698000, 'DA_THANH_TOAN', 4),
  (9, '2026-09-06', 2026, '2026-09-02', 'Hoa don thang 8/2026', 8, 0, 755000, 4000000, 4755000, 'DA_THANH_TOAN', 5),
  (10, '2026-10-06', 2026, '2026-10-02', 'Hoa don thang 9/2026', 9, 0, 752500, 4000000, 4752500, 'DA_THANH_TOAN', 5),
  (11, '2026-11-03', 2026, '2026-11-02', 'Hoa don thang 10/2026', 10, 0, 820000, 4000000, 4820000, 'DA_THANH_TOAN', 5),
  (12, '2026-11-06', 2026, '2026-11-02', 'Hoa don thang 10/2026', 10, 0, 620000, 3000000, 3620000, 'DA_THANH_TOAN', 6),
  (13, '2026-12-06', 2026, '2026-12-02', 'Hoa don thang 11/2026', 11, 1852500, 652500, 3000000, 3652500, 'CON_NO', 6);

INSERT INTO `chi_tiet_hoa_don` (`id`, `don_gia`, `he_so`, `so_luong`, `ten_dich_vu`, `thanh_tien`, `tien_thuc_te`, `ma_dich_vu`, `don_vi_tinh`, `ma_hoa_don`) VALUES
  (1, 3500000, 0.70, 1, 'Tiền phòng', 2450000, 2450000, NULL, 'tháng', 1),
  (2, 15000, 1.00, 6, 'Tiền nước', 90000, 90000, 2, 'm³', 1),
  (3, 3500, 1.00, 85, 'Tiền điện', 297500, 297500, 1, 'kWh', 1),
  (4, 50000, 0.70, 1, 'Tiền rác', 35000, 50000, 3, 'tháng', 1),
  (5, 100000, 0.70, 1, 'Tiền wifi', 70000, 100000, 4, 'tháng', 1),
  (6, 3500000, 1.00, 1, 'Tiền phòng', 3500000, 3500000, NULL, 'tháng', 2),
  (7, 15000, 1.00, 9, 'Tiền nước', 135000, 135000, 2, 'm³', 2),
  (8, 3500, 1.00, 142, 'Tiền điện', 497000, 497000, 1, 'kWh', 2),
  (9, 50000, 1.00, 1, 'Tiền rác', 50000, 50000, 3, 'tháng', 2),
  (10, 100000, 1.00, 1, 'Tiền wifi', 100000, 100000, 4, 'tháng', 2),
  (11, 3500000, 1.00, 1, 'Tiền phòng', 3500000, 3500000, NULL, 'tháng', 3),
  (12, 15000, 1.00, 10, 'Tiền nước', 150000, 150000, 2, 'm³', 3),
  (13, 3500, 1.00, 156, 'Tiền điện', 546000, 546000, 1, 'kWh', 3),
  (14, 50000, 1.00, 1, 'Tiền rác', 50000, 50000, 3, 'tháng', 3),
  (15, 100000, 1.00, 1, 'Tiền wifi', 100000, 100000, 4, 'tháng', 3),
  (16, 4200000, 1.00, 1, 'Tiền phòng', 4200000, 4200000, NULL, 'tháng', 4),
  (17, 15000, 1.00, 14, 'Tiền nước', 210000, 210000, 2, 'm³', 4),
  (18, 3500, 1.00, 180, 'Tiền điện', 630000, 630000, 1, 'kWh', 4),
  (19, 50000, 1.00, 1, 'Tiền rác', 50000, 50000, 3, 'tháng', 4),
  (20, 100000, 1.00, 1, 'Tiền wifi', 100000, 100000, 4, 'tháng', 4),
  (21, 150000, 1.00, 1, 'Tiền Cáp', 150000, 150000, 5, 'tháng', 4),
  (22, 4200000, 1.00, 1, 'Tiền phòng', 4200000, 4200000, NULL, 'tháng', 5),
  (23, 15000, 1.00, 13, 'Tiền nước', 195000, 195000, 2, 'm³', 5),
  (24, 3500, 1.00, 175, 'Tiền điện', 612500, 612500, 1, 'kWh', 5),
  (25, 50000, 1.00, 1, 'Tiền rác', 50000, 50000, 3, 'tháng', 5),
  (26, 100000, 1.00, 1, 'Tiền wifi', 100000, 100000, 4, 'tháng', 5),
  (27, 150000, 1.00, 1, 'Tiền Cáp', 150000, 150000, 5, 'tháng', 5),
  (28, 4200000, 1.00, 1, 'Tiền phòng', 4200000, 4200000, NULL, 'tháng', 6),
  (29, 15000, 1.00, 15, 'Tiền nước', 225000, 225000, 2, 'm³', 6),
  (30, 3500, 1.00, 190, 'Tiền điện', 665000, 665000, 1, 'kWh', 6),
  (31, 50000, 1.00, 1, 'Tiền rác', 50000, 50000, 3, 'tháng', 6),
  (32, 100000, 1.00, 1, 'Tiền wifi', 100000, 100000, 4, 'tháng', 6),
  (33, 150000, 1.00, 1, 'Tiền Cáp', 150000, 150000, 5, 'tháng', 6),
  (34, 5000000, 0.53, 1, 'Tiền phòng', 2666667, 2666667, NULL, 'tháng', 7),
  (35, 15000, 1.00, 11, 'Tiền nước', 165000, 165000, 2, 'm³', 7),
  (36, 3500, 1.00, 120, 'Tiền điện', 420000, 420000, 1, 'kWh', 7),
  (37, 50000, 0.53, 1, 'Tiền rác', 26667, 50000, 3, 'tháng', 7),
  (38, 100000, 0.53, 1, 'Tiền wifi', 53333, 100000, 4, 'tháng', 7),
  (39, 150000, 0.53, 1, 'Tiền Cáp', 80000, 150000, 5, 'tháng', 7),
  (40, 3200000, 1.00, 1, 'Tiền phòng', 3200000, 3200000, NULL, 'tháng', 8),
  (41, 15000, 1.00, 7, 'Tiền nước', 105000, 105000, 2, 'm³', 8),
  (42, 3500, 1.00, 98, 'Tiền điện', 343000, 343000, 1, 'kWh', 8),
  (43, 50000, 1.00, 1, 'Tiền rác', 50000, 50000, 3, 'tháng', 8),
  (44, 4000000, 1.00, 1, 'Tiền phòng', 4000000, 4000000, NULL, 'tháng', 9),
  (45, 15000, 1.00, 10, 'Tiền nước', 150000, 150000, 2, 'm³', 9),
  (46, 3500, 1.00, 130, 'Tiền điện', 455000, 455000, 1, 'kWh', 9),
  (47, 50000, 1.00, 1, 'Tiền rác', 50000, 50000, 3, 'tháng', 9),
  (48, 100000, 1.00, 1, 'Tiền wifi', 100000, 100000, 4, 'tháng', 9),
  (49, 4000000, 1.00, 1, 'Tiền phòng', 4000000, 4000000, NULL, 'tháng', 10),
  (50, 15000, 1.00, 11, 'Tiền nước', 165000, 165000, 2, 'm³', 10),
  (51, 3500, 1.00, 125, 'Tiền điện', 437500, 437500, 1, 'kWh', 10),
  (52, 50000, 1.00, 1, 'Tiền rác', 50000, 50000, 3, 'tháng', 10),
  (53, 100000, 1.00, 1, 'Tiền wifi', 100000, 100000, 4, 'tháng', 10),
  (54, 4000000, 1.00, 1, 'Tiền phòng', 4000000, 4000000, NULL, 'tháng', 11),
  (55, 15000, 1.00, 12, 'Tiền nước', 180000, 180000, 2, 'm³', 11),
  (56, 3500, 1.00, 140, 'Tiền điện', 490000, 490000, 1, 'kWh', 11),
  (57, 50000, 1.00, 1, 'Tiền rác', 50000, 50000, 3, 'tháng', 11),
  (58, 100000, 1.00, 1, 'Tiền wifi', 100000, 100000, 4, 'tháng', 11),
  (59, 3000000, 1.00, 1, 'Tiền phòng', 3000000, 3000000, NULL, 'tháng', 12),
  (60, 15000, 1.00, 8, 'Tiền nước', 120000, 120000, 8, 'm³', 12),
  (61, 3500, 1.00, 100, 'Tiền điện', 350000, 350000, 7, 'kWh', 12),
  (62, 50000, 1.00, 1, 'Tiền rác', 50000, 50000, 9, 'tháng', 12),
  (63, 100000, 1.00, 1, 'Tiền wifi', 100000, 100000, 10, 'tháng', 12),
  (64, 3000000, 1.00, 1, 'Tiền phòng', 3000000, 3000000, NULL, 'tháng', 13),
  (65, 15000, 1.00, 9, 'Tiền nước', 135000, 135000, 8, 'm³', 13),
  (66, 3500, 1.00, 105, 'Tiền điện', 367500, 367500, 7, 'kWh', 13),
  (67, 50000, 1.00, 1, 'Tiền rác', 50000, 50000, 9, 'tháng', 13),
  (68, 100000, 1.00, 1, 'Tiền wifi', 100000, 100000, 10, 'tháng', 13);

INSERT INTO `phieu_thu` (`ma_phieu_thu`, `ma_hoa_don`, `ma_khach`, `so_tien_thu`, `con_no`, `noi_dung_thu`, `ghi_chu`, `ngay_thu`, `cap_nhat_lan_cuoi`, `trang_thai`) VALUES
  (1, 1, 1, 2942500, 0, 'Thu tiền phòng và dịch vụ của Hoa don thang 9/2026', 'Chuyển khoản', '2026-10-06', '2026-10-06', 'hoatDong'),
  (2, 2, 1, 2100000, 2182000, 'Thu tiền phòng và dịch vụ của Hoa don thang 10/2026', 'Trả trước một phần, hẹn trả nốt', '2026-11-06', '2026-11-06', 'hoatDong'),
  (3, 4, 3, 5340000, 0, 'Thu tiền phòng và dịch vụ của Hoa don thang 9/2026', 'Chuyển khoản', '2026-10-06', '2026-10-06', 'hoatDong'),
  (4, 5, 3, 5307500, 0, 'Thu tiền phòng và dịch vụ của Hoa don thang 10/2026', 'Chuyển khoản', '2026-11-06', '2026-11-06', 'hoatDong'),
  (5, 6, 3, 1000000, 4390000, 'Thu tiền phòng và dịch vụ của Hoa don thang 11/2026', 'Nhập nhầm số tiền - đã hủy', '2026-12-06', '2026-12-06', 'daXoa'),
  (6, 6, 3, 5390000, 0, 'Thu tiền phòng và dịch vụ của Hoa don thang 11/2026', 'Tiền mặt', '2026-12-07', '2026-12-07', 'hoatDong'),
  (7, 8, 7, 3698000, 0, 'Thu tiền phòng và dịch vụ của Hoa don thang 10/2026', 'Chuyển khoản', '2026-11-06', '2026-11-06', 'hoatDong'),
  (8, 9, 8, 4755000, 0, 'Thu tiền phòng và dịch vụ của Hoa don thang 8/2026', 'Chuyển khoản', '2026-09-06', '2026-09-06', 'hoatDong'),
  (9, 10, 8, 4752500, 0, 'Thu tiền phòng và dịch vụ của Hoa don thang 9/2026', 'Chuyển khoản', '2026-10-06', '2026-10-06', 'hoatDong'),
  (10, 11, 8, 2000000, 2820000, 'Thu tiền phòng và dịch vụ của Hoa don thang 10/2026', 'Tiền mặt', '2026-11-02', '2026-11-02', 'hoatDong'),
  (11, 11, 8, 2820000, 0, 'Thu tiền phòng và dịch vụ của Hoa don thang 10/2026', 'Cấn trừ tiền cọc khi thanh lý hợp đồng', '2026-11-03', '2026-11-03', 'hoatDong'),
  (12, 12, 12, 3620000, 0, 'Thu tiền phòng và dịch vụ của Hoa don thang 10/2026', 'Chuyển khoản', '2026-11-06', '2026-11-06', 'hoatDong'),
  (13, 13, 12, 1800000, 1852500, 'Thu tiền phòng và dịch vụ của Hoa don thang 11/2026', 'Trả trước một phần, hẹn trả nốt', '2026-12-06', '2026-12-06', 'hoatDong');

COMMIT;