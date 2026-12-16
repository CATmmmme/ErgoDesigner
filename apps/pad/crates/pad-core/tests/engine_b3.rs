//! B3 검증 시험(design-plan §3.1·§3.2): 병렬==순차==전체 차등, 구조적 무효화, 암묵 읽기 무효화.
use pad_core::{
    DocResults, Document, EditOp, Engine, Environment, Region, RegionBody, Section, SectionKind,
    Value, evaluate_document,
};
use pad_parse::Name;
use pad_units::UnitTable;
use std::cell::Cell;
use std::error::Error;

type TestResult = Result<(), Box<dyn Error>>;

/// 병렬 경로를 켜는 환경(Sync).
struct SyncEnv;
impl Environment for SyncEnv {
    fn parallel_environment(&self) -> Option<&(dyn Environment + Sync)> {
        Some(self)
    }
    fn lookup(&self, _: &Name) -> Option<Value> {
        None
    }
}

/// Cell 때문에 !Sync, parallel_environment 기본 None → 순차 경로.
struct SeqEnv(#[allow(dead_code)] Cell<u8>);
impl Environment for SeqEnv {
    fn lookup(&self, _: &Name) -> Option<Value> {
        None
    }
}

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

fn flow_doc(regions: &[(&str, &str)]) -> Document {
    Document {
        id: "doc".into(),
        sections: vec![Section {
            id: "flow".into(),
            kind: SectionKind::Flow,
            regions: regions.iter().map(|(i, s)| math(i, s)).collect(),
            ..Section::default()
        }],
        ..Document::default()
    }
}

fn set(region: &str, source: &str) -> EditOp {
    EditOp::SetSource {
        region: region.into(),
        source: source.into(),
    }
}

fn full(doc: &Document) -> DocResults {
    evaluate_document(doc, &(), &UnitTable::builtin())
}

fn same(a: &DocResults, b: &DocResults, ctx: &str) {
    assert_eq!(a.regions, b.regions, "{ctx}: regions");
    assert_eq!(a.diagnostics, b.diagnostics, "{ctx}: diagnostics");
}

fn started(doc: Document) -> Engine {
    let mut e = Engine::new(doc);
    e.recompute_all(&SyncEnv, &UnitTable::builtin());
    e
}

fn apply(e: &mut Engine, op: EditOp) -> TestResult {
    e.apply(op, &SyncEnv, &UnitTable::builtin())?;
    Ok(())
}

// ------------------------------------------------------------ 랜덤 차등

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

const VARS: [&str; 5] = ["a", "b", "c", "d", "e"];

fn random_source(r: &mut Rng) -> String {
    let v = VARS[r.below(5)];
    let w = VARS[r.below(5)];
    let n = r.below(4);
    match r.below(12) {
        0 => format!("{v} := {n}"),
        1 | 2 => format!("{v} := {w} + {n}"),
        3 => format!("{v} := {w} * 2"),
        4 => format!("ORIGIN := {}", r.below(2)),
        5 => "f(x) := x + k".into(),
        6 => "f(x) := x * k".into(),
        7 => format!("k := {n}"),
        8 => format!("{v} := f({w})"),
        9 => "m := identity(3)".into(),
        10 => format!("{v} := m[{},{}]", r.below(3), r.below(3)),
        _ => format!("{v} := {w} + {n} m"),
    }
}

fn region_ids(sections: &[Section], out: &mut Vec<String>) {
    for s in sections {
        out.extend(s.regions.iter().map(|r| r.id.clone()));
        region_ids(&s.children, out);
    }
}

fn leaf(id: &str, kind: SectionKind, regions: Vec<Region>, children: Vec<Section>) -> Section {
    Section {
        id: id.into(),
        kind,
        regions,
        children,
        ..Section::default()
    }
}

fn random_doc(r: &mut Rng, counter: &mut usize) -> Document {
    let mut regions = Vec::new();
    for _ in 0..8 {
        *counter += 1;
        regions.push(math(&format!("r{counter}"), &random_source(r)));
    }
    let mut steps = Vec::new();
    for i in 0..3 {
        *counter += 1;
        let v = VARS[r.below(5)];
        let src = if i == 0 {
            format!("{v} := 1")
        } else {
            format!("{v} := {v} + 1")
        };
        steps.push(math(&format!("r{counter}"), &src));
    }
    Document {
        id: "doc".into(),
        sections: vec![
            leaf(
                "f0",
                SectionKind::Flow,
                regions,
                vec![leaf("seq", SectionKind::Sequential, steps, vec![])],
            ),
            leaf("f1", SectionKind::Flow, vec![], vec![]),
        ],
        ..Document::default()
    }
}

fn random_op(r: &mut Rng, doc: &Document, counter: &mut usize) -> EditOp {
    let mut ids = Vec::new();
    region_ids(&doc.sections, &mut ids);
    let pick = |r: &mut Rng, ids: &[String]| ids.get(r.below(ids.len())).cloned();
    let secs = ["f0", "seq", "f1"];
    match r.below(4) {
        0 => set(&pick(r, &ids).unwrap_or_default(), &random_source(r)),
        1 => {
            *counter += 1;
            EditOp::InsertRegion {
                section: secs[r.below(3)].into(),
                after: if r.below(2) == 0 { None } else { pick(r, &ids) },
                region: math(&format!("r{counter}"), &random_source(r)),
            }
        }
        2 => EditOp::DeleteRegion {
            region: pick(r, &ids).unwrap_or_default(),
        },
        _ => EditOp::MoveRegion {
            region: pick(r, &ids).unwrap_or_default(),
            to_section: secs[r.below(3)].into(),
            after: if r.below(2) == 0 { None } else { pick(r, &ids) },
        },
    }
}

#[test]
fn random_documents_parallel_sequential_full_all_equal() {
    let units = UnitTable::builtin();
    let mut ops_ok = 0usize;
    for seed in 0..12u64 {
        let mut r = Rng(seed * 7919 + 1);
        let mut counter = 0;
        let doc = random_doc(&mut r, &mut counter);
        let mut par = Engine::new(doc.clone());
        let mut seq = Engine::new(doc);
        par.recompute_all(&SyncEnv, &units);
        seq.recompute_all(&SeqEnv(Cell::new(0)), &units);
        for step in 0..40 {
            let op = random_op(&mut r, par.document(), &mut counter);
            let ctx = format!("seed {seed} step {step} op {op:?}");
            let a = par.apply(op.clone(), &SyncEnv, &units);
            let b = seq.apply(op, &SeqEnv(Cell::new(0)), &units);
            assert_eq!(a.is_ok(), b.is_ok(), "{ctx}: ok 불일치");
            ops_ok += usize::from(a.is_ok());
            let expected = full(par.document());
            same(par.results(), &expected, &format!("{ctx} 병렬 vs 전체"));
            same(seq.results(), &expected, &format!("{ctx} 순차 vs 전체"));
            if step % 10 == 9 {
                par.undo(&SyncEnv, &units);
                seq.undo(&SeqEnv(Cell::new(0)), &units);
                let expected = full(par.document());
                same(par.results(), &expected, &format!("{ctx} undo 병렬"));
                same(seq.results(), &expected, &format!("{ctx} undo 순차"));
            }
        }
    }
    assert!(ops_ok > 12 * 40 / 3, "유효 op 가 너무 적음: {ops_ok}");
}

// ------------------------------------------------------------ 구조적 무효화

fn chain() -> Engine {
    started(flow_doc(&[
        ("a", "a := 1"),
        ("b", "b := a + 1"),
        ("c", "c := b * 2"),
        ("z", "z := 9"),
    ]))
}

#[test]
fn same_value_reedit_dirties_structural_downstream() -> TestResult {
    let mut e = chain();
    apply(&mut e, set("a", "a := 2 - 1"))?;
    assert_eq!(
        e.last_dirty(),
        3,
        "지문 변경 a 와 데이터 변 하류 b·c 재평가"
    );
    same(e.results(), &full(e.document()), "같은 값 재편집");
    Ok(())
}

#[test]
fn different_value_reedit_dirties_downstream_only() -> TestResult {
    let mut e = chain();
    apply(&mut e, set("a", "a := 5"))?;
    assert_eq!(e.last_dirty(), 3, "a·b·c, z 는 비더티");
    same(e.results(), &full(e.document()), "다른 값 재편집");
    Ok(())
}

#[test]
fn midchain_same_value_keeps_structural_propagation() -> TestResult {
    let mut e = started(flow_doc(&[
        ("a", "a := 1"),
        ("b", "b := a * 0"),
        ("c", "c := b + 1"),
    ]));
    apply(&mut e, set("a", "a := 7"))?;
    assert_eq!(e.last_dirty(), 3, "b 값이 같아도 데이터 변 하류 c 재평가");
    same(e.results(), &full(e.document()), "중간 값 동일");
    Ok(())
}

// ------------------------------------------------------------ 암묵 읽기

#[test]
fn origin_change_reevaluates_index_reader() -> TestResult {
    let mut e = started(flow_doc(&[
        ("o", "ORIGIN := 0"),
        ("m", "m := identity(3)"),
        ("x", "x := m[0,1]"),
        ("z", "z := 4"),
    ]));
    let before = e.results().regions.get("x").cloned();
    apply(&mut e, set("o", "ORIGIN := 1"))?;
    same(e.results(), &full(e.document()), "ORIGIN 변경");
    assert_ne!(
        e.results().regions.get("x"),
        before.as_ref(),
        "전제: x 값이 바뀜"
    );
    assert!(e.last_dirty() >= 2, "o 와 x 는 재평가: {}", e.last_dirty());
    Ok(())
}

#[test]
fn function_free_variable_change_reevaluates_caller() -> TestResult {
    let mut e = started(flow_doc(&[
        ("k", "k := 1"),
        ("f", "f(x) := x + k"),
        ("y", "y := f(10)"),
        ("z", "z := 4"),
    ]));
    let before = e.results().regions.get("y").cloned();
    apply(&mut e, set("k", "k := 5"))?;
    same(e.results(), &full(e.document()), "자유변수 k 변경");
    assert_ne!(
        e.results().regions.get("y"),
        before.as_ref(),
        "전제: y 가 바뀜"
    );
    Ok(())
}

#[test]
fn function_body_change_reevaluates_caller() -> TestResult {
    let mut e = started(flow_doc(&[
        ("k", "k := 3"),
        ("f", "f(x) := x + k"),
        ("y", "y := f(1)"),
        ("z", "z := 4"),
    ]));
    let before = e.results().regions.get("y").cloned();
    apply(&mut e, set("f", "f(x) := x * k"))?;
    same(e.results(), &full(e.document()), "함수 본문 변경");
    assert_ne!(
        e.results().regions.get("y"),
        before.as_ref(),
        "전제: y 4 → 3"
    );
    Ok(())
}

// 결함1 회귀(B3·반대계열 재검): 함수 본문의 범위변수 읽기 sum(r,r) 가 범위 편집에 반응해야 한다.
// 함수값은 Value::Function{body} 라 자유변수가 바뀌어도 값이 불변 → B3 값 조기차단이
// 하류 전파를 끊었다(증분 y=6, 전체 y=10). 구조적 무효화(r→f→y 그래프 변)로 고쳐야 통과.
#[test]
fn range_var_in_function_body_change_reevaluates_caller() -> TestResult {
    let mut e = started(flow_doc(&[
        ("r", "r := 0..3"),
        ("f", "f(x) := x + sum(r, r)"),
        ("y", "y := f(0)"),
        ("z", "z := 4"),
    ]));
    same(e.results(), &full(e.document()), "초기");
    let before = e.results().regions.get("y").cloned();
    apply(&mut e, set("r", "r := 0..4"))?;
    same(
        e.results(),
        &full(e.document()),
        "함수 본문 범위변수 r 변경(결함1)",
    );
    assert_ne!(
        e.results().regions.get("y"),
        before.as_ref(),
        "전제: y 6 → 10"
    );
    Ok(())
}

// ------------------------------------------------------------ 경계: 함수를 값으로 넘김

/// B5: 그래프 변 완전성 — 함수를 값·별칭으로 넘기거나 여러 단계 거쳐도
/// 그 함수의 자유변수 변경이 호출 영역까지 전파된다. B4 증분(update_region 이
/// build_graph 와 같은 incoming_definitions 로 변을 재계산)으로 이미 충족된다.
/// full() 은 처음부터 전체평가라 정답이므로, apply==full 이면 전파가 완전하다.
#[test]
fn function_free_var_propagates_through_value_alias_and_hops() -> TestResult {
    type Case<'a> = (&'a str, &'a [(&'a str, &'a str)], (&'a str, &'a str));
    let cases: &[Case] = &[
        // 값으로 넘긴 함수: y = h(f) = f(1) = 1 + k
        (
            "값 전달",
            &[
                ("k", "k := 1"),
                ("f", "f(x) := x + k"),
                ("h", "h(p) := p(1)"),
                ("y", "y := h(f)"),
            ],
            ("k", "k := 5"),
        ),
        // 별칭 g := f 뒤 g 호출
        (
            "별칭",
            &[
                ("k", "k := 1"),
                ("f", "f(x) := x + k"),
                ("g", "g := f"),
                ("y", "y := g(1)"),
            ],
            ("k", "k := 5"),
        ),
        // 다단계 전달 h2(q) := h(q)
        (
            "다단계",
            &[
                ("k", "k := 1"),
                ("f", "f(x) := x + k"),
                ("h", "h(p) := p(1)"),
                ("h2", "h2(q) := h(q)"),
                ("y", "y := h2(f)"),
            ],
            ("k", "k := 5"),
        ),
        // 함수 정의 편집으로 자유변수 k 를 새로 들임
        (
            "자유변수 추가",
            &[
                ("k", "k := 1"),
                ("f", "f(x) := x"),
                ("h", "h(p) := p(1)"),
                ("y", "y := h(f)"),
            ],
            ("f", "f(x) := x + k"),
        ),
    ];
    for (label, regions, (id, src)) in cases {
        let mut e = started(flow_doc(regions));
        apply(&mut e, set(id, src))?;
        same(e.results(), &full(e.document()), label);
    }
    Ok(())
}
