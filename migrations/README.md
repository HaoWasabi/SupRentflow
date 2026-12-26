# Thư mục migrations

Chứa các script SQL để dựng và nâng cấp cơ sở dữ liệu MySQL của ứng dụng **SoTroOnline**.

---

## Danh sách file migration

| File | Mô tả |
|---|---|
| `database.sql` | Script gốc: xóa và tạo lại toàn bộ 18 bảng nghiệp vụ, nạp dữ liệu demo. Chỉ dùng để dựng CSDL mới hoặc môi trường thử nghiệm. |
| `v3_room_details.sql` | V3: thêm 15 cột chi tiết vào bảng `phong`, tạo bảng `tien_nghi`, `phong_tien_nghi`, `phong_hinh_anh`. Dùng để nâng cấp CSDL V2 đang có dữ liệu. |
| `v4_workspace_rbac.sql` | V4: thêm 8 bảng workspace và phân quyền động (RBAC). Backfill workspace + vai trò cho mọi tài khoản hiện có. Dùng để nâng cấp CSDL V3 đang có dữ liệu. |
| `v5_multi_account_email.sql` | V5: cho phép nhiều tài khoản dùng chung một địa chỉ email (gỡ ràng buộc UNIQUE trên cột `email` của bảng `tai_khoan`). |

---

## Chạy trên máy mới

### Yêu cầu

- MySQL 8.0.16 trở lên.
- Rust (phiên bản stable mới nhất) và `cargo` để chạy backend.
- Node.js 18+ và `npm` để chạy frontend.

### Biến môi trường

Sao chép file `.env.example` ở thư mục gốc thành `.env` rồi điền các giá trị:

```powershell
Copy-Item .env.example .env
```

Các biến bắt buộc:

| Biến | Ý nghĩa |
|---|---|
| `DATABASE_URL` | Chuỗi kết nối MySQL, ví dụ: `mysql://root:matkhau@localhost:3306/so_tro_online` |
| `JWT_SECRET` | Chuỗi ngẫu nhiên tối thiểu 32 ký tự. Tạo bằng: `openssl rand -base64 48` |
| `FRONTEND_URL` | URL frontend, ví dụ: `http://localhost:3000` |
| `CORS_ORIGINS` | Cho phép CORS từ frontend, ví dụ: `http://localhost:3000` |

Các biến tuỳ chọn (để trống vẫn chạy được, một số tính năng sẽ bị tắt):

- `GOOGLE_CLIENT_ID` / `GOOGLE_CLIENT_SECRET` — đăng nhập Google
- `CLOUDINARY_URL` — lưu ảnh phòng (thiếu thì API ảnh báo lỗi 503)
- `OPENAI_API_KEY` — chatbot AI
- `SMTP_*` / `MAIL_FROM` — gửi email

Frontend cũng có file cấu hình riêng. Sao chép `frontend/.env.example` thành `frontend/.env.local`:

```powershell
Copy-Item frontend/.env.example frontend/.env.local
```

| Biến | Ý nghĩa |
|---|---|
| `NEXT_PUBLIC_API_URL` | URL backend, ví dụ: `http://localhost:8080` |

### Thứ tự chạy

**1. Tạo cơ sở dữ liệu (nếu chưa có):**

```powershell
mysql -u root -p -e "CREATE DATABASE IF NOT EXISTS so_tro_online CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_ai_ci;"
```

**2a. Dựng CSDL mới hoàn toàn:**

```powershell
mysql -u root -p so_tro_online < migrations/database.sql
mysql -u root -p so_tro_online < migrations/v4_workspace_rbac.sql
mysql -u root -p so_tro_online < migrations/v5_multi_account_email.sql
```

**2b. Nâng cấp CSDL đang có dữ liệu:**

```powershell
mysqldump -u root -p so_tro_online > backup.sql

# Chạy từng bước theo phiên bản hiện tại của CSDL:
mysql -u root -p so_tro_online < migrations/v3_room_details.sql   # nếu đang ở V2
mysql -u root -p so_tro_online < migrations/v4_workspace_rbac.sql  # nếu đang ở V3
mysql -u root -p so_tro_online < migrations/v5_multi_account_email.sql  # nếu đang ở V4
```

**3. Chạy backend:**

```powershell
cargo run
```

**4. Chạy frontend (cửa sổ terminal khác):**

```powershell
Set-Location frontend
npm install
npm run dev
```

**5. Mở trình duyệt tại `http://localhost:3000`.**

Tài khoản demo (mật khẩu chung: `Demo@123456`):
- `chutro.demo@sotro.vn`
- `chutro2.demo@sotro.vn`

---

## Lỗi thường gặp

| Lỗi | Nguyên nhân | Cách xử lý |
|---|---|---|
| Backend từ chối khởi động với thông báo về `v4` | Chưa chạy `v4_workspace_rbac.sql` | Chạy script V4 như hướng dẫn ở trên |
| `JWT_SECRET` quá ngắn hoặc dùng secret mẫu | Backend kiểm tra độ dài và từ chối secret công khai | Tạo secret mới bằng `openssl rand -base64 48` |
| `Duplicate check constraint name` khi chạy `v3_room_details.sql` lần hai | Script đã được chạy trước đó | Không cần làm gì; dữ liệu không bị thay đổi |
| API ảnh phòng trả HTTP 503 | Chưa cấu hình `CLOUDINARY_URL` | Đặt biến này trong `.env`; các tính năng khác vẫn hoạt động bình thường |
| Chatbot không trả lời | `OPENAI_API_KEY` chưa được đặt hoặc không hợp lệ | Đặt key hợp lệ trong `.env` rồi khởi động lại backend |
