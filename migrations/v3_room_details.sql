-- V3: thông tin chi tiết phòng, tiện nghi và hình ảnh phòng.
--
-- Dùng cho CSDL ĐANG CÓ DỮ LIỆU (đã chạy database.sql bản V2). Script chỉ thêm cột/bảng,
-- không xóa dữ liệu. Nếu dựng CSDL mới thì chỉ cần chạy database.sql (đã gồm phần này).
--
-- Sao lưu trước: mysqldump -u root -p so_tro_online > backup.sql
-- Chạy:          mysql -u root -p so_tro_online < migrations/v3_room_details.sql
--
-- Script không chạy lại được: chạy lần hai sẽ báo lỗi ngay ở câu ALTER đầu tiên
-- (vd. "Duplicate check constraint name 'CK_phong_vi_tri_tang'") và dừng,
-- dữ liệu không bị ảnh hưởng.

SET NAMES utf8mb4;

-- ---------------------------------------------------------------------------
-- 1. Thông tin chi tiết phòng (mọi cột đều cho phép NULL = "chưa nhập")
-- ---------------------------------------------------------------------------
ALTER TABLE `phong`
  ADD COLUMN `vi_tri_tang` int DEFAULT NULL COMMENT '0 = tầng trệt, 1 = lầu 1, ...',
  ADD COLUMN `so_luong_xe` int DEFAULT NULL,
  ADD COLUMN `toilet` varchar(20) DEFAULT NULL COMMENT 'rieng | chung | khong',
  ADD COLUMN `de_xe` varchar(20) DEFAULT NULL COMMENT 'rieng | chung | khong',
  ADD COLUMN `san_phoi` varchar(20) DEFAULT NULL COMMENT 'rieng | chung | khong',
  ADD COLUMN `khoa_cong` varchar(20) DEFAULT NULL COMMENT 'vanTay | theTu | chiaKhoa | khong',
  ADD COLUMN `gio_giac` varchar(100) DEFAULT NULL,
  ADD COLUMN `nuoi_thu_cung` tinyint(1) DEFAULT NULL,
  ADD COLUMN `nhan_xe_dien` tinyint(1) DEFAULT NULL,
  ADD COLUMN `chung_chu` tinyint(1) DEFAULT NULL,
  ADD COLUMN `coc_giu_cho` decimal(38,2) DEFAULT NULL,
  ADD COLUMN `hen_don_vao_ngay` int DEFAULT NULL COMMENT 'Số ngày tối đa giữ chỗ trước khi dọn vào',
  ADD COLUMN `link_google_map` varchar(500) DEFAULT NULL,
  ADD COLUMN `tien_ich_xung_quanh` text DEFAULT NULL,
  ADD COLUMN `ghi_chu` text DEFAULT NULL,
  ADD CONSTRAINT `CK_phong_vi_tri_tang` CHECK (`vi_tri_tang` IS NULL OR `vi_tri_tang` BETWEEN 0 AND 200),
  ADD CONSTRAINT `CK_phong_so_luong_xe` CHECK (`so_luong_xe` IS NULL OR `so_luong_xe` >= 0),
  ADD CONSTRAINT `CK_phong_coc_giu_cho` CHECK (`coc_giu_cho` IS NULL OR `coc_giu_cho` >= 0),
  ADD CONSTRAINT `CK_phong_hen_don_vao` CHECK (`hen_don_vao_ngay` IS NULL OR `hen_don_vao_ngay` >= 0),
  ADD KEY `IDX_phong_vi_tri_tang` (`ma_quan_ly`, `vi_tri_tang`);

-- ---------------------------------------------------------------------------
-- 2. Danh mục tiện nghi: ma_quan_ly NULL = mặc định của hệ thống (mọi chủ trọ đều thấy),
--    có giá trị = tiện nghi chủ trọ tự thêm.
-- ---------------------------------------------------------------------------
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

-- ---------------------------------------------------------------------------
-- 3. Hình ảnh phòng: file nằm trên Cloudinary, bảng chỉ lưu URL và public_id (để xóa).
-- ---------------------------------------------------------------------------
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

-- ---------------------------------------------------------------------------
-- 4. Tiện nghi mặc định của hệ thống
-- ---------------------------------------------------------------------------
INSERT INTO `tien_nghi` (`ten_tien_nghi`, `ma_quan_ly`, `thu_tu`) VALUES
  ('Gác', NULL, 1),
  ('Cửa sổ', NULL, 2),
  ('Ban công', NULL, 3),
  ('Tủ lạnh', NULL, 4),
  ('Tivi', NULL, 5),
  ('Máy giặt', NULL, 6),
  ('Kệ bếp', NULL, 7),
  ('Bồn rửa chén', NULL, 8),
  ('Nước nóng', NULL, 9),
  ('Giường', NULL, 10),
  ('Nệm', NULL, 11),
  ('Tủ quần áo', NULL, 12),
  ('Máy lạnh', NULL, 13),
  ('Thang máy', NULL, 14),
  ('Giếng trời', NULL, 15),
  ('Bảo vệ', NULL, 16),
  ('Camera an ninh', NULL, 17),
  ('Wifi', NULL, 18);
