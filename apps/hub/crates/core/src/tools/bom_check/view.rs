//! BOM 검사 화면이 보여 줄 글·거르기 — 원본 `ui/tabs/bom_check.py` 의 "화면 없이 시험할 수 있는 부분"
//! (`STATUS_FILTER`·`filter_rows`·`row_values`·`summary_text`·`HELP`). 화면(web/js/tools/bom_check.js)은 이 글을 그리기만 한다.

use super::check::{Row, VERDICTS};
use super::CheckResult;

/// 거르기 칸 항목 — 원본 `STATUS_FILTER`: 전체·걸림만·판정 이름들.
pub fn status_filter() -> Vec<&'static str> {
    let mut v = vec!["전체", "걸림만"];
    v.extend(VERDICTS);
    v
}

pub const HELP_TITLE: &str = "BOM 검사 사용법";
pub const HELP: &str = "1. 먼저 도면에 '검사영역' 레이어로 닫힌 사각형(폴리선)을 그립니다. 그 안의 글자만 셉니다(여러 개면 합침). 없으면 결과에 '검사영역 없음'이 나옵니다.\n\
2. [DWG 고르기]로 도면을 고르거나 창에 끌어놓습니다. DWG 는 R2000 형식만 읽습니다 — 새 형식은 AutoCAD 에서 R2000 으로 다시 저장해 넣으세요. DXF 도 됩니다.\n\
3. ERP 에서 BOM 표를 머리글 줄까지 복사해 [BOM 붙여넣기]를 누르거나, [엑셀 고르기]로 xls·xlsx 를 고릅니다(끌어놓기도 됨).\n\
4. [검사]를 누르면 표에 판정·품번·품명·규격·ERP 수량·도면 수량·비고가 나옵니다. 걸린 줄은 경고색입니다.\n\
5. 거르기 칸(처음엔 '전체')에서 '걸림만'이나 판정 이름을 고르면 그 줄만 봅니다. [엑셀 내보내기]로 저장합니다(자동 저장 안 함).\n\
6. [규칙 폴더 열기]는 검사 규칙 파일이 있는 폴더를 엽니다.";

/// 거르기를 통과하는 줄 번호. 원본 `filter_rows`.
pub fn filter_rows(rows: &[Row], filt: &str) -> Vec<usize> {
    rows.iter().enumerate().filter(|(_, r)| filt == "전체" || if filt == "걸림만" { r.bad } else { r.verdict == filt }).map(|(i, _)| i).collect()
}

/// 파이썬 `str(float)` 꼴 — 정수로 떨어지면 `2.0`.
fn py_float(v: f64) -> String {
    if v.is_finite() && v == v.trunc() && v.abs() < 1e16 { format!("{v:.1}") } else { format!("{v}") }
}

/// 표 한 줄의 값(판정·품번·품명·규격·ERP 수량·도면 수량·비고). 원본 `row_values` — 없음(None)은 빈 글, 수는 파이썬 `str()` 꼴.
pub fn row_values(row: &Row) -> Vec<String> {
    vec![
        row.verdict.clone(),
        row.pn.clone(),
        row.name.clone(),
        row.spec.clone(),
        row.erp.map(py_float).unwrap_or_default(),
        row.drw.map(|d| d.to_string()).unwrap_or_default(),
        row.note.clone(),
    ]
}

/// 결과 요약 한 줄 — 검사 상태 · 판정별 줄 수. 원본 `summary_text`.
pub fn summary_text(res: &CheckResult, rows: &[Row]) -> String {
    let counts: Vec<String> = VERDICTS.iter().map(|v| format!("{v} {}", rows.iter().filter(|r| r.verdict == *v).count())).collect();
    format!("{} · {}", res.status, counts.join(" · "))
}

/// 입력 줄 — `도면 · BOM 출처 · ERP N품목`. 원본 `refresh` 의 `input_item`.
pub fn input_text(drawing: &str, source: &str, erp_count: usize) -> String {
    format!("{drawing} · {source} · ERP {erp_count}품목")
}

/// 내보내기 기본 파일 이름 — `BOM검사_<도면 이름>.xlsx`(도면이 없으면 `BOM검사.xlsx`). 원본 `export`.
pub fn default_export_name(drawing: &str) -> String {
    let stem = std::path::Path::new(drawing).file_stem().map(|s| s.to_string_lossy().into_owned()).filter(|s| !drawing.is_empty() && !s.is_empty());
    match stem {
        Some(s) => format!("BOM검사_{s}.xlsx"),
        None => "BOM검사.xlsx".to_string(),
    }
}

/// 도면 끌어놓기가 받는 확장자 → "drawing"·"erp"·None. 원본 `on_drop`.
pub fn drop_kind(path: &str) -> Option<&'static str> {
    let ext = std::path::Path::new(path).extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase()))?;
    match ext.as_str() {
        ".dwg" | ".dxf" => Some("drawing"),
        ".xls" | ".xlsx" => Some("erp"),
        _ => None,
    }
}
