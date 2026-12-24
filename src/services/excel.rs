//! Đọc / ghi Excel (thay cho Apache POI).

use std::io::Cursor;

use calamine::{open_workbook_auto_from_rs, Data, Reader};
use rust_xlsxwriter::Workbook;

#[derive(Debug, Clone)]
pub enum Cell {
    Empty,
    Number(f64),
    Text(String),
}

impl Cell {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Cell::Number(n) => Some(*n),
            Cell::Text(s) => s.trim().replace(',', ".").parse().ok(),
            Cell::Empty => None,
        }
    }

    pub fn as_string(&self) -> Option<String> {
        match self {
            Cell::Text(s) => Some(s.clone()),
            Cell::Number(n) if n.fract() == 0.0 => Some(format!("{}", *n as i64)),
            Cell::Number(n) => Some(n.to_string()),
            Cell::Empty => None,
        }
    }
}

/// Đọc sheet đầu tiên của file `.xlsx` / `.xls` / `.ods`.
pub fn read_first_sheet(bytes: Vec<u8>) -> Result<Vec<Vec<Cell>>, String> {
    let mut workbook = open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let range = workbook
        .worksheet_range_at(0)
        .ok_or_else(|| "File không có sheet nào".to_string())?
        .map_err(|e| e.to_string())?;

    Ok(range
        .rows()
        .map(|row| {
            row.iter()
                .map(|c| match c {
                    Data::Int(i) => Cell::Number(*i as f64),
                    Data::Float(f) => Cell::Number(*f),
                    Data::String(s) => Cell::Text(s.clone()),
                    Data::Bool(b) => Cell::Text(b.to_string()),
                    _ => Cell::Empty,
                })
                .collect()
        })
        .collect())
}

/// Ghi một sheet gồm dòng tiêu đề và dữ liệu, trả về nội dung file `.xlsx`.
pub fn write_sheet(name: &str, headers: &[&str], rows: &[Vec<Cell>]) -> Result<Vec<u8>, String> {
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.set_name(name).map_err(|e| e.to_string())?;

    for (c, h) in headers.iter().enumerate() {
        sheet
            .write_string(0, c as u16, *h)
            .map_err(|e| e.to_string())?;
    }
    for (r, row) in rows.iter().enumerate() {
        let r = (r + 1) as u32;
        for (c, cell) in row.iter().enumerate() {
            let c = c as u16;
            match cell {
                Cell::Number(n) => {
                    sheet.write_number(r, c, *n).map_err(|e| e.to_string())?;
                }
                Cell::Text(s) => {
                    sheet
                        .write_string(r, c, s.as_str())
                        .map_err(|e| e.to_string())?;
                }
                Cell::Empty => {}
            }
        }
    }
    workbook.save_to_buffer().map_err(|e| e.to_string())
}
