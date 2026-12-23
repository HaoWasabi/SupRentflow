-- Cập nhật CSDL `quanlytro` (tạo từ quanlytro-newdb.sql của bản Java) để chạy backend Rust.
-- Đối chiếu với migrations/schema.sql và các câu SQL trong src/.
-- Chạy được nhiều lần (idempotent).
--
-- Sao lưu trước:  mysqldump -u root -p quanlytro > backup_quanlytro.sql
-- Chạy:           mysql -u root -p < migrations/upgrade_quanlytro.sql

USE quanlytro;

-- 1. tai_khoan.ma_tai_khoan thiếu AUTO_INCREMENT trong bản dump.
--    Backend Rust INSERT tài khoản không kèm mã -> lỗi 500 khi đăng ký.
--    Tắt kiểm tra khóa ngoại tạm thời vì phong, khach_thue, hop_dong_phong,
--    su_dung_dich_vu tham chiếu cột này.
SET FOREIGN_KEY_CHECKS = 0;
ALTER TABLE `tai_khoan` MODIFY `ma_tai_khoan` int NOT NULL AUTO_INCREMENT;
SET FOREIGN_KEY_CHECKS = 1;

-- 2. Bảng token đặt lại mật khẩu (không có trong bản dump).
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

-- 3. Bảng hợp đồng - khách thuê. Phần cuối bản dump tạo bảng này nhưng có
--    `USE so_tro_online;` nên có thể đã không được tạo trong quanlytro.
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

-- 4. Bảng giá dịch vụ mặc định (backend luôn dùng bản ghi đầu tiên; bản dump để trống).
INSERT INTO `dich_vu` (`don_gia_dien`, `don_gia_nuoc`, `don_gia_rac`, `don_gia_wifi`, `don_gia_cap`, `don_gia_khac`)
SELECT 3500, 15000, 50000, 100000, 150000, 0
WHERE NOT EXISTS (SELECT 1 FROM `dich_vu`);

-- Các bảng batch_* (Spring Batch) backend Rust không dùng; giữ nguyên để bản Java vẫn chạy được.
