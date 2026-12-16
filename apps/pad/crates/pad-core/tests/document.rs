//! B1 개발 통합 시험. 기대값은 지시서·grammar §4.2·설계 §3.3의 식에서 직접 정한다.
use pad_core::{
    DocDiagnostic, DocResults, Document, Environment, Function, Region, RegionBody, Section,
    SectionKind, UserFunction, Value, build_graph, evaluate_document, resolve_document,
};
use pad_parse::{Kind, Name, Source, Stmt, Target};
use pad_units::{Dim, Period, UnitTable};
use std::{cell::RefCell, error::Error, sync::Arc};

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

fn section(id: &str, kind: SectionKind, expressions: &[(&str, &str)]) -> Section {
    Section {
        id: id.into(),
        kind,
        regions: expressions
            .iter()
            .map(|(id, source)| math(id, source))
            .collect(),
        ..Section::default()
    }
}

fn document(sections: Vec<Section>) -> Document {
    Document {
        id: "doc".into(),
        sections,
        ..Document::default()
    }
}

fn run(doc: &Document) -> DocResults {
    evaluate_document(doc, &(), &UnitTable::builtin())
}

fn number(results: &DocResults, id: &str, expected: f64) {
    assert_eq!(results.regions[id].value, Value::number(expected), "{id}");
}

fn error(results: &DocResults, id: &str, expected: &str) {
    assert!(
        matches!(&results.regions[id].value, Value::Error { code, .. } if code == expected),
        "{id}: {:?}",
        results.regions[id]
    );
}

#[test]
fn golden_velocity_uses_dependency_order_and_keeps_si_and_display() -> TestResult {
    // 지시서 v = ωr: 3 rad/s × 2 m = 6 m/s. 일부러 사용 영역을 먼저 놓는다.
    let doc = document(vec![section(
        "flow",
        SectionKind::Flow,
        &[
            ("v", "v := omega*r = cm/s"),
            ("r", "r := 2 m"),
            ("omega", "omega := 3 rad/s"),
        ],
    )]);
    let results = run(&doc);
    assert!(results.diagnostics.is_empty());
    match &results.regions["v"].value {
        Value::Quantity { v, meta, .. } => {
            assert_eq!(*v, 6.0);
            assert_eq!(meta.dim, Dim::from_integers([1, 0, -1, 0, 0, 0, 0, 0]));
            assert_eq!(meta.period, Period::Lost); // 사용자 2026-11-08: 표지를 가진 값이 차원 있는 값과 곱·나눠지면 표지를 잃었다고 Lost 로 남는다(무차원이 되면 None).
        }
        other => return Err(format!("속도 단위량 아님: {other:?}").into()),
    }
    let display = results.regions["v"].display.as_ref().ok_or("표시 없음")?;
    assert!(matches!(&display.numeric, Value::Quantity { v, .. } if *v == 600.0));
    Ok(())
}

#[test]
fn inner_definitions_shadow_ancestors_without_leaking_to_siblings() {
    let mut outer = section(
        "outer",
        SectionKind::Flow,
        &[("outer_x", "x := 1"), ("outside", "x =")],
    );
    let mut inner = section(
        "inner",
        SectionKind::Flow,
        &[("inside", "x ="), ("inner_x", "x := 2")],
    );
    inner.children.push(section(
        "grandchild",
        SectionKind::Canvas,
        &[("deep", "x =")],
    ));
    outer.children = vec![
        inner,
        section("sibling", SectionKind::Flow, &[("sibling_use", "x =")]),
    ];
    let results = run(&document(vec![outer]));
    number(&results, "inside", 2.0);
    number(&results, "deep", 2.0);
    number(&results, "outside", 1.0);
    number(&results, "sibling_use", 1.0);
    assert!(results.diagnostics.is_empty());
}

