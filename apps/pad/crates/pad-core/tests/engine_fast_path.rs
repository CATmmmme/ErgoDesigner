//! 한 영역 source 편집의 지문 재사용(engine.rs `recompute` 의 stable 경로) 시험: 결과·진단이 늘 전체 평가와 같다.
//! 다른 영역의 지문이 그대로라는 가정이 깨지는 갈래(평가 순서가 뒤집힘·함수 정의 편집·진단 변화)를 하나씩 만든다.
use pad_core::{
    Document, EditOp, Engine, Region, RegionBody, Section, SectionKind, evaluate_document,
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

fn doc(sections: Vec<Section>) -> Document {
    Document {
        id: "doc".into(),
        sections,
        ..Document::default()
    }
}

fn section(id: &str, kind: SectionKind, regions: &[(&str, &str)]) -> Section {
    Section {
        id: id.into(),
        kind,
        regions: regions.iter().map(|(i, s)| math(i, s)).collect(),
        ..Section::default()
    }
}

fn set(region: &str, source: &str) -> EditOp {
    EditOp::SetSource {
        region: region.into(),
        source: source.into(),
    }
}

fn same_as_full(engine: &Engine, context: &str) {
    let full = evaluate_document(engine.document(), &(), &UnitTable::builtin());
    assert_eq!(engine.results().regions, full.regions, "{context}: regions");
    assert_eq!(
        engine.results().diagnostics,
        full.diagnostics,
        "{context}: diagnostics"
    );
}

fn started(document: Document) -> (Engine, UnitTable) {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(document);
    engine.recompute_all(&(), &units);
    (engine, units)
}

/// R 의 편집이 평가 순서를 뒤집어, R 과 데이터로 이어지지 않은 A 의 "ORIGIN 정의가 먼저 평가되는가"(지문의 early 표지)가 바뀐다.
/// A 의 source·변·진단은 그대로라 이 표지만 달라진다 — 편집 영역 지문만 새로 만들면 A 의 저장된 지문이 낡아
/// 다음 비교에서 틀린 재사용이 날 수 있다. 값은 O 를 거친 더티 전파로 맞으므로 이 시험은 debug 빌드의
/// 전체 지문 교차 검사(engine.rs)와 함께 지문 자체가 낡지 않았는지 지킨다.
#[test]
fn order_flip_by_edit_reevaluates_unrelated_implicit_reader() -> TestResult {
    let (mut engine, units) = started(doc(vec![section(
        "flow",
        SectionKind::Flow,
        &[
            ("o", "ORIGIN := 1 + 0 * r"),
            ("r", "r := 1"),
            ("a", "a := [10;20][1]"),
            ("z", "z := 2"),
        ],
    )]));
    same_as_full(&engine, "시작");
    let before = engine.results().regions["a"].clone();
    engine.apply(set("r", "r := z"), &(), &units)?;
    same_as_full(&engine, "r 가 z 를 읽음");
    assert_ne!(
        engine.results().regions["a"],
        before,
        "A 는 ORIGIN 이 아직 계산되지 않은 순서가 돼 값이 달라져야 한다"
    );
    engine.apply(set("r", "r := 1"), &(), &units)?;
    same_as_full(&engine, "되돌림");
    assert_eq!(engine.results().regions["a"], before);
    Ok(())
}

/// 함수 정의 편집은 그 함수를 부르는 영역의 암묵 읽기(본문의 자유변수)를 바꾼다.
#[test]
fn function_definition_edit_changes_callers_implicit_reads() -> TestResult {
    let (mut engine, units) = started(doc(vec![section(
        "flow",
        SectionKind::Flow,
        &[
            ("k", "k := 2"),
            ("m", "m := 5"),
            ("f", "f(x) := x + k"),
            ("g", "g := f(1)"),
            ("h", "h := g + 1"),
        ],
    )]));
    for (region, source) in [
        ("f", "f(x) := x * m"),
        ("m", "m := 7"),
        ("k", "k := 9"),
        ("f", "f(x) := x + k"),
        ("k", "k := 3"),
    ] {
        engine.apply(set(region, source), &(), &units)?;
        same_as_full(&engine, &format!("{region} := {source}"));
    }
    // 함수가 아닌 영역을 함수로, 함수를 값으로 바꾼다.
    engine.apply(set("m", "m(x) := x"), &(), &units)?;
    same_as_full(&engine, "값 → 함수");
    engine.apply(set("f", "f := 4"), &(), &units)?;
    same_as_full(&engine, "함수 → 값");
    Ok(())
}

/// 순환이 생기고 사라지는 편집: 진단과 그 영역의 오류 값이 바뀐다.
#[test]
fn cycle_through_source_edit_matches_full_evaluation() -> TestResult {
    let (mut engine, units) = started(doc(vec![section(
        "flow",
        SectionKind::Flow,
        &[
            ("a", "a := 1"),
            ("b", "b := a + 1"),
            ("c", "c := b + 1"),
            ("d", "d := c + 1"),
        ],
    )]));
    for (region, source) in [
        ("a", "a := c"),
        ("a", "a := 1"),
        ("b", "b := d"),
        ("b", "b := a + 1"),
        ("c", "c := c + 1"),
        ("c", "c := b + 1"),
    ] {
        engine.apply(set(region, source), &(), &units)?;
        same_as_full(&engine, &format!("{region} := {source}"));
    }
    Ok(())
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from((self.0 >> 33) % n as u64).unwrap_or(0)
    }
}

