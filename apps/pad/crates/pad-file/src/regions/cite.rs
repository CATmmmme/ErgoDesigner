//! cite 영역(파일 판 1.9, 교재 팩 설계서 S4)의 파일 모양: 알려진 키(`pad_core::regions::cite::KEYS`)만 JSON 원문으로 보관한다. 모양 검사는 `pad_core::regions::cite::check`.
//! 읽을 때는 모양을 따지지 않고(손으로 고친 파일·다른 판이 쓴 파일도 열린다 — 화면·내보내기가 읽지 못하는 인용은 '읽을 수 없는 인용' 한 줄로 두고 원문은 보존한다),
//! 새로 쓰는 편집(저널 `kind` op·`insert_region` 의 `spec`)만 엄격하게 거른다.
use pad_core::regions::{RawSpec, cite};
use serde_json::{Map, Value};

pub(super) fn decode(map: &mut Map<String, Value>) -> RawSpec {
    super::raw_decode(map, cite::KEYS)
}

pub(super) fn encode(spec: &RawSpec, map: &mut Map<String, Value>, at: &str) -> crate::Result<()> {
    super::raw_encode(spec, map, at)
}
