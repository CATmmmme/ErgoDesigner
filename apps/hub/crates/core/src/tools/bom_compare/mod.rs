//! BOM 비교(W5) — BOM 읽기·비교·엑셀 내보내기 규칙. 원본: drawbom/core/bom.py (옛 `tools/bom_compare.py` 의 순수 함수).
//!
//! 기준 서식은 "RptPDBOM 부품구성 명세표" 계열이다. 병합셀이 많은 A4 양식이라 열 위치를 하드코딩하지 않고 머리글 텍스트로
//! 찾는다. 페이지마다 머리글이 반복되고 중간에 "page: n / m" 행이 끼는 것도 서식이다.
//!
//! 모든 함수는 오류를 던지지 않고 경고를 값으로 돌려준다(원본과 같다). 규칙(머리글 찾기·품목 판정·꼬리 비고·짝짓기·판정·출력
//! 순서·엑셀 서식)은 옛 도구 그대로다. 화면은 `web/js/tools/bom_compare.js`, 앱 명령은 `crates/hub-plugin/src/tools/bom_compare.rs`.
//!
//! BOM 검사(`tools::bom_check`)가 이 모듈의 [`parse_bom`]·[`parse_bom_text`]·[`row_has_bom_header`]·[`header_columns`] 를 쓴다
//! (원본 `bomcheck/core.py` 가 `core.bom` 을 부르는 것과 같다).

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use crate::excel_io::{norm_f64, try_float};

pub(crate) mod export;
mod head_cols;
mod view;
pub use export::{export_xlsx, EXPORT_COLORS};
pub use head_cols::{erp_cols_path, HeadCols, FIELD_KEYS};
pub use view::*;

#[cfg(test)]
mod tests;

// ===========================================================================
// 품목표 서식 — 머리글 텍스트로 열을 찾는다. (원본 bom.py 50~100행)
// ===========================================================================

/// 머리정보 라벨(공백을 지운 형태) → header 의 키. 원본 `HEADER_LABELS`.
pub const HEADER_LABELS: [(&str, &str); 4] = [("품번:", "품번"), ("품명:", "품명"), ("규격:", "규격"), ("날짜/시간:", "날짜")];

/// 품목표 머리글의 일반 이름 → 필드 키. 회사 ERP 의 열 이름은 [`HeadCols`] 가 더한다. 기본은 앞뒤 공백만 제거해 비교한다
/// (BOM 검사는 별칭을 넘겨 대소문자·공백도 맞춘다). 원본 `HEAD_COL_MAP`.
pub const HEAD_COL_MAP: [(&str, &str); 9] = [
    ("순서", "seq"), ("P/N", "pn"), ("Part Name", "name"), ("Description", "desc"), ("재질/후처리", "material"),
    ("소요량", "qty"), ("단위", "unit"), ("메이커", "maker"), ("비고", "remark"),
];

/// 비교 대상 필드 — (item 키, 표시 이름). 이 순서가 화면 상세란과 엑셀 "비교" 시트의 열 순서를 정한다. 원본 `COMPARE_FIELDS`.
pub const COMPARE_FIELDS: [(&str, &str); 9] = [
    ("rev", "Rev"), ("name", "Part Name"), ("desc", "Description"), ("asset", "분류"), ("material", "재질/후처리"),
    ("qty", "소요량"), ("unit", "단위"), ("maker", "메이커"), ("remark", "비고"),
];

pub const STATUS_ADD: &str = "추가";
pub const STATUS_DEL: &str = "삭제";
pub const STATUS_CHG: &str = "변경";
pub const STATUS_SAME: &str = "동일";
pub const STATUSES: [&str; 4] = [STATUS_ADD, STATUS_DEL, STATUS_CHG, STATUS_SAME];

/// 머리정보 라벨을 찾는 최소 행 수(품목표 머리글이 더 아래면 거기까지 본다).
pub const HEADER_SCAN_MIN_ROWS: usize = 20;

/// 파이썬 `csv.field_size_limit()` 기본값 — 넘으면 `csv.Error`(원본 `parse_bom_text` 가 경고로 바꿈).
pub const CSV_FIELD_LIMIT: usize = 131_072;

