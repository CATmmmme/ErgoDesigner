//! 도면 수정(W6) — 폴더의 도면에 작업 종류 하나를 일괄 적용(고치는 일은 AutoCAD 콘솔). 원본: `dwgedit/`(`acad`·`pipeline`·`rulekinds`·`rules`·`saveas`·`__init__`).
//! 이 도구의 화면 쪽 명령은 `crates/hub-plugin/src/tools/dwg_edit.rs`, 화면은 `web/js/tools/dwg_edit.js`·`web/css/tools/dwg_edit.css`.
//!
//! 층: `rules`(규칙 파일·검사·글자 바꾸기 엔진) · `saveas`·`rulekinds`(작업 종류 셋 — 판정·콘솔 스크립트·결과 검사) · `pipeline`(폴더·상태·이어 하기·결과 엑셀) ·
//! `acad`(AutoCAD 콘솔 실행 — [`acad::Env`] 뒤에 숨겨 AutoCAD·cadbridge 없는 리눅스에서도 가짜로 시험).

pub mod acad;
pub mod pipeline;
pub mod rulekinds;
pub mod rules;
pub mod saveas;
pub mod view;

pub use acad::{console_path, AutoCadError, Env, SystemEnv};
pub use pipeline::{check_folders, preview, run, DwgError, Job, NoJob, RunOptions, RunResult, EDITED, ERROR, HUMAN, PASS, RESULTS};
pub use rulekinds::{Kind, KindSel, NEW_FORMAT};
pub use rules::{load_rules, rules_path, save_rules, validate, RuleError, Rules};

#[cfg(test)]
mod tests;