/// 함수·시스템 변수·단계 섹션·순환을 모두 품은 문서에서 source 편집만 무작위로 하고, undo·redo 까지 전체 평가와 맞춘다.
#[test]
fn random_source_edits_match_full_evaluation() -> TestResult {
    const IDS: [&str; 8] = ["o", "r", "z", "a", "f", "g", "s1", "s2"];
    const SOURCES: [&str; 16] = [
        "ORIGIN := 1 + 0 * r",
        "ORIGIN := 0",
        "r := 1",
        "r := z",
        "z := 2",
        "z := a",
        "a := [10;20][1]",
        "a := r + z",
        "f(x) := x + z",
        "f(x) := x * r",
        "g := f(a)",
        "g := f(2) + TOL",
        "s := 1",
        "s := s + a",
        "TOL := 0.5",
        "a := g",
    ];
    let units = UnitTable::builtin();
    for seed in 1..=30_u64 {
        let mut rng = Lcg(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut engine = Engine::new(doc(vec![Section {
            children: vec![section(
                "seq",
                SectionKind::Sequential,
                &[("s1", "s := 1"), ("s2", "s := s + 1")],
            )],
            ..section(
                "flow",
                SectionKind::Flow,
                &[
                    ("o", "ORIGIN := 1"),
                    ("r", "r := 1"),
                    ("z", "z := 2"),
                    ("a", "a := r + z"),
                    ("f", "f(x) := x + z"),
                    ("g", "g := f(a)"),
                ],
            )
        }]));
        engine.recompute_all(&(), &units);
        let original = engine.document().clone();
        let mut applied = 0;
        for step in 0..50 {
            let op = set(IDS[rng.next(IDS.len())], SOURCES[rng.next(SOURCES.len())]);
            if engine.apply(op, &(), &units).is_ok() {
                applied += 1;
                same_as_full(&engine, &format!("seed {seed} step {step}"));
            }
        }
        let mut undone = 0;
        while engine.undo(&(), &units).is_some() {
            undone += 1;
            same_as_full(&engine, &format!("seed {seed} undo {undone}"));
        }
        assert_eq!(undone, applied, "seed {seed}");
        assert_eq!(*engine.document(), original, "seed {seed}");
        while engine.redo(&(), &units).is_some() {
            same_as_full(&engine, &format!("seed {seed} redo"));
        }
    }
    Ok(())
}
