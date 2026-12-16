//! xlsx 파일 교환(W7-5 P5-IO1, design-plan 14절·위험표) — '파일 교환'이지 라이브 Excel 이 아니다.
//! - 읽기(`calamine` 0.38.0): 수식 칸은 저장된 캐시값을 값으로 두고 `uncertain` 표지를 단다(패드는 Excel 수식을 계산하지 않는다).
//! - 쓰기(`rust_xlsxwriter` 0.102.0): 값 + 수식 원문, 결과값은 쓰지 않고 `fullCalcOnLoad="1"` 재계산 플래그만 둔다.
//!   `Workbook::set_calculation_mode(Automatic)` 이 `xl/workbook.xml` 의 `<calcPr calcId="124519" fullCalcOnLoad="1"/>` 를 쓴다
//!   (docs.rs rust_xlsxwriter 0.102.0 `CalculationMode`, 소스 `workbook.rs` `write_calc_pr`) — 수식이 없는 파일에도 같이 들어간다.
//! - 단위 줄: 표의 1행 = 열 이름, 2행 = 단위 줄, 3행부터 자료(`to_table`·`write_table`). 위치는 시트의 A1 기준이다.
//!
//! 신뢰 안 된 파일: 입력 바이트·압축 해제 크기·칸 수·칸 글 합계에 상한을 두고, 시트 자료는 calamine 의 한 칸씩 읽기로 훑어 상한을 넘으면 그 자리에서 멈춘다.
//! 공유 문자열·스타일은 calamine 이 통째로 메모리에 푼다 — 그 크기는 압축 해제 상한이 막는다. 공유 문자열 선언 개수(`uniqueCount`)는 그 항목의 실제 크기로 먼저 막고(`check_shared_strings`),
//! calamine 호출 전체는 `catch_unwind` 로 감싸 손상 주소의 패닉을 오류로 바꾼다(`read`).
//!
//! 글 표시 관례 `[AI 제안]`(미니 시트 W8-1 이 따라야 함): 시트 영역 칸 글이 `'` 로 시작하면 그 앞 `'` 하나는 글 표시이고 나머지가 글 값이다.
//! `to_sheet` 는 `=`·`'` 로 시작하는 글 값 앞에 `'` 를 붙이고, `write_sheet` 는 `'` 로 시작하는 칸을 수식·숫자로 보지 않고 첫 `'` 를 떼어 글 칸으로 쓴다.
use std::{collections::HashMap, io, io::Cursor, io::Read, path::Path};

use calamine::{DataRef, Reader, Xlsx, XlsxError, XlsxFormulaMetadata, expand_shared_formula, open_workbook_from_rs};
use pad_core::regions::{sheet, table};
use rust_xlsxwriter::{CalculationMode, Workbook as XlsxWorkbook, Worksheet};
use zip::ZipArchive;

/// 입력 파일 바이트 상한 `[AI 제안]` — 옛 Excel 자료 파일 대부분(수 MB)을 넉넉히 덮고 압축 폭탄은 막는 크기.
pub const MAX_INPUT_BYTES: usize = 32 * 1024 * 1024;
/// 압축을 푼 뒤 모든 항목의 선언 크기 합 상한 `[AI 제안]` — calamine 이 공유 문자열·스타일을 통째로 푸는 메모리의 한계.
pub const MAX_UNPACKED_BYTES: u64 = 128 * 1024 * 1024;
/// zip 항목 수 상한 `[AI 제안]`.
pub const MAX_ENTRIES: usize = 10_000;
/// 읽은 칸 글(값 글 + 수식 원문) 합계 상한 `[AI 제안]` — 공유 문자열 하나를 여러 칸이 가리키는 부풀리기를 막는다.
pub const MAX_TEXT_TOTAL: usize = 16 * 1024 * 1024;
/// 읽는 칸 수 상한은 sheet 영역의 `MAX_CELLS`(100,000)를 따른다(통합 문서 전체 합).
pub use sheet::MAX_CELLS;

/// 칸 값. 날짜 칸은 calamine 이 주는 Excel 일련 수 그대로 `Number` 가 된다(변환하지 않음).
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Empty,
    /// f64 그대로(왕복에서 같은 f64). 글로는 [`Value::text`] — Rust 의 `{}` 는 같은 f64 로 되읽히는 가장 짧은 글이다.
    Number(f64),
    Text(String),
    Bool(bool),
    /// `#DIV/0!` 같은 오류 글.
    Error(String),
}

