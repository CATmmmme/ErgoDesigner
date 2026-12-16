//! 엑셀 읽기 공용 — 시트 하나를 문자열 격자로 읽고, 형식·오류 문구·숫자 표기 규칙을 지닌다.
//! 원본: drawbom/core/excel_io.py (옛 tools/bom_compare.py 의 읽기 계열)
//!
//! - [`read_grid`]: 예외 대신 [`GridResult`] 로 돌려준다. 파이썬 판은 .xls 를 xlrd(실패하면 calamine), .xlsx 를
//!   openpyxl 로 읽었다 — 이 판은 둘 다 `calamine`(Rust) 하나로 읽는다(확장자로 읽는 방식을 고르는 것은 원본과 같다).
//! - [`sniff_format`]: 파일 앞 8바이트(매직)로 실제 형식을 가린다.
//! - 오류 문구는 "할 일 — 왜 그런가 (원인: 라이브러리 원문)" 순서다. [`error_head`] 가 원인 앞부분만 뗀다.
//! - 숫자 헬퍼 [`norm_num`] · [`try_float`] · [`num_or_str`] (옛 `_norm_num` 등).
//!
//! 쓰기(`save_workbook_atomic`)와 BOM 머리글 판별(`row_has_bom_header` — bom 모듈에 의존)은 이 판에서 W5 가 맡는다 —
//! 그래서 `read_grid` 는 머리글 판정 함수를 호출하는 쪽이 넘긴다.

use std::fs;
use std::io::Read;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

use calamine::{open_workbook, Data, ExcelDateTime, Range, Reader, Xls, Xlsx};
use chrono::{NaiveDate, NaiveDateTime, NaiveTime};

// ===========================================================================
// 숫자 헬퍼
// ===========================================================================

/// 파이썬 `float(str)` — 앞뒤 공백을 떼고, 숫자 사이의 밑줄을 받는다. 못 읽으면 None.
pub fn try_float(v: &str) -> Option<f64> {
    let s = v.trim();
    if s.is_empty() {
        return None;
    }
    let cleaned: String;
    let s = if s.contains('_') {
        // 밑줄은 숫자와 숫자 사이에만 쓸 수 있다("1_0" 가능, "_1"·"1_"·"1__0" 불가)
        let b = s.as_bytes();
        for (i, &c) in b.iter().enumerate() {
            if c == b'_' && !(i > 0 && b[i - 1].is_ascii_digit() && b.get(i + 1).is_some_and(u8::is_ascii_digit)) {
                return None;
            }
        }
        cleaned = s.replace('_', "");
        cleaned.as_str()
    } else {
        s
    };
    s.parse::<f64>().ok()
}

