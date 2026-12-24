//! Chatbot AI (`/api/chatbot`) gọi OpenAI Chat Completions.
//!
//! Chuyển từ `ChatbotController`, `ChatbotService`. Định dạng stream giữ nguyên như bản
//! Spring WebFlux (mỗi sự kiện là `data:data: {"response": "..."}\n\n` với `\n` dạng ký tự
//! thoát) vì frontend đang phân tích đúng định dạng này.

use std::{convert::Infallible, time::Duration};

use axum::{
    body::Body,
    extract::{Query, State},
    http::header,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio_stream::wrappers::ReceiverStream;

use crate::{extract::JsonBody, state::AppState};

const MSG_NO_KEY: &str =
    "OpenAI API key not configured. Please set the OPENAI_API_KEY environment variable.";
const MSG_RATE_LIMIT: &str = "API rate limit reached. Please wait a moment and try again.";
const MSG_AUTH: &str = "API authentication failed. Please check your OpenAI API key.";
const MSG_UNAVAILABLE: &str =
    "ChatBot service temporarily unavailable. Please try again in a few moments.";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/chat", get(chat_stream))
        .route("/chat-fallback", post(chat_fallback))
        .route("/ai/chat/string", get(legacy_stream))
        .route("/test-stream", get(test_stream))
        .route("/test-rate-limit", get(test_rate_limit))
}

#[derive(Deserialize)]
pub struct MessageQuery {
    #[serde(default)]
    message: Option<String>,
}

enum ChatError {
    RateLimit,
    Auth,
    Other(String),
}

impl ChatError {
    fn user_message(&self) -> &'static str {
        match self {
            ChatError::RateLimit => MSG_RATE_LIMIT,
            ChatError::Auth => MSG_AUTH,
            ChatError::Other(_) => MSG_UNAVAILABLE,
        }
    }
}

async fn ask_openai(state: &AppState, message: &str) -> Result<String, ChatError> {
    let key = state
        .config
        .openai_api_key
        .as_deref()
        .ok_or_else(|| ChatError::Other("missing key".into()))?;

    let resp = state
        .http
        .post(format!(
            "{}/v1/chat/completions",
            state.config.openai_base_url
        ))
        .bearer_auth(key)
        .timeout(Duration::from_secs(60))
        .json(&json!({
            "model": state.config.openai_model,
            "messages": [{ "role": "user", "content": message }],
            "max_tokens": 1000,
            "temperature": 0.7,
        }))
        .send()
        .await
        .map_err(|e| ChatError::Other(e.to_string()))?;

    match resp.status().as_u16() {
        429 => return Err(ChatError::RateLimit),
        401 => return Err(ChatError::Auth),
        s if s >= 400 => {
            let body = resp.text().await.unwrap_or_default();
            return Err(ChatError::Other(format!("OpenAI lỗi {s}: {body}")));
        }
        _ => {}
    }

    let body: Value = resp
        .json()
        .await
        .map_err(|e| ChatError::Other(e.to_string()))?;
    Ok(body
        .pointer("/choices/0/message/content")
        .and_then(|c| c.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| "I apologize, but I couldn't generate a response at this time.".into()))
}

fn escape_json(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

/// Một phần tử của Flux trong bản Java: `data: {"response": "..."}\n\n` (`\n` là ký tự thoát).
fn chunk(text: &str) -> String {
    format!("data: {{\"response\": \"{}\"}}\\n\\n", escape_json(text))
}

const DONE: &str = "data: [DONE]\\n\\n";

/// Ghi danh sách phần tử thành SSE giống Spring (`data:<phần tử>\n\n`), cách nhau `delay`.
fn sse_response(items: Vec<String>, delay: Duration) -> Response {
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<String, Infallible>>(16);
    tokio::spawn(async move {
        for item in items {
            tokio::time::sleep(delay).await;
            if tx.send(Ok(format!("data:{item}\n\n"))).await.is_err() {
                break; // client đã ngắt kết nối
            }
        }
    });
    (
        [
            (header::CONTENT_TYPE, "text/event-stream"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        Body::from_stream(ReceiverStream::new(rx)),
    )
        .into_response()
}

fn words_to_items(text: &str) -> Vec<String> {
    let mut items: Vec<String> = text.split(' ').map(|w| chunk(&format!("{w} "))).collect();
    items.push(DONE.to_string());
    items
}

async fn stream_answer(state: &AppState, message: &str) -> Response {
    tracing::info!("Chatbot nhận câu hỏi ({} ký tự)", message.chars().count());
    if state.config.openai_api_key.is_none() {
        return sse_response(vec![chunk(MSG_NO_KEY), DONE.to_string()], Duration::ZERO);
    }
    match ask_openai(state, message).await {
        Ok(answer) => sse_response(words_to_items(&answer), Duration::from_millis(50)),
        Err(e) => {
            if let ChatError::Other(detail) = &e {
                tracing::warn!("Chatbot lỗi: {detail}");
            }
            sse_response(
                vec![chunk(e.user_message()), DONE.to_string()],
                Duration::ZERO,
            )
        }
    }
}

async fn chat_stream(State(s): State<AppState>, Query(q): Query<MessageQuery>) -> Response {
    stream_answer(&s, &q.message.unwrap_or_default()).await
}

async fn legacy_stream(State(s): State<AppState>, Query(q): Query<MessageQuery>) -> Response {
    let message = q.message.unwrap_or_else(|| "Tell me a joke".into());
    stream_answer(&s, &message).await
}

#[derive(Deserialize)]
pub struct FallbackRequest {
    #[serde(default)]
    message: Option<String>,
}

async fn chat_fallback(
    State(s): State<AppState>,
    JsonBody(req): JsonBody<FallbackRequest>,
) -> Json<Value> {
    let Some(message) = req.message.filter(|m| !m.trim().is_empty()) else {
        return Json(json!({ "success": false, "error": "Message is required" }));
    };
    let response = if s.config.openai_api_key.is_none() {
        MSG_NO_KEY.to_string()
    } else {
        match ask_openai(&s, &message).await {
            Ok(answer) => answer,
            Err(e) => e.user_message().to_string(),
        }
    };
    Json(json!({
        "success": true,
        "data": { "response": response },
        "timestamp": Utc::now().timestamp_millis(),
    }))
}

async fn test_stream(Query(q): Query<MessageQuery>) -> Response {
    let message = q.message.unwrap_or_else(|| "Hello".into());
    let text = format!(
        "Hello! This is a test response from the ChatBot service. Your message was: {message}. \
         The streaming functionality is working correctly!"
    );
    sse_response(words_to_items(&text), Duration::from_millis(100))
}

async fn test_rate_limit() -> Response {
    sse_response(
        vec![
            chunk("⚠️ API rate limit reached. Please wait a moment and try again."),
            DONE.to_string(),
        ],
        Duration::from_millis(100),
    )
}
