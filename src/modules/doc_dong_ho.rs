//! Đọc chỉ số đồng hồ điện / nước từ ảnh bằng Gemini (`/api/read-water-watch`, `/api/read-electric-watch`).
//!
//! Chuyển từ `ReadWatchController`, `AskGemini`, `MeterReadOptions`.

use std::time::Duration;

use axum::{
    extract::{Multipart, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Router,
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use rand::Rng;
use serde_json::{json, Value};

use crate::state::AppState;

const MODEL: &str = "gemini-2.5-flash";
const MAX_FILE_BYTES: usize = 20 * 1024 * 1024;
const MAX_RETRIES: u32 = 6;
const INITIAL_RETRY_DELAY_MS: u64 = 5_000;
const MAX_BACKOFF_MS: u64 = 60_000;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/read-water-watch", post(read_water))
        .route("/api/read-electric-watch", post(read_electric))
}

struct MeterReadOptions {
    meter_type: &'static str,
    language: String,
    confidence_threshold: f64,
    include_notes: bool,
    image_description: String,
}

struct Upload {
    bytes: Vec<u8>,
    content_type: Option<String>,
}

fn json_response(status: StatusCode, body: String) -> Response {
    (status, [(header::CONTENT_TYPE, "application/json")], body).into_response()
}

async fn read_water(State(s): State<AppState>, multipart: Multipart) -> Response {
    handle(s, multipart, "water").await
}

async fn read_electric(State(s): State<AppState>, multipart: Multipart) -> Response {
    handle(s, multipart, "electricity").await
}

async fn handle(state: AppState, mut multipart: Multipart, meter_type: &'static str) -> Response {
    let mut upload: Option<Upload> = None;
    let mut opts = MeterReadOptions {
        meter_type,
        language: "vi".into(),
        confidence_threshold: 0.5,
        include_notes: true,
        image_description: String::new(),
    };

    loop {
        let field = match multipart.next_field().await {
            Ok(Some(f)) => f,
            Ok(None) => break,
            Err(e) => {
                return json_response(
                    StatusCode::BAD_REQUEST,
                    json!({ "error": format!("Failed to process file: {e}") }).to_string(),
                )
            }
        };
        let name = field.name().unwrap_or_default().to_string();
        if name == "file" {
            let content_type = field.content_type().map(str::to_string);
            match field.bytes().await {
                Ok(b) => {
                    upload = Some(Upload {
                        bytes: b.to_vec(),
                        content_type,
                    })
                }
                Err(e) => {
                    return json_response(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        json!({ "error": format!("Failed to process file: {e}") }).to_string(),
                    )
                }
            }
        } else {
            let text = field.text().await.unwrap_or_default();
            match name.as_str() {
                "language" if !text.trim().is_empty() => opts.language = text.trim().to_string(),
                "confidenceThreshold" => {
                    if let Ok(v) = text.trim().parse::<f64>() {
                        opts.confidence_threshold = v.clamp(0.0, 1.0);
                    }
                }
                "includeNotes" => opts.include_notes = !text.trim().eq_ignore_ascii_case("false"),
                "imageDescription" => opts.image_description = text,
                _ => {}
            }
        }
    }

    let Some(upload) = upload.filter(|u| !u.bytes.is_empty()) else {
        return json_response(
            StatusCode::BAD_REQUEST,
            json!({ "error": "Missing or empty file parameter 'file'" }).to_string(),
        );
    };

    match read_meter(&state, &upload, &opts).await {
        Ok(result) => {
            // Kết quả không phải JSON thì bọc lại như bản Java
            if serde_json::from_str::<Value>(&result).is_ok() {
                json_response(StatusCode::OK, result)
            } else {
                json_response(StatusCode::OK, json!({ "result": result }).to_string())
            }
        }
        Err(e) => json_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({ "error": format!("Failed to process file: {e}") }).to_string(),
        ),
    }
}

fn detect_mime(upload: &Upload) -> String {
    if let Some(ct) = upload
        .content_type
        .as_deref()
        .filter(|c| c.starts_with("image/"))
    {
        return ct.to_string();
    }
    let b = &upload.bytes;
    if b.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png".into()
    } else if b.starts_with(b"GIF8") {
        "image/gif".into()
    } else if b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        "image/webp".into()
    } else {
        "image/jpeg".into()
    }
}

