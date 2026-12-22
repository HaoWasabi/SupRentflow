use std::sync::Arc;

use sqlx::MySqlPool;

use crate::{config::Config, services::email::Mailer};

/// Trạng thái dùng chung cho mọi handler (thay cho Spring ApplicationContext).
#[derive(Clone)]
pub struct AppState {
    pub db: MySqlPool,
    pub config: Arc<Config>,
    pub http: reqwest::Client,
    pub mailer: Mailer,
}
