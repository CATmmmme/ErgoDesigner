//! B2 독립 계약 시험(design-plan §1.3·§3.1·§3.2·8.6): op↔역 op 원자성, undo/redo 왕복,
//! 증분 == 전체 평가, 비더티 보존. 기대값은 계약에서 끌어내며 구현 시험(engine.rs)과 겹치지 않게 쓴다.
use pad_core::{
    DocDiagnostic, DocResults, Document, EditError, EditOp, Engine, Region, RegionBody, Section,
    SectionKind, apply_op, evaluate_document,
};
use pad_units::UnitTable;
use std::error::Error;

type TestResult = Result<(), Box<dyn Error>>;

fn math(id: &str, source: &str) -> Region {
    Region {
        id: id.into(),
        calc_on: true, show_steps: false,
        body: RegionBody::Math {
            source: source.into(),
        },
        extra: String::new(), ..Default::default()
    }
}

fn sec(id: &str, kind: SectionKind, regions: &[(&str, &str)], children: Vec<Section>) -> Section {
    Section {
        id: id.into(),
        kind,
        regions: regions.iter().map(|(i, s)| math(i, s)).collect(),
        children,
        ..Section::default()
    }
}

fn doc_of(sections: Vec<Section>) -> Document {
    Document {
        id: "doc".into(),
        sections,
        ..Document::default()
    }
}

/// flow{a,b,c, sub{d}, seq(단계){s1,s2,s3}}.
fn base() -> Document {
    doc_of(vec![sec(
        "flow",
        SectionKind::Flow,
        &[("a", "a := 2"), ("b", "b := a*3"), ("c", "c := b+1")],
        vec![
            sec("sub", SectionKind::Flow, &[("d", "d := c*2")], vec![]),
            sec(
                "seq",
                SectionKind::Sequential,
                &[("s1", "s := 1"), ("s2", "s := s+1"), ("s3", "s + a =")],
                vec![],
            ),
        ],
    )])
}

fn ins(section: &str, after: Option<&str>, id: &str, source: &str) -> EditOp {
    EditOp::InsertRegion {
        section: section.into(),
        after: after.map(Into::into),
        region: math(id, source),
    }
}

fn set(region: &str, source: &str) -> EditOp {
    EditOp::SetSource {
        region: region.into(),
        source: source.into(),
    }
}

fn del(region: &str) -> EditOp {
    EditOp::DeleteRegion {
        region: region.into(),
    }
}

fn mv(region: &str, to: &str, after: Option<&str>) -> EditOp {
    EditOp::MoveRegion {
        region: region.into(),
        to_section: to.into(),
        after: after.map(Into::into),
    }
}

fn started(doc: Document) -> Engine {
    let mut engine = Engine::new(doc);
    engine.recompute_all(&(), &UnitTable::builtin());
    engine
}

fn apply(engine: &mut Engine, op: EditOp) -> Result<(), EditError> {
    engine.apply(op, &(), &UnitTable::builtin()).map(|_| ())
}

fn full(doc: &Document) -> DocResults {
    evaluate_document(doc, &(), &UnitTable::builtin())
}

/// 최우선 계약: 증분 결과 == 같은 문서의 전체 평가.
fn same_as_full(engine: &Engine, context: &str) {
    let expected = full(engine.document());
    let actual = engine.results();
    assert_eq!(actual.regions, expected.regions, "{context}: regions");
    assert_eq!(
        actual.diagnostics, expected.diagnostics,
        "{context}: diagnostics"
    );
}

fn has_cycle(r: &DocResults) -> bool {
    r.diagnostics
        .iter()
        .any(|d| matches!(d, DocDiagnostic::Cycle { .. }))
}

fn has_duplicate(r: &DocResults) -> bool {
    r.diagnostics
        .iter()
        .any(|d| matches!(d, DocDiagnostic::DuplicateName { .. }))
}

fn has_ambiguous(r: &DocResults) -> bool {
    r.diagnostics
        .iter()
        .any(|d| matches!(d, DocDiagnostic::AmbiguousName { .. }))
}

// ---------------------------------------------------------------- 1. op ↔ 역 op

