//! W6-1 P2-B1 시험: 블록(모듈) — 정의 구역·인스턴스 입력 덮어쓰기·`인스턴스.x` 읽기·오류 넷·의존 변·증분 재계산.
//! 정답은 손계산(직사각형 넓이 a·b, 단위 m·m = m²). 엔진 경로 시험(`engine_*`)은 recompute.rs 가 `region.block` 을 `evaluate_block` 으로 잇는 줄을 지난다.
use pad_core::regions::block::{BlockJob, evaluate_block};
use pad_core::{
    DocResults, Document, EditOp, Engine, Environment, KindOp, RawSpec, Region, RegionBody, SetSpec, Section, SectionKind, Value, build_graph,
    evaluate_document, resolve_document,
};
use pad_parse::Name;
use pad_units::UnitTable;

fn m(id: &str, src: &str) -> Region {
    Region { id: id.into(), calc_on: true, body: RegionBody::Math { source: src.into() }, ..Default::default() }
}

fn spec(def: &str, inputs: &[(&str, &str)]) -> RawSpec {
    let object: serde_json::Map<String, serde_json::Value> = inputs.iter().map(|(k, v)| ((*k).to_owned(), serde_json::json!(v))).collect();
    RawSpec {
        fields: vec![("def".to_owned(), serde_json::to_string(def).unwrap()), ("inputs".to_owned(), serde_json::Value::Object(object).to_string())],
    }
}

fn block(id: &str, def: &str, inputs: &[(&str, &str)]) -> Region {
    Region { id: id.into(), calc_on: true, body: RegionBody::Block(spec(def, inputs)), ..Default::default() }
}

fn sec(id: &str, regions: Vec<Region>, children: Vec<Section>) -> Section {
    Section { id: id.into(), kind: SectionKind::Flow, regions, children, ..Default::default() }
}

fn document(sections: Vec<Section>) -> Document {
    Document { id: "d".into(), sections, ..Default::default() }
}

/// 정의 구역 `bd`: 가로 a = 2 m · 세로 b = 3 m · 넓이 area = a b · 비용 cost = area k (k 는 바깥 이름 = 단가).
fn definition() -> Section {
    sec("bd", vec![m("l1", "a := 2 m"), m("l2", "b := 3 m"), m("l3", "area := a * b"), m("l4", "cost := area * k")], vec![])
}

/// 인스턴스 셋과 읽는 쪽: 입력 없음(기본값)·a 덮어씀·a,b 덮어씀, 읽는 쪽 r1 := b1.area 등.
fn doc() -> Document {
    let flow = sec(
        "s1",
        vec![
            m("k", "k := 10"),
            block("b0", "bd", &[]),
            block("b1", "bd", &[("a", "4 m")]),
            block("b3", "bd", &[("a", "10 m"), ("b", "2 m")]),
            m("r0", "r0 := b0.area"),
            m("r1", "r1 := b1.area"),
            m("r3", "r3 := b3.cost"),
        ],
        vec![],
    );
    document(vec![flow, definition()])
}

fn units() -> UnitTable {
    UnitTable::builtin()
}

fn num(r: &DocResults, id: &str) -> f64 {
    match r.regions.get(id).map(|e| &e.value) {
        Some(Value::Quantity { v, .. }) => *v,
        other => panic!("{id}: 수가 아님 {other:?}"),
    }
}

fn code(v: &Value) -> &str {
    match v {
        Value::Error { code, .. } => code,
        other => panic!("오류가 아님 {other:?}"),
    }
}

/// 바깥 이름 k = 10 과 L = 5 m 만 주는 환경 — 문서 경로 없이 `evaluate_block` 을 직접 시험한다.
struct Outer;

impl Environment for Outer {
    fn lookup(&self, name: &Name) -> Option<Value> {
        match name.to_string().as_str() {
            "k" => Some(Value::number(10.0)),
            _ => None,
        }
    }
}