impl Value {
    /// 표·시트 칸 글. 참거짓은 `TRUE`·`FALSE` `[AI 제안]`.
    pub fn text(&self) -> String {
        match self {
            Value::Empty => String::new(),
            Value::Number(n) => n.to_string(),
            Value::Text(s) | Value::Error(s) => s.clone(),
            Value::Bool(b) => if *b { "TRUE" } else { "FALSE" }.into(),
        }
    }

    fn is_blank(&self) -> bool {
        matches!(self, Value::Empty) || matches!(self, Value::Text(s) if s.is_empty())
    }
}

/// 읽은 칸. `row`·`col` 은 0 부터. 값도 수식도 없는 칸은 담지 않는다.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub row: u32,
    pub col: u32,
    /// 수식 칸이면 파일에 저장된 캐시값(없으면 `Empty`).
    pub value: Value,
    /// 수식 원문(앞의 `=` 없이). 공유 수식은 칸 위치에 맞게 펼친다. 펼치지 못하면 `None` 이어도 `uncertain` 은 켜진다.
    pub formula: Option<String>,
    /// 수식 칸 = 저장값의 유효성 미상(패드가 다시 계산하지 않았다).
    pub uncertain: bool,
}

/// 시트 하나. 칸은 (행, 열) 순.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub name: String,
    pub cells: Vec<Cell>,
}

impl Sheet {
    /// 유효성 미상(수식) 칸 수.
    pub fn uncertain_count(&self) -> usize {
        self.cells.iter().filter(|c| c.uncertain).count()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Workbook {
    /// 파일의 시트 순서.
    pub sheets: Vec<Sheet>,
}

#[derive(Default)]
struct Budget {
    cells: usize,
    text: usize,
}

fn from_ref(v: &DataRef<'_>) -> Value {
    match v {
        DataRef::Empty => Value::Empty,
        DataRef::Int(i) => Value::Number(*i as f64),
        DataRef::Float(f) if f.is_finite() => Value::Number(*f),
        DataRef::Float(_) => Value::Error("#NUM!".into()),
        DataRef::String(s) | DataRef::DateTimeIso(s) | DataRef::DurationIso(s) => Value::Text(s.clone()),
        DataRef::SharedString(s) => Value::Text((*s).into()),
        DataRef::Bool(b) => Value::Bool(*b),
        DataRef::DateTime(d) => Value::Number(d.as_f64()),
        DataRef::Error(e) => Value::Error(e.to_string()),
    }
}

/// zip 이 맞고 항목 수·압축 해제 선언 크기가 상한 안인가(zip 크레이트는 선언 크기를 넘는 해제를 오류로 막는다 — `crc32.rs` 의 `size_limit`).
fn check_archive(bytes: &[u8]) -> Result<(), String> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| "xlsx(zip) 파일이 아니거나 손상되었습니다".to_string())?;
    if zip.len() > MAX_ENTRIES {
        return Err(format!("xlsx 안 항목이 {MAX_ENTRIES}개를 넘습니다"));
    }
    let mut total = 0u64;
    let mut shared = Vec::new();
    for i in 0..zip.len() {
        let raw = zip.by_index_raw(i).map_err(|_| "xlsx(zip) 항목을 읽을 수 없습니다".to_string())?;
        total = total.saturating_add(raw.size());
        // calamine 은 관계 파일이 가리키는 폴더의 `sharedStrings.xml` 을 `\`→`/`·ASCII 소문자로 맞춰 찾는다(`xlsx/mod.rs` 351, `utils.rs` 214). 폴더를 따로 풀지 않고 끝 이름이 같은 항목을 모두 본다.
        if raw.name().is_ok_and(|n| matches!(n.replace('\\', "/").to_ascii_lowercase().rsplit('/').next(), Some("sharedstrings.xml"))) {
            shared.push(i);
        }
        if total > MAX_UNPACKED_BYTES {
            return Err(format!("xlsx 를 풀면 {} MiB 를 넘습니다", MAX_UNPACKED_BYTES / 1024 / 1024));
        }
    }
    shared.into_iter().try_for_each(|i| check_shared_strings(&mut zip, i))
}