/// 파이썬 `"%.15g" % f` (유한한 값).
fn fmt_g15(f: f64) -> String {
    if f == 0.0 {
        return if f.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    let e = format!("{f:.14e}"); // 유효숫자 15자리(올바른 반올림)
    let (mant, exp) = e.split_once('e').expect("exp");
    let exp: i32 = exp.parse().expect("exp int");
    if !(-4..15).contains(&exp) {
        let m = if mant.contains('.') { mant.trim_end_matches('0').trim_end_matches('.') } else { mant };
        let sign = if exp < 0 { '-' } else { '+' };
        format!("{m}e{sign}{:02}", exp.abs())
    } else {
        let s = format!("{:.*}", (14 - exp).max(0) as usize, f);
        if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
    }
}

/// 파이썬 `str(float)` 의 nan·inf 글자.
fn nonfinite_str(f: f64) -> String {
    if f.is_nan() { "nan" } else if f > 0.0 { "inf" } else { "-inf" }.to_string()
}

/// 숫자를 사람이 읽는 표기로. 정수면 "1", 아니면 `%.15g` (1.0→"1", 8284.1→"8284.1").
/// [사용자 2026-11-12] 엑셀 숫자 칸의 15자리 반올림을 받아들임(0.1*3*10 → "3").
pub fn norm_f64(f: f64) -> String {
    if !f.is_finite() {
        return nonfinite_str(f);
    }
    if f == f.trunc() && f.abs() < 1e15 {
        return format!("{}", f as i64);
    }
    fmt_g15(f)
}

/// 글자를 숫자 표기로(숫자가 아니거나 nan·inf 면 글자 그대로) — 파이썬 `norm_num` 의 글자 입력.
pub fn norm_num(x: &str) -> String {
    match try_float(x) {
        Some(f) if f.is_finite() => norm_f64(f),
        _ => x.to_string(),
    }
}

/// 엑셀 셀에 쓸 값.
#[derive(Debug, Clone, PartialEq)]
pub enum CellValue {
    /// 빈 칸
    Empty,
    Int(i64),
    Float(f64),
    Text(String),
}

/// 숫자로 보이면 숫자(정수면 Int, 아니면 Float), 아니면 글자 그대로, 빈 값이면 빈 칸.
/// 순서·소요량처럼 "숫자로 보여야 정렬·합계·필터가 되는" 열에만 쓴다 — Rev 는 'A' 같은 값이 섞일 수 있어 글자로 둔다.
///
/// 원본과 다른 점: 파이썬 판은 "nan"·"inf" 에서 `int(f)` 가 예외를 던진다(ValueError·OverflowError). 이 판은 글자 그대로 돌려준다.
pub fn num_or_str(v: Option<&str>) -> CellValue {
    let Some(v) = v.filter(|s| !s.is_empty()) else { return CellValue::Empty };
    match try_float(v) {
        None => CellValue::Text(v.to_string()),
        Some(f) if !f.is_finite() => CellValue::Text(v.to_string()),
        Some(f) if f == f.trunc() && f.abs() < 1e15 => CellValue::Int(f as i64),
        Some(f) => CellValue::Float(f),
    }
}

// ===========================================================================
// 형식 판별과 오류 문구
// ===========================================================================
/// zip 계열(.xlsx / .xlsm)
pub const MAGIC_XLSX: &[u8] = b"PK\x03\x04";
/// OLE2 복합문서(구형 .xls)
pub const MAGIC_XLS: &[u8] = b"\xD0\xCF\x11\xE0";

/// 오류 문구 = "할 일 — 왜 그런가" + CAUSE_SEP + 원인 + CAUSE_END. 좁은 자리에서 뒤부터 잘려도 할 일이 먼저 남는다.
/// 전문은 괄호를 닫는다(안 닫으면 전문인데도 잘린 것처럼 보인다).
pub const CAUSE_SEP: &str = " (원인: ";
pub const CAUSE_END: &str = ")";
/// 한 줄짜리 자리는 끊길 수밖에 없으므로, 전문을 어디서 볼 수 있는지 같이 말한다.
pub const DETAIL_HINT: &str = " (파일 줄을 누르면 전체 안내가 뜹니다)";

/// 오류 문구에서 라이브러리 원문("(원인: …)")을 뗀 앞부분.
pub fn error_head(msg: &str) -> &str {
    msg.find(CAUSE_SEP).map_or(msg, |i| &msg[..i])
}

/// 앞 8바이트로 실제 형식을 본다 — "xlsx" / "xls" / ""(둘 다 아님). 못 읽어도 예외 없이 "" 를 돌린다.
pub fn sniff_format(path: &Path) -> &'static str {
    let mut head = [0u8; 8];
    let n = match fs::File::open(path).and_then(|mut f| f.read(&mut head)) {
        Ok(n) => n,
        Err(_) => return "",
    };
    let head = &head[..n];
    if head.starts_with(MAGIC_XLSX) {
        "xlsx"
    } else if head.starts_with(MAGIC_XLS) {
        "xls"
    } else {
        ""
    }
}

fn ext_of(fmt: &str) -> &'static str {
    if fmt == "xlsx" { ".xlsx" } else { ".xls" }
}

fn save_as(ext: &str) -> &'static str {
    if ext == ".xls" { "Excel 97-2003 통합 문서(*.xls)" } else { "Excel 통합 문서(*.xlsx)" }
}

