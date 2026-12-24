//! Xuất hóa đơn PDF (thay cho iText `HoaDonExporter`).
//!
//! Font PDF chuẩn không có dấu tiếng Việt nên cần một font TrueType Unicode:
//! dùng `PDF_FONT_PATH` nếu có, nếu không thử font hệ thống (Times New Roman / DejaVu).
//! Không tìm thấy font nào thì in không dấu bằng font Times có sẵn.

use std::path::Path;

use printpdf::{
    BuiltinFont, Color, IndirectFontRef, Line, Mm, PdfDocument, PdfLayerReference, Point, Rgb,
};
use rust_decimal::Decimal;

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
    pub dia_chi: String,
    pub ten_khach: String,
    pub ten_phong: String,
    pub ngay_lap_phieu: String,
    pub tam_tinh: i64,
    pub giam_gia: i64,
    pub no_thang_truoc: i64,
    pub tong_thanh_toan: i64,
    pub chi_tiet: Vec<InvoicePdfDetail>,
}

pub struct InvoicePdfDetail {
    pub ten_dich_vu: String,
    pub don_vi_tinh: String,
    pub don_gia: i64,
    pub so_luong: Decimal,
    pub thanh_tien: i64,
    pub chi_so_cu: Option<Decimal>,
    pub chi_so_moi: Option<Decimal>,
}

fn display_text(text: &str, unicode: bool) -> String {
    if unicode {
        text.to_string()
    } else {
        remove_accents(text)
    }
}

fn text_width(text: &str, size: f32) -> f32 {
    text.chars().count() as f32 * size * 0.3528 * 0.5
}

fn draw_text(
    layer: &PdfLayerReference,
    font: &IndirectFontRef,
    unicode: bool,
    text: &str,
    x: f32,
    y: f32,
    size: f32,
) {
    layer.use_text(display_text(text, unicode), size, Mm(x), Mm(y), font);
}

fn draw_bold_text(
    layer: &PdfLayerReference,
    font: &IndirectFontRef,
    unicode: bool,
    text: &str,
    x: f32,
    y: f32,
    size: f32,
) {
    let text = display_text(text, unicode);
    layer.use_text(text.clone(), size, Mm(x), Mm(y), font);
    layer.use_text(text, size, Mm(x + 0.12), Mm(y), font);
}

fn draw_centered(
    layer: &PdfLayerReference,
    font: &IndirectFontRef,
    unicode: bool,
    text: &str,
    center_x: f32,
    y: f32,
    size: f32,
) {
    let text = display_text(text, unicode);
    let x = center_x - text_width(&text, size) / 2.0;
    layer.use_text(text, size, Mm(x), Mm(y), font);
}

fn draw_bold_centered(
    layer: &PdfLayerReference,
    font: &IndirectFontRef,
    unicode: bool,
    text: &str,
    center_x: f32,
    y: f32,
    size: f32,
) {
    let text = display_text(text, unicode);
    let x = center_x - text_width(&text, size) / 2.0;
    layer.use_text(text.clone(), size, Mm(x), Mm(y), font);
    layer.use_text(text, size, Mm(x + 0.12), Mm(y), font);
}

fn draw_right(
    layer: &PdfLayerReference,
    font: &IndirectFontRef,
    unicode: bool,
    text: &str,
    right_x: f32,
    y: f32,
    size: f32,
) {
    let text = display_text(text, unicode);
    let x = right_x - text_width(&text, size);
    layer.use_text(text, size, Mm(x), Mm(y), font);
}

fn draw_segment(layer: &PdfLayerReference, x1: f32, y1: f32, x2: f32, y2: f32) {
    layer.add_line(Line {
        points: vec![
            (Point::new(Mm(x1), Mm(y1)), false),
            (Point::new(Mm(x2), Mm(y2)), false),
        ],
        is_closed: false,
    });
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        format!(
            "{}...",
            text.chars()
                .take(max_chars.saturating_sub(3))
                .collect::<String>()
        )
    }
}

fn formatted_money(amount: i64, unicode: bool) -> String {
    if unicode {
        fmt_vnd(amount)
    } else {
        format!("{} VND", crate::utils::fmt_money(amount))
    }
}