/// calamine 은 첫 `<sst>` 시작 태그의 `uniqueCount="N"` 만큼 문자열 벡터를 먼저 예약한다(`xlsx/mod.rs` 362-365, 숫자가 아니면 예약 안 함. `count` 는 읽지 않는다 —
/// `count` 는 칸 참조 총수라 같은 글을 여러 칸이 가리키는 정상 파일에서 항목 수보다 커서 막지 않는다). `<si/>` 하나는 최소 5바이트이므로 N 이 항목의 실제 바이트 수 / 5 를 넘는 선언은 거짓이다.
/// 시작 태그를 따로 해석하면 calamine(quick-xml)과 해석이 갈리는 틈(주석·처리 명령 안의 가짜 `<sst>`)으로 거짓 선언을 숨길 수 있다 —
/// 태그를 가리지 않고 항목 전체에서 `uniqueCount` 뒤에 오는 수를 모두 보아 가장 큰 값으로 판정한다(따옴표가 없어도 수로 본다).
fn check_shared_strings(zip: &mut ZipArchive<Cursor<&[u8]>>, i: usize) -> Result<(), String> {
    const KEY: &[u8] = b"uniqueCount";
    let bad = || "xlsx 공유 문자열(sharedStrings.xml)을 읽을 수 없습니다".to_string();
    let mut data = Vec::new();
    zip.by_index(i).map_err(|_| bad())?.read_to_end(&mut data).map_err(|_| bad())?;
    let number_after = |at: usize| {
        let rest = data[at + KEY.len()..].trim_ascii_start().strip_prefix(b"=")?.trim_ascii_start();
        let rest = rest.strip_prefix(b"\"").or_else(|| rest.strip_prefix(b"'")).unwrap_or(rest).trim_ascii_start();
        let rest = rest.strip_prefix(b"+").unwrap_or(rest);
        let digits = &rest[..rest.iter().take_while(|b| b.is_ascii_digit()).count()];
        // 자릿수가 u64 를 넘으면 가장 큰 값으로 본다.
        (!digits.is_empty()).then(|| std::str::from_utf8(digits).ok().and_then(|d| d.parse().ok()).unwrap_or(u64::MAX))
    };
    let declared = data.windows(KEY.len()).enumerate().filter(|(_, w)| *w == KEY).filter_map(|(at, _)| number_after(at)).max().unwrap_or(0);
    let actual = data.len() as u64;
    if declared > actual / 5 {
        return Err(format!("xlsx 공유 문자열 선언 개수 {declared} 가 항목 크기({actual} 바이트)에 비해 너무 큽니다"));
    }
    Ok(())
}

/// xlsx 바이트를 읽는다. 열 수 없는 파일·시트 0개·상한 초과는 오류, 병합 칸은 왼쪽 위 칸만 값이다.
pub fn read(bytes: &[u8]) -> Result<Workbook, String> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(format!("xlsx 파일이 {} MiB 를 넘습니다", MAX_INPUT_BYTES / 1024 / 1024));
    }
    check_archive(bytes)?;
    // calamine 은 손상된 칸 주소·역순 dimension 에서 산술 넘침으로 패닉한다(검증 빌드, `xlsx/mod.rs` 3048·3096·3112). 저장소는 release 도 unwind 라 잡아서 오류로 바꾼다.
    std::panic::catch_unwind(|| read_unchecked(bytes)).unwrap_or_else(|_| Err("읽을 수 없는 xlsx 입니다(칸 주소 또는 구조가 손상되었습니다)".into()))
}

fn read_unchecked(bytes: &[u8]) -> Result<Workbook, String> {
    let mut xl: Xlsx<Cursor<&[u8]>> = open_workbook_from_rs(Cursor::new(bytes)).map_err(|e| format!("xlsx 를 열 수 없습니다: {e}"))?;
    let names = xl.sheet_names();
    if names.is_empty() {
        return Err("시트가 없는 xlsx 입니다".into());
    }
    let mut budget = Budget::default();
    let mut sheets = Vec::with_capacity(names.len());
    for name in names {
        sheets.push(read_sheet(&mut xl, name, &mut budget)?);
    }
    Ok(Workbook { sheets })
}

