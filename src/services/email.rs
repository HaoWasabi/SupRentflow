//! Gửi email qua SMTP (thay cho `JavaMailSender` + Thymeleaf).

use std::sync::Arc;

use lettre::{
    message::{header::ContentType, Mailbox},
    transport::smtp::authentication::Credentials,
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
};

use crate::config::MailConfig;

#[derive(Clone)]
pub struct Mailer {
    inner: Option<Arc<MailerInner>>,
}

struct MailerInner {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
}

impl Mailer {
    pub fn new(cfg: Option<&MailConfig>) -> Self {
        let inner = cfg.and_then(|cfg| match Self::build(cfg) {
            Ok(inner) => Some(Arc::new(inner)),
            Err(e) => {
                tracing::error!("Không khởi tạo được SMTP: {e}");
                None
            }
        });
        if inner.is_none() {
            tracing::warn!(
                "Chưa cấu hình SMTP (SMTP_HOST/SMTP_USERNAME): các chức năng gửi email sẽ bị tắt"
            );
        }
        Mailer { inner }
    }

    fn build(cfg: &MailConfig) -> Result<MailerInner, String> {
        let builder = if cfg.port == 465 {
            AsyncSmtpTransport::<Tokio1Executor>::relay(&cfg.host)
        } else {
            AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&cfg.host)
        }
        .map_err(|e| e.to_string())?;

        let transport = builder
            .port(cfg.port)
            .credentials(Credentials::new(cfg.username.clone(), cfg.password.clone()))
            .build();
        let from = cfg
            .from
            .parse::<Mailbox>()
            .map_err(|e| format!("MAIL_FROM không hợp lệ: {e}"))?;
        Ok(MailerInner { transport, from })
    }

    pub fn is_enabled(&self) -> bool {
        self.inner.is_some()
    }

    async fn send(
        &self,
        to: &str,
        subject: &str,
        body: String,
        content_type: ContentType,
    ) -> Result<(), String> {
        let inner = self
            .inner
            .as_ref()
            .ok_or_else(|| "Chưa cấu hình SMTP".to_string())?;
        let to: Mailbox = to
            .trim()
            .parse()
            .map_err(|e| format!("Địa chỉ email không hợp lệ '{to}': {e}"))?;
        let message = Message::builder()
            .from(inner.from.clone())
            .to(to)
            .subject(subject)
            .header(content_type)
            .body(body)
            .map_err(|e| e.to_string())?;
        inner
            .transport
            .send(message)
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub async fn send_text(&self, to: &str, subject: &str, body: String) -> Result<(), String> {
        self.send(to, subject, body, ContentType::TEXT_PLAIN).await
    }

    pub async fn send_html(&self, to: &str, subject: &str, html: String) -> Result<(), String> {
        self.send(to, subject, html, ContentType::TEXT_HTML).await
    }
}

/// Thay `{{key}}` trong template bằng giá trị đã escape HTML.
pub fn render_template(template: &str, vars: &[(&str, String)]) -> String {
    let mut out = template.to_string();
    for (key, value) in vars {
        out = out.replace(&format!("{{{{{key}}}}}"), &escape_html(value));
    }
    out
}

/// Chèn một đoạn HTML đã dựng sẵn (không escape).
pub fn render_raw(template: &str, key: &str, html: &str) -> String {
    template.replace(&format!("{{{{{key}}}}}"), html)
}

pub fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