/// 읽기가 **실패한 뒤** 라이브러리 원문 대신 내놓을 한국어 안내 문구.
/// 1) 내용은 멀쩡한데 이름(확장자)만 어긋남 → 확장자를 바꾸라. 2) 매직이 둘 다 아니거나 내용이 깨짐 → 엑셀에서 다시 저장하라.
///
/// 판별은 읽기가 실패했을 때만 한다(정상 파일의 동작을 바꾸지 않는다).
pub fn read_error_hint(path: &Path, ext: &str, cause: &str) -> String {
    let actual = sniff_format(path);
    if !actual.is_empty() && ext_of(actual) != ext {
        let want = ext_of(actual);
        return format!(
            "확장자를 {want} 로 바꾸세요 — 이름은 {ext} 이지만 실제 내용은 {want} 입니다. \
             엑셀의 '다른 이름으로 저장 → {}' 로도 됩니다.{CAUSE_SEP}{cause}{CAUSE_END}",
            save_as(want)
        );
    }
    format!("엑셀에서 다시 저장하세요 — 엑셀 파일이 아니거나 파일이 깨졌습니다.{CAUSE_SEP}{cause}{CAUSE_END}")
}

// ===========================================================================
// 셀 → 글자
// ===========================================================================
#[derive(Clone, Copy, PartialEq)]
enum Engine {
    Xls,
    Xlsx,
}

/// 파이썬 `str(timedelta)` — "1 day, 2:03:04" · "2:03:04.500000".
fn py_timedelta_str(days_value: f64) -> String {
    let total_ms = (days_value * 86_400_000.0).round() as i64;
    let days = total_ms.div_euclid(86_400_000);
    let rest = total_ms.rem_euclid(86_400_000);
    let (h, m, s, ms) = (rest / 3_600_000, rest / 60_000 % 60, rest / 1000 % 60, rest % 1000);
    let mut out = String::new();
    if days != 0 {
        out.push_str(&format!("{days} day{}, ", if days.abs() == 1 { "" } else { "s" }));
    }
    out.push_str(&format!("{h}:{m:02}:{s:02}"));
    if ms != 0 {
        out.push_str(&format!(".{:06}", ms * 1000));
    }
    out
}

fn fmt_datetime(dt: NaiveDateTime) -> String {
    use chrono::Timelike;
    if dt.hour() == 0 && dt.minute() == 0 && dt.second() == 0 {
        dt.format("%Y-%m-%d").to_string()
    } else {
        dt.format("%Y-%m-%d %H:%M").to_string()
    }
}

fn excel_datetime_text(dt: &ExcelDateTime, engine: Engine) -> String {
    let v = dt.as_f64();
    if dt.is_duration() {
        return py_timedelta_str(v);
    }
    // openpyxl(.xlsx) 는 0 이상 1 미만(하루 안)을 시각(datetime.time)으로 읽는다 → "09:30 AM".
    // .xls 는 원본에서도 calamine(python_calamine) 쪽을 거쳐 "1899-12-31 09:30" 모양이 되므로 날짜 규칙 그대로 둔다.
    if engine == Engine::Xlsx && (0.0..1.0).contains(&v) {
        let ms = (v.fract() * 86_400_000.0).round() as i64;
        if ms < 86_400_000 {
            let t = NaiveTime::from_hms_opt((ms / 3_600_000) as u32, (ms / 60_000 % 60) as u32, 0).expect("time");
            return t.format("%I:%M %p").to_string();
        }
    }
    match dt.as_datetime() {
        Some(d) => fmt_datetime(d),
        None => norm_f64(v),
    }
}

fn iso_text(s: &str) -> String {
    if let Ok(d) = NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f") {
        return fmt_datetime(d);
    }
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return d.format("%Y-%m-%d").to_string();
    }
    if let Ok(t) = NaiveTime::parse_from_str(s, "%H:%M:%S%.f") {
        return t.format("%I:%M %p").to_string();
    }
    s.to_string()
}

fn cell_text(d: &Data, engine: Engine) -> String {
    match d {
        Data::Empty => String::new(),
        Data::String(s) => s.clone(),
        Data::Float(f) => norm_f64(*f),
        Data::Int(i) => norm_f64(*i as f64),
        Data::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
        Data::Error(e) => e.to_string(),
        Data::DateTime(dt) => excel_datetime_text(dt, engine),
        Data::DateTimeIso(s) => iso_text(s),
        Data::DurationIso(s) => s.clone(),
    }
}

