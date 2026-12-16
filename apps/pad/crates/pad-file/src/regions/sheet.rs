//! sheet 영역의 파일 모양: 알려진 키만 JSON 원문으로 보관(`pad_core::regions::sheet::KEYS`). 셀 엔진·화면(W8-1·W8-2)이 키별 해석을 더한다.
use pad_core::regions::{RawSpec, sheet};
use serde_json::{Map, Value};

pub(super) fn decode(map: &mut Map<String, Value>) -> RawSpec {
    super::raw_decode(map, sheet::KEYS)
}

pub(super) fn encode(spec: &RawSpec, map: &mut Map<String, Value>, at: &str) -> crate::Result<()> {
    super::raw_encode(spec, map, at)
}