fn read_sheet(xl: &mut Xlsx<Cursor<&[u8]>>, name: String, budget: &mut Budget) -> Result<Sheet, String> {
    let mut reader = match xl.worksheet_cells_reader(&name) {
        Ok(r) => r,
        // 차트 시트처럼 칸이 없는 시트는 빈 시트로 둔다.
        Err(XlsxError::NotAWorksheet(_)) => return Ok(Sheet { name, cells: Vec::new() }),
        Err(e) => return Err(format!("시트 '{name}' 을 열 수 없습니다: {e}")),
    };
    // 공유 수식 원본: 번호 → (펼침 기준 칸, 원문). 번호는 파일이 정하므로 벡터가 아니라 해시로 쥔다(큰 번호가 메모리를 키우지 않게).
    let mut shared: HashMap<usize, ((u32, u32), String)> = HashMap::new();
    let mut cells = Vec::new();
    // calamine 의 `next_cell_with_formula` 는 공유 번호 크기만큼 벡터를 늘리므로 쓰지 않고 메타 판을 쓴다.
    while let Some(rec) = reader.next_cell_with_formula_metadata().map_err(|e| format!("시트 '{name}' 을 읽을 수 없습니다: {e}"))? {
        let uncertain = rec.formula.is_some();
        let formula = rec.formula.and_then(|f| match f {
            XlsxFormulaMetadata::Normal { formula } => Some(formula),
            XlsxFormulaMetadata::Shared { shared_index, range, formula } => {
                shared.insert(shared_index, (range.map_or(rec.pos, |r| r.start), formula.clone()));
                Some(formula)
            }
            XlsxFormulaMetadata::SharedDerived { shared_index } => {
                let (start, template) = shared.get(&shared_index)?;
                expand_shared_formula(template, *start, rec.pos).ok()
            }
            _ => None,
        });
        let value = from_ref(&rec.value);
        if value.is_blank() && !uncertain {
            continue;
        }
        let (row, col) = rec.pos;
        if row >= sheet::MAX_ROW || col >= sheet::MAX_COL {
            return Err(format!("시트 '{name}' 의 칸 위치가 Excel 한도를 넘습니다"));
        }
        budget.cells += 1;
        budget.text = budget.text.saturating_add(8 + value.text().len() + formula.as_ref().map_or(0, String::len));
        if budget.cells > MAX_CELLS {
            return Err(format!("xlsx 칸이 {MAX_CELLS}개를 넘습니다(시트 '{name}')"));
        }
        if budget.text > MAX_TEXT_TOTAL {
            return Err(format!("xlsx 칸 글이 모두 {} MiB 를 넘습니다(시트 '{name}')", MAX_TEXT_TOTAL / 1024 / 1024));
        }
        cells.push(Cell { row, col, value, formula, uncertain });
    }
    cells.sort_by_key(|c| (c.row, c.col));
    Ok(Sheet { name, cells })
}

/// 시트 → 표. 1행 = 열 이름, 2행이 단위 줄이면 단위, 그다음부터 자료. 수식 칸은 저장값 글로 들어간다(표시는 `Sheet::uncertain_count`).
/// 2행을 단위 줄로 보는 조건 `[AI 제안]`: 2행의 빈칸 아닌 칸이 모두 글(수·참거짓·오류 아님). 아니면 단위 없이 2행부터 자료.
/// 한계: 글만 든 열들로 된 표는 첫 자료 행이 단위 줄로 읽힌다 — 판정은 이 규칙 하나이고 사용자가 고르는 길은 아직 없다.
/// 표 상한(`table::MAX_ROWS`·`MAX_COLUMNS`)을 넘으면 자르지 않고 오류.
pub fn to_table(sheet: &Sheet) -> Result<table::Spec, String> {
    let Some(max_col) = sheet.cells.iter().map(|c| c.col).max() else {
        return Ok(table::Spec::default());
    };
    let ncols = max_col as usize + 1;
    if ncols > table::MAX_COLUMNS {
        return Err(format!("표는 {}열까지입니다(시트에 {ncols}열)", table::MAX_COLUMNS));
    }
    let has_units = sheet.cells.iter().filter(|c| c.row == 1).all(|c| c.value.is_blank() || matches!(c.value, Value::Text(_)));
    let first_data = if has_units { 2 } else { 1 };
    let max_row = sheet.cells.iter().map(|c| c.row).max().unwrap_or(0);
    let nrows = (max_row as usize + 1).saturating_sub(first_data as usize);
    if nrows > table::MAX_ROWS {
        return Err(format!("표는 {}행까지입니다(시트에 자료 {nrows}행)", table::MAX_ROWS));
    }
    let mut columns = vec![table::Column::default(); ncols];
    let mut rows = vec![vec![String::new(); ncols]; nrows];
    for c in &sheet.cells {
        let text = c.value.text();
        match c.row {
            0 => columns[c.col as usize].name = text,
            1 if has_units => columns[c.col as usize].unit = (!text.is_empty()).then_some(text),
            r => rows[(r - first_data) as usize][c.col as usize] = text,
        }
    }
    let spec = table::Spec { columns, cells: rows };
    spec.check()?;
    Ok(spec)
}