/// 열 이름 파일이 없을 때 알아보지 못한 열을 알리는 경고의 첫머리
pub const UNKNOWN_COLS: &str = "이 열은 비교하지 않았습니다: ";

/// 비교·검사에서 별칭을 넘기는 꼴 — `(머리글, 필드 키)` 목록(원본 `aliases` dict).
pub type Aliases<'a> = Option<&'a [(&'a str, &'a str)]>;

static RE_WS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").expect("정규식"));
static RE_REV: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.*?)\(([^()]*)\)$").expect("정규식"));

// ===========================================================================
// 자료 꼴 (JSON 으로 화면에 오가므로 원본 dict 의 키 이름을 그대로 쓴다)
// ===========================================================================

/// 머리정보 — 원본 `header` dict(`품번`·`품명`·`규격`·`날짜`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Header {
    #[serde(rename = "품번", default)]
    pub pn: String,
    #[serde(rename = "품명", default)]
    pub name: String,
    #[serde(rename = "규격", default)]
    pub spec: String,
    #[serde(rename = "날짜", default)]
    pub date: String,
}

impl Header {
    /// 키(`품번`·`품명`·`규격`·`날짜`)로 값을 읽는다(원본 `header.get(k)`).
    pub fn get(&self, key: &str) -> &str {
        match key {
            "품번" => &self.pn,
            "품명" => &self.name,
            "규격" => &self.spec,
            "날짜" => &self.date,
            _ => "",
        }
    }

    fn slot(&mut self, key: &str) -> Option<&mut String> {
        match key {
            "품번" => Some(&mut self.pn),
            "품명" => Some(&mut self.name),
            "규격" => Some(&mut self.spec),
            "날짜" => Some(&mut self.date),
            _ => None,
        }
    }
}

/// 품목 하나 — 원본 `_try_item_row` 가 돌려주는 dict.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BomItem {
    pub seq: String,
    pub pn: String,
    pub base: String,
    pub rev: String,
    pub name: String,
    pub desc: String,
    pub asset: String,
    pub material: String,
    pub qty: String,
    pub unit: String,
    pub maker: String,
    pub remark: String,
    /// 1부터 센 원본 행 번호
    pub row: usize,
}

impl BomItem {
    /// 필드 키(`COMPARE_FIELDS` 의 키 등)로 값을 읽는다(원본 `item.get(k)`).
    pub fn get(&self, key: &str) -> Option<&str> {
        Some(match key {
            "seq" => &self.seq,
            "pn" => &self.pn,
            "base" => &self.base,
            "rev" => &self.rev,
            "name" => &self.name,
            "desc" => &self.desc,
            "asset" => &self.asset,
            "material" => &self.material,
            "qty" => &self.qty,
            "unit" => &self.unit,
            "maker" => &self.maker,
            "remark" => &self.remark,
            _ => return None,
        })
    }
}

/// 머리글 아래 원래 칸 값(`source_items` 의 한 줄) — 머리글에서 찾은 필드 키 → 칸 글자, `row` = 원본 행 번호(1부터).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SourceItem {
    pub cells: HashMap<String, String>,
    pub row: usize,
}

impl SourceItem {
    /// 칸 글자(없으면 "") — 원본 `item.get(k, "")`.
    pub fn get(&self, key: &str) -> &str {
        self.cells.get(key).map_or("", String::as_str)
    }
}

/// `parse_bom` 의 결과 — 원본 dict `{header, items, fields, notes, warnings, source_items, swallowed_rows}`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Parsed {
    #[serde(default)]
    pub header: Header,
    #[serde(default)]
    pub items: Vec<BomItem>,
    /// 머리글에서 찾은 필드(찾은 순서)
    #[serde(default)]
    pub fields: Vec<String>,
    /// 꼬리 비고
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub source_items: Vec<SourceItem>,
    /// 칸 안에 탭이 든 행 번호(1부터)
    #[serde(default)]
    pub swallowed_rows: Vec<usize>,
}

// ===========================================================================
// 라벨·P/N
// ===========================================================================

