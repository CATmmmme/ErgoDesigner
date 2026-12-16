//! B1 독립 시험: briefs/core-b1.md 완료 조건에서 직접 도출. 기대값은 손계산.
use pad_core::{
    DocDiagnostic, DocMeta, DocResults, Document, Evaluation, Region, RegionBody, Section,
    SectionKind, Value, build_graph, evaluate_document, resolve_document,
};
use pad_units::UnitTable;

fn m(id: &str, src: &str) -> Region {
    Region { id: id.into(), calc_on: true, show_steps: false, body: RegionBody::Math { source: src.into() }, extra: String::new(), ..Default::default() }
}
fn sec(id: &str, kind: SectionKind, regions: Vec<Region>, children: Vec<Section>) -> Section {
    Section { id: id.into(), name: None, kind, regions, children, extra: String::new(), ..Default::default() }
}
fn doc(sections: Vec<Section>) -> Document {
    Document { id: "d".into(), meta: DocMeta::default(), sections, board: String::new() }
}
fn run(d: &Document) -> DocResults {
    evaluate_document(d, &(), &UnitTable::builtin())
}
fn num(r: &DocResults, id: &str) -> Option<f64> {
    match &r.regions.get(id)?.value {
        Value::Quantity { v, .. } => Some(*v),
        _ => None,
    }
}
fn code<'a>(r: &'a DocResults, id: &str) -> Option<&'a str> {
    match &r.regions.get(id)?.value {
        Value::Error { code, .. } => Some(code.as_str()),
        _ => None,
    }
}
fn close(a: Option<f64>, b: f64) -> bool {
    a.is_some_and(|a| (a - b).abs() <= 1e-12 * b.abs().max(1.0))
}
fn ev(r: &DocResults, id: &str) -> Option<Evaluation> {
    r.regions.get(id).cloned()
}
fn is_err(r: &DocResults, id: &str) -> bool {
    r.regions.get(id).is_some_and(|e| e.value.is_error())
}

#[test]
fn cross_reference_v_eq_omega_r() {
    let d = doc(vec![sec(
        "s",
        SectionKind::Flow,
        vec![
            m("r", "r := 2 m"),
            m("w", "omega := 3 rad/s"),
            m("v", "v := omega * r"),
            m("ref", "ref := 6 m/s"),
        ],
        vec![],
    )]);
    let res = run(&d);
    assert!(close(num(&res, "r"), 2.0));
    assert!(close(num(&res, "v"), 6.0), "{:?}", res.regions.get("v"));
    // 단위(차원) 동일: 6 m/s 와 같은 meta
    let meta = |id: &str| match ev(&res, id).map(|e| e.value) {
        Some(Value::Quantity { meta, .. }) => Some(format!("{:?}", meta.dim)), // 표지(Lost)는 비교하지 않는다: 사용자 2026-11-08
        _ => None,
    };
    assert!(meta("v").is_some() && meta("v") == meta("ref"), "{:?} vs {:?}", meta("v"), meta("ref"));
    assert!(res.diagnostics.is_empty());
}

#[test]
fn flow_order_independent() {
    let d = doc(vec![sec(
        "s",
        SectionKind::Flow,
        vec![m("b", "b := a + 1"), m("a", "a := 4")],
        vec![],
    )]);
    assert!(close(num(&run(&d), "b"), 5.0));
}

#[test]
fn shadowing_inner_hides_outer() {
    let d = doc(vec![sec(
        "o",
        SectionKind::Flow,
        vec![m("ox", "x := 1"), m("ou", "ou := x")],
        vec![sec("i", SectionKind::Flow, vec![m("ix", "x := 2"), m("iu", "iu := x")], vec![])],
    )]);
    let res = run(&d);
    assert!(close(num(&res, "iu"), 2.0));
    assert!(close(num(&res, "ou"), 1.0));
    assert!(res.diagnostics.is_empty());
}

#[test]
fn sibling_and_other_top_section_invisible() {
    let d = doc(vec![
        sec(
            "a",
            SectionKind::Flow,
            vec![m("ax", "ax := 7")],
            vec![
                sec("a1", SectionKind::Flow, vec![m("u1", "u1 := ax"), m("d1", "d1 := 3")], vec![]),
                sec("a2", SectionKind::Flow, vec![m("sib", "sib := d1")], vec![]),
            ],
        ),
        sec("b", SectionKind::Flow, vec![m("other", "other := ax")], vec![]),
    ]);
    let res = run(&d);
    assert!(close(num(&res, "u1"), 7.0));
    assert!(is_err(&res, "sib"));
    assert!(is_err(&res, "other"));
}

