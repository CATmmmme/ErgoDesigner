//! B2 시험: 편집 op·역 op·undo/redo, 증분 재계산 == 전체 평가.
use pad_core::{
    Document, EditError, EditOp, Engine, Region, RegionBody, Section, SectionKind, Value, apply_op,
    evaluate_document,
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

fn section(
    id: &str,
    kind: SectionKind,
    regions: &[(&str, &str)],
    children: Vec<Section>,
) -> Section {
    Section {
        id: id.into(),
        kind,
        regions: regions.iter().map(|(i, s)| math(i, s)).collect(),
        children,
        ..Section::default()
    }
}

fn sample() -> Document {
    Document {
        id: "doc".into(),
        sections: vec![section(
            "flow",
            SectionKind::Flow,
            &[("a", "a := 2"), ("b", "b := a*3"), ("c", "c := b+1")],
            vec![
                section("sub", SectionKind::Flow, &[("d", "d := c*2")], vec![]),
                // 단계 섹션은 부모(flow)의 a 를 읽는다.
                section(
                    "seq",
                    SectionKind::Sequential,
                    &[("s1", "s := 1"), ("s2", "s := s+1"), ("s3", "s + a =")],
                    vec![],
                ),
            ],
        )],
        ..Document::default()
    }
}

fn insert(section: &str, after: Option<&str>, id: &str, source: &str) -> EditOp {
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

fn delete(region: &str) -> EditOp {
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

/// 증분 결과 == 같은 문서의 전체 평가(regions·diagnostics).
fn same_as_full(engine: &Engine, context: &str) {
    let full = evaluate_document(engine.document(), &(), &UnitTable::builtin());
    let results = engine.results();
    assert_eq!(results.regions, full.regions, "{context}: regions");
    assert_eq!(
        results.diagnostics, full.diagnostics,
        "{context}: diagnostics"
    );
}

fn engine() -> (Engine, UnitTable) {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(sample());
    engine.recompute_all(&(), &units);
    (engine, units)
}

#[test]
fn every_op_is_reverted_by_its_inverse() -> TestResult {
    let ops = [
        set("b", "b := a*10"),
        insert("flow", None, "n", "n := 1"),
        insert("flow", Some("b"), "n", "n := a+1"),
        insert("sub", Some("d"), "n", "n := d"),
        delete("a"),
        delete("d"),
        delete("s3"),
        mv("a", "flow", Some("c")),
        mv("b", "sub", None),
        mv("s2", "flow", Some("a")),
        mv("c", "seq", Some("s1")),
        mv("s1", "seq", Some("s3")),
        mv("d", "flow", None),
    ];
    for op in ops {
        let mut doc = sample();
        let inverse = apply_op(&mut doc, op.clone())?;
        assert_ne!(doc, sample(), "{op:?} 가 문서를 바꾸지 않음");
        let again = apply_op(&mut doc, inverse)?;
        assert_eq!(doc, sample(), "{op:?} 역 op 로 복원 실패");
        // 역의 역은 원래 op 와 같은 결과를 낸다(redo 근거).
        apply_op(&mut doc, again)?;
        let mut direct = sample();
        apply_op(&mut direct, op)?;
        assert_eq!(doc, direct);
    }
    Ok(())
}

#[test]
fn failed_ops_leave_the_document_untouched() {
    let cases = [
        (set("zz", "1"), EditError::RegionNotFound("zz".into())),
        (
            insert("flow", None, "a", "1"),
            EditError::DuplicateRegionId("a".into()),
        ),
        (
            insert("nope", None, "n", "1"),
            EditError::SectionNotFound("nope".into()),
        ),
        (
            insert("flow", Some("s1"), "n", "1"),
            EditError::RegionNotFound("s1".into()),
        ),
        (delete("zz"), EditError::RegionNotFound("zz".into())),
        (
            mv("a", "nope", None),
            EditError::SectionNotFound("nope".into()),
        ),
        (
            mv("zz", "flow", None),
            EditError::RegionNotFound("zz".into()),
        ),
        (
            mv("a", "flow", Some("a")),
            EditError::RegionNotFound("a".into()),
        ),
        (
            mv("a", "seq", Some("c")),
            EditError::RegionNotFound("c".into()),
        ),
    ];
    for (op, expected) in cases {
        let mut doc = sample();
        assert_eq!(apply_op(&mut doc, op.clone()), Err(expected), "{op:?}");
        assert_eq!(doc, sample(), "{op:?} 가 오류인데 문서를 바꿈");
    }
    let mut doc = sample();
    doc.sections[0].regions.push(Region {
        id: "t".into(),
        calc_on: true, show_steps: false,
        body: RegionBody::Text(String::new()),
        extra: String::new(), ..Default::default()
    });
    let before = doc.clone();
    assert_eq!(
        apply_op(&mut doc, set("t", "1")),
        Err(EditError::NotMath("t".into()))
    );
    assert_eq!(doc, before);
}

#[test]
fn insert_and_move_positions_are_after_semantics() -> TestResult {
    let mut doc = sample();
    apply_op(&mut doc, insert("flow", None, "n", "n := 0"))?;
    apply_op(&mut doc, insert("flow", Some("b"), "m", "m := 0"))?;
    apply_op(&mut doc, mv("a", "flow", Some("c")))?;
    let ids: Vec<_> = doc.sections[0]
        .regions
        .iter()
        .map(|r| r.id.as_str())
        .collect();
    assert_eq!(ids, ["n", "b", "m", "c", "a"]);
    Ok(())
}

#[test]
fn upstream_edit_propagates_downstream_only() -> TestResult {
    let (mut engine, units) = engine();
    let total = engine.results().regions.len();
    let results = engine.apply(set("a", "a := 5"), &(), &units)?;
    assert_eq!(results.regions["d"].value, Value::number(32.0));
    same_as_full(&engine, "a 수정");
    // a 와 그 하류(b, c, d, s3)만 다시 평가: s1·s2 는 재사용.
    assert!(
        engine.last_dirty() < total,
        "{} / {total}",
        engine.last_dirty()
    );
    assert_eq!(engine.last_dirty(), 5);
    Ok(())
}

#[test]
fn unrelated_edit_reevaluates_only_itself() -> TestResult {
    let (mut engine, units) = engine();
    engine.apply(insert("flow", None, "z", "z := 9"), &(), &units)?;
    assert_eq!(engine.last_dirty(), 1);
    engine.apply(set("z", "z := 10"), &(), &units)?;
    assert_eq!(engine.last_dirty(), 1);
    same_as_full(&engine, "독립 영역");
    Ok(())
}

#[test]
fn deleting_a_definition_makes_downstream_undefined() -> TestResult {
    let (mut engine, units) = engine();
    let results = engine.apply(delete("b"), &(), &units)?;
    assert!(matches!(&results.regions["c"].value, Value::Error { .. }));
    same_as_full(&engine, "정의 삭제");
    assert!(engine.undo(&(), &units).is_some());
    same_as_full(&engine, "삭제 undo");
    assert_eq!(engine.results().regions["d"].value, Value::number(14.0));
    Ok(())
}

#[test]
fn moving_in_sequential_section_changes_visible_range() -> TestResult {
    let (mut engine, units) = engine();
    // s3 의 s 는 s2 까지 본다 = 2 + a(2) = 4. s1 을 맨 끝으로 옮기면 모든 s 가 달라진다.
    assert_eq!(engine.results().regions["s3"].value, Value::number(4.0));
    engine.apply(mv("s1", "seq", Some("s3")), &(), &units)?;
    same_as_full(&engine, "단계 섹션 이동");
    engine.apply(mv("s1", "flow", None), &(), &units)?;
    same_as_full(&engine, "섹션 밖 이동");
    Ok(())
}

#[test]
fn cycle_appears_and_disappears() -> TestResult {
    let (mut engine, units) = engine();
    let results = engine.apply(set("a", "a := c"), &(), &units)?;
    assert!(!results.diagnostics.is_empty());
    same_as_full(&engine, "순환 생김");
    let results = engine.apply(set("a", "a := 2"), &(), &units)?;
    assert!(results.diagnostics.is_empty());
    same_as_full(&engine, "순환 사라짐");
    // 중복 정의도 생겼다 사라진다.
    let results = engine.apply(insert("flow", None, "dup", "a := 7"), &(), &units)?;
    assert!(!results.diagnostics.is_empty());
    same_as_full(&engine, "중복 생김");
    engine.apply(delete("dup"), &(), &units)?;
    same_as_full(&engine, "중복 사라짐");
    Ok(())
}

/// 고정 시드 선형 합동 난수. 의존성 없이 재현 가능한 편집 열을 만든다.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from((self.0 >> 33) % n.max(1) as u64).unwrap_or(0)
    }
}

fn layout(sections: &[Section], out: &mut Vec<(String, Vec<String>)>) {
    for s in sections {
        out.push((
            s.id.clone(),
            s.regions.iter().map(|r| r.id.clone()).collect(),
        ));
        layout(&s.children, out);
    }
}

const SOURCES: [&str; 9] = [
    "x0 := 1",
    "x1 := x0+1",
    "x2 := x1*2",
    "x3 := x2+x0",
    "x0 := x3",
    "x1 := 4",
    "x0 + x1 =",
    "x2 =",
    "x4 := x3-x1",
];

fn random_op(rng: &mut Lcg, doc: &Document, counter: &mut usize) -> EditOp {
    let mut sections = Vec::new();
    layout(&doc.sections, &mut sections);
    let all: Vec<&String> = sections.iter().flat_map(|(_, r)| r).collect();
    let pick_after = |rng: &mut Lcg, section: usize, skip: Option<&str>| {
        let ids: Vec<_> = sections[section]
            .1
            .iter()
            .filter(|i| Some(i.as_str()) != skip)
            .collect();
        let k = rng.next(ids.len() + 1);
        k.checked_sub(1)
            .and_then(|k| ids.get(k))
            .map(|s| (*s).clone())
    };
    let source = SOURCES[rng.next(SOURCES.len())];
    match rng.next(4) {
        0 if !all.is_empty() => set(all[rng.next(all.len())], source),
        1 if !all.is_empty() => delete(all[rng.next(all.len())]),
        2 if !all.is_empty() => {
            let region = all[rng.next(all.len())].clone();
            let target = rng.next(sections.len());
            let after = pick_after(rng, target, Some(&region));
            EditOp::MoveRegion {
                region,
                to_section: sections[target].0.clone(),
                after,
            }
        }
        _ => {
            *counter += 1;
            let target = rng.next(sections.len());
            let after = pick_after(rng, target, None);
            EditOp::InsertRegion {
                section: sections[target].0.clone(),
                after,
                region: math(&format!("n{counter}"), source),
            }
        }
    }
}

#[test]
fn twenty_mixed_ops_undo_to_original_and_redo_to_edited() -> TestResult {
    let (mut engine, units) = engine();
    let original = engine.document().clone();
    let ops = [
        insert("flow", Some("a"), "p", "p := a+1"),
        set("b", "b := p*3"),
        mv("c", "sub", None),
        insert("seq", None, "q", "q := 5"),
        delete("s2"),
        set("s3", "s + q ="),
        mv("p", "seq", Some("q")),
        insert("sub", None, "r", "r := c+d"),
        set("a", "a := r"),
        set("a", "a := 3"),
        delete("q"),
        mv("d", "flow", Some("a")),
        insert("flow", None, "u", "u := 1"),
        set("u", "u := u+1"),
        set("u", "u := 2"),
        mv("s1", "sub", Some("r")),
        delete("r"),
        insert("sub", None, "r", "r := b"),
        set("c", "c := r+d"),
        mv("c", "flow", None),
    ];
    for (n, op) in ops.into_iter().enumerate() {
        engine.apply(op, &(), &units)?;
        same_as_full(&engine, &format!("op {n}"));
    }
    let edited = engine.document().clone();
    let mut steps = 0;
    while engine.undo(&(), &units).is_some() {
        steps += 1;
        same_as_full(&engine, &format!("undo {steps}"));
    }
    assert_eq!(steps, 20);
    assert_eq!(*engine.document(), original);
    let mut redone = 0;
    while engine.redo(&(), &units).is_some() {
        redone += 1;
        same_as_full(&engine, &format!("redo {redone}"));
    }
    assert_eq!(redone, 20);
    assert_eq!(*engine.document(), edited);
    Ok(())
}

#[test]
fn apply_clears_redo_and_empty_stacks_return_false() -> TestResult {
    let (mut engine, units) = engine();
    assert!(engine.undo(&(), &units).is_none());
    assert!(engine.redo(&(), &units).is_none());
    engine.apply(set("a", "a := 9"), &(), &units)?;
    assert!(engine.undo(&(), &units).is_some());
    assert!(engine.can_redo());
    engine.apply(set("a", "a := 8"), &(), &units)?;
    assert!(!engine.can_redo());
    assert!(engine.apply(delete("zz"), &(), &units).is_err());
    assert!(engine.can_undo());
    Ok(())
}

#[test]
fn first_apply_without_recompute_all_is_full_evaluation() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(sample());
    engine.apply(set("a", "a := 4"), &(), &units)?;
    same_as_full(&engine, "평가 전 apply");
    Ok(())
}