/// 라벨 비교용 — 모든 공백("품 번:" 같은)을 지우고 전각 콜론을 통일. 원본 `norm_label`.
pub fn norm_label(s: &str) -> String {
    RE_WS.replace_all(s, "").replace('：', ":")
}

/// 끝의 괄호 하나만 뗀다. "ABC-01(1)" -> ("ABC-01", "1"). 괄호가 없으면 rev = "". 원본 `split_rev`.
pub fn split_rev(pn: &str) -> (String, String) {
    let s = pn.trim();
    match RE_REV.captures(s) {
        Some(m) => (m[1].trim().to_string(), m[2].trim().to_string()),
        None => (s.to_string(), String::new()),
    }
}

/// 품목표 머리글 행인가 — 꼬리 "비고" 행과 구분할 때 쓴다. "P/N"(또는 파일에 적은 품번 열 이름)이 있으면 머리글 행. P/N 열 제목이 다른 서식을 위해
/// "비고" 말고 다른 머리글 라벨이 둘 이상 있어도 머리글 행으로 본다. 원본 `is_item_head_row`.
pub fn is_item_head_row(cells: &[String], cols: &HeadCols) -> bool {
    if cells.iter().any(|c| cols.exact_key(c) == Some("pn")) {
        return true;
    }
    cells.iter().filter(|c| cols.exact_key(c).is_some() && c.as_str() != "비고").count() >= 2
}

/// 별칭 비교용 정리 — NFKC, 모든 공백 제거, 대문자.
fn alias_norm(v: &str) -> String {
    RE_WS.replace_all(&v.nfkc().collect::<String>(), "").to_uppercase()
}

/// ERP 와 품목표의 머리글을 한 곳에서 알아본다 → (필드 키, 열 번호) 를 찾은 순서대로. 원본 `header_columns`.
/// 별칭 없이 만든 `cols` 는 글자 그대로(앞뒤 공백은 부르는 쪽이 뗀다), 별칭을 받은 것은 NFKC·공백 제거·대문자로 견준다.
pub fn header_columns(cells: &[String], cols: &HeadCols) -> Vec<(String, usize)> {
    let mut columns: Vec<(String, usize)> = Vec::new();
    for (i, cell) in cells.iter().enumerate() {
        if let Some(key) = cols.key(cell) {
            if !columns.iter().any(|(k, _)| k == key) {
                columns.push((key.clone(), i));
            }
        }
    }
    columns
}

/// RptPDBOM 또는 ERP 품목표 머리글 행인가. 원본 `excel_io.row_has_bom_header`(원본은 bom 모듈을 늦게 import 한다).
/// 엑셀 읽기(`excel_io::read_grid`)에 넘기는 판정 함수가 이것이다.
pub fn row_has_bom_header(cells: &[String], cols: &HeadCols) -> bool {
    let columns = header_columns(cells, cols);
    columns.iter().any(|(k, _)| k == "seq") && columns.iter().any(|(k, _)| k == "pn")
}

// ===========================================================================
// parse_bom — 격자 -> {header, items, notes, warnings}
// ===========================================================================

