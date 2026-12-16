//! 정적 영역(파일 판 1.5, `type: "frozen"`): 키 넷(`kind`·`sha256`·`result`·`values`)의 JSON 원문과 순서를 보존한다.
//! 읽을 때는 모양을 따지지 않고(손으로 고친 파일도 열린다), 쓸 때는 `pad_core::regions::frozen::check` 로 거른다 — 식 키가 끼거나 깨진 정적 영역은 저장하지 않는다.
use pad_core::regions::{RawSpec, frozen};
use serde_json::{Map, Value};

pub(super) fn decode(map: &mut Map<String, Value>) -> RawSpec {
    super::raw_decode(map, frozen::KEYS)
}

pub(super) fn encode(spec: &RawSpec, map: &mut Map<String, Value>, at: &str) -> crate::Result<()> {
    frozen::check(spec).map_err(|why| crate::decode::invalid(at, &why))?;
    super::raw_encode(spec, map, at)
}
