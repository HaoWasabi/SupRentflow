-- V5: cho phép nhiều tài khoản dùng chung một email.
-- Đăng nhập xác định tài khoản theo (email, vai trò, email chủ trọ nếu là nhân viên).
-- Chạy lại được: bỏ qua nếu khóa UNIQUE đã được gỡ.
SET @has_uk := (SELECT COUNT(*) FROM information_schema.statistics
  WHERE table_schema = DATABASE() AND table_name = 'tai_khoan' AND index_name = 'UK_tai_khoan_email');
SET @sql := IF(@has_uk > 0,
  'ALTER TABLE `tai_khoan` DROP INDEX `UK_tai_khoan_email`, ADD INDEX `IDX_tai_khoan_email` (`email`)',
  'SELECT 1');
PREPARE stmt FROM @sql;
EXECUTE stmt;
DEALLOCATE PREPARE stmt;
