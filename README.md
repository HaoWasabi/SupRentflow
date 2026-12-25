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
2. CSDL mặc định là `so_tro_online`, yêu cầu MySQL 8.0.16+. Hướng dẫn tạo CSDL mới và nạp dữ liệu
   demo nằm trong [`migrations/README.md`](migrations/README.md). Không dùng script này để nâng cấp
   database đang có dữ liệu.
3. Mở `.env` ở thư mục gốc và thay `YOUR_MYSQL_PASSWORD` trong `DATABASE_URL`. Nếu mật khẩu
   có ký tự đặc biệt như `@`, `:` hoặc `/`, hãy URL-encode phần mật khẩu. Tạo `JWT_SECRET`
   ngẫu nhiên dài ít nhất 32 ký tự; các cấu hình SMTP, Google, OpenAI... chỉ cần nếu dùng.
   Nếu chưa có `.env`, tạo từ mẫu bằng `Copy-Item .env.example .env`.
4. `cargo run --release` → máy chủ chạy tại `http://localhost:8080`.

Trên PowerShell có thể tạo secret ngẫu nhiên bằng:
```powershell
$bytes = New-Object byte[] 48
$rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
$rng.GetBytes($bytes)
[Convert]::ToBase64String($bytes)
$rng.Dispose()
```
Chép kết quả vào `JWT_SECRET` trong `.env`. Chạy `notepad .env` để chỉnh file;
`.env` đã được thêm vào `.gitignore` và không được đưa vào Git.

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

## Database V2

- `migrations/database.sql` là script dựng mới schema 15 bảng và nạp dữ liệu demo.
- Script xóa các bảng nghiệp vụ hiện có trong CSDL được chọn. Sao lưu trước và chỉ dùng cho CSDL mới hoặc môi trường thử nghiệm.
- Script không chọn schema bằng `USE`; cần tạo và chọn `so_tro_online` trên dòng lệnh trước khi chạy. Chi tiết ở [`migrations/README.md`](migrations/README.md).
- Không dùng script dựng mới để nâng cấp CSDL production. Việc nâng cấp dữ liệu hiện có cần migration riêng, được kiểm thử và sao lưu trước.
## Phân quyền

Phân quyền động theo workspace (RBAC): mỗi chủ trọ là một workspace, mời được nhân viên và gán vai trò.
Chi tiết ở [`docs/rbac.md`](docs/rbac.md). Cần chạy `migrations/v4_workspace_rbac.sql` trước khi khởi động bản này.

- Công khai (allowlist trong `src/rbac/policy.rs`): đăng nhập, đăng ký, làm mới token, khôi phục mật khẩu,
  nhận lời mời, OAuth2 Google. Chatbot nay yêu cầu đăng nhập.
- Các route khác cần header `Authorization: Bearer <accessToken>`. Thiếu hoặc sai token trả về
  HTTP 401 `{"success":false,"status":401,"message":"Unauthorized - JWT token required",...}`.
- Đã đăng nhập nhưng thiếu quyền, bị khóa khỏi workspace, hoặc route chưa khai báo quyền: HTTP 403.

## Điểm cần lưu ý

- **Refresh token** là JWT có ký (`typ=refresh`, hạn 7 ngày).
- `PUT /api/auth/update-user-information` và `PUT /api/auth/change-password` hiện **công khai** và
  nhận `maTaiKhoan` từ body, vì frontend gọi các API này không kèm token. Như vậy ai biết mã tài khoản
  cũng đổi được mật khẩu người đó. Nên sửa frontend gửi token rồi chuyển hai route này vào nhóm cần xác thực.
- Hóa đơn lấy dịch vụ và giá đã thỏa thuận trên hợp đồng; dữ liệu sử dụng theo kỳ được lưu riêng theo từng dịch vụ.
- Nhiều API danh sách nhận `managerId` từ client thay vì lấy từ token.
- Gemini: thử lại tối đa 6 lần, mỗi lần chờ tối đa 60 giây.
- Endpoint `/api/test/send-test-email` không được cung cấp.

## PDF hóa đơn

PDF tải từ hóa đơn được trình bày theo mẫu phiếu thu khổ A4 ngang, gồm thông tin khách/phòng, chi tiết dịch vụ, chỉ số, công nợ và khu vực ký nhận.

Font PDF chuẩn không có dấu tiếng Việt. Ứng dụng dùng `PDF_FONT_PATH` nếu có, nếu không thì thử
`C:\Windows\Fonts\times.ttf`, `arial.ttf` hoặc DejaVu trên Linux. Không tìm thấy font nào thì in không dấu.

## Đề xuất giá phòng (MVP thống kê)

