//! 글 영역: `body`(ProseMirror JSON 원문, 비면 키를 쓰지 않는다).
use crate::encode::parse_raw;
use crate::Result;
use pad_core::RegionBody;
use serde_json::{Map, Value};

pub(super) fn decode(map: &mut Map<String, Value>) -> RegionBody {
    RegionBody::Text(map.shift_remove("body").map(|v| v.to_string()).unwrap_or_default())
}

pub(super) fn encode(body: &str, map: &mut Map<String, Value>, at: &str) -> Result<()> {
    if !body.is_empty() {
        map.insert("body".into(), parse_raw(body, at)?);
    }
    Ok(())
}
