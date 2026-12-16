//! image 영역의 파일 모양: 알려진 키만 JSON 원문으로 보관(`pad_core::regions::image::KEYS`). 키별 검증은 해당 단계 갈래가 여기에 더한다.
use pad_core::regions::{RawSpec, image};
use serde_json::{Map, Value};

pub(super) fn decode(map: &mut Map<String, Value>) -> RawSpec {
    super::raw_decode(map, image::KEYS)
}

pub(super) fn encode(spec: &RawSpec, map: &mut Map<String, Value>, at: &str) -> crate::Result<()> {
    image::check(spec).map_err(|why| crate::Error::Invalid { at: at.into(), why })?;
    super::raw_encode(spec, map, at)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regression_preserves_alt_select_and_opaque_legacy_id() -> crate::Result<()> {
        let mut input = serde_json::json!({"asset_id":"legacy", "alt":"보 도면", "select":"picture", "future":42}).as_object().cloned().unwrap_or_default();
        let spec = decode(&mut input);
        let mut output = Map::new();
        encode(&spec, &mut output, "image")?;
        assert_eq!(output["alt"], "보 도면");
        assert_eq!(output["select"], "picture");
        assert_eq!(input["future"], 42);
        Ok(())
    }
    #[test]
    fn edge_rejects_non_string_fields_before_encoding() {
        for key in image::KEYS {
            let spec = RawSpec {
                fields: vec![(key.to_string(), "[]".into())],
            };
            assert!(encode(&spec, &mut Map::new(), "image").is_err());
        }
    }
}
