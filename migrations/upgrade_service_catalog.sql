-- Convert the shared fixed-price service row into an owner-scoped service catalog.
-- Back up the database and stop the backend before running this one-time migration.
-- Run only against the existing so_tro_online schema:
--   mysqldump -u root -p so_tro_online > backup_before_service_catalog.sql
--   mysql -u root -p so_tro_online < migrations/upgrade_service_catalog.sql
--
-- This migration is intentionally not idempotent. It keeps the complete old price
-- table as dich_vu_legacy and retains the legacy dv_* contract and meter columns.
-- Do not run it until the preflight succeeds. DDL auto-commits in MySQL; restore
-- the full backup to roll back before using the new catalog in production.

USE so_tro_online;

DELIMITER $$
CREATE PROCEDURE `assert_service_catalog_preflight`()
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM information_schema.tables
    WHERE table_schema = DATABASE() AND table_name = 'dich_vu'
  ) THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'Expected legacy dich_vu table is missing';
  END IF;
  IF EXISTS (
    SELECT 1 FROM information_schema.tables
    WHERE table_schema = DATABASE() AND table_name = 'dich_vu_legacy'
  ) THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'dich_vu_legacy already exists; inspect prior migration state';
  END IF;
  IF NOT EXISTS (SELECT 1 FROM dich_vu) THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'Legacy service price table is empty; resolve its effective prices first';
  END IF;
  IF EXISTS (
    SELECT 1 FROM hop_dong_phong WHERE ma_quan_ly IS NULL
  ) THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'Resolve contracts without an owner before migrating service links';
  END IF;
  IF EXISTS (
    SELECT 1
    FROM su_dung_dich_vu
    WHERE trang_thai IS NULL OR trang_thai <> 'daXoa'
    GROUP BY phong_ma_phong, thang_nam
    HAVING COUNT(*) > 1
  ) THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'Resolve duplicate active room/month readings before adding uniqueness';
  END IF;
END$$
DELIMITER ;

CALL `assert_service_catalog_preflight`();
DROP PROCEDURE `assert_service_catalog_preflight`;

RENAME TABLE `dich_vu` TO `dich_vu_legacy`;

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

ALTER TABLE `su_dung_dich_vu`
  ADD COLUMN `active_key` tinyint GENERATED ALWAYS AS (IF(`trang_thai` = 'daXoa', NULL, 1)) STORED,
  ADD UNIQUE KEY `UK_su_dung_dich_vu_phong_thang` (`phong_ma_phong`, `thang_nam`, `active_key`);

ALTER TABLE `chi_tiet_hoa_don`
  ADD COLUMN `ma_dich_vu` int DEFAULT NULL,
  ADD COLUMN `don_vi_tinh` varchar(40) DEFAULT NULL,
  ADD KEY `IDX_chi_tiet_hoa_don_dich_vu` (`ma_dich_vu`),
  ADD CONSTRAINT `FK_chi_tiet_hoa_don_dich_vu`
    FOREIGN KEY (`ma_dich_vu`) REFERENCES `dich_vu` (`ma_dich_vu`) ON DELETE SET NULL;

-- The old backend used the first price row as the global rate card. Copy that exact
-- effective pricing to each manager; these values are migration data, not new defaults.
INSERT INTO `dich_vu`
  (`ten_dich_vu`, `don_vi_tinh`, `don_gia`, `kieu_tinh`, `ma_quan_ly`)
SELECT s.ten_dich_vu, s.don_vi_tinh,
       COALESCE(CASE s.loai
         WHEN 'dien' THEN legacy.don_gia_dien
         WHEN 'nuoc' THEN legacy.don_gia_nuoc
         WHEN 'rac' THEN legacy.don_gia_rac
         WHEN 'wifi' THEN legacy.don_gia_wifi
         WHEN 'cap' THEN legacy.don_gia_cap
         WHEN 'khac' THEN legacy.don_gia_khac
       END, 0),
       s.kieu_tinh, manager.ma_quan_ly
