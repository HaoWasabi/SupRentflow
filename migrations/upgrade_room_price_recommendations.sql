-- Add owner-scoped history for statistical rent recommendations and confirmed base-rent changes.
-- This migration does not modify or delete existing room, contract, or invoice data.
-- Back up the database before running against an existing installation.

USE so_tro_online;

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
