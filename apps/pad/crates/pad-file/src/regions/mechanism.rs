//! mechanism 영역의 파일 모양: 알려진 키만 JSON 원문으로 보관(`pad_core::regions::mechanism::KEYS`). 키별 검증은 해당 단계 갈래가 여기에 더한다.
use pad_core::regions::{RawSpec, mechanism};
use serde_json::{Map, Value};

pub(super) fn decode(map: &mut Map<String, Value>) -> RawSpec {
    super::raw_decode(map, mechanism::KEYS)
}

/// 새로 쓰는 op 의 `figure`(계산 없는 기구의 도식 id)는 영문 소문자·숫자·밑줄 1~40자 글이다. 모르는 id 는 저장하고 화면이 '모르는 기구'로 보인다.
/// 파일 열기에는 쓰지 않는다 — 옛 파일의 이상한 값은 보존만 한다.
pub(super) fn check(spec: &RawSpec) -> Result<(), String> {
    let Some(raw) = spec.get("figure") else { return Ok(()) };
    match serde_json::from_str::<Value>(raw) {
        Ok(Value::String(id)) if (1..=40).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') => Ok(()),
        _ => Err("기구 figure 는 영문 소문자·숫자·밑줄 1~40자 글이어야 합니다".into()),
    }
}

pub(super) fn encode(spec: &RawSpec, map: &mut Map<String, Value>, at: &str) -> crate::Result<()> {
    super::raw_encode(spec, map, at)
}