fn render_receipt_copy(
    layer: &PdfLayerReference,
    d: &InvoicePdfData,
    font: &IndirectFontRef,
    unicode: bool,
) {
    let left = 8.0;
    let columns = [8.0, 26.0, 66.0, 100.0, 135.0, 168.0, 198.0, 232.0, 289.0];
    let row_count = d.chi_tiet.len().max(7);
    let row_height = (58.0 / row_count as f32).min(8.0);
    let header_height = 8.0;
    let table_top = 148.0;
    let detail_top = table_top - header_height;
    let table_bottom = detail_top - row_height * row_count as f32;

    draw_text(
        layer,
        font,
        unicode,
        &format!("Địa chỉ: {}", d.dia_chi),
        left + 1.0,
        203.0,
        10.0,
    );
    draw_bold_centered(
        layer,
        font,
        unicode,
        "PHIẾU THU TIỀN PHÒNG",
        148.5,
        189.0,
        17.0,
    );
    draw_text(
        layer,
        font,
        unicode,
        &format!("Tên khách thuê: {}", d.ten_khach),
        left + 1.0,
        171.0,
        10.0,
    );
    draw_text(
        layer,
        font,
        unicode,
        &format!("Phòng số: {}", d.ten_phong),
        138.0,
        171.0,
        10.0,
    );
    draw_text(
        layer,
        font,
        unicode,
        &format!("Ngày lập phiếu: {}", d.ngay_lap_phieu),
        left + 1.0,
        162.0,
        10.0,
    );

    layer.set_outline_color(Color::Rgb(Rgb::new(0.0, 0.0, 0.0, None)));
    layer.set_outline_thickness(0.45);
    draw_segment(layer, left, table_top, 289.0, table_top);
    draw_segment(layer, left, detail_top, 289.0, detail_top);
    for index in 1..=row_count {
        let y = detail_top - row_height * index as f32;
        draw_segment(layer, left, y, 289.0, y);
    }
    for x in columns {
        draw_segment(layer, x, table_top, x, table_bottom);
    }

    let headings = [
        "STT",
        "Nội dung",
        "Chỉ số đầu",
        "Chỉ số cuối",
        "Số lượng",
        "Đơn giá",
        "Thành tiền",
        "Ghi chú",
    ];
    for index in 0..headings.len() {
        draw_bold_centered(
            layer,
            font,
            unicode,
            headings[index],
            (columns[index] + columns[index + 1]) / 2.0,
            table_top - header_height / 2.0 - 1.3,
            10.0,
        );
    }

    for index in 0..row_count {
        let row_top = detail_top - row_height * index as f32;
        let y_center = row_top - row_height / 2.0;
        let Some(detail) = d.chi_tiet.get(index) else {
            continue;
        };
        let font_size = 10.0;
        draw_centered(
            layer,
            font,
            unicode,
            &(index + 1).to_string(),
            (columns[0] + columns[1]) / 2.0,
            y_center - font_size * 0.1764,
            font_size,
        );
        draw_text(
            layer,
            font,
            unicode,
            &truncate(&detail.ten_dich_vu, 20),
            columns[1] + 1.5,
            y_center - font_size * 0.1764,
            font_size,
        );
        let old_reading = detail
            .chi_so_cu
            .map(|value| value.normalize().to_string())
            .unwrap_or_default();
        let new_reading = detail
            .chi_so_moi
            .map(|value| value.normalize().to_string())
            .unwrap_or_default();
        let quantity = if detail.don_vi_tinh.is_empty() {
            detail.so_luong.normalize().to_string()
        } else {
            format!("{} {}", detail.so_luong.normalize(), detail.don_vi_tinh)
        };
        let values = [
            old_reading,
            new_reading,
            truncate(&quantity, 18),
            formatted_money(detail.don_gia, unicode),
            formatted_money(detail.thanh_tien, unicode),
        ];
        for (value_index, value) in values.iter().enumerate() {
            let column_index = value_index + 2;
            draw_centered(
                layer,
                font,
                unicode,
                value,
                (columns[column_index] + columns[column_index + 1]) / 2.0,
                y_center - font_size * 0.1764,
                font_size,
            );
        }
    }

    let summary_top = table_bottom - 8.0;
    let summary_rows = [
        ("Tạm tính:", d.tam_tinh, false),
        ("Giảm giá:", d.giam_gia, false),
        ("Nợ tháng trước:", d.no_thang_truoc, false),
        ("Tổng thanh toán:", d.tong_thanh_toan, true),
    ];
    for (index, (label, amount, bold)) in summary_rows.iter().enumerate() {
        let y = summary_top - index as f32 * 7.0;
        if *bold {
            draw_bold_text(layer, font, unicode, label, 12.0, y, 10.0);
            draw_right(
                layer,
                font,
                unicode,
                &formatted_money(*amount, unicode),
                90.0,
                y,
                10.0,
            );
        } else {
            draw_text(layer, font, unicode, label, 12.0, y, 10.0);
            draw_right(
                layer,
                font,
                unicode,
                &formatted_money(*amount, unicode),
                90.0,
                y,
                10.0,
            );
        }
    }

    draw_bold_centered(layer, font, unicode, "Người lập phiếu", 100.0, 29.0, 9.0);
    draw_centered(
        layer,
        font,
        unicode,
        "(Ký và ghi rõ họ tên)",
        100.0,
        22.0,
        7.5,
    );
    draw_bold_centered(layer, font, unicode, "Người thuê", 197.0, 29.0, 9.0);
    draw_centered(
        layer,
        font,
        unicode,
        "(Ký và ghi rõ họ tên)",
        197.0,
        22.0,
        7.5,
    );
}

