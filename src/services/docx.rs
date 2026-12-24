//! Xuất file Word (thay cho Apache POI `HopDongExporter`, `PhieuThuExporter`).

use std::io::Cursor;

use chrono::NaiveDate;
use docx_rs::{AlignmentType, Docx, LineSpacing, Paragraph, Run, RunFonts, Tab, TabValueType};

use crate::utils::{fmt_money, fmt_vnd};

const FONT: &str = "Times New Roman";

fn run(text: impl Into<String>, size_pt: usize, bold: bool) -> Run {
    let r = Run::new()
        .add_text(text)
        .size(size_pt * 2) // docx dùng đơn vị nửa point
        .fonts(
            RunFonts::new()
                .ascii(FONT)
                .hi_ansi(FONT)
                .cs(FONT)
                .east_asia(FONT),
        );
    if bold {
        r.bold()
    } else {
        r
    }
}

fn centered(text: &str, size: usize, bold: bool) -> Paragraph {
    Paragraph::new()
        .align(AlignmentType::Center)
        .add_run(run(text, size, bold))
}

fn line(text: &str, size: usize, bold: bool) -> Paragraph {
    Paragraph::new()
        .line_spacing(LineSpacing::new().after(100))
        .add_run(run(text, size, bold))
}

fn empty(after: u32) -> Paragraph {
    Paragraph::new().line_spacing(LineSpacing::new().after(after))
}

fn pack(doc: Docx) -> Result<Vec<u8>, String> {
    let mut cursor = Cursor::new(Vec::new());
    doc.build().pack(&mut cursor).map_err(|e| e.to_string())?;
    Ok(cursor.into_inner())
}

fn fmt_opt_date(d: Option<NaiveDate>) -> String {
    d.map(|d| d.format("%d/%m/%Y").to_string())
        .unwrap_or_else(|| "...../...../........".into())
}

// ============================================================================
// Hợp đồng thuê phòng
// ============================================================================

#[derive(Debug, Clone, Default)]
pub struct PersonInfo {
    pub ho_ten: String,
    pub cccd: String,
    pub thuong_tru: String,
    pub dien_thoai: String,
    pub ngay_sinh: Option<NaiveDate>,
}

#[derive(Debug, Clone)]
pub struct ContractDocData {
    pub ben_a: PersonInfo,
    pub ben_b: PersonInfo,
    pub dia_chi_phong: String,
    pub gia_thue: i64,
    pub services: Vec<ContractServiceDoc>,
    pub tien_coc: i64,
    pub ngay_bat_dau: Option<NaiveDate>,
    pub ngay_ket_thuc: Option<NaiveDate>,
    pub ngay_ky: Option<NaiveDate>,
}

#[derive(Debug, Clone)]
pub struct ContractServiceDoc {
    pub ten: String,
    pub don_vi_tinh: String,
    pub don_gia: i64,
}

fn person_block(mut doc: Docx, title: &str, p: &PersonInfo) -> Docx {
    doc = doc
        .add_paragraph(line(title, 12, true))
        .add_paragraph(line(
            &format!(
                "Ông/bà: {}        Sinh ngày: {}",
                p.ho_ten,
                fmt_opt_date(p.ngay_sinh)
            ),
            12,
            false,
        ))
        .add_paragraph(line(&format!("Thường trú: {}", p.thuong_tru), 12, false))
        .add_paragraph(line(
            &format!(
                "CCCD/CMND số: {} cấp ngày …./…./……. tại:………………………...",
                p.cccd
            ),
            12,
            false,
        ))
        .add_paragraph(line(&format!("Số điện thoại: {}", p.dien_thoai), 12, false));
    doc
}

