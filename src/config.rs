//! Cấu hình ứng dụng, đọc từ biến môi trường (hoặc file `.env`).
//!
//! Tương đương `application.properties` + `.env` của bản Spring Boot.

use std::env;

/// Secret mặc định giống bản Java để token cũ vẫn dùng được khi chuyển đổi.
/// Nên đặt `JWT_SECRET` riêng khi chạy thật.
const DEFAULT_JWT_SECRET: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

#[derive(Clone, Debug)]
pub struct MailConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub from: String,
}

#[derive(Clone, Debug)]
pub struct TwilioConfig {
    pub account_sid: String,
    pub auth_token: String,
    pub phone_number: String,
    pub twiml_url: String,
}

#[derive(Clone, Debug)]
pub struct GoogleOAuthConfig {
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: String,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub database_url: String,
    pub db_max_connections: u32,
    pub jwt_secret: String,
    pub frontend_url: String,
    pub cors_origins: Vec<String>,
    pub mail: Option<MailConfig>,
    pub openai_api_key: Option<String>,
    pub openai_base_url: String,
    pub openai_model: String,
    pub gemini_api_key: Option<String>,
    pub twilio: Option<TwilioConfig>,
    pub google: Option<GoogleOAuthConfig>,
    pub pdf_font_path: Option<String>,
    pub auto_invoice_enabled: bool,
}

fn var(name: &str) -> Option<String> {
    env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn var_any(names: &[&str]) -> Option<String> {
    names.iter().find_map(|n| var(n))
}

/// Mã hóa phần user/password khi ghép URL kết nối MySQL.
fn encode_userinfo(s: &str) -> String {
    urlencoding::encode(s).into_owned()
}

/// Cho phép dùng lại `.env` của bản Java: chuyển
/// `SPRING_DATASOURCE_URL=jdbc:mysql://host:port/db?..` thành URL SQLx.
fn database_url_from_spring() -> Option<String> {
    let jdbc = var("SPRING_DATASOURCE_URL")?;
    let rest = jdbc.strip_prefix("jdbc:mysql://")?;
    // Bỏ các tham số JDBC (useSSL, serverTimezone, ...) vì SQLx không hiểu.
    let host_db = rest.split('?').next().unwrap_or(rest);
    let user = var("SPRING_DATASOURCE_USERNAME").unwrap_or_else(|| "root".into());
    let pass = var("SPRING_DATASOURCE_PASSWORD").unwrap_or_default();
    Some(format!(
        "mysql://{}:{}@{}",
        encode_userinfo(&user),
        encode_userinfo(&pass),
        host_db
    ))
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let database_url = var("DATABASE_URL")
            .or_else(database_url_from_spring)
            .ok_or_else(|| {
                "Thiếu DATABASE_URL (vd: mysql://root:123456@localhost:3306/so_tro_online)".to_string()
            })?;

        let port = var_any(&["SERVER_PORT", "PORT"])
            .and_then(|p| p.parse().ok())
            .unwrap_or(8080);

        let frontend_url = var("FRONTEND_URL")
            .unwrap_or_else(|| "http://localhost:3000".into())
            .trim_end_matches('/')
            .to_string();

        let cors_origins = var("CORS_ORIGINS")
            .map(|s| {
                s.split(',')
                    .map(|o| o.trim().to_string())
                    .filter(|o| !o.is_empty())
                    .collect()
            })
            .unwrap_or_else(|| {
                vec![
                    "http://localhost:3000".to_string(),
                    "http://localhost:3001".to_string(),
                ]
            });

        let mail = match (
            var_any(&["SMTP_HOST", "SPRING_MAIL_HOST"]),
            var_any(&["SMTP_USERNAME", "SPRING_MAIL_USERNAME"]),
        ) {
            (Some(host), Some(username)) => Some(MailConfig {
                port: var_any(&["SMTP_PORT", "SPRING_MAIL_PORT"])
                    .and_then(|p| p.parse().ok())
                    .unwrap_or(587),
                password: var_any(&["SMTP_PASSWORD", "SPRING_MAIL_PASSWORD"]).unwrap_or_default(),
                from: var("MAIL_FROM").unwrap_or_else(|| username.clone()),
                host,
                username,
            }),
            _ => None,
        };

        let twilio = match (
            var_any(&["TWILIO_ACCOUNT_SID", "twilio.account-sid"]),
            var_any(&["TWILIO_AUTH_TOKEN", "twilio.auth-token"]),
            var_any(&["TWILIO_PHONE_NUMBER", "twilio.phone-number"]),
        ) {
            (Some(account_sid), Some(auth_token), Some(phone_number)) => Some(TwilioConfig {
                account_sid,
                auth_token,
                phone_number,
                twiml_url: var("TWILIO_TWIML_URL").unwrap_or_else(|| {
                    "https://handler.twilio.com/twiml/EHe615abdb09c3ab7c065de05dcba12a97".into()
                }),
            }),
            _ => None,
        };

        let google = match (var("GOOGLE_CLIENT_ID"), var("GOOGLE_CLIENT_SECRET")) {
            (Some(client_id), Some(client_secret)) => Some(GoogleOAuthConfig {
                client_id,
                client_secret,
                redirect_uri: var("GOOGLE_REDIRECT_URI").unwrap_or_else(|| {
                    format!("http://localhost:{port}/login/oauth2/code/google")
                }),
            }),
            _ => None,
        };

        Ok(Config {
            host: var("SERVER_HOST").unwrap_or_else(|| "0.0.0.0".into()),
            port,
            database_url,
            db_max_connections: var("DB_MAX_CONNECTIONS")
                .and_then(|p| p.parse().ok())
                .unwrap_or(5),
            jwt_secret: var("JWT_SECRET").unwrap_or_else(|| DEFAULT_JWT_SECRET.into()),
            frontend_url,
            cors_origins,
            mail,
            openai_api_key: var("OPENAI_API_KEY"),
            openai_base_url: var("OPENAI_BASE_URL")
                .unwrap_or_else(|| "https://api.openai.com".into())
                .trim_end_matches('/')
                .to_string(),
            openai_model: var("OPENAI_MODEL").unwrap_or_else(|| "gpt-4o-mini".into()),
            gemini_api_key: var("GEMINI_API_KEY"),
            twilio,
            google,
            pdf_font_path: var("PDF_FONT_PATH"),
            auto_invoice_enabled: var("AUTO_INVOICE_ENABLED")
                .map(|v| matches!(v.to_lowercase().as_str(), "1" | "true" | "yes"))
                .unwrap_or(false),
        })
    }
}
