//! Cấu hình ứng dụng, đọc từ biến môi trường (hoặc file `.env`).
//!
//! Tương đương `application.properties` + `.env` của bản Spring Boot.

use std::env;

use rust_decimal::Decimal;

/// Độ dài tối thiểu của `JWT_SECRET` (HS256 cần khóa >= 256 bit).
const MIN_JWT_SECRET_LEN: usize = 32;

/// Secret công khai của bản Java cũ; từ chối dùng vì ai cũng ký được token.
const LEGACY_PUBLIC_SECRET: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

fn jwt_secret_from_env() -> Result<String, String> {
    let secret = var("JWT_SECRET").ok_or_else(|| {
        "Thiếu JWT_SECRET. Tạo chuỗi ngẫu nhiên, vd: `openssl rand -base64 48`".to_string()
    })?;
    if secret.len() < MIN_JWT_SECRET_LEN {
        return Err(format!(
            "JWT_SECRET phải dài ít nhất {MIN_JWT_SECRET_LEN} ký tự"
        ));
    }
    if secret == LEGACY_PUBLIC_SECRET {
        return Err(
            "JWT_SECRET đang dùng giá trị mặc định công khai, hãy đổi sang chuỗi ngẫu nhiên".into(),
        );
    }
    Ok(secret)
}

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

#[derive(Clone)]
pub struct CloudinaryConfig {
    pub cloud_name: String,
    pub api_key: String,
    pub api_secret: String,
    /// Thư mục gốc trên Cloudinary, ảnh phòng nằm trong `{folder}/rooms/{ma_phong}`.
    pub folder: String,
}

// Không in api_secret ra log khi debug cấu hình.
impl std::fmt::Debug for CloudinaryConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CloudinaryConfig")
            .field("cloud_name", &self.cloud_name)
            .field("api_key", &self.api_key)
            .field("api_secret", &"***")
            .field("folder", &self.folder)
            .finish()
    }
}

/// Đọc `CLOUDINARY_URL=cloudinary://<api_key>:<api_secret>@<cloud_name>` hoặc ba biến riêng
/// `CLOUDINARY_CLOUD_NAME`, `CLOUDINARY_API_KEY`, `CLOUDINARY_API_SECRET`.
fn cloudinary_from_env() -> Result<Option<CloudinaryConfig>, String> {
    let folder = var("CLOUDINARY_FOLDER")
        .unwrap_or_else(|| "so-tro-online".into())
        .trim_matches('/')
        .to_string();
    if let Some(url) = var("CLOUDINARY_URL") {
        let rest = url.strip_prefix("cloudinary://").ok_or(
            "CLOUDINARY_URL phải có dạng cloudinary://<api_key>:<api_secret>@<cloud_name>",
        )?;
        let (credentials, cloud_name) = rest
            .rsplit_once('@')
            .ok_or("CLOUDINARY_URL thiếu phần @<cloud_name>")?;
        let (api_key, api_secret) = credentials
            .split_once(':')
            .ok_or("CLOUDINARY_URL thiếu phần <api_key>:<api_secret>")?;
        if api_key.is_empty() || api_secret.is_empty() || cloud_name.is_empty() {
            return Err("CLOUDINARY_URL thiếu api_key, api_secret hoặc cloud_name".into());
        }
        return Ok(Some(CloudinaryConfig {
            cloud_name: cloud_name.to_string(),
            api_key: api_key.to_string(),
            api_secret: api_secret.to_string(),
            folder,
        }));
    }
    match (
        var("CLOUDINARY_CLOUD_NAME"),
        var("CLOUDINARY_API_KEY"),
        var("CLOUDINARY_API_SECRET"),
    ) {
        (Some(cloud_name), Some(api_key), Some(api_secret)) => Ok(Some(CloudinaryConfig {
            cloud_name,
            api_key,
            api_secret,
            folder,
        })),
        (None, None, None) => Ok(None),
        _ => Err(
            "Cấu hình Cloudinary chưa đủ: cần cả CLOUDINARY_CLOUD_NAME, CLOUDINARY_API_KEY và CLOUDINARY_API_SECRET"
                .into(),
        ),
    }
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
    /// `None` khi chưa cấu hình: các API ảnh phòng trả lỗi rõ ràng, phần còn lại vẫn chạy.
    pub cloudinary: Option<CloudinaryConfig>,
    pub auto_invoice_enabled: bool,
    pub pricing_min_comparables: usize,
    pub pricing_hold_threshold_percent: Decimal,
}

fn var(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn var_any(names: &[&str]) -> Option<String> {
    names.iter().find_map(|n| var(n))
}

fn pricing_min_comparables() -> Result<usize, String> {
    match var("PRICE_RECOMMENDATION_MIN_COMPARABLES") {
        Some(value) => value
            .parse::<usize>()
            .ok()
            .filter(|value| (1..=1000).contains(value))
            .ok_or_else(|| {
                "PRICE_RECOMMENDATION_MIN_COMPARABLES phải là số nguyên từ 1 đến 1000".into()
            }),
        None => Ok(3),
    }
}

fn pricing_hold_threshold_percent() -> Result<Decimal, String> {
    match var("PRICE_RECOMMENDATION_HOLD_THRESHOLD_PERCENT") {
        Some(value) => {
            let threshold = value.parse::<Decimal>().map_err(|_| {
                "PRICE_RECOMMENDATION_HOLD_THRESHOLD_PERCENT phải là số thập phân hợp lệ"
                    .to_string()
            })?;
            if threshold <= Decimal::ZERO || threshold > Decimal::from(100) {
                return Err(
                    "PRICE_RECOMMENDATION_HOLD_THRESHOLD_PERCENT phải lớn hơn 0 và tối đa 100"
                        .into(),
                );
            }
            Ok(threshold)
        }
        None => Ok(Decimal::from(5)),
    }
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
                "Thiếu DATABASE_URL (vd: mysql://root:123456@localhost:3306/so_tro_online)"
                    .to_string()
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
                redirect_uri: var("GOOGLE_REDIRECT_URI")
                    .unwrap_or_else(|| format!("http://localhost:{port}/login/oauth2/code/google")),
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
            jwt_secret: jwt_secret_from_env()?,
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
            cloudinary: cloudinary_from_env()?,
            auto_invoice_enabled: var("AUTO_INVOICE_ENABLED")
                .map(|v| matches!(v.to_lowercase().as_str(), "1" | "true" | "yes"))
                .unwrap_or(false),
            pricing_min_comparables: pricing_min_comparables()?,
            pricing_hold_threshold_percent: pricing_hold_threshold_percent()?,
        })
    }
}
