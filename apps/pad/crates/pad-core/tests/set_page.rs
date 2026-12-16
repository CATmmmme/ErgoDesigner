//! 용지 방향 SetPage: 적용·역·되돌리기·계산 비간섭, A4 쪽 크기(mm).
use pad_core::{Document, EditOp, Engine, Orientation, Region, RegionBody, Section, SectionKind, apply_op};
use pad_units::UnitTable;
use std::error::Error;

type TestResult = Result<(), Box<dyn Error>>;

fn doc() -> Document {
    Document {
        id: "doc".into(),
        sections: vec![Section {
            id: "s1".into(),
            kind: SectionKind::Flow,
            regions: vec![Region { id: "m1".into(), calc_on: true, show_steps: false, body: RegionBody::Math { source: "a := 2 m".into() }, extra: String::new(), ..Default::default() }],
            ..Section::default()
        }],
        ..Document::default()
    }
}

fn set_page(orientation: Orientation) -> EditOp {
    EditOp::SetPage { orientation }
}

#[test]
fn regression_default_is_portrait_and_set_page_inverse_restores() -> TestResult {
    let mut d = doc();
    assert_eq!(d.meta.orientation, Orientation::Portrait, "방향이 없으면 세로");
    let inverse = apply_op(&mut d, set_page(Orientation::Landscape))?;
    assert_eq!(d.meta.orientation, Orientation::Landscape);
    assert_eq!(inverse, set_page(Orientation::Portrait));
    assert_eq!(apply_op(&mut d, inverse)?, set_page(Orientation::Landscape), "역의 역은 처음 op");
    assert_eq!(d.meta.orientation, Orientation::Portrait);
    Ok(())
}

#[test]
fn edge_same_orientation_is_a_no_change_op_with_itself_as_inverse() -> TestResult {
    let mut d = doc();
    assert_eq!(apply_op(&mut d, set_page(Orientation::Portrait))?, set_page(Orientation::Portrait));
    assert_eq!(d, doc());
    Ok(())
}

#[test]
fn regression_set_page_keeps_results_and_undoes_through_the_engine() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc());
    engine.recompute_all(&(), &units);
    let results = engine.results().regions.clone();
    engine.apply(set_page(Orientation::Landscape), &(), &units)?;
    assert_eq!(&engine.results().regions, &results, "용지 방향은 계산 결과를 바꾸지 않는다");
    assert_eq!(engine.document().meta.orientation, Orientation::Landscape);
    assert!(engine.can_undo());
    assert_eq!(engine.undo(&(), &units), Some(set_page(Orientation::Portrait)));
    assert_eq!(engine.document().meta.orientation, Orientation::Portrait);
    assert_eq!(engine.redo(&(), &units), Some(set_page(Orientation::Landscape)));
    assert_eq!(engine.document().meta.orientation, Orientation::Landscape);
    Ok(())
}

#[test]
fn golden_a4_page_mm_swaps_for_landscape() {
    // ISO 216 A4 = 210 × 297 mm.
    assert_eq!(Orientation::Portrait.a4_mm(), (210.0, 297.0));
    assert_eq!(Orientation::Landscape.a4_mm(), (297.0, 210.0));
    assert_eq!(Orientation::from_name("landscape"), Some(Orientation::Landscape));
    assert_eq!(Orientation::from_name("Landscape"), None, "이름은 소문자 정확 일치");
    assert_eq!(Orientation::Landscape.name(), "landscape");
}