#[test]
fn ancestor_cannot_see_descendant() {
    let d = doc(vec![sec(
        "a",
        SectionKind::Flow,
        vec![m("p", "p := q")],
        vec![sec("c", SectionKind::Flow, vec![m("q", "q := 1")], vec![])],
    )]);
    assert!(is_err(&run(&d), "p"));
}

#[test]
fn duplicate_in_flow() {
    let d = doc(vec![sec(
        "s",
        SectionKind::Flow,
        vec![m("a", "x := 1"), m("b", "x := 2"), m("c", "c := 5")],
        vec![],
    )]);
    let res = run(&d);
    assert_eq!(code(&res, "a"), Some("duplicate_name"));
    assert_eq!(code(&res, "b"), Some("duplicate_name"));
    assert!(close(num(&res, "c"), 5.0));
    assert!(res.diagnostics.iter().any(
        |x| matches!(x, DocDiagnostic::DuplicateName { regions, .. } if regions.len() == 2)
    ));
}

#[test]
fn duplicate_downstream_user_gets_error() {
    let d = doc(vec![sec(
        "s",
        SectionKind::Flow,
        vec![m("a", "x := 1"), m("b", "x := 2"), m("u", "u := x")],
        vec![],
    )]);
    assert!(is_err(&run(&d), "u"));
}

#[test]
fn sequential_in_section_and_no_diag() {
    let d = doc(vec![sec(
        "q",
        SectionKind::Sequential,
        vec![m("r1", "x := 1"), m("r2", "x := x + 1"), m("r3", "y := x")],
        vec![],
    )]);
    let res = run(&d);
    assert!(close(num(&res, "r1"), 1.0));
    assert!(close(num(&res, "r2"), 2.0));
    assert!(close(num(&res, "r3"), 2.0));
    assert!(res.diagnostics.is_empty(), "{:?}", res.diagnostics);
}

#[test]
fn sequential_exports_last_only_to_parent() {
    let d = doc(vec![sec(
        "p",
        SectionKind::Flow,
        vec![m("pu", "pu := x")],
        vec![sec(
            "q",
            SectionKind::Sequential,
            vec![m("r1", "x := 1"), m("r2", "x := x + 1"), m("r3", "y := x")],
            vec![],
        )],
    )]);
    let res = run(&d);
    assert!(close(num(&res, "pu"), 2.0), "{:?}", res.regions.get("pu"));
    assert!(close(num(&res, "r3"), 2.0));
    assert!(res.diagnostics.is_empty(), "{:?}", res.diagnostics);
}

#[test]
fn sequential_use_before_def_sees_outer() {
    let d = doc(vec![sec(
        "p",
        SectionKind::Flow,
        vec![m("px", "x := 10")],
        vec![sec(
            "q",
            SectionKind::Sequential,
            vec![m("u0", "u0 := x"), m("r1", "x := 1"), m("u1", "u1 := x")],
            vec![],
        )],
    )]);
    let res = run(&d);
    assert!(close(num(&res, "u0"), 10.0), "{:?}", res.regions.get("u0"));
    assert!(close(num(&res, "u1"), 1.0));
}

#[test]
fn sequential_first_def_sees_outer() {
    let d = doc(vec![sec(
        "p",
        SectionKind::Flow,
        vec![m("px", "x := 10")],
        vec![sec("q", SectionKind::Sequential, vec![m("r1", "x := x + 1")], vec![])],
    )]);
    let res = run(&d);
    assert!(close(num(&res, "r1"), 11.0), "{:?}", res.regions.get("r1"));
}

#[test]
fn cycle_two_and_independent_ok() {
    let d = doc(vec![sec(
        "s",
        SectionKind::Flow,
        vec![m("a", "a := b"), m("b", "b := a"), m("ok", "ok := 3"), m("down", "down := a + 1")],
        vec![],
    )]);
    let res = run(&d);
    assert_eq!(code(&res, "a"), Some("cycle"));
    assert_eq!(code(&res, "b"), Some("cycle"));
    assert!(close(num(&res, "ok"), 3.0));
    assert!(is_err(&res, "down"));
    assert!(res
        .diagnostics
        .iter()
        .any(|x| matches!(x, DocDiagnostic::Cycle { regions } if regions.len() == 2)));
}

#[test]
fn cycle_self_and_origin() {
    let d = doc(vec![sec(
        "s",
        SectionKind::Flow,
        vec![m("a", "a := a"), m("down", "down := a")],
        vec![],
    )]);
    let res = run(&d);
    assert_eq!(code(&res, "a"), Some("cycle"));
    match res.regions.get("a").map(|e| &e.value) {
        Some(Value::Error { origin, .. }) => assert_eq!(origin.as_deref(), Some("a")),
        o => panic!("{o:?}"),
    }
    match res.regions.get("down").map(|e| &e.value) {
        Some(Value::Error { origin, .. }) => assert_eq!(origin.as_deref(), Some("a"), "하류 origin"),
        o => panic!("{o:?}"),
    }
}

