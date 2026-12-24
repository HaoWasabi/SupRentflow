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
2. Database mặc định trong `migrations/schema.sql` và Docker Compose là `so_tro_online`.
   Chỉ chạy schema khi tạo database mới; không chạy migration nếu chưa xác định đúng phiên bản
   database hiện có và đã sao lưu.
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

## Nâng cấp danh mục dịch vụ

- CSDL mới: chạy `migrations/schema.sql`.
- CSDL hiện có đang dùng bảng giá dịch vụ cũ: dừng backend và tạo bản sao lưu đầy đủ trước khi thực hiện. Chạy `migrations/upgrade_service_catalog.sql` đúng một lần trên database `so_tro_online` sau khi đã kiểm tra các điều kiện preflight trong đầu file.
- Migration giữ lại bảng giá cũ dưới tên `dich_vu_legacy`, giữ các cột dịch vụ cũ trên hợp đồng/chỉ số để tương thích và tạo bản ghi dịch vụ/giá thỏa thuận cho dữ liệu hiện có. MySQL tự commit DDL; không có rollback an toàn bằng cách chạy ngược script. Nếu cần phục hồi, khôi phục toàn bộ backup trước khi chạy backend phiên bản mới.
- Không chạy `schema.sql` lên CSDL đang sử dụng hoặc chạy migration trên môi trường thật khi chưa được phê duyệt. Xác nhận database/backup, kiểm tra truy vấn preflight, chạy migration trên bản sao thử nghiệm và đối chiếu số hợp đồng, chỉ số, hóa đơn trước khi triển khai.
## Phân quyền

- Công khai: `/api/auth/**`, `/api/chatbot/**`, `/oauth2/**`, `/login/oauth2/**`.
- Các route `/api/**` khác cần header `Authorization: Bearer <accessToken>`. Thiếu hoặc sai token trả về
  HTTP 401 `{"success":false,"status":401,"message":"Unauthorized - JWT token required",...}`.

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
- CSDL mới: các bảng lịch sử có trong `migrations/schema.sql`. CSDL hiện có: sao lưu trước, sau đó chạy `migrations/upgrade_room_price_recommendations.sql` đúng một lần. Không chạy migration tự động từ ứng dụng.

## Hướng dẫn sử dụng các tính năng mới

### Chuẩn bị database hiện có

1. Dừng backend và sao lưu đầy đủ database trước khi thay đổi schema.
2. Nếu database đang dùng bảng dịch vụ cũ, làm theo các bước kiểm tra và chạy `migrations/upgrade_service_catalog.sql` trong mục **Nâng cấp danh mục dịch vụ** ở trên.
3. Để dùng chức năng đề xuất giá, chạy `migrations/upgrade_room_price_recommendations.sql` sau khi đã sao lưu.
4. Nếu `tai_khoan.ma_tai_khoan` trên database cũ chưa có `AUTO_INCREMENT`, xác minh schema rồi chạy `migrations/upgrade_so_tro_online_account_id.sql`.
5. Không chạy `migrations/schema.sql` lên database đang sử dụng. Khởi động lại backend sau khi migration cần thiết hoàn tất.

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
