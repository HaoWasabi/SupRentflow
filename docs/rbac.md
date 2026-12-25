# Phân quyền động theo workspace (RBAC)

Tài liệu này mô tả mô hình dữ liệu, ma trận quyền, API quản trị và cách triển khai an toàn.
Mã nguồn chính: `src/rbac/` (catalog, policy, guard, store, audit), `src/auth.rs` (middleware),
`src/modules/workspace.rs` (API quản trị), migration `migrations/v4_workspace_rbac.sql`.

## 1. Khái niệm và ba loại id

| Tên | Ý nghĩa | Nguồn |
|---|---|---|
| `actor_id` | Tài khoản đang thao tác (`tai_khoan.ma_tai_khoan`) | JWT -> tra CSDL |
| `workspace_id` | Workspace của actor (`khong_gian_lam_viec.ma_khong_gian`) | bảng thành viên |
| `legacy_owner_id` | Giá trị `ma_quan_ly` / `ma_nguoi_quan_ly` của dữ liệu nghiệp vụ cũ (`khong_gian_lam_viec.ma_chu_so_huu_cu`) | bảng workspace |

- Mọi truy vấn nghiệp vụ hiện có lọc bằng `AuthUser.legacy_owner_id`, không dùng `actor_id`.
  Nhân viên thao tác trên dữ liệu của chủ trọ nhưng không bao giờ "trở thành" chủ trọ.
- Cả ba giá trị suy ra từ CSDL theo email trong JWT. Server bỏ qua `workspaceId`, `ownerId`,
  `maQuanLy`, `roleId`, `permissions` do client gửi khi xác định phạm vi.
- Mỗi tài khoản thuộc tối đa một workspace (`UK_thanh_vien_tai_khoan`), nên không có tham số
  "chọn workspace" và không thể tự chuyển workspace.
- Từ V5 (`migrations/v5_multi_account_email.sql`) một email có thể có nhiều tài khoản: tối đa một
  tài khoản Chủ trọ (đăng ký / Google) và mỗi workspace tối đa một tài khoản Nhân viên (nhận lời mời).
  JWT mang thêm `aid` (mã tài khoản); token cũ chỉ có email chỉ hợp lệ khi email có đúng một tài khoản.
- `POST /api/auth/login` nhận `loginType`: `owner` (email + mật khẩu) hoặc `staff`
  (email + mật khẩu + `ownerEmail` = email Chủ trọ hiện tại của workspace). Bỏ trống `loginType`:
  thử mọi tài khoản của email (client cũ). Khôi phục mật khẩu qua email đặt lại mật khẩu cho mọi
  tài khoản của email đó.
- `legacy_owner_id` không đổi kể cả khi chuyển quyền sở hữu; chỉ `ma_chu_so_huu` đổi.

## 2. Luồng kiểm tra mỗi request

`require_auth` (`src/auth.rs`) chạy cho mọi route không nằm trong allowlist public:

1. JWT access token hợp lệ, tài khoản `hoatDong` -> nếu không: **401**.
2. Là thành viên `hoatDong` của workspace `hoatDong` và có vai trò -> nếu không: **403** `NO_WORKSPACE_ACCESS`.
3. Tra `rbac::policy::ROUTES` theo (method, route đã khớp). Không có trong bảng -> **403** `ROUTE_NOT_MAPPED`
   (mặc định từ chối, kể cả với chủ sở hữu). Thiếu quyền -> **403** `FORBIDDEN`.
4. Handler lọc dữ liệu bằng `legacy_owner_id`. Tài nguyên không tồn tại và tài nguyên của workspace khác
   đều trả **404** với cùng thông điệp (`src/access.rs`).

Quyền được nạp từ CSDL ở **mỗi request**, không cache và không nằm trong JWT. Đổi vai trò, sửa quyền,
khóa thành viên có hiệu lực ngay ở request kế tiếp. JWT chỉ chứa email (`sub`), `iat`, `exp`.
Đăng nhập và làm mới token cũng bị từ chối khi thành viên bị khóa.

Tác vụ nền (`services/scheduler.rs`) chạy với quyền hệ thống trên mọi workspace; các endpoint thủ công
tương ứng (`update-expired`, `sync-room-status`) chỉ tác động lên workspace của người gọi.

## 3. Mô hình dữ liệu (migration V4)