#[test]
fn cycle_three_nodes() {
    let d = doc(vec![sec(
        "s",
        SectionKind::Flow,
        vec![m("a", "a := c"), m("b", "b := a"), m("c", "c := b")],
        vec![],
    )]);
    let res = run(&d);
    for id in ["a", "b", "c"] {
        assert_eq!(code(&res, id), Some("cycle"));
    }
}

#[test]
fn global_applies_before_and_in_nested() {
    let d = doc(vec![
        sec(
            "a",
            SectionKind::Flow,
            vec![m("u", "u := g * 2")],
            vec![sec("n", SectionKind::Flow, vec![m("nu", "nu := g")], vec![])],
        ),
        sec("b", SectionKind::Flow, vec![m("gdef", "g ≡ 5")], vec![]),
    ]);
    let res = run(&d);
    assert!(close(num(&res, "u"), 10.0), "{:?}", res.regions.get("u"));
    assert!(close(num(&res, "nu"), 5.0));
}

#[test]
fn inner_normal_definition_shadows_global() {
    let d = doc(vec![
        sec("a", SectionKind::Flow, vec![m("g1", "g ≡ 5")], vec![]),
        sec("b", SectionKind::Flow, vec![m("g2", "g := 9"), m("u", "u := g")], vec![]),
        sec("c", SectionKind::Flow, vec![m("u2", "u2 := g")], vec![]),
    ]);
    let res = run(&d);
    assert!(close(num(&res, "u"), 9.0), "{:?}", res.regions.get("u"));
    assert!(close(num(&res, "u2"), 5.0));
}

#[test]
fn two_globals_same_name_duplicate() {
    let d = doc(vec![
        sec("a", SectionKind::Flow, vec![m("g1", "g ≡ 5")], vec![]),
        sec("b", SectionKind::Flow, vec![m("g2", "g ≡ 6")], vec![]),
    ]);
    let res = run(&d);
    assert_eq!(code(&res, "g1"), Some("duplicate_name"));
    assert_eq!(code(&res, "g2"), Some("duplicate_name"));
}

#[test]
fn calc_off_text_unknown_have_no_result() {
    let d = doc(vec![sec(
        "s",
        SectionKind::Flow,
        vec![
            Region { id: "off".into(), calc_on: false, show_steps: false, body: RegionBody::Math { source: "z := 1".into() }, extra: String::new(), ..Default::default() },
            Region { id: "t".into(), calc_on: true, show_steps: false, body: RegionBody::Text(String::new()), extra: String::new(), ..Default::default() },
            Region { id: "k".into(), calc_on: true, show_steps: false, body: RegionBody::Unknown(String::new()), extra: String::new(), ..Default::default() },
            m("ok", "ok := 1"),
        ],
        vec![],
    )]);
    let res = run(&d);
    assert!(!res.regions.contains_key("off"));
    assert!(!res.regions.contains_key("t"));
    assert!(!res.regions.contains_key("k"));
    assert!(close(num(&res, "ok"), 1.0));
}

#[test]
fn solve_and_hiddenif_unsupported() {
    let d = doc(vec![
        sec(
            "s",
            SectionKind::Solve,
            vec![m("a", "a := 1")],
            vec![sec("deep", SectionKind::Flow, vec![m("b", "b := 2")], vec![])],
        ),
        sec("h", SectionKind::HiddenIf("c".into()), vec![m("c", "c := 1")], vec![]),
        sec("cv", SectionKind::Canvas, vec![m("cc", "cc := 4")], vec![]),
    ]);
    let res = run(&d);
    assert_eq!(code(&res, "a"), Some("unsupported"));
    assert_eq!(code(&res, "b"), Some("unsupported"));
    // A2: HiddenIf 본문은 보통 영역처럼 계산한다(숨김 조건만 따로 평가).
    assert!(close(num(&res, "c"), 1.0));
    assert!(close(num(&res, "cc"), 4.0));
}

#[test]
fn unresolved_name_no_edge_and_undefined_error() {
    let d = doc(vec![sec("s", SectionKind::Flow, vec![m("a", "a := nope + 1")], vec![])]);
    let r = resolve_document(&d, &UnitTable::builtin());
    assert_eq!(build_graph(&r).graph.edge_count(), 0);
    let res = run(&d);
    assert!(code(&res, "a").is_some_and(|c| c.contains("undefined")), "{:?}", res.regions.get("a"));
}