#[test]
fn random_edit_sequences_match_full_evaluation_through_undo_and_redo() -> TestResult {
    let units = UnitTable::builtin();
    for seed in 1..=12_u64 {
        let mut rng = Lcg(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut engine = Engine::new(sample());
        engine.recompute_all(&(), &units);
        let original = engine.document().clone();
        let mut counter = 0;
        let mut applied = 0;
        for step in 0..40 {
            let op = random_op(&mut rng, engine.document(), &mut counter);
            if engine.apply(op, &(), &units).is_ok() {
                applied += 1;
                same_as_full(&engine, &format!("seed {seed} step {step}"));
            }
        }
        let edited = engine.document().clone();
        let mut undone = 0;
        while engine.undo(&(), &units).is_some() {
            undone += 1;
            same_as_full(&engine, &format!("seed {seed} undo {undone}"));
        }
        assert!(applied > 15, "seed {seed}: 적용 {applied}건뿐");
        assert_eq!(undone, applied, "seed {seed}");
        assert_eq!(*engine.document(), original, "seed {seed}");
        while engine.redo(&(), &units).is_some() {
            same_as_full(&engine, &format!("seed {seed} redo"));
        }
        assert_eq!(*engine.document(), edited, "seed {seed}");
    }
    Ok(())
}

/// Codex #3: 비더티 값을 일괄로 미리 채우면 문서 순서상 뒤의 ORIGIN 을 더티 영역이 일찍 읽는다.
#[test]
fn dirty_region_does_not_see_later_ordered_clean_value() -> TestResult {
    let units = UnitTable::builtin();
    let doc = Document {
        id: "doc".into(),
        sections: vec![section(
            "flow",
            SectionKind::Flow,
            &[("y", "y:=[10;20][1]"), ("o", "ORIGIN:=1")],
            vec![],
        )],
        ..Document::default()
    };
    let mut engine = Engine::new(doc);
    engine.recompute_all(&(), &units);
    engine.apply(set("y", "y:=[30;40][1]"), &(), &units)?;
    same_as_full(&engine, "y 수정");
    engine.apply(set("o", "ORIGIN:=0"), &(), &units)?;
    same_as_full(&engine, "ORIGIN 수정");
    Ok(())
}

// undo/redo 가 실제 적용한 op 를 돌려준다(저널에 그대로 덧붙이는 용도): undo 는 역 op, redo 는 원래 op.
#[test]
fn regression_undo_redo_return_the_applied_op() -> TestResult {
    let (mut engine, units) = engine();
    let op = set("a", "a := 5");
    engine.apply(op.clone(), &(), &units)?;
    assert_eq!(engine.undo(&(), &units), Some(set("a", "a := 2")), "undo 는 이전 source 로 SetSource");
    assert_eq!(engine.redo(&(), &units), Some(op));
    assert_eq!(engine.redo(&(), &units), None, "할 것이 없으면 None");
    engine.undo(&(), &units);
    let mut empty = Engine::new(sample());
    assert_eq!(empty.undo(&(), &units), None);
    Ok(())
}

// revert_apply: 직전 apply 를 undo·redo 어디에도 남기지 않고 거둔다.
#[test]
fn regression_revert_apply_leaves_no_redo() -> TestResult {
    let (mut engine, units) = engine();
    let before = engine.document().clone();
    engine.apply(set("a", "a := 5"), &(), &units)?;
    assert!(engine.revert_apply(&(), &units));
    assert_eq!(engine.document(), &before);
    assert!(!engine.can_undo() && !engine.can_redo());
    same_as_full(&engine, "revert_apply");
    Ok(())
}
