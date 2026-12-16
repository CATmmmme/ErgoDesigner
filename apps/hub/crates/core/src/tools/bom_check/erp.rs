//! ERP BOM 읽기 — 원본 `bomcheck/core.py` 의 `ErpRow`·`read_erp`·`read_erp_text`·`rows_to_erp`·`_erp_rows`.
//! 엑셀 읽기는 W1 `excel_io::read_grid`, 붙여넣기·머리글 해석은 BOM 비교(`bom_compare`)의 파서를 같이 쓴다.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::BomError;
use crate::excel_io::{read_grid, try_float};
use crate::tools::bom_compare::{parse_bom, parse_bom_text, row_has_bom_header, HeadCols, Header, Parsed, UNKNOWN_COLS};

/// ERP 머리글 별칭 — '순번'→순서, '재질'→material 칸. 원본 `ERP_ALIASES`.
pub const ERP_ALIASES: [(&str, &str); 2] = [("순번", "seq"), ("재질", "material")];

/// ERP 한 줄. 원본 `ErpRow`. `qty` 가 None = 소요량 빈 칸·못 읽음(2026-11-11 검토 1). `row` = 원본 엑셀 행 번호(1부터).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErpRow {
    pub no: i64,
    pub pn: String,
    pub name: String,
    pub spec: String,
    pub kind: String,
    pub material: String,
    pub qty: Option<f64>,
    pub unit: String,
    pub row: usize,
}

/// 읽은 BOM 의 머리정보(비지 않은 것만) + 경고. 원본 `info` dict(`품번`·`품명`·`규격`·`날짜`·`경고`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ErpInfo {
    #[serde(flatten)]
    pub header: Header,
    #[serde(rename = "경고", default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// 이 도구가 쓸 머리글 이름표 — 일반 이름 + 별칭 + 사용자 설정 폴더의 `ERP열.json`. 읽어서 [`read_erp`]·[`read_erp_text`] 에 넘긴다.
pub fn head_cols() -> Result<HeadCols, BomError> {
    HeadCols::load(Some(&ERP_ALIASES)).map_err(BomError)
}

/// 숫자 글자('1,234'·'nan'·'inf' 포함) → 유한한 수. 원본 `_num`(못 읽으면 ValueError → None).
fn num(s: &str) -> Option<f64> {
    try_float(&s.replace(',', "")).filter(|v| v.is_finite())
}

/// 엑셀 파일을 읽는다. 공용 엑셀 읽기와 BOM 파서를 사용한다. 원본 `read_erp`.
pub fn read_erp(path: &Path, cols: &HeadCols) -> Result<(Vec<ErpRow>, ErpInfo), BomError> {
    let data = read_grid(path, &|cells| row_has_bom_header(cells, cols));
    if !data.error.is_empty() {
        return Err(BomError(data.error));
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    rows_to_erp(&data.grid, &name, cols)
}

/// BOM 비교와 같은 붙여넣기 파서를 사용한다. 원본 `read_erp_text`.
pub fn read_erp_text(text: &str, cols: &HeadCols) -> Result<(Vec<ErpRow>, ErpInfo), BomError> {
    erp_rows(&parse_bom_text(text, cols), "붙여넣기 BOM", cols)
}

/// 읽은 격자 → ERP 줄. 원본 `rows_to_erp`.
pub fn rows_to_erp(rows: &[Vec<String>], src: &str, cols: &HeadCols) -> Result<(Vec<ErpRow>, ErpInfo), BomError> {
    erp_rows(&parse_bom(rows, cols), src, cols)
}

/// 공용 파서의 원래 칸 값으로 원본 수량 오류·분모 0 처리도 보존한다. 원본 `_erp_rows`.
fn erp_rows(parsed: &Parsed, src: &str, cols: &HeadCols) -> Result<(Vec<ErpRow>, ErpInfo), BomError> {
    // 닫히지 않은 따옴표가 뒤 줄을 삼킨 표·읽지 못한 표만 거부하고, 머리글보다 칸이 많은 줄은 경고로 넘김
    // [사용자 2026-11-12 "경고만 보이고 받음"]
    let rows: Vec<String> = parsed.swallowed_rows.iter().map(|r| format!("{r}행:")).collect();
    let bad: Vec<&String> = parsed
        .warnings
        .iter()
        .filter(|w| rows.iter().any(|r| r == w.split(' ').next().unwrap_or("")) || w.starts_with("붙여넣은 표를 읽지 못했습니다"))
        .collect();
    if !bad.is_empty() {
        return Err(BomError(bad.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n")));
    }
    let table_warns: Vec<String> = parsed.warnings.iter().filter(|w| w.contains("머리글보다 칸이 많습니다") || w.starts_with(UNKNOWN_COLS)).cloned().collect();
    if !parsed.fields.iter().any(|f| f == "pn") || !parsed.fields.iter().any(|f| f == "qty") {
        return Err(BomError(format!("{src}에서 머리줄(순서, P/N, 소요량 — 셋 다 필요)을 찾지 못했습니다. 머리줄까지 함께 긁어 넣어 주세요.{}", cols.hint)));
    }
    let mut out = Vec::new();
    for item in &parsed.source_items {
        let g = |k: &str| item.cells.get(k).map(|v| v.trim().to_string()).unwrap_or_default();
        // 순번: int(float(text)) — 못 읽거나 nan·inf 면 그 줄은 건너뜀
        let Some(no) = try_float(&g("seq")).filter(|v| v.is_finite()).map(|v| v.trunc() as i64) else { continue };
        let qty = {
            let q = g("qty");
            if q.is_empty() {
                None
            } else {
                let den = g("qty_denominator");
                let den = if den.is_empty() { Some(1.0) } else { num(&den) };
                match (num(&q), den) {
                    // 분모 0 은 1 로
                    (Some(n), Some(d)) => Some(n / if d == 0.0 { 1.0 } else { d }),
                    _ => None,
                }
            }
        };
        out.push(ErpRow { no, pn: g("pn"), name: g("name"), spec: g("desc"), kind: g("asset"), material: g("material"), qty, unit: g("unit"), row: item.row });
    }
    if out.is_empty() {
        return Err(BomError(format!("{src}에 순번이 있는 부품 줄이 없습니다.")));
    }
    let mut info = ErpInfo { header: parsed.header.clone(), warnings: vec![] };
    if !table_warns.is_empty() {
        info.warnings = table_warns;
    }
    Ok((out, info))
}
