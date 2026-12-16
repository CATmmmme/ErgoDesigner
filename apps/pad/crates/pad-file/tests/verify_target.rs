//! 검증 블록 `target`(비교 대상 식 글) 정식 키: 화면 op 수락·저장 왕복·옛 블록 그대로 열기·옛 앱이 모르는 키로 보존하는 모양.
use pad_core::{EditOp, KindOp, RegionBody, SetSpec, apply_op};
use pad_file::{from_str, kind_op_from_json, to_string};
use serde_json::{Value, json};
use std::error::Error as StdError;

type TestResult = Result<(), Box<dyn StdError>>;

fn doc(region: Value) -> Value {
    json!({
        "id": "d1",
        "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI", "page": {"size": "A4", "orientation": "portrait"}},
        "sections": [{"id": "s1", "kind": "flow", "regions": [region], "children": []}]
    })
}

fn pretty(v: &Value) -> Result<String, serde_json::Error> {
    Ok(serde_json::to_string_pretty(v)? + "\n")
}

#[test]
fn regression_target_op_is_accepted_and_survives_save_and_reopen() -> TestResult {
    let text = pretty(&doc(json!({"id": "v1", "type": "verify", "calc_on": true})))?;
    let (mut d, _) = from_str(&text)?;
    let spec = json!({"target": "x", "reference": "1 m", "tol": "2 mm", "tol_source": "표 3"});
    let EditOp::Kind { region, op } = kind_op_from_json(json!({"op": "kind", "kind": "verify", "region": "v1", "spec": spec}))? else { return Err("종류 op 가 아님".into()) };
    assert!(matches!(&op, KindOp::Verify(SetSpec(s)) if s.get("target") == Some("\"x\"")));
    apply_op(&mut d, EditOp::Kind { region, op })?;
    let saved = to_string(&d)?;
    let (again, warnings) = from_str(&saved)?;
    assert!(warnings.is_empty(), "target 은 모르는 키가 아니다: {warnings:?}");
    let RegionBody::Verify(s) = &again.sections[0].regions[0].body else { return Err("검증 영역이 아님".into()) };
    assert_eq!(s.get("target"), Some("\"x\""));
    assert_eq!(again.sections[0].regions[0].extra, "", "target 이 extra 로 새지 않는다");
    assert_eq!(to_string(&again)?, saved, "저장 → 열기 → 저장이 같다");
    Ok(())
}

#[test]
fn regression_old_blocks_without_target_open_unchanged() -> TestResult {
    let text = pretty(&doc(json!({"id": "v1", "type": "verify", "calc_on": true, "reference": "1 m", "tol": "1 mm", "tol_source": "표 3"})))?;
    let (d, warnings) = from_str(&text)?;
    assert!(warnings.is_empty(), "{warnings:?}");
    let RegionBody::Verify(s) = &d.sections[0].regions[0].body else { return Err("검증 영역이 아님".into()) };
    assert_eq!(s.get("target"), None);
    assert_eq!(to_string(&d)?, text);
    Ok(())
}