/// 시트 → 미니 시트 영역. 값 칸은 값 글, 수식 칸은 `=` + 수식 원문(원문을 못 얻은 수식 칸은 저장값 글). 두 번째 값 = 유효성 미상(수식) 칸 수.
/// 값이 `=`·`'` 로 시작하는 글 칸은 앞에 `'` 를 붙인다(글 표시 관례, 머리 주석) — `write_sheet` 가 수식으로 되쓰지 않게. 이름·열 너비·행 높이는 읽지 않는다.
/// `sheet::check` 를 통과해야 하고, 칸 수·칸 글 상한을 넘으면 자르지 않고 오류.
pub fn to_sheet(sheet: &Sheet) -> Result<(sheet::Spec, usize), String> {
    let mut map = serde_json::Map::new();
    for c in &sheet.cells {
        let text = match &c.formula {
            Some(f) => format!("={f}"),
            None => match c.value.text() {
                t if t.starts_with(['=', '\'']) => format!("'{t}"),
                t => t,
            },
        };
        if !text.is_empty() {
            map.insert(addr(c.row + 1, c.col + 1), serde_json::Value::String(text));
        }
    }
    let fields = if map.is_empty() { Vec::new() } else { vec![("cells".to_string(), serde_json::Value::Object(map).to_string())] };
    let spec = sheet::Spec { fields };
    sheet::check(&spec)?;
    Ok((spec, sheet.uncertain_count()))
}

/// 열 번호(1 부터)·행 번호(1 부터) → `A1`.
fn addr(row: u32, col: u32) -> String {
    let mut letters = Vec::new();
    let mut n = col;
    while n > 0 {
        letters.push(b'A' + ((n - 1) % 26) as u8);
        n = (n - 1) / 26;
    }
    letters.reverse();
    format!("{}{row}", String::from_utf8_lossy(&letters))
}

/// 글이 "이 글 그대로 숫자 칸이 되어도 되는 십진수"인가: `-`? 정수부(앞 0 없음) (`.` 소수부)? (`e` 부호? 지수)?, 유한, 유효 자릿수 15 이하(Excel 의 정밀도).
/// 그 밖(`+5`·`007`·`1_0`·`inf`·16자리 넘는 수)은 글 칸으로 쓴다 — 쓰고 읽어도 글이 바뀌지 않게. 15 자리·`-` 허용은 `[AI 제안]`.
pub(crate) fn plain_number(s: &str) -> Option<f64> {
    let b = s.strip_prefix('-').unwrap_or(s).as_bytes();
    let digits = |from: usize| b.get(from..).unwrap_or_default().iter().take_while(|c| c.is_ascii_digit()).count();
    let int = digits(0);
    if int == 0 || (int > 1 && b.first() == Some(&b'0')) {
        return None;
    }
    let mut end = int;
    let mut mantissa = int;
    if b.get(end) == Some(&b'.') {
        let frac = digits(end + 1);
        if frac == 0 {
            return None;
        }
        end += 1 + frac;
        mantissa += frac;
    }
    if matches!(b.get(end), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(b.get(end + 1), Some(b'+' | b'-')));
        let exp = digits(end + 1 + sign);
        if exp == 0 {
            return None;
        }
        end += 1 + sign + exp;
    }
    if end != b.len() || mantissa > 15 {
        return None;
    }
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// 표 영역의 입력 글을 값으로: 빈 글 → `Empty`, `plain_number` → `Number`, 나머지 `Text`. 계산값이 없을 때 호출자가 쓴다.
pub fn values_of_text(spec: &table::Spec) -> Vec<Vec<Value>> {
    spec.cells
        .iter()
        .map(|row| {
            row.iter()
                .map(|s| match plain_number(s) {
                    _ if s.is_empty() => Value::Empty,
                    Some(n) => Value::Number(n),
                    None => Value::Text(s.clone()),
                })
                .collect()
        })
        .collect()
}

