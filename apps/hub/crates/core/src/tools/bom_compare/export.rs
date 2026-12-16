//! BOM 비교 결과 엑셀 내보내기 — 원본 `core/bom.py` 의 `export_xlsx`(openpyxl). 시트 "비교"·"요약", 임시 파일 + 바꿔 끼우기.
//! 원본은 openpyxl 로 새 통합문서를 만든다. 이 판은 쓰기 전용 `rust_xlsxwriter` 로 같은 시트·열·서식(채움색·굵게·가운데·틀 고정·
//! 자동 필터·열 너비)을 만든다(원본과 칸 값·주요 서식이 같은지는 `tests/python_roundtrip` 에서 openpyxl 로 둘 다 읽어 견준다).

use std::fs;
use std::path::Path;

use rust_xlsxwriter::{Color, Format, FormatAlign, Workbook, Worksheet, XlsxError};

use super::*;
use crate::excel_io::{num_or_str, CellValue};

/// 엑셀 내보내기 채움색 — openpyxl ARGB(FF + RRGGBB) 표기. 원본 `EXPORT_COLORS`.
pub struct ExportColors {
    pub header_fill: &'static str,
    pub header_font: &'static str,
    pub added: &'static str,
    pub removed: &'static str,
    pub changed: &'static str,
    pub changed_cell: &'static str,
    /// 요약 시트 A열 굵게
    pub label_bold: bool,
}

pub const EXPORT_COLORS: ExportColors = ExportColors {
    header_fill: "FF262A31",
    header_font: "FFE6E8EC",
    added: "FFDCEFE1",
    removed: "FFF6DCDC",
    changed: "FFFBF0D2",
    changed_cell: "FFFFD966",
    label_bold: true,
};

/// "FFRRGGBB" → 색
pub(crate) fn argb(s: &str) -> Color {
    Color::RGB(u32::from_str_radix(&s[2..], 16).unwrap_or(0))
}

/// openpyxl 이 셀에 못 넣는 제어 문자(`ILLEGAL_CHARACTERS_RE`: \x00-\x08, \x0b-\x0c, \x0e-\x1f)가 있는가.
pub fn has_illegal_chars(s: &str) -> bool {
    s.chars().any(|c| matches!(c, '\u{0}'..='\u{8}' | '\u{b}'..='\u{c}' | '\u{e}'..='\u{1f}'))
}

/// 열 너비 계산용 글자 수(파이썬 `len(str(value))`).
fn shown_len(v: &CellValue) -> usize {
    match v {
        CellValue::Empty => 0,
        CellValue::Int(i) => i.to_string().chars().count(),
        CellValue::Float(f) => f.to_string().chars().count(),
        CellValue::Text(t) => t.chars().count(),
    }
}

/// 열 너비(글자 수) → 픽셀. 엑셀 파일 안 `width` 값이 openpyxl 이 쓰는 값과 같아지게 한다(최대 숫자 폭 7픽셀).
pub(crate) fn width_px(chars: f64) -> u32 {
    (chars * 7.0).round() as u32
}

pub(crate) fn write_cell(ws: &mut Worksheet, row: u32, col: u16, v: &CellValue, fmt: Option<&Format>) -> Result<(), XlsxError> {
    match (v, fmt) {
        (CellValue::Empty, Some(f)) => ws.write_blank(row, col, f).map(|_| ()),
        (CellValue::Empty, None) => Ok(()),
        (CellValue::Int(i), Some(f)) => ws.write_number_with_format(row, col, *i as f64, f).map(|_| ()),
        (CellValue::Int(i), None) => ws.write_number(row, col, *i as f64).map(|_| ()),
        (CellValue::Float(x), Some(f)) => ws.write_number_with_format(row, col, *x, f).map(|_| ()),
        (CellValue::Float(x), None) => ws.write_number(row, col, *x).map(|_| ()),
        (CellValue::Text(t), Some(f)) if !t.is_empty() => ws.write_string_with_format(row, col, t, f).map(|_| ()),
        (CellValue::Text(t), None) if !t.is_empty() => ws.write_string(row, col, t).map(|_| ()),
        (CellValue::Text(_), Some(f)) => ws.write_blank(row, col, f).map(|_| ()),
        (CellValue::Text(_), None) => Ok(()),
    }
}

