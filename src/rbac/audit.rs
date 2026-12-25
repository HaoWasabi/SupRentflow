//! Nhật ký kiểm toán (`nhat_ky_kiem_toan`). Chỉ thêm, không có API sửa/xóa.
//!
//! KHÔNG đưa token, mật khẩu, mã băm hay dữ liệu bí mật vào `detail`. Chỉ ghi id, mã quyền, trạng thái.

use serde_json::{Map, Value};
use sqlx::{MySqlConnection, MySqlPool};

use crate::{auth::AuthUser, error::AppResult};

/// Khóa không được phép xuất hiện trong `detail` (kiểm tra ở test và ở [`sanitize`]).
const FORBIDDEN_KEYS: &[&str] = &[
    "token",
    "password",
    "mat_khau",
    "matKhau",
    "secret",
    "authorization",
    "token_hash",
];

/// Loại bỏ các khóa nhạy cảm (đệ quy) phòng trường hợp người gọi vô ý đưa vào.
pub fn sanitize(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let clean: Map<String, Value> = map
                .into_iter()
                .filter(|(k, _)| !FORBIDDEN_KEYS.iter().any(|f| k.eq_ignore_ascii_case(f)))
                .map(|(k, v)| (k, sanitize(v)))
                .collect();
            Value::Object(clean)
        }
        Value::Array(items) => Value::Array(items.into_iter().map(sanitize).collect()),
        other => other,
    }
}

/// Ghi một sự kiện bằng kết nối/transaction của người gọi (dùng cho thao tác quản trị: ghi cùng transaction).
pub async fn record(
    conn: &mut MySqlConnection,
    workspace_id: i32,
    actor_id: Option<i32>,
    action: &str,
    object_type: &str,
    object_id: Option<String>,
    detail: Value,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO nhat_ky_kiem_toan \
         (ma_khong_gian, ma_nguoi_thuc_hien, hanh_dong, loai_doi_tuong, ma_doi_tuong, chi_tiet) \
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(workspace_id)
    .bind(actor_id)
    .bind(action)
    .bind(object_type)
    .bind(object_id)
    .bind(sqlx::types::Json(sanitize(detail)))
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Ghi sự kiện nghiệp vụ sau khi thao tác đã thành công. Lỗi ghi nhật ký được log nhưng không làm hỏng
/// thao tác đã commit (khác với thao tác quản trị quyền, vốn ghi cùng transaction).
pub async fn record_business(
    db: &MySqlPool,
    user: &AuthUser,
    action: &str,
    object_type: &str,
    object_id: impl ToString,
    detail: Value,
) {
    let result = async {
        let mut conn = db.acquire().await?;
        record(
            &mut conn,
            user.workspace_id,
            Some(user.actor_id),
            action,
            object_type,
            Some(object_id.to_string()),
            detail,
        )
        .await
    }
    .await;
    if let Err(e) = result {
        tracing::error!("Không ghi được nhật ký kiểm toán {action}: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sanitize_strips_secrets_recursively() {
        let v = json!({
            "role": "Kế toán",
            "token": "abc",
            "nested": { "Password": "x", "ok": 1, "list": [{ "token_hash": "h", "id": 2 }] }
        });
        let clean = sanitize(v);
        assert_eq!(
            clean,
            json!({ "role": "Kế toán", "nested": { "ok": 1, "list": [{ "id": 2 }] } })
        );
    }
}
