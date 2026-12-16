//! 수식 영역: `source` 한 줄(design-plan 2.1). `show_steps`(1.2)는 영역 공통 자리에서 읽고 쓴다.
use crate::decode::{invalid, take_str};
use crate::Result;
use pad_core::RegionBody;
use serde_json::{Map, Value, json};

pub(super) fn decode(map: &mut Map<String, Value>, at: &str) -> Result<RegionBody> {
    let source = take_str(map, "source", at)?
        .ok_or_else(|| invalid(&format!("{at}.source"), "math 영역에는 source 가 있어야 합니다"))?;
    Ok(RegionBody::Math { source })
}

pub(super) fn encode(source: &str, map: &mut Map<String, Value>) {
    map.insert("source".into(), json!(source));
}