fn text(s: &str) -> CellValue {
    CellValue::Text(s.to_string())
}

fn opt_text(v: &Option<String>) -> CellValue {
    num_or_str(v.as_deref())
}

/// 비교 결과를 엑셀로 저장한다(시트 "비교"·"요약"). 임시 파일 + 바꿔 끼우기. 실패해도 패닉 없이 `Err("종류: 메시지")`
/// (성공이면 `Ok`) — 원본은 `{"error": 메시지}` 를 돌려주고 성공이면 "".
pub fn export_xlsx(a: &Parsed, b: &Parsed, result: &CompareResult, path: &Path, file_a_name: &str, file_b_name: &str) -> Result<(), String> {
    let rows = build_rows(result);
    // openpyxl 은 칸에 못 넣는 제어 문자가 있으면 IllegalCharacterError 를 낸다
    for v in rows.iter().flatten().chain(summary_rows(a, b, result, file_a_name, file_b_name).iter().flatten()) {
        if let CellValue::Text(t) = v {
            if has_illegal_chars(t) {
                return Err(format!("IllegalCharacterError: {t} cannot be used in worksheets."));
            }
        }
    }
    let tmp = {
        let mut n = path.as_os_str().to_owned();
        n.push(".tmp");
        std::path::PathBuf::from(n)
    };
    let written = write_book(a, b, result, &rows, file_a_name, file_b_name, &tmp);
    let outcome = written.and_then(|()| fs::rename(&tmp, path).map_err(|e| format!("OSError: {e}")));
    if outcome.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    outcome
}

/// "비교" 시트의 본문 줄(머리글 제외) — 원본 `vals`.
fn build_rows(result: &CompareResult) -> Vec<Vec<CellValue>> {
    let mut out = Vec::new();
    for rec in &result.rows {
        let mut vals = vec![text(&rec.status), text(&rec.base), opt_text(&rec.a_seq), opt_text(&rec.b_seq)];
        for (k, _label) in COMPARE_FIELDS {
            let (va, vb) = match rec.field(k) {
                Some((a, b)) => (a.clone(), b.clone()),
                None => (Some("-".to_string()), Some("-".to_string())),
            };
            if k == "qty" {
                // 순서·소요량은 숫자 셀로(정렬·합계·필터). Rev 는 문자열 그대로.
                vals.push(opt_text(&va));
                vals.push(opt_text(&vb));
            } else {
                vals.push(va.map_or(CellValue::Empty, |s| text(&s)));
                vals.push(vb.map_or(CellValue::Empty, |s| text(&s)));
            }
        }
        let changed: Vec<&str> = COMPARE_FIELDS.iter().filter(|(k, _)| rec.changed.iter().any(|c| c == k)).map(|(_, l)| *l).collect();
        vals.push(text(&changed.join(", ")));
        out.push(vals);
    }
    out
}

fn num(n: usize) -> CellValue {
    CellValue::Int(n as i64)
}

/// "요약" 시트의 줄 — 원본 `rows2` 와 이어 붙인 차이·경고 줄.
fn summary_rows(a: &Parsed, b: &Parsed, result: &CompareResult, name_a: &str, name_b: &str) -> Vec<Vec<CellValue>> {
    let s = &result.summary;
    let blank = || vec![text(""), text("")];
    let mut rows: Vec<Vec<CellValue>> = vec![
        vec![text("파일 A"), text(name_a)],
        vec![text("파일 B"), text(name_b)],
        blank(),
        vec![text("품번 A"), text(&a.header.pn)],
        vec![text("품명 A"), text(&a.header.name)],
        vec![text("품번 B"), text(&b.header.pn)],
        vec![text("품명 B"), text(&b.header.name)],
        blank(),
        vec![text("추가"), num(s.added)],
        vec![text("삭제"), num(s.removed)],
        vec![text("변경"), num(s.changed)],
        vec![text("동일"), num(s.same)],
    ];
    if !s.header_diff.is_empty() {
        rows.push(blank());
        rows.push(vec![text("머리 정보 차이"), text("")]);
        for d in &s.header_diff {
            rows.push(vec![text(&d.key), text(&format!("A: {}  /  B: {}", d.a, d.b))]);
        }
    }
    if let Some((va, vb)) = &s.notes_diff {
        rows.push(blank());
        rows.push(vec![text("꼬리 비고 차이"), text("")]);
        rows.push(vec![text("A"), text(va)]);
        rows.push(vec![text("B"), text(vb)]);
    }
    if !s.warnings.is_empty() {
        rows.push(blank());
        rows.push(vec![text("경고"), text("")]);
        for w in &s.warnings {
            rows.push(vec![text(""), text(w)]);
        }
    }
    rows
}

