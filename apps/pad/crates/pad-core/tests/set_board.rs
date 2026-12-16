//! 프로젝트 보드 SetBoard(보드 설계서 2.6): 적용·정확한 역 op·엔진 되돌리기/다시 하기·계산 비간섭·거절·영역 op 와 한 묶음.
use pad_core::{Document, EditOp, Engine, MAX_BOARD_BYTES, Region, RegionBody, Section, SectionKind, apply_op};
use pad_units::UnitTable;
use std::error::Error;

type TestResult = Result<(), Box<dyn Error>>;

fn doc() -> Document {
    Document {
        id: "doc".into(),
        sections: vec![Section {
            id: "board".into(),
            kind: SectionKind::Flow,
            regions: vec![Region { id: "r1".into(), body: RegionBody::Math { source: "a := 2 m".into() }, ..Default::default() }],
            ..Section::default()
        }],
        ..Document::default()
    }
}

fn patch(text: &str) -> EditOp {
    EditOp::SetBoard { patch: text.into() }
}

const ADD: &str = r#"{"nodes":{"c1":{"id":"c1","type":"card","kind":"calc","x":40,"y":40,"width":300,"height":150,"regions":["r1"]}}}"#;

#[test]
fn set_board_creates_the_board_and_the_inverse_removes_it_byte_exactly() -> TestResult {
    let mut d = doc();
    let inverse = apply_op(&mut d, patch(ADD))?;
    assert!(d.board.starts_with(r#"{"#) && d.board.contains(r#""c1""#) && d.board.contains(r#""v":1"#), "{}", d.board);
    // 빈 보드에서 시작한 편집의 역은 '보드 없음'으로 통째 되돌린다.
    assert_eq!(inverse, patch(r#"{"whole":null}"#));
    apply_op(&mut d, inverse)?;
    assert_eq!(d, doc());
    Ok(())
}

#[test]
fn incremental_patch_inverse_restores_the_exact_text_and_removal_uses_whole() -> TestResult {
    let mut d = doc();
    apply_op(&mut d, patch(ADD))?;
    let before = d.board.clone();
    // 옮기기(같은 id 통째 교체) + 새 카드 하나: 역은 바뀐 것의 옛 값.
    let inverse = apply_op(&mut d, patch(r#"{"nodes":{"c1":{"id":"c1","type":"card","kind":"calc","x":99,"y":40,"width":300,"height":150,"regions":["r1"]},"c2":{"id":"c2","type":"card","kind":"memo","x":0,"y":0,"width":10,"height":10,"regions":[]}}}"#))?;
    assert!(d.board.contains(r#""x":99"#) && d.board.contains(r#""c2""#));
    apply_op(&mut d, inverse)?;
    assert_eq!(d.board, before, "되돌리면 원문이 바이트까지 같다");
    // 지우기: 자리를 되살려야 해서 역은 통째 교체.
    let after_add = d.board.clone();
    let inverse = apply_op(&mut d, patch(r#"{"nodes":{"c1":null}}"#))?;
    assert!(!d.board.contains(r#""c1""#));
    assert!(matches!(&inverse, EditOp::SetBoard { patch } if patch.contains("whole")), "{inverse:?}");
    apply_op(&mut d, inverse)?;
    assert_eq!(d.board, after_add);
    Ok(())
}

#[test]
fn engine_undo_redo_restores_and_never_recomputes() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc());
    engine.recompute_all(&(), &units);
    let results = engine.results().regions.clone();
    engine.apply(patch(ADD), &(), &units)?;
    assert_eq!(&engine.results().regions, &results, "보드는 계산 결과를 바꾸지 않는다");
    assert!(engine.document().board.contains("c1"));
    assert!(engine.undo(&(), &units).is_some());
    assert_eq!(engine.document().board, "");
    assert!(engine.redo(&(), &units).is_some());
    assert!(engine.document().board.contains("c1"));
    Ok(())
}

#[test]
fn bad_patches_are_refused_without_changing_the_document() -> TestResult {
    let mut d = doc();
    apply_op(&mut d, patch(ADD))?;
    let kept = d.clone();
    let big = format!(r#"{{"nodes":{{"c9":{{"id":"c9","t":"{}"}}}}}}"#, "x".repeat(MAX_BOARD_BYTES));
    for (bad, why) in [
        ("{", "깨진 JSON"),
        ("[]", "배열"),
        (r#"{"zzz":1}"#, "모르는 키"),
        (r#"{"nodes":[]}"#, "nodes 가 배열"),
        (r#"{"nodes":{"c1":{"id":"c2"}}}"#, "키와 다른 id"),
        (r#"{"nodes":{"c1":3}}"#, "객체도 null 도 아님"),
        (r#"{"whole":{"nodes":[{"id":"a"},{"id":"a"}]}}"#, "겹친 id"),
        (r#"{"whole":{},"nodes":{}}"#, "whole 과 다른 키"),
        (big.as_str(), "상한 초과"),
    ] {
        assert!(apply_op(&mut d, patch(bad)).is_err(), "{why} 는 거절");
        assert_eq!(d, kept, "{why}: 거절 뒤 문서 불변");
    }
    Ok(())
}

#[test]
fn board_edit_in_a_batch_with_region_ops_undoes_together() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc());
    engine.recompute_all(&(), &units);
    let region = Region { id: "r2".into(), body: RegionBody::Math { source: "b := 3 m".into() }, ..Default::default() };
    let add = EditOp::Batch {
        ops: vec![
            EditOp::InsertRegion { section: "board".into(), after: Some("r1".into()), region },
            patch(r#"{"nodes":{"c2":{"id":"c2","type":"card","kind":"calc","regions":["r2"]}}}"#),
        ],
    };
    engine.apply(add, &(), &units)?;
    assert!(engine.document().board.contains("c2") && engine.document().sections[0].regions.len() == 2);
    // 한 번에 되돌아온다.
    assert!(engine.undo(&(), &units).is_some());
    assert_eq!(engine.document().board, "");
    assert_eq!(engine.document().sections[0].regions.len(), 1);
    Ok(())
}
