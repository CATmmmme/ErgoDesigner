//! P2-C1 영역 계약: 새 종류의 편집 op(Kind·SetLayout)·역 op·평가 unsupported·지문이 종류 모듈을 거침.
use pad_core::regions::{self, table};
use pad_core::{
    Canvas, Document, EditError, EditOp, Engine, KindOp, RawSpec, Region, RegionBody, Section, SectionKind, SetSpec, Value, apply_op,
};
use pad_units::UnitTable;
use std::error::Error;

type TestResult = Result<(), Box<dyn Error>>;

fn table_spec(cells: &[&[&str]]) -> table::Spec {
    table::Spec {
        columns: vec![table::Column { name: "x".into(), unit: Some("mm".into()), extra: String::new() }, table::Column { name: "y".into(), ..Default::default() }],
        cells: cells.iter().map(|r| r.iter().map(|c| (*c).to_owned()).collect()).collect(),
    }
}

fn raw(fields: &[(&str, &str)]) -> RawSpec {
    RawSpec { fields: fields.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect() }
}

fn doc() -> Document {
    Document {
        id: "doc".into(),
        sections: vec![Section {
            id: "s1".into(),
            kind: SectionKind::Flow,
            regions: vec![
                Region { id: "m1".into(), body: RegionBody::Math { source: "a := 2 m".into() }, ..Default::default() },
                Region { id: "t1".into(), body: RegionBody::Table(table_spec(&[&["1", "2"]])), ..Default::default() },
                Region { id: "i1".into(), body: RegionBody::Image(raw(&[("asset_id", "\"abc\"")])), ..Default::default() },
            ],
            ..Section::default()
        }],
        ..Document::default()
    }
}

fn set_table(spec: table::Spec) -> EditOp {
    EditOp::Kind { region: "t1".into(), op: KindOp::Table(SetSpec(spec)) }
}

fn table_of(d: &Document) -> Option<&table::Spec> {
    match &d.sections.first()?.regions.get(1)?.body {
        RegionBody::Table(s) => Some(s),
        _ => None,
    }
}

#[test]
fn regression_kind_set_spec_applies_and_inverse_restores() -> TestResult {
    let mut d = doc();
    let new = table_spec(&[&["3", "4"], &["5", "6"]]);
    let inverse = apply_op(&mut d, set_table(new.clone()))?;
    assert_eq!(table_of(&d), Some(&new));
    assert_eq!(inverse, set_table(table_spec(&[&["1", "2"]])), "역 op 는 이전 본문");
    assert_eq!(apply_op(&mut d, inverse)?, set_table(new));
    Ok(())
}

#[test]
fn edge_kind_op_rejects_wrong_kind_bad_table_and_bad_raw_without_touching_the_document() -> TestResult {
    let mut d = doc();
    let before = d.clone();
    let on_math = EditOp::Kind { region: "m1".into(), op: KindOp::Table(SetSpec(table::Spec::default())) };
    assert!(matches!(apply_op(&mut d, on_math), Err(EditError::KindMismatch(id, _)) if id == "m1"));
    let image_op = |spec| EditOp::Kind { region: "t1".into(), op: KindOp::Image(SetSpec(spec)) };
    assert!(matches!(apply_op(&mut d, image_op(RawSpec::default())), Err(EditError::KindMismatch(..))), "표 영역에 image op");
    assert!(matches!(apply_op(&mut d, set_table(table_spec(&[&["only one"]]))), Err(EditError::KindMismatch(..))), "행 길이 ≠ 열 수");
    let bad_key = EditOp::Kind { region: "i1".into(), op: KindOp::Image(SetSpec(raw(&[("nope", "1")]))) };
    assert!(matches!(apply_op(&mut d, bad_key), Err(EditError::KindMismatch(..))), "모르는 키");
    let bad_json = EditOp::Kind { region: "i1".into(), op: KindOp::Image(SetSpec(raw(&[("alt", "{broken")]))) };
    assert!(matches!(apply_op(&mut d, bad_json), Err(EditError::KindMismatch(..))), "JSON 이 아닌 값");
    let dup = EditOp::Kind { region: "i1".into(), op: KindOp::Image(SetSpec(raw(&[("alt", "1"), ("alt", "2")]))) };
    assert!(matches!(apply_op(&mut d, dup), Err(EditError::KindMismatch(..))), "키 중복");
    assert_eq!(apply_op(&mut d, set_table_on("없음")), Err(EditError::RegionNotFound("없음".into())));
    assert_eq!(d, before);
    Ok(())
}