#[test]
fn range_variable_is_normal_definition() {
    let d = doc(vec![sec(
        "s",
        SectionKind::Flow,
        vec![m("i", "i := 0..9"), m("u", "u := i")],
        vec![],
    )]);
    let r = resolve_document(&d, &UnitTable::builtin());
    assert!(r.names.get("i").is_some_and(|n| n.definitions == vec!["i".to_string()]));
    assert!(r.names.get("i").is_some_and(|n| n.uses.contains(&"u".to_string())));
}

#[test]
fn function_param_does_not_leak_and_user_function_works() {
    let d = doc(vec![sec(
        "s",
        SectionKind::Flow,
        vec![m("f", "f(t) := t + 1"), m("u", "u := t"), m("w", "w := f(2)")],
        vec![],
    )]);
    let r = resolve_document(&d, &UnitTable::builtin());
    assert!(r.names.get("t").is_none_or(|n| n.definitions.is_empty()));
    let res = run(&d);
    assert!(is_err(&res, "u"));
    assert!(close(num(&res, "w"), 3.0), "{:?}", res.regions.get("w"));
}

#[test]
fn user_redefining_unit_name_is_variable() {
    let d = doc(vec![sec(
        "s",
        SectionKind::Flow,
        vec![m("a", "m := 5"), m("b", "b := m")],
        vec![],
    )]);
    let r = resolve_document(&d, &UnitTable::builtin());
    assert!(r.names.get("m").is_some_and(|n| n.uses.contains(&"b".to_string())));
    assert_eq!(build_graph(&r).graph.edge_count(), 1);
}

#[test]
fn builtin_unit_use_is_not_a_dependency() {
    let d = doc(vec![sec("s", SectionKind::Flow, vec![m("a", "a := 3 m")], vec![])]);
    let r = resolve_document(&d, &UnitTable::builtin());
    assert!(!r.names.contains_key("m"));
    assert_eq!(build_graph(&r).graph.edge_count(), 0);
}

#[test]
fn reverse_index_lists_uses() {
    let d = doc(vec![sec(
        "s",
        SectionKind::Flow,
        vec![m("a", "a := 1"), m("b", "b := a"), m("c", "c := a + b")],
        vec![],
    )]);
    let r = resolve_document(&d, &UnitTable::builtin());
    assert_eq!(r.names["a"].definitions, vec!["a".to_string()]);
    assert_eq!(r.names["a"].uses, vec!["b".to_string(), "c".to_string()]);
}

#[test]
fn sequential_chain_no_false_cycle() {
    // 데이터 순환 없음: z(부모)=내보낸 마지막 x(=1), s0 := z. 순서 변이 가짜 순환을 만들면 실패.
    let d = doc(vec![sec(
        "p",
        SectionKind::Flow,
        vec![m("pz", "z := x")],
        vec![sec(
            "q",
            SectionKind::Sequential,
            vec![m("s0", "a := z"), m("s1", "x := 1")],
            vec![],
        )],
    )]);
    let res = run(&d);
    assert!(close(num(&res, "s0"), 1.0), "가짜 순환? {:?}", res.regions.get("s0"));
}

#[test]
fn deterministic_and_deep_nesting_no_panic() {
    let mut s = sec("leaf", SectionKind::Flow, vec![m("leafr", "leafr := top")], vec![]);
    for i in 0..200 {
        s = sec(&format!("n{i}"), SectionKind::Flow, vec![], vec![s]);
    }
    let d = doc(vec![sec("root", SectionKind::Flow, vec![m("t", "top := 1")], vec![s])]);
    let r1 = run(&d);
    let r2 = run(&d);
    assert_eq!(r1.regions, r2.regions);
    assert!(close(num(&r1, "leafr"), 1.0));
}

#[test]
fn parse_error_and_deep_parens_no_panic() {
    let deep = format!("{}1{}", "(".repeat(5000), ")".repeat(5000));
    let d = doc(vec![sec(
        "s",
        SectionKind::Flow,
        vec![m("bad", "a := := 1"), m("deep", &format!("d := {deep}")), m("ok", "ok := 1")],
        vec![],
    )]);
    let res = run(&d);
    assert!(is_err(&res, "bad"));
    assert!(close(num(&res, "ok"), 1.0));
}

#[test]
fn cancellation_forwarded() {
    use pad_core::Environment;
    use pad_parse::Name;
    struct C;
    impl Environment for C {
        fn cancelled(&self) -> bool {
            true
        }
        fn lookup(&self, _: &Name) -> Option<Value> {
            None
        }
    }
    let d = doc(vec![sec("s", SectionKind::Flow, vec![m("a", "a := 1 + 2")], vec![])]);
    let res = evaluate_document(&d, &C, &UnitTable::builtin());
    assert!(is_err(&res, "a"), "{:?}", res.regions.get("a"));
}
