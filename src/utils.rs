//! Hàm tiện ích dùng chung.

use chrono::{NaiveDate, NaiveDateTime};
use rand::Rng;
use rust_decimal::{prelude::ToPrimitive, Decimal, RoundingStrategy};
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

/// `LocalDateTime.toString()` của Java, vd `2025-10-17T18:11:38.970743`.
pub fn fmt_datetime(dt: &NaiveDateTime) -> String {
    dt.format("%Y-%m-%dT%H:%M:%S%.f").to_string()
}

pub fn fmt_date(d: &NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

/// Ngày dạng `dd/MM/yyyy`.
pub fn fmt_date_vn(d: &NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// Định dạng số tiền kiểu Việt Nam: `1500000` -> `1.500.000`.
pub fn fmt_money(amount: i64) -> String {
    let negative = amount < 0;
    let digits = amount.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    if negative {
        format!("-{out}")
    } else {
        out
    }
}

/// Giống `NumberFormat.getCurrencyInstance(vi_VN)`: `1.500.000 ₫`.
pub fn fmt_vnd(amount: i64) -> String {
    format!("{} ₫", fmt_money(amount))
}

/// Làm tròn về số nguyên (HALF_UP) rồi chuyển sang i64.
pub fn decimal_to_i64(d: Option<Decimal>) -> i64 {
    d.map(|v| {
        v.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
            .to_i64()
            .unwrap_or(0)
    })
    .unwrap_or(0)
}

/// Bỏ dấu tiếng Việt (dùng khi không có font Unicode cho PDF).
pub fn remove_accents(text: &str) -> String {
    text.nfd()
        .filter(|c| !is_combining_mark(*c))
        .map(|c| match c {
            'đ' => 'd',
            'Đ' => 'D',
            _ => c,
        })
        .collect()
}

/// Chuỗi ngẫu nhiên an toàn (tương đương `SecureRandomString`).
#[allow(dead_code)]
pub fn secure_random_string(len: usize) -> String {
    const CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789@!#$%*";
    let mut rng = rand::thread_rng();
    (0..len)
        .map(|_| CHARSET[rng.gen_range(0..CHARSET.len())] as char)
        .collect()
}

/// Số ngày của một tháng.
pub fn days_in_month(year: i32, month: u32) -> u32 {
    let (ny, nm) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    NaiveDate::from_ymd_opt(ny, nm, 1)
        .and_then(|d| d.pred_opt())
        .map(|d| chrono::Datelike::day(&d))
        .unwrap_or(30)
}

/// So sánh theo (năm, tháng), tương đương `YearMonth` của Java.
pub fn year_month(d: &NaiveDate) -> (i32, u32) {
    use chrono::Datelike;
    (d.year(), d.month())
}

/// Hợp đồng có hiệu lực trong tháng `(nam, thang)` hay không.
pub fn contract_active_in_month(
    ngay_bat_dau: Option<NaiveDate>,
    ngay_ket_thuc: Option<NaiveDate>,
    thang: u32,
    nam: i32,
) -> bool {
    let current = (nam, thang);
    match (ngay_bat_dau, ngay_ket_thuc) {
        (Some(bd), Some(kt)) => year_month(&bd) <= current && year_month(&kt) >= current,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;
    use std::str::FromStr;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn days_in_month_handles_leap_and_december() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2023, 2), 28);
        assert_eq!(days_in_month(2023, 12), 31);
        assert_eq!(days_in_month(2023, 4), 30);
    }

    #[test]
    fn fmt_money_groups_thousands() {
        assert_eq!(fmt_money(0), "0");
        assert_eq!(fmt_money(999), "999");
        assert_eq!(fmt_money(1_500_000), "1.500.000");
        assert_eq!(fmt_money(-1_000), "-1.000");
    }

    #[test]
    fn decimal_to_i64_rounds_half_up() {
        assert_eq!(decimal_to_i64(Some(Decimal::from_str("2.5").unwrap())), 3);
        assert_eq!(decimal_to_i64(Some(Decimal::from_str("2.49").unwrap())), 2);
        assert_eq!(decimal_to_i64(None), 0);
    }

    #[test]
    fn contract_active_in_month_boundaries() {
        let (s, e) = (Some(d(2025, 1, 15)), Some(d(2025, 3, 10)));
        assert!(!contract_active_in_month(s, e, 12, 2024));
        assert!(contract_active_in_month(s, e, 1, 2025));
        assert!(contract_active_in_month(s, e, 3, 2025));
        assert!(!contract_active_in_month(s, e, 4, 2025));
        assert!(!contract_active_in_month(None, e, 2, 2025));
    }
}