fn set_table_on(region: &str) -> EditOp {
    EditOp::Kind { region: region.into(), op: KindOp::Table(SetSpec(table::Spec::default())) }
}

#[test]
fn regression_set_layout_inverse_and_validation() -> TestResult {
    let mut d = doc();
    let c = Canvas { x: 10.0, y: 20.5, w: 80.0, h: 30.0 };
    let inverse = apply_op(&mut d, EditOp::SetLayout { region: "t1".into(), canvas: Some(c) })?;
    assert_eq!(d.sections[0].regions[1].canvas, Some(c));
    assert_eq!(inverse, EditOp::SetLayout { region: "t1".into(), canvas: None }, "역 op 는 이전 배치(없음)");
    assert_eq!(apply_op(&mut d, inverse)?, EditOp::SetLayout { region: "t1".into(), canvas: Some(c) });
    assert_eq!(d.sections[0].regions[1].canvas, None);
    let before = d.clone();
    for bad in [f64::NAN, f64::INFINITY] {
        let op = EditOp::SetLayout { region: "t1".into(), canvas: Some(Canvas { x: bad, ..c }) };
        assert_eq!(apply_op(&mut d, op), Err(EditError::BadLayout("t1".into())));
    }
    let negative = EditOp::SetLayout { region: "t1".into(), canvas: Some(Canvas { w: -1.0, ..c }) };
    assert_eq!(apply_op(&mut d, negative), Err(EditError::BadLayout("t1".into())));
    assert_eq!(apply_op(&mut d, EditOp::SetLayout { region: "없음".into(), canvas: None }), Err(EditError::RegionNotFound("없음".into())));
    assert_eq!(d, before);
    Ok(())
}

#[test]
fn regression_new_kinds_evaluate_as_unsupported_and_math_is_unaffected() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc());
    engine.recompute_all(&(), &units);
    let regions = &engine.results().regions;
    // 표는 W8 표 연결(TB1)부터 계산한다 — 열 둘(오류 없음). 나머지 새 종류는 아직 unsupported.
    assert_eq!(regions.get("t1").map(|e| &e.value), Some(&Value::Str("열 2개 · 오류 0개".into())));
    match regions.get("i1").map(|e| &e.value) {
        Some(Value::Error { code, .. }) => assert_eq!(code, "unsupported"),
        other => panic!("i1: unsupported 가 아님: {other:?}"),
    }
    assert!(!matches!(regions.get("m1").map(|e| &e.value), Some(Value::Error { .. })), "수식은 그대로 계산");
    assert!(engine.results().diagnostics.is_empty());
    Ok(())
}

#[test]
fn regression_signature_goes_through_the_kind_module_so_edits_mark_dirty() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc());
    engine.recompute_all(&(), &units);
    engine.apply(set_table(table_spec(&[&["9", "9"]])), &(), &units)?;
    assert!(engine.last_dirty() > 0, "표 본문이 바뀌면 그 영역이 다시 평가 대상");
    assert!(engine.undo(&(), &units).is_some());
    assert_eq!(table_of(engine.document()), Some(&table_spec(&[&["1", "2"]])));
    engine.apply(EditOp::SetLayout { region: "t1".into(), canvas: Some(Canvas { x: 1.0, y: 2.0, w: 3.0, h: 4.0 }) }, &(), &units)?;
    assert!(engine.can_undo());
    engine.undo(&(), &units);
    assert_eq!(engine.document().sections[0].regions[1].canvas, None);
    assert!(engine.redo(&(), &units).is_some());
    Ok(())
}

#[test]
fn regression_view_names_come_from_the_kind_modules() {
    let d = doc();
    let no_units = |_: &str| false;
    let r = |i: usize| &d.sections[0].regions[i];
    assert_eq!(regions::defines(r(0), &no_units), vec!["a".to_owned()]);
    assert_eq!(regions::defines(r(1), &no_units), vec!["x".to_owned(), "y".to_owned()], "표는 열 이름");
    assert!(regions::defines(r(2), &no_units).is_empty());
    let math = Region { id: "m".into(), body: RegionBody::Math { source: "b := a + sin(c)".into() }, ..Default::default() };
    assert_eq!(regions::reads(&math, &no_units), vec!["a".to_owned(), "c".to_owned(), "sin".to_owned()]);
    assert!(regions::signature(&RegionBody::Text(String::new())).is_none());
    assert!(regions::signature(&r(1).body).is_some());
}