#[test]
fn flow_duplicates_mark_every_definition_and_propagate() {
    let results = run(&document(vec![section(
        "flow",
        SectionKind::Flow,
        &[
            ("x1", "x := 1"),
            ("x2", "x := 2"),
            ("use", "x+1 ="),
            ("ok", "7 ="),
        ],
    )]));
    for id in ["x1", "x2", "use"] {
        error(&results, id, "duplicate_name");
    }
    number(&results, "ok", 7.0);
    assert!(
        matches!(results.diagnostics.as_slice(), [DocDiagnostic::DuplicateName { regions, .. }] if regions == &["x1", "x2"])
    );
}

#[test]
fn sequential_redefinitions_read_previous_and_export_only_final() {
    let mut parent = section("parent", SectionKind::Flow, &[("outside", "x =")]);
    parent.children.push(section(
        "steps",
        SectionKind::Sequential,
        &[("x1", "x := 1"), ("x2", "x := x+1"), ("y", "y := x")],
    ));
    let results = run(&document(vec![parent]));
    number(&results, "x1", 1.0);
    for id in ["x2", "y", "outside"] {
        number(&results, id, 2.0);
    }
    assert!(results.diagnostics.is_empty());
}

#[test]
fn sequential_order_is_observable_even_for_independent_regions() {
    struct Recording(RefCell<Vec<String>>);
    impl Environment for Recording {
        fn lookup(&self, name: &Name) -> Option<Value> {
            self.0.borrow_mut().push(name.to_string());
            Some(Value::number(1.0))
        }
    }
    let env = Recording(RefCell::new(Vec::new()));
    let doc = document(vec![section(
        "steps",
        SectionKind::Sequential,
        &[("a", "first ="), ("b", "second ="), ("c", "third =")],
    )]);
    let results = evaluate_document(&doc, &env, &UnitTable::builtin());
    // 평가기는 단위 판별과 값 조회에서 같은 이름을 여러 번 읽을 수 있다.
    // 조회 횟수가 아닌 영역 사이의 실제 평가 순서를 검증한다.
    let mut reads = env.0.borrow().clone();
    reads.dedup();
    assert_eq!(reads, ["first", "second", "third"]);
    assert_eq!(results.regions.len(), 3);
}

#[test]
fn sequential_future_definitions_do_not_leak_back_through_exports() {
    let results = run(&document(vec![section(
        "steps",
        SectionKind::Sequential,
        &[("early", "x ="), ("x", "x := 9"), ("late", "x =")],
    )]));
    error(&results, "early", "undefined_name");
    number(&results, "late", 9.0);
    assert!(results.diagnostics.is_empty());
}

#[test]
fn cycle_members_and_downstream_error_while_independent_region_runs() {
    let results = run(&document(vec![section(
        "flow",
        SectionKind::Flow,
        &[
            ("a", "a := b"),
            ("b", "b := a"),
            ("down", "a+1 ="),
            ("ok", "5 ="),
        ],
    )]));
    for id in ["a", "b", "down"] {
        error(&results, id, "cycle");
    }
    number(&results, "ok", 5.0);
    assert!(
        matches!(&results.regions["down"].value, Value::Error { origin: Some(origin), .. } if origin == "a")
    );
    assert!(
        matches!(results.diagnostics.as_slice(), [DocDiagnostic::Cycle { regions }] if regions == &["a", "b"])
    );
    assert!(
        matches!(&results.regions["a"].value, Value::Error { msg, .. } if msg.contains('a') && msg.contains('b'))
    );
}

#[test]
fn self_cycle_is_reported() {
    let results = run(&document(vec![section(
        "flow",
        SectionKind::Flow,
        &[("self", "x := x+1")],
    )]));
    error(&results, "self", "cycle");
    assert_eq!(results.diagnostics.len(), 1);
}

#[test]
fn global_is_document_wide_even_from_later_nested_sequential_section() {
    let first = section("first", SectionKind::Flow, &[("use", "g+1 =")]);
    let mut last = section("last", SectionKind::Flow, &[]);
    last.children.push(section(
        "steps",
        SectionKind::Sequential,
        &[("early", "g ="), ("global", "g ≡ 4")],
    ));
    let results = run(&document(vec![first, last]));
    number(&results, "use", 5.0);
    number(&results, "early", 4.0);
    assert!(results.diagnostics.is_empty());
}