#[test]
fn set_source_inverse_is_set_source_with_old_text_and_restores_document() -> TestResult {
    let mut doc = base();
    let inverse = apply_op(&mut doc, set("b", "b := a*10"))?;
    assert_ne!(doc, base());
    assert_eq!(inverse, set("b", "b := a*3"));
    apply_op(&mut doc, inverse)?;
    assert_eq!(doc, base());
    Ok(())
}

#[test]
fn insert_inverse_is_delete_and_restores_document() -> TestResult {
    for (section, after) in [
        ("flow", None),
        ("flow", Some("b")),
        ("sub", Some("d")),
        ("seq", Some("s3")),
    ] {
        let mut doc = base();
        let inverse = apply_op(&mut doc, ins(section, after, "n", "n := 1"))?;
        assert_ne!(doc, base());
        assert_eq!(inverse, del("n"));
        apply_op(&mut doc, inverse)?;
        assert_eq!(doc, base(), "{section}/{after:?}");
    }
    Ok(())
}

#[test]
fn delete_inverse_reinserts_same_region_at_same_place() -> TestResult {
    for id in ["a", "b", "c", "d", "s1", "s2", "s3"] {
        let mut doc = base();
        let inverse = apply_op(&mut doc, del(id))?;
        assert_ne!(doc, base());
        assert!(matches!(inverse, EditOp::InsertRegion { .. }), "{id}");
        apply_op(&mut doc, inverse)?;
        assert_eq!(doc, base(), "{id}");
    }
    Ok(())
}

#[test]
fn move_inverse_moves_back_to_original_section_and_position() -> TestResult {
    let moves = [
        mv("a", "flow", Some("c")),
        mv("b", "sub", None),
        mv("c", "seq", Some("s1")),
        mv("d", "flow", None),
        mv("s2", "flow", Some("a")),
        mv("s1", "seq", Some("s3")),
        mv("a", "flow", Some("b")),
    ];
    for op in moves {
        let mut doc = base();
        let inverse = apply_op(&mut doc, op.clone())?;
        assert!(matches!(inverse, EditOp::MoveRegion { .. }), "{op:?}");
        apply_op(&mut doc, inverse)?;
        assert_eq!(doc, base(), "{op:?}");
    }
    Ok(())
}

#[test]
fn failing_ops_report_error_and_leave_document_untouched() {
    let mut text_doc = base();
    text_doc.sections[0].regions.push(Region {
        id: "t".into(),
        calc_on: true, show_steps: false,
        body: RegionBody::Text(String::new()),
        extra: String::new(), ..Default::default()
    });
    let cases: Vec<(EditOp, EditError)> = vec![
        (set("zz", "x"), EditError::RegionNotFound("zz".into())),
        (set("t", "x"), EditError::NotMath("t".into())),
        (
            ins("nope", None, "n", "n := 1"),
            EditError::SectionNotFound("nope".into()),
        ),
        (
            ins("flow", None, "a", "a := 9"),
            EditError::DuplicateRegionId("a".into()),
        ),
        (
            ins("sub", None, "s1", "s := 9"),
            EditError::DuplicateRegionId("s1".into()),
        ),
        (
            ins("flow", Some("ghost"), "n", "n := 1"),
            EditError::RegionNotFound("ghost".into()),
        ),
        (del("zz"), EditError::RegionNotFound("zz".into())),
        (
            mv("zz", "flow", None),
            EditError::RegionNotFound("zz".into()),
        ),
        (
            mv("a", "nope", None),
            EditError::SectionNotFound("nope".into()),
        ),
        (
            mv("a", "sub", Some("ghost")),
            EditError::RegionNotFound("ghost".into()),
        ),
    ];
    for (op, expected) in cases {
        let mut doc = text_doc.clone();
        let result = apply_op(&mut doc, op.clone());
        assert_eq!(result, Err(expected), "{op:?}");
        assert_eq!(doc, text_doc, "{op:?} 가 실패하며 문서를 바꿈");
    }
}