| Bảng | Vai trò |
|---|---|
| `khong_gian_lam_viec` | Workspace. `ma_chu_so_huu_cu` (UNIQUE, bất biến) = legacy owner; `ma_chu_so_huu` = chủ hiện tại |
| `thanh_vien_khong_gian` | Thành viên, `trang_thai` `hoatDong` / `biKhoa`, người mời |
| `vai_tro` | Vai trò theo workspace: `OWNER` (đúng 1/workspace, ràng buộc `UK_vai_tro_owner`), `MAU` (mẫu), `TUY_CHINH` |
| `quyen` | Danh mục quyền, đồng bộ từ `src/rbac/catalog.rs` khi khởi động |
| `vai_tro_quyen` | Quyền của vai trò (OWNER không có dòng: luôn có toàn bộ danh mục) |
| `thanh_vien_vai_tro` | 1 vai trò / thành viên; FK ghép `(ma_thanh_vien, ma_khong_gian)` và `(ma_vai_tro, ma_khong_gian)` bắt buộc cùng workspace |
| `loi_moi_khong_gian` | Lời mời: chỉ lưu SHA-256 của token, hết hạn 72 giờ, dùng một lần |
| `nhat_ky_kiem_toan` | Nhật ký kiểm toán chỉ thêm; không chứa token/mật khẩu |

Không bảng cũ nào bị sửa cột hay khóa. Các cột `ma_quan_ly` / `ma_nguoi_quan_ly` giữ nguyên.

## 4. Danh mục quyền và vai trò mẫu

Danh mục (40 quyền, không wildcard) định nghĩa ở `src/rbac/catalog.rs`. Vai trò tùy chỉnh chỉ được
tổ hợp từ danh mục; mã lạ hoặc `*` bị từ chối 400.

✔ = có quyền. Owner luôn có toàn bộ danh mục và không sửa được.

| Quyền | Owner | Quản lý vận hành | Kế toán / Thu ngân | Lễ tân | Chỉ xem |
|---|:-:|:-:|:-:|:-:|:-:|
| rooms.read | ✔ | ✔ | ✔ | ✔ | ✔ |
| rooms.create / update / archive | ✔ | ✔ | | | |
| tenants.read | ✔ | ✔ | ✔ | ✔ | ✔ |
| tenants.create / update | ✔ | ✔ | | ✔ | |
| tenants.archive | ✔ | ✔ | | | |
| contracts.read | ✔ | ✔ | ✔ | ✔ | ✔ |
| contracts.create / update / terminate | ✔ | ✔ | | | |
| services.read | ✔ | ✔ | ✔ | ✔ | ✔ |
| services.manage | ✔ | ✔ | | | |
| usage.read | ✔ | ✔ | ✔ | ✔ | ✔ |
| usage.create | ✔ | ✔ | | ✔ | |
| usage.update | ✔ | ✔ | | | |
| invoices.read | ✔ | ✔ | ✔ | | ✔ |
| invoices.create / update | ✔ | ✔ | ✔ | | |
| invoices.void | ✔ | | ✔ | | |
| receipts.read | ✔ | ✔ | ✔ | | ✔ |
| receipts.create / update / reconcile | ✔ | | ✔ | | |
| reports.operations.read | ✔ | ✔ | | | ✔ |
| reports.financial.read | ✔ | | ✔ | | |
| reports.export | ✔ | | ✔ | | |
| pricing.read | ✔ | ✔ | | | ✔ |
| pricing.analyze | ✔ | ✔ | | | |
| pricing.apply | ✔ | | | | |
| workspace.members.* / workspace.roles.* | ✔ | | | | |
| audit.read | ✔ | | | | |

Vai trò mẫu chỉ là điểm khởi đầu: chủ workspace sửa/xóa được vai trò mẫu và tạo vai trò mới.
Không vai trò mẫu nào có quyền quản lý thành viên/vai trò, nhật ký kiểm toán, `pricing.apply`.

## 5. Ma trận route -> quyền -> phạm vi dữ liệu

Nguồn chuẩn là `src/rbac/policy.rs` (test `routing_every_policy_entry_is_a_real_protected_route`
bảo đảm mọi mục khớp một route thật). Cột phạm vi: **WS** = lọc theo `legacy_owner_id` của workspace người gọi
(trực tiếp hoặc qua `access::own_*`); id trên path/body của workspace khác trả 404.

### Public (allowlist, không cần token)