fn build_prompt(opts: &MeterReadOptions) -> String {
    if opts.meter_type == "water" {
        "Hãy phân tích hình ảnh đồng hồ nước và chỉ xuất kết quả dưới dạng JSON, không kèm giải thích. Yêu cầu:\n\
         - \"meter_type\": \"water\"\n\
         - \"unit\": \"m3\"\n\
         - \"reading\": giá trị tổng số m³ (gồm cả phần thập phân)\n\
         - \"integer_part\": phần nguyên (từ các số nền đen)\n\
         - \"decimal_part\": phần thập phân dạng số (từ các số nền đỏ, ví dụ \"056\" → 0.056)\n\
         - \"raw_digits\": giữ nguyên chuỗi số đen và đỏ như trong ảnh\n\
         - \"confidence\": độ tin cậy từ 0.0 đến 1.0\n\
         - \"notes\": ghi chú nếu có (tùy chọn)\n\
         Chỉ trả về JSON hợp lệ, không thêm bất kỳ nội dung nào bên ngoài."
            .to_string()
    } else {
        "Hãy phân tích hình ảnh đồng hồ điện và chỉ xuất kết quả dưới dạng JSON, không kèm giải thích. Yêu cầu:\n\
         - \"meter_type\": \"electricity\"\n\
         - \"unit\": \"kWh\"\n\
         - \"reading\": giá trị tổng số kWh (gồm cả phần thập phân nếu có)\n\
         - \"integer_part\": phần nguyên\n\
         - \"decimal_part\": phần thập phân (0 nếu không có)\n\
         - \"raw_digits\": giữ nguyên chuỗi số như trong ảnh\n\
         - \"confidence\": độ tin cậy từ 0.0 đến 1.0\n\
         - \"notes\": ghi chú nếu có (tùy chọn)\n\
         Chỉ trả về JSON hợp lệ, không thêm bất kỳ nội dung nào bên ngoài."
            .to_string()
    }
}

async fn read_meter(
    state: &AppState,
    upload: &Upload,
    opts: &MeterReadOptions,
) -> Result<String, String> {
    let api_key = state
        .config
        .gemini_api_key
        .clone()
        .ok_or_else(|| "Chưa cấu hình GEMINI_API_KEY".to_string())?;
    if upload.bytes.len() > MAX_FILE_BYTES {
        return Err("File qua lon, toi da 20MB".into());
    }

    let mut prompt = build_prompt(opts);
    if !opts.image_description.trim().is_empty() {
        prompt.push_str(&format!("\nMô tả ảnh: {}", opts.image_description.trim()));
    }
    if opts.language != "vi" {
        prompt.push_str(&format!("\nNgôn ngữ: {}", opts.language));
    }

    let body = json!({
        "contents": [{
            "parts": [
                { "text": prompt },
                { "inline_data": { "mime_type": detect_mime(upload), "data": BASE64.encode(&upload.bytes) } }
            ]
        }]
    });
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{MODEL}:generateContent?key={api_key}"
    );

    let mut last_error = String::new();
    for attempt in 0..MAX_RETRIES {
        if attempt > 0 {
            let base = INITIAL_RETRY_DELAY_MS.saturating_mul(1 << (attempt - 1));
            let jitter = rand::thread_rng().gen_range(0..2_000);
            let delay = (base + jitter).min(MAX_BACKOFF_MS);
            tracing::debug!("Gemini retry {attempt}, chờ {delay}ms");
            tokio::time::sleep(Duration::from_millis(delay)).await;
        }

        let resp = state
            .http
            .post(&url)
            .timeout(Duration::from_secs(60))
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Loi khi goi API Gemini: {e}"))?;

        let status = resp.status();
        if status.is_success() {
            let text = resp.text().await.map_err(|e| e.to_string())?;
            return Ok(extract_text(&text, opts));
        }

        let retry_after = resp
            .headers()
            .get(header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok());
        let err_body = resp.text().await.unwrap_or_default();
        last_error = format!("Gemini API lỗi {status}: {err_body}");

        if status.as_u16() == 429 || status.as_u16() == 503 {
            if let Some(secs) = retry_after {
                let delay = (secs * 1000).clamp(INITIAL_RETRY_DELAY_MS, MAX_BACKOFF_MS);
                tokio::time::sleep(Duration::from_millis(delay)).await;
            }
            continue;
        }
        return Err(last_error);
    }
    Err(if last_error.is_empty() {
        format!("Failed to read meter after {MAX_RETRIES} attempts")
    } else {
        last_error
    })
}

/// Lấy `candidates[0].content.parts[0].text`, bỏ khung ```json và kiểm tra JSON.
fn extract_text(response: &str, opts: &MeterReadOptions) -> String {
    let fallback = || json!({ "error": "Khong doc duoc" }).to_string();
    let Ok(v) = serde_json::from_str::<Value>(response) else {
        return fallback();
    };
    let Some(text) = v
        .pointer("/candidates/0/content/parts/0/text")
        .and_then(|t| t.as_str())
    else {
        return fallback();
    };

    let mut s = text.trim();
    s = s.strip_prefix("```json").unwrap_or(s);
    s = s.strip_prefix("```").unwrap_or(s);
    s = s.strip_suffix("```").unwrap_or(s);
    let s = s.trim();

    match serde_json::from_str::<Value>(s) {
        Ok(Value::Object(mut obj)) => {
            if let Some(conf) = obj.get("confidence").and_then(|c| c.as_f64()) {
                if conf < opts.confidence_threshold {
                    tracing::warn!(
                        "Độ tin cậy {conf} thấp hơn ngưỡng {}",
                        opts.confidence_threshold
                    );
                }
            }
            if !opts.include_notes {
                obj.remove("notes");
            }
            Value::Object(obj).to_string()
        }
        _ => fallback(),
    }
}
