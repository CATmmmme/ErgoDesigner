//! 셀렉터 영역: 지문 = 저장 필드 전체(핀 식·도구·저장된 핀 중 하나라도 바뀌면 다시 평가), 결과 이름 = 영역 id(`crate::selector`).
use super::math;
use crate::SelectorSpec;

pub fn signature(spec: &SelectorSpec) -> String {
    format!("{spec:?}")
}

pub fn defines(id: &str) -> Vec<String> {
    vec![id.to_owned()]
}

/// 입력 핀 식들이 읽는 이름(빈 글은 건너뜀).
pub fn reads(spec: &SelectorSpec, is_unit: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, text) in spec.inputs.iter().filter(|(_, t)| !t.trim().is_empty()) {
        for name in math::names(text, is_unit).1 {
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    // 작업대 조건 칩의 식(`facets[].text`)도 이름을 읽는다 — 위쪽 변수가 바뀌면 영역이 다시 평가된다.
    for (_, _, text, _) in crate::selector::facet_texts(&spec.workbench) {
        for name in math::names(&text, is_unit).1 {
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}
