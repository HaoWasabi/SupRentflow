//! Chăm sóc khách hàng - gọi điện qua Twilio (`/api/v1/voice`).
//!
//! Chuyển từ `AlertController`, `VoiceService` (dùng Twilio REST API thay cho Twilio SDK).

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{config::TwilioConfig, extract::JsonBody, state::AppState};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/make-call", post(make_call))
        .route("/status/:call_id", get(call_status))
        .route("/terminate/:call_id", post(terminate_call))
}

#[derive(Deserialize)]
pub struct PhoneCallBody {
    #[serde(default)]
    to: Option<String>,
}

fn twilio(state: &AppState) -> Result<&TwilioConfig, String> {
    state
        .config
        .twilio
        .as_ref()
        .ok_or_else(|| "Chưa cấu hình Twilio (TWILIO_ACCOUNT_SID, TWILIO_AUTH_TOKEN, TWILIO_PHONE_NUMBER)".into())
}

fn calls_url(cfg: &TwilioConfig, call_id: Option<&str>) -> String {
    let base = format!(
        "https://api.twilio.com/2010-04-01/Accounts/{}/Calls",
        cfg.account_sid
    );
    match call_id {
        Some(id) => format!("{base}/{}.json", urlencoding::encode(id)),
        None => format!("{base}.json"),
    }
}

/// Chuẩn hóa số điện thoại Việt Nam sang E.164 (vd `0723421441` -> `+84723421441`).
pub fn format_phone_number(phone: &str) -> Result<String, String> {
    let cleaned: String = phone
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '(' | ')'))
        .collect();
    if cleaned.is_empty() {
        return Err("Phone number cannot be empty".into());
    }
    if cleaned.starts_with('+') {
        return Ok(cleaned);
    }
    if cleaned.starts_with("84") && cleaned.len() >= 10 {
        return Ok(format!("+{cleaned}"));
    }
    if let Some(rest) = cleaned.strip_prefix('0') {
        if cleaned.len() >= 10 {
            return Ok(format!("+84{rest}"));
        }
    }
    Ok(format!("+84{cleaned}"))
}

async fn twilio_request(
    state: &AppState,
    cfg: &TwilioConfig,
    url: String,
    form: Option<Vec<(&str, String)>>,
) -> Result<Value, String> {
    let req = match &form {
        Some(f) => state.http.post(&url).form(f),
        None => state.http.get(&url),
    };
    let resp = req
        .basic_auth(&cfg.account_sid, Some(&cfg.auth_token))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status();
    let body: Value = resp.json().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        let msg = body
            .get("message")
            .and_then(|m| m.as_str())
            .unwrap_or("Twilio error")
            .to_string();
        return Err(format!("{msg} (HTTP {status})"));
    }
    Ok(body)
}

fn map_status(s: &str) -> String {
    match s.to_lowercase().as_str() {
        "queued" | "initiated" => "initiated".into(),
        "answered" | "in-progress" => "in-progress".into(),
        other => other.to_string(),
    }
}

fn failure(prefix: &str, e: String) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "success": false, "message": format!("{prefix}: {e}"), "error": e })),
    )
        .into_response()
}

async fn place_call(state: &AppState, to: &str) -> Result<String, String> {
    let cfg = twilio(state)?;
    let formatted = format_phone_number(to)?;
    tracing::info!("Gọi điện tới {formatted}");
    let body = twilio_request(
        state,
        cfg,
        calls_url(cfg, None),
        Some(vec![
            ("To", formatted),
            ("From", cfg.phone_number.clone()),
            ("Url", cfg.twiml_url.clone()),
        ]),
    )
    .await
    .map_err(|e| format!("Failed to make phone call: {e}"))?;
    body.get("sid")
        .and_then(|s| s.as_str())
        .map(str::to_string)
        .ok_or_else(|| "Twilio không trả về SID".to_string())
}

async fn make_call(State(s): State<AppState>, JsonBody(body): JsonBody<PhoneCallBody>) -> Response {
    let to = body.to.unwrap_or_default();
    match place_call(&s, &to).await {
        Ok(call_id) => Json(json!({
            "success": true,
            "message": "Phone call initiated successfully",
            "data": { "callId": call_id, "callStatus": "initiated", "to": to },
        }))
        .into_response(),
        Err(e) => failure("Failed to initiate phone call", e),
    }
}

async fn fetch_status(state: &AppState, call_id: &str) -> Result<Value, String> {
    let cfg = twilio(state)?;
    let body = twilio_request(state, cfg, calls_url(cfg, Some(call_id)), None).await?;
    let mut data = json!({
        "callId": call_id,
        "status": map_status(body.get("status").and_then(|s| s.as_str()).unwrap_or("unknown")),
    });
    if let Some(d) = body.get("duration").filter(|d| !d.is_null()) {
        data["duration"] = d.clone();
    }
    Ok(data)
}

async fn call_status(State(s): State<AppState>, Path(call_id): Path<String>) -> Response {
    match fetch_status(&s, &call_id).await {
        Ok(data) => Json(json!({
            "success": true,
            "message": "Call status retrieved successfully",
            "data": data,
        }))
        .into_response(),
        Err(e) => failure("Failed to get call status", e),
    }
}

async fn end_call(state: &AppState, call_id: &str) -> Result<bool, String> {
    let cfg = twilio(state)?;
    let body = twilio_request(
        state,
        cfg,
        calls_url(cfg, Some(call_id)),
        Some(vec![("Status", "completed".to_string())]),
    )
    .await?;
    Ok(body.get("status").and_then(|s| s.as_str()) == Some("completed"))
}

async fn terminate_call(State(s): State<AppState>, Path(call_id): Path<String>) -> Response {
    match end_call(&s, &call_id).await {
        Ok(terminated) => Json(json!({
            "success": terminated,
            "message": if terminated { "Call terminated successfully" } else { "Failed to terminate call" },
            "data": { "callId": call_id, "status": "completed" },
        }))
        .into_response(),
        Err(e) => failure("Failed to terminate call", e),
    }
}
