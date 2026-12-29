//! LM 가이드 계산 요약 영역 `lmcalc`(파일 판 1.11, R0762): 계산기(`web/lmcalc/`)에서 문서에 넣은 한 건.
//! 계산에 들지 않는 정적 영역이다 — 이름을 정의하지도 읽지도 않는다. 입력·요약·계산서 자료(`report`)를 문서 안에 복사해 두므로 계산 파일·팩이 없어도 요약과 계산서가 그대로 보인다.
//!
//! 영역 객체의 키: `v`(1) · `title` · `calc_id`(계산 파일 id, 없으면 "") · `input`(계산 창구 입력) · `summary`(화면이 창구 답에서 뽑은 요약, `model` 필수) ·
//! `report`(창구 답의 계산서 자료 `{summary, load_table, premises, steps}`) · `pack_version` · `saved_at`.
//! 값은 팩 엔진의 답이고 여기서는 모양과 크기만 본다 — 다시 셈하지 않는다.
use super::RawSpec;
use serde_json::{Map, Value as Json};

pub type Spec = RawSpec;

/// 영역 객체에서 이 종류가 가져가는 키(순서 = 새 영역을 쓸 때의 순서).
pub const KEYS: &[&str] = &["v", "title", "calc_id", "input", "summary", "report", "pack_version", "saved_at"];

/// 영역 하나의 값(JSON 글) 합계 상한 `[AI 제안, 리더 승인 2026-12-28]` — 계산 창구 입력 상한(256 KiB)과 계산서 자료(보기 조건 13 KB 실측)를 넉넉히 담는다.
pub const MAX_BYTES: usize = 512 * 1024;
const MAX_SHORT: usize = 400;

/// 읽은 한 건.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LmCalc {
    pub title: String,
    pub calc_id: String,
    pub input: Map<String, Json>,
    pub summary: Map<String, Json>,
    pub report: Map<String, Json>,
    pub pack_version: String,
    pub saved_at: String,
}

pub fn signature(spec: &Spec) -> String {
    format!("{spec:?}")
}

pub fn defines(_: &Spec) -> Vec<String> {
    Vec::new()
}

pub fn reads(_: &Spec) -> Vec<String> {
    Vec::new()
}

/// 모양·크기 검사를 하며 읽는다.
pub fn parse(spec: &Spec) -> Result<LmCalc, String> {
    spec.check(KEYS)?;
    if spec.fields.iter().map(|(_, v)| v.len()).sum::<usize>() > MAX_BYTES {
        return Err(format!("LM 계산 요약이 너무 큽니다(최대 {MAX_BYTES} 바이트)"));
    }
    let value = |key: &str| spec.get(key).and_then(|v| serde_json::from_str::<Json>(v).ok()).unwrap_or(Json::Null);
    if value("v") != 1 {
        return Err("LM 계산 요약의 'v' 는 1 이어야 합니다".into());
    }
    let text = |key: &str| match value(key) {
        Json::String(s) if s.len() <= MAX_SHORT => Ok(s),
        _ => Err(format!("LM 계산 요약의 '{key}' 는 {MAX_SHORT} 바이트 이하 글이어야 합니다")),
    };
    let object = |key: &str| match value(key) {
        Json::Object(o) => Ok(o),
        _ => Err(format!("LM 계산 요약의 '{key}' 는 객체여야 합니다")),
    };
    let c = LmCalc {
        title: text("title")?,
        calc_id: text("calc_id")?,
        input: object("input")?,
        summary: object("summary")?,
        report: object("report")?,
        pack_version: text("pack_version")?,
        saved_at: text("saved_at")?,
    };
    if c.summary.get("model").and_then(Json::as_str).is_none_or(str::is_empty) {
        return Err("LM 계산 요약에 고른 형번(summary.model)이 없습니다".into());
    }
    Ok(c)
}

pub fn check(spec: &Spec) -> Result<(), String> {
    parse(spec).map(|_| ())
}