#[test]
fn engine_failed_op_changes_nothing_and_keeps_stacks() -> TestResult {
    let mut engine = started(base());
    apply(&mut engine, set("a", "a := 4"))?;
    let doc = engine.document().clone();
    let results = engine.results().clone();
    assert!(apply(&mut engine, del("zz")).is_err());
    assert_eq!(engine.document(), &doc);
    assert_eq!(engine.results().regions, results.regions);
    assert_eq!(engine.results().diagnostics, results.diagnostics);
    // 실패한 op 는 undo 기록을 만들지 않는다: undo 한 번이면 직전 성공 op 가 취소된다.
    assert!(engine.undo(&(), &UnitTable::builtin()).is_some());
    assert_eq!(engine.document(), &base());
    Ok(())
}

// ---------------------------------------------------------------- 2. 20 op undo/redo 왕복

fn twenty_ops() -> Vec<EditOp> {
    vec![
        set("a", "a := 5"),
        ins("flow", Some("c"), "e", "e := c+a"),
        mv("b", "sub", Some("d")),
        set("d", "d := b+1"),
        del("c"),
        ins("sub", None, "f", "f := a*b"),
        mv("e", "seq", Some("s1")),
        set("s2", "s := s*3"),
        del("s1"),
        ins("flow", None, "g", "g := 7"),
        mv("a", "flow", Some("g")),
        set("g", "g := a+1"),
        ins("seq", Some("s3"), "h", "h := s+g"),
        del("f"),
        mv("d", "flow", None),
        set("b", "b := d*2"),
        ins("sub", None, "k", "k := b"),
        mv("h", "sub", Some("k")),
        del("g"),
        set("a", "a := 9"),
    ]
}

#[test]
fn twenty_ops_undo_all_restores_original_and_redo_all_restores_edited() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = started(base());
    let mut snapshots = vec![engine.document().clone()];
    for (i, op) in twenty_ops().into_iter().enumerate() {
        apply(&mut engine, op)?;
        same_as_full(&engine, &format!("apply #{i}"));
        snapshots.push(engine.document().clone());
    }
    assert_eq!(snapshots.len(), 21);
    let edited = engine.document().clone();
    assert_ne!(edited, base());

    for step in (0..20).rev() {
        assert!(engine.undo(&(), &units).is_some(), "undo #{step}");
        assert_eq!(engine.document(), &snapshots[step], "undo → 스냅샷 {step}");
        same_as_full(&engine, &format!("undo #{step}"));
    }
    assert_eq!(engine.document(), &base());
    assert!(!engine.can_undo());
    assert!(engine.undo(&(), &units).is_none());

    for (step, snapshot) in snapshots.iter().enumerate().skip(1) {
        assert!(engine.redo(&(), &units).is_some(), "redo #{step}");
        assert_eq!(engine.document(), snapshot, "redo → 스냅샷 {step}");
        same_as_full(&engine, &format!("redo #{step}"));
    }
    assert_eq!(engine.document(), &edited);
    assert!(!engine.can_redo());
    assert!(engine.redo(&(), &units).is_none());
    Ok(())
}

#[test]
fn new_op_after_undo_clears_redo_stack() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = started(base());
    for op in twenty_ops().into_iter().take(6) {
        apply(&mut engine, op)?;
    }
    for _ in 0..3 {
        assert!(engine.undo(&(), &units).is_some());
    }
    assert!(engine.can_redo());
    apply(&mut engine, ins("flow", None, "zz", "zz := 1"))?;
    assert!(!engine.can_redo());
    let doc = engine.document().clone();
    assert!(engine.redo(&(), &units).is_none());
    assert_eq!(engine.document(), &doc);
    same_as_full(&engine, "after cleared redo");
    // 새 op 도 undo 가능하고 그 아래는 undo 3번 전 3 op 상태.
    assert!(engine.undo(&(), &units).is_some());
    assert!(
        !engine.document().sections[0]
            .regions
            .iter()
            .any(|r| r.id == "zz")
    );
    Ok(())
}

// ---------------------------------------------------------------- 3. 증분 == 전체