pub(crate) fn xerr(e: XlsxError) -> String {
    format!("XlsxError: {e}")
}

fn write_book(
    a: &Parsed,
    b: &Parsed,
    result: &CompareResult,
    rows: &[Vec<CellValue>],
    file_a_name: &str,
    file_b_name: &str,
    out: &Path,
) -> Result<(), String> {
    let mut wb = Workbook::new();
    let c = &EXPORT_COLORS;

    // ---- "비교" 시트
    let mut head: Vec<String> = ["상태", "P/N", "A 순서", "B 순서"].iter().map(|s| s.to_string()).collect();
    for (_k, label) in COMPARE_FIELDS {
        head.push(format!("{label} A"));
        head.push(format!("{label} B"));
    }
    head.push("바뀐 항목".to_string());
    let ncols = head.len(); // 23

    let head_fmt = Format::new().set_bold().set_font_color(argb(c.header_font)).set_background_color(argb(c.header_fill)).set_align(FormatAlign::Center);
    let row_fmt = |status: &str| -> Option<Format> {
        let color = match status {
            STATUS_ADD => c.added,
            STATUS_DEL => c.removed,
            STATUS_CHG => c.changed,
            _ => return None,
        };
        Some(Format::new().set_background_color(argb(color)))
    };
    let changed_fmt = Format::new().set_background_color(argb(c.changed_cell));

    {
        let ws = wb.add_worksheet();
        ws.set_name("비교").map_err(xerr)?;
        let mut widths: Vec<usize> = Vec::with_capacity(ncols);
        for (i, h) in head.iter().enumerate() {
            ws.write_string_with_format(0, i as u16, h, &head_fmt).map_err(xerr)?;
            widths.push(h.chars().count());
        }
        ws.set_freeze_panes(1, 0).map_err(xerr)?;
        for (n, (rec, vals)) in result.rows.iter().zip(rows).enumerate() {
            let r = (n + 1) as u32;
            let fill = row_fmt(&rec.status);
            for (ci, v) in vals.iter().enumerate() {
                // 변경 행 안에서 실제로 바뀐 칸(Rev A/B 부터 A·B 쌍)
                let is_changed = ci >= 4 && ci < 4 + 2 * COMPARE_FIELDS.len() && rec.changed.iter().any(|k| *k == COMPARE_FIELDS[(ci - 4) / 2].0);
                let fmt = if is_changed { Some(&changed_fmt) } else { fill.as_ref() };
                write_cell(ws, r, ci as u16, v, fmt).map_err(xerr)?;
                widths[ci] = widths[ci].max(shown_len(v));
            }
        }
        for (ci, w) in widths.iter().enumerate() {
            let width = (*w + 2).clamp(8, 42) as f64;
            ws.set_column_width_pixels(ci as u16, width_px(width)).map_err(xerr)?;
        }
        ws.autofilter(0, 0, result.rows.len() as u32, (ncols - 1) as u16).map_err(xerr)?;
    }

    // ---- "요약" 시트
    {
        let ws = wb.add_worksheet();
        ws.set_name("요약").map_err(xerr)?;
        let bold = Format::new().set_bold();
        for (r, vals) in summary_rows(a, b, result, file_a_name, file_b_name).iter().enumerate() {
            for (ci, v) in vals.iter().enumerate() {
                let fmt = if ci == 0 && c.label_bold { Some(&bold) } else { None };
                write_cell(ws, r as u32, ci as u16, v, fmt).map_err(xerr)?;
            }
        }
        ws.set_column_width_pixels(0, width_px(16.0)).map_err(xerr)?;
        ws.set_column_width_pixels(1, width_px(70.0)).map_err(xerr)?;
    }

    wb.save(out).map_err(xerr)
}
