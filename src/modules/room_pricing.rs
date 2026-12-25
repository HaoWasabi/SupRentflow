use axum::{
    extract::{Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{Local, NaiveDateTime};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{types::Json as SqlJson, FromRow, MySql, MySqlPool, Transaction};
use std::collections::BTreeSet;

use crate::{
    access::own_room,
    auth::AuthUser,
    error::{AppError, AppResult},
    rbac::audit,
    response::v2,
    state::AppState,
};

const METHOD: &str = "OWNER_HISTORICAL_MEDIAN";
const MODEL_VERSION: &str = "statistical-median-v1";

#[derive(Debug, FromRow)]
struct PricingRoom {
    ma_phong: i32,
    ten_phong: Option<String>,
    dia_chi: Option<String>,
    loai_phong: Option<String>,
    chieu_dai: Option<Decimal>,
    chieu_rong: Option<Decimal>,
    gia_thue_co_ban: Option<Decimal>,
    trang_thai: Option<String>,
    gia_hop_dong_hien_tai: Option<Decimal>,
}

#[derive(Debug, FromRow)]
struct ComparableRent {
    gia_thue: Decimal,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
struct RecommendationRecord {
    id: i64,
    ma_phong: i32,
    ten_phong: Option<String>,
    gia_hien_tai: Option<Decimal>,
    gia_co_ban_tai_thoi_diem: Option<Decimal>,
    gia_tham_chieu: Option<Decimal>,
    gia_de_xuat: Option<Decimal>,
    gia_thap: Option<Decimal>,
    gia_cao: Option<Decimal>,
    chenh_lech: Option<Decimal>,
    chenh_lech_phan_tram: Option<Decimal>,
    so_mau: i32,
    mau_toi_thieu: i32,
    nguong_giu_gia_phan_tram: Decimal,
    hanh_dong: String,
    do_tin_cay: String,
    pham_vi_du_lieu: String,
    phuong_phap: String,
    phien_ban_mo_hinh: String,
    ty_le_lap_day_du_doan: Option<Decimal>,
    insights: SqlJson<Vec<String>>,
    thoi_gian: NaiveDateTime,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
struct PriceChangeRecord {
    id: i64,
    gia_cu: Option<Decimal>,
    gia_moi: Option<Decimal>,
    ly_do: String,
    thoi_gian: NaiveDateTime,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RecommendationResponse {
    id: i64,
    room_id: i32,
    room_name: Option<String>,
    current_price: Option<Decimal>,
    base_rent_at_analysis: Option<Decimal>,
    reference_price: Option<Decimal>,
    recommended_price: Option<Decimal>,
    range_min: Option<Decimal>,
    range_max: Option<Decimal>,
    price_difference: Option<Decimal>,
    difference_percent: Option<Decimal>,
    comparable_count: i32,
    minimum_comparables: i32,
    hold_threshold_percent: Decimal,
    recommendation: String,
    confidence: String,
    data_scope: String,
    method: String,
    model_version: String,
    occupancy_probability: Option<Decimal>,
    occupancy_assessment: String,
    can_apply: bool,
    insights: Vec<String>,
    generated_at: NaiveDateTime,
}

#[derive(Debug, Deserialize)]
struct HistoryQuery {
    limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AnalyzeManyRequest {
    room_ids: Vec<i32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApplyRecommendationRequest {
    confirm: bool,
}

#[derive(Debug, FromRow)]
struct ApplyContext {
    ma_phong: i32,
    gia_hien_tai: Option<Decimal>,
    gia_co_ban_tai_thoi_diem: Option<Decimal>,
    gia_de_xuat: Option<Decimal>,
    hanh_dong: String,
    trang_thai_phong: Option<String>,
    ten_phong: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/model-info", get(model_info))
        .route("/rooms/:room_id/analyze", post(analyze_room))
        .route("/rooms/analyze-many", post(analyze_many))
        .route("/rooms/:room_id/history", get(recommendation_history))
        .route("/rooms/:room_id/price-changes", get(price_change_history))
        .route("/recommendations/:id/apply", post(apply_recommendation))
}

async fn model_info(State(state): State<AppState>, _user: AuthUser) -> Json<Value> {
    v2(
        "success",
        serde_json::json!({
            "trainedModel": false,
            "method": METHOD,
            "modelVersion": MODEL_VERSION,
            "dataScope": "same owner, exact property address, same room type, area within 20%",
            "minimumComparables": state.config.pricing_min_comparables,
            "holdThresholdPercent": state.config.pricing_hold_threshold_percent,
            "occupancyForecastAvailable": false,
            "description": "Descriptive statistics from agreed monthly rents on contracts; non-deleted invoices are used to confirm prior leases. Not a trained ML model or external market quote."
        }),
    )
}

async fn analyze_room(
    State(state): State<AppState>,
    user: AuthUser,
    Path(room_id): Path<i32>,
) -> AppResult<Json<Value>> {
    own_room(&state.db, user.legacy_owner_id, room_id).await?;
    let response = calculate_and_store(&state, user.legacy_owner_id, room_id).await?;
    Ok(v2("success", response))
}

async fn analyze_many(
    State(state): State<AppState>,
    user: AuthUser,
    Json(request): Json<AnalyzeManyRequest>,
) -> AppResult<Json<Value>> {
    if request.room_ids.is_empty() || request.room_ids.len() > 50 {
        return Err(AppError::bad_request(
            "roomIds must contain between 1 and 50 room IDs",
        ));
    }
    let unique_ids: BTreeSet<_> = request.room_ids.iter().copied().collect();
    if unique_ids.len() != request.room_ids.len() {
        return Err(AppError::bad_request("roomIds must not contain duplicates"));
    }

    for room_id in &request.room_ids {
        own_room(&state.db, user.legacy_owner_id, *room_id).await?;
    }

    let mut reports = Vec::with_capacity(request.room_ids.len());
    for room_id in request.room_ids {
        reports.push(calculate_report(&state, user.legacy_owner_id, room_id).await?);
    }

    let mut tx = state.db.begin().await?;
    for report in &mut reports {
        report.id = insert_recommendation(
            &mut tx,
            user.legacy_owner_id,
            report,
            report.base_rent_at_analysis,
        )
        .await?;
    }
    tx.commit().await?;

    Ok(v2("success", reports))
}

async fn recommendation_history(
    State(state): State<AppState>,
    user: AuthUser,
    Path(room_id): Path<i32>,
    Query(query): Query<HistoryQuery>,
) -> AppResult<Json<Value>> {
    own_room(&state.db, user.legacy_owner_id, room_id).await?;
    let limit = query.limit.unwrap_or(20);
    if !(1..=100).contains(&limit) {
        return Err(AppError::bad_request(
            "history limit must be between 1 and 100",
        ));
    }

    let records = sqlx::query_as::<_, RecommendationRecord>(
        "SELECT d.id, d.ma_phong, p.ten_phong, d.gia_hien_tai, \
         d.gia_co_ban_tai_thoi_diem, d.gia_tham_chieu, d.gia_de_xuat, d.gia_thap, d.gia_cao, \
         d.chenh_lech, d.chenh_lech_phan_tram, d.so_mau, d.mau_toi_thieu, \
         d.nguong_giu_gia_phan_tram, d.hanh_dong, d.do_tin_cay, d.pham_vi_du_lieu, \
         d.phuong_phap, d.phien_ban_mo_hinh, d.ty_le_lap_day_du_doan, d.insights, d.thoi_gian \
         FROM lich_su_du_doan_gia d JOIN phong p ON p.ma_phong = d.ma_phong \
         WHERE d.ma_phong = ? AND d.ma_quan_ly = ? ORDER BY d.thoi_gian DESC, d.id DESC LIMIT ?",
    )
    .bind(room_id)
    .bind(user.legacy_owner_id)
    .bind(limit)
    .fetch_all(&state.db)
    .await?;

    Ok(v2(
        "success",
        records
            .into_iter()
            .map(RecommendationResponse::from)
            .collect::<Vec<_>>(),
    ))
}

async fn price_change_history(
    State(state): State<AppState>,
    user: AuthUser,
    Path(room_id): Path<i32>,
    Query(query): Query<HistoryQuery>,
) -> AppResult<Json<Value>> {
    own_room(&state.db, user.legacy_owner_id, room_id).await?;
    let limit = query.limit.unwrap_or(20);
    if !(1..=100).contains(&limit) {
        return Err(AppError::bad_request(
            "history limit must be between 1 and 100",
        ));
    }

    let records = sqlx::query_as::<_, PriceChangeRecord>(
        "SELECT id, gia_cu, gia_moi, ly_do, thoi_gian FROM lich_su_gia_phong \
         WHERE ma_phong = ? AND ma_quan_ly = ? \
         ORDER BY thoi_gian DESC, id DESC LIMIT ?",
    )
    .bind(room_id)
    .bind(user.legacy_owner_id)
    .bind(limit)
    .fetch_all(&state.db)
    .await?;
    Ok(v2("success", records))
}

async fn apply_recommendation(
    State(state): State<AppState>,
    user: AuthUser,
    Path(recommendation_id): Path<i64>,
    Json(request): Json<ApplyRecommendationRequest>,
) -> AppResult<Json<Value>> {
    if !request.confirm {
        return Err(AppError::bad_request(
            "Xác nhận áp dụng giá đề xuất trước khi tiếp tục",
        ));
    }

    let mut tx = state.db.begin().await?;
    let context = sqlx::query_as::<_, ApplyContext>(
        "SELECT d.ma_phong, d.gia_hien_tai, d.gia_co_ban_tai_thoi_diem, \
         d.gia_de_xuat, d.hanh_dong, \
         p.trang_thai AS trang_thai_phong, p.ten_phong \
         FROM lich_su_du_doan_gia d JOIN phong p ON p.ma_phong = d.ma_phong \
         WHERE d.id = ? AND d.ma_quan_ly = ? AND p.ma_quan_ly = ? FOR UPDATE",
    )
    .bind(recommendation_id)
    .bind(user.legacy_owner_id)
    .bind(user.legacy_owner_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found("Không tìm thấy đề xuất giá"))?;

    if context.trang_thai_phong.as_deref() == Some("daXoa") {
        return Err(AppError::not_found("Không tìm thấy phòng"));
    }
    if !matches!(context.hanh_dong.as_str(), "INCREASE" | "DECREASE") {
        return Err(AppError::bad_request(
            "Chỉ có thể áp dụng đề xuất tăng hoặc giảm giá",
        ));
    }
    let new_price = context
        .gia_de_xuat
        .ok_or_else(|| AppError::bad_request("Đề xuất chưa đủ dữ liệu để áp dụng"))?;

    let (current_base_rent, current_contract_rent): (Option<Decimal>, Option<Decimal>) =
        sqlx::query_as(
            "SELECT p.gia_thue_co_ban, ( \
               SELECT hdp.tien_phong FROM hop_dong_phong hdp \
               WHERE hdp.ma_phong = p.ma_phong AND hdp.ma_quan_ly = p.ma_quan_ly \
                 AND hdp.trang_thai = 'hoatDong' \
               ORDER BY hdp.ngay_bat_dau DESC, hdp.ma_hop_dong_phong DESC LIMIT 1 \
             ) AS gia_hop_dong_hien_tai \
             FROM phong p WHERE p.ma_phong = ? AND p.ma_quan_ly = ? FOR UPDATE",
        )
        .bind(context.ma_phong)
        .bind(user.legacy_owner_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::not_found("Không tìm thấy phòng"))?;

    if current_contract_rent.or(current_base_rent) != context.gia_hien_tai
        || current_base_rent != context.gia_co_ban_tai_thoi_diem
    {
        return Err(AppError::conflict(
            "Giá phòng đã thay đổi sau khi phân tích; hãy chạy phân tích lại",
        ));
    }

    let update = sqlx::query(
        "UPDATE phong SET gia_thue_co_ban = ? \
         WHERE ma_phong = ? AND ma_quan_ly = ? AND trang_thai <> 'daXoa'",
    )
    .bind(new_price)
    .bind(context.ma_phong)
    .bind(user.legacy_owner_id)
    .execute(&mut *tx)
    .await?;
    if update.rows_affected() != 1 {
        return Err(AppError::not_found("Không tìm thấy phòng"));
    }

    sqlx::query(
        "INSERT INTO lich_su_gia_phong \
         (ma_phong, ma_quan_ly, ma_lich_su_du_doan_gia, gia_cu, gia_moi, ly_do) \
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(context.ma_phong)
    .bind(user.legacy_owner_id)
    .bind(recommendation_id)
    .bind(current_base_rent)
    .bind(new_price)
    .bind(format!("Áp dụng đề xuất thống kê #{recommendation_id}"))
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    audit::record_business(
        &state.db,
        &user,
        "pricing.apply",
        "room",
        context.ma_phong,
        serde_json::json!({
            "recommendationId": recommendation_id,
            "oldPrice": current_base_rent.map(|d| d.to_string()),
            "newPrice": new_price.to_string(),
        }),
    )
    .await;
    Ok(v2(
        "success",
        serde_json::json!({
            "roomId": context.ma_phong,
            "roomName": context.ten_phong,
            "newBaseRent": new_price,
            "message": "Đã cập nhật giá cơ bản. Giá trong hợp đồng và hóa đơn hiện có không thay đổi."
        }),
    ))
}

async fn calculate_and_store(
    state: &AppState,
    manager_id: i32,
    room_id: i32,
) -> AppResult<RecommendationResponse> {
    let mut report = calculate_report(state, manager_id, room_id).await?;
    let mut tx = state.db.begin().await?;
    report.id =
        insert_recommendation(&mut tx, manager_id, &report, report.base_rent_at_analysis).await?;
    tx.commit().await?;
    Ok(report)
}

async fn calculate_report(
    state: &AppState,
    manager_id: i32,
    room_id: i32,
) -> AppResult<RecommendationResponse> {
    let room = sqlx::query_as::<_, PricingRoom>(
        "SELECT p.ma_phong, p.ten_phong, p.dia_chi, p.loai_phong, p.chieu_dai, p.chieu_rong, \
         p.gia_thue_co_ban, p.trang_thai, \
         (SELECT hdp.tien_phong FROM hop_dong_phong hdp \
          WHERE hdp.ma_phong = p.ma_phong AND hdp.ma_quan_ly = p.ma_quan_ly \
            AND hdp.trang_thai = 'hoatDong' \
          ORDER BY hdp.ngay_bat_dau DESC, hdp.ma_hop_dong_phong DESC LIMIT 1) \
          AS gia_hop_dong_hien_tai \
         FROM phong p WHERE p.ma_phong = ? AND p.ma_quan_ly = ? AND p.trang_thai <> 'daXoa'",
    )
    .bind(room_id)
    .bind(manager_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::not_found(format!("Không tìm thấy phòng với id: {room_id}")))?;

    let current_price = room
        .gia_hop_dong_hien_tai
        .or(room.gia_thue_co_ban)
        .filter(|price| *price >= Decimal::ZERO);
    let area = match (room.chieu_dai, room.chieu_rong) {
        (Some(length), Some(width)) if length > Decimal::ZERO && width > Decimal::ZERO => {
            Some(length * width)
        }
        _ => None,
    };
    let criteria_ready = room
        .dia_chi
        .as_deref()
        .is_some_and(|address| !address.trim().is_empty())
        && room
            .loai_phong
            .as_deref()
            .is_some_and(|room_type| !room_type.trim().is_empty())
        && area.is_some();

    let comparables = if let (Some(address), Some(room_type), Some(area)) = (
        room.dia_chi
            .as_deref()
            .filter(|value| !value.trim().is_empty()),
        room.loai_phong
            .as_deref()
            .filter(|value| !value.trim().is_empty()),
        area,
    ) {
        comparable_rents(&state.db, manager_id, room_id, address, room_type, area).await?
    } else {
        Vec::new()
    };

    let minimum_comparables = state.config.pricing_min_comparables;
    let enough_comparables = comparables.len() >= minimum_comparables;
    let mut rents: Vec<Decimal> = comparables.iter().map(|row| row.gia_thue).collect();
    rents.sort();
    let (reference_price, range_min, range_max) = if enough_comparables {
        (
            Some(median(&rents)),
            Some(quartile(&rents, 1, 4)),
            Some(quartile(&rents, 3, 4)),
        )
    } else {
        (None, None, None)
    };
    let price_difference = match (reference_price, current_price) {
        (Some(reference), Some(current)) => Some(reference - current),
        _ => None,
    };
    let difference_percent = match (price_difference, current_price) {
        (Some(difference), Some(current)) if current > Decimal::ZERO => {
            Some((difference * Decimal::ONE_HUNDRED / current).round_dp(2))
        }
        _ => None,
    };
    let action = recommendation_action(
        enough_comparables,
        difference_percent,
        state.config.pricing_hold_threshold_percent,
    );
    let recommended_price = match action {
        "INCREASE" | "DECREASE" => reference_price,
        "HOLD" => current_price,
        _ => None,
    };
    let confidence = confidence_level(comparables.len(), minimum_comparables);
    let mut insights = vec![
        format!(
            "Phương pháp: trung vị giá thuê tháng trên hợp đồng đã ký của phòng cùng cơ sở, cùng loại và diện tích ±20%; mỗi phòng chỉ tính một mẫu."
        ),
        "Đây là thống kê dữ liệu nội bộ, không phải giá thị trường bên ngoài hoặc mô hình Machine Learning.".to_string(),
        "Chưa có lịch sử ngày trống/tỷ lệ lấp đầy đáng tin cậy; hệ thống không ước tính xác suất có khách.".to_string(),
    ];
    if criteria_ready {
        insights.push(format!(
            "Tìm thấy {} phòng so sánh; cần ít nhất {} phòng.",
            comparables.len(),
            minimum_comparables
        ));
    } else {
        insights.push(
            "Thiếu địa chỉ cơ sở, loại phòng hoặc diện tích hợp lệ để chọn phòng so sánh."
                .to_string(),
        );
    }
    if action == "INSUFFICIENT_DATA" {
        if enough_comparables && difference_percent.is_none() {
            insights.push(
                "Chưa có giá thuê hiện tại hợp lệ để tính mức chênh lệch và hành động đề xuất."
                    .to_string(),
            );
        } else {
            insights.push("Chưa đủ dữ liệu để đưa ra khuyến nghị giá.".to_string());
        }
    } else if let Some(percent) = difference_percent {
        let direction = if percent > Decimal::ZERO {
            "cao hơn"
        } else if percent < Decimal::ZERO {
            "thấp hơn"
        } else {
            "bằng"
        };
        insights.push(format!(
            "Giá tham chiếu nội bộ {} giá hiện tại {}%.",
            direction,
            percent.abs().round_dp(1)
        ));
    }
    if room.trang_thai.as_deref() == Some("hoatDong") {
        insights.push(
            "Áp dụng chỉ cập nhật giá cơ bản cho hợp đồng mới; không thay đổi hợp đồng hoặc hóa đơn hiện có."
                .to_string(),
        );
    }

    Ok(RecommendationResponse {
        id: 0,
        room_id: room.ma_phong,
        room_name: room.ten_phong,
        current_price,
        base_rent_at_analysis: room.gia_thue_co_ban,
        reference_price,
        recommended_price,
        range_min,
        range_max,
        price_difference,
        difference_percent,
        comparable_count: i32::try_from(comparables.len())
            .map_err(|_| AppError::internal("Số lượng phòng so sánh vượt giới hạn hỗ trợ"))?,
        minimum_comparables: i32::try_from(minimum_comparables)
            .map_err(|_| AppError::internal("Ngưỡng mẫu tối thiểu vượt giới hạn hỗ trợ"))?,
        hold_threshold_percent: state.config.pricing_hold_threshold_percent,
        recommendation: action.to_string(),
        confidence: confidence.to_string(),
        data_scope: "OWNER_SAME_ADDRESS_TYPE_AREA".to_string(),
        method: METHOD.to_string(),
        model_version: MODEL_VERSION.to_string(),
        occupancy_probability: None,
        occupancy_assessment: "INSUFFICIENT_DATA".to_string(),
        can_apply: recommended_price.is_some() && matches!(action, "INCREASE" | "DECREASE"),
        insights,
        generated_at: Local::now().naive_local(),
    })
}

async fn comparable_rents(
    db: &MySqlPool,
    manager_id: i32,
    room_id: i32,
    address: &str,
    room_type: &str,
    area: Decimal,
) -> AppResult<Vec<ComparableRent>> {
    let minimum_area = area * Decimal::new(80, 2);
    let maximum_area = area * Decimal::new(120, 2);
    Ok(sqlx::query_as::<_, ComparableRent>(
        "WITH rented_contracts AS ( \
           SELECT DISTINCT hdp.ma_hop_dong_phong \
           FROM hop_dong_phong hdp JOIN hoa_don hd \
             ON hd.ma_hop_dong_phong = hdp.ma_hop_dong_phong \
           WHERE hdp.ma_quan_ly = ? AND hd.trang_thai IN ('CON_NO', 'DA_THANH_TOAN') \
         ), ranked_room_prices AS ( \
           SELECT p.ma_phong, hdp.tien_phong AS gia_thue, \
             ROW_NUMBER() OVER (PARTITION BY p.ma_phong \
               ORDER BY hdp.ngay_bat_dau DESC, hdp.ngay_tao DESC, hdp.ma_hop_dong_phong DESC) AS room_rank \
           FROM phong p JOIN hop_dong_phong hdp \
             ON hdp.ma_phong = p.ma_phong AND hdp.ma_quan_ly = p.ma_quan_ly \
           LEFT JOIN rented_contracts rc \
             ON rc.ma_hop_dong_phong = hdp.ma_hop_dong_phong \
           WHERE p.ma_quan_ly = ? AND hdp.ma_quan_ly = ? AND p.ma_phong <> ? \
             AND p.trang_thai <> 'daXoa' \
             AND LOWER(TRIM(p.dia_chi)) = LOWER(TRIM(?)) \
             AND LOWER(TRIM(p.loai_phong)) = LOWER(TRIM(?)) \
             AND p.chieu_dai > 0 AND p.chieu_rong > 0 \
             AND p.chieu_dai * p.chieu_rong BETWEEN ? AND ? \
             AND (hdp.trang_thai = 'hoatDong' OR rc.ma_hop_dong_phong IS NOT NULL) \
             AND hdp.tien_phong > 0 \
         ) \
         SELECT gia_thue FROM ranked_room_prices \
         WHERE room_rank = 1 ORDER BY gia_thue",
    )
    .bind(manager_id)
    .bind(manager_id)
    .bind(manager_id)
    .bind(room_id)
    .bind(address)
    .bind(room_type)
    .bind(minimum_area)
    .bind(maximum_area)
    .fetch_all(db)
    .await?)
}

async fn insert_recommendation(
    tx: &mut Transaction<'_, MySql>,
    manager_id: i32,
    report: &RecommendationResponse,
    base_rent: Option<Decimal>,
) -> AppResult<i64> {
    let result = sqlx::query(
        "INSERT INTO lich_su_du_doan_gia \
         (ma_phong, ma_quan_ly, gia_hien_tai, gia_co_ban_tai_thoi_diem, gia_tham_chieu, \
          gia_de_xuat, gia_thap, gia_cao, chenh_lech, chenh_lech_phan_tram, so_mau, mau_toi_thieu, \
          nguong_giu_gia_phan_tram, hanh_dong, do_tin_cay, pham_vi_du_lieu, phuong_phap, \
          phien_ban_mo_hinh, ty_le_lap_day_du_doan, insights, thoi_gian) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(report.room_id)
    .bind(manager_id)
    .bind(report.current_price)
    .bind(base_rent)
    .bind(report.reference_price)
    .bind(report.recommended_price)
    .bind(report.range_min)
    .bind(report.range_max)
    .bind(report.price_difference)
    .bind(report.difference_percent)
    .bind(report.comparable_count)
    .bind(report.minimum_comparables)
    .bind(report.hold_threshold_percent)
    .bind(&report.recommendation)
    .bind(&report.confidence)
    .bind(&report.data_scope)
    .bind(&report.method)
    .bind(&report.model_version)
    .bind(report.occupancy_probability)
    .bind(SqlJson(report.insights.clone()))
    .bind(report.generated_at)
    .execute(&mut **tx)
    .await?;

    i64::try_from(result.last_insert_id())
        .map_err(|_| AppError::internal("Mã lịch sử đề xuất vượt quá giới hạn hỗ trợ"))
}

impl From<RecommendationRecord> for RecommendationResponse {
    fn from(record: RecommendationRecord) -> Self {
        let can_apply = record.gia_de_xuat.is_some()
            && matches!(record.hanh_dong.as_str(), "INCREASE" | "DECREASE");
        Self {
            id: record.id,
            room_id: record.ma_phong,
            room_name: record.ten_phong,
            current_price: record.gia_hien_tai,
            base_rent_at_analysis: record.gia_co_ban_tai_thoi_diem,
            reference_price: record.gia_tham_chieu,
            recommended_price: record.gia_de_xuat,
            range_min: record.gia_thap,
            range_max: record.gia_cao,
            price_difference: record.chenh_lech,
            difference_percent: record.chenh_lech_phan_tram,
            comparable_count: record.so_mau,
            minimum_comparables: record.mau_toi_thieu,
            hold_threshold_percent: record.nguong_giu_gia_phan_tram,
            recommendation: record.hanh_dong,
            confidence: record.do_tin_cay,
            data_scope: record.pham_vi_du_lieu,
            method: record.phuong_phap,
            model_version: record.phien_ban_mo_hinh,
            occupancy_probability: record.ty_le_lap_day_du_doan,
            occupancy_assessment: "INSUFFICIENT_DATA".to_string(),
            can_apply,
            insights: record.insights.0,
            generated_at: record.thoi_gian,
        }
    }
}

fn median(sorted: &[Decimal]) -> Decimal {
    let middle = sorted.len() / 2;
    if sorted.len() % 2 == 0 {
        (sorted[middle - 1] + sorted[middle]) / Decimal::from(2)
    } else {
        sorted[middle]
    }
}

fn quartile(sorted: &[Decimal], numerator: usize, denominator: usize) -> Decimal {
    let rank = (sorted.len() * numerator).div_ceil(denominator);
    sorted[rank.saturating_sub(1).min(sorted.len() - 1)]
}

fn confidence_level(sample_count: usize, minimum: usize) -> &'static str {
    if sample_count < minimum {
        "INSUFFICIENT"
    } else if sample_count >= minimum.saturating_mul(4) {
        "HIGH"
    } else if sample_count >= minimum.saturating_mul(2) {
        "MEDIUM"
    } else {
        "LOW"
    }
}

fn recommendation_action(
    enough_comparables: bool,
    difference_percent: Option<Decimal>,
    hold_threshold_percent: Decimal,
) -> &'static str {
    match (enough_comparables, difference_percent) {
        (true, Some(percent)) if percent > hold_threshold_percent => "INCREASE",
        (true, Some(percent)) if percent < -hold_threshold_percent => "DECREASE",
        (true, Some(_)) => "HOLD",
        _ => "INSUFFICIENT_DATA",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn median_and_quartiles_use_sorted_rent_samples() {
        let rents = [
            Decimal::from(1),
            Decimal::from(2),
            Decimal::from(3),
            Decimal::from(4),
        ];

        assert_eq!(median(&rents), Decimal::new(25, 1));
        assert_eq!(quartile(&rents, 1, 4), Decimal::from(1));
        assert_eq!(quartile(&rents, 3, 4), Decimal::from(3));
    }

    #[test]
    fn confidence_never_claims_enough_data_below_the_minimum() {
        assert_eq!(confidence_level(2, 3), "INSUFFICIENT");
        assert_eq!(confidence_level(3, 3), "LOW");
        assert_eq!(confidence_level(6, 3), "MEDIUM");
        assert_eq!(confidence_level(12, 3), "HIGH");
    }

    #[test]
    fn recommendation_action_holds_within_inclusive_configured_threshold() {
        let threshold = Decimal::from(5);

        assert_eq!(
            recommendation_action(true, Some(Decimal::from(5)), threshold),
            "HOLD"
        );
        assert_eq!(
            recommendation_action(true, Some(Decimal::from(-5)), threshold),
            "HOLD"
        );
        assert_eq!(
            recommendation_action(true, Some(Decimal::new(501, 2)), threshold),
            "INCREASE"
        );
        assert_eq!(
            recommendation_action(true, Some(Decimal::new(-501, 2)), threshold),
            "DECREASE"
        );
        assert_eq!(
            recommendation_action(false, Some(Decimal::from(20)), threshold),
            "INSUFFICIENT_DATA"
        );
    }
}
