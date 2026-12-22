-- Nâng cấp CSDL đang dùng với bản Java để chạy bản Rust.
-- Chạy một lần; các lệnh đều an toàn khi chạy lại (trừ khi đã đổi cấu trúc bằng tay).
-- Nên sao lưu trước: mysqldump -u root -p so_tro_online > backup.sql

USE so_tro_online;

-- 1. Bản dump đặt ma_tai_khoan không AUTO_INCREMENT; bản Rust chèn tài khoản không kèm mã.
--    Tắt kiểm tra khóa ngoại tạm thời vì cột này được nhiều bảng tham chiếu.
SET FOREIGN_KEY_CHECKS = 0;
ALTER TABLE `tai_khoan` MODIFY `ma_tai_khoan` int NOT NULL AUTO_INCREMENT;
SET FOREIGN_KEY_CHECKS = 1;

-- 2. Bảng token đặt lại mật khẩu (Hibernate có thể đã tạo sẵn nếu từng bật ddl-auto)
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

-- 3. Bảng quan hệ hợp đồng - khách thuê (nếu chưa chạy migration của bản Java)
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

-- 4. Đảm bảo có bảng giá dịch vụ
INSERT INTO `dich_vu` (`don_gia_dien`, `don_gia_nuoc`, `don_gia_rac`, `don_gia_wifi`, `don_gia_cap`, `don_gia_khac`)
SELECT 3500, 15000, 50000, 100000, 150000, 0
WHERE NOT EXISTS (SELECT 1 FROM `dich_vu`);

-- Các bảng batch_* của Spring Batch không còn dùng, có thể giữ nguyên hoặc xóa thủ công.
