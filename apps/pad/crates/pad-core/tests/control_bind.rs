//! 컨트롤이 정의하는 바인딩 이름이 문서 계산에 들어간다(design-plan 3.1 이름 해소·같은 추출 계약).
use pad_core::{
    DocDiagnostic, Document, EditOp, Engine, KindOp, RawSpec, Region, RegionBody, SetSpec, Section, SectionKind, Value,
    evaluate_document,
};
use pad_units::UnitTable;
use serde_json::{Value as Json, json};
use std::error::Error;

type R = Result<(), Box<dyn Error>>;

fn spec(v: Json) -> RawSpec {
    RawSpec { fields: v.as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.to_string())).collect() }
}
fn control(id: &str, v: Json) -> Region {
    Region { id: id.into(), body: RegionBody::Control(spec(v)), ..Default::default() }
}
fn math(id: &str, src: &str) -> Region {
    Region { id: id.into(), body: RegionBody::Math { source: src.into() }, ..Default::default() }
}
fn doc(regions: Vec<Region>) -> Document {
    Document { id: "d".into(), sections: vec![Section { id: "s".into(), regions, ..Default::default() }], ..Default::default() }
}
fn slider(value: f64) -> Json {
    json!({"kind":"slider","bind":"x","value":value,"min":0,"max":10,"step":1})
}
fn set(engine: &mut Engine, id: &str, v: Json, units: &UnitTable) -> R {
    engine.apply(EditOp::Kind { region: id.into(), op: KindOp::Control(SetSpec(spec(v))) }, &(), units)?;
    Ok(())
}
fn number(v: &Value) -> Result<f64, String> {
    match v {
        Value::Quantity { v, .. } => Ok(*v),
        other => Err(format!("수 아님: {other:?}")),
    }
}

#[test]
fn slider_value_feeds_a_formula_and_edit_and_undo_recompute_it() -> R {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc(vec![
        control("c", slider(3.0)),
        math("y", "y := x + 1"),
        math("z", "z := 5"),
    ]));
    engine.recompute_all(&(), &units);
    assert_eq!(number(&engine.results().regions["y"].value)?, 4.0);
    set(&mut engine, "c", slider(7.0), &units)?;
    assert_eq!(number(&engine.results().regions["y"].value)?, 8.0);
    assert_eq!(number(&engine.results().regions["z"].value)?, 5.0);
    assert!(engine.undo(&(), &units).is_some());
    assert_eq!(number(&engine.results().regions["y"].value)?, 4.0);
    Ok(())
}

#[test]
fn value_shape_per_kind() -> R {
    let units = UnitTable::builtin();
    let opts = json!([{"label":"a","value":2},{"label":"b","value":"cm"}]);
    let regions = vec![
        control("tn", json!({"kind":"textbox","bind":"t","value":"hello"})),
        control("ch", json!({"kind":"check","bind":"on","value":true})),
        control("co", json!({"kind":"combo","bind":"n","value":2,"options":opts.clone()})),
        control("rs", json!({"kind":"radio","bind":"s","value":"cm","options":opts})),
        control("bt", json!({"kind":"button","bind":"clicks","value":3})),
        math("m", "m := on + n + clicks"),
    ];
    let r = evaluate_document(&doc(regions), &(), &units);
    assert_eq!(r.regions["tn"].value, Value::Str("hello".into()));
    assert_eq!(number(&r.regions["ch"].value)?, 1.0);
    assert_eq!(number(&r.regions["co"].value)?, 2.0);
    assert_eq!(r.regions["rs"].value, Value::Str("cm".into()));
    assert_eq!(number(&r.regions["bt"].value)?, 3.0);
    assert_eq!(number(&r.regions["m"].value)?, 6.0);
    Ok(())
}

#[test]
fn invalid_control_is_an_error_not_a_definition() {
    let r = evaluate_document(&doc(vec![control("c", json!({"kind":"slider","bind":"x","value":99,"min":0,"max":10,"step":1})), math("y", "y := x + 1")]), &(), &UnitTable::builtin());
    // 구현이 없으면 unsupported 가 나온다 — check 가 거절한 글이 parse_error 로 실린 것까지 본다.
    assert!(matches!(&r.regions["c"].value, Value::Error { code, msg, .. } if code == "parse_error" && msg.contains("slider")), "{:?}", r.regions["c"].value);
    assert!(matches!(r.regions["y"].value, Value::Error { .. }), "정의가 없으니 읽는 쪽도 오류");
}

