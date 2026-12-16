//! analysis 영역(해석 영역) — 해석 기능은 2026-11-25 사용자 '솔버는 전부 빼' 로 걷었다: 해석 보조 실행·입력 만들기·결과 저장·낡음 판정이 없다.
//! 해석 영역이 든 옛 `.odpad` 는 계속 열리고 다시 저장해도 그 영역의 저장 내용이 그대로 남도록 저장 모양만 둔다(파일 형식 판·저널 판을 올리지 않는다, 자료 보존).
//! 저장 모양: 알려진 키 `kind`·`engine`·`model`·`options`·`result`·`pins` 를 JSON 원문으로 `RawSpec` 에 쥐고 나머지 키는 `Region.extra`.
//! 걷기 전 뜻 — `kind` = 틀 이름(`beam`·`plate`·`pipe`·`closed_hertz`·`closed_cantilever`·`closed_lame`·`cfd`·`system`·`frame`·`thermal`), `engine` = 없거나 `"orca-solver"`,
//! `model` = 틀의 입력 필드 → 패드 식 문자열 또는 JSON 수, `options.mesh` = 격자 정수, `result` = 마지막 완료 결과 `{template, input, data, ms}`, `pins` = `{solver_tag, exe_version}`.
//! 읽기 전용이다 — 새 편집(`EditOp::Kind` 해석 본문 교체)은 `edit::check_new_edit` 이 거절하고, 열기·저장·되돌리기·저널 재생은 막지 않는다. 식을 읽지도 정의하지도 않는다.
use super::RawSpec;

pub type Spec = RawSpec;

pub const KEYS: &[&str] = &["kind", "engine", "model", "options", "result", "pins"];

/// 새 편집을 거절하는 이유 글.
pub const REMOVED: &str = "해석 기능은 뺐습니다(2026-11-25) — 해석 영역은 읽기 전용입니다";

pub fn signature(spec: &Spec) -> String {
    format!("{spec:?}")
}

pub fn defines(_: &Spec) -> Vec<String> {
    Vec::new()
}

pub fn reads(_: &Spec) -> Vec<String> {
    Vec::new()
}