/// 표 영역의 보이는 칸 값(W7-8 잇기): 입력 글(`values_of_text`)에 `=` 식 칸만 계산 결과를 덮는다 — 앱 xlsx·csv 내보내기와 CLI csv 가 같은 값을 쓴다.
/// `columns` 는 표 영역 결과의 열별 평가(`Evaluation::cells`, 열마다 행별 평가). 식 칸의 결과: 표시 수치(열 단위로 나타낸 값)가 실수면 수, 글·참거짓은 그대로, 그 밖(오류·복소수·행렬)은 오류 글.
pub fn shown_values(spec: &table::Spec, columns: Option<&[pad_core::Evaluation]>) -> Vec<Vec<Value>> {
    use pad_core::Value as V;
    let mut values = values_of_text(spec);
    for (r, row) in spec.cells.iter().enumerate() {
        for (c, text) in row.iter().enumerate() {
            let ev = columns.and_then(|cols| cols.get(c)).and_then(|col| col.cells.as_deref()?.get(r));
            if let (true, Some(ev)) = (text.trim_start().starts_with('='), ev) {
                values[r][c] = match ev.display.as_ref().map_or(&ev.value, |d| &d.numeric) {
                    V::Quantity { v, .. } => Value::Number(*v),
                    V::Str(s) => Value::Text(s.to_string()),
                    V::Bool(b) => Value::Bool(*b),
                    V::Error { msg, .. } => Value::Error(msg.clone()),
                    _ => Value::Error("#VALUE!".into()),
                };
            }
        }
    }
    values
}

fn xerr(e: rust_xlsxwriter::XlsxError) -> String {
    format!("xlsx 를 쓸 수 없습니다: {e}")
}

fn new_workbook() -> XlsxWorkbook {
    let mut wb = XlsxWorkbook::new();
    // 열 때 전체를 다시 계산한다(`fullCalcOnLoad="1"`). 기본값과 같지만 계약이므로 명시한다.
    wb.set_calculation_mode(CalculationMode::Automatic);
    wb
}

/// 칸 글은 항상 글 칸(`write_string`)으로 쓴다 — `=`·`+`·`-`·`@` 로 시작해도 수식이 되지 않는다.
fn put(ws: &mut Worksheet, row: u32, col: u16, v: &Value) -> Result<(), String> {
    let done = match v {
        Value::Empty => return Ok(()),
        Value::Number(n) if n.is_finite() => ws.write_number(row, col, *n),
        Value::Bool(b) => ws.write_boolean(row, col, *b),
        other => {
            let text = other.text();
            if text.is_empty() {
                return Ok(());
            }
            ws.write_string(row, col, text)
        }
    };
    done.map(|_| ()).map_err(xerr)
}

/// 표 영역 → xlsx. 1행 열 이름, 2행 단위 줄(단위 없는 열은 빈칸), 3행부터 `values`(spec.cells 와 같은 행·열 모양, 호출자가 준 계산값).
/// 수는 숫자 칸, 그 밖은 글 칸 — 패드 식 글을 Excel 수식으로 쓰지 않는다. 시트 이름은 `Sheet1`.
pub fn write_table(spec: &table::Spec, values: &[Vec<Value>]) -> Result<Vec<u8>, String> {
    spec.check()?;
    if values.len() != spec.cells.len() || values.iter().any(|r| r.len() != spec.columns.len()) {
        return Err("값의 행·열 수가 표와 다릅니다".into());
    }
    let mut wb = new_workbook();
    let ws = wb.add_worksheet();
    for (c, column) in spec.columns.iter().enumerate() {
        let c = c as u16; // 표 상한 64열
        put(ws, 0, c, &Value::Text(column.name.clone()))?;
        put(ws, 1, c, &Value::Text(column.unit.clone().unwrap_or_default()))?;
    }
    for (r, row) in values.iter().enumerate() {
        for (c, v) in row.iter().enumerate() {
            put(ws, r as u32 + 2, c as u16, v)?;
        }
    }
    wb.save_to_buffer().map_err(xerr)
}

