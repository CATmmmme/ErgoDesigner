//! analysis 영역의 파일 모양: 알려진 키만 JSON 원문으로 보관(`pad_core::regions::analysis::KEYS`). 키별 검증은 해당 단계 갈래가 여기에 더한다.
use pad_core::regions::{RawSpec, analysis};
use serde_json::{Map, Value};

pub(super) fn decode(map: &mut Map<String, Value>) -> RawSpec {
    super::raw_decode(map, analysis::KEYS)
}

pub(super) fn encode(spec: &RawSpec, map: &mut Map<String, Value>, at: &str) -> crate::Result<()> {
    super::raw_encode(spec, map, at)
}
