//! 물결 5 통합 시험: program 함수·solve 블록이 문서 평가·증분 엔진·의존 그래프를 거쳐 다른 영역에서 쓰인다.
//! 기대값은 손계산(f(3)=3²+k, √k).
use pad_core::{
    DocResults, Document, EditOp, Engine, RawSpec, Region, RegionBody, Section, SectionKind, Value, build_graph, evaluate_document,
    resolve_document,
};
use pad_units::UnitTable;

fn m(id: &str, src: &str) -> Region {
    Region { id: id.into(), calc_on: true, body: RegionBody::Math { source: src.into() }, ..Default::default() }
}

fn raw(fields: &[(&str, &str)]) -> RawSpec {
    RawSpec { fields: fields.iter().map(|(k, v)| ((*k).to_owned(), serde_json::to_string(v).unwrap())).collect() }
}

fn region(id: &str, body: RegionBody) -> Region {
    Region { id: id.into(), calc_on: true, body, ..Default::default() }
}

fn sec(id: &str, kind: SectionKind, regions: Vec<Region>) -> Section {
    Section { id: id.into(), kind, regions, ..Default::default() }
}

/// k := 2 · f(x) = x² + k (program) · y := f(3) · 솔브 구역 sv(`x := 1`, `x^2 == k`) 를 section 키로 가리키는 solve 영역 sol(`r := find(x)`) · z := r + 1.
fn doc() -> Document {
    let flow = sec(
        "s1",
        SectionKind::Flow,
        vec![
            m("k", "k := 2"),
            region("p", RegionBody::Program(raw(&[("source", "return x^2 + k"), ("name", "f(x)")]))),
            m("y", "y := f(3)"),
            region("sol", RegionBody::Solve(raw(&[("source", "r := find(x)"), ("section", "sv")]))),
            m("z", "z := r + 1"),
        ],
    );
    let solve = sec("sv", SectionKind::Solve, vec![m("sv1", "x := 1"), m("sv2", "x^2 == k")]);
    Document { id: "d".into(), sections: vec![flow, solve], ..Default::default() }
}

fn num(r: &DocResults, id: &str) -> f64 {
    match r.regions.get(id).map(|e| &e.value) {
        Some(Value::Quantity { v, .. }) => *v,
        other => panic!("{id}: 수가 아님 {other:?}"),
    }
}

#[test]
fn integration_program_function_and_solve_block_feed_other_regions() {
    let r = evaluate_document(&doc(), &(), &UnitTable::builtin());
    assert!((num(&r, "y") - 11.0).abs() < 1e-12, "{:?}", r.regions.get("y"));
    assert!((num(&r, "z") - (2f64.sqrt() + 1.0)).abs() < 1e-6, "{:?}", r.regions.get("z"));
    // 구역 안 수식은 일반 수식으로 평가하지 않는다(오류 값), solve 영역은 구역에 있지 않아도 평가한다.
    for id in ["sv1", "sv2"] {
        assert!(matches!(r.regions.get(id).map(|e| &e.value), Some(Value::Error { code, .. }) if code == "unsupported"), "{id}");
    }
}

#[test]
fn integration_graph_edges_follow_program_and_solve_reads() {
    let units = UnitTable::builtin();
    let resolved = resolve_document(&doc(), &units);
    let graph = build_graph(&resolved);
    let order: Vec<&str> = graph.order.iter().map(|&i| resolved.regions[i].id.as_str()).collect();
    let at = |id: &str| order.iter().position(|r| *r == id).unwrap_or(usize::MAX);
    assert!(at("k") < at("p") && at("p") < at("y"), "{order:?}");
    assert!(at("k") < at("sol") && at("sol") < at("z"), "{order:?}");
    assert!(graph.cycles.is_empty());
}

#[test]
fn integration_engine_edits_reach_function_and_solve_block() {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc());
    engine.recompute_all(&(), &units);
    let set = |engine: &mut Engine, region: &str, source: &str| {
        engine.apply(EditOp::SetSource { region: region.into(), source: source.into() }, &(), &units).unwrap();
    };
    // k 를 바꾸면 호출처 범위의 자유변수라 f(3) 도, 구역 줄이 읽는 k 라 솔브 결과도 따라 바뀐다.
    set(&mut engine, "k", "k := 4");
    assert!((num(engine.results(), "y") - 13.0).abs() < 1e-12);
    assert!((num(engine.results(), "z") - 3.0).abs() < 1e-6, "{:?}", engine.results().regions.get("z"));
    // 구역 줄만 바꿔도(가정값 → 제약) solve 영역이 다시 풀린다.
    set(&mut engine, "sv2", "x^2 == 9");
    assert!((num(engine.results(), "z") - 4.0).abs() < 1e-6, "{:?}", engine.results().regions.get("z"));
    // 증분 결과는 전체 평가와 같다.
    let full = evaluate_document(engine.document(), &(), &units);
    for id in ["y", "z"] {
        assert_eq!(engine.results().regions.get(id), full.regions.get(id), "{id}");
    }
}

#[test]
fn edge_solve_section_missing_is_an_error_value() {
    let flow = sec("s1", SectionKind::Flow, vec![region("sol", RegionBody::Solve(raw(&[("source", "find(x)"), ("section", "nope")])))]);
    let r = evaluate_document(&Document { id: "d".into(), sections: vec![flow], ..Default::default() }, &(), &UnitTable::builtin());
    assert!(matches!(r.regions.get("sol").map(|e| &e.value), Some(Value::Error { code, .. }) if code == "section_not_found"));
}