#[test]
fn incremental_upstream_value_change_propagates_two_levels_down() -> TestResult {
    let mut engine = started(base());
    let before = engine.results().regions.clone();
    apply(&mut engine, set("a", "a := 100"))?;
    same_as_full(&engine, "a→b→c→d");
    let after = &engine.results().regions;
    for id in ["a", "b", "c", "d", "s3"] {
        assert_ne!(before.get(id), after.get(id), "{id} 가 갱신돼야 함");
    }
    apply(&mut engine, set("b", "b := a/4"))?;
    same_as_full(&engine, "middle edit");
    Ok(())
}

#[test]
fn incremental_delete_definition_makes_downstream_undefined() -> TestResult {
    let mut engine = started(base());
    apply(&mut engine, del("b"))?;
    same_as_full(&engine, "delete b");
    let text = format!("{:?}", engine.results().regions.get("c"));
    assert!(text.contains("undefined"), "{text}");
    apply(&mut engine, del("a"))?;
    same_as_full(&engine, "delete a");
    Ok(())
}

#[test]
fn incremental_move_changes_name_scope_and_shadowing() -> TestResult {
    let doc = doc_of(vec![sec(
        "flow",
        SectionKind::Flow,
        &[("x", "x := 1"), ("y", "y := x+1")],
        vec![
            sec("in", SectionKind::Flow, &[("z", "z := x*2")], vec![]),
            sec("seq", SectionKind::Sequential, &[("q", "q := y")], vec![]),
        ],
    )]);
    let mut engine = started(doc);
    let before = engine.results().regions.clone();
    // 이름 범위 밖으로: y 는 x 를 못 보게 된다.
    apply(&mut engine, mv("x", "in", None))?;
    same_as_full(&engine, "x → in");
    assert_ne!(engine.results().regions.get("y"), before.get("y"));
    // 안쪽 섹션에 같은 이름 정의를 넣어 가림.
    apply(&mut engine, ins("in", None, "x2", "x := 50"))?;
    same_as_full(&engine, "shadow/dup in inner section");
    // 가림이 풀리게 이동.
    apply(&mut engine, mv("x2", "flow", Some("y")))?;
    same_as_full(&engine, "x2 → flow");
    apply(&mut engine, mv("x", "flow", None))?;
    same_as_full(&engine, "x → flow again");
    // 단계 섹션 내보냄: 안의 영역을 바깥으로 / 단계 섹션에 정의 이동.
    apply(&mut engine, mv("y", "seq", None))?;
    same_as_full(&engine, "y → seq");
    apply(&mut engine, mv("y", "flow", None))?;
    same_as_full(&engine, "y → flow");
    Ok(())
}

#[test]
fn incremental_sequential_section_export_changes_when_region_order_moves() -> TestResult {
    let doc = doc_of(vec![sec(
        "flow",
        SectionKind::Flow,
        &[("r", "r := w+1")],
        vec![sec(
            "seq",
            SectionKind::Sequential,
            &[("w1", "w := 1"), ("w2", "w := w+1"), ("w3", "w := w*10")],
            vec![],
        )],
    )]);
    let mut engine = started(doc);
    let before = engine.results().regions.get("r").cloned();
    apply(&mut engine, mv("w3", "seq", Some("w1")))?;
    same_as_full(&engine, "reorder steps");
    assert_ne!(engine.results().regions.get("r"), before.as_ref());
    apply(&mut engine, del("w2"))?;
    same_as_full(&engine, "delete last step");
    Ok(())
}

#[test]
fn incremental_cycle_appears_then_disappears() -> TestResult {
    let doc = doc_of(vec![sec(
        "flow",
        SectionKind::Flow,
        &[
            ("p", "p := 1"),
            ("q", "q := p+1"),
            ("r", "r := q+1"),
            ("u", "u := 5"),
        ],
        vec![],
    )]);
    let mut engine = started(doc);
    assert!(!has_cycle(engine.results()));
    apply(&mut engine, set("p", "p := r+1"))?;
    same_as_full(&engine, "cycle appears");
    assert!(has_cycle(engine.results()));
    apply(&mut engine, set("p", "p := 1"))?;
    same_as_full(&engine, "cycle gone");
    assert!(!has_cycle(engine.results()));
    apply(&mut engine, set("q", "q := r"))?;
    same_as_full(&engine, "cycle q<->r");
    assert!(has_cycle(engine.results()));
    apply(&mut engine, del("r"))?;
    same_as_full(&engine, "cycle broken by delete");
    assert!(!has_cycle(engine.results()));
    // undo/redo 로도 등장·소멸.
    let units = UnitTable::builtin();
    assert!(engine.undo(&(), &units).is_some());
    same_as_full(&engine, "undo → cycle back");
    assert!(has_cycle(engine.results()));
    assert!(engine.redo(&(), &units).is_some());
    same_as_full(&engine, "redo → cycle gone");
    Ok(())
}

