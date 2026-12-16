//! block 영역의 파일 모양: 알려진 키 `def`(정의 구역 id)·`inputs`(`{이름: 식}`)만 JSON 원문으로 보관(`pad_core::regions::block::KEYS`) — C1 그대로, 새 키 없음.
//! 값의 모양(구역 id 문자열·식 문자열 객체) 검사는 열 때가 아니라 평가 때(`pad_core::regions::block::parse_spec`) — 초안·모르는 모양도 잃지 않고 저장한다.
use pad_core::regions::{RawSpec, block};
use serde_json::{Map, Value};

pub(super) fn decode(map: &mut Map<String, Value>) -> RawSpec {
    super::raw_decode(map, block::KEYS)
}

pub(super) fn encode(spec: &RawSpec, map: &mut Map<String, Value>, at: &str) -> crate::Result<()> {
    spec.check(block::KEYS).map_err(|why| crate::decode::invalid(at, &why))?;
    super::raw_encode(spec, map, at)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn regression_def_inputs_order_and_unknown_keys_roundtrip() {
        let original = json!({"def": "sec_def", "inputs": {"x": "2 m", "L": "n * 3 mm"}, "future": [1]});
        let mut map = original.as_object().unwrap().clone();
        let spec = decode(&mut map);
        assert_eq!(block::parse_spec(&spec).unwrap().inputs, [("L".to_owned(), "n * 3 mm".to_owned()), ("x".to_owned(), "2 m".to_owned())]);
        assert_eq!(map, json!({"future": [1]}).as_object().unwrap().clone());
        let mut encoded = Map::new();
        encode(&spec, &mut encoded, "block").unwrap();
        encoded.extend(map);
        assert_eq!(Value::Object(encoded).to_string(), original.to_string());
    }

    #[test]
    fn edge_draft_and_odd_shapes_are_saved_unknown_keys_are_not_block_keys() {
        for input in [json!({}), json!({"def": "s"}), json!({"def": 3, "inputs": [1]})] {
            let mut map = input.as_object().unwrap().clone();
            let spec = decode(&mut map);
            let mut encoded = Map::new();
            encode(&spec, &mut encoded, "block").unwrap();
            assert_eq!(Value::Object(encoded), input);
        }
        let bad = RawSpec { fields: vec![("nope".into(), "1".into())] };
        assert!(encode(&bad, &mut Map::new(), "block").is_err());
    }
}