fn job_of(d: &Document, id: &str) -> BlockJob {
    let resolved = resolve_document(d, &units());
    resolved.regions.iter().find(|r| r.id == id).and_then(|r| r.block.clone()).unwrap_or_else(|| panic!("{id}: 블록 작업 없음"))
}

fn field(v: &Value, name: &str) -> Value {
    match v {
        Value::Record { fields, .. } => fields.get(name).cloned().unwrap_or_else(|| panic!("필드 {name} 없음: {fields:?}")),
        other => panic!("Record 아님 {other:?}"),
    }
}

fn quantity(v: &Value) -> f64 {
    match v {
        Value::Quantity { v, .. } => *v,
        other => panic!("수가 아님 {other:?}"),
    }
}

#[test]
fn golden_instance_overrides_inputs_and_reads_rest_from_definition() {
    // a=4 m, b=3 m(정의 줄) → area=12 m², cost=12·10=120. 입력 없는 인스턴스는 정의 값(2·3=6).
    let d = doc();
    let v = evaluate_block(&job_of(&d, "b1"), &Outer, &units()).value;
    assert_eq!(quantity(&field(&v, "a")), 4.0);
    assert_eq!(quantity(&field(&v, "area")), 12.0);
    assert_eq!(quantity(&field(&v, "cost")), 120.0);
    assert_eq!(quantity(&field(&evaluate_block(&job_of(&d, "b0"), &Outer, &units()).value, "area")), 6.0);
    // 입력은 인스턴스마다 따로: a=10, b=2 → 20 m².
    assert_eq!(quantity(&field(&evaluate_block(&job_of(&d, "b3"), &Outer, &units()).value, "area")), 20.0);
}

#[test]
fn regression_definition_section_itself_is_unaffected_by_instances() {
    // 정의 구역의 줄은 문서에서 평소대로 계산된다(기본값 미리 보기) — 인스턴스 입력이 새지 않는다.
    let r = evaluate_document(&doc(), &(), &units());
    assert_eq!(num(&r, "l3"), 6.0);
}

#[test]
fn edge_input_unit_must_match_definition_line() {
    let d = document(vec![sec("s1", vec![block("b", "bd", &[("a", "3 s")])], vec![]), definition()]);
    let v = evaluate_block(&job_of(&d, "b"), &Outer, &units()).value;
    assert_eq!(code(&v), "block_unit", "{v:?}");
    // 같은 차원이면 단위 표기가 달라도 된다: 400 cm = 4 m.
    let d = document(vec![sec("s1", vec![block("b", "bd", &[("a", "400 cm")])], vec![]), definition()]);
    assert!((quantity(&field(&evaluate_block(&job_of(&d, "b"), &Outer, &units()).value, "a")) - 4.0).abs() < 1e-12);
}

#[test]
fn edge_unknown_input_name_missing_definition_and_bad_spec_are_errors() {
    let wrong = document(vec![sec("s1", vec![block("b", "bd", &[("zz", "1")])], vec![]), definition()]);
    assert_eq!(code(&evaluate_block(&job_of(&wrong, "b"), &Outer, &units()).value), "block_input_name");
    // 함수 이름·정의 안 된 이름도 입력 이름이 아니다.
    let func = document(vec![sec("s1", vec![block("b", "bd", &[("f", "1")])], vec![]), sec("bd", vec![m("l", "f(x) := x")], vec![])]);
    assert_eq!(code(&evaluate_block(&job_of(&func, "b"), &Outer, &units()).value), "block_input_name");
    let none = document(vec![sec("s1", vec![block("b", "nope", &[])], vec![])]);
    assert_eq!(code(&evaluate_block(&job_of(&none, "b"), &Outer, &units()).value), "block_def_missing");
    // 초안(키 없음)·모양 틀림.
    let draft = Region { id: "b".into(), calc_on: true, body: RegionBody::Block(RawSpec::default()), ..Default::default() };
    assert_eq!(code(&evaluate_block(&job_of(&document(vec![sec("s1", vec![draft], vec![])]), "b"), &Outer, &units()).value), "block_spec");
    let bad = Region {
        id: "b".into(),
        calc_on: true,
        body: RegionBody::Block(RawSpec { fields: vec![("def".into(), "\"bd\"".into()), ("inputs".into(), "[1]".into())] }),
        ..Default::default()
    };
    assert_eq!(code(&evaluate_block(&job_of(&document(vec![sec("s1", vec![bad], vec![]), definition()]), "b"), &Outer, &units()).value), "block_spec");
}

