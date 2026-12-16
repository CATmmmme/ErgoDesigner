//! 검사 결과 엑셀 — 원본 `bomcheck/report.py`. 시트: 요약 · 비교 · 도면 · ERP. 판정·개수는 [`table`] 값(화면과 같은 규칙).
//! 원본은 openpyxl 로 새 통합문서를 만든다. 이 판은 쓰기 전용 `rust_xlsxwriter` 로 같은 시트·열·서식(머리글 굵게·틀 고정 A2·열 너비·걸린 줄
//! 채움색·요약 B열 왼쪽 맞춤)을 만든다.
//!
//! 원본과 다른 점: 임시 파일에 쓴 뒤 바꿔 끼운다(원본은 바로 저장). 글자가 '=' 로 시작해도 openpyxl 은 수식으로 넣지만 여기는 글자로 넣는다.

use std::fs;
use std::path::{Path, PathBuf};

use rust_xlsxwriter::{Color, Format, FormatAlign, Workbook};

use super::check::{table, CheckResult, VERDICTS};
use crate::excel_io::CellValue;
use crate::tools::bom_compare::export::{has_illegal_chars, width_px, write_cell, xerr};

/// 맞지 않는 줄 채움색(`FBE3E1`)
const BAD: u32 = 0xFBE3E1;

fn t(s: &str) -> CellValue {
    CellValue::Text(s.to_string())
}

fn n(v: i64) -> CellValue {
    CellValue::Int(v)
}

fn f(v: Option<f64>) -> CellValue {
    match v {
        None => CellValue::Empty,
        Some(x) => CellValue::Float(x),
    }
}

/// 파이썬 `round(x, 1)`.
fn round1(x: f64) -> f64 {
    format!("{x:.1}").parse().unwrap_or(x)
}

struct Sheet<'a> {
    title: &'a str,
    head: &'a [&'a str],
    widths: &'a [f64],
    rows: Vec<Vec<CellValue>>,
    /// 줄별 채움(비교 시트의 걸린 줄)
    fills: Vec<bool>,
    /// 요약 시트 B열 왼쪽 맞춤
    left_b: bool,
}

/// 결과를 엑셀로 저장하고 그 자리를 돌려준다. 원본 `write(res, out, erp_src)`. 실패는 `Err("종류: 메시지")`.
pub fn write(res: &CheckResult, out: &Path, erp_src: &str) -> Result<PathBuf, String> {
    let rows_ = table(res);
    let mut summ: Vec<Vec<CellValue>> = vec![
        vec![t("도면"), t(&res.dwg)],
        vec![t("BOM"), t(erp_src)],
        vec![t("모품번"), t(&res.info.header.pn)],
        vec![t("검사영역"), t(&format!("{}개", res.areas))],
        vec![t("ERP 품목"), n(res.erp.len() as i64)],
    ];
    for v in VERDICTS {
        summ.push(vec![t(v), n(rows_.iter().filter(|r| r.verdict == v).count() as i64)]);
    }
    let cmp: Vec<Vec<CellValue>> = rows_
        .iter()
        .map(|r| vec![r.no.map_or(CellValue::Empty, n), t(&r.pn), t(&r.name), t(&r.spec), f(r.erp), r.drw.map_or(CellValue::Empty, n), t(&r.verdict), t(&r.note)])
        .collect();
    let mut drw: Vec<Vec<CellValue>> = Vec::new();
    for c in &res.callouts {
        let pairs: Vec<(Option<usize>, &str)> = if c.hits.is_empty() { vec![(None, "")] } else { c.hits.iter().map(|(i, h)| (Some(*i), h.as_str())).collect() };
        for (i, how) in pairs {
            drw.push(vec![t(&c.text), n(c.qty), i.map_or(CellValue::Empty, |i| n(res.erp[i].no)), t(if how.is_empty() { "짝 없음" } else { how }), CellValue::Float(round1(c.x)), CellValue::Float(round1(c.y))]);
        }
    }
    let erp: Vec<Vec<CellValue>> =
        res.erp.iter().map(|r| vec![n(r.no), t(&r.pn), t(&r.name), t(&r.spec), t(&r.kind), t(&r.material), f(r.qty), t(&r.unit), n(r.row as i64)]).collect();
    // 시트 순서: 요약 · 비교 · 도면 · ERP
    let sheets = vec![
        Sheet { title: "요약", head: &["항목", "값"], widths: &[22.0, 60.0], rows: summ, fills: vec![], left_b: true },
        Sheet { title: "비교", head: &["순서", "품번", "품명", "규격", "ERP 수량", "도면 수량", "판정", "비고"], widths: &[6.0, 24.0, 28.0, 22.0, 9.0, 9.0, 12.0, 40.0], rows: cmp, fills: rows_.iter().map(|r| r.bad).collect(), left_b: false },
        Sheet { title: "도면", head: &["지시선 글자", "수량", "짝 ERP 순서", "짝 방법", "X", "Y"], widths: &[50.0, 7.0, 11.0, 11.0, 10.0, 10.0], rows: drw, fills: vec![], left_b: false },
        Sheet { title: "ERP", head: &["순서", "품번", "품명", "규격", "분류", "재질", "소요량", "단위", "원본 행"], widths: &[6.0, 24.0, 28.0, 22.0, 16.0, 22.0, 8.0, 6.0, 8.0], rows: erp, fills: vec![], left_b: false },
    ];
    // openpyxl 은 칸에 못 넣는 제어 문자가 있으면 IllegalCharacterError 를 낸다
    for v in sheets.iter().flat_map(|s| s.rows.iter().flatten()) {
        if let CellValue::Text(x) = v {
            if has_illegal_chars(x) {
                return Err(format!("IllegalCharacterError: {x} cannot be used in worksheets."));
            }
        }
    }
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| format!("OSError: {e}"))?;
    }
    let tmp = {
        let mut nm = out.as_os_str().to_owned();
        nm.push(".tmp");
        PathBuf::from(nm)
    };
    let outcome = write_book(&sheets, &tmp).and_then(|()| fs::rename(&tmp, out).map_err(|e| format!("OSError: {e}")));
    if let Err(e) = outcome {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(out.to_path_buf())
}

fn write_book(sheets: &[Sheet], path: &Path) -> Result<(), String> {
    let mut wb = Workbook::new();
    let bold = Format::new().set_bold();
    let bold_left = Format::new().set_bold().set_align(FormatAlign::Left);
    let left = Format::new().set_align(FormatAlign::Left);
    let bad = Format::new().set_background_color(Color::RGB(BAD));
    for s in sheets {
        let ws = wb.add_worksheet();
        ws.set_name(s.title).map_err(xerr)?;
        for (ci, h) in s.head.iter().enumerate() {
            let fmt = if s.left_b && ci == 1 { &bold_left } else { &bold };
            ws.write_string_with_format(0, ci as u16, *h, fmt).map_err(xerr)?;
        }
        for (ri, row) in s.rows.iter().enumerate() {
            for (ci, v) in row.iter().enumerate() {
                let fmt = if s.left_b && ci == 1 {
                    Some(&left)
                } else if s.fills.get(ri).copied().unwrap_or(false) {
                    Some(&bad)
                } else {
                    None
                };
                write_cell(ws, (ri + 1) as u32, ci as u16, v, fmt).map_err(xerr)?;
            }
        }
        for (ci, w) in s.widths.iter().enumerate() {
            ws.set_column_width_pixels(ci as u16, width_px(*w)).map_err(xerr)?;
        }
        ws.set_freeze_panes(1, 0).map_err(xerr)?;
    }
    wb.save(path).map_err(xerr)
}
