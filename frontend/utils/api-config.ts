// Địa chỉ backend Rust (axum). Cấu hình qua NEXT_PUBLIC_API_URL, không có dấu "/" cuối và không có "/api".
export const API_ORIGIN = (process.env.NEXT_PUBLIC_API_URL || "http://localhost:8080").replace(/\/+$/, "");