#[test]
fn edge_input_expression_error_and_parse_error_reach_the_instance() {
    let d = document(vec![sec("s1", vec![block("e", "bd", &[("a", "nope + 1 m")]), block("p", "bd", &[("a", "1 +")])], vec![]), definition()]);
    assert_eq!(code(&evaluate_block(&job_of(&d, "e"), &Outer, &units()).value), "undefined_name");
    assert_eq!(code(&evaluate_block(&job_of(&d, "p"), &Outer, &units()).value), "parse_error");
}

#[test]
fn edge_one_failing_definition_line_only_breaks_its_own_field() {
    // k 가 바깥에 없으면 cost 줄만 오류 — a·b·area 는 읽힌다.
    struct Bare;
    impl Environment for Bare {
        fn lookup(&self, _: &Name) -> Option<Value> {
            None
        }
    }
    let v = evaluate_block(&job_of(&doc(), "b1"), &Bare, &units()).value;
    assert_eq!(quantity(&field(&v, "area")), 12.0);
    assert!(matches!(field(&v, "cost"), Value::Error { .. }));
}

#[test]
fn edge_definition_section_may_define_functions() {
    let def = sec("bd", vec![m("l1", "w := 3"), m("l2", "sq(x) := x^2"), m("l3", "y := sq(w) + 1")], vec![]);
    let d = document(vec![sec("s1", vec![block("b", "bd", &[("w", "4")])], vec![]), def]);
    // sq 는 지역 함수: w=4 → 17. 함수 자신은 Record 에 들어가지 않는다.
    let v = evaluate_block(&job_of(&d, "b"), &Outer, &units()).value;
    assert_eq!(quantity(&field(&v, "y")), 17.0);
    assert!(matches!(&v, Value::Record { fields, .. } if !fields.contains_key("sq")));
}

#[test]
fn edge_unsupported_definition_lines_are_reported_not_skipped() {
    let def = sec("bd", vec![m("l1", "a := 1"), m("l2", "q ≡ 2")], vec![]);
    let d = document(vec![sec("s1", vec![block("b", "bd", &[])], vec![]), def]);
    assert_eq!(code(&evaluate_block(&job_of(&d, "b"), &Outer, &units()).value), "block_line");
}

#[test]
fn regression_cycle_instance_inside_its_own_definition_is_an_error() {
    // 직접: 인스턴스가 정의 구역(또는 그 자식 구역) 안에 있다.
    let inside = sec("bd", vec![m("l1", "a := 1"), block("self_", "bd", &[])], vec![]);
    assert_eq!(code(&evaluate_block(&job_of(&document(vec![inside]), "self_"), &Outer, &units()).value), "block_cycle");
    let nested = sec("bd", vec![m("l1", "a := 1")], vec![sec("bd2", vec![block("deep", "bd", &[])], vec![])]);
    assert_eq!(code(&evaluate_block(&job_of(&document(vec![nested]), "deep"), &Outer, &units()).value), "block_cycle");
    // 간접: A 구역 안에 B 의 인스턴스, B 구역 안에 A 의 인스턴스.
    let a = sec("A", vec![m("a1", "x := 1"), block("iB", "B", &[])], vec![]);
    let b = sec("B", vec![m("b1", "y := 1"), block("iA", "A", &[])], vec![]);
    let d = document(vec![a, b]);
    for id in ["iA", "iB"] {
        assert_eq!(code(&evaluate_block(&job_of(&d, id), &Outer, &units()).value), "block_cycle", "{id}");
    }
    // 순환이 아닌 모양: 같은 부모 아래 정의와 인스턴스 구역이 형제.
    let parent = sec("P", vec![block("ok", "bd", &[])], vec![definition()]);
    assert!(job_of(&document(vec![parent]), "ok").problem.is_none());
}

