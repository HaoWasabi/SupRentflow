# V4: workspace và phân quyền động (RBAC)

Chi tiết thiết kế, ma trận quyền và API: [`docs/rbac.md`](../docs/rbac.md).

## Thay đổi schema

Chỉ thêm 8 bảng mới, không sửa bảng cũ: `khong_gian_lam_viec`, `thanh_vien_khong_gian`, `vai_tro`, `quyen`,
`vai_tro_quyen`, `thanh_vien_vai_tro`, `loi_moi_khong_gian`, `nhat_ky_kiem_toan`. Các cột `ma_quan_ly` /
`ma_nguoi_quan_ly` giữ nguyên; mỗi tài khoản hiện có thành một workspace với `ma_chu_so_huu_cu` = mã tài khoản đó.

## Nâng cấp CSDL đang có dữ liệu (V3 → V4)

```powershell
mysqldump -u root -p so_tro_online > backup_before_v4.sql
mysql -u root -p so_tro_online < migrations/v4_workspace_rbac.sql
```

- Script chạy lại được: lần hai không thêm dòng nào và không ghi đè quyền mà chủ workspace đã sửa.
- Backfill cho mỗi tài khoản: 1 workspace, vai trò Chủ sở hữu + 4 vai trò mẫu, 1 thành viên Chủ sở hữu.
  Tài khoản `daXoa` vẫn có workspace (để dữ liệu cũ còn ánh xạ) nhưng thành viên ở trạng thái `biKhoa`.
- Backend mới từ chối khởi động nếu chưa chạy V4.

Dựng CSDL mới: chạy `database.sql` rồi `v4_workspace_rbac.sql`. `database.sql` nay xóa cả 8 bảng V4 trước khi
xóa `tai_khoan` (vì có khóa ngoại).

Sau khi chạy V4 trên dữ liệu demo: 3 workspace, 3 thành viên, 15 vai trò, 168 dòng `vai_tro_quyen`, 40 quyền.

---

# V3: thông tin chi tiết phòng, tiện nghi, hình ảnh

## Thay đổi schema

- Bảng `phong` thêm 15 cột chi tiết (đều cho phép `NULL` = chưa nhập): `vi_tri_tang` (0 = trệt), `so_luong_xe`, `toilet`, `de_xe`, `san_phoi` (`rieng`/`chung`/`khong`), `khoa_cong` (`vanTay`/`theTu`/`chiaKhoa`/`khong`), `gio_giac`, `nuoi_thu_cung`, `nhan_xe_dien`, `chung_chu`, `coc_giu_cho`, `hen_don_vao_ngay`, `link_google_map`, `tien_ich_xung_quanh`, `ghi_chu`.
- Bảng mới `tien_nghi`: danh mục tiện nghi. `ma_quan_ly IS NULL` là 18 tiện nghi mặc định của hệ thống; chủ trọ có thể thêm tiện nghi riêng.
- Bảng mới `phong_tien_nghi`: tiện nghi của từng phòng.
- Bảng mới `phong_hinh_anh`: URL ảnh trên Cloudinary và `public_id` để xóa; mỗi phòng tối đa 10 ảnh, một ảnh đại diện.

## Nâng cấp CSDL đang có dữ liệu (V2 → V3)

Không chạy lại `database.sql` vì script đó xóa toàn bộ dữ liệu. Thay vào đó:

```powershell
mysqldump -u root -p so_tro_online > backup.sql
mysql -u root -p so_tro_online < migrations/v3_room_details.sql
```

Script chỉ thêm cột/bảng và nạp 18 tiện nghi mặc định, không sửa dữ liệu cũ. Chạy lần hai sẽ báo lỗi ngay ở câu `ALTER` đầu tiên (`Duplicate check constraint name ...`) và dừng, dữ liệu không đổi.

## Cấu hình Cloudinary

Đặt `CLOUDINARY_URL=cloudinary://<api_key>:<api_secret>@<cloud_name>` trong `.env` (lấy ở Cloudinary Console > Dashboard). Chưa cấu hình thì API ảnh phòng trả HTTP 503, các chức năng khác vẫn chạy.

---

# V2: thay đổi và hướng dẫn database

## Nội dung đã thực hiện

