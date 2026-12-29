//! lmcalc 영역(파일 판 1.11, R0762)의 파일 모양: 알려진 키(`pad_core::regions::lmcalc::KEYS`)만 JSON 원문으로 보관한다.
//! cite 와 같은 규칙 — 읽을 때는 모양을 따지지 않고, 새로 쓰는 편집(저널 `kind` op·`insert_region` 의 `spec`)만 `pad_core::regions::lmcalc::check` 로 거른다.
use pad_core::regions::{RawSpec, lmcalc};
use serde_json::{Map, Value};

pub(super) fn decode(map: &mut Map<String, Value>) -> RawSpec {
    super::raw_decode(map, lmcalc::KEYS)
}

pub(super) fn encode(spec: &RawSpec, map: &mut Map<String, Value>, at: &str) -> crate::Result<()> {
    super::raw_encode(spec, map, at)
}