/// 파이썬 `csv.reader(io.StringIO(text, newline=""), delimiter="\t")` 와 같은 읽기(따옴표 규칙·줄 끝·빈 줄은 `[]`).
/// 칸 하나가 `CSV_FIELD_LIMIT` 를 넘으면 `Err`(`csv.Error`).
pub fn csv_tab_rows(text: &str) -> Result<Vec<Vec<String>>, String> {
    #[derive(PartialEq, Clone, Copy)]
    enum St {
        StartRecord,
        StartField,
        InField,
        InQuoted,
        QuoteInQuoted,
        EatCrNl,
    }
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut field_len = 0usize;
    let mut st = St::StartRecord;
    let limit_err = || format!("field larger than field limit ({CSV_FIELD_LIMIT})");

    macro_rules! push_char {
        ($c:expr) => {{
            field_len += 1;
            if field_len > CSV_FIELD_LIMIT {
                return Err(limit_err());
            }
            field.push($c);
        }};
    }
    macro_rules! save_field {
        () => {{
            row.push(std::mem::take(&mut field));
            field_len = 0;
        }};
    }

    for c in text.chars() {
        match st {
            St::EatCrNl => {
                // 앞 줄이 \r 로 끝났다 — 바로 뒤 \n 은 같은 줄 끝
                st = St::StartRecord;
                if c == '\n' {
                    continue;
                }
                // 다음 기록의 첫 글자로 다시 처리
                match c {
                    '\r' => {
                        rows.push(std::mem::take(&mut row));
                        st = St::EatCrNl;
                    }
                    '"' => st = St::InQuoted,
                    '\t' => {
                        save_field!();
                        st = St::StartField;
                    }
                    _ => {
                        push_char!(c);
                        st = St::InField;
                    }
                }
            }
            St::StartRecord | St::StartField => match c {
                '\n' | '\r' => {
                    if st == St::StartRecord {
                        rows.push(Vec::new()); // 빈 줄은 `[]`
                    } else {
                        save_field!();
                        rows.push(std::mem::take(&mut row));
                    }
                    st = if c == '\r' { St::EatCrNl } else { St::StartRecord };
                }
                '"' => st = St::InQuoted,
                '\t' => {
                    save_field!();
                    st = St::StartField;
                }
                _ => {
                    push_char!(c);
                    st = St::InField;
                }
            },
            St::InField => match c {
                '\n' | '\r' => {
                    save_field!();
                    rows.push(std::mem::take(&mut row));
                    st = if c == '\r' { St::EatCrNl } else { St::StartRecord };
                }
                '\t' => {
                    save_field!();
                    st = St::StartField;
                }
                _ => push_char!(c),
            },
            St::InQuoted => match c {
                '"' => st = St::QuoteInQuoted,
                _ => push_char!(c),
            },
            St::QuoteInQuoted => match c {
                '"' => {
                    push_char!('"');
                    st = St::InQuoted;
                }
                '\t' => {
                    save_field!();
                    st = St::StartField;
                }
                '\n' | '\r' => {
                    save_field!();
                    rows.push(std::mem::take(&mut row));
                    st = if c == '\r' { St::EatCrNl } else { St::StartRecord };
                }
                _ => {
                    push_char!(c); // 닫는 따옴표 뒤 글자는 그냥 이어 붙인다(비엄격 모드)
                    st = St::InField;
                }
            },
        }
    }
    match st {
        St::StartRecord | St::EatCrNl => {}
        _ => {
            // 끝까지 열린 따옴표·마지막 줄 끝 없음 — 있는 칸까지 한 기록
            row.push(field);
            rows.push(row);
        }
    }
    Ok(rows)
}

/// 붙여넣은 글(탭 구분)을 읽는다. 원본 `parse_bom_text`.
pub fn parse_bom_text(text: &str, cols: &HeadCols) -> Parsed {
    match csv_tab_rows(text) {
        Ok(grid) => parse_bom(&grid, cols),
        Err(_) => {
            let mut parsed = parse_bom(&[], cols);
            parsed.warnings = vec!["붙여넣은 표를 읽지 못했습니다 — 칸 안 따옴표를 확인하세요".to_string()];
            parsed
        }
    }
}

fn cell_at(row: &[String], idx: Option<usize>) -> &str {
    match idx {
        Some(i) if i < row.len() => &row[i],
        _ => "",
    }
}