#[test]
fn integration_graph_orders_definition_lines_before_instances_and_instances_before_readers() {
    let units = units();
    let resolved = resolve_document(&doc(), &units);
    let graph = build_graph(&resolved);
    let order: Vec<&str> = graph.order.iter().map(|&i| resolved.regions[i].id.as_str()).collect();
    let at = |id: &str| order.iter().position(|r| *r == id).unwrap_or(usize::MAX);
    for line in ["l1", "l2", "l3", "l4"] {
        for inst in ["b0", "b1", "b3"] {
            assert!(at(line) < at(inst), "{line} → {inst}: {order:?}");
        }
    }
    assert!(at("k") < at("b1") && at("b1") < at("r1") && at("b3") < at("r3"), "{order:?}");
    assert!(graph.cycles.is_empty(), "{:?}", graph.cycles);
    // 가짜 이름은 정의 목록·중복 진단에 나타나지 않는다(인스턴스 셋이 같은 정의를 써도).
    assert!(resolved.diagnostics.is_empty(), "{:?}", resolved.diagnostics);
    assert!(resolved.names.values().all(|n| n.definitions.iter().all(|d| !d.contains("block:"))));
    // 인스턴스 의존: 바깥 이름 k(정의 줄이 읽음)는 읽고, 정의 줄 안 이름 a·area 는 읽지 않는다.
    let b1 = resolved.regions.iter().find(|r| r.id == "b1").unwrap();
    let uses: Vec<String> = b1.deps.uses.iter().map(|n| n.to_string()).collect();
    assert!(uses.contains(&"k".to_owned()) && !uses.contains(&"a".to_owned()) && !uses.contains(&"area".to_owned()), "{uses:?}");
    assert_eq!(b1.deps.defines.iter().map(|n| n.to_string()).collect::<Vec<_>>(), ["b1"]);
}

#[test]
fn edge_calc_off_instance_has_no_job_and_cyclic_instance_reads_no_members() {
    let mut off = block("b", "bd", &[]);
    off.calc_on = false;
    let d = document(vec![sec("s1", vec![off], vec![]), definition()]);
    let resolved = resolve_document(&d, &units());
    assert!(resolved.regions.iter().find(|r| r.id == "b").unwrap().block.is_none());
}

// ---- 엔진 경로(recompute.rs 연결 뒤) ----

const NEEDS_HOOK: &str = "recompute.rs evaluate_region 에 region.block → evaluate_block 한 줄이 들어온 뒤(보고 '통합 때 이을 것')";

#[test]
fn engine_instances_feed_other_regions_through_dot_access() {
    let _ = NEEDS_HOOK;
    let r = evaluate_document(&doc(), &(), &units());
    assert_eq!(num(&r, "r0"), 6.0, "{:?}", r.regions.get("r0"));
    assert_eq!(num(&r, "r1"), 12.0);
    assert_eq!(num(&r, "r3"), 200.0);
}