/// 시트 범위 → 격자. 엑셀 시트는 A1 부터이므로, 범위가 앞쪽 빈 줄·칸을 건너뛰어 시작해도 그 자리를 빈 글자로 채운다.
fn range_to_grid(range: &Range<Data>, engine: Engine) -> Vec<Vec<String>> {
    let Some((r0, c0)) = range.start() else { return vec![] };
    let (r0, c0) = (r0 as usize, c0 as usize);
    let width = c0 + range.width();
    let mut grid: Vec<Vec<String>> = vec![vec![String::new(); width]; r0];
    for row in range.rows() {
        let mut out = vec![String::new(); c0];
        out.extend(row.iter().map(|d| cell_text(d, engine)));
        grid.push(out);
    }
    grid
}

fn header_hit(grid: &[Vec<String>], pred: &dyn Fn(&[String]) -> bool) -> bool {
    grid.iter().any(|row| {
        let cells: Vec<String> = row.iter().map(|c| c.trim().to_string()).collect();
        pred(&cells)
    })
}

/// 시트가 여럿이면 시트 끝까지 `pred` 가 참인 행을 찾아 첫 시트를 고른다(없으면 첫 시트).
fn pick_sheet<RS, R>(book: &mut R, engine: Engine, pred: &dyn Fn(&[String]) -> bool) -> Result<Vec<Vec<String>>, String>
where
    R: Reader<RS>,
    RS: Read + std::io::Seek,
    R::Error: std::fmt::Display,
{
    let names = book.sheet_names();
    let Some(first) = names.first() else { return Err("ValueError: 시트가 하나도 없는 파일입니다.".into()) };
    let mut first_grid: Option<Vec<Vec<String>>> = None;
    for name in &names {
        let range = book.worksheet_range(name).map_err(|e| e.to_string())?;
        let grid = range_to_grid(&range, engine);
        if names.len() > 1 && header_hit(&grid, pred) {
            return Ok(grid);
        }
        if name == first {
            if names.len() == 1 {
                return Ok(grid);
            }
            first_grid = Some(grid);
        }
    }
    Ok(first_grid.unwrap_or_default())
}

/// `read_grid` 의 결과 — 실패하면 `grid` 는 비고 `error` 에 문구.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GridResult {
    pub grid: Vec<Vec<String>>,
    pub error: String,
}

impl GridResult {
    fn fail(error: String) -> GridResult {
        GridResult { grid: vec![], error }
    }
}

/// 시트 하나를 문자열 격자로 읽는다. 시트가 여럿이면 `header_pred(cells)` 가 참인 행이 있는 첫 시트(없으면 첫 시트).
/// `cells` 는 칸마다 앞뒤 공백을 뗀 글자다.
///
/// 원본과 다른 점: 머리글 판정 기본값(`row_has_bom_header`)은 BOM 모듈(W5)에 있어 호출하는 쪽이 판정 함수를 넘긴다.
pub fn read_grid(path: &Path, header_pred: &dyn Fn(&[String]) -> bool) -> GridResult {
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default();
    if !path.is_file() {
        return GridResult::fail(format!("파일을 찾을 수 없습니다: {}", path.display()));
    }
    let engine = match ext.as_str() {
        ".xls" => Engine::Xls,
        ".xlsx" => Engine::Xlsx,
        _ => return GridResult::fail(format!("지원하지 않는 파일 형식입니다(.xls / .xlsx 만): {ext}")),
    };
    // 깨진 파일에서 라이브러리가 멈추는(panic) 경우도 화면에 보일 오류 문구로 바꾼다.
    let read = catch_unwind(AssertUnwindSafe(|| -> Result<Vec<Vec<String>>, String> {
        match engine {
            Engine::Xls => {
                let mut book: Xls<_> = open_workbook(path).map_err(|e| format!("XlsError: {e}"))?;
                pick_sheet(&mut book, engine, header_pred)
            }
            Engine::Xlsx => {
                let mut book: Xlsx<_> = open_workbook(path).map_err(|e| format!("XlsxError: {e}"))?;
                pick_sheet(&mut book, engine, header_pred)
            }
        }
    }));
    match read {
        Ok(Ok(grid)) => GridResult { grid, error: String::new() },
        Ok(Err(cause)) => GridResult::fail(read_error_hint(path, &ext, &cause)),
        Err(_) => GridResult::fail(read_error_hint(path, &ext, "Panic: 엑셀 읽기 부품이 멈췄습니다")),
    }
}

#[cfg(test)]
mod tests;