/// 읽은 격자에서 머리정보·품목표·꼬리 비고를 뽑는다. 오류를 던지지 않는다(형식이 안 맞으면 warnings 에 적고 빈 items). 원본 `parse_bom`.
pub fn parse_bom(grid: &[Vec<String>], cols: &HeadCols) -> Parsed {
    let mut warnings: Vec<String> = Vec::new();
    let (header_row, col_map) = find_header_row(grid, cols);

    // 머리정보 라벨은 품목표 머리글 행 위에 있다. 머리글 행까지 보되, 표를 못 찾았거나 표가 위쪽이면 20행을 본다.
    let mut header = Header::default();
    let scan_to = HEADER_SCAN_MIN_ROWS.max(header_row.unwrap_or(0));
    for row in grid.iter().take(scan_to) {
        for (ci, raw) in row.iter().enumerate() {
            let lab = norm_label(raw);
            let Some((_, key)) = HEADER_LABELS.iter().find(|(l, _)| *l == lab) else { continue };
            if !header.get(key).is_empty() {
                continue;
            }
            // 라벨 오른쪽의 첫 비지 않은 칸 — 그 칸이 다음 라벨이면 값이 없는 것.
            for v in &row[ci + 1..] {
                if v.trim().is_empty() {
                    continue;
                }
                if HEADER_LABELS.iter().any(|(l, _)| *l == norm_label(v)) {
                    break;
                }
                if let Some(slot) = header.slot(key) {
                    *slot = v.trim().to_string();
                }
                break;
            }
        }
    }

    let mut items: Vec<BomItem> = Vec::new();
    let mut source_items: Vec<SourceItem> = Vec::new(); // BOM 검사는 원래 수량 칸의 오류까지 판정한다.
    let mut swallowed: Vec<usize> = Vec::new(); // 칸 안에 탭이 든 행 — 닫히지 않은 따옴표가 뒤 줄을 삼킨 것
    let mut last_item_ridx: Option<usize> = None;
    match header_row {
        None => warnings.push(format!("품목표 머리글(순서/P-N 열)을 찾지 못했습니다. 품목 없이 진행합니다.{}", cols.hint)),
        Some(hr) => {
            if let Some(file) = &cols.missing {
                let unknown: Vec<&str> = grid[hr].iter().map(|c| c.trim()).filter(|c| !c.is_empty() && cols.key(c).is_none()).collect();
                if !unknown.is_empty() {
                    warnings.push(format!("{UNKNOWN_COLS}{} — 회사 ERP 열 이름은 {} 에 적으세요", unknown.join(", "), file.display()));
                }
            }
            let head_len = used_len(&grid[hr]);
            for (ridx, row) in grid.iter().enumerate().skip(hr + 1) {
                let cells: HashMap<String, String> =
                    col_map.iter().map(|(k, c)| (k.clone(), if *c < row.len() { row[*c].clone() } else { String::new() })).collect();
                source_items.push(SourceItem { cells, row: ridx + 1 });
                // 따옴표로 시작한 칸이 뒤 줄을 삼키면 칸 안에 탭이 든다 — 줄바꿈만 든 칸은 정상(엑셀이 따옴표로 감쌈)
                let it = try_item_row(row, ridx, &col_map, cols, &mut warnings);
                if row.iter().any(|v| v.contains('\t')) {
                    swallowed.push(ridx + 1);
                }
                if swallowed.last() == Some(&(ridx + 1)) || (it.is_some() && used_len(row) > head_len) {
                    warnings.push(format!("{}행: 칸 안에 탭이 있거나 머리글보다 칸이 많습니다. 원본 표를 확인하세요.", ridx + 1));
                }
                if let Some(it) = it {
                    items.push(it);
                    last_item_ridx = Some(ridx);
                }
            }
        }
    }

    // 꼬리 비고 검색 시작 — 품목 다음 행, 품목 0개면 머리글 다음 행, 머리글도 없으면 맨 앞.
    let notes_start = match (last_item_ridx, header_row) {
        (Some(l), _) => l + 1,
        (None, Some(h)) => h + 1,
        (None, None) => 0,
    };
    let notes = find_notes(grid, notes_start, cols);
    Parsed {
        header,
        items,
        fields: col_map.iter().map(|(k, _)| k.clone()).collect(),
        notes,
        warnings,
        source_items,
        swallowed_rows: swallowed,
    }
}

fn find_header_row(grid: &[Vec<String>], cols: &HeadCols) -> (Option<usize>, Vec<(String, usize)>) {
    for (ridx, row) in grid.iter().enumerate() {
        let cells: Vec<String> = row.iter().map(|c| c.trim().to_string()).collect();
        if !row_has_bom_header(&cells, cols) {
            continue;
        }
        let col_map = header_columns(&cells, cols);
        if col_map.iter().any(|(k, _)| k == "seq") && col_map.iter().any(|(k, _)| k == "pn") {
            return (Some(ridx), col_map);
        }
    }
    (None, Vec::new())
}

/// 끝의 빈 칸을 뺀 칸 수.
fn used_len(row: &[String]) -> usize {
    let mut n = row.len();
    while n > 0 && row[n - 1].trim().is_empty() {
        n -= 1;
    }
    n
}

