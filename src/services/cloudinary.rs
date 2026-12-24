//! Tải ảnh lên / xóa ảnh trên Cloudinary bằng Upload API có chữ ký.
//!
//! `api_secret` chỉ nằm ở backend; frontend gửi file cho backend, backend kiểm tra
//! định dạng, kích thước rồi mới chuyển tiếp sang Cloudinary.
//! Tài liệu: https://cloudinary.com/documentation/upload_images#generating_authentication_signatures

use std::time::{SystemTime, UNIX_EPOCH};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use serde::Deserialize;
use sha1::{Digest, Sha1};

use crate::config::CloudinaryConfig;

/// Ảnh đã lưu trên Cloudinary.
#[derive(Debug, Clone)]
pub struct UploadedImage {
    pub secure_url: String,
    pub public_id: String,
}

#[derive(Deserialize)]
struct UploadResponse {
    secure_url: Option<String>,
    public_id: Option<String>,
    error: Option<ErrorBody>,
}

#[derive(Deserialize)]
struct DestroyResponse {
    result: Option<String>,
    error: Option<ErrorBody>,
}

#[derive(Deserialize)]
struct ErrorBody {
    message: String,
}

/// Chữ ký Cloudinary: sắp xếp tham số theo tên, nối `k=v` bằng `&`, thêm `api_secret`, băm SHA-1.
fn sign(params: &[(&str, &str)], api_secret: &str) -> String {
    let mut sorted: Vec<_> = params.iter().filter(|(_, v)| !v.is_empty()).collect();
    sorted.sort_by(|a, b| a.0.cmp(b.0));
    let to_sign = sorted
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&");
    let mut hasher = Sha1::new();
    hasher.update(to_sign.as_bytes());
    hasher.update(api_secret.as_bytes());
    format!("{:x}", hasher.finalize())
}

fn form_body(fields: &[(&str, &str)]) -> String {
    fields
        .iter()
        .map(|(k, v)| format!("{}={}", urlencoding::encode(k), urlencoding::encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn timestamp() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
        .to_string()
}

fn api_url(cfg: &CloudinaryConfig, action: &str) -> String {
    format!(
        "https://api.cloudinary.com/v1_1/{}/image/{action}",
        urlencoding::encode(&cfg.cloud_name)
    )
}

/// Tải ảnh lên thư mục `folder` (Cloudinary tự sinh `public_id` ngẫu nhiên, không đoán được).
pub async fn upload_image(
    http: &reqwest::Client,
    cfg: &CloudinaryConfig,
    bytes: &[u8],
    mime: &str,
    folder: &str,
) -> Result<UploadedImage, String> {
    let ts = timestamp();
    let signature = sign(&[("folder", folder), ("timestamp", &ts)], &cfg.api_secret);
    let data_uri = format!("data:{mime};base64,{}", BASE64.encode(bytes));
    let body = form_body(&[
        ("file", &data_uri),
        ("api_key", &cfg.api_key),
        ("timestamp", &ts),
        ("folder", folder),
        ("signature", &signature),
    ]);

    let response = http
        .post(api_url(cfg, "upload"))
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(body)
        .send()
        .await
        .map_err(|e| format!("Không kết nối được Cloudinary: {e}"))?;
    let status = response.status();
    let parsed: UploadResponse = response
        .json()
        .await
        .map_err(|e| format!("Phản hồi Cloudinary không hợp lệ (HTTP {status}): {e}"))?;
    if let Some(err) = parsed.error {
        return Err(format!("Cloudinary từ chối ảnh: {}", err.message));
    }
    match (parsed.secure_url, parsed.public_id) {
        (Some(secure_url), Some(public_id)) if status.is_success() => Ok(UploadedImage {
            secure_url,
            public_id,
        }),
        _ => Err(format!("Cloudinary không trả về URL ảnh (HTTP {status})")),
    }
}

/// Xóa ảnh theo `public_id`. Ảnh không còn trên Cloudinary ("not found") vẫn coi là thành công.
pub async fn destroy_image(
    http: &reqwest::Client,
    cfg: &CloudinaryConfig,
    public_id: &str,
) -> Result<(), String> {
    let ts = timestamp();
    let signature = sign(
        &[("public_id", public_id), ("timestamp", &ts)],
        &cfg.api_secret,
    );
    let body = form_body(&[
        ("public_id", public_id),
        ("api_key", &cfg.api_key),
        ("timestamp", &ts),
        ("signature", &signature),
    ]);
    let response = http
        .post(api_url(cfg, "destroy"))
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(body)
        .send()
        .await
        .map_err(|e| format!("Không kết nối được Cloudinary: {e}"))?;
    let status = response.status();
    let parsed: DestroyResponse = response
        .json()
        .await
        .map_err(|e| format!("Phản hồi Cloudinary không hợp lệ (HTTP {status}): {e}"))?;
    if let Some(err) = parsed.error {
        return Err(format!("Cloudinary không xóa được ảnh: {}", err.message));
    }
    match parsed.result.as_deref() {
        Some("ok") | Some("not found") => Ok(()),
        other => Err(format!(
            "Cloudinary không xóa được ảnh: {}",
            other.unwrap_or("không rõ lý do")
        )),
    }
}

/// Nhận diện ảnh theo magic bytes (không tin `Content-Type` do trình duyệt gửi).
pub fn detect_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Hai ví dụ lấy từ https://cloudinary.com/documentation/authentication_signatures
    // (api_secret = "abcd").
    #[test]
    fn signature_matches_cloudinary_minimal_example() {
        assert_eq!(
            sign(&[("timestamp", "1315060510")], "abcd"),
            "a21ad0f63beb4de2e5575204b79ab90bffb02c10"
        );
    }

    #[test]
    fn signature_matches_cloudinary_example_with_params() {
        // Tham số truyền lộn thứ tự để kiểm tra luôn bước sắp xếp theo tên.
        let sig = sign(
            &[
                ("timestamp", "1315060510"),
                ("public_id", "sample_image"),
                ("eager", "w_400,h_300,c_pad|w_260,h_200,c_crop"),
            ],
            "abcd",
        );
        assert_eq!(sig, "bfd09f95f331f558cbd1320e67aa8d488770583e");
    }

    #[test]
    fn signature_skips_empty_params() {
        assert_eq!(
            sign(&[("folder", ""), ("timestamp", "1")], "s"),
            sign(&[("timestamp", "1")], "s")
        );
    }

    #[test]
    fn detects_common_image_formats() {
        assert_eq!(
            detect_image_mime(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some("image/jpeg")
        );
        assert_eq!(
            detect_image_mime(b"\x89PNG\r\n\x1a\n...."),
            Some("image/png")
        );
        assert_eq!(
            detect_image_mime(b"RIFF\0\0\0\0WEBPVP8 "),
            Some("image/webp")
        );
        assert_eq!(detect_image_mime(b"<svg></svg>"), None);
        assert_eq!(detect_image_mime(b"%PDF-1.7"), None);
    }
}