`GET /`, `POST /api/auth/login`, `POST /api/auth/register`, `POST /api/auth/refresh`,
`POST /api/auth/request-password-reset`, `GET /api/auth/validate-reset-token`,
`POST /api/auth/reset-password-with-token`, `POST /api/auth/invitation-preview`,
`POST /api/auth/accept-invitation`, `GET /oauth2/authorization/google`, `GET /login/oauth2/code/google`.

### Protected

| Nhóm route | Quyền | Phạm vi |
|---|---|---|
| `GET /api/rooms/{all,all/paged,active,active/paged,active/:id,search,search/paged,:id}`, `GET /api/rooms/amenities`, `GET /api/rooms/:id/images` | rooms.read | WS (tiện nghi: WS + mặc định hệ thống) |
| `GET /api/rooms/export` | rooms.read + reports.export | WS, ghi nhật ký `export.rooms` |
| `POST /api/rooms`, `POST /api/rooms/import` | rooms.create | Phòng luôn gán `legacy_owner_id`, bỏ qua `maQuanLy` trong body/file |
| `PUT /api/rooms/:id`, ảnh, tiện nghi (`POST/DELETE amenities`, `POST/DELETE/PUT images`) | rooms.update | WS; `UPDATE` không còn ghi đè `ma_quan_ly` |
| `DELETE /api/rooms/:id` | rooms.archive | WS, ghi nhật ký |
| `GET /api/rooms/:id/tenants` | rooms.read + tenants.read | WS |
| `POST /api/rooms/:id/tenants/:tenant_id` | contracts.create | WS (phòng và khách) |
| `DELETE /api/rooms/:id/tenants/:tenant_id` | contracts.terminate | WS (phòng và khách), ghi nhật ký |
| `GET /api/service`, `GET /api/service/:id` | services.read | WS |
| `POST/PUT/DELETE /api/service...`, `/activate`, `/permanent` | services.manage | WS; xóa vĩnh viễn ghi nhật ký |
| `GET /api/tenants`, `/deleted`, `/:id` | tenants.read | WS; `managerId` trên query bị ghi đè |
| `POST /api/tenants/create` | tenants.create | Gán `legacy_owner_id`; kiểm tra trùng CCCD chỉ trong WS |
| `PUT /api/tenants/:id` | tenants.update | WS |
| `DELETE /api/tenants/:id`, `PUT /api/tenants/:id/restore` | tenants.archive | WS, xóa có nhật ký |
| `GET /api/hop-dong-phong/{active/paged,all-active,:id,:id/print,:id/professional-docx}` | contracts.read | WS |
| `GET /api/hop-dong-phong/no-invoice`, `/:id/debts`, `/:id/deposit-refund` | contracts.read + invoices.read | WS |
| `GET /api/hop-dong-phong/room-status-summary` | reports.operations.read | WS |
| `GET .../available-tenants`, `.../room/:room_id/tenants`, `.../tenants/:tenant_id/active-contracts`, `.../:id/tenants`, `.../:id/services` | tenants.read / contracts.read (+ services.read) | WS |
| `POST /api/hop-dong-phong` | contracts.create | WS (phòng, khách, dịch vụ) |
| `PUT /api/hop-dong-phong/:id`, `POST .../:id/tenants/:tenant_id` | contracts.update | WS |
| `DELETE /api/hop-dong-phong/:id` | contracts.terminate | WS, nhật ký `contract.terminate` |
| `DELETE /api/hop-dong-phong/:id/tenants/:tenant_id` | contracts.update + contracts.terminate | WS (có thể tự chấm dứt hợp đồng) |
| `DELETE /api/hop-dong-phong/:id/liquidate` | contracts.terminate + receipts.reconcile | WS, tạo phiếu cấn trừ, nhật ký |
| `POST /api/hop-dong-phong/update-expired` | contracts.terminate | Chỉ WS người gọi |
| `POST /api/hop-dong-phong/sync-room-status` | rooms.update | Chỉ WS người gọi |
| `/api/hop-dong-khach-thue/*` (đọc) | contracts.read + tenants.read | WS |
| `/api/hop-dong-khach-thue/*` (thêm/đổi khách đại diện) | contracts.update | WS |
| `DELETE /api/hop-dong-khach-thue/contract/:c/tenants/:t` | contracts.update + contracts.terminate | WS |
| `GET /api/service-using/{all,active,room/:ma_phong,:id,manager/:ma_quan_ly}` | usage.read | WS; `manager/:x` khác `legacy_owner_id` -> 403 |
| `POST /api/service-using`, `POST /api/read-{water,electric}-watch` | usage.create | WS (đọc đồng hồ gọi Gemini) |
| `PUT/DELETE /api/service-using/:id` | usage.update | WS |
| `GET /api/invoice/{all,active,active/:id,contract/:id,date,print/:id,:id}` | invoices.read | WS |
| `POST /api/invoice` | invoices.create | WS (hợp đồng) |
| `DELETE /api/invoice/:id` | invoices.void | WS, nhật ký `invoice.void` |
| `GET /api/receipt/{all,active,invoice/:id,print/:id,:id}` | receipts.read | WS |
| `GET /api/receipt/guest/:id` | receipts.read + tenants.read | WS |
| `POST /api/receipt`, `POST /api/receipt/debt-collection` | receipts.create | WS; thu nợ ghi nhật ký |
| `PUT /api/receipt/:id` | receipts.update | WS |
| `DELETE /api/receipt/:id` | receipts.reconcile | WS, nhật ký `receipt.cancel` |
| `GET /api/room-pricing/{model-info,rooms/:id/history,rooms/:id/price-changes}` | pricing.read | WS |
| `POST /api/room-pricing/rooms/:id/analyze`, `rooms/analyze-many` | pricing.analyze | WS (mọi id trong body) |
| `POST /api/room-pricing/recommendations/:id/apply` | pricing.apply | WS, nhật ký `pricing.apply` |
| `/api/v1/voice/*` (Twilio, có phí) | Chỉ Owner | — |
| `/api/chatbot/*` (OpenAI, có phí; trước đây public) | Đã đăng nhập | — |
| `GET /api/auth/{me,user-info}`, `PUT /api/auth/{update-user-information,change-password}` | Đã đăng nhập | Chỉ tài khoản của chính mình |
| `GET /api/workspace/me` | Đã đăng nhập | WS |
| Quản trị workspace | xem mục 6 | WS |