fn try_item_row(row: &[String], ridx: usize, col_map: &[(String, usize)], cols: &HeadCols, warnings: &mut Vec<String>) -> Option<BomItem> {
    let cell = |key: &str| -> &str { cell_at(row, col_map.iter().find(|(k, _)| k == key).map(|(_, i)| *i)) };
    let cells: Vec<String> = row.iter().map(|v| v.trim().to_string()).collect();
    if is_item_head_row(&cells, cols) || cells.iter().any(|v| v.to_lowercase().starts_with("page:")) {
        return None;
    }
    let seqf = try_float(cell("seq"));
    let pn_raw = cell("pn").trim().to_string();
    if pn_raw.is_empty() {
        return None;
    }
    let seqf = match seqf {
        Some(f) if f.is_finite() => f,
        _ => {
            warnings.push(format!("{}행 건너뜀(순서가 숫자 아님)", ridx + 1));
            return None;
        }
    };
    let (base, rev) = split_rev(&pn_raw);
    let mut qty = cell("qty").trim().to_string();
    let numerator = try_float(&qty.replace(',', ""));
    if let Some(n) = numerator {
        qty = norm_f64(n);
    }
    let denominator = cell("qty_denominator").trim().to_string();
    if !denominator.is_empty() {
        match try_float(&denominator.replace(',', "")) {
            Some(d) if d.is_finite() && d != 0.0 => {
                if let Some(n) = numerator {
                    qty = norm_f64(n / d);
                }
            }
            _ => warnings.push(format!("{}행 {}: 소요량 분모가 0이거나 숫자가 아니어서 분자를 사용합니다.", ridx + 1, pn_raw)),
        }
    }
    Some(BomItem {
        seq: norm_f64(seqf),
        pn: pn_raw,
        base,
        rev,
        name: cell("name").trim().to_string(),
        desc: cell("desc").trim().to_string(),
        asset: cell("asset").trim().to_string(),
        material: cell("material").trim().to_string(),
        qty,
        unit: cell("unit").trim().to_string(),
        maker: cell("maker").trim().to_string(),
        remark: cell("remark").trim().to_string(),
        row: ridx + 1,
    })
}

/// 품목 뒤 "비고" 만 있는 행(품목표 머리글 행이 아닌 것)을 찾고, 그 아래 — 다음 "page:" 행이나 머리글 반복 행이 나오기 전까지 —
/// 의 텍스트를 줄바꿈으로 이어 꼬리 비고로 본다.
fn find_notes(grid: &[Vec<String>], start_ridx: usize, cols: &HeadCols) -> String {
    let mut tail_ridx = None;
    for (ridx, row) in grid.iter().enumerate().skip(start_ridx) {
        let cells: Vec<String> = row.iter().map(|c| c.trim().to_string()).collect();
        if cells.iter().any(|c| c == "비고") && !is_item_head_row(&cells, cols) {
            tail_ridx = Some(ridx);
            break;
        }
    }
    let Some(tail) = tail_ridx else { return String::new() };
    let mut lines: Vec<String> = Vec::new();
    for row in &grid[tail + 1..] {
        let cells: Vec<String> = row.iter().map(|v| v.trim().to_string()).collect();
        if is_item_head_row(&cells, cols) {
            break; // 머리글 반복 행
        }
        if cells.iter().any(|c| !c.is_empty() && c.to_lowercase().starts_with("page:")) {
            break; // page 표기 행
        }
        lines.extend(cells.into_iter().filter(|v| !v.is_empty()));
    }
    lines.join("\n")
}

// ===========================================================================
// compare_bom — 리비전 뗀 P/N 으로 짝짓기
// ===========================================================================

fn clean(v: Option<&str>) -> String {
    v.map_or(String::new(), |s| s.trim().to_string())
}

fn values_equal(key: &str, va: &str, vb: &str) -> bool {
    if key == "qty" {
        if let (Some(fa), Some(fb)) = (try_float(va), try_float(vb)) {
            return (fa - fb).abs() < 1e-9;
        }
    }
    va == vb
}

