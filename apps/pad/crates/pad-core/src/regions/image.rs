//! 그림 영역. 선택식은 자산 id 문자열을 반환한다. 실제 영역 환경은 호출자가 제공한다.
use super::RawSpec;
use crate::{Environment, Value, evaluate};
use pad_units::UnitTable;

pub type Spec = RawSpec;

/// 영역 객체에서 이 종류가 가져가는 키(순서 = 새 영역을 쓸 때의 순서).
pub const KEYS: &[&str] = &["asset_id", "alt", "select"];

pub fn signature(spec: &Spec) -> String {
    format!("{spec:?}")
}

pub fn defines(_: &Spec) -> Vec<String> {
    Vec::new()
}

pub fn reads(spec: &Spec) -> Vec<String> {
    string(spec, "select")
        .ok()
        .flatten()
        .map_or_else(Vec::new, |s| super::math::names(&s, &|_| false).1)
}

/// JSON 원문에서 문자열을 읽는다. C1 의 null·없는 키는 빈 값으로 호환한다.
pub fn string(spec: &Spec, key: &str) -> Result<Option<String>, String> {
    match spec
        .get(key)
        .map(serde_json::from_str::<serde_json::Value>)
        .transpose()
        .map_err(|e| e.to_string())?
    {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(s)) => Ok(Some(s)),
        _ => Err(format!("그림 '{key}' 값은 문자열이어야 합니다")),
    }
}

/// 파일명으로 쓸 수 있는 소문자 sha256 인가. 경로·확장자·ADS 는 허용하지 않는다.
pub fn is_asset_id(id: &str) -> bool {
    id.len() == 64
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn check(spec: &Spec) -> Result<(), String> {
    spec.check(KEYS)?;
    for key in KEYS {
        string(spec, key)?;
    }
    Ok(())
}

/// 정적 자산 또는 선택식 결과. 선택식 오류를 정적 그림으로 숨기지 않는다.
pub fn selected(
    spec: &Spec,
    env: &dyn Environment,
    units: &UnitTable,
) -> Result<Option<String>, String> {
    check(spec)?;
    let id = match string(spec, "select")?.filter(|s| !s.trim().is_empty()) {
        Some(text) => {
            let parsed =
                pad_parse::parse(&text, pad_parse::Kind::Fragment).map_err(|e| e.to_string())?;
            match evaluate(&parsed, env, units).value {
                Value::Str(s) => Some(s.to_string()),
                Value::Error { msg, .. } => return Err(msg),
                _ => return Err("그림 선택식은 자산 id 문자열을 반환해야 합니다".into()),
            }
        }
        None => string(spec, "asset_id")?.filter(|s| !s.is_empty()),
    };
    if id.as_deref().is_some_and(|id| !is_asset_id(id)) {
        return Err("그림 자산 id 는 소문자 sha256 이어야 합니다".into());
    }
    Ok(id)
}

/// 재계산 값: 지금 보이는 그림의 자산 id 글(없으면 빈 글). 선택식 오류·잘못된 id 는 오류 값으로 남는다(정적 그림으로 숨기지 않음).
pub fn evaluate_image(spec: &Spec, env: &dyn Environment, units: &UnitTable) -> crate::Evaluation {
    // C1 의 비해시 id(`a1` 등)는 옛 불투명 값으로 보존만 한다 — 이전처럼 계산하지 않는 종류(unsupported)로 남긴다.
    let legacy = string(spec, "select").ok().flatten().is_none_or(|s| s.trim().is_empty()) && string(spec, "asset_id").ok().flatten().is_some_and(|id| !id.is_empty() && !is_asset_id(&id));
    if legacy {
        return crate::value::error("unsupported", "옛 형식의 그림 자산 id 라 계산하지 않습니다").into();
    }
    match selected(spec, env, units) {
        Ok(id) => Value::Str(id.unwrap_or_default().into()).into(),
        Err(msg) => crate::value::error("image_select", msg).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pad_parse::Name;
    use std::error::Error;
    fn spec(v: serde_json::Value) -> Spec {
        Spec {
            fields: v
                .as_object()
                .into_iter()
                .flat_map(|m| m.iter())
                .map(|(k, v)| (k.clone(), v.to_string()))
                .collect(),
        }
    }
    #[test]
    fn regression_selection_reads_and_uses_environment() -> Result<(), Box<dyn Error>> {
        struct Env;
        impl Environment for Env {
            fn lookup(&self, name: &Name) -> Option<Value> {
                (name.to_string() == "picture").then(|| Value::Str("a".repeat(64).into()))
            }
        }
        let s =
            spec(serde_json::json!({"asset_id": "b".repeat(64), "select":"picture", "alt":"도면"}));
        assert_eq!(reads(&s), ["picture"]);
        assert_eq!(
            selected(&s, &Env, &UnitTable::builtin())?,
            Some("a".repeat(64))
        );
        Ok(())
    }
    #[test]
    fn regression_recompute_yields_selected_id_or_error() -> Result<(), Box<dyn Error>> {
        use crate::{Document, Region, RegionBody, Section};
        let id = "c".repeat(64);
        let region = |fields: serde_json::Value| Region { id: "i".into(), body: RegionBody::Image(spec(fields)), ..Default::default() };
        let doc = Document {
            sections: vec![Section {
                regions: vec![
                    Region { id: "p".into(), body: RegionBody::Math { source: format!("p := \"{id}\"") }, ..Default::default() },
                    region(serde_json::json!({"select": "p"})),
                ],
                ..Default::default()
            }],
            ..Default::default()
        };
        let r = crate::evaluate_document(&doc, &(), &UnitTable::builtin());
        let shown = r.regions.get("i").ok_or("그림 영역 결과가 없다")?;
        assert_eq!(shown.value, Value::Str(id.clone().into()));
        let doc = Document { sections: vec![Section { regions: vec![region(serde_json::json!({"select": "missing"}))], ..Default::default() }], ..Default::default() };
        let r = crate::evaluate_document(&doc, &(), &UnitTable::builtin());
        assert!(matches!(&r.regions.get("i").ok_or("없음")?.value, Value::Error { code, .. } if code == "image_select"));
        Ok(())
    }
    #[test]
    fn edge_selection_rejects_non_string_missing_name_and_path() {
        for text in ["1", "missing", "\"../x\""] {
            assert!(
                selected(
                    &spec(serde_json::json!({"select":text})),
                    &(),
                    &UnitTable::builtin()
                )
                .is_err()
            );
        }
        assert!(check(&spec(serde_json::json!({"alt":[]}))).is_err());
        assert!(!is_asset_id(&"A".repeat(64)));
    }
}
