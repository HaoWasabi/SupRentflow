//! Mỗi module tương ứng một module Maven của bản Java.

pub mod ai_gia; // Gợi ý giá bằng AI
pub mod ai_thi_truong; // Ước lượng giá thị trường (Random Forest)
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
pub mod su_dung_dich_vu; // QuanLyHopDongDichVu
pub mod tai_khoan; // QuanLyTaiKhoan
pub mod voice; // ChamSocKhachHang