## 6. API quản trị workspace

Tất cả dưới `/api/workspace`, body/response dạng `{"message","data"}`. Lỗi: 400 dữ liệu sai,
403 thiếu quyền / vi phạm quy tắc nâng quyền, 404 không thuộc workspace, 409 xung đột.

| Method + path | Quyền | Mô tả |
|---|---|---|
| `GET /me` | đăng nhập | Workspace, vai trò, danh sách quyền hiện tại (frontend dùng để ẩn/hiện) |
| `GET /permissions` | workspace.roles.read | Danh mục quyền |
| `GET /roles`, `GET /roles/:id` | workspace.roles.read | Vai trò + quyền + số thành viên |
| `POST /roles` `{name, description?, permissions[]}` | workspace.roles.create | Tạo vai trò tùy chỉnh |
| `PUT /roles/:id` `{name?, description?, permissions?}` | workspace.roles.update | Sửa (không áp dụng cho Owner) |
| `DELETE /roles/:id` | workspace.roles.delete | Xóa khi không còn thành viên / lời mời chờ |
| `GET /members` | workspace.members.read | Danh sách thành viên |
| `PUT /members/:id/role` `{roleId}` | workspace.members.role.assign | Gán vai trò |
| `POST /members/:id/deactivate`, `/activate` | workspace.members.deactivate | Khóa / mở khóa |
| `GET /invitations` | workspace.members.read | Lời mời (không bao giờ trả token/băm) |
| `POST /invitations` `{email, roleId}` | workspace.members.invite | Tạo lời mời; trả `inviteUrl` một lần, gửi email nếu có SMTP |
| `DELETE /invitations/:id` | workspace.members.invite | Thu hồi lời mời đang chờ |
| `POST /ownership/transfer` `{targetMemberId, previousOwnerRoleId, password}` | chỉ Owner | Chuyển quyền sở hữu, xác nhận mật khẩu |
| `GET /audit?page&size&action` | audit.read | Nhật ký của workspace |

Public: `POST /api/auth/invitation-preview {token}` và `POST /api/auth/accept-invitation
{token, matKhau, hoTen?, dienThoai?}`. Workspace, vai trò và email lấy hoàn toàn từ bản ghi lời mời;
mọi trường khác trong body bị bỏ qua. Lời mời chỉ tạo tài khoản mới (email đã có tài khoản -> 409),
vì mỗi tài khoản chỉ thuộc một workspace.

### Quy tắc chống nâng quyền (`src/rbac/guard.rs`)