/// 한 필드의 A·B 값 — 없는 쪽(추가·삭제 행)은 None. 원본 `fields[k] = (va, vb)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldPair {
    pub key: String,
    pub a: Option<String>,
    pub b: Option<String>,
}

/// 비교 한 줄 — 원본 `_make_record` 의 dict.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub status: String,
    pub base: String,
    /// 값이 달라진 필드 키(COMPARE_FIELDS 순서)
    pub changed: Vec<String>,
    /// 공통 필드의 (A값, B값) — COMPARE_FIELDS 순서
    pub fields: Vec<FieldPair>,
    pub a_seq: Option<String>,
    pub b_seq: Option<String>,
    pub a_row: Option<usize>,
    pub b_row: Option<usize>,
    pub a: Option<BomItem>,
    pub b: Option<BomItem>,
}

impl Record {
    /// 필드 키로 (A, B) 값 — 없으면 None.
    pub fn field(&self, key: &str) -> Option<(&Option<String>, &Option<String>)> {
        self.fields.iter().find(|f| f.key == key).map(|f| (&f.a, &f.b))
    }
}

fn make_record(ai: Option<&BomItem>, bi: Option<&BomItem>, common_fields: &HashSet<String>) -> Record {
    let base = ai.or(bi).map(|i| i.base.clone()).unwrap_or_default();
    let mut fields = Vec::new();
    let mut changed = Vec::new();
    for (k, _label) in COMPARE_FIELDS {
        if !common_fields.contains(k) {
            continue;
        }
        let va = ai.map(|i| clean(i.get(k)));
        let vb = bi.map(|i| clean(i.get(k)));
        if let (Some(a), Some(b)) = (&va, &vb) {
            if !values_equal(k, a, b) {
                changed.push(k.to_string());
            }
        }
        fields.push(FieldPair { key: k.to_string(), a: va, b: vb });
    }
    let status = match (ai, bi) {
        (Some(_), Some(_)) => if changed.is_empty() { STATUS_SAME } else { STATUS_CHG },
        (Some(_), None) => STATUS_DEL,
        _ => STATUS_ADD,
    };
    Record {
        status: status.to_string(),
        base,
        changed,
        fields,
        a_seq: ai.map(|i| i.seq.clone()),
        b_seq: bi.map(|i| i.seq.clone()),
        a_row: ai.map(|i| i.row),
        b_row: bi.map(|i| i.row),
        a: ai.cloned(),
        b: bi.cloned(),
    }
}

/// 머리정보 차이 한 칸(`품번`·`품명`·`규격`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeaderDiff {
    pub key: String,
    pub a: String,
    pub b: String,
}

/// 비교 요약 — 원본 `summary` dict.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Summary {
    pub added: usize,
    pub removed: usize,
    pub changed: usize,
    pub same: usize,
    pub header_diff: Vec<HeaderDiff>,
    /// 꼬리 비고가 다르면 (A, B)
    pub notes_diff: Option<(String, String)>,
    pub warnings: Vec<String>,
}

/// `compare_bom` 의 결과 — 원본 `{"rows", "summary"}`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CompareResult {
    pub rows: Vec<Record>,
    pub summary: Summary,
}

