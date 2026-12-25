//! Mỗi module tương ứng một module Maven của bản Java.

pub mod chatbot; // ChatbotAI
pub mod dich_vu; // QuanLyDichVuPhong
pub mod doc_dong_ho; // QuanLyHopDongDichVu (đọc đồng hồ bằng Gemini)
pub mod hoa_don; // QuanLyHoaDon
pub mod hop_dong_khach_thue; // QuanLyHopDongKhachThue
pub mod hop_dong_phong; // QuanLyHopDongPhong
pub mod khach_thue; // QuanLyKhachThue
pub mod oauth; // QuanLyTaiKhoan (Google OAuth2)
pub mod phieu_thu; // QuanLyPhieuThu
pub mod phong; // QuanLyPhong
pub mod phong_hinh_anh; // Hình ảnh phòng (Cloudinary)
pub mod room_pricing;
pub mod su_dung_dich_vu; // QuanLyHopDongDichVu
pub mod tai_khoan; // QuanLyTaiKhoan
pub mod tien_nghi; // Danh mục tiện nghi phòng
pub mod voice; // ChamSocKhachHang
pub mod workspace; // Quản trị workspace: thành viên, vai trò, lời mời, kiểm toán