#[test]
fn globals_duplicate_at_root_but_local_definitions_can_shadow_them() {
    let results = run(&document(vec![
        section("one", SectionKind::Flow, &[("g1", "g ≡ 1")]),
        section("two", SectionKind::Flow, &[("g2", "g ≡ 2")]),
        section(
            "local",
            SectionKind::Flow,
            &[("local_g", "g := 3"), ("use", "g =")],
        ),
    ]));
    error(&results, "g1", "duplicate_name");
    error(&results, "g2", "duplicate_name");
    number(&results, "use", 3.0);
}

#[test]
fn user_definition_hides_builtin_unit_and_reverse_index_tracks_it() {
    let doc = document(vec![section(
        "flow",
        SectionKind::Flow,
        &[("use", "2 m ="), ("def", "m := 5")],
    )]);
    number(&run(&doc), "use", 10.0);
    let resolved = resolve_document(&doc, &UnitTable::builtin());
    assert_eq!(resolved.names["m"].definitions, ["def"]);
    assert_eq!(resolved.names["m"].uses, ["use"]);
    let graph = build_graph(&resolved);
    let edges: Vec<_> = graph
        .graph
        .raw_edges()
        .iter()
        .map(|e| (graph.graph[e.source()], graph.graph[e.target()]))
        .collect();
    assert_eq!(edges, [(1, 0)]);
}

#[test]
fn range_is_a_definition_binders_and_function_parameters_do_not_escape() {
    let doc = document(vec![section(
        "flow",
        SectionKind::Flow,
        &[
            ("sum", "sum(i, i) ="),
            ("range", "i := 0..9"),
            ("call", "f(2) ="),
            ("function", "f(p) := p+1"),
            ("leak", "p ="),
            ("binder", "sum(k, k, 1, 3) ="),
            ("binder_leak", "k ="),
        ],
    )]);
    let results = run(&doc);
    number(&results, "sum", 45.0);
    number(&results, "call", 3.0);
    number(&results, "binder", 6.0);
    error(&results, "leak", "undefined_name");
    error(&results, "binder_leak", "undefined_name");
    let resolved = resolve_document(&doc, &UnitTable::builtin());
    assert_eq!(resolved.names["f"].uses, ["call"]);
    assert!(resolved.names["p"].definitions.is_empty());
    assert!(matches!(
        &results.regions["function"].value,
        Value::Function(Function::User(_))
    ));
}

#[test]
fn unsupported_sections_skip_descendants_and_non_math_and_disabled_have_no_result() {
    let mut flow = section(
        "flow",
        SectionKind::Canvas,
        &[("ok", "8 ="), ("off", "x := 5")],
    );
    flow.regions[1].calc_on = false;
    flow.regions.extend([
        Region {
            id: "text".into(),
            calc_on: true, show_steps: false,
            body: RegionBody::Text(String::new()),
            extra: String::new(), ..Default::default()
        },
        Region {
            id: "unknown".into(),
            calc_on: true, show_steps: false,
            body: RegionBody::Unknown(String::new()),
            extra: String::new(), ..Default::default()
        },
    ]);
    let mut solve = section("solve", SectionKind::Solve, &[("solve_math", "x := 1")]);
    solve.children.push(section(
        "child",
        SectionKind::Flow,
        &[("solve_child", "x =")],
    ));
    let hidden = section(
        "hidden",
        SectionKind::HiddenIf("false".into()),
        &[("hidden_math", "2 =")],
    );
    let results = run(&document(vec![flow, solve, hidden]));
    number(&results, "ok", 8.0);
    for id in ["solve_math", "solve_child"] {
        error(&results, id, "unsupported");
    }
    // A2: HiddenIf 는 숨김 조건만 따로 평가하고 본문은 보통 영역처럼 계산한다.
    number(&results, "hidden_math", 2.0);
    for id in ["off", "text", "unknown"] {
        assert!(!results.regions.contains_key(id));
    }
    assert_eq!(results.regions.len(), 4);
}

