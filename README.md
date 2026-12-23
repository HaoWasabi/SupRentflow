# SoTroOnline

Backend quản lý sổ trọ trực tuyến viết bằng Rust. Cung cấp REST API và xác thực JWT cho frontend Next.js.

## Công nghệ

| Chức năng | Thư viện |
|---|---|
| Web, routing | `axum` 0.7 + `tower-http` (CORS, trace) |
| Cơ sở dữ liệu | `sqlx` 0.8 (MySQL, truy vấn runtime, không cần DB lúc build) |
| JWT (HS256) | `jsonwebtoken` |
| Mã hóa mật khẩu | `bcrypt` (cost 12) |
| Gửi email | `lettre` + template HTML trong `templates/` |
| Đăng nhập Google | OAuth2 Authorization Code cài bằng `reqwest` |
| Gửi email xác nhận hợp đồng | tác vụ nền `tokio::spawn` |
| Tác vụ định kỳ | vòng lặp `tokio` trong `services/scheduler.rs` |
| Excel, Word | `calamine`, `rust_xlsxwriter`, `docx-rs` |
| PDF | `printpdf` |
| OpenAI, Gemini, Twilio | `reqwest` gọi REST API trực tiếp |

## Cấu trúc

```
src/
  main.rs              # khởi tạo, router, CORS, phân quyền /api/**
  config.rs            # đọc biến môi trường
  auth.rs              # JWT, middleware xác thực, bcrypt
  error.rs, response.rs, extract.rs, utils.rs
  modules/             # mỗi file là một nhóm API
    tai_khoan.rs       # /api/auth
    oauth.rs           # /oauth2/authorization/google, /login/oauth2/code/google
    phong.rs           # /api/rooms
    dich_vu.rs         # /api/service
    khach_thue.rs      # /api/tenants
    hop_dong_phong.rs  # /api/hop-dong-phong
    hop_dong_khach_thue.rs # /api/hop-dong-khach-thue
    su_dung_dich_vu.rs # /api/service-using
    doc_dong_ho.rs     # /api/read-water-watch, /api/read-electric-watch
    hoa_don.rs         # /api/invoice
    phieu_thu.rs       # /api/receipt
    chatbot.rs         # /api/chatbot
    voice.rs           # /api/v1/voice
  services/            # email, excel, docx, pdf, scheduler
templates/             # email HTML
migrations/            # script tạo và nâng cấp CSDL
```

## Chạy

1. Cài Rust (stable) và MySQL 8. Trên Windows, cài thêm Visual Studio hoặc
   Build Tools với workload **Desktop development with C++**, MSVC v143 và
   Windows 10/11 SDK.
2. Tạo CSDL mới: `mysql -u root -p < migrations/schema.sql`.
   Nếu đã có CSDL cũ, sao lưu trước rồi chạy script nâng cấp tương ứng trong `migrations/`.
3. `copy .env.example .env` rồi điền `DATABASE_URL` (và SMTP, Google, OpenAI... nếu dùng).
4. `cargo run --release` → máy chủ chạy tại `http://localhost:8080`.

Trên Windows, chạy các lệnh Cargo trong **x64 Native Tools Command Prompt for VS**
để MSVC linker và Windows SDK có trong môi trường. Nếu dùng Git Bash, kiểm tra
`link.exe` được tìm thấy là linker của MSVC chứ không phải `link.exe` của GNU
coreutils; tránh đặt `/usr/bin` trước MSVC trong `PATH`.

## Frontend
Thư mục `frontend/` chứa giao diện Next.js 15, lấy từ frontend bản Java và nối với backend Rust này. Cần Node.js 18.18 trở lên.
```bat
cd frontend
npm install
npm run dev
```
Mở `http://localhost:3000`. Backend phải đang chạy ở `http://localhost:8080` và có
`http://localhost:3000` trong `CORS_ORIGINS`. Nếu backend chạy ở địa chỉ khác, chép
`frontend/.env.example` thành `frontend/.env.local` rồi sửa `NEXT_PUBLIC_API_URL`.
Bản production: `npm run build` rồi `npm start`.
## Phân quyền

- Công khai: `/api/auth/**`, `/api/chatbot/**`, `/oauth2/**`, `/login/oauth2/**`.
- Các route `/api/**` khác cần header `Authorization: Bearer <accessToken>`. Thiếu hoặc sai token trả về
  HTTP 401 `{"success":false,"status":401,"message":"Unauthorized - JWT token required",...}`.

## Điểm cần lưu ý

- **Refresh token** là JWT có ký (`typ=refresh`, hạn 7 ngày).
- `PUT /api/auth/update-user-information` và `PUT /api/auth/change-password` hiện **công khai** và
  nhận `maTaiKhoan` từ body, vì frontend gọi các API này không kèm token. Như vậy ai biết mã tài khoản
  cũng đổi được mật khẩu người đó. Nên sửa frontend gửi token rồi chuyển hai route này vào nhóm cần xác thực.
- Hóa đơn tính mọi khoản rác/wifi/cáp/khác, không xét cờ `dv_*` của hợp đồng.
- Nhiều API danh sách nhận `managerId` từ client thay vì lấy từ token.
- Gemini: thử lại tối đa 6 lần, mỗi lần chờ tối đa 60 giây.
- Endpoint `/api/test/send-test-email` không được cung cấp.

## PDF hóa đơn

Font PDF chuẩn không có dấu tiếng Việt. Ứng dụng dùng `PDF_FONT_PATH` nếu có, nếu không thì thử
`C:\Windows\Fonts\times.ttf`, `arial.ttf` hoặc DejaVu trên Linux. Không tìm thấy font nào thì in không dấu.
