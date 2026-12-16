//! 셀렉터 영역 편집 op `SetSelector`(design-plan 5절): 입력 핀 식·selection 을 한 번에 바꾸고 역 op 로 되돌린다.
//! 정답은 op 정의(역 = 이전 값, 거절하면 문서 그대로)에서 나온다. 계산은 없다(계산 쪽은 tests/selector.rs).
use pad_core::{
    Document, EditError, EditOp, MAX_STRING_BYTES, Region, RegionBody, Section, SectionKind, SelectorSpec, apply_op,
};
use std::error::Error;

type TestResult = Result<(), Box<dyn Error>>;

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect()
}

fn doc() -> Document {
    let selector = SelectorSpec {
        tool_id: "ballscrew".into(),
        inputs: pairs(&[("stroke_mm", "0.6 m"), ("mass_kg", "mass")]),
        selection: r#"{"model":"A"}"#.into(),
        ..SelectorSpec::default()
    };
    Document {
        id: "doc".into(),
        sections: vec![Section {
            id: "s1".into(),
            kind: SectionKind::Flow,
            regions: vec![
                Region { id: "R".into(), calc_on: true, show_steps: false, body: RegionBody::Selector(selector), extra: String::new(), ..Default::default() },
                Region { id: "m".into(), calc_on: true, show_steps: false, body: RegionBody::Math { source: "a := 1".into() }, extra: String::new(), ..Default::default() },
            ],
            ..Section::default()
        }],
        ..Document::default()
    }
}

fn set(region: &str, inputs: &[(&str, &str)], selection: &str) -> EditOp {
    EditOp::SetSelector { region: region.into(), inputs: pairs(inputs), selection: selection.into(), workbench: None }
}

fn spec(d: &Document) -> Option<&SelectorSpec> {
    match &d.sections.first()?.regions.first()?.body {
        RegionBody::Selector(s) => Some(s),
        _ => None,
    }
}

#[test]
fn regression_set_selector_replaces_inputs_and_selection_and_inverse_restores_order() -> TestResult {
    let mut d = doc();
    let before = d.clone();
    let inverse = apply_op(&mut d, set("R", &[("speed_m_s", "0.5 m/s")], ""))?;
    let now = spec(&d).ok_or("selector 영역 없음")?;
    assert_eq!((now.inputs.clone(), now.selection.as_str(), now.tool_id.as_str()), (pairs(&[("speed_m_s", "0.5 m/s")]), "", "ballscrew"));
    // 역 op 는 이전 값(핀 순서 포함)이고, 적용하면 문서가 처음과 같다.
    assert_eq!(inverse, set("R", &[("stroke_mm", "0.6 m"), ("mass_kg", "mass")], r#"{"model":"A"}"#));
    let again = apply_op(&mut d, inverse)?;
    assert_eq!(d, before);
    assert_eq!(again, set("R", &[("speed_m_s", "0.5 m/s")], ""), "역의 역은 처음 op");
    Ok(())
}

#[test]
fn edge_set_selector_on_math_or_missing_region_is_an_error_and_leaves_document() -> TestResult {
    let mut d = doc();
    let before = d.clone();
    assert_eq!(apply_op(&mut d, set("m", &[], "")), Err(EditError::NotSelector("m".into())));
    assert_eq!(apply_op(&mut d, set("nope", &[], "")), Err(EditError::RegionNotFound("nope".into())));
    assert_eq!(d, before);
    Ok(())
}

#[test]
fn edge_duplicate_pin_is_rejected_and_leaves_document() -> TestResult {
    let mut d = doc();
    let before = d.clone();
    let got = apply_op(&mut d, set("R", &[("a", "1"), ("b", "2"), ("a", "3")], ""));
    assert_eq!(got, Err(EditError::DuplicatePin("R".into(), "a".into())));
    assert_eq!(d, before);
    Ok(())
}

#[test]
fn edge_too_long_text_is_rejected_by_apply_op_but_empty_inputs_are_fine() -> TestResult {
    let mut d = doc();
    let before = d.clone();
    let long = "x".repeat(MAX_STRING_BYTES + 1);
    assert_eq!(apply_op(&mut d, set("R", &[("a", long.as_str())], "")), Err(EditError::BodyTooLong("R".into())));
    assert_eq!(apply_op(&mut d, set("R", &[("a", "1")], long.as_str())), Err(EditError::BodyTooLong("R".into())));
    assert_eq!(d, before);
    apply_op(&mut d, set("R", &[], ""))?;
    assert_eq!(spec(&d).map(|s| s.inputs.len()), Some(0), "핀이 하나도 없으면 엔진 기본값으로 계산한다");
    Ok(())
}

fn set_wb(workbench: Option<&str>) -> EditOp {
    EditOp::SetSelector { region: "R".into(), inputs: pairs(&[("stroke_mm", "0.6 m"), ("mass_kg", "mass")]), selection: r#"{"model":"A"}"#.into(), workbench: workbench.map(str::to_owned) }
}

// R0716 ②-B: 작업대 상태는 `Some` 일 때만 바뀐다 — `None` 은 그대로 둔다. 역 op 는 바뀐 때만 이전 값을 `Some` 으로 들고 간다.
#[test]
fn regression_set_selector_workbench_none_keeps_some_replaces_and_inverse_restores() -> TestResult {
    let mut d = doc();
    let state = r#"{"facets":[{"key":"stroke_mm","text":"0.6 m","unit":"mm"}],"checks":["life"]}"#;
    let inverse = apply_op(&mut d, set_wb(Some(state)))?;
    assert_eq!(spec(&d).map(|s| s.workbench.as_str()), Some(state));
    assert_eq!(inverse, set_wb(Some("")), "이전 값(없음)을 Some(\"\") 로 되돌린다");
    // None: 입력·selection 만 바꾸고 작업대 상태는 그대로이며, 역 op 도 작업대를 건드리지 않는다.
    let inverse2 = apply_op(&mut d, set("R", &[("stroke_mm", "0.7 m")], ""))?;
    assert_eq!(spec(&d).map(|s| s.workbench.as_str()), Some(state));
    assert_eq!(inverse2, set_wb(None));
    apply_op(&mut d, inverse2)?;
    // Some("") 는 비운다(저장에 키가 없어진다).
    let cleared = apply_op(&mut d, set_wb(Some("")))?;
    assert_eq!(spec(&d).map(|s| s.workbench.as_str()), Some(""));
    assert_eq!(cleared, set_wb(Some(state)));
    apply_op(&mut d, cleared)?;
    assert_eq!(spec(&d).map(|s| s.workbench.as_str()), Some(state), "되돌리면 처음 상태");
    Ok(())
}

#[test]
fn edge_set_selector_workbench_must_be_a_short_json_object() -> TestResult {
    let mut d = doc();
    let before = d.clone();
    for bad in ["[1]", "3", "\"x\"", "{not json"] {
        assert_eq!(apply_op(&mut d, set_wb(Some(bad))), Err(EditError::KindMismatch("R".into(), "workbench 는 JSON 객체여야 합니다".into())), "{bad}");
    }
    let long = format!("{{\"k\":\"{}\"}}", "x".repeat(MAX_STRING_BYTES));
    assert_eq!(apply_op(&mut d, set_wb(Some(&long))), Err(EditError::BodyTooLong("R".into())));
    assert_eq!(d, before, "거절하면 문서는 그대로");
    Ok(())
}
