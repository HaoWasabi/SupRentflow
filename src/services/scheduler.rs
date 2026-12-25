//! Tác vụ định kỳ (thay cho `@Scheduled` của `ContractScheduler` và `JobScheduler`).
//!
//! - 00:30 hằng ngày: cập nhật hợp đồng hết hạn
//! - 01:00 hằng ngày: đồng bộ trạng thái phòng
//! - 02:00 ngày 1 hằng tháng: tạo hóa đơn tháng trước (chỉ khi `AUTO_INVOICE_ENABLED=true`,
//!   vì trong bản Java job này đang bị tắt)

use std::{future::Future, time::Duration};

use chrono::{Datelike, Local, NaiveTime, TimeZone};

use crate::{
    modules::{hoa_don, hop_dong_phong},
    state::AppState,
};

/// Thời gian chờ tới lần chạy kế tiếp lúc `hour:minute` (giờ máy chủ).
fn until_next(hour: u32, minute: u32) -> Duration {
    let now = Local::now();
    let target_time = NaiveTime::from_hms_opt(hour, minute, 0).unwrap_or(NaiveTime::MIN);
    let mut date = now.date_naive();
    if now.time() >= target_time {
        date = date.succ_opt().unwrap_or(date);
    }
    let next = Local
        .from_local_datetime(&date.and_time(target_time))
        .earliest()
        .unwrap_or(now + chrono::Duration::days(1));
    (next - now).to_std().unwrap_or(Duration::from_secs(60))
}

fn spawn_daily<F, Fut>(name: &'static str, hour: u32, minute: u32, task: F)
where
    F: Fn() -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(until_next(hour, minute)).await;
            tracing::info!("Chạy tác vụ định kỳ: {name}");
            task().await;
        }
    });
}

pub fn start(state: AppState) {
    let s = state.clone();
    spawn_daily("update-expired-contracts", 0, 30, move || {
        let s = s.clone();
        async move {
            if let Err(e) = hop_dong_phong::update_expired_contracts(&s.db, None).await {
                tracing::error!("Lỗi cập nhật hợp đồng hết hạn: {e}");
            }
        }
    });

    let s = state.clone();
    spawn_daily("sync-room-status", 1, 0, move || {
        let s = s.clone();
        async move {
            if let Err(e) = hop_dong_phong::sync_room_status_with_contracts(&s.db, None).await {
                tracing::error!("Lỗi đồng bộ trạng thái phòng: {e}");
            }
        }
    });

    if state.config.auto_invoice_enabled {
        let s = state.clone();
        spawn_daily("auto-invoice", 2, 0, move || {
            let s = s.clone();
            async move {
                if Local::now().day() != 1 {
                    return;
                }
                match hoa_don::generate_invoices_for_previous_month(&s).await {
                    Ok((created, skipped)) => {
                        tracing::info!(
                            "Tạo hóa đơn tự động: {created} thành công, {skipped} bỏ qua"
                        )
                    }
                    Err(e) => tracing::error!("Lỗi tạo hóa đơn tự động: {e}"),
                }
            }
        });
    }
}