/// 미니 시트 영역 → xlsx. `'` 로 시작하는 칸은 첫 `'` 를 뗀 글 칸, `=` 로 시작하는 칸은 수식(결과값은 쓰지 않는다 — 열면 다시 계산), 나머지는 `plain_number` 면 숫자 칸·아니면 글 칸.
/// 한계: 수식 원문은 그대로 Excel 에 넘긴다(Excel 문법이 아니면 Excel 이 거부할 수 있다). `names`·`cols`·`rows` 는 쓰지 않는다.
/// 수식 결과 자리에는 rust_xlsxwriter 기본값 0 이 캐시로 들어가므로 재계산하지 않는 뷰어는 0 을 보인다.
pub fn write_sheet(spec: &sheet::Spec) -> Result<Vec<u8>, String> {
    sheet::check(spec)?;
    let cells = match spec.get("cells").map(serde_json::from_str::<serde_json::Value>) {
        Some(Ok(serde_json::Value::Object(m))) => m,
        _ => serde_json::Map::new(),
    };
    let mut wb = new_workbook();
    let ws = wb.add_worksheet();
    for (a, v) in &cells {
        let (col, row) = sheet::parse_addr(a).ok_or_else(|| format!("칸 주소 '{a}' 를 읽을 수 없습니다"))?;
        let text = v.as_str().unwrap_or_default();
        let (row, col) = (row - 1, col as u16 - 1);
        if let Some(literal) = text.strip_prefix('\'') {
            put(ws, row, col, &Value::Text(literal.into()))?; // 글 표시 `'` 는 떼고 글 칸으로(수식·숫자로 보지 않는다)
            continue;
        }
        match text.strip_prefix('=') {
            Some(f) if !f.trim().is_empty() => ws.write_formula(row, col, f).map(|_| ()).map_err(xerr)?,
            _ => match plain_number(text) {
                Some(n) => ws.write_number(row, col, n).map(|_| ()).map_err(xerr)?,
                None => put(ws, row, col, &Value::Text(text.into()))?,
            },
        }
    }
    wb.save_to_buffer().map_err(xerr)
}

/// 파일로 쓴다(`write_atomic` — 임시 파일 + 교체). `overwrite` 가 false 이고 파일이 있으면 쓰지 않고 오류.
/// 덮어쓰기 거절은 대상 자리를 `create_new` 로 먼저 원자적으로 잡아 지킨다 — 확인 뒤 교체(두 단계)는 동시 저장이 서로를 덮는다. 쓰기가 실패하면 잡은 빈 자리를 지운다.
/// 폴더가 있는지·확장자가 `.xlsx` 인지는 호출자가 본다.
pub fn save(path: &Path, bytes: &[u8], overwrite: bool) -> Result<(), String> {
    save_guarded(path, bytes, overwrite, &|| Ok(()))
}

/// `save` 인데 교체(rename) 직전에 `before_rename` 을 부른다. 오류를 돌려주면 쓰지 않고 임시 파일을 지운다(`write_atomic_guarded` 와 같은 길).
/// `overwrite` 가 false 이면 잡아 둔 빈 자리를 지켜 주므로 호출자는 `overwrite` 가 true 일 때만 바깥 변경 확인을 건다.
pub fn save_guarded(path: &Path, bytes: &[u8], overwrite: bool, before_rename: &dyn Fn() -> io::Result<()>) -> Result<(), String> {
    if !overwrite {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(path) {
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(format!("'{}' 파일이 이미 있습니다", path.display())),
            Err(e) => return Err(e.to_string()),
        }
    }
    crate::write_atomic_guarded(path, bytes, before_rename).map_err(|e| {
        // 잡아 둔 자리가 아직 비어 있을 때만 지운다 — 그 사이 다른 프로그램이 쓴 내용을 지우지 않는다.
        // shortcut: 길이 확인과 지우기 사이 틈은 남는다(파일 잠금 없이는 못 막음), 잠금이 필요해지면 고친다.
        if !overwrite && std::fs::metadata(path).is_ok_and(|m| m.len() == 0) {
            let _ = std::fs::remove_file(path);
        }
        e.to_string()
    })
}
