//! Extractor và deserializer "dễ tính" để hành vi gần với Jackson của Spring.

use axum::{
    async_trait,
    extract::{FromRequest, Request},
    Json,
};
use std::str::FromStr;

use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{de::DeserializeOwned, Deserialize, Deserializer};
use serde_json::Value;

use crate::error::AppError;

/// Giống `Json<T>` nhưng lỗi parse trả về HTTP 400 dạng `{"message","data"}`.
pub struct JsonBody<T>(pub T);

#[async_trait]
impl<S, T> FromRequest<S> for JsonBody<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(req, state).await {
            Ok(Json(value)) => Ok(JsonBody(value)),
            Err(rejection) => Err(AppError::bad_request(format!(
                "Dữ liệu JSON không hợp lệ: {}",
                rejection.body_text()
            ))),
        }
    }
}

/// Nhận số nguyên dạng số hoặc chuỗi (`"12"`), `null`/`""` thành `None`.
pub fn opt_i32<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i32>, D::Error> {
    let v = Option::<Value>::deserialize(d)?;
    Ok(match v {
        Some(Value::Number(n)) => n
            .as_i64()
            .or_else(|| n.as_f64().map(|f| f as i64))
            .map(|n| n as i32),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok().map(|f| f as i32),
        _ => None,
    })
}

/// Danh sách số nguyên, bỏ qua phần tử không hợp lệ.
pub fn opt_i32_vec<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<i32>>, D::Error> {
    let v = Option::<Value>::deserialize(d)?;
    Ok(match v {
        Some(Value::Array(items)) => Some(
            items
                .into_iter()
                .filter_map(|item| match item {
                    Value::Number(n) => n.as_i64().map(|n| n as i32),
                    Value::String(s) => s.trim().parse().ok(),
                    _ => None,
                })
                .collect(),
        ),
        _ => None,
    })
}

/// Ngày `yyyy-MM-dd`; chấp nhận cả chuỗi datetime (lấy 10 ký tự đầu). `""` thành `None`.
pub fn opt_date<'de, D: Deserializer<'de>>(d: D) -> Result<Option<NaiveDate>, D::Error> {
    let v = Option::<String>::deserialize(d)?;
    match v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) => {
            let head: String = s.chars().take(10).collect();
            NaiveDate::parse_from_str(&head, "%Y-%m-%d")
                .map(Some)
                .map_err(|_| serde::de::Error::custom(format!("Ngày không hợp lệ: {s}")))
        }
    }
}

/// Số thập phân dạng số hoặc chuỗi (Jackson chấp nhận cả hai cho `BigDecimal`).
pub fn opt_decimal<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Decimal>, D::Error> {
    let v = Option::<Value>::deserialize(d)?;
    let parse = |s: &str| -> Result<Option<Decimal>, D::Error> {
        let s = s.trim();
        if s.is_empty() {
            return Ok(None);
        }
        Decimal::from_str(s)
            .or_else(|_| Decimal::from_scientific(s))
            .map(Some)
            .map_err(|_| serde::de::Error::custom(format!("Số không hợp lệ: {s}")))
    };
    match v {
        Some(Value::Number(n)) => parse(&n.to_string()),
        Some(Value::String(s)) => parse(&s),
        _ => Ok(None),
    }
}

/// Boolean dạng `true/false`, `1/0` hoặc chuỗi.
pub fn opt_bool<'de, D: Deserializer<'de>>(d: D) -> Result<Option<bool>, D::Error> {
    let v = Option::<Value>::deserialize(d)?;
    Ok(match v {
        Some(Value::Bool(b)) => Some(b),
        Some(Value::Number(n)) => n.as_i64().map(|n| n != 0),
        Some(Value::String(s)) => match s.trim().to_lowercase().as_str() {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => None,
        },
        _ => None,
    })
}