/// 두 `parse_bom()` 결과를 비교한다. 오류를 던지지 않는다(빈 BOM 도 정상 처리). 원본 `compare_bom`.
///
/// 짝짓기: 리비전 뗀 P/N(공백만 무시, 대소문자 유지). 같은 P/N 이 여러 번이면 나온 순서대로 1:1. 출력 순서는 B 순서가 뼈대,
/// 삭제 항목은 A 에서 바로 앞 이웃 뒤에 끼운다.
pub fn compare_bom(a: &Parsed, b: &Parsed) -> CompareResult {
    let fa: HashSet<&str> = a.fields.iter().map(String::as_str).collect();
    let fb: HashSet<&str> = b.fields.iter().map(String::as_str).collect();
    let mut common_fields: HashSet<String> = fa.intersection(&fb).map(|s| s.to_string()).collect();
    common_fields.insert("rev".to_string());

    // 공백 차이만 무시, 대소문자는 유지
    let keyify = |base: &str| -> String { base.split_whitespace().collect() };

    let mut a_groups: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, it) in a.items.iter().enumerate() {
        a_groups.entry(keyify(&it.base)).or_default().push(i);
    }
    let mut b_groups: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, it) in b.items.iter().enumerate() {
        b_groups.entry(keyify(&it.base)).or_default().push(i);
    }

    let mut warnings: Vec<String> = Vec::new();
    let mut keys: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for it in a.items.iter().chain(b.items.iter()) {
        let k = keyify(&it.base);
        if seen.insert(k.clone()) {
            keys.push(k);
        }
    }

    let mut records: Vec<Record> = Vec::new();
    let mut record_of_a: HashMap<usize, usize> = HashMap::new(); // a 품목 번호 -> records 번호
    let mut matched_or_added: Vec<(usize, usize)> = Vec::new(); // (b 품목 번호, records 번호)

    let empty: Vec<usize> = Vec::new();
    for k in &keys {
        let al = a_groups.get(k).unwrap_or(&empty);
        let bl = b_groups.get(k).unwrap_or(&empty);
        if al.len() > 1 || bl.len() > 1 {
            warnings.push(format!("중복 P/N: {} (A {}건, B {}건) — 나온 순서대로 1:1 로 짝지었습니다.", k, al.len(), bl.len()));
        }
        for i in 0..al.len().max(bl.len()) {
            let ai = al.get(i).copied();
            let bi = bl.get(i).copied();
            let rec = make_record(ai.map(|x| &a.items[x]), bi.map(|x| &b.items[x]), &common_fields);
            let ridx = records.len();
            records.push(rec);
            if let Some(ai) = ai {
                record_of_a.insert(ai, ridx);
            }
            if let Some(bi) = bi {
                matched_or_added.push((bi, ridx));
            }
        }
    }

    // 실제 B 문서 순서로 다시 정렬한다.
    matched_or_added.sort_by_key(|(bi, _)| *bi);
    let pos_of_record: HashMap<usize, usize> = matched_or_added.iter().enumerate().map(|(pos, (_, r))| (*r, pos)).collect();

    // 삭제 항목은 A 에서 직전에 나온(B 에도 있는) 이웃 바로 뒤. 없으면 맨 앞.
    let mut buckets: HashMap<i64, Vec<usize>> = HashMap::new();
    let mut anchor: i64 = -1;
    for ai in 0..a.items.len() {
        let Some(&r) = record_of_a.get(&ai) else { continue };
        if records[r].status == STATUS_DEL {
            buckets.entry(anchor).or_default().push(r);
        } else {
            anchor = pos_of_record[&r] as i64;
        }
    }

    let mut order: Vec<usize> = buckets.get(&-1).cloned().unwrap_or_default();
    for (i, (_, r)) in matched_or_added.iter().enumerate() {
        order.push(*r);
        order.extend(buckets.get(&(i as i64)).cloned().unwrap_or_default());
    }
    let rows: Vec<Record> = order.into_iter().map(|r| records[r].clone()).collect();

    let count = |s: &str| rows.iter().filter(|r| r.status == s).count();
    let (added, removed, changed, same) = (count(STATUS_ADD), count(STATUS_DEL), count(STATUS_CHG), count(STATUS_SAME));

    let mut header_diff = Vec::new();
    for k in ["품번", "품명", "규격"] {
        let (va, vb) = (a.header.get(k).trim().to_string(), b.header.get(k).trim().to_string());
        if va != vb {
            header_diff.push(HeaderDiff { key: k.to_string(), a: va, b: vb });
        }
    }
    let notes_diff = if a.notes.trim() != b.notes.trim() { Some((a.notes.clone(), b.notes.clone())) } else { None };

    let mut all_warnings: Vec<String> = a.warnings.clone();
    // 두 표의 모르는 열이 같으면 한 번만
    all_warnings.extend(b.warnings.iter().filter(|w| !(w.starts_with(UNKNOWN_COLS) && a.warnings.contains(w))).cloned());
    all_warnings.extend(warnings);
    CompareResult { rows, summary: Summary { added, removed, changed, same, header_diff, notes_diff, warnings: all_warnings } }
}