#[test]
fn parse_and_unresolved_errors_are_values_and_empty_document_is_valid() {
    let results = run(&document(vec![section(
        "flow",
        SectionKind::Flow,
        &[("bad", "x := ("), ("unknown", "missing ="), ("ok", "3")],
    )]));
    error(&results, "bad", "parse_error");
    error(&results, "unknown", "undefined_name");
    number(&results, "ok", 3.0);
    assert!(run(&Document::default()).regions.is_empty());
}

#[test]
fn cancellation_and_external_functions_are_forwarded() -> TestResult {
    struct Cancelled;
    impl Environment for Cancelled {
        fn lookup(&self, _: &Name) -> Option<Value> {
            None
        }
        fn cancelled(&self) -> bool {
            true
        }
    }
    let doc = document(vec![section(
        "flow",
        SectionKind::Flow,
        &[("value", "4+5 =")],
    )]);
    error(
        &evaluate_document(&doc, &Cancelled, &UnitTable::builtin()),
        "value",
        "cancelled",
    );
    struct External(Arc<UserFunction>);
    impl Environment for External {
        fn lookup(&self, name: &Name) -> Option<Value> {
            (name.to_string() == "input").then(|| Value::number(7.0))
        }
        fn function(&self, name: &Name) -> Option<Arc<UserFunction>> {
            (name.to_string() == "external").then(|| self.0.clone())
        }
    }
    let Source::Statement(Stmt::Def {
        target: Target::Func(_, params),
        rhs,
        ..
    }) = pad_parse::parse("external(t) := t+1", Kind::Statement)?
    else {
        return Err("함수 AST 아님".into());
    };
    let env = External(Arc::new(UserFunction { params, body: rhs }));
    let doc = document(vec![section(
        "flow",
        SectionKind::Flow,
        &[("value", "external(input) =")],
    )]);
    number(
        &evaluate_document(&doc, &env, &UnitTable::builtin()),
        "value",
        8.0,
    );
    Ok(())
}

#[test]
fn environment_panic_becomes_evaluation_panic_error_for_that_region_only() {
    // 환경 조회가 패닉하는 공개 경로: 그 영역만 evaluation_panic 오류 값이 되고 다른 영역은 평가된다.
    struct Panics {
        parallel: bool,
    }
    impl Environment for Panics {
        fn parallel_environment(&self) -> Option<&(dyn Environment + Sync)> {
            self.parallel.then_some(self as &(dyn Environment + Sync))
        }
        fn lookup(&self, name: &Name) -> Option<Value> {
            assert!(name.to_string() != "boom", "시험용 패닉");
            None
        }
    }
    let doc = document(vec![section(
        "flow",
        SectionKind::Flow,
        &[("bad", "boom+1 ="), ("ok", "3")],
    )]);
    for parallel in [false, true] {
        let results = evaluate_document(&doc, &Panics { parallel }, &UnitTable::builtin());
        error(&results, "bad", "evaluation_panic");
        number(&results, "ok", 3.0);
    }
}

#[test]
fn name_piece_boundaries_are_preserved() {
    let results = run(&document(vec![section(
        "flow",
        SectionKind::Flow,
        &[("x", "x := 1"), ("sub", "x_1 := 4"), ("use", "x_1+x =")],
    )]));
    number(&results, "use", 5.0);
}

#[test]
fn kahn_document_order_preserves_implicit_origin_dependency() {
    let doc = document(vec![section(
        "steps",
        SectionKind::Sequential,
        &[("origin", "ORIGIN := 1"), ("use", "y := [10; 20][1]")],
    )]);
    let graph = build_graph(&resolve_document(&doc, &UnitTable::builtin()));
    assert_eq!(graph.graph.edge_count(), 0);
    assert_eq!(graph.order, [0, 1]);
    number(&run(&doc), "use", 10.0);
}

