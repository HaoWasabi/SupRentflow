//! AI gợi ý giá thuê và giá dịch vụ (`/api/ai-pricing`).
//!
//! Kết hợp hai nguồn, theo thứ tự ưu tiên "không lỗ" rồi "giữ chân khách":
//! 1. **Chi phí** (dữ liệu của chủ trọ): dự đoán điện (kWh) và nước (m³) mỗi phòng, chọn giữa hồi quy
//!    tuyến tính và trung bình bằng cách kiểm tra trên các tháng gần nhất. Từ đó tính doanh thu - chi
//!    phí mỗi tháng, tìm tháng biên lợi nhuận dưới mục tiêu và giá phòng cần để đạt mục tiêu.
//! 2. **Thị trường** (`ai_thi_truong`, theo notebook `du_doan_gia_tro_va_dich_vu.py`): Random Forest
//!    hoặc trung vị ước lượng giá chào thuê của từng phòng, học từ phòng của các chủ trọ khác.
//!
//! Quy tắc kết hợp:
//! - Cần tăng vì chi phí: giá mục tiêu không vượt giá thị trường, trừ khi giá thị trường còn thấp hơn
//!   điểm hòa vốn (khi đó lấy mức hòa vốn và cảnh báo).
//! - Không cần tăng vì chi phí nhưng thấp hơn thị trường từ `gapThresholdPct` trở lên: xem xét tăng
//!   tối đa `maxIncreasePct` (mặc định 5% như notebook) và không vượt giá thị trường.
//! - Mỗi đợt tăng không vượt `maxIncreasePct`; cần nhiều hơn thì chia 2 đợt cách nhau 6 tháng.
//! - Cột mốc ưu tiên tháng có nhiều hợp đồng hết hạn (tăng lúc gia hạn).
//! - Đơn giá điện, nước chỉ gợi ý nâng tới đúng giá vốn hiện tại, không cao hơn.
//!
//! Lời giải thích do OpenAI viết là tùy chọn; các insight còn lại tạo từ số liệu đã tính.
use std::{collections::BTreeMap, time::Duration};

use axum::{
    extract::{Query, State},
    routing::get,
    Json, Router,
};
use chrono::{Datelike, Local, NaiveDate};
use rust_decimal::prelude::ToPrimitive;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{FromRow, MySqlPool};

use crate::{
    auth::AuthUser,
    error::{AppError, AppResult},
    modules::{
        ai_thi_truong::{self as market, Evaluation, ModelKind, RoomAction, RoomRow, RoomSuggestion},
        dich_vu::get_dich_vu,
    },
    response::v2,
    state::AppState,
};

/// Hệ số z cho khoảng tin cậy khoảng 80%.
const Z80: f64 = 1.28;
/// Khoảng cách (tháng) giữa hai đợt tăng giá.
const STEP_GAP_MONTHS: i64 = 6;
const ROUND_TO: f64 = 10_000.0;
/// Ngưỡng nhu cầu (tỷ lệ hợp đồng dùng dịch vụ) để ưu tiên một dịch vụ, như notebook.
const DEMAND_THRESHOLD: f64 = 0.5;
/// Cần ít nhất ngần này tháng để tách tập kiểm tra cho dự báo tiêu thụ.
const MIN_MONTHS_FOR_BACKTEST: usize = 6;

pub fn router() -> Router<AppState> {
    Router::new().route("/forecast", get(forecast))
}

