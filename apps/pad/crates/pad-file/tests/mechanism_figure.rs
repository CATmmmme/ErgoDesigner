//! 기구 영역 `figure`(계산 없는 메커니즘북 기구의 도식 id) 정식 키(R4): 화면 op 수락·저장 왕복·옛 문서 그대로·잘못된 값 거절.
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

fn kind_op(spec: Value) -> Value {
    json!({"op": "kind", "kind": "mechanism", "region": "m1", "spec": spec})
}

#[test]
fn regression_gallery_pick_op_is_accepted_and_survives_save_and_reopen() -> TestResult {
    let text = pretty(&doc(json!({"id": "m1", "type": "mechanism", "calc_on": true})))?;
    let (mut d, _) = from_str(&text)?;
    // 갤러리가 보내는 모양 그대로: 계산 없는 기구는 kind 없이 figure + qualitative.
    let EditOp::Kind { region, op } = kind_op_from_json(kind_op(json!({"figure": "ball_screw", "diagram": "qualitative"})))? else { return Err("종류 op 가 아님".into()) };
    assert_eq!(region, "m1");
    assert!(matches!(&op, KindOp::Mechanism(SetSpec(s)) if s.get("figure") == Some("\"ball_screw\"")));
    apply_op(&mut d, EditOp::Kind { region, op })?;
    let saved = to_string(&d)?;
    let (again, warnings) = from_str(&saved)?;
    assert!(warnings.is_empty(), "figure 는 모르는 키가 아니다: {warnings:?}");
    let RegionBody::Mechanism(s) = &again.sections[0].regions[0].body else { return Err("기구 영역이 아님".into()) };
    assert_eq!(s.get("figure"), Some("\"ball_screw\""));
    assert_eq!(s.get("diagram"), Some("\"qualitative\""));
    assert_eq!(again.sections[0].regions[0].extra, "", "figure 가 extra 로 새지 않는다");
    assert_eq!(to_string(&again)?, saved, "저장 → 열기 → 저장이 같다");
    Ok(())
}

#[test]
fn regression_old_documents_without_figure_open_unchanged() -> TestResult {
    let text = pretty(&doc(json!({"id": "m1", "type": "mechanism", "calc_on": true, "kind": "four_bar", "params": {"crank_mm": "40 mm"}, "diagram": "quantitative"})))?;
    let (d, warnings) = from_str(&text)?;
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(to_string(&d)?, text);
    Ok(())
}

#[test]
fn edge_unknown_figure_id_is_stored_but_malformed_values_are_refused_on_write()-> TestResult {
    // 모르는 id(앞으로 늘 기구)는 저장한다 — 화면이 '모르는 기구'로 보인다.
    assert!(kind_op_from_json(kind_op(json!({"figure": "future_gear"}))).is_ok());
    for bad in [json!(""), json!(3), json!(null), json!("Ball Screw"), json!("a-b"), json!("한글"), json!("x".repeat(41)), json!(["worm"])] {
        let err = kind_op_from_json(kind_op(json!({"figure": bad.clone()}))).err().ok_or_else(|| format!("{bad} 를 받았다"))?;
        assert!(err.contains("figure"), "{err}");
    }
    assert!(kind_op_from_json(kind_op(json!({"figure": "x".repeat(40)}))).is_ok());
    Ok(())
}

#[test]
fn regression_file_with_malformed_figure_opens_and_keeps_the_value() -> TestResult {
    // 열기는 관대하다: 옛 파일의 이상한 figure 가 문서 전체를 막지 않고, 값은 그대로 저장 왕복한다(쓰는 길 op 만 엄격).
    for bad in [json!(""), json!(3), json!(null), json!("Ball Screw"), json!("a-b"), json!("한글"), json!("x".repeat(41)), json!(["worm"])] {
        let text = pretty(&doc(json!({"id": "m1", "type": "mechanism", "calc_on": true, "figure": bad.clone()})))?;
        let (d, warnings) = from_str(&text).map_err(|e| format!("{bad} 문서가 안 열림: {e}"))?;
        assert!(warnings.is_empty(), "{warnings:?}");
        let RegionBody::Mechanism(s) = &d.sections[0].regions[0].body else { return Err("기구 영역이 아님".into()) };
        assert_eq!(s.get("figure"), Some(bad.to_string().as_str()));
        assert_eq!(to_string(&d)?, text, "{bad} 저장 왕복이 같다");
    }
    Ok(())
}
