//! Ước lượng giá chào thuê thị trường từ đặc điểm phòng (theo notebook `du_doan_gia_tro_va_dich_vu.py`).
//!
//! - Đặc trưng: diện tích (dài × rộng), số khách tối đa, loại phòng, quận, phường (tách từ địa chỉ),
//!   có gác hay không (tìm chữ "gác" trong vật dụng). Không dùng mã phòng / tên phòng.
//! - Tiền xử lý như `ColumnTransformer`: số thiếu điền trung vị, phân loại thiếu điền giá trị phổ biến
//!   nhất rồi one-hot, giá trị lạ lúc dự đoán bị bỏ qua (`handle_unknown='ignore'`).
//! - So sánh Random Forest (100 cây, `min_samples_leaf=3`, seed 42) với dự báo trung vị, chia
//!   train/test 80/20 theo khu trọ (chủ trọ + địa chỉ), chọn mô hình có MAE thấp hơn.
//! - Đề xuất: chênh lệch ≥ ngưỡng thì xem xét tăng (tối đa `cap`), ≤ -ngưỡng thì giữ / xem xét giảm.
//!
//! Đây là giá chào thuê ước lượng, không phải giá giao dịch chắc chắn.
use std::collections::{BTreeMap, BTreeSet};

use rand::{rngs::StdRng, seq::SliceRandom, Rng, SeedableRng};
use serde::Serialize;

/// Notebook yêu cầu tối thiểu 20 phòng để thử nghiệm.
pub const MIN_ROWS: usize = 20;
/// Số phòng tối đa dùng để huấn luyện (phòng mới nhất), để mỗi request chạy trong vài giây.
pub const MAX_TRAIN_ROWS: i64 = 1000;
/// Notebook dùng 300 cây; giảm còn 100 vì mô hình được huấn luyện lại mỗi request.
const N_TREES: usize = 100;
const MIN_LEAF: usize = 3;
const MAX_DEPTH: usize = 32;
const SEED: u64 = 42;
const TEST_SIZE: f64 = 0.2;

#[derive(Debug, Clone)]
pub struct RoomRow {
    pub room_id: i32,
    pub name: Option<String>,
    /// Khóa nhóm "khu trọ": chủ trọ + địa chỉ chuẩn hóa.
    pub group: String,
    pub area: Option<f64>,
    pub occupants: Option<f64>,
    pub room_type: Option<String>,
    pub district: Option<String>,
    pub ward: Option<String>,
    pub mezzanine: Option<String>,
    /// Giá chào thuê (`gia_thue_co_ban`).
    pub asking_price: f64,
    /// Giá thuê trong hợp đồng đang hiệu lực (nếu có).
    pub contract_rent: Option<f64>,
}

impl RoomRow {
    /// Giá đang áp dụng: hợp đồng nếu có, không thì giá chào thuê.
    pub fn current_price(&self) -> f64 {
        self.contract_rent.filter(|v| *v > 0.0).unwrap_or(self.asking_price)
    }
}

fn norm(s: &str) -> String {
    s.to_lowercase()
        .replace("quận", "q")
        .replace("phường", "p")
        .replace("huyện", "h")
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '.')
        .collect()
}

/// Tách (phường, quận) từ địa chỉ dạng "12/3 Nguyễn Trãi, P. Bến Thành, Q.1".
pub fn parse_address(addr: Option<&str>) -> (Option<String>, Option<String>) {
    let Some(a) = addr else { return (None, None) };
    let parts: Vec<&str> = a.split(',').map(str::trim).filter(|p| !p.is_empty()).collect();
    if parts.len() < 3 {
        return (None, parts.last().filter(|_| parts.len() == 2).map(|p| norm(p)));
    }
    let district = norm(parts[parts.len() - 1]);
    let ward = format!("{}|{}", district, norm(parts[parts.len() - 2]));
    (Some(ward), Some(district))
}

pub fn mezzanine(vat_dung: Option<&str>) -> Option<String> {
    vat_dung.map(|v| if v.to_lowercase().contains("gác") { "co".into() } else { "khong".into() })
}

pub fn group_key(manager: i32, addr: Option<&str>) -> String {
    format!("{manager}|{}", addr.map(norm).unwrap_or_default())
}

// ---------------------------------------------------------------------------
// Tiền xử lý
// ---------------------------------------------------------------------------

