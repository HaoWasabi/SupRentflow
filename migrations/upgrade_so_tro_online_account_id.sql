-- Enable automatic account ID generation without changing existing IDs or rows.
-- Run against the existing so_tro_online database.
USE so_tro_online;

SET FOREIGN_KEY_CHECKS = 0;
ALTER TABLE `tai_khoan`
  MODIFY COLUMN `ma_tai_khoan` int NOT NULL AUTO_INCREMENT;
SET FOREIGN_KEY_CHECKS = 1;