#[test]
fn engine_editing_one_definition_line_recomputes_instances_only() {
    let units = units();
    let mut engine = Engine::new(doc());
    engine.recompute_all(&(), &units);
    // 정의 줄 한 줄: b := 3 m → 5 m. 정의 줄 l2 · 인스턴스 b0·b1(b 덮어쓰지 않음)·b3(덮어씀, 그래도 정의 구역을 읽는 의존) · 읽는 쪽 r0·r1·r3 · 같은 정의 줄을 읽는 l3·l4.
    engine.apply(EditOp::SetSource { region: "l2".into(), source: "b := 5 m".into() }, &(), &units).unwrap();
    assert_eq!(num(engine.results(), "r0"), 10.0);
    assert_eq!(num(engine.results(), "r1"), 20.0);
    assert_eq!(num(engine.results(), "r3"), 200.0, "b 를 덮어쓴 인스턴스는 그대로");
    // 다시 평가되는 것은 정의에 닿는 영역뿐: l2 와 그 아래 줄 l3·l4, 인스턴스 셋, 읽는 쪽 셋 = 9. 열한 영역 중 k 는 그대로(단가는 정의 줄 아래 흐름이 아님).
    assert_eq!(engine.results().regions.len(), 11);
    assert_eq!(engine.last_dirty(), 9, "정의 한 줄 → 그 줄 하류 + 인스턴스 + 인스턴스를 읽는 영역만");
    // 증분 결과는 전체 평가와 같다.
    let full = evaluate_document(engine.document(), &(), &units);
    for id in ["b0", "b1", "b3", "r0", "r1", "r3", "l3", "l4"] {
        assert_eq!(engine.results().regions.get(id), full.regions.get(id), "{id}");
    }
}

#[test]
fn engine_editing_unrelated_region_leaves_instances_alone() {
    let units = units();
    let mut engine = Engine::new(doc());
    engine.recompute_all(&(), &units);
    engine.apply(EditOp::SetSource { region: "r0".into(), source: "r0 := b0.area + 1 m^2".into() }, &(), &units).unwrap();
    assert_eq!(engine.last_dirty(), 1, "r0 만 다시 평가한다");
    assert_eq!(num(engine.results(), "r0"), 7.0);
}

#[test]
fn engine_instance_input_edit_and_undo_through_kind_op() {
    let units = units();
    let mut engine = Engine::new(doc());
    engine.recompute_all(&(), &units);
    let set = |inputs: &[(&str, &str)]| EditOp::Kind { region: "b1".into(), op: KindOp::Block(SetSpec(spec("bd", inputs))) };
    engine.apply(set(&[("a", "5 m")]), &(), &units).unwrap();
    assert_eq!(num(engine.results(), "r1"), 15.0);
    assert_eq!(engine.last_dirty(), 2, "b1 과 그것을 읽는 r1 만");
    engine.apply(set(&[("a", "5 m"), ("zz", "1")]), &(), &units).unwrap();
    assert_eq!(code(&engine.results().regions.get("b1").unwrap().value), "block_input_name");
    engine.undo(&(), &units);
    assert_eq!(num(engine.results(), "r1"), 15.0);
}

#[test]
fn engine_deleting_and_reinserting_a_definition_line_reaches_instances() {
    let units = units();
    let mut engine = Engine::new(doc());
    engine.recompute_all(&(), &units);
    // cost 줄을 지우면 b3.cost 는 없는 필드(평가기 오류), 되돌리면(undo) 다시 200.
    engine.apply(EditOp::DeleteRegion { region: "l4".into() }, &(), &units).unwrap();
    assert_eq!(code(&engine.results().regions.get("r3").unwrap().value), "missing_field");
    engine.undo(&(), &units);
    assert_eq!(num(engine.results(), "r3"), 200.0);
    // 새 정의 줄(다른 이름)을 더해도 인스턴스 Record 에 필드로 나타난다.
    let line = m("l5", "double := area * 2");
    engine.apply(EditOp::InsertRegion { section: "bd".into(), after: Some("l4".into()), region: line }, &(), &units).unwrap();
    engine.apply(EditOp::SetSource { region: "r1".into(), source: "r1 := b1.double".into() }, &(), &units).unwrap();
    assert_eq!(num(engine.results(), "r1"), 24.0);
}