#[test]
fn kahn_document_order_preserves_dynamic_function_free_variables() {
    // note-0357: 정의 시점 캡처로 바꾸지 않고 기존 동적 평가 의미를 유지한다.
    let results = run(&document(vec![section(
        "steps",
        SectionKind::Sequential,
        &[
            ("x1", "x := 1"),
            ("function", "f(t) := x+t"),
            ("x2", "x := f(1)"),
            ("use", "y := f(0)"),
        ],
    )]));
    number(&results, "x2", 2.0);
    number(&results, "use", 2.0);
    assert!(results.diagnostics.is_empty());
}

#[test]
fn kahn_always_picks_first_document_region_among_ready_nodes() {
    let doc = document(vec![section(
        "flow",
        SectionKind::Flow,
        &[("use", "a := x"), ("x", "x := 1"), ("independent", "9 =")],
    )]);
    assert_eq!(
        build_graph(&resolve_document(&doc, &UnitTable::builtin())).order,
        [1, 0, 2]
    );
}

#[test]
fn parent_own_references_prefer_own_definition_and_sibling_prefers_export() {
    let mut parent = section(
        "parent",
        SectionKind::Flow,
        &[("parent_x", "x := 10"), ("parent_use", "x =")],
    );
    parent.children = vec![
        section("steps", SectionKind::Sequential, &[("inner_x", "x := x+1")]),
        section("sibling", SectionKind::Flow, &[("sibling_use", "x =")]),
    ];
    let results = run(&document(vec![parent]));
    number(&results, "parent_x", 10.0);
    number(&results, "parent_use", 10.0);
    number(&results, "inner_x", 11.0);
    number(&results, "sibling_use", 11.0);
    assert!(results.diagnostics.is_empty());
}

#[test]
fn sibling_exports_are_ambiguous_only_at_uses_and_preserve_definitions() {
    let mut parent = section("parent", SectionKind::Flow, &[]);
    parent.children = vec![
        section("left", SectionKind::Sequential, &[("x1", "x := 1")]),
        section("right", SectionKind::Sequential, &[("x2", "x := 2")]),
    ];
    let unused = run(&document(vec![parent.clone()]));
    number(&unused, "x1", 1.0);
    number(&unused, "x2", 2.0);
    assert!(unused.diagnostics.is_empty());
    parent.regions = vec![math("use", "y := x"), math("down", "y+1 =")];
    let doc = document(vec![parent]);
    let results = run(&doc);
    number(&results, "x1", 1.0);
    number(&results, "x2", 2.0);
    error(&results, "use", "ambiguous_name");
    error(&results, "down", "ambiguous_name");
    assert!(
        matches!(&results.regions["down"].value, Value::Error { origin: Some(id), .. } if id == "use")
    );
    assert!(
        matches!(results.diagnostics.as_slice(), [DocDiagnostic::AmbiguousName { definitions, regions, .. }] if definitions.len() == 2 && regions == &["use"])
    );
    assert!(
        build_graph(&resolve_document(&doc, &UnitTable::builtin()))
            .cycles
            .is_empty()
    );
}

#[test]
fn sibling_exports_do_not_hide_parent_duplicate_diagnostics() {
    let mut parent = section(
        "parent",
        SectionKind::Flow,
        &[("px1", "x := 10"), ("px2", "x := 20")],
    );
    parent.children = vec![
        section("steps", SectionKind::Sequential, &[("inner", "x := 30")]),
        section("sibling", SectionKind::Flow, &[("use", "x =")]),
    ];
    let results = run(&document(vec![parent]));
    error(&results, "px1", "duplicate_name");
    error(&results, "px2", "duplicate_name");
    number(&results, "inner", 30.0);
    number(&results, "use", 30.0);
    assert!(
        matches!(results.diagnostics.as_slice(), [DocDiagnostic::DuplicateName { regions, .. }] if regions == &["px1", "px2"])
    );
}

