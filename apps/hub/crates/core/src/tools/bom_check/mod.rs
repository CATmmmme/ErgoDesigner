//! BOM 검사(W6) — 규칙·판정·도면 읽기·결과 엑셀. 원본: `drawbom/bomcheck/`(`core`·`dwg`·`texts`·`report`·`규칙.yaml`·`__init__`).
//! 이 도구의 화면 쪽 명령은 `crates/hub-plugin/src/tools/bom_check.rs`, 화면은 `web/js/tools/bom_check.js`·`web/css/tools/bom_check.css`.
//!
//! 층: `check`(판정 규칙, 파이썬 `core.py`) · `erp`(ERP 읽기) · `rules`(규칙 파일) · `dwg`·`texts`(cadbridge 부르기 — 가짜 실행기로 시험) ·
//! `report`(엑셀). 도면 읽기는 [`dwg::Bridge`] 뒤에 숨겨 리눅스(cadbridge·AutoCAD 없음)에서도 시험한다.

pub mod check;
pub mod dwg;
pub mod erp;
pub mod report;
pub mod rules;
pub mod texts;
pub mod view;

pub use check::{
    check_texts, group_key, inside, inspection_texts, join_pieces, kind_of, match_callout, norm, parse, parens, pn_like, similar_pn, spec_match, table,
    verdict, Callout, CheckResult, DrawingTexts, Polyline, Row, Txt, OK, VERDICTS,
};
pub use erp::{head_cols, read_erp, read_erp_text, rows_to_erp, ErpInfo, ErpRow, ERP_ALIASES};
pub use rules::{load_rules, load_rules_in, prepare_rules_folder, rules_path, Rules};

use std::fmt;
use std::path::Path;

/// 사람이 읽을 안내문을 담은 오류. 원본 `BomError`.
#[derive(Debug, Clone, PartialEq)]
pub struct BomError(pub String);

impl fmt::Display for BomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for BomError {}

/// 도면(DWG·DXF)에서 검사영역 안 글자를 읽어 검사한다. 원본 `check(dwg, erp, info, rules, work)` — cadbridge `texts` 읽기 [사용자 2026-11-13].
pub fn check(dwg_path: &Path, erp: &[ErpRow], info: &ErpInfo, rules: &Rules, work: &Path, bridge: &dyn dwg::Bridge) -> Result<CheckResult, BomError> {
    let read = texts::read_cadbridge_texts(bridge, dwg_path, &rules.layer, work)?;
    let name = dwg_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(check_texts(&name, read, erp, info, rules))
}

#[cfg(test)]
mod tests;