// ---------------------------------------------------------------------------
// Tham số
// ---------------------------------------------------------------------------

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ForecastQuery {
    cost_electric: Option<f64>,
    cost_water: Option<f64>,
    fixed_cost_per_room: Option<f64>,
    cost_growth_pct: Option<f64>,
    target_margin_pct: Option<f64>,
    max_increase_pct: Option<f64>,
    gap_threshold_pct: Option<f64>,
    horizon: Option<i64>,
    cost_garbage: Option<f64>,
    cost_wifi: Option<f64>,
    cost_cable: Option<f64>,
    cost_other: Option<f64>,
    lang: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Params {
    /// Giá vốn 1 kWh điện chủ trọ phải trả (đ).
    pub cost_electric: f64,
    /// Giá vốn 1 m³ nước (đ).
    pub cost_water: f64,
    /// Chi phí cố định mỗi phòng mỗi tháng: sửa chữa, khấu hao... (đ).
    pub fixed_cost_per_room: f64,
    pub cost_growth_pct: f64,
    pub target_margin_pct: f64,
    /// Trần tăng mỗi đợt (%).
    pub max_increase_pct: f64,
    /// Chênh lệch tối thiểu so với giá thị trường để đề xuất tăng / giảm (%).
    pub gap_threshold_pct: f64,
    pub horizon: i64,
    /// Chi phí phân bổ mỗi phòng/tháng cho từng dịch vụ (không nhập thì không đánh giá lời/lỗ).
    pub cost_garbage: Option<f64>,
    pub cost_wifi: Option<f64>,
    pub cost_cable: Option<f64>,
    pub cost_other: Option<f64>,
}

fn clamp_or(v: Option<f64>, default: f64, lo: f64, hi: f64) -> f64 {
    v.filter(|x| x.is_finite()).unwrap_or(default).clamp(lo, hi)
}

fn opt_cost(v: Option<f64>) -> Option<f64> {
    v.filter(|x| x.is_finite() && *x >= 0.0).map(|x| x.min(50_000_000.0))
}

impl Params {
    fn from_query(q: &ForecastQuery) -> Self {
        Params {
            cost_electric: clamp_or(q.cost_electric, 3_000.0, 0.0, 100_000.0),
            cost_water: clamp_or(q.cost_water, 15_000.0, 0.0, 200_000.0),
            fixed_cost_per_room: clamp_or(q.fixed_cost_per_room, 300_000.0, 0.0, 50_000_000.0),
            cost_growth_pct: clamp_or(q.cost_growth_pct, 5.0, 0.0, 50.0),
            target_margin_pct: clamp_or(q.target_margin_pct, 10.0, 0.0, 60.0),
            max_increase_pct: clamp_or(q.max_increase_pct, 5.0, 1.0, 30.0),
            gap_threshold_pct: clamp_or(q.gap_threshold_pct, 10.0, 1.0, 50.0),
            horizon: q.horizon.unwrap_or(12).clamp(3, 18),
            cost_garbage: opt_cost(q.cost_garbage),
            cost_wifi: opt_cost(q.cost_wifi),
            cost_cable: opt_cost(q.cost_cable),
            cost_other: opt_cost(q.cost_other),
        }
    }
}

// ---------------------------------------------------------------------------
// Dự báo tiêu thụ: hồi quy tuyến tính hoặc trung bình
// ---------------------------------------------------------------------------


/// Dự báo không được ra ngoài [70% mức thấp nhất, 130% mức cao nhất] đã ghi nhận: tiêu thụ điện nước
/// mỗi phòng không giảm về 0 hay tăng mãi theo đường thẳng.
const CLAMP_LOW: f64 = 0.7;
const CLAMP_HIGH: f64 = 1.3;
/// Tháng có số phòng ghi chỉ số dưới tỷ lệ này so với tháng nhiều nhất bị coi là chưa nhập đủ.
const MIN_COVERAGE: f64 = 0.6;

#[derive(Debug, Clone)]
pub struct Fit {
    x0: f64,
    intercept: f64,
    slope: f64,
    /// Độ lệch chuẩn của phần dư (0 nếu quá ít điểm).
    std: f64,
    lo: f64,
    hi: f64,
    pub n: usize,
}

impl Fit {
    pub fn predict(&self, x: f64) -> f64 {
        (self.intercept + self.slope * (x - self.x0)).clamp(self.lo, self.hi)
    }
}

fn median_of(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}

fn bounds(points: &[(f64, f64)]) -> (f64, f64) {
    let min = points.iter().map(|p| p.1).fold(f64::MAX, f64::min);
    let max = points.iter().map(|p| p.1).fold(f64::MIN, f64::max);
    ((min * CLAMP_LOW).max(0.0), max * CLAMP_HIGH)
}

fn residual_std(points: &[(f64, f64)], x0: f64, intercept: f64, slope: f64, dof: usize) -> f64 {
    if points.len() <= dof {
        return 0.0;
    }
    let sse: f64 = points.iter().map(|p| (p.1 - (intercept + slope * (p.0 - x0))).powi(2)).sum();
    (sse / (points.len() - dof) as f64).sqrt()
}

/// Đường phẳng bằng trung bình (baseline, tương đương `DummyRegressor` của notebook).
pub fn fit_mean(points: &[(f64, f64)]) -> Option<Fit> {
    let n = points.len();
    if n == 0 {
        return None;
    }
    let x0 = points[0].0;
    let mean = points.iter().map(|p| p.1).sum::<f64>() / n as f64;
    let (lo, hi) = bounds(points);
    let std = residual_std(points, x0, mean, 0.0, 1);
    Some(Fit { x0, intercept: mean, slope: 0.0, std, lo, hi, n })
}

/// Xu hướng tuyến tính Theil–Sen: độ dốc là trung vị độ dốc của mọi cặp điểm, nên một tháng bất
/// thường không kéo lệch cả đường. Dưới 3 điểm thì dùng trung bình, không suy ra xu hướng từ 1-2 điểm.
pub fn fit(points: &[(f64, f64)]) -> Option<Fit> {
    let n = points.len();
    if n < 3 {
        return fit_mean(points).map(|f| Fit { std: 0.0, ..f });
    }
    let x0 = points[0].0;
    let mut slopes = Vec::with_capacity(n * (n - 1) / 2);
    for i in 0..n {
        for j in i + 1..n {
            let dx = points[j].0 - points[i].0;
            if dx != 0.0 {
                slopes.push((points[j].1 - points[i].1) / dx);
            }
        }
    }
    if slopes.is_empty() {
        return fit_mean(points);
    }
    let slope = median_of(slopes);
    let intercept = median_of(points.iter().map(|p| p.1 - slope * (p.0 - x0)).collect());
    let (lo, hi) = bounds(points);
    let std = residual_std(points, x0, intercept, slope, 2);
    Some(Fit { x0, intercept, slope, std, lo, hi, n })
}

/// Đánh dấu tháng chưa nhập đủ chỉ số (ít phòng hơn `MIN_COVERAGE` so với tháng nhiều phòng nhất).
fn mark_incomplete(history: &mut [(i64, HistoryPoint)], occupied_rooms: i64) {
    let max_rooms = history
        .iter()
        .filter_map(|(_, h)| h.rooms_with_readings)
        .max()
        .unwrap_or(0)
        .max(occupied_rooms);
    for (_, h) in history.iter_mut() {
        if let Some(r) = h.rooms_with_readings {
            h.incomplete = (r as f64) < MIN_COVERAGE * max_rooms as f64;
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrendEval {
    /// `linear` | `mean`
    pub model: &'static str,
    pub mae: f64,
    pub baseline_mae: f64,
    pub holdout_months: usize,
}

fn mae_on(f: &Fit, pts: &[(f64, f64)]) -> f64 {
    pts.iter().map(|p| (p.1 - f.predict(p.0).max(0.0)).abs()).sum::<f64>() / pts.len() as f64
}

/// Đánh giá trên giai đoạn tương lai (các tháng cuối) như notebook khuyến nghị cho dữ liệu theo
/// thời gian, chọn mô hình MAE thấp hơn rồi huấn luyện lại trên toàn bộ.
pub fn select_trend(points: &[(f64, f64)]) -> (Option<Fit>, Option<TrendEval>) {
    let n = points.len();
    if n < MIN_MONTHS_FOR_BACKTEST {
        return (fit(points), None);
    }
    let h = (n / 4).max(2);
    let (train, test) = points.split_at(n - h);
    let (Some(lin), Some(mean)) = (fit(train), fit_mean(train)) else {
        return (fit(points), None);
    };
    let (mae_l, mae_m) = (mae_on(&lin, test), mae_on(&mean, test));
    if mae_l < mae_m {
        (fit(points), Some(TrendEval { model: "linear", mae: mae_l, baseline_mae: mae_m, holdout_months: h }))
    } else {
        (fit_mean(points), Some(TrendEval { model: "mean", mae: mae_m, baseline_mae: mae_m, holdout_months: h }))
    }
}

// ---------------------------------------------------------------------------
// Tháng
// ---------------------------------------------------------------------------

fn ord(year: i64, month: i64) -> i64 {
    year * 12 + (month - 1)
}

fn label(o: i64) -> String {
    format!("{:04}-{:02}", o.div_euclid(12), o.rem_euclid(12) + 1)
}

// ---------------------------------------------------------------------------
// Kết quả
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPoint {
    pub month: String,
    pub avg_rent: Option<f64>,
    pub electric_price: Option<f64>,
    pub water_price: Option<f64>,
    pub kwh_per_room: Option<f64>,
    pub m3_per_room: Option<f64>,
    /// Số phòng có chỉ số điện nước trong tháng.
    pub rooms_with_readings: Option<i64>,
    /// Tháng chưa nhập đủ chỉ số: vẫn hiển thị nhưng không dùng để dự báo.
    pub incomplete: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForecastPoint {
    pub month: String,
    pub kwh: f64,
    pub kwh_low: f64,
    pub kwh_high: f64,
    pub m3: f64,
    pub m3_low: f64,
    pub m3_high: f64,
    pub revenue: f64,
    pub cost: f64,
    pub margin: f64,
    pub margin_pct: f64,
    /// Giá phòng áp dụng tháng này theo kế hoạch gợi ý (bằng giá hiện tại nếu chưa tới cột mốc).
    pub planned_rent: f64,
    /// Biên lợi nhuận nếu làm theo kế hoạch gợi ý.
    pub planned_margin_pct: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub month: String,
    pub rent: f64,
    pub increase_pct: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recommendation {
    /// `raise` | `hold` | `insufficient_data`
    pub action: &'static str,
    pub current_rent: f64,
    pub trigger_month: Option<String>,
    pub milestone_month: Option<String>,
    pub suggested_rent: Option<f64>,
    pub increase_pct: Option<f64>,
    pub steps: Vec<Step>,
    /// Giá cần để đạt biên mục tiêu, chưa tính giới hạn thị trường / giữ chân khách.
    pub required_rent: Option<f64>,
    /// Giá phòng tối thiểu để không lỗ trong suốt kỳ dự báo.
    pub break_even_rent: Option<f64>,
    /// Giá thị trường ước lượng trung bình của các phòng đang cho thuê.
    pub market_rent: Option<f64>,
    pub market_gap_pct: Option<f64>,
    pub tenant_bill_increase_pct: Option<f64>,
    pub suggested_electric_price: Option<f64>,
    pub suggested_water_price: Option<f64>,
    pub contracts_expiring_at_milestone: i64,
    /// `low` | `medium` | `high`, theo số tháng có chỉ số thực tế.
    pub confidence: &'static str,
    pub reasons: Vec<String>,
}

/// Dữ liệu nền cho `analyze`.
pub struct Base {
    pub rooms: i64,
    pub rent: f64,
    pub electric_price: f64,
    pub water_price: f64,
    /// Tháng bắt đầu dự báo (thứ tự tháng).
    pub start_ord: i64,
    /// Số hợp đồng hết hạn theo tháng.
    pub expiring: BTreeMap<i64, i64>,
    pub market_rent: Option<f64>,
}

fn round_up(v: f64) -> f64 {
    (v / ROUND_TO).ceil() * ROUND_TO
}

fn round_down(v: f64) -> f64 {
    (v / ROUND_TO).floor() * ROUND_TO
}

fn pct(from: f64, to: f64) -> f64 {
    if from > 0.0 {
        (to / from - 1.0) * 100.0
    } else {
        0.0
    }
}

/// Giá phòng áp dụng tại tháng `o` theo danh sách các đợt tăng (đã sắp theo thời gian).
fn rent_at(base_rent: f64, steps: &[(i64, f64)], o: i64) -> f64 {
    steps.iter().rev().find(|(so, _)| *so <= o).map(|s| s.1).unwrap_or(base_rent)
}

/// Tháng có nhiều hợp đồng hết hạn nhất trong `ords[..=deadline]` (hòa thì lấy tháng sớm hơn).
fn pick_milestone(ords: &[i64], deadline: usize, expiring: &BTreeMap<i64, i64>) -> Option<usize> {
    let mut best: Option<(usize, i64)> = None;
    for (i, o) in ords.iter().enumerate().take(deadline + 1) {
        let n = expiring.get(o).copied().unwrap_or(0);
        if n > 0 && best.map_or(true, |(_, b)| n > b) {
            best = Some((i, n));
        }
    }
    best.map(|b| b.0)
}

/// Chia mức tăng thành tối đa 2 đợt, mỗi đợt không vượt `cap_pct`.
/// Trả về (các đợt, có bị giới hạn không, 2 đợt vẫn chưa đủ không).
fn plan_steps(rent: f64, goal: f64, cap_pct: f64, milestone: i64) -> (Vec<(i64, f64)>, bool, bool) {
    let cap = 1.0 + cap_pct / 100.0;
    if goal <= rent * cap {
        return (vec![(milestone, goal)], false, false);
    }
    let step1 = round_down(rent * cap).max(rent);
    let more = goal > step1 * cap;
    let step2 = if more { round_down(step1 * cap) } else { goal };
    (vec![(milestone, step1), (milestone + STEP_GAP_MONTHS, step2)], true, more)
}

/// Tính dự báo và gợi ý. Hàm thuần, không đọc DB.
pub fn analyze(
    p: &Params,
    base: &Base,
    kwh: Option<&Fit>,
    m3: Option<&Fit>,
) -> (Vec<ForecastPoint>, Recommendation) {
    let confidence = match kwh.map(|f| f.n).unwrap_or(0) {
        0..=3 => "low",
        4..=7 => "medium",
        _ => "high",
    };
    let market_gap = base.market_rent.filter(|_| base.rent > 0.0).map(|m| pct(base.rent, m));
    let mut rec = Recommendation {
        action: "insufficient_data",
        current_rent: base.rent,
        trigger_month: None,
        milestone_month: None,
        suggested_rent: None,
        increase_pct: None,
        steps: vec![],
        required_rent: None,
        break_even_rent: None,
        market_rent: base.market_rent,
        market_gap_pct: market_gap,
        tenant_bill_increase_pct: None,
        suggested_electric_price: None,
        suggested_water_price: None,
        contracts_expiring_at_milestone: 0,
        confidence,
        reasons: vec![],
    };
    let (Some(kf), Some(mf)) = (kwh, m3) else {
        rec.reasons.push("no_consumption".into());
        return (vec![], rec);
    };
    if base.rooms == 0 || base.rent <= 0.0 {
        rec.reasons.push("no_active_contract".into());
        return (vec![], rec);
    }

    struct Raw {
        ord: i64,
        kwh: f64,
        m3: f64,
        util_rev: f64,
        cost: f64,
    }
    let raw: Vec<Raw> = (1..=p.horizon)
        .map(|k| {
            let o = base.start_ord + k - 1;
            let x = o as f64;
            let kwh_v = kf.predict(x).max(0.0);
            let m3_v = mf.predict(x).max(0.0);
            let growth = (1.0 + p.cost_growth_pct / 100.0).powf(k as f64 / 12.0);
            Raw {
                ord: o,
                kwh: kwh_v,
                m3: m3_v,
                util_rev: base.electric_price * kwh_v + base.water_price * m3_v,
                cost: (p.cost_electric * kwh_v + p.cost_water * m3_v + p.fixed_cost_per_room) * growth,
            }
        })
        .collect();
    let ords: Vec<i64> = raw.iter().map(|r| r.ord).collect();

    let target = p.target_margin_pct / 100.0;
    let margin_pct_of = |rent: f64, r: &Raw| {
        let revenue = rent + r.util_rev;
        if revenue > 0.0 { (revenue - r.cost) / revenue } else { 0.0 }
    };
    let break_even = round_up(raw.iter().map(|r| r.cost - r.util_rev).fold(f64::MIN, f64::max).max(0.0));
    rec.break_even_rent = Some(break_even);
    let loss_now = base.rent + raw[0].util_rev < raw[0].cost;

    // (giá mục tiêu, hạn chót để tăng, tăng vì chi phí hay vì thị trường)
    let mut goal: Option<(f64, usize, bool)> = None;
    let trigger_idx = raw.iter().position(|r| margin_pct_of(base.rent, r) < target);
    if let Some(ti) = trigger_idx {
        rec.trigger_month = Some(label(raw[ti].ord));
        // Giá phòng cần có để từ tháng kích hoạt trở đi luôn đạt biên mục tiêu.
        let required = raw[ti..]
            .iter()
            .map(|r| r.cost / (1.0 - target) - r.util_rev)
            .fold(f64::MIN, f64::max);
        if required > base.rent {
            let mut g = round_up(required);
            rec.required_rent = Some(g);
            if let Some(m) = base.market_rent.filter(|m| g > *m) {
                rec.reasons.push("required_above_market".into());
                if break_even > m {
                    rec.reasons.push("breakeven_above_market".into());
                }
                g = round_down(m).max(break_even);
            }
            if g > base.rent {
                goal = Some((g, ti, true));
            } else {
                rec.reasons.push("hold_for_retention".into());
            }
        }
    } else {
        rec.reasons.push("margin_above_target".into());
    }

    if goal.is_none() {
        if let (Some(m), Some(gap)) = (base.market_rent, market_gap) {
            if gap >= p.gap_threshold_pct {
                let g = round_down(m.min(base.rent * (1.0 + p.max_increase_pct / 100.0)));
                if g > base.rent {
                    rec.reasons.push("below_market".into());
                    goal = Some((g, raw.len() - 1, false));
                }
            }
        }
    }
    if market_gap.is_some_and(|g| g <= -p.gap_threshold_pct) {
        rec.reasons.push("above_market".into());
    }

    let mut steps_ord: Vec<(i64, f64)> = vec![];
    if let Some((g, deadline, cost_driven)) = goal {
        rec.action = "raise";
        let mi = if loss_now {
            0
        } else {
            pick_milestone(&ords, deadline, &base.expiring).unwrap_or(if cost_driven { deadline } else { 0 })
        };
        let milestone = ords[mi];
        rec.milestone_month = Some(label(milestone));
        rec.contracts_expiring_at_milestone = base.expiring.get(&milestone).copied().unwrap_or(0);

        let (steps, capped, more) = plan_steps(base.rent, g, p.max_increase_pct, milestone);
        if capped {
            rec.reasons.push("capped_for_retention".into());
        }
        if more {
            rec.reasons.push("needs_more_than_two_steps".into());
        }
        steps_ord = steps;
        let mut prev = base.rent;
        for (o, r) in &steps_ord {
            rec.steps.push(Step { month: label(*o), rent: *r, increase_pct: pct(prev, *r) });
            prev = *r;
        }
        let final_rent = steps_ord.last().map(|s| s.1).unwrap_or(base.rent);
        rec.suggested_rent = Some(final_rent);
        rec.increase_pct = Some(pct(base.rent, final_rent));
        let bill_now = base.rent + raw[0].util_rev;
        if bill_now > 0.0 {
            rec.tenant_bill_increase_pct = Some((final_rent - base.rent) / bill_now * 100.0);
        }
        if loss_now {
            rec.reasons.push("loss_now".into());
        }
    } else {
        rec.action = "hold";
    }

    // Điện, nước: chỉ gợi ý nâng tới đúng giá vốn hiện tại (không thu cao hơn giá mua vào).
    if base.electric_price < p.cost_electric {
        rec.suggested_electric_price = Some(p.cost_electric.ceil());
        rec.reasons.push("electric_below_cost".into());
    }
    if base.water_price < p.cost_water {
        rec.suggested_water_price = Some(p.cost_water.ceil());
        rec.reasons.push("water_below_cost".into());
    }

    let sd_k = kf.std * Z80;
    let sd_m = mf.std * Z80;
    let points = raw
        .iter()
        .map(|r| {
            let planned = rent_at(base.rent, &steps_ord, r.ord);
            let revenue = base.rent + r.util_rev;
            ForecastPoint {
                month: label(r.ord),
                kwh: r.kwh,
                kwh_low: (r.kwh - sd_k).max(0.0),
                kwh_high: r.kwh + sd_k,
                m3: r.m3,
                m3_low: (r.m3 - sd_m).max(0.0),
                m3_high: r.m3 + sd_m,
                revenue,
                cost: r.cost,
                margin: revenue - r.cost,
                margin_pct: margin_pct_of(base.rent, r) * 100.0,
                planned_rent: planned,
                planned_margin_pct: margin_pct_of(planned, r) * 100.0,
            }
        })
        .collect();
    (points, rec)
}

// ---------------------------------------------------------------------------
// Đề xuất dịch vụ (mục 5 của notebook)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceSuggestion {
    /// `garbage` | `wifi` | `cable` | `other`
    pub key: &'static str,
    pub current_fee: f64,
    pub cost: Option<f64>,
    /// Tỷ lệ hợp đồng đang hiệu lực có dùng dịch vụ (thay cho khảo sát nhu cầu).
    pub demand: Option<f64>,
    /// `not_priority` | `survey_optional` | `enter_cost` | `review_cost` | `keep`
    pub recommendation: &'static str,
}

pub fn suggest_service(key: &'static str, fee: f64, cost: Option<f64>, demand: Option<f64>) -> ServiceSuggestion {
    let recommendation = match (demand, cost) {
        (None, _) => "not_priority",
        (Some(d), _) if d < DEMAND_THRESHOLD => "not_priority",
        _ if fee <= 0.0 => "survey_optional",
        (_, None) => "enter_cost",
        (_, Some(c)) if fee <= c => "review_cost",
        _ => "keep",
    };
    ServiceSuggestion { key, current_fee: fee, cost, demand, recommendation }
}

// ---------------------------------------------------------------------------
// Mô hình thị trường
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketResult {
    pub available: bool,
    /// `not_enough_rooms` khi chưa đủ phòng để huấn luyện.
    pub reason: Option<&'static str>,
    pub training_rooms: usize,
    pub min_rooms: usize,
    pub evaluation: Option<Evaluation>,
    pub rooms: Vec<RoomSuggestion>,
}

/// Huấn luyện trên phòng của chủ trọ khác, dự đoán cho phòng của chủ trọ hiện tại (ngoài mẫu).
pub fn run_market(training: Vec<RoomRow>, own: Vec<RoomRow>, p: &Params) -> MarketResult {
    let training_rooms = training.len();
    let Some(ev) = market::evaluate(&training) else {
        return MarketResult {
            available: false,
            reason: Some("not_enough_rooms"),
            training_rooms,
            min_rooms: market::MIN_ROWS,
            evaluation: None,
            rooms: vec![],
        };
    };
    let model = market::fit(ev.chosen, &training);
    let rooms = own
        .iter()
        .map(|r| market::suggest(r, model.predict(r), p.gap_threshold_pct, p.max_increase_pct))
        .collect();
    MarketResult { available: true, reason: None, training_rooms, min_rooms: market::MIN_ROWS, evaluation: Some(ev), rooms }
}

// ---------------------------------------------------------------------------
// Insight tự sinh từ kết quả (mục 6 của notebook)
// ---------------------------------------------------------------------------

fn vnd(v: f64) -> String {
    let s = (v.round() as i64).abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    format!("{}{}đ", if v < 0.0 { "-" } else { "" }, out)
}

fn insights(
    vi: bool,
    kwh_eval: Option<&TrendEval>,
    m3_eval: Option<&TrendEval>,
    market: &MarketResult,
    services: &[ServiceSuggestion],
) -> Vec<String> {
    let t = |a: String, b: String| if vi { a } else { b };
    let mut out = vec![];
    for (name_vi, name_en, unit, ev) in [("điện", "Electricity", "kWh", kwh_eval), ("nước", "Water", "m³", m3_eval)] {
        match ev {
            Some(e) => {
                let model_vi = if e.model == "linear" { "xu hướng tuyến tính" } else { "trung bình" };
                let model_en = if e.model == "linear" { "linear trend" } else { "mean" };
                out.push(t(
                    format!("Dự báo {name_vi}: chọn {model_vi}, sai số MAE {:.1} {unit}/phòng trên {} tháng gần nhất (trung bình: {:.1}).", e.mae, e.holdout_months, e.baseline_mae),
                    format!("{name_en} forecast: {model_en} chosen, MAE {:.1} {unit}/room on the last {} months (mean baseline: {:.1}).", e.mae, e.holdout_months, e.baseline_mae),
                ));
            }
            None => out.push(t(
                format!("Dự báo {name_vi}: cần ít nhất {MIN_MONTHS_FOR_BACKTEST} tháng chỉ số để kiểm tra độ chính xác."),
                format!("{name_en} forecast: at least {MIN_MONTHS_FOR_BACKTEST} months of readings are needed to check accuracy."),
            )),
        }
    }
    if let Some(ev) = &market.evaluation {
        let best = &ev.scores[0];
        let name = match ev.chosen {
            ModelKind::RandomForest => "Random Forest",
            ModelKind::Median => if vi { "trung vị" } else { "median" },
        };
        out.push(t(
            format!("Giá thị trường: mô hình {name}, MAE {}/tháng trên {} phòng kiểm tra; giá chào thuê trung vị {}.", vnd(best.mae), ev.test_rows, vnd(ev.median_price)),
            format!("Market price: {name} model, MAE {}/month on {} test rooms; median asking price {}.", vnd(best.mae), ev.test_rows, vnd(ev.median_price)),
        ));
        let count = |a: RoomAction| market.rooms.iter().filter(|r| r.recommendation == a).count();
        let total = market.rooms.len().max(1) as f64;
        for (a, vi_l, en_l) in [
            (RoomAction::ConsiderRaise, "Xem xét tăng", "Consider raising"),
            (RoomAction::Hold, "Giữ giá", "Hold"),
            (RoomAction::ConsiderLowerOrHold, "Xem xét giảm / giữ", "Consider lowering / hold"),
        ] {
            let c = count(a);
            if c > 0 {
                let share = c as f64 / total * 100.0;
                out.push(t(format!("{vi_l}: {c} phòng ({share:.0}%)."), format!("{en_l}: {c} rooms ({share:.0}%).")));
            }
        }
    } else {
        out.push(t(
            format!("Chưa ước lượng giá thị trường: cần ít nhất {} phòng của chủ trọ khác, hiện có {}.", market.min_rooms, market.training_rooms),
            format!("No market estimate yet: needs at least {} rooms from other landlords, currently {}.", market.min_rooms, market.training_rooms),
        ));
    }
    let service_name = |k: &str| match (k, vi) {
        ("garbage", true) => "rác",
        ("garbage", false) => "garbage",
        ("cable", true) => "truyền hình cáp",
        ("cable", false) => "cable TV",
        ("other", true) => "dịch vụ khác",
        ("other", false) => "other",
        _ => "wifi",
    };
    let survey: Vec<&str> = services
        .iter()
        .filter(|s| s.recommendation == "survey_optional")
        .map(|s| service_name(s.key))
        .collect();
    if !survey.is_empty() {
        out.push(t(
            format!("Dịch vụ nên khảo sát triển khai tự chọn: {}.", survey.join(", ")),
            format!("Services worth surveying as optional: {}.", survey.join(", ")),
        ));
    }
    out
}

// ---------------------------------------------------------------------------
// Truy vấn dữ liệu
// ---------------------------------------------------------------------------

#[derive(FromRow)]
struct RentRow {
    nam: i64,
    thang: i64,
    rent: Option<f64>,
}

#[derive(FromRow)]
struct PriceRow {
    nam: i64,
    thang: i64,
    elec: Option<f64>,
    water: Option<f64>,
}

#[derive(FromRow)]
struct UsageRow {
    nam: i64,
    thang: i64,
    kwh: Option<f64>,
    m3: Option<f64>,
    rooms: i64,
}

#[derive(FromRow)]
struct ContractSummary {
    rooms: i64,
    rent: Option<f64>,
}

#[derive(FromRow)]
struct Adoption {
    total: i64,
    rac: i64,
    wifi: i64,
    cap: i64,
    khac: i64,
}

#[derive(FromRow)]
struct RoomDb {
    ma_phong: i32,
    ten_phong: Option<String>,
    ma_quan_ly: Option<i32>,
    dia_chi: Option<String>,
    loai_phong: Option<String>,
    vat_dung: Option<String>,
    area: Option<f64>,
    occupants: Option<f64>,
    price: Option<f64>,
    contract_rent: Option<f64>,
}

impl RoomDb {
    fn into_row(self) -> RoomRow {
        let (ward, district) = market::parse_address(self.dia_chi.as_deref());
        RoomRow {
            room_id: self.ma_phong,
            name: self.ten_phong,
            group: market::group_key(self.ma_quan_ly.unwrap_or(0), self.dia_chi.as_deref()),
            area: self.area,
            occupants: self.occupants,
            room_type: self.loai_phong.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()),
            district,
            ward,
            mezzanine: market::mezzanine(self.vat_dung.as_deref()),
            asking_price: self.price.unwrap_or(0.0),
            contract_rent: self.contract_rent,
        }
    }
}

const ACTIVE_CONTRACT: &str = "ma_quan_ly = ? AND trang_thai = 'hoatDong' AND ngay_thanh_ly IS NULL \
     AND (ngay_ket_thuc IS NULL OR ngay_ket_thuc >= CURDATE())";

const ROOM_SELECT: &str = "SELECT p.ma_phong, p.ten_phong, p.ma_quan_ly, p.dia_chi, p.loai_phong, p.vat_dung, \
       CAST(p.chieu_dai * p.chieu_rong AS DOUBLE) AS area, \
       CAST(p.so_luong_khach_toi_da AS DOUBLE) AS occupants, \
       CAST(p.gia_thue_co_ban AS DOUBLE) AS price, \
       (SELECT CAST(c.tien_phong AS DOUBLE) FROM hop_dong_phong c \
         WHERE c.ma_phong = p.ma_phong AND c.trang_thai = 'hoatDong' AND c.ngay_thanh_ly IS NULL \
           AND (c.ngay_ket_thuc IS NULL OR c.ngay_ket_thuc >= CURDATE()) \
         ORDER BY c.ngay_bat_dau DESC LIMIT 1) AS contract_rent \
     FROM phong p \
     WHERE (p.trang_thai IS NULL OR p.trang_thai <> 'daXoa') AND p.gia_thue_co_ban > 0";

async fn load_history(db: &MySqlPool, user_id: i32) -> AppResult<BTreeMap<i64, HistoryPoint>> {
    let mut map: BTreeMap<i64, HistoryPoint> = BTreeMap::new();
    let entry = |map: &mut BTreeMap<i64, HistoryPoint>, y: i64, m: i64| -> i64 {
        let o = ord(y, m);
        map.entry(o).or_insert_with(|| HistoryPoint { month: label(o), ..Default::default() });
        o
    };

    let rents: Vec<RentRow> = sqlx::query_as(
        "SELECT CAST(h.nam AS SIGNED) AS nam, CAST(h.thang AS SIGNED) AS thang, \
                CAST(AVG(h.tien_phong) AS DOUBLE) AS rent \
         FROM hoa_don h JOIN hop_dong_phong c ON c.ma_hop_dong_phong = h.ma_hop_dong_phong \
         WHERE c.ma_quan_ly = ? AND h.trang_thai <> 'DA_XOA' AND h.nam IS NOT NULL \
           AND h.thang BETWEEN 1 AND 12 AND h.tien_phong IS NOT NULL \
         GROUP BY h.nam, h.thang ORDER BY h.nam DESC, h.thang DESC LIMIT 24",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    for r in rents {
        let o = entry(&mut map, r.nam, r.thang);
        map.get_mut(&o).unwrap().avg_rent = r.rent;
    }

    let prices: Vec<PriceRow> = sqlx::query_as(
        "SELECT CAST(h.nam AS SIGNED) AS nam, CAST(h.thang AS SIGNED) AS thang, \
                CAST(AVG(CASE WHEN d.ten_dich_vu LIKE 'Tiền điện%' THEN d.don_gia END) AS DOUBLE) AS elec, \
                CAST(AVG(CASE WHEN d.ten_dich_vu LIKE 'Tiền nước%' THEN d.don_gia END) AS DOUBLE) AS water \
         FROM hoa_don h \
         JOIN hop_dong_phong c ON c.ma_hop_dong_phong = h.ma_hop_dong_phong \
         JOIN chi_tiet_hoa_don d ON d.ma_hoa_don = h.ma_hoa_don \
         WHERE c.ma_quan_ly = ? AND h.trang_thai <> 'DA_XOA' AND h.nam IS NOT NULL \
           AND h.thang BETWEEN 1 AND 12 \
         GROUP BY h.nam, h.thang ORDER BY h.nam DESC, h.thang DESC LIMIT 24",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    for r in prices {
        let o = entry(&mut map, r.nam, r.thang);
        let e = map.get_mut(&o).unwrap();
        e.electric_price = r.elec;
        e.water_price = r.water;
    }

    let usage: Vec<UsageRow> = sqlx::query_as(
        // Tính năm/tháng trong bảng con rồi nhóm theo đúng cột đó, để hợp lệ với
        // sql_mode=ONLY_FULL_GROUP_BY (mặc định của MySQL 8).
        "SELECT u.nam, u.thang, \
                CAST(SUM(u.kwh) AS DOUBLE) AS kwh, CAST(SUM(u.m3) AS DOUBLE) AS m3, \
                COUNT(DISTINCT u.ma_phong) AS rooms \
         FROM ( \
             SELECT CAST(YEAR(s.thang_nam) AS SIGNED) AS nam, CAST(MONTH(s.thang_nam) AS SIGNED) AS thang, \
                    s.chi_so_dien_moi - s.chi_so_dien_cu AS kwh, \
                    s.chi_so_nuoc_moi - s.chi_so_nuoc_cu AS m3, \
                    s.phong_ma_phong AS ma_phong \
             FROM su_dung_dich_vu s JOIN phong p ON p.ma_phong = s.phong_ma_phong \
             WHERE p.ma_quan_ly = ? AND s.trang_thai = 'hoatDong' AND s.thang_nam IS NOT NULL \
               AND s.chi_so_dien_moi IS NOT NULL AND s.chi_so_dien_cu IS NOT NULL \
               AND s.chi_so_nuoc_moi IS NOT NULL AND s.chi_so_nuoc_cu IS NOT NULL \
         ) u \
         GROUP BY u.nam, u.thang ORDER BY u.nam DESC, u.thang DESC LIMIT 24",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    for r in usage {
        if r.rooms <= 0 {
            continue;
        }
        let o = entry(&mut map, r.nam, r.thang);
        let e = map.get_mut(&o).unwrap();
        e.kwh_per_room = r.kwh.map(|v| v / r.rooms as f64);
        e.m3_per_room = r.m3.map(|v| v / r.rooms as f64);
        e.rooms_with_readings = Some(r.rooms);
    }
    Ok(map)
}

/// Số phòng đang thuê, giá phòng trung bình, số hợp đồng hết hạn theo tháng và tỷ lệ dùng dịch vụ.
async fn load_contracts(db: &MySqlPool, user_id: i32) -> AppResult<(ContractSummary, BTreeMap<i64, i64>, Adoption)> {
    let summary: ContractSummary = sqlx::query_as(&format!(
        "SELECT COUNT(DISTINCT ma_phong) AS rooms, CAST(AVG(tien_phong) AS DOUBLE) AS rent \
         FROM hop_dong_phong WHERE {ACTIVE_CONTRACT}"
    ))
    .bind(user_id)
    .fetch_one(db)
    .await?;
    let ends: Vec<(NaiveDate,)> = sqlx::query_as(&format!(
        "SELECT ngay_ket_thuc FROM hop_dong_phong WHERE {ACTIVE_CONTRACT} AND ngay_ket_thuc IS NOT NULL"
    ))
    .bind(user_id)
    .fetch_all(db)
    .await?;
    let mut expiring: BTreeMap<i64, i64> = BTreeMap::new();
    for (d,) in ends {
        *expiring.entry(ord(d.year() as i64, d.month() as i64)).or_insert(0) += 1;
    }
    let adoption: Adoption = sqlx::query_as(&format!(
        "SELECT COUNT(*) AS total, \
                CAST(COALESCE(SUM(dv_rac = 1), 0) AS SIGNED) AS rac, \
                CAST(COALESCE(SUM(dv_wifi = 1), 0) AS SIGNED) AS wifi, \
                CAST(COALESCE(SUM(dv_cap = 1), 0) AS SIGNED) AS cap, \
                CAST(COALESCE(SUM(dv_khac = 1), 0) AS SIGNED) AS khac \
         FROM hop_dong_phong WHERE {ACTIVE_CONTRACT}"
    ))
    .bind(user_id)
    .fetch_one(db)
    .await?;
    Ok((summary, expiring, adoption))
}

/// (phòng của chủ trọ hiện tại, phòng của chủ trọ khác dùng để huấn luyện).
async fn load_rooms(db: &MySqlPool, user_id: i32) -> AppResult<(Vec<RoomRow>, Vec<RoomRow>)> {
    let own: Vec<RoomDb> = sqlx::query_as(&format!("{ROOM_SELECT} AND p.ma_quan_ly = ? ORDER BY p.ma_phong"))
        .bind(user_id)
        .fetch_all(db)
        .await?;
    // Notebook bỏ dòng thiếu giá hoặc diện tích; chỉ áp dụng cho dữ liệu huấn luyện.
    let others: Vec<RoomDb> = sqlx::query_as(&format!(
        "{ROOM_SELECT} AND (p.ma_quan_ly IS NULL OR p.ma_quan_ly <> ?) \
         AND p.chieu_dai > 0 AND p.chieu_rong > 0 ORDER BY p.ma_phong DESC LIMIT {}",
        market::MAX_TRAIN_ROWS
    ))
    .bind(user_id)
    .fetch_all(db)
    .await?;
    Ok((
        own.into_iter().map(RoomDb::into_row).collect(),
        others.into_iter().map(RoomDb::into_row).collect(),
    ))
}

// ---------------------------------------------------------------------------
// Handler
// ---------------------------------------------------------------------------

async fn forecast(
    State(s): State<AppState>,
    user: AuthUser,
    Query(q): Query<ForecastQuery>,
) -> AppResult<Json<Value>> {
    let params = Params::from_query(&q);
    let vi = q.lang.as_deref() != Some("en");

    let all = load_history(&s.db, user.id).await?;
    // Chỉ giữ 12 tháng gần nhất để vẽ và để dự báo phản ánh xu hướng mới.
    let skip = all.len().saturating_sub(12);
    let mut history: Vec<(i64, HistoryPoint)> = all.into_iter().skip(skip).collect();
    let (summary, expiring, adoption) = load_contracts(&s.db, user.id).await?;
    mark_incomplete(&mut history, summary.rooms);

    let usable = || history.iter().filter(|(_, h)| !h.incomplete);
    let kwh_pts: Vec<(f64, f64)> = usable().filter_map(|(o, h)| h.kwh_per_room.map(|v| (*o as f64, v))).collect();
    let m3_pts: Vec<(f64, f64)> = usable().filter_map(|(o, h)| h.m3_per_room.map(|v| (*o as f64, v))).collect();
    let (kwh_fit, kwh_eval) = select_trend(&kwh_pts);
    let (m3_fit, m3_eval) = select_trend(&m3_pts);
    let (own_rooms, training) = load_rooms(&s.db, user.id).await?;

    // Huấn luyện Random Forest tốn CPU: chạy ngoài luồng async.
    let p2 = params.clone();
    let market_res = tokio::task::spawn_blocking(move || run_market(training, own_rooms, &p2))
        .await
        .map_err(|e| AppError::internal(format!("Lỗi mô hình giá thị trường: {e}")))?;
    let occupied: Vec<f64> = market_res.rooms.iter().filter(|r| r.has_contract).map(|r| r.predicted_price).collect();
    let market_rent = (!occupied.is_empty()).then(|| occupied.iter().sum::<f64>() / occupied.len() as f64);

    let prices = get_dich_vu(&s.db).await?;
    let to_f = |d: Option<rust_decimal::Decimal>| d.and_then(|v| v.to_f64()).unwrap_or(0.0);
    let today = Local::now().date_naive();
    let base = Base {
        rooms: summary.rooms,
        rent: summary.rent.unwrap_or(0.0),
        electric_price: to_f(prices.don_gia_dien),
        water_price: to_f(prices.don_gia_nuoc),
        start_ord: ord(today.year() as i64, today.month() as i64) + 1,
        expiring,
        market_rent,
    };

    let demand = |n: i64| (adoption.total > 0).then(|| n as f64 / adoption.total as f64);
    let services = vec![
        suggest_service("garbage", to_f(prices.don_gia_rac), params.cost_garbage, demand(adoption.rac)),
        suggest_service("wifi", to_f(prices.don_gia_wifi), params.cost_wifi, demand(adoption.wifi)),
        suggest_service("cable", to_f(prices.don_gia_cap), params.cost_cable, demand(adoption.cap)),
        suggest_service("other", to_f(prices.don_gia_khac), params.cost_other, demand(adoption.khac)),
    ];

    let (points, rec) = analyze(&params, &base, kwh_fit.as_ref(), m3_fit.as_ref());
    let mut insight_list: Vec<String> = history
        .iter()
        .filter(|(_, h)| h.incomplete)
        .map(|(_, h)| {
            let n = h.rooms_with_readings.unwrap_or(0);
            if vi {
                format!("Tháng {} mới có chỉ số của {n} phòng, chưa đủ nên không dùng để dự báo.", h.month)
            } else {
                format!("{} only has readings for {n} room(s); it is excluded from the forecast.", h.month)
            }
        })
        .collect();
    insight_list.extend(insights(vi, kwh_eval.as_ref(), m3_eval.as_ref(), &market_res, &services));
    let narrative = narrate(&s, &params, &base, &rec, &points, &market_res, &services, vi).await;

    Ok(v2(
        "success",
        json!({
            "assumptions": params,
            "occupiedRooms": base.rooms,
            "current": {
                "rent": base.rent,
                "electricPrice": base.electric_price,
                "waterPrice": base.water_price,
            },
            "history": history.into_iter().map(|(_, h)| h).collect::<Vec<_>>(),
            "forecast": points,
            "trend": { "electric": kwh_eval, "water": m3_eval },
            "recommendation": rec,
            "market": market_res,
            "services": services,
            "insights": insight_list,
            "narrative": narrative,
        }),
    ))
}

/// Nhờ OpenAI diễn giải kết quả đã tính. Mọi lỗi đều trả `None` để giao diện vẫn dùng được.
#[allow(clippy::too_many_arguments)]
async fn narrate(
    state: &AppState,
    p: &Params,
    base: &Base,
    rec: &Recommendation,
    points: &[ForecastPoint],
    market_res: &MarketResult,
    services: &[ServiceSuggestion],
    vi: bool,
) -> Option<String> {
    if rec.action == "insufficient_data" {
        return None;
    }
    let key = state.config.openai_api_key.as_deref()?;
    let facts = json!({
        "assumptions": p,
        "currentRent": base.rent,
        "electricPrice": base.electric_price,
        "waterPrice": base.water_price,
        "recommendation": rec,
        "marginPctByMonth": points.iter().map(|x| json!({"month": x.month, "marginPct": x.margin_pct.round(), "plannedMarginPct": x.planned_margin_pct.round()})).collect::<Vec<_>>(),
        "marketModel": market_res.evaluation.as_ref().map(|e| json!({"model": e.chosen, "mae": e.scores[0].mae.round(), "testRooms": e.test_rows})),
        "rooms": market_res.rooms.iter().map(|r| json!({"room": r.room_name, "current": r.current_price, "market": r.predicted_price, "recommendation": r.recommendation})).collect::<Vec<_>>(),
        "services": services,
    });
    let lang = if vi { "tiếng Việt" } else { "English" };
    let prompt = format!(
        "Bạn là cố vấn tài chính cho chủ nhà trọ. Dựa trên số liệu JSON dưới đây (đã được tính sẵn, \
         không tự tính lại), viết 3-5 câu bằng {lang} giải thích: khi nào nên tăng giá, tăng bao nhiêu, \
         vì sao mức này không lỗ và hạn chế mất khách, phòng nào lệch giá thị trường. Giá thị trường là \
         giá chào thuê ước lượng, không phải giá chắc chắn. Không bịa số ngoài dữ liệu, không khuyên \
         thu điện nước cao hơn giá vốn hay thu phí bắt buộc trái quy định.\n{facts}"
    );
    let resp = state
        .http
        .post(format!("{}/v1/chat/completions", state.config.openai_base_url))
        .bearer_auth(key)
        .timeout(Duration::from_secs(20))
        .json(&json!({
            "model": state.config.openai_model,
            "messages": [{ "role": "user", "content": prompt }],
            "max_tokens": 500,
            "temperature": 0.3,
        }))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body: Value = resp.json().await.ok()?;
    body.pointer("/choices/0/message/content")
        .and_then(|c| c.as_str())
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> Params {
        Params::from_query(&ForecastQuery::default())
    }

    /// Chi phí cố định cao để biên lợi nhuận mỏng với giá phòng thử nghiệm.
    fn costly() -> Params {
        Params { fixed_cost_per_room: 1_000_000.0, ..params() }
    }

    fn base(rent: f64) -> Base {
        Base {
            rooms: 10,
            rent,
            electric_price: 3_500.0,
            water_price: 18_000.0,
            start_ord: ord(2025, 1),
            expiring: BTreeMap::new(),
            market_rent: None,
        }
    }

    fn flat() -> (Fit, Fit) {
        (
            fit(&[(0.0, 100.0), (1.0, 100.0), (2.0, 100.0)]).unwrap(),
            fit(&[(0.0, 4.0), (1.0, 4.0), (2.0, 4.0)]).unwrap(),
        )
    }

    #[test]
    fn fit_recovers_linear_trend() {
        let pts: Vec<_> = (0..6).map(|i| (i as f64, 100.0 + 5.0 * i as f64)).collect();
        let f = fit(&pts).unwrap();
        assert!((f.predict(8.0) - 140.0).abs() < 1e-6);
        assert!(f.std < 1e-6);
    }

    #[test]
    fn fit_with_two_points_is_flat() {
        let f = fit(&[(0.0, 100.0), (1.0, 120.0)]).unwrap();
        assert!((f.predict(10.0) - 110.0).abs() < 1e-9);
    }

    #[test]
    fn backtest_picks_linear_for_trend_and_mean_for_noise() {
        let trend: Vec<_> = (0..8).map(|i| (i as f64, 100.0 + 10.0 * i as f64)).collect();
        let (_, ev) = select_trend(&trend);
        assert_eq!(ev.unwrap().model, "linear");
        // Dao động quanh 100, không có xu hướng.
        let noise: Vec<_> = [100.0, 130.0, 70.0, 120.0, 80.0, 110.0, 95.0, 105.0]
            .iter()
            .enumerate()
            .map(|(i, v)| (i as f64, *v))
            .collect();
        let (f, ev) = select_trend(&noise);
        assert_eq!(ev.unwrap().model, "mean");
        assert_eq!(f.unwrap().slope, 0.0);
        assert!(select_trend(&trend[..4]).1.is_none());
    }

    /// Dữ liệu thật đã gây lỗi: tháng 12 chỉ nhập 1/4 phòng nên trung bình rơi từ 144 xuống 60.
    #[test]
    fn partial_last_month_does_not_drag_forecast_to_zero() {
        let rooms = [1, 3, 4, 4, 1];
        let kwh = [130.0, 130.0, 138.75, 144.0, 60.0];
        let mut history: Vec<(i64, HistoryPoint)> = (0..5)
            .map(|i| {
                let o = ord(2026, 8) + i as i64;
                (o, HistoryPoint {
                    month: label(o),
                    kwh_per_room: Some(kwh[i]),
                    rooms_with_readings: Some(rooms[i]),
                    ..Default::default()
                })
            })
            .collect();
        mark_incomplete(&mut history, 4);
        let flags: Vec<bool> = history.iter().map(|(_, h)| h.incomplete).collect();
        assert_eq!(flags, vec![true, false, false, false, true]);

        let pts: Vec<(f64, f64)> = history
            .iter()
            .filter(|(_, h)| !h.incomplete)
            .map(|(o, h)| (*o as f64, h.kwh_per_room.unwrap()))
            .collect();
        let f = fit(&pts).unwrap();
        let next_year = (ord(2027, 12)) as f64;
        assert!(f.predict(next_year) >= 130.0 * CLAMP_LOW, "{}", f.predict(next_year));
        assert!(f.predict(next_year) <= 144.0 * CLAMP_HIGH);

        // Kể cả khi không lọc, Theil–Sen và giới hạn cũng không cho dự báo về 0.
        let all: Vec<(f64, f64)> = history.iter().map(|(o, h)| (*o as f64, h.kwh_per_room.unwrap())).collect();
        assert!(fit(&all).unwrap().predict(next_year) >= 60.0 * CLAMP_LOW);
    }

    #[test]
    fn theil_sen_ignores_single_outlier() {
        let mut pts: Vec<(f64, f64)> = (0..8).map(|i| (i as f64, 100.0 + 2.0 * i as f64)).collect();
        pts[7].1 = 10.0;
        let f = fit(&pts).unwrap();
        assert!((f.slope - 2.0).abs() < 0.5, "{}", f.slope);
    }

    #[test]
    fn month_labels_roll_over() {
        assert_eq!(label(ord(2024, 12) + 1), "2025-01");
    }

    #[test]
    fn healthy_margin_holds() {
        let (kf, mf) = flat();
        let (pts, rec) = analyze(&params(), &base(3_000_000.0), Some(&kf), Some(&mf));
        assert_eq!(rec.action, "hold");
        assert_eq!(pts.len(), 12);
    }

    #[test]
    fn thin_margin_raises_within_cap_and_reaches_target() {
        let p = costly();
        let (kf, mf) = flat();
        let (pts, rec) = analyze(&p, &base(1_000_000.0), Some(&kf), Some(&mf));
        assert_eq!(rec.action, "raise");
        assert!(rec.suggested_rent.unwrap() > 1_000_000.0);
        // Mỗi đợt không vượt trần giữ chân khách (cho phép sai số làm tròn 10.000đ).
        let mut prev = 1_000_000.0;
        for s in &rec.steps {
            assert!(s.rent <= prev * (1.0 + p.max_increase_pct / 100.0) + ROUND_TO);
            prev = s.rent;
        }
        if rec.steps.len() == 1 {
            let m = rec.milestone_month.clone().unwrap();
            for pt in pts.iter().filter(|x| x.month >= m) {
                assert!(pt.planned_margin_pct >= p.target_margin_pct - 0.5, "{pt:?}");
            }
        }
    }

    #[test]
    fn large_gap_splits_into_two_steps() {
        let kf = fit(&[(0.0, 150.0), (1.0, 150.0), (2.0, 150.0)]).unwrap();
        let mf = fit(&[(0.0, 5.0), (1.0, 5.0), (2.0, 5.0)]).unwrap();
        let (_, rec) = analyze(&costly(), &base(500_000.0), Some(&kf), Some(&mf));
        assert_eq!(rec.action, "raise");
        assert_eq!(rec.steps.len(), 2);
        assert!(rec.reasons.contains(&"capped_for_retention".to_string()));
    }

    #[test]
    fn milestone_prefers_month_with_renewals() {
        let (kf, mf) = flat();
        let mut b = base(1_150_000.0);
        let (_, no_pref) = analyze(&costly(), &b, Some(&kf), Some(&mf));
        assert_eq!(no_pref.action, "raise");
        let trigger = no_pref.trigger_month.clone().unwrap();
        let t_ord = b.start_ord + (0..12).find(|k| label(b.start_ord + k) == trigger).unwrap();
        if t_ord > b.start_ord + 1 {
            b.expiring.insert(t_ord - 1, 3);
            let (_, rec) = analyze(&costly(), &b, Some(&kf), Some(&mf));
            assert_eq!(rec.milestone_month.unwrap(), label(t_ord - 1));
            assert_eq!(rec.contracts_expiring_at_milestone, 3);
        }
    }

    #[test]
    fn market_caps_cost_driven_raise_but_not_below_break_even() {
        let (kf, mf) = flat();
        let p = costly();
        let rent = 1_000_000.0;
        let uncapped = analyze(&p, &base(rent), Some(&kf), Some(&mf)).1;
        let required = uncapped.required_rent.unwrap();
        let be = uncapped.break_even_rent.unwrap();
        assert!(be < required);
        // Thị trường cao hơn giá hiện tại nhưng thấp hơn mức cần: không vượt giá thị trường.
        let m = round_down((be.max(rent) + required) / 2.0);
        assert!(m > rent);
        let b = Base { market_rent: Some(m), ..base(rent) };
        let rec = analyze(&p, &b, Some(&kf), Some(&mf)).1;
        assert!(rec.reasons.contains(&"required_above_market".to_string()));
        assert_eq!(rec.action, "raise");
        assert!(rec.steps.iter().all(|s| s.rent <= m && s.rent > rent));
        // Thị trường thấp hơn hòa vốn: vẫn tăng tới mức hòa vốn để không lỗ, kèm cảnh báo.
        if be > rent {
            let b = Base { market_rent: Some(be - 50_000.0), ..base(rent) };
            let rec = analyze(&p, &b, Some(&kf), Some(&mf)).1;
            assert!(rec.reasons.contains(&"breakeven_above_market".to_string()));
            assert_eq!(rec.action, "raise");
        }
        // Thị trường thấp hơn cả giá hiện tại và không lỗ: giữ giá để giữ khách.
        let low = base(1_150_000.0);
        let be_low = analyze(&p, &low, Some(&kf), Some(&mf)).1.break_even_rent.unwrap();
        if be_low < 1_150_000.0 {
            let b = Base { market_rent: Some(1_100_000.0), ..low };
            let rec = analyze(&p, &b, Some(&kf), Some(&mf)).1;
            assert_eq!(rec.action, "hold");
            assert!(rec.reasons.contains(&"hold_for_retention".to_string()));
        }
    }

    #[test]
    fn below_market_suggests_capped_raise() {
        let (kf, mf) = flat();
        let b = Base { market_rent: Some(3_600_000.0), ..base(3_000_000.0) };
        let rec = analyze(&params(), &b, Some(&kf), Some(&mf)).1;
        assert_eq!(rec.action, "raise");
        assert!(rec.reasons.contains(&"below_market".to_string()));
        assert_eq!(rec.suggested_rent, Some(3_150_000.0));
        // Cao hơn thị trường: không tăng, cảnh báo.
        let b = Base { market_rent: Some(2_500_000.0), ..base(3_000_000.0) };
        let rec = analyze(&params(), &b, Some(&kf), Some(&mf)).1;
        assert_eq!(rec.action, "hold");
        assert!(rec.reasons.contains(&"above_market".to_string()));
    }

    #[test]
    fn utility_price_never_suggested_above_cost() {
        let (kf, mf) = flat();
        let b = Base { electric_price: 2_000.0, water_price: 10_000.0, ..base(3_000_000.0) };
        let rec = analyze(&params(), &b, Some(&kf), Some(&mf)).1;
        assert_eq!(rec.suggested_electric_price, Some(3_000.0));
        assert_eq!(rec.suggested_water_price, Some(15_000.0));
    }

    #[test]
    fn service_rules_follow_notebook() {
        assert_eq!(suggest_service("wifi", 80_000.0, Some(60_000.0), Some(0.7)).recommendation, "keep");
        assert_eq!(suggest_service("wifi", 0.0, Some(100_000.0), Some(0.6)).recommendation, "survey_optional");
        assert_eq!(suggest_service("wifi", 0.0, Some(120_000.0), Some(0.2)).recommendation, "not_priority");
        assert_eq!(suggest_service("wifi", 50_000.0, Some(60_000.0), Some(0.9)).recommendation, "review_cost");
        assert_eq!(suggest_service("wifi", 50_000.0, None, Some(0.9)).recommendation, "enter_cost");
        assert_eq!(suggest_service("wifi", 50_000.0, None, None).recommendation, "not_priority");
    }

    #[test]
    fn vnd_formats_thousands() {
        assert_eq!(vnd(3_150_000.0), "3.150.000đ");
        assert_eq!(vnd(950.0), "950đ");
    }

    #[test]
    fn no_data_is_reported() {
        let (pts, rec) = analyze(&params(), &base(1_000_000.0), None, None);
        assert!(pts.is_empty());
        assert_eq!(rec.action, "insufficient_data");
    }

    /// Chạy các truy vấn thật trên DB trong `.env`: `cargo test ai_gia_db -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn ai_gia_db_queries_run() {
        dotenvy::dotenv().ok();
        let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
        let db = MySqlPool::connect(&url).await.expect("connect");
        let ids: Vec<(i32,)> = sqlx::query_as("SELECT ma_tai_khoan FROM tai_khoan")
            .fetch_all(&db)
            .await
            .unwrap();
        get_dich_vu(&db).await.map_err(|e| e.message()).expect("dich_vu");
        for (id,) in ids {
            let h = load_history(&db, id).await.map_err(|e| e.message()).expect("history");
            for p in h.values().filter(|p| p.kwh_per_room.is_some()) {
                println!(
                    "  user {id} {}: {:?} kWh/phòng, {:?} m³/phòng, {:?} phòng",
                    p.month, p.kwh_per_room, p.m3_per_room, p.rooms_with_readings
                );
            }
            let (s, ex, ad) = load_contracts(&db, id).await.map_err(|e| e.message()).expect("contracts");
            let (own, others) = load_rooms(&db, id).await.map_err(|e| e.message()).expect("rooms");
            let m = run_market(others, own.clone(), &params());
            println!(
                "user {id}: {} tháng lịch sử, {} phòng thuê, {} tháng có HĐ hết hạn, {} HĐ (wifi {}), \
                 {} phòng của mình, {} phòng huấn luyện, thị trường: {}",
                h.len(), s.rooms, ex.len(), ad.total, ad.wifi, own.len(), m.training_rooms, m.available
            );
        }
    }
}
