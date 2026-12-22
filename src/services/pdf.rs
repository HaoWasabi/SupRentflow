//! Xuất hóa đơn PDF (thay cho iText `HoaDonExporter`).
//!
//! Font PDF chuẩn không có dấu tiếng Việt nên cần một font TrueType Unicode:
//! dùng `PDF_FONT_PATH` nếu có, nếu không thử font hệ thống (Times New Roman / DejaVu).
//! Không tìm thấy font nào thì in không dấu bằng font Times có sẵn.

use std::path::Path;

use printpdf::{BuiltinFont, Color, IndirectFontRef, Mm, PdfDocument, PdfLayerReference, Rgb};

use crate::utils::{fmt_vnd, remove_accents};

const CANDIDATE_FONTS: &[&str] = &[
    "C:\\Windows\\Fonts\\times.ttf",
    "C:\\Windows\\Fonts\\arial.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans.ttf",
    "/Library/Fonts/Times New Roman.ttf",
    "/System/Library/Fonts/Supplemental/Times New Roman.ttf",
];

pub struct InvoicePdfData {
    pub ma_hoa_don: i32,
    pub ma_hop_dong_phong: i32,
    pub ten_phong: String,
    pub dia_chi: String,
    pub thang: Option<i32>,
    pub nam: Option<i32>,
    pub ten_khach: String,
    pub ngay_tao: String,
    pub tien_phong: i64,
    pub tien_dich_vu: i64,
    pub tien_con_no: i64,
    pub tong_tien: i64,
}

struct Writer {
    layer: PdfLayerReference,
    font: IndirectFontRef,
    unicode: bool,
    y: f32,
}

impl Writer {
    fn text(&self, s: &str) -> String {
        if self.unicode {
            s.to_string()
        } else {
            remove_accents(s)
        }
    }

    /// Ước lượng độ rộng chữ (mm) để căn giữa: ~0.5 em mỗi ký tự.
    fn width(&self, s: &str, size: f32) -> f32 {
        s.chars().count() as f32 * size * 0.3528 * 0.5
    }

    fn centered(&mut self, s: &str, size: f32, gap: f32) {
        let s = self.text(s);
        let x = ((210.0 - self.width(&s, size)) / 2.0).max(15.0);
        self.layer.use_text(s, size, Mm(x), Mm(self.y), &self.font);
        self.y -= gap;
    }

    fn left(&mut self, s: &str, size: f32, gap: f32) {
        let s = self.text(s);
        self.layer.use_text(s, size, Mm(20.0), Mm(self.y), &self.font);
        self.y -= gap;
    }

    fn money(&mut self, label: &str, amount: i64) {
        let label = self.text(label);
        self.layer.use_text(label, 12.0, Mm(20.0), Mm(self.y), &self.font);
        self.layer.set_fill_color(Color::Rgb(Rgb::new(0.85, 0.0, 0.0, None)));
        let money = if self.unicode {
            fmt_vnd(amount)
        } else {
            format!("{} VND", crate::utils::fmt_money(amount))
        };
        self.layer.use_text(money, 13.0, Mm(75.0), Mm(self.y), &self.font);
        self.layer.set_fill_color(Color::Rgb(Rgb::new(0.0, 0.0, 0.0, None)));
        self.y -= 9.0;
    }

    fn separator(&mut self) {
        self.y -= 2.0;
        self.centered(&"_".repeat(50), 12.0, 10.0);
    }

    /// Xuống dòng đơn giản theo số ký tự.
    fn paragraph(&mut self, s: &str, size: f32, max_chars: usize) {
        let s = self.text(s);
        let mut current = String::new();
        for word in s.split_whitespace() {
            if current.chars().count() + word.chars().count() + 1 > max_chars && !current.is_empty() {
                self.layer.use_text(current.clone(), size, Mm(20.0), Mm(self.y), &self.font);
                self.y -= size * 0.3528 * 1.5;
                current.clear();
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        }
        if !current.is_empty() {
            self.layer.use_text(current, size, Mm(20.0), Mm(self.y), &self.font);
            self.y -= size * 0.3528 * 1.5;
        }
    }
}

fn load_font(doc: &printpdf::PdfDocumentReference, configured: Option<&str>) -> Result<(IndirectFontRef, bool), String> {
    let candidates = configured.into_iter().chain(CANDIDATE_FONTS.iter().copied());
    for path in candidates {
        if !Path::new(path).exists() {
            continue;
        }
        match std::fs::read(path) {
            Ok(bytes) => match doc.add_external_font(std::io::Cursor::new(bytes)) {
                Ok(font) => return Ok((font, true)),
                Err(e) => tracing::warn!("Không nạp được font {path}: {e}"),
            },
            Err(e) => tracing::warn!("Không đọc được font {path}: {e}"),
        }
    }
    tracing::warn!("Không tìm thấy font Unicode cho PDF, hóa đơn sẽ in không dấu (đặt PDF_FONT_PATH để sửa)");
    doc.add_builtin_font(BuiltinFont::TimesRoman)
        .map(|f| (f, false))
        .map_err(|e| e.to_string())
}

/// Tạo PDF hóa đơn (A4). Hàm đồng bộ vì `printpdf` không `Send`.
pub fn invoice_pdf(d: &InvoicePdfData, font_path: Option<&str>) -> Result<Vec<u8>, String> {
    let (doc, page, layer) = PdfDocument::new(
        format!("HoaDon_{}", d.ma_hoa_don),
        Mm(210.0),
        Mm(297.0),
        "Layer 1",
    );
    let (font, unicode) = load_font(&doc, font_path)?;
    let mut w = Writer {
        layer: doc.get_page(page).get_layer(layer),
        font,
        unicode,
        y: 275.0,
    };

    let thang = d.thang.map(|v| v.to_string()).unwrap_or_default();
    let nam = d.nam.map(|v| v.to_string()).unwrap_or_default();

    w.centered("QUẢN LÝ NHÀ TRỌ", 14.0, 9.0);
    w.centered("HÓA ĐƠN", 18.0, 10.0);
    w.centered(&format!("Phòng: {} - Địa chỉ: {}", d.ten_phong, d.dia_chi), 12.0, 7.0);
    w.centered(&format!("Tháng {thang} năm {nam}"), 12.0, 10.0);

    w.separator();
    w.left(&format!("Mã hóa đơn: {}", d.ma_hoa_don), 12.0, 8.0);
    w.left(&format!("Mã hợp đồng: {}", d.ma_hop_dong_phong), 12.0, 8.0);
    w.left(&format!("Tên Khách ĐD: {}", d.ten_khach), 12.0, 8.0);
    w.left(&format!("Ngày tạo: {}", d.ngay_tao), 12.0, 8.0);

    w.separator();
    w.money("Tiền phòng:", d.tien_phong);
    w.money("Tiền dịch vụ:", d.tien_dich_vu);
    w.money("Nợ cũ:", d.tien_con_no);
    w.money("Tổng tiền:", d.tong_tien);

    w.separator();
    w.paragraph(
        "Lưu ý: - Số tiền trên có thể bao gồm phí trọ, phí dịch vụ và tiền nợ theo quy định của nhà cung cấp. – \
         Quý khách vui lòng kiểm tra và đóng phí đúng hạn để tránh bị đưa vào danh sách nợ xấu.",
        11.0,
        90,
    );

    drop(w);
    doc.save_to_bytes().map_err(|e| e.to_string())
}
