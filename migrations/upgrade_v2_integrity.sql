-- Nâng cấp CSDL cho bản sửa lỗi nghiệp vụ / toàn vẹn dữ liệu (v2).
-- BẮT BUỘC chạy trước khi khởi động backend mới (backend đọc cột hop_dong_phong.ngay_thanh_ly).
--
-- Chọn đúng CSDL trước khi chạy, vd:
--   mysqldump -u root -p so_tro_online > backup_before_v2.sql
--   mysql -u root -p so_tro_online < migrations/upgrade_v2_integrity.sql
--
-- Yêu cầu MySQL >= 8.0.16 (CHECK constraint có hiệu lực).
-- Các câu ALTER không idempotent: nếu chạy lại sẽ báo lỗi "Duplicate column/key" ở bước đã chạy.

-- ---------------------------------------------------------------------------
-- 1. Ngày thanh lý hợp đồng (quyết toán tiền cọc).
--    NULL = chưa thanh lý (kể cả hợp đồng đã hết hạn / chấm dứt sớm).
-- ---------------------------------------------------------------------------
ALTER TABLE `hop_dong_phong` ADD COLUMN `ngay_thanh_ly` date DEFAULT NULL;

-- Hợp đồng đã kết thúc từ trước khi nâng cấp: coi như đã thanh lý để job hóa đơn tự động
-- không lập hóa đơn mới cho chúng. Hợp đồng nào thực sự chưa quyết toán cọc thì đặt lại NULL bằng tay.
UPDATE `hop_dong_phong`
SET `ngay_thanh_ly` = LEAST(COALESCE(`ngay_ket_thuc`, CURDATE()), CURDATE())
WHERE `trang_thai` = 'daXoa' AND `ngay_thanh_ly` IS NULL;

-- ---------------------------------------------------------------------------
-- 2. Mỗi hợp đồng chỉ có một hóa đơn chưa hủy cho mỗi tháng.
--    active_key = 1 với hóa đơn chưa hủy, NULL với hóa đơn đã hủy (UNIQUE cho phép nhiều NULL),
--    nên vẫn tạo lại được hóa đơn sau khi hủy.
-- ---------------------------------------------------------------------------
-- Kiểm tra trùng trước khi tạo index (phải trả về 0 dòng):
--   SELECT ma_hop_dong_phong, thang, nam, COUNT(*) FROM hoa_don
--   WHERE trang_thai <> 'DA_XOA' GROUP BY ma_hop_dong_phong, thang, nam HAVING COUNT(*) > 1;
ALTER TABLE `hoa_don`
  ADD COLUMN `active_key` tinyint GENERATED ALWAYS AS (IF(`trang_thai` = 'DA_XOA', NULL, 1)) STORED,
  ADD UNIQUE KEY `UK_hoa_don_hop_dong_thang` (`ma_hop_dong_phong`, `thang`, `nam`, `active_key`);

-- ---------------------------------------------------------------------------
-- 3. Ràng buộc số liệu tiền và chỉ số.
--    Kiểm tra dữ liệu vi phạm trước (mỗi câu phải trả về 0 dòng):
--   SELECT * FROM su_dung_dich_vu WHERE chi_so_dien_moi < chi_so_dien_cu OR chi_so_nuoc_moi < chi_so_nuoc_cu;
--   SELECT * FROM hoa_don WHERE tien_con_no < 0 OR tien_con_no > tong_tien;
--   SELECT * FROM phieu_thu WHERE so_tien_thu <= 0;
--   SELECT * FROM hop_dong_phong WHERE ngay_ket_thuc < ngay_bat_dau OR tien_phong < 0 OR tien_coc < 0;
-- ---------------------------------------------------------------------------
ALTER TABLE `su_dung_dich_vu`
  ADD CONSTRAINT `CK_sddv_dien` CHECK (`chi_so_dien_moi` IS NULL OR `chi_so_dien_cu` IS NULL OR `chi_so_dien_moi` >= `chi_so_dien_cu`),
  ADD CONSTRAINT `CK_sddv_nuoc` CHECK (`chi_so_nuoc_moi` IS NULL OR `chi_so_nuoc_cu` IS NULL OR `chi_so_nuoc_moi` >= `chi_so_nuoc_cu`);

ALTER TABLE `hoa_don`
  ADD CONSTRAINT `CK_hoa_don_con_no` CHECK (`tien_con_no` IS NULL OR (`tien_con_no` >= 0 AND (`tong_tien` IS NULL OR `tien_con_no` <= `tong_tien`)));

ALTER TABLE `phieu_thu`
  ADD CONSTRAINT `CK_phieu_thu_so_tien` CHECK (`so_tien_thu` IS NULL OR `so_tien_thu` > 0);

ALTER TABLE `hop_dong_phong`
  ADD CONSTRAINT `CK_hdp_ngay` CHECK (`ngay_ket_thuc` IS NULL OR `ngay_bat_dau` IS NULL OR `ngay_ket_thuc` >= `ngay_bat_dau`),
  ADD CONSTRAINT `CK_hdp_tien` CHECK ((`tien_phong` IS NULL OR `tien_phong` >= 0) AND (`tien_coc` IS NULL OR `tien_coc` >= 0));

-- ---------------------------------------------------------------------------
-- 4. Khách thuê cũ chưa gán người quản lý sẽ không hiển thị cho ai (do phân quyền mới).
--    Gán theo hợp đồng gần nhất của khách (nếu có). Xem lại các dòng còn NULL sau khi chạy:
--   SELECT ma_khach, ho_ten FROM khach_thue WHERE ma_nguoi_quan_ly IS NULL;
-- ---------------------------------------------------------------------------
UPDATE `khach_thue` kt
JOIN (
  SELECT hdkt.ma_khach, MAX(hdp.ma_quan_ly) AS ma_quan_ly
  FROM hop_dong_khach_thue hdkt
  JOIN hop_dong_phong hdp ON hdp.ma_hop_dong_phong = hdkt.ma_hop_dong_phong
  GROUP BY hdkt.ma_khach
) x ON x.ma_khach = kt.ma_khach
SET kt.ma_nguoi_quan_ly = x.ma_quan_ly
WHERE kt.ma_nguoi_quan_ly IS NULL;