- `database.sql` là script duy nhất để dựng mới CSDL MySQL, gồm 15 bảng theo schema Rust (V3: 18 bảng) và dữ liệu demo.
- Danh mục dịch vụ được tách theo chủ trọ; dịch vụ hợp đồng lưu trong `hop_dong_dich_vu`, chỉ số/số lượng lưu trong `su_dung_dich_vu_chi_tiet`.
- Backend Rust không còn đọc/ghi các cột dịch vụ và chỉ số cũ.
- Trang đăng nhập đặt nút chính trước nút Google, giữ logo Google nhiều màu và đồng nhất placeholder email.
- Chatbot báo lỗi cấu hình OpenAI rõ ràng. Muốn chatbot trả lời cần cấu hình `OPENAI_API_KEY` hợp lệ ở backend.

## Yêu cầu và cảnh báo

- MySQL 8.0.16 trở lên để hỗ trợ các `CHECK`.
- **Script sẽ xóa và tạo lại 15 bảng nghiệp vụ** trong CSDL đang chọn. Mọi dữ liệu cũ trong các bảng đó sẽ mất.
- Chỉ dùng để dựng CSDL mới hoặc môi trường thử nghiệm. Không chạy trên CSDL production đang có dữ liệu.
- Script có `CREATE DATABASE IF NOT EXISTS so_tro_online` nhưng không có `USE`; các bảng được tạo trong CSDL đã chọn trên dòng lệnh. Vì vậy cần tạo CSDL trước khi truyền tên đó cho MySQL client.

## Sao lưu và chạy script

Sao lưu CSDL hiện có trước khi thử:

```powershell
mysqldump -u root -p so_tro_online > backup.sql
```

Tạo CSDL (nếu chưa có):

```powershell
mysql -u root -p -e "CREATE DATABASE IF NOT EXISTS so_tro_online CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_ai_ci;"
```

Chạy từ thư mục gốc repository:

```powershell
mysql -u root -p so_tro_online < migrations/database.sql
```

Có thể chạy lại script: nó sẽ xóa các bảng trong danh sách rồi nạp lại dữ liệu mẫu.

Các số dòng mẫu chính cần thấy sau khi chạy:

| Bảng | Số dòng |
|---|---:|
| `tai_khoan` | 3 |
| `phong` | 10 |
| `dich_vu` | 12 |
| `hop_dong_dich_vu` | 25 |
| `su_dung_dich_vu` | 15 |
| `su_dung_dich_vu_chi_tiet` | 30 |
| `chi_tiet_hoa_don` | 68 |

## Tài khoản demo

Ba tài khoản demo dùng chung mật khẩu `Demo@123456`:

- `chutro.demo@sotro.vn`
- `chutro2.demo@sotro.vn`
- `taikhoan.daxoa@sotro.vn` (đã xóa, đăng nhập phải bị từ chối)

Các kịch bản kiểm thử dữ liệu mẫu gồm hóa đơn trả một phần/còn nợ, phiếu thu đã hủy, hợp đồng có nhiều khách, chỉ số chưa lập hóa đơn, thanh lý và cấn trừ tiền cọc, phòng bảo trì/trống, và kiểm tra phân quyền giữa hai chủ trọ.

## Chạy ứng dụng

1. Sao chép `.env.example` thành `.env`, điền `DATABASE_URL` trỏ tới `so_tro_online` và tạo `JWT_SECRET` riêng.
2. Nếu cần chatbot, đặt `OPENAI_API_KEY` hợp lệ trong `.env`; không ghi khóa thật vào `.env.example` hoặc Git. Khởi động lại backend sau khi đổi cấu hình.
3. Từ thư mục gốc, chạy backend:

   ```powershell
   cargo run
   ```

4. Trong cửa sổ terminal khác:

   ```powershell
   Set-Location frontend
   npm install
   npm run dev
   ```

5. Mở `http://localhost:3000`. Backend mặc định chạy tại `http://localhost:8080`.

Kiểm tra backend bằng `cargo test`; kiểm tra kiểu TypeScript frontend bằng `npx tsc --noEmit` trong thư mục `frontend`.

> Với CSDL hiện có, không chạy `database.sql` để nâng cấp. Hãy tạo backup và chuẩn bị migration riêng trước khi triển khai.