#[test]
fn sequential_parent_uses_later_sibling_export_without_ambiguity() {
    let mut parent = section("parent", SectionKind::Sequential, &[]);
    parent.children = vec![
        section("left", SectionKind::Sequential, &[("x1", "x := 1")]),
        section("right", SectionKind::Sequential, &[("x2", "x := x+1")]),
        section("reader", SectionKind::Flow, &[("use", "x =")]),
    ];
    let results = run(&document(vec![parent]));
    number(&results, "x1", 1.0);
    number(&results, "x2", 2.0);
    number(&results, "use", 2.0);
    assert!(results.diagnostics.is_empty());
}

#[test]
fn exported_definition_still_participates_in_real_data_cycles() {
    let mut parent = section("parent", SectionKind::Flow, &[("z", "z := x")]);
    parent.children = vec![section(
        "steps",
        SectionKind::Sequential,
        &[("x", "x := z+1")],
    )];
    let results = run(&document(vec![parent]));
    error(&results, "z", "cycle");
    error(&results, "x", "cycle");
    assert!(
        matches!(results.diagnostics.as_slice(), [DocDiagnostic::Cycle { regions }] if regions == &["z", "x"])
    );
}

#[test]
fn two_argument_range_read_is_a_data_edge_without_changing_deps() {
    let doc = document(vec![section(
        "flow",
        SectionKind::Flow,
        &[
            ("fold", "sum(i, i)+product(i, i) ="),
            ("range", "i := 1..3"),
        ],
    )]);
    let resolved = resolve_document(&doc, &UnitTable::builtin());
    assert!(resolved.regions[0].deps.uses.is_empty());
    assert_eq!(resolved.regions[0].deps.locals.len(), 1);
    let graph = build_graph(&resolved);
    assert_eq!(graph.graph.edge_count(), 1);
    assert_eq!(graph.order, [1, 0]);
    number(&run(&doc), "fold", 12.0);
}

#[test]
fn explicit_binder_bounds_do_not_depend_on_same_named_range() {
    let doc = document(vec![section(
        "flow",
        SectionKind::Flow,
        &[("fold", "n := sum(i, i, 1, 3)"), ("range", "i := 0..n")],
    )]);
    let results = run(&doc);
    number(&results, "fold", 6.0);
    assert!(results.diagnostics.is_empty());
    let graph = build_graph(&resolve_document(&doc, &UnitTable::builtin()));
    assert_eq!(graph.graph.edge_count(), 1);
    assert!(graph.cycles.is_empty());
}

#[test]
fn implicit_range_read_respects_function_parameters_and_outer_binders() {
    let doc = document(vec![section(
        "flow",
        SectionKind::Flow,
        &[
            ("function", "f(i) := sum(i, i)"),
            ("range", "i := 0..f(1)"),
            ("nested", "sum(sum(i, i), i, 1, 3) ="),
        ],
    )]);
    // 함수 인자·바깥 바인더의 지역 i를 문서 범위 i로 오인하면 가짜 순환/변이 생긴다.
    let graph = build_graph(&resolve_document(&doc, &UnitTable::builtin()));
    assert_eq!(graph.graph.edge_count(), 1);
    assert_eq!(graph.order, [0, 1, 2]);
    assert!(graph.cycles.is_empty());
}

#[test]
fn parent_own_definition_wins_even_when_sibling_exports_are_ambiguous() {
    let mut parent = section(
        "parent",
        SectionKind::Flow,
        &[("px", "x := 10"), ("parent_use", "x =")],
    );
    parent.children = vec![
        section("left", SectionKind::Sequential, &[("x1", "x := 1")]),
        section("right", SectionKind::Sequential, &[("x2", "x := 2")]),
        section("reader", SectionKind::Flow, &[("child_use", "x =")]),
    ];
    let results = run(&document(vec![parent]));
    number(&results, "parent_use", 10.0);
    number(&results, "px", 10.0);
    number(&results, "x1", 1.0);
    number(&results, "x2", 2.0);
    error(&results, "child_use", "ambiguous_name");
    assert!(
        matches!(results.diagnostics.as_slice(), [DocDiagnostic::AmbiguousName { regions, .. }] if regions == &["child_use"])
    );
}