- Người không phải Owner chỉ cấp được quyền mà chính họ có (tạo/sửa vai trò, mời, gán vai trò).
- Không sửa/xóa/khóa/hạ vai trò của người có quyền vượt quá mình.
- Không ai (kể cả Owner) gán vai trò Owner, mời vào vai trò Owner, sửa hay xóa vai trò Owner.
- Không tự đổi vai trò, không tự khóa mình, không khóa hay đổi vai trò Chủ sở hữu.
- Chuyển quyền sở hữu là luồng riêng: chỉ Owner, nhập lại mật khẩu, khóa dòng workspace, ghi nhật ký.

### Nhật ký kiểm toán

Ghi trong cùng transaction với thao tác quản trị: `role.create|update|delete`, `member.invite`,
`member.invite_revoke`, `member.invite_accept`, `member.role_assign`, `member.deactivate|activate`,
`ownership.transfer`. Ghi sau khi thao tác nghiệp vụ thành công: `invoice.void`, `receipt.cancel`,
`receipt.debt_collection`, `contract.terminate`, `contract.liquidate`, `room.archive`, `tenant.archive`,
`service.delete_permanent`, `pricing.apply`, `export.rooms`. `rbac::audit::sanitize` loại các khóa
`token`, `password`, `mat_khau`, `secret`, `authorization`, `token_hash`.

## 7. Frontend

- `zustand/permission-store.ts` tải `GET /api/workspace/me`, tải lại khi đổi trang / quay lại tab (tối đa 30 giây).
- `components/can.tsx` và `useCan()` ẩn chức năng; thanh điều hướng ẩn mục không có quyền.
- Trang `/workspace`: thành viên, vai trò (chỉ chọn được quyền mình có), lời mời, nhật ký, chuyển quyền sở hữu.
- Trang `/accept-invitation#token=...`: token nằm trong URL fragment nên không bị gửi lên máy chủ web.
- Ẩn nút chỉ để dễ dùng. Backend kiểm tra lại mọi request.

## 8. Triển khai an toàn

1. Sao lưu: `mysqldump -u root -p <db> > backup_before_v4.sql`.
2. Chạy thử trên bản sao: tạo CSDL `<db>_test`, nạp backup, chạy migration, chạy
   `RBAC_TEST_DATABASE_URL=... cargo test rbac_tests -- --include-ignored` (CSDL test riêng) và kiểm tra các câu
   truy vấn cuối file migration.
3. Dừng backend cũ (hoặc chấp nhận: tài khoản đăng ký trong lúc chuyển sẽ được `bootstrap` tạo workspace khi khởi động).
4. `mysql -u root -p <db> < migrations/v4_workspace_rbac.sql` (chạy lại được, không ghi đè dữ liệu).
5. Khởi động backend mới. Khi khởi động, backend kiểm tra bảng V4 tồn tại (thiếu thì dừng với thông báo rõ),
   đồng bộ danh mục `quyen`, và tạo workspace cho tài khoản còn thiếu.
6. Kiểm tra: mỗi chủ trọ đăng nhập thấy đúng dữ liệu cũ; `GET /api/workspace/me` trả `isOwner: true`.

Hoàn tác: dừng backend mới, chạy lại backend cũ. Bảng V4 không ảnh hưởng backend cũ (backend cũ không đọc chúng).
Nếu muốn gỡ hẳn, `DROP TABLE` 8 bảng V4 theo thứ tự trong đầu `migrations/database.sql`.

Thay đổi hành vi cần biết khi nâng cấp:
- `/api/chatbot/*` nay yêu cầu đăng nhập; `/api/v1/voice/*` chỉ dành cho Owner.
- `update-expired` / `sync-room-status` gọi từ API chỉ tác động workspace của người gọi.
- Trùng CCCD khách thuê chỉ kiểm tra trong cùng workspace (trước đây kiểm tra toàn hệ thống và làm lộ thông tin).

## 9. Thêm route mới

1. Đăng ký route trong module.
2. Thêm dòng vào `src/rbac/policy.rs::ROUTES` (nếu quên, route bị chặn 403 `ROUTE_NOT_MAPPED`).
3. Trong handler, lọc dữ liệu bằng `user.legacy_owner_id` hoặc `access::own_*`; không đọc owner/workspace từ request.
4. Nếu cần quyền mới: thêm vào `catalog.rs` và `v4_workspace_rbac.sql` (hoặc migration mới); test
   `migration_matches_catalog` báo lệch.