const NUM_NAMES: [&str; 2] = ["area_m2", "occupant_count"];
const CAT_NAMES: [&str; 4] = ["room_type", "district", "ward", "mezzanine"];

fn nums(r: &RoomRow) -> [Option<f64>; 2] {
    [r.area.filter(|v| *v > 0.0), r.occupants.filter(|v| *v > 0.0)]
}

fn cats(r: &RoomRow) -> [Option<&str>; 4] {
    [r.room_type.as_deref(), r.district.as_deref(), r.ward.as_deref(), r.mezzanine.as_deref()]
}

fn median(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}

pub struct Encoder {
    num_idx: Vec<usize>,
    num_medians: Vec<f64>,
    cat_idx: Vec<usize>,
    cat_levels: Vec<Vec<String>>,
    cat_modes: Vec<String>,
}

impl Encoder {
    /// Chỉ giữ cột có ít nhất một giá trị trong tập train (giống `notna().any()`).
    fn fit(rows: &[&RoomRow]) -> Self {
        let mut enc = Encoder { num_idx: vec![], num_medians: vec![], cat_idx: vec![], cat_levels: vec![], cat_modes: vec![] };
        for j in 0..NUM_NAMES.len() {
            let mut vals: Vec<f64> = rows.iter().filter_map(|r| nums(r)[j]).collect();
            if !vals.is_empty() {
                enc.num_idx.push(j);
                enc.num_medians.push(median(&mut vals));
            }
        }
        for j in 0..CAT_NAMES.len() {
            let mut counts: BTreeMap<String, usize> = BTreeMap::new();
            for r in rows {
                if let Some(c) = cats(r)[j] {
                    *counts.entry(c.to_string()).or_insert(0) += 1;
                }
            }
            if counts.is_empty() {
                continue;
            }
            // Giá trị phổ biến nhất; hòa thì lấy giá trị nhỏ nhất theo thứ tự (như sklearn).
            let mode = counts.iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0))).unwrap().0.clone();
            enc.cat_idx.push(j);
            enc.cat_levels.push(counts.into_keys().collect());
            enc.cat_modes.push(mode);
        }
        enc
    }

    fn features(&self) -> Vec<String> {
        self.num_idx.iter().map(|j| NUM_NAMES[*j].to_string())
            .chain(self.cat_idx.iter().map(|j| CAT_NAMES[*j].to_string()))
            .collect()
    }

    fn transform(&self, r: &RoomRow) -> Vec<f64> {
        let n = nums(r);
        let c = cats(r);
        let mut out = Vec::new();
        for (k, j) in self.num_idx.iter().enumerate() {
            out.push(n[*j].unwrap_or(self.num_medians[k]));
        }
        for (k, j) in self.cat_idx.iter().enumerate() {
            let v = c[*j].unwrap_or(&self.cat_modes[k]);
            for level in &self.cat_levels[k] {
                out.push(if level == v { 1.0 } else { 0.0 });
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Random Forest hồi quy (CART, tiêu chí MSE, bootstrap)
// ---------------------------------------------------------------------------

enum Node {
    Leaf(f64),
    Split { feature: usize, threshold: f64, left: Box<Node>, right: Box<Node> },
}

impl Node {
    fn predict(&self, x: &[f64]) -> f64 {
        match self {
            Node::Leaf(v) => *v,
            Node::Split { feature, threshold, left, right } => {
                if x[*feature] <= *threshold { left.predict(x) } else { right.predict(x) }
            }
        }
    }
}

fn mean_of(idx: &[usize], y: &[f64]) -> f64 {
    idx.iter().map(|i| y[*i]).sum::<f64>() / idx.len() as f64
}

fn build(x: &[Vec<f64>], y: &[f64], binary: &[bool], idx: &mut [usize], depth: usize) -> Node {
    let n = idx.len();
    let mean = mean_of(idx, y);
    if n < 2 * MIN_LEAF || depth >= MAX_DEPTH || idx.iter().all(|i| y[*i] == y[idx[0]]) {
        return Node::Leaf(mean);
    }
    let total: f64 = idx.iter().map(|i| y[*i]).sum();
    let total_sq: f64 = idx.iter().map(|i| y[*i] * y[*i]).sum();
    let mut best: Option<(f64, usize, f64)> = None; // (sse, feature, threshold)
    let sse_of = |ls: f64, lsq: f64, nl: usize| {
        let nr = n - nl;
        let (rs, rsq) = (total - ls, total_sq - lsq);
        (lsq - ls * ls / nl as f64) + (rsq - rs * rs / nr as f64)
    };
    let n_feat = x[idx[0]].len();
    for f in 0..n_feat {
        // Cột one-hot chỉ có một điểm cắt (0 | 1): tính trực tiếp, không cần sắp xếp.
        if binary[f] {
            let (mut ls, mut lsq, mut nl) = (0.0, 0.0, 0usize);
            for i in idx.iter() {
                if x[*i][f] <= 0.5 {
                    ls += y[*i];
                    lsq += y[*i] * y[*i];
                    nl += 1;
                }
            }
            if nl >= MIN_LEAF && n - nl >= MIN_LEAF {
                let sse = sse_of(ls, lsq, nl);
                if best.map_or(true, |(s, _, _)| sse < s - 1e-9) {
                    best = Some((sse, f, 0.5));
                }
            }
            continue;
        }
        idx.sort_by(|a, b| x[*a][f].total_cmp(&x[*b][f]));
        let (mut ls, mut lsq) = (0.0, 0.0);
        for k in 0..n - 1 {
            let yi = y[idx[k]];
            ls += yi;
            lsq += yi * yi;
            let nl = k + 1;
            let nr = n - nl;
            if nl < MIN_LEAF || nr < MIN_LEAF {
                continue;
            }
            let (a, b) = (x[idx[k]][f], x[idx[k + 1]][f]);
            if a == b {
                continue;
            }
            let sse = sse_of(ls, lsq, nl);
            if best.map_or(true, |(s, _, _)| sse < s - 1e-9) {
                best = Some((sse, f, (a + b) / 2.0));
            }
        }
    }
    let Some((_, feature, threshold)) = best else { return Node::Leaf(mean) };
    let (mut left, mut right): (Vec<usize>, Vec<usize>) = idx.iter().partition(|i| x[**i][feature] <= threshold);
    Node::Split {
        feature,
        threshold,
        left: Box::new(build(x, y, binary, &mut left, depth + 1)),
        right: Box::new(build(x, y, binary, &mut right, depth + 1)),
    }
}

pub struct Forest {
    trees: Vec<Node>,
}

impl Forest {
    fn fit(x: &[Vec<f64>], y: &[f64], rng: &mut StdRng) -> Self {
        let n = x.len();
        let n_feat = x.first().map_or(0, Vec::len);
        let binary: Vec<bool> = (0..n_feat)
            .map(|f| x.iter().all(|r| r[f] == 0.0 || r[f] == 1.0))
            .collect();
        let trees = (0..N_TREES)
            .map(|_| {
                let mut idx: Vec<usize> = (0..n).map(|_| rng.gen_range(0..n)).collect();
                build(x, y, &binary, &mut idx, 0)
            })
            .collect();
        Forest { trees }
    }

    fn predict(&self, x: &[f64]) -> f64 {
        self.trees.iter().map(|t| t.predict(x)).sum::<f64>() / self.trees.len() as f64
    }
}

// ---------------------------------------------------------------------------
// Mô hình được chọn
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelKind {
    Median,
    RandomForest,
}

pub enum Model {
    Median(f64),
    Forest(Encoder, Forest),
}

impl Model {
    fn fit(kind: ModelKind, rows: &[&RoomRow]) -> Self {
        let mut y: Vec<f64> = rows.iter().map(|r| r.asking_price).collect();
        match kind {
            ModelKind::Median => Model::Median(median(&mut y)),
            ModelKind::RandomForest => {
                let enc = Encoder::fit(rows);
                let x: Vec<Vec<f64>> = rows.iter().map(|r| enc.transform(r)).collect();
                let mut rng = StdRng::seed_from_u64(SEED);
                let forest = Forest::fit(&x, &y, &mut rng);
                Model::Forest(enc, forest)
            }
        }
    }

    pub fn predict(&self, r: &RoomRow) -> f64 {
        match self {
            Model::Median(m) => *m,
            Model::Forest(enc, f) => f.predict(&enc.transform(r)),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Score {
    pub model: ModelKind,
    pub mae: f64,
    pub rmse: f64,
    pub r2: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evaluation {
    pub chosen: ModelKind,
    /// Sắp theo MAE tăng dần.
    pub scores: Vec<Score>,
    pub train_rows: usize,
    pub test_rows: usize,
    pub grouped_split: bool,
    pub features: Vec<String>,
    pub median_price: f64,
}

fn score(kind: ModelKind, truth: &[f64], pred: &[f64]) -> Score {
    let n = truth.len() as f64;
    let mae = truth.iter().zip(pred).map(|(t, p)| (t - p).abs()).sum::<f64>() / n;
    let mse = truth.iter().zip(pred).map(|(t, p)| (t - p).powi(2)).sum::<f64>() / n;
    let mean = truth.iter().sum::<f64>() / n;
    let sst: f64 = truth.iter().map(|t| (t - mean).powi(2)).sum();
    let r2 = if sst > 0.0 { 1.0 - mse * n / sst } else { 0.0 };
    Score { model: kind, mae, rmse: mse.sqrt(), r2 }
}

/// Chia 80/20 theo khu trọ nếu có ≥ 2 khu, không thì chia ngẫu nhiên. Trả về chỉ số tập test.
fn split(rows: &[RoomRow], rng: &mut StdRng) -> (BTreeSet<usize>, bool) {
    let groups: BTreeSet<&str> = rows.iter().map(|r| r.group.as_str()).collect();
    let target = ((rows.len() as f64) * TEST_SIZE).ceil().max(1.0) as usize;
    if groups.len() >= 2 {
        let mut g: Vec<&str> = groups.into_iter().collect();
        g.shuffle(rng);
        let mut test = BTreeSet::new();
        for name in &g[..g.len() - 1] {
            if test.len() >= target {
                break;
            }
            test.extend(rows.iter().enumerate().filter(|(_, r)| r.group == *name).map(|(i, _)| i));
        }
        (test, true)
    } else {
        let mut idx: Vec<usize> = (0..rows.len()).collect();
        idx.shuffle(rng);
        (idx.into_iter().take(target).collect(), false)
    }
}

/// Đánh giá hai mô hình trên tập kiểm tra và chọn mô hình MAE thấp hơn.
pub fn evaluate(rows: &[RoomRow]) -> Option<Evaluation> {
    if rows.len() < MIN_ROWS {
        return None;
    }
    let mut rng = StdRng::seed_from_u64(SEED);
    let (test, grouped) = split(rows, &mut rng);
    let train: Vec<&RoomRow> = rows.iter().enumerate().filter(|(i, _)| !test.contains(i)).map(|(_, r)| r).collect();
    let test_rows: Vec<&RoomRow> = test.iter().map(|i| &rows[*i]).collect();
    let truth: Vec<f64> = test_rows.iter().map(|r| r.asking_price).collect();
    let mut scores: Vec<Score> = [ModelKind::Median, ModelKind::RandomForest]
        .into_iter()
        .map(|k| {
            let m = Model::fit(k, &train);
            let pred: Vec<f64> = test_rows.iter().map(|r| m.predict(r)).collect();
            score(k, &truth, &pred)
        })
        .collect();
    scores.sort_by(|a, b| a.mae.total_cmp(&b.mae));
    let mut prices: Vec<f64> = rows.iter().map(|r| r.asking_price).collect();
    Some(Evaluation {
        chosen: scores[0].model,
        scores,
        train_rows: train.len(),
        test_rows: test_rows.len(),
        grouped_split: grouped,
        features: Encoder::fit(&train).features(),
        median_price: median(&mut prices),
    })
}

pub fn fit(kind: ModelKind, rows: &[RoomRow]) -> Model {
    let refs: Vec<&RoomRow> = rows.iter().collect();
    Model::fit(kind, &refs)
}

// ---------------------------------------------------------------------------
// Đề xuất theo phòng
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomAction {
    ConsiderRaise,
    ConsiderLowerOrHold,
    Hold,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomSuggestion {
    pub room_id: i32,
    pub room_name: Option<String>,
    pub has_contract: bool,
    pub current_price: f64,
    pub predicted_price: f64,
    pub gap_pct: f64,
    pub recommendation: RoomAction,
    pub suggested_price: f64,
}

pub fn suggest(r: &RoomRow, predicted: f64, threshold_pct: f64, cap_pct: f64) -> RoomSuggestion {
    let current = r.current_price();
    let gap = if current > 0.0 { (predicted / current - 1.0) * 100.0 } else { 0.0 };
    let recommendation = if gap >= threshold_pct {
        RoomAction::ConsiderRaise
    } else if gap <= -threshold_pct {
        RoomAction::ConsiderLowerOrHold
    } else {
        RoomAction::Hold
    };
    let suggested = if recommendation == RoomAction::ConsiderRaise {
        // Không vượt giá thị trường ước lượng và không vượt trần tăng.
        ((current * (1.0 + cap_pct / 100.0)).min(predicted) / 10_000.0).floor() * 10_000.0
    } else {
        current
    };
    RoomSuggestion {
        room_id: r.room_id,
        room_name: r.name.clone(),
        has_contract: r.contract_rent.is_some(),
        current_price: current,
        predicted_price: (predicted / 1_000.0).round() * 1_000.0,
        gap_pct: gap,
        recommendation,
        suggested_price: suggested.max(current),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(i: usize, group: &str, area: f64, occ: f64, district: &str, price: f64) -> RoomRow {
        RoomRow {
            room_id: i as i32,
            name: None,
            group: group.into(),
            area: Some(area),
            occupants: Some(occ),
            room_type: Some(if occ > 2.0 { "doi" } else { "don" }.into()),
            district: Some(district.into()),
            ward: None,
            mezzanine: Some("khong".into()),
            asking_price: price,
            contract_rent: None,
        }
    }

    /// Giá phụ thuộc rõ vào diện tích và quận: Random Forest phải thắng trung vị.
    fn synthetic() -> Vec<RoomRow> {
        (0..60)
            .map(|i| {
                let area = 15.0 + (i % 6) as f64 * 5.0;
                // Đủ mọi tổ hợp diện tích × quận.
                let district = if (i / 6) % 2 == 0 { "q1" } else { "q7" };
                let price = area * 150_000.0 + if district == "q1" { 1_000_000.0 } else { 0.0 };
                row(i, &format!("g{}", i % 10), area, 1.0 + (i % 3) as f64, district, price)
            })
            .collect()
    }

    #[test]
    fn address_is_parsed_into_ward_and_district() {
        let (w, d) = parse_address(Some("12/3 Nguyễn Trãi, P. Bến Thành, Q.1"));
        assert_eq!(d.as_deref(), Some("q1"));
        assert_eq!(w.as_deref(), Some("q1|pbếnthành"));
        assert_eq!(parse_address(Some("Nguyễn Trãi, Quận 1")), (None, Some("q1".to_string())));
        assert_eq!(parse_address(None), (None, None));
        assert_eq!(mezzanine(Some("Giường, Gác lửng")).as_deref(), Some("co"));
    }

    #[test]
    fn too_few_rows_is_rejected() {
        assert!(evaluate(&synthetic()[..10]).is_none());
    }

    #[test]
    fn forest_beats_median_on_structured_data() {
        let ev = evaluate(&synthetic()).unwrap();
        assert!(ev.grouped_split);
        assert_eq!(ev.chosen, ModelKind::RandomForest, "{:?}", ev.scores);
        assert!(ev.test_rows >= 12);
        let m = fit(ev.chosen, &synthetic());
        let p = m.predict(&row(0, "x", 30.0, 2.0, "q1", 0.0));
        assert!((p - 5_500_000.0).abs() < 600_000.0, "{p}");
    }

    #[test]
    fn unknown_category_is_ignored() {
        let m = fit(ModelKind::RandomForest, &synthetic());
        let p = m.predict(&row(0, "x", 25.0, 2.0, "khong-co", 0.0));
        assert!(p.is_finite() && p > 0.0);
    }

    #[test]
    fn suggestion_follows_threshold_and_cap() {
        let r = row(1, "g", 20.0, 2.0, "q1", 3_000_000.0);
        let up = suggest(&r, 3_600_000.0, 10.0, 5.0);
        assert_eq!(up.recommendation, RoomAction::ConsiderRaise);
        assert_eq!(up.suggested_price, 3_150_000.0);
        assert_eq!(suggest(&r, 3_100_000.0, 10.0, 5.0).recommendation, RoomAction::Hold);
        assert_eq!(suggest(&r, 2_500_000.0, 10.0, 5.0).recommendation, RoomAction::ConsiderLowerOrHold);
    }
}