fn load_font(
    doc: &printpdf::PdfDocumentReference,
    configured: Option<&str>,
) -> Result<(IndirectFontRef, bool), String> {
    let candidates = configured
        .into_iter()
        .chain(CANDIDATE_FONTS.iter().copied());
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
    tracing::warn!(
        "Không tìm thấy font Unicode cho PDF, hóa đơn sẽ in không dấu (đặt PDF_FONT_PATH để sửa)"
    );
    doc.add_builtin_font(BuiltinFont::TimesRoman)
        .map(|f| (f, false))
        .map_err(|e| e.to_string())
}

/// Tạo phiếu thu trên một trang PDF A4 ngang.
pub fn invoice_pdf(d: &InvoicePdfData, font_path: Option<&str>) -> Result<Vec<u8>, String> {
    let (doc, first_page, first_layer) = PdfDocument::new(
        format!("PhieuThuPhongTro_{}", d.ma_hoa_don),
        Mm(297.0),
        Mm(210.0),
        "Layer 1",
    );
    let (font, unicode) = load_font(&doc, font_path)?;
    let layer = doc.get_page(first_page).get_layer(first_layer);
    render_receipt_copy(&layer, d, &font, unicode);
    doc.save_to_bytes().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invoice_pdf_generates_printable_receipt() {
        let data = InvoicePdfData {
            ma_hoa_don: 1,
            dia_chi: "1 Đường Mẫu, Quận 1".into(),
            ten_khach: "Nguyễn Văn A".into(),
            ten_phong: "P.101".into(),
            ngay_lap_phieu: "24/12/2026".into(),
            tam_tinh: 2_123_000,
            giam_gia: 0,
            no_thang_truoc: 0,
            tong_thanh_toan: 2_123_000,
            chi_tiet: vec![
                InvoicePdfDetail {
                    ten_dich_vu: "Tiền nhà".into(),
                    don_vi_tinh: "tháng".into(),
                    don_gia: 2_000_000,
                    so_luong: Decimal::ONE,
                    thanh_tien: 2_000_000,
                    chi_so_cu: None,
                    chi_so_moi: None,
                },
                InvoicePdfDetail {
                    ten_dich_vu: "Điện".into(),
                    don_vi_tinh: "kWh".into(),
                    don_gia: 3_500,
                    so_luong: Decimal::from(35),
                    thanh_tien: 122_500,
                    chi_so_cu: Some(Decimal::from(100)),
                    chi_so_moi: Some(Decimal::from(135)),
                },
            ],
        };

        let pdf = invoice_pdf(&data, None).expect("receipt PDF should render");

        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.len() > 1_000);
    }
}
