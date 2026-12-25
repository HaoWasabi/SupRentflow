//! RBAC động theo workspace.
//!
//! - [`catalog`]: danh mục quyền + vai trò mẫu do backend định nghĩa.
//! - [`policy`]: bảng route -> quyền, mặc định từ chối.
//! - [`guard`]: quy tắc chống nâng quyền (thuần logic).
//! - [`store`]: nạp ngữ cảnh thành viên / tạo workspace / đồng bộ danh mục.
//! - [`audit`]: nhật ký kiểm toán.

pub mod audit;
pub mod catalog;
pub mod guard;
pub mod policy;
pub mod store;
