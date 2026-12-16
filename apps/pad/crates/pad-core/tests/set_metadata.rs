//! 영역 메모·태그 SetMetadata(W6-8 X5 통합): 적용·역 op·엔진 되돌리기/다시 하기·계산 비간섭·보호 구역 거부.
use pad_core::{Area, Document, EditOp, Engine, Region, RegionBody, Section, SectionKind, apply_op};
use pad_units::UnitTable;
use std::error::Error;

type TestResult = Result<(), Box<dyn Error>>;

fn doc(protected: bool) -> Document {
    Document {
        id: "doc".into(),
        sections: vec![Section {
            id: "s1".into(),
            kind: SectionKind::Flow,
            area: Area { protected, ..Area::default() },
            regions: vec![
                Region { id: "m1".into(), calc_on: true, body: RegionBody::Math { source: "a := 2 m".into() }, ..Default::default() },
                Region { id: "t1".into(), body: RegionBody::Text(String::new()), tags: vec!["옛".into()], memo: "옛 메모".into(), ..Default::default() },
            ],
            ..Section::default()
        }],
        ..Document::default()
    }
}

fn set(region: &str, tags: &[&str], memo: &str) -> EditOp {
    EditOp::SetMetadata { region: region.into(), tags: tags.iter().map(|t| (*t).to_owned()).collect(), memo: memo.into() }
}

#[test]
fn regression_set_metadata_replaces_tags_and_memo_and_inverse_restores() -> TestResult {
    let mut d = doc(false);
    let inverse = apply_op(&mut d, set("m1", &["검토", "승인 전"], "근거 확인\n둘째 줄"))?;
    let r = &d.sections[0].regions[0];
    assert_eq!((r.tags.clone(), r.memo.as_str()), (vec!["검토".to_owned(), "승인 전".to_owned()], "근거 확인\n둘째 줄"));
    assert_eq!(inverse, set("m1", &[], ""), "역 op 는 이전 값(없음)");
    assert_eq!(apply_op(&mut d, inverse)?, set("m1", &["검토", "승인 전"], "근거 확인\n둘째 줄"), "역의 역은 처음 op");
    assert_eq!(d, doc(false));
    Ok(())
}

#[test]
fn edge_set_metadata_works_on_any_region_kind_and_clears_with_empty_values() -> TestResult {
    let mut d = doc(false);
    let inverse = apply_op(&mut d, set("t1", &[], ""))?;
    assert_eq!(inverse, set("t1", &["옛"], "옛 메모"), "글 영역도 되고 비우면 키가 사라진다");
    let r = &d.sections[0].regions[1];
    assert!(r.tags.is_empty() && r.memo.is_empty());
    assert_eq!(apply_op(&mut d, set("t1", &["옛"], "옛 메모"))?, set("t1", &[], ""));
    Ok(())
}

#[test]
fn edge_set_metadata_unknown_region_and_oversize_memo_are_refused_without_change() -> TestResult {
    let mut d = doc(false);
    assert_eq!(apply_op(&mut d, set("없음", &[], "x")), Err(pad_core::EditError::RegionNotFound("없음".into())));
    let long = "a".repeat(pad_core::MAX_STRING_BYTES + 1);
    assert_eq!(apply_op(&mut d, set("m1", &[], &long)), Err(pad_core::EditError::BodyTooLong("m1".into())));
    assert_eq!(d, doc(false), "실패하면 문서는 그대로");
    Ok(())
}

#[test]
fn regression_set_metadata_is_refused_in_a_protected_section() -> TestResult {
    let mut d = doc(true);
    let err = apply_op(&mut d, set("m1", &["a"], "b")).err().ok_or("보호 구역에서 거절해야 한다")?;
    assert!(err.to_string().contains("보호"), "{err}");
    assert_eq!(d, doc(true));
    Ok(())
}

#[test]
fn regression_set_metadata_undoes_and_redoes_through_the_engine_without_touching_results() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc(false));
    engine.recompute_all(&(), &units);
    let results = engine.results().regions.clone();
    engine.apply(set("m1", &["태그"], "메모"), &(), &units)?;
    assert_eq!(&engine.results().regions, &results, "메모·태그는 계산 결과를 바꾸지 않는다");
    assert_eq!(engine.document().sections[0].regions[0].memo, "메모");
    assert!(engine.can_undo());
    assert_eq!(engine.undo(&(), &units), Some(set("m1", &[], "")), "되돌리기가 적용한 op 는 역 op");
    assert_eq!(engine.document().sections[0].regions[0].memo, "");
    assert_eq!(engine.redo(&(), &units), Some(set("m1", &["태그"], "메모")));
    assert_eq!(engine.document().sections[0].regions[0].tags, vec!["태그".to_owned()]);
    Ok(())
}