- Đây là thống kê trung vị giá thuê tháng ghi trên hợp đồng của các phòng cùng chủ trọ, cùng địa chỉ cơ sở, cùng loại và diện tích chênh lệch tối đa 20%; mỗi phòng chỉ được tính một mẫu. Hợp đồng cũ chỉ được dùng khi có hóa đơn chưa xóa xác nhận đã phát sinh thuê. Không phải mô hình Machine Learning hoặc dữ liệu thị trường bên ngoài.
- Cần ít nhất 3 phòng so sánh. Dưới ngưỡng, API trả trạng thái chưa đủ dữ liệu; không tạo giá giả. Ngưỡng có thể cấu hình bằng `PRICE_RECOMMENDATION_MIN_COMPARABLES` và `PRICE_RECOMMENDATION_HOLD_THRESHOLD_PERCENT` (mặc định lần lượt là 3 và 5%). Với ngưỡng mặc định, nhãn độ tin cậy là thấp ở 3–5 mẫu, trung bình ở 6–11, cao từ 12 mẫu; đây chỉ là phân loại theo số mẫu, không phải xác suất đúng của mô hình.
- Chưa có lịch sử ngày trống/tỷ lệ lấp đầy, vì vậy hệ thống không dự đoán xác suất có khách thuê. Thao tác áp dụng giá cần xác nhận và chỉ cập nhật giá cơ bản cho hợp đồng mới; không sửa hợp đồng hoặc hóa đơn đã lập.
- Lịch sử giá ghi lại các lần đổi giá cơ bản thủ công và các lần áp dụng đề xuất đã xác nhận; giá khởi tạo khi tạo phòng không được ghi như một lần thay đổi.
- API nằm dưới `/api/room-pricing`; các route yêu cầu JWT và giới hạn dữ liệu theo chủ trọ đăng nhập.
- Các route chính: `POST /rooms/:room_id/analyze`, `POST /rooms/analyze-many` (JSON `{"roomIds":[...]}`, tối đa 50 phòng), `GET /rooms/:room_id/history`, `GET /rooms/:room_id/price-changes`, `GET /model-info`, và `POST /recommendations/:id/apply` (JSON `{"confirm":true}`).
- Các bảng lịch sử giá và đề xuất giá được tạo trong `migrations/database.sql` cho CSDL mới.

## Hướng dẫn sử dụng các tính năng mới

### Chuẩn bị CSDL mới

Làm theo các lệnh sao lưu, tạo CSDL và nạp `migrations/database.sql` trong
[`migrations/README.md`](migrations/README.md). Script này không dùng để nâng cấp CSDL hiện có;
hãy sao lưu và chuẩn bị migration riêng trước khi cập nhật production.

### Thêm dịch vụ và tính phí trên hợp đồng

1. Đăng nhập tài khoản quản lý và mở `http://localhost:3000/room-services`.
2. Trong **Danh mục dịch vụ**, chọn **Thêm dịch vụ**; nhập tên, đơn vị, đơn giá và cách tính: cố định hàng tháng, theo số lượng hoặc theo chỉ số.
3. Mở `http://localhost:3000/contracts` để tạo hoặc sửa hợp đồng. Chọn dịch vụ cần gắn với hợp đồng, kiểm tra đơn giá thỏa thuận và số lượng mặc định nếu có, rồi lưu.
4. Ghi nhận chỉ số/số lượng dịch vụ theo kỳ trước khi lập hóa đơn nếu dịch vụ yêu cầu dữ liệu sử dụng. Hóa đơn tính theo dịch vụ và đơn giá đã lưu trên hợp đồng.
5. Dịch vụ đã gắn với hợp đồng hoặc có dữ liệu sử dụng không thể xóa vĩnh viễn; hãy ngừng dịch vụ nếu không muốn dùng cho hợp đồng mới.

### In phiếu thu hóa đơn

1. Mở `http://localhost:3000/invoices`, chọn hóa đơn cần xem.
2. Dùng nút tải/in PDF trên thẻ hóa đơn hoặc trong chi tiết hóa đơn. Phiếu được trình bày khổ A4 ngang, có thông tin phòng/khách thuê, chi tiết khoản thu, công nợ và khu vực ký nhận.

### Phân tích giá một hoặc nhiều phòng

1. Mở `http://localhost:3000/rooms` và chọn phân tích giá trên thẻ phòng để xem một phòng.
2. Hoặc chọn **AI phân tích nhiều phòng**, đánh dấu các phòng muốn phân tích rồi bấm **Phân tích**. Có thể chọn tối đa 50 phòng mỗi lượt; chức năng không tự áp dụng giá.
3. Kết quả cho biết số phòng so sánh, giá tham chiếu và hành động đề xuất. Mặc định cần ít nhất 3 phòng so sánh; nếu chưa đủ, kiểm tra địa chỉ, loại phòng, kích thước và dữ liệu hợp đồng/hóa đơn.
4. Chỉ áp dụng đề xuất từ màn hình phân tích của từng phòng sau khi xem lại và xác nhận. Thao tác chỉ đổi giá cơ bản cho hợp đồng mới, không thay đổi hợp đồng hoặc hóa đơn hiện có.

Đề xuất giá là thống kê dữ liệu nội bộ, không cần API ChatGPT/Gemini. Hai biến `PRICE_RECOMMENDATION_MIN_COMPARABLES` và `PRICE_RECOMMENDATION_HOLD_THRESHOLD_PERCENT` là tùy chọn; mặc định lần lượt là `3` và `5`.

### Xóa phòng

Tại `http://localhost:3000/rooms`, dùng thao tác xóa trên thẻ phòng. Phòng được xóa mềm để giữ lịch sử liên quan; backend vẫn từ chối thao tác nếu phòng không thỏa điều kiện xóa.