/// Hợp đồng thuê phòng theo mẫu chuẩn (giống `HopDongExporter.exportHopDongToBytes`).
pub fn contract_docx(d: &ContractDocData) -> Result<Vec<u8>, String> {
    let ngay_ky = d
        .ngay_ky
        .map(|n| n.format("ngày %d tháng %m năm %Y").to_string())
        .unwrap_or_else(|| "..... ngày ..... tháng ..... năm ........".into());

    let mut doc = Docx::new()
        .add_paragraph(centered("CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM", 13, true))
        .add_paragraph(
            Paragraph::new()
                .align(AlignmentType::Center)
                .add_run(run("Độc lập – Tự do – Hạnh phúc", 13, true).underline("single")),
        )
        .add_paragraph(empty(300))
        .add_paragraph(centered("HỢP ĐỒNG THUÊ PHÒNG", 16, true))
        .add_paragraph(empty(300))
        .add_paragraph(line(&format!("Hôm nay {ngay_ky}."), 12, false))
        .add_paragraph(line("Chúng tôi gồm:", 12, false))
        .add_paragraph(empty(200));

    doc = person_block(doc, "1.Đại diện bên cho thuê phòng trọ (Bên A):", &d.ben_a);
    doc = doc.add_paragraph(empty(150));
    doc = person_block(doc, "2. Bên thuê phòng trọ (Bên B):", &d.ben_b);

    doc = doc
        .add_paragraph(empty(200))
        .add_paragraph(line(
            "Sau khi bàn bạc trên tinh thần dân chủ, hai bên cùng có lợi, cùng thống nhất như sau:",
            12,
            false,
        ))
        .add_paragraph(empty(150))
        .add_paragraph(line(
            &format!(
                "Bên A đồng ý cho bên B thuê phòng ở tại địa chỉ: {}.",
                d.dia_chi_phong
            ),
            12,
            true,
        ))
        .add_paragraph(line(
            &format!("Giá thuê: {} đ/tháng.", fmt_money(d.gia_thue)),
            12,
            true,
        ))
        .add_paragraph(line("Hình thức thanh toán: ………………………", 12, false))
        .add_paragraph(line("Các dịch vụ đi kèm:", 12, false));
    for service in &d.services {
        doc = doc.add_paragraph(line(
            &format!(
                "- {}: {} đ/{}.",
                service.ten,
                fmt_money(service.don_gia),
                service.don_vi_tinh
            ),
            12,
            false,
        ));
    }

    doc = doc
        .add_paragraph(empty(600))
        .add_paragraph(line(
            &format!("Tiền đặt cọc: {}.", fmt_money(d.tien_coc)),
            12,
            true,
        ))
        .add_paragraph(line(
            &format!(
                "Hợp đồng có giá trị kể từ ngày {} đến ngày {}.",
                fmt_opt_date(d.ngay_bat_dau),
                fmt_opt_date(d.ngay_ket_thuc)
            ),
            12,
            true,
        ))
        .add_paragraph(empty(300))
        .add_paragraph(line("TRÁCH NHIỆM CÁC BÊN", 13, true))
        .add_paragraph(line("* Trách nhiệm của bên A:", 12, true))
        .add_paragraph(line(
            "- Tạo mọi điều kiện thuận lợi để bên B thực hiện theo hợp đồng.",
            12,
            false,
        ))
        .add_paragraph(line(
            "- Cung cấp các dịch vụ đã thỏa thuận cho bên B.",
            12,
            false,
        ))
        .add_paragraph(empty(100))
        .add_paragraph(line("* Trách nhiệm của bên B:", 12, true));

    for text in [
        "- Thanh toán đầy đủ các khoản tiền theo đúng thỏa thuận.",
        "- Bảo quản các trang thiết bị và cơ sở vật chất của bên A trang bị cho ban đầu (làm hỏng phải sửa, mất phải đền).",
        "- Không được tự ý sửa chữa, cải tạo cơ sở vật chất khi chưa được sự đồng ý của bên A.",
        "- Giữ gìn vệ sinh trong và ngoài khuôn viên của phòng trọ.",
        "- Bên B phải chấp hành mọi quy định của pháp luật phòng nước và quy định của địa phương.",
        "- Nếu bên B cho khách ở qua đêm thì phải báo và được sự đồng ý của chủ phòng đồng thời phải chịu trách nhiệm về các hành vi vi phạm pháp luật của khách trong thời gian ở lại.",
    ] {
        doc = doc.add_paragraph(line(text, 12, false));
    }

    doc = doc
        .add_paragraph(empty(300))
        .add_paragraph(line("TRÁCH NHIỆM CHUNG", 13, true));
    for text in [
        "- Hai bên phải tạo điều kiện cho nhau thực hiện hợp đồng.",
        "- Trong thời gian hợp đồng còn hiệu lực nếu bên nào vi phạm các điều khoản đã thỏa thuận thì bên còn lại có quyền đơn phương chấm dứt hợp đồng; nếu sự vi phạm hợp đồng đó gây tổn thất cho bên bị vi phạm hợp đồng thì bên vi phạm hợp đồng phải bồi thường thiệt hại.",
        "- Một trong hai bên muốn chấm dứt hợp đồng trước thời hạn thì phải báo trước cho bên kia ít nhất 30 ngày và hai bên phải có sự thống nhất.",
        "- Bên A phải trả lại tiền đặt cọc cho bên B.",
        "- Bên nào vi phạm điều khoản chung thì phải chịu trách nhiệm trước pháp luật.",
        "- Hợp đồng được lập thành 02 bản có giá trị pháp lý như nhau, mỗi bên giữ một bản.",
    ] {
        doc = doc.add_paragraph(line(text, 12, false));
    }

    // Khu vực chữ ký: hai cột căn giữa bằng tab stop
    doc = doc
        .add_paragraph(empty(300))
        .add_paragraph(
            Paragraph::new()
                .add_tab(Tab::new().val(TabValueType::Center).pos(2268))
                .add_tab(Tab::new().val(TabValueType::Center).pos(6804))
                .add_run(
                    run("", 12, true)
                        .add_tab()
                        .add_text("ĐẠI DIỆN BÊN B")
                        .add_tab()
                        .add_text("ĐẠI DIỆN BÊN A"),
                ),
        )
        .add_paragraph(empty(800));

    pack(doc)
}

