-- Schema cho SoTroOnline (bản Rust), MySQL 8.
-- Dựa trên quanlytro-newdb.sql của bản Java, bổ sung:
--   * AUTO_INCREMENT cho tai_khoan.ma_tai_khoan (bản dump thiếu, Hibernate dùng IDENTITY)
--   * bảng khoi_phuc_mat_khau (entity PasswordResetToken, không có trong dump)
--   * bảng hop_dong_khach_thue (script migration cuối file dump)
--   * danh mục dịch vụ theo chủ trọ và liên kết dịch vụ/hợp đồng
-- Không cần các bảng batch_* (Spring Batch) nữa.
--
-- Dùng cho CSDL MỚI. Với CSDL hiện có, chỉ dùng migration phù hợp sau khi sao lưu.

CREATE DATABASE IF NOT EXISTS so_tro_online CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_ai_ci;
USE so_tro_online;

CREATE TABLE IF NOT EXISTS `tai_khoan` (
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
CREATE TABLE IF NOT EXISTS `khoi_phuc_mat_khau` (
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
CREATE TABLE IF NOT EXISTS `phong` (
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
  PRIMARY KEY (`ma_phong`),
  KEY `FK_phong_quan_ly` (`ma_quan_ly`),
  CONSTRAINT `FK_phong_quan_ly` FOREIGN KEY (`ma_quan_ly`) REFERENCES `tai_khoan` (`ma_tai_khoan`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE IF NOT EXISTS `khach_thue` (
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

CREATE TABLE IF NOT EXISTS `dich_vu` (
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

CREATE TABLE IF NOT EXISTS `hop_dong_phong` (
  `ma_hop_dong_phong` int NOT NULL AUTO_INCREMENT,
  `ngay_bat_dau` date DEFAULT NULL,
  `ngay_ket_thuc` date DEFAULT NULL,
  `ngay_tao` date DEFAULT NULL,
  `tien_coc` decimal(38,2) DEFAULT NULL,
  `tien_phong` decimal(38,2) DEFAULT NULL,
  `trang_thai` enum('daXoa','hoatDong') DEFAULT NULL,
  `ma_phong` int DEFAULT NULL,
  `ma_quan_ly` int DEFAULT NULL,
  `dv_rac` boolean,
  `dv_wifi` boolean,
  `dv_cap` boolean,
  `dv_khac` boolean,
  `ngay_thanh_ly` date DEFAULT NULL,
  PRIMARY KEY (`ma_hop_dong_phong`),
  CONSTRAINT `CK_hdp_ngay` CHECK (`ngay_ket_thuc` IS NULL OR `ngay_bat_dau` IS NULL OR `ngay_ket_thuc` >= `ngay_bat_dau`),
  CONSTRAINT `CK_hdp_tien` CHECK ((`tien_phong` IS NULL OR `tien_phong` >= 0) AND (`tien_coc` IS NULL OR `tien_coc` >= 0)),
  KEY `FK_hop_dong_phong_phong` (`ma_phong`),
  KEY `FK_hop_dong_phong_quan_ly` (`ma_quan_ly`),
  CONSTRAINT `FK_hop_dong_phong_quan_ly` FOREIGN KEY (`ma_quan_ly`) REFERENCES `tai_khoan` (`ma_tai_khoan`),
  CONSTRAINT `FK_hop_dong_phong_phong` FOREIGN KEY (`ma_phong`) REFERENCES `phong` (`ma_phong`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE IF NOT EXISTS `hop_dong_dich_vu` (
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

CREATE TABLE IF NOT EXISTS `hop_dong_khach_thue` (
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

CREATE TABLE IF NOT EXISTS `su_dung_dich_vu` (
  `id` int NOT NULL AUTO_INCREMENT,
  `chi_so_dien_cu` decimal(38,2) DEFAULT NULL,
  `chi_so_dien_moi` decimal(38,2) DEFAULT NULL,
  `chi_so_nuoc_cu` decimal(38,2) DEFAULT NULL,
  `chi_so_nuoc_moi` decimal(38,2) DEFAULT NULL,
  `thang_nam` date DEFAULT NULL,
  `trang_thai` enum('daXoa','hoatDong') DEFAULT NULL,
  `phong_ma_phong` int DEFAULT NULL,
  `ma_quan_ly` int DEFAULT NULL,
  `active_key` tinyint GENERATED ALWAYS AS (IF(`trang_thai` = 'daXoa', NULL, 1)) STORED,
  PRIMARY KEY (`id`),
  UNIQUE KEY `UK_su_dung_dich_vu_phong_thang` (`phong_ma_phong`, `thang_nam`, `active_key`),
  CONSTRAINT `CK_sddv_dien` CHECK (`chi_so_dien_moi` IS NULL OR `chi_so_dien_cu` IS NULL OR `chi_so_dien_moi` >= `chi_so_dien_cu`),
  CONSTRAINT `CK_sddv_nuoc` CHECK (`chi_so_nuoc_moi` IS NULL OR `chi_so_nuoc_cu` IS NULL OR `chi_so_nuoc_moi` >= `chi_so_nuoc_cu`),
  KEY `FK_su_dung_dich_vu_phong` (`phong_ma_phong`),
  CONSTRAINT `FK_su_dung_dich_vu_phong` FOREIGN KEY (`phong_ma_phong`) REFERENCES `phong` (`ma_phong`),
  CONSTRAINT `FK_su_dung_dich_vu_quan_ly` FOREIGN KEY (`ma_quan_ly`) REFERENCES `tai_khoan` (`ma_tai_khoan`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_ai_ci;

CREATE TABLE IF NOT EXISTS `su_dung_dich_vu_chi_tiet` (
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

CREATE TABLE IF NOT EXISTS `hoa_don` (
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

CREATE TABLE IF NOT EXISTS `chi_tiet_hoa_don` (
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

CREATE TABLE IF NOT EXISTS `phieu_thu` (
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

CREATE TABLE IF NOT EXISTS `lich_su_du_doan_gia` (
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

CREATE TABLE IF NOT EXISTS `lich_su_gia_phong` (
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
