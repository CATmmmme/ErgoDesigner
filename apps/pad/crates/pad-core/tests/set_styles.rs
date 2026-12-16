//! 문서 스타일 SetStyles(W7-10 X4b 통합): 적용·역 op·엔진 되돌리기/다시 하기·계산 비간섭·거절(깨진 JSON·상한)·보호 사본 규칙.
use pad_core::{Area, Document, EditOp, Engine, MAX_STYLES_BYTES, Region, RegionBody, Section, SectionKind, apply_op};
use pad_units::UnitTable;
use std::error::Error;

type TestResult = Result<(), Box<dyn Error>>;

const STYLES: &str = r#"{"version":1,"text":[{"name":"강조","size":16}],"rules":{"kind":{"text":"강조"},"region":{}}}"#;

fn doc(protected: bool) -> Document {
    let mut d = Document {
        id: "doc".into(),
        sections: vec![Section {
            id: "s1".into(),
            kind: SectionKind::Flow,
            area: Area { protected, ..Area::default() },
            regions: vec![Region { id: "m1".into(), calc_on: true, body: RegionBody::Math { source: "a := 2 m".into() }, ..Default::default() }],
            ..Section::default()
        }],
        ..Document::default()
    };
    d.meta.protected = protected;
    d
}

fn set(styles: &str) -> EditOp {
    EditOp::SetStyles { styles: styles.into() }
}

#[test]
fn regression_set_styles_replaces_the_raw_text_and_inverse_restores() -> TestResult {
    let mut d = doc(false);
    let inverse = apply_op(&mut d, set(STYLES))?;
    assert_eq!(d.meta.styles, STYLES);
    assert_eq!(inverse, set(""), "역 op 는 이전 원문(없음)");
    assert_eq!(apply_op(&mut d, inverse)?, set(STYLES), "역의 역은 처음 op");
    assert_eq!(d, doc(false));
    Ok(())
}

#[test]
fn edge_set_styles_refuses_broken_json_non_objects_and_oversize_without_change() -> TestResult {
    let mut d = doc(false);
    apply_op(&mut d, set(STYLES))?;
    let kept = d.clone();
    let big = format!(r#"{{"x":"{}"}}"#, "가".repeat(MAX_STYLES_BYTES));
    for (bad, why) in [("{", "깨진 JSON"), ("[]", "배열"), ("3", "숫자"), ("\"x\"", "글"), ("null", "null"), (big.as_str(), "상한 초과")] {
        assert!(apply_op(&mut d, set(bad)).is_err(), "{why} 는 거절");
        assert_eq!(d, kept, "{why}: 거절 뒤 문서 불변");
    }
    let edge = format!(r#"{{"x":"{}"}}"#, "a".repeat(MAX_STYLES_BYTES - 8));
    assert_eq!(edge.len(), MAX_STYLES_BYTES);
    apply_op(&mut d, set(&edge))?; // 상한 딱 맞는 글은 받는다
    apply_op(&mut d, set(""))?; // 빈 글 = 스타일 없음
    assert_eq!(d.meta.styles, "");
    Ok(())
}

#[test]
fn regression_set_styles_applies_in_a_protected_copy_like_set_page() -> TestResult {
    // 문서 수준 편집(용지 방향 SetPage 와 같다)은 보호 구역·보호 사본 표지에 막히지 않는다 — 막는 기존 규칙은 구역·정적 영역을 겨냥한 편집뿐이다.
    let mut d = doc(true);
    apply_op(&mut d, EditOp::SetPage { orientation: pad_core::Orientation::Landscape })?;
    apply_op(&mut d, set(STYLES))?;
    assert_eq!(d.meta.styles, STYLES);
    assert!(d.meta.protected);
    Ok(())
}

#[test]
fn regression_set_styles_undoes_and_redoes_through_the_engine_without_touching_results() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc(false));
    engine.recompute_all(&(), &units);
    let results = engine.results().regions.clone();
    engine.apply(set(STYLES), &(), &units)?;
    assert_eq!(&engine.results().regions, &results, "스타일은 계산 결과를 바꾸지 않는다");
    assert_eq!(engine.document().meta.styles, STYLES);
    assert_eq!(engine.undo(&(), &units), Some(set("")), "되돌리기가 적용한 op 는 역 op");
    assert_eq!(engine.document().meta.styles, "");
    assert_eq!(engine.redo(&(), &units), Some(set(STYLES)));
    assert_eq!(engine.document().meta.styles, STYLES);
    Ok(())
}

#[test]
fn edge_undo_restores_an_old_raw_that_the_new_edit_rules_would_refuse() -> TestResult {
    // 파일에서 읽은 원문(배열)은 새 편집으로는 못 쓰지만, 그 위에 한 편집은 되돌릴 수 있다(되돌리기는 상한·모양 검사를 하지 않는다).
    let units = UnitTable::builtin();
    let mut old = doc(false);
    old.meta.styles = "[1,2]".into();
    let mut engine = Engine::new(old);
    engine.recompute_all(&(), &units);
    engine.apply(set(STYLES), &(), &units)?;
    assert!(engine.undo(&(), &units).is_some());
    assert_eq!(engine.document().meta.styles, "[1,2]");
    Ok(())
}