FROM (
  SELECT ma_quan_ly FROM `phong` WHERE ma_quan_ly IS NOT NULL
  UNION
  SELECT ma_quan_ly FROM `hop_dong_phong` WHERE ma_quan_ly IS NOT NULL
) manager
CROSS JOIN (
  SELECT 'Điện' AS ten_dich_vu, 'kWh' AS don_vi_tinh, 'CHI_SO' AS kieu_tinh, 'dien' AS loai
  UNION ALL SELECT 'Nước', 'm³', 'CHI_SO', 'nuoc'
  UNION ALL SELECT 'Rác', 'tháng', 'CO_DINH', 'rac'
  UNION ALL SELECT 'Wi-Fi', 'tháng', 'CO_DINH', 'wifi'
  UNION ALL SELECT 'Cáp', 'tháng', 'CO_DINH', 'cap'
  UNION ALL SELECT 'Dịch vụ khác', 'tháng', 'CO_DINH', 'khac'
) s
CROSS JOIN (
  SELECT
    (SELECT don_gia_dien FROM dich_vu_legacy ORDER BY ma_dich_vu LIMIT 1) AS don_gia_dien,
    (SELECT don_gia_nuoc FROM dich_vu_legacy ORDER BY ma_dich_vu LIMIT 1) AS don_gia_nuoc,
    (SELECT don_gia_rac FROM dich_vu_legacy ORDER BY ma_dich_vu LIMIT 1) AS don_gia_rac,
    (SELECT don_gia_wifi FROM dich_vu_legacy ORDER BY ma_dich_vu LIMIT 1) AS don_gia_wifi,
    (SELECT don_gia_cap FROM dich_vu_legacy ORDER BY ma_dich_vu LIMIT 1) AS don_gia_cap,
    (SELECT don_gia_khac FROM dich_vu_legacy ORDER BY ma_dich_vu LIMIT 1) AS don_gia_khac
) legacy;

-- Electricity and water were billed for every contract. Fixed services are migrated
-- only when their legacy dv_* flag was selected. Agreement prices snapshot the old rate.
INSERT INTO `hop_dong_dich_vu`
  (`ma_hop_dong_phong`, `ma_dich_vu`, `don_gia_thoa_thuan`, `so_luong_mac_dinh`)
SELECT hdp.ma_hop_dong_phong, dv.ma_dich_vu, dv.don_gia, 1
FROM `hop_dong_phong` hdp
JOIN `dich_vu` dv ON dv.ma_quan_ly = hdp.ma_quan_ly
WHERE (dv.ten_dich_vu = 'Điện')
   OR (dv.ten_dich_vu = 'Nước')
   OR (dv.ten_dich_vu = 'Rác' AND hdp.dv_rac = 1)
   OR (dv.ten_dich_vu = 'Wi-Fi' AND hdp.dv_wifi = 1)
   OR (dv.ten_dich_vu = 'Cáp' AND hdp.dv_cap = 1)
   OR (dv.ten_dich_vu = 'Dịch vụ khác' AND hdp.dv_khac = 1);

-- Preserve the old meter readings in the generic per-service usage records.
INSERT INTO `su_dung_dich_vu_chi_tiet`
  (`id_su_dung_dich_vu`, `ma_dich_vu`, `chi_so_cu`, `chi_so_moi`, `he_so`)
SELECT s.id, dv.ma_dich_vu, s.chi_so_dien_cu, s.chi_so_dien_moi, 1
FROM `su_dung_dich_vu` s
JOIN `phong` p ON p.ma_phong = s.phong_ma_phong
JOIN `dich_vu` dv ON dv.ma_quan_ly = p.ma_quan_ly AND dv.ten_dich_vu = 'Điện'
WHERE s.chi_so_dien_cu IS NOT NULL OR s.chi_so_dien_moi IS NOT NULL;

INSERT INTO `su_dung_dich_vu_chi_tiet`
  (`id_su_dung_dich_vu`, `ma_dich_vu`, `chi_so_cu`, `chi_so_moi`, `he_so`)
SELECT s.id, dv.ma_dich_vu, s.chi_so_nuoc_cu, s.chi_so_nuoc_moi, 1
FROM `su_dung_dich_vu` s
JOIN `phong` p ON p.ma_phong = s.phong_ma_phong
JOIN `dich_vu` dv ON dv.ma_quan_ly = p.ma_quan_ly AND dv.ten_dich_vu = 'Nước'
WHERE s.chi_so_nuoc_cu IS NOT NULL OR s.chi_so_nuoc_moi IS NOT NULL;