fn sibling_doc() -> Document {
    doc_of(vec![sec(
        "flow",
        SectionKind::Flow,
        &[("y", "y := x+1")],
        vec![
            sec("sa", SectionKind::Sequential, &[("xa", "x := 1")], vec![]),
            sec("sb", SectionKind::Sequential, &[("w", "w := 2")], vec![]),
        ],
    )])
}

#[test]
fn incremental_sibling_sequential_export_ambiguity_appears_then_disappears() -> TestResult {
    let mut engine = started(sibling_doc());
    assert!(!has_ambiguous(engine.results()));
    apply(&mut engine, ins("sb", None, "xb", "x := 2"))?;
    same_as_full(&engine, "ambiguity appears");
    assert!(has_ambiguous(engine.results()));
    apply(&mut engine, del("xb"))?;
    same_as_full(&engine, "ambiguity gone by delete");
    assert!(!has_ambiguous(engine.results()));
    apply(&mut engine, ins("sb", None, "xb", "x := 2"))?;
    assert!(has_ambiguous(engine.results()));
    apply(&mut engine, set("xb", "v := 2"))?;
    same_as_full(&engine, "ambiguity gone by rename");
    assert!(!has_ambiguous(engine.results()));
    apply(&mut engine, set("xb", "x := 3"))?;
    assert!(has_ambiguous(engine.results()));
    apply(&mut engine, mv("xb", "flow", None))?;
    same_as_full(&engine, "ambiguity gone by move");
    Ok(())
}

#[test]
fn incremental_duplicate_name_appears_then_disappears() -> TestResult {
    let mut engine = started(doc_of(vec![sec(
        "flow",
        SectionKind::Flow,
        &[("a", "a := 1"), ("b", "b := a+1"), ("c", "c := b*2")],
        vec![],
    )]));
    assert!(!has_duplicate(engine.results()));
    apply(&mut engine, ins("flow", Some("a"), "a2", "a := 2"))?;
    same_as_full(&engine, "duplicate appears");
    assert!(has_duplicate(engine.results()));
    apply(&mut engine, del("a2"))?;
    same_as_full(&engine, "duplicate gone by delete");
    assert!(!has_duplicate(engine.results()));
    apply(&mut engine, ins("flow", None, "a3", "b := 0"))?;
    assert!(has_duplicate(engine.results()));
    apply(&mut engine, set("a3", "bb := 0"))?;
    same_as_full(&engine, "duplicate gone by rename");
    assert!(!has_duplicate(engine.results()));
    Ok(())
}

// ---------------------------------------------------------------- 3'. 암묵 의존(적대적)

/// ORIGIN 은 인덱스 연산이 이름 읽기로 암묵 참조한다(eval.rs Task::Index). 사용 영역의 deps 에 안 잡힐 수 있다.
#[test]
fn incremental_upstream_origin_change_reaches_index_reader() -> TestResult {
    let doc = doc_of(vec![sec(
        "flow",
        SectionKind::Flow,
        &[
            ("o", "ORIGIN := 0"),
            ("m", "m := identity(3)"),
            ("x", "x := m[0,1]"),
        ],
        vec![],
    )]);
    let mut engine = started(doc);
    let before = engine.results().regions.get("x").cloned();
    apply(&mut engine, set("o", "ORIGIN := 1"))?;
    same_as_full(&engine, "ORIGIN 0 → 1");
    assert_ne!(
        engine.results().regions.get("x"),
        before.as_ref(),
        "시험 전제: ORIGIN 변경이 x 값을 바꿔야 함"
    );
    apply(&mut engine, del("o"))?;
    same_as_full(&engine, "ORIGIN 삭제 → 기본 0");
    assert!(engine.undo(&(), &UnitTable::builtin()).is_some());
    same_as_full(&engine, "undo ORIGIN 삭제");
    Ok(())
}

