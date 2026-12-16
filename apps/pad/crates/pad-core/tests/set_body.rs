//! 편집 화면 3단계: SetBody(글 영역 body) — 적용·역·거절·계산 비간섭.
use pad_core::{
    Document, EditError, EditOp, Engine, MAX_STRING_BYTES, Region, RegionBody, Section, SectionKind, apply_op,
};
use pad_units::UnitTable;
use std::error::Error;

type TestResult = Result<(), Box<dyn Error>>;

const BODY: &str = r#"{"type":"doc","content":[{"type":"paragraph"}]}"#;

fn region(id: &str, body: RegionBody) -> Region {
    Region { id: id.into(), calc_on: true, show_steps: false, body, extra: String::new(), ..Default::default() }
}

fn doc() -> Document {
    Document {
        id: "doc".into(),
        sections: vec![Section {
            id: "s1".into(),
            kind: SectionKind::Flow,
            regions: vec![
                region("m1", RegionBody::Math { source: "a := 2 m".into() }),
                region("t1", RegionBody::Text(String::new())),
                region("m2", RegionBody::Math { source: "b := a + 1 m".into() }),
            ],
            ..Section::default()
        }],
        ..Document::default()
    }
}

fn set_body(region: &str, body: &str) -> EditOp {
    EditOp::SetBody { region: region.into(), body: body.into() }
}

fn body_of(doc: &Document) -> Option<&str> {
    match &doc.sections.first()?.regions.get(1)?.body {
        RegionBody::Text(t) => Some(t),
        _ => None,
    }
}

#[test]
fn regression_set_body_applies_and_inverse_restores_old_body() -> TestResult {
    let mut d = doc();
    let inverse = apply_op(&mut d, set_body("t1", BODY))?;
    assert_eq!(body_of(&d), Some(BODY));
    assert_eq!(inverse, set_body("t1", ""), "역 op 는 이전 body (빈 글은 빈 문자열)");
    let again = apply_op(&mut d, inverse)?;
    assert_eq!(body_of(&d), Some(""));
    assert_eq!(again, set_body("t1", BODY), "역의 역은 처음 op");
    Ok(())
}

#[test]
fn edge_set_body_on_math_or_missing_region_is_an_error_and_leaves_document() -> TestResult {
    let mut d = doc();
    let before = d.clone();
    assert_eq!(apply_op(&mut d, set_body("m1", BODY)), Err(EditError::NotText("m1".into())));
    assert_eq!(apply_op(&mut d, set_body("없음", BODY)), Err(EditError::RegionNotFound("없음".into())));
    assert_eq!(d, before);
    Ok(())
}

#[test]
fn edge_set_body_over_the_string_limit_is_an_error_and_leaves_document() -> TestResult {
    let mut d = doc();
    let before = d.clone();
    let at_limit = "x".repeat(MAX_STRING_BYTES);
    assert!(apply_op(&mut d, set_body("t1", &at_limit)).is_ok(), "상한 그대로는 받는다");
    let mut d = before.clone();
    let over = "x".repeat(MAX_STRING_BYTES + 1);
    assert_eq!(apply_op(&mut d, set_body("t1", &over)), Err(EditError::BodyTooLong("t1".into())));
    assert_eq!(d, before);
    Ok(())
}

#[test]
fn regression_set_body_does_not_touch_results_and_undoes_through_the_engine() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc());
    engine.recompute_all(&(), &units);
    let results = engine.results().regions.clone();
    engine.apply(set_body("t1", BODY), &(), &units)?;
    assert_eq!(&engine.results().regions, &results, "글 body 는 계산 결과를 바꾸지 않는다");
    assert_eq!(body_of(engine.document()), Some(BODY));
    // 글 편집 뒤에도 수식 편집은 맞게 계산된다.
    engine.apply(EditOp::SetSource { region: "m1".into(), source: "a := 5 m".into() }, &(), &units)?;
    assert_ne!(&engine.results().regions, &results);
    assert_eq!(engine.undo(&(), &units), Some(EditOp::SetSource { region: "m1".into(), source: "a := 2 m".into() }));
    assert_eq!(engine.undo(&(), &units), Some(set_body("t1", "")));
    assert_eq!(body_of(engine.document()), Some(""));
    assert_eq!(&engine.results().regions, &results);
    assert_eq!(engine.redo(&(), &units), Some(set_body("t1", BODY)));
    Ok(())
}

/// 파일에서 읽은 상한 넘는 body 를 줄여 확정하고 undo·redo 해도 역 op 가 길이 상한에 막히지 않고 스택이 남는다.
/// 상한이 상수라 실제 상한 + 1 바이트 한 번을 만든다(작은 상한으로는 엔진 경로를 못 흉내 낸다).
#[test]
fn regression_undo_to_an_over_limit_body_already_in_the_document_is_not_refused() -> TestResult {
    let units = UnitTable::builtin();
    let mut d = doc();
    let over = "x".repeat(MAX_STRING_BYTES + 1);
    if let RegionBody::Text(t) = &mut d.sections[0].regions[1].body {
        t.clone_from(&over);
    }
    let mut engine = Engine::new(d);
    engine.recompute_all(&(), &units);
    engine.apply(set_body("t1", BODY), &(), &units)?;
    engine.apply(EditOp::SetSource { region: "m1".into(), source: "a := 5 m".into() }, &(), &units)?;
    assert!(engine.undo(&(), &units).is_some(), "수식 편집 되돌리기");
    assert!(engine.undo(&(), &units).is_some(), "상한 넘는 이전 body 로 되돌리기");
    assert_eq!(body_of(engine.document()).map(str::len), Some(MAX_STRING_BYTES + 1));
    assert!(engine.redo(&(), &units).is_some(), "스택이 남아 다시 하기");
    assert_eq!(body_of(engine.document()), Some(BODY));
    // 밖에서 들어온 새 값은 여전히 상한에 막힌다.
    assert_eq!(engine.apply(set_body("t1", &over), &(), &units).err(), Some(EditError::BodyTooLong("t1".into())));
    Ok(())
}
