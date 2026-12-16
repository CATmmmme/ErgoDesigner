//! 검증 영역의 C1 원문·순서를 보존한다. 필수값 오류가 있는 초안도 잃지 않고 저장한다.
//! 실행 전 필수값 검사는 `pad_core::regions::verify::check`, 수치 판정은 `compare`가 맡는다.
use pad_core::regions::{RawSpec, verify};
use serde_json::{Map, Value};

pub(super) fn decode(map: &mut Map<String, Value>) -> RawSpec {
    super::raw_decode(map, verify::KEYS)
}

pub(super) fn encode(spec: &RawSpec, map: &mut Map<String, Value>, at: &str) -> crate::Result<()> {
    spec.check(verify::KEYS)
        .map_err(|why| crate::decode::invalid(at, &why))?;
    super::raw_encode(spec, map, at)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use pad_core::{KindOp, RegionBody, SetSpec};
    use serde_json::json;

    #[test]
    fn regression_raw_values_order_and_unknown_keys_roundtrip() {
        let original = json!({"tol_source": "表 3 p.4", "reference": {"value": 1, "unit": "m", "future": true}, "tol": 0, "future": [1, 2]});
        let mut map = original.as_object().unwrap().clone();
        let spec = decode(&mut map);
        assert!(verify::check(&spec).is_ok());
        assert_eq!(map, json!({"future": [1, 2]}).as_object().unwrap().clone());
        let mut encoded = Map::new();
        encode(&spec, &mut encoded, "verify").unwrap();
        encoded.extend(map);
        assert_eq!(Value::Object(encoded).to_string(), original.to_string());
    }

    #[test]
    fn edge_invalid_draft_is_saved_but_cannot_be_verified() {
        for input in [
            json!({}),
            json!({"reference": 1, "tol": null, "tol_source": ""}),
            json!({"reference": 1, "tol": -1, "tol_source": "근거"}),
        ] {
            let mut map = input.as_object().unwrap().clone();
            let spec = decode(&mut map);
            assert!(verify::check(&spec).is_err());
            let mut encoded = Map::new();
            encode(&spec, &mut encoded, "verify").unwrap();
            assert_eq!(Value::Object(encoded), input);
        }
        let bad = RawSpec {
            fields: vec![("tol".into(), "NaN".into())],
        };
        assert!(encode(&bad, &mut Map::new(), "verify").is_err());
    }

    #[test]
    fn integration_regression_kind_op_and_inverse_preserve_spec() {
        let op = crate::kind_op_from_json(json!({"kind": "verify", "region": "v", "spec": {"reference": 1, "tol": 0, "tol_source": "정수"}})).unwrap();
        let pad_core::EditOp::Kind {
            op: KindOp::Verify(SetSpec(spec)),
            ..
        } = op
        else {
            unreachable!()
        };
        assert!(verify::check(&spec).is_ok());
        let mut body = RegionBody::Verify(RawSpec::default());
        let inverse =
            pad_core::regions::apply(&mut body, KindOp::Verify(SetSpec(spec.clone()))).unwrap();
        let line = super::super::op_to_value("v", &KindOp::Verify(SetSpec(spec))).unwrap();
        assert!(crate::kind_op_from_json(line).is_ok());
        pad_core::regions::apply(&mut body, inverse).unwrap();
        assert_eq!(body, RegionBody::Verify(RawSpec::default()));
    }
}