/// 사용자 함수 본문의 자유변수 k 는 호출 영역이 아니라 정의 영역이 참조한다. 상류 k 가 바뀌면 호출 결과도 바뀐다.
#[test]
fn incremental_upstream_change_reaches_user_function_free_variable_caller() -> TestResult {
    let doc = doc_of(vec![sec(
        "flow",
        SectionKind::Flow,
        &[("k", "k := 1"), ("f", "f(x) := x+k"), ("g", "g := f(2)")],
        vec![sec("in", SectionKind::Flow, &[("h", "h := f(10)")], vec![])],
    )]);
    let mut engine = started(doc);
    let before = engine.results().regions.clone();
    apply(&mut engine, set("k", "k := 100"))?;
    same_as_full(&engine, "k 변경");
    assert_ne!(engine.results().regions.get("g"), before.get("g"));
    assert_ne!(engine.results().regions.get("h"), before.get("h"));
    apply(&mut engine, mv("k", "in", None))?;
    same_as_full(&engine, "k 이동으로 f 의 자유변수 범위 이탈");
    apply(&mut engine, del("k"))?;
    same_as_full(&engine, "k 삭제");
    Ok(())
}

// ---------------------------------------------------------------- 4. 편집·undo·redo 섞기

#[test]
fn mixed_edit_undo_redo_sequence_always_matches_full_evaluation() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = started(base());
    let ops = twenty_ops();
    for (i, op) in ops.iter().take(10).enumerate() {
        apply(&mut engine, op.clone())?;
        same_as_full(&engine, &format!("apply #{i}"));
    }
    for i in 0..4 {
        assert!(engine.undo(&(), &units).is_some());
        same_as_full(&engine, &format!("undo {i}"));
    }
    for i in 0..2 {
        assert!(engine.redo(&(), &units).is_some());
        same_as_full(&engine, &format!("redo {i}"));
    }
    apply(&mut engine, ins("flow", None, "extra", "extra := a+b"))?;
    same_as_full(&engine, "new op after redo");
    apply(&mut engine, set("extra", "extra := extra+1"))?;
    same_as_full(&engine, "self-cycle");
    assert!(has_cycle(engine.results()));
    while engine.can_undo() {
        assert!(engine.undo(&(), &units).is_some());
        same_as_full(&engine, "undo to bottom");
    }
    assert_eq!(engine.document(), &base());
    while engine.can_redo() {
        assert!(engine.redo(&(), &units).is_some());
        same_as_full(&engine, "redo to top");
    }
    Ok(())
}

// ---------------------------------------------------------------- 5. 비더티 보존

#[test]
fn unrelated_regions_keep_their_evaluations_exactly() -> TestResult {
    let doc = doc_of(vec![sec(
        "flow",
        SectionKind::Flow,
        &[
            ("a", "a := 2"),
            ("b", "b := a*3"),
            ("p", "p := 7"),
            ("q", "q := p*p"),
            ("r", "r := q+1"),
            ("t", "t := 3 m"),
            ("u", "u := t*2"),
        ],
        vec![],
    )]);
    let mut engine = started(doc);
    let before = engine.results().regions.clone();
    apply(&mut engine, set("a", "a := 20"))?;
    same_as_full(&engine, "a 수정");
    let after = engine.results().regions.clone();
    for id in ["p", "q", "r", "t", "u"] {
        assert_eq!(
            before.get(id),
            after.get(id),
            "{id} 는 무관해 그대로여야 함"
        );
    }
    assert_ne!(before.get("b"), after.get("b"));
    // 무관한 영역 삽입도 기존 결과를 보존한다.
    apply(&mut engine, ins("flow", None, "zz", "zz := 123"))?;
    same_as_full(&engine, "무관 삽입");
    for id in ["p", "q", "r", "t", "u", "b"] {
        assert_eq!(engine.results().regions.get(id), after.get(id), "{id}");
    }
    Ok(())
}