// ============================================================================
// Phiếu thu
// ============================================================================

#[derive(Debug, Clone)]
pub struct ReceiptDocData {
    pub ma_phieu_thu: i32,
    pub ma_hoa_don: i32,
    pub ma_khach_thue: Option<i32>,
    pub ten_khach_thue: String,
    pub ten_chu_tro: String,
    pub dia_chi_phong: String,
    pub ngay_thu: Option<NaiveDate>,
    pub so_tien_thu: i64,
    pub tong_tien_hoa_don: i64,
    pub thang: Option<i32>,
    pub nam: Option<i32>,
}

/// Dòng "nhãn ..... giá trị" với giá trị căn phải bằng tab stop.
fn key_value(label: &str, value: &str) -> Paragraph {
    Paragraph::new()
        .line_spacing(LineSpacing::new().after(120))
        .add_tab(Tab::new().val(TabValueType::Right).pos(7300))
        .add_run(run(format!("{label} "), 12, false))
        .add_run(run("", 12, false).add_tab().add_text(value))
}

fn money_line(label: &str, amount: i64) -> Paragraph {
    Paragraph::new()
        .line_spacing(LineSpacing::new().after(180))
        .add_tab(Tab::new().val(TabValueType::Right).pos(7300))
        .add_run(run(format!("{label} "), 12, false))
        .add_run(
            run("", 13, true)
                .color("FF0000")
                .add_tab()
                .add_text(fmt_vnd(amount)),
        )
}

fn separator() -> Paragraph {
    Paragraph::new()
        .align(AlignmentType::Center)
        .add_run(run("_".repeat(50), 12, false).color("A0A0A0"))
}

/// Phiếu thu (giống `PhieuThuExporter.exportPhieuThu`).
pub fn receipt_docx(d: &ReceiptDocData) -> Result<Vec<u8>, String> {
    let ngay_thu = d
        .ngay_thu
        .map(|n| n.format("%d - %m - %Y").to_string())
        .unwrap_or_default();
    let thang = d.thang.map(|v| v.to_string()).unwrap_or_default();
    let nam = d.nam.map(|v| v.to_string()).unwrap_or_default();

    let doc = Docx::new()
        .add_paragraph(centered(&d.ten_chu_tro, 14, true))
        .add_paragraph(centered("PHIẾU THU", 18, true))
        .add_paragraph(centered(&d.dia_chi_phong, 12, false))
        .add_paragraph(centered(&format!("Tháng {thang} năm {nam}"), 12, false))
        .add_paragraph(empty(400))
        .add_paragraph(separator())
        .add_paragraph(key_value("Mã phiếu thu:", &d.ma_phieu_thu.to_string()))
        .add_paragraph(key_value("Mã hóa đơn:", &d.ma_hoa_don.to_string()))
        .add_paragraph(key_value(
            "Mã khách ĐD:",
            &d.ma_khach_thue.map(|v| v.to_string()).unwrap_or_default(),
        ))
        .add_paragraph(key_value("Tên Khách ĐD:", &d.ten_khach_thue))
        .add_paragraph(key_value("Ngày tạo:", &ngay_thu))
        .add_paragraph(separator())
        .add_paragraph(money_line("Tiền nợ:", d.tong_tien_hoa_don))
        .add_paragraph(money_line("Đã trả:", d.so_tien_thu))
        .add_paragraph(separator())
        .add_paragraph(
            Paragraph::new().align(AlignmentType::Both).add_run(
                run(
                    "Lưu ý: - Số tiền trên có thể bao gồm phí trọ, phí dịch vụ và tiền nợ theo quy định của phòng cung cấp. – \
                     Quý khách vui lòng kiểm tra và đóng phí đúng hạn để đảm bảo không bị đưa vào danh sách nợ xấu theo quy định.",
                    11,
                    false,
                )
                .italic(),
            ),
        );

    pack(doc)
}