#[test]
fn formula_definition_wins_over_a_control_of_the_same_name() -> R {
    let r = evaluate_document(&doc(vec![control("c", slider(3.0)), math("m", "x := 9"), math("y", "y := x + 1")]), &(), &UnitTable::builtin());
    assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    assert_eq!(number(&r.regions["y"].value)?, 10.0);
    assert_eq!(number(&r.regions["m"].value)?, 9.0);
    assert!(matches!(&r.regions["c"].value, Value::Error { msg, .. } if msg.contains("컨트롤 값은 계산에 들어가지 않습니다")), "{:?}", r.regions["c"].value);
    Ok(())
}

#[test]
fn two_controls_with_the_same_name_are_a_duplicate_name() {
    let r = evaluate_document(&doc(vec![control("a", slider(3.0)), control("b", slider(4.0))]), &(), &UnitTable::builtin());
    assert!(r.diagnostics.iter().any(|d| matches!(d, DocDiagnostic::DuplicateName { regions, .. } if regions.len() == 2)));
}

#[test]
fn numeric_textbox_is_a_number_other_text_stays_text() -> R {
    let units = UnitTable::builtin();
    let run = |text: &str| {
        let t = control("t", json!({"kind":"textbox","bind":"t","value":text}));
        evaluate_document(&doc(vec![t, math("y", "y := t + 1")]), &(), &units)
    };
    for (text, want) in [("3", 4.0), (" -2.5 ", -1.5), ("1e5", 100001.0), (".5", 1.5), ("+2", 3.0)] {
        assert_eq!(number(&run(text).regions["y"].value)?, want, "{text:?}");
    }
    for text in ["hello", "", "3 mm", "2026/11/17", "010-1234", "1,000", "3 + 4", "3 x", "x", "3; q := 5", "q := 5", "y", "1e999", "inf", "NaN", "-", "--3", "1e"] {
        let r = run(text);
        assert_eq!(r.regions["t"].value, Value::Str(text.into()), "{text:?}");
        assert!(r.diagnostics.is_empty(), "{text:?} {:?}", r.diagnostics);
    }
    // 글은 식으로 실행되지 않는다: 이름 q 는 만들어지지 않는다.
    let injected = evaluate_document(&doc(vec![control("t", json!({"kind":"textbox","bind":"t","value":"3; q := 5"})), math("z", "z := q")]), &(), &units);
    assert!(matches!(injected.regions["z"].value, Value::Error { .. }));
    Ok(())
}

#[test]
fn textbox_text_never_reads_document_variables() -> R {
    let r = evaluate_document(&doc(vec![math("u", "mm := 2"), control("t", json!({"kind":"textbox","bind":"t","value":"3 mm"}))]), &(), &UnitTable::builtin());
    assert_eq!(r.regions["t"].value, Value::Str("3 mm".into()));
    Ok(())
}

#[test]
fn removing_the_shadowing_formula_returns_the_control_value_and_back() -> R {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc(vec![control("c", slider(3.0)), math("m", "x := 9"), math("y", "y := x + 1")]));
    engine.recompute_all(&(), &units);
    assert_eq!(number(&engine.results().regions["y"].value)?, 10.0);
    assert!(matches!(&engine.results().regions["c"].value, Value::Error { .. }));
    engine.apply(EditOp::DeleteRegion { region: "m".into() }, &(), &units)?;
    assert_eq!(number(&engine.results().regions["y"].value)?, 4.0);
    assert_eq!(number(&engine.results().regions["c"].value)?, 3.0);
    assert!(engine.undo(&(), &units).is_some());
    assert_eq!(number(&engine.results().regions["y"].value)?, 10.0);
    assert!(matches!(&engine.results().regions["c"].value, Value::Error { .. }));
    Ok(())
}

#[test]
fn control_is_one_definition_in_a_step_section_order() -> R {
    let mut d = doc(vec![control("c", slider(3.0)), math("y", "y := x + 1"), math("m", "x := 9")]);
    d.sections[0].kind = SectionKind::Sequential;
    let r = evaluate_document(&d, &(), &UnitTable::builtin());
    assert_eq!(number(&r.regions["y"].value)?, 4.0);
    assert_eq!(number(&r.regions["c"].value)?, 3.0);
    assert_eq!(number(&r.regions["m"].value)?, 9.0);
    Ok(())
}

#[test]
fn capture_on_a_control_region_is_not_math() {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc(vec![control("c", slider(3.0))]));
    engine.recompute_all(&(), &units);
    assert!(engine.capture_op("c").is_err());
}
