//! W4-8 X8 시험: 계산 옵션(자동 계산 끔)·지금 계산·전체 다시·계산 중지·휘발 함수 `time`·값 고정·시스템 변수.
use pad_core::{
    Document, EditOp, Engine, Environment, Evaluation, Region, RegionBody, Section, SectionKind, Value, evaluate_document,
};
use pad_parse::Name;
use pad_units::{Axis, Dim, UnitTable};
use std::{
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    time::{Duration, Instant},
};

fn doc(sources: &[(&str, &str)]) -> Document {
    Document {
        id: "doc".into(),
        sections: vec![Section {
            id: "flow".into(),
            kind: SectionKind::Flow,
            regions: sources
                .iter()
                .map(|(id, source)| Region {
                    id: (*id).into(),
                    calc_on: true,
                    body: RegionBody::Math { source: (*source).into() },
                    ..Default::default()
                })
                .collect(),
            ..Section::default()
        }],
        ..Document::default()
    }
}

fn engine(sources: &[(&str, &str)]) -> (Engine, UnitTable) {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc(sources));
    engine.recompute_all(&(), &units);
    (engine, units)
}

fn set(region: &str, source: &str) -> EditOp {
    EditOp::SetSource { region: region.into(), source: source.into() }
}

fn value(engine: &Engine, id: &str) -> Value {
    engine.results().regions[id].value.clone()
}

fn number(engine: &Engine, id: &str) -> f64 {
    match value(engine, id) {
        Value::Quantity { v, .. } => v,
        other => panic!("{id}: {other:?}"),
    }
}

fn code(e: &Evaluation) -> &str {
    match &e.value {
        Value::Error { code, .. } => code,
        other => panic!("오류가 아님: {other:?}"),
    }
}

/// 증분 결과 == 같은 문서의 전체 평가.
fn same_as_full(engine: &Engine) {
    let full = evaluate_document(engine.document(), &(), &UnitTable::builtin());
    assert_eq!(engine.results().regions, full.regions);
}

// ---- 휘발 함수 ----

#[test]
fn regression_time_is_reevaluated_only_by_full_recompute() {
    let (mut engine, units) = engine(&[("a", "a := 1"), ("t", "t := time(0)"), ("u", "u := t")]);
    let first = number(&engine, "t");
    std::thread::sleep(Duration::from_millis(5));

    engine.apply(set("a", "a := 2"), &(), &units).unwrap();
    assert_eq!(engine.last_dirty(), 1, "a 만 다시 평가한다");
    assert_eq!(number(&engine, "t"), first);
    assert_eq!(number(&engine, "u"), first);

    engine.recompute_all(&(), &units);
    assert!(number(&engine, "t") > first, "전체 다시 계산이 time 을 다시 평가한다");
    assert_eq!(number(&engine, "u"), number(&engine, "t"));
}

#[test]
fn regression_volatile_regions_lists_direct_time_callers_only() {
    let (engine, _) = engine(&[("a", "a := 1"), ("t", "t := time(a)"), ("u", "u := t + 1 s")]);
    assert_eq!(engine.volatile_regions(), ["t"]);
}

#[test]
fn edge_user_function_named_time_is_not_volatile() {
    let (engine, _) = engine(&[("f", "time(x) := x + 1"), ("t", "t := time(1)")]);
    assert!(engine.volatile_regions().is_empty());
    assert_eq!(number(&engine, "t"), 2.0);
}

#[test]
fn edge_time_needs_exactly_one_argument() {
    let (engine, _) = engine(&[("t", "t := time()")]);
    assert_eq!(code(&engine.results().regions["t"]), "arity_error");
}

/// 골든: PTC Mathcad Prime 12 "Timing Execution"(timing_execution.html) — time(z) 는 상대 시스템 시간이고 z 는 값에 영향이 없다.
/// 두 번 부른 값의 차이가 실행 시간이므로 단조 증가해야 한다(t1 이 인수로 t0 을 읽어 평가 순서가 정해진다 — 서로 독립인 영역은 병렬이라 순서가 없다). 단위는 `[사용자 2026-11-09]` 초.
#[test]
fn golden_time_is_monotonic_seconds_and_ignores_argument() {
    let (engine, _) = engine(&[("t0", "t0 := time(0)"), ("t1", "t1 := time(t0)"), ("d", "d := t1 - t0")]);
    let Value::Quantity { meta, .. } = value(&engine, "t1") else { panic!("시간이 아님") };
    assert_eq!(meta.dim, Dim::base(Axis::Time));
    assert!(number(&engine, "d") >= 0.0);
}

// ---- 계산 옵션: 자동 계산 끔 ----

#[test]
fn regression_manual_mode_defers_evaluation_until_calculate_now() {
    let (mut engine, units) = engine(&[("a", "a := 2"), ("b", "b := a*3")]);
    engine.set_manual(true, &(), &units);
    engine.apply(set("a", "a := 10"), &(), &units).unwrap();
    assert!(engine.stale());
    assert_eq!(number(&engine, "b"), 6.0, "편집해도 평가하지 않는다");
    assert_eq!(engine.document().sections[0].regions[0].body, RegionBody::Math { source: "a := 10".into() });

    engine.calculate_now(&(), &units);
    assert!(!engine.stale());
    assert_eq!(number(&engine, "b"), 30.0);
    same_as_full(&engine);
}

#[test]
fn regression_turning_auto_back_on_calculates_pending_edits() {
    let (mut engine, units) = engine(&[("a", "a := 2"), ("b", "b := a*3")]);
    engine.set_manual(true, &(), &units);
    engine.apply(set("a", "a := 4"), &(), &units).unwrap();
    engine.apply(set("b", "b := a*5"), &(), &units).unwrap();
    engine.set_manual(false, &(), &units);
    assert_eq!(number(&engine, "b"), 20.0);
    same_as_full(&engine);
    // 이어지는 편집은 다시 증분이다.
    engine.apply(set("a", "a := 1"), &(), &units).unwrap();
    assert_eq!(number(&engine, "b"), 5.0);
    same_as_full(&engine);
}

#[test]
fn edge_manual_mode_undo_and_structural_edits_pile_up_correctly() {
    let (mut engine, units) = engine(&[("a", "a := 2"), ("b", "b := a*3")]);
    engine.set_manual(true, &(), &units);
    engine.apply(set("a", "a := 7"), &(), &units).unwrap();
    engine.apply(EditOp::DeleteRegion { region: "b".into() }, &(), &units).unwrap();
    engine.undo(&(), &units).unwrap();
    engine.apply(set("a", "a := 8"), &(), &units).unwrap();
    assert_eq!(number(&engine, "b"), 6.0);
    engine.calculate_now(&(), &units);
    assert_eq!(number(&engine, "b"), 24.0);
    same_as_full(&engine);
}

#[test]
fn edge_manual_mode_still_applies_text_and_page_edits() {
    let (mut engine, units) = engine(&[("a", "a := 2")]);
    engine.set_manual(true, &(), &units);
    engine.apply(EditOp::SetPage { orientation: pad_core::Orientation::Landscape }, &(), &units).unwrap();
    assert!(!engine.stale(), "용지 방향은 계산에 들지 않는다");
}

#[test]
fn edge_full_recompute_in_manual_mode_clears_pending() {
    let (mut engine, units) = engine(&[("a", "a := 2"), ("b", "b := a*3")]);
    engine.set_manual(true, &(), &units);
    engine.apply(set("a", "a := 3"), &(), &units).unwrap();
    engine.recompute_all(&(), &units);
    assert!(!engine.stale());
    assert!(engine.manual(), "전체 다시 계산이 수동 상태를 풀지 않는다");
    assert_eq!(number(&engine, "b"), 9.0);
}

// ---- 계산 중지 ----

struct Stop<'a>(&'a AtomicBool);

impl Environment for Stop<'_> {
    fn cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
    fn lookup(&self, _: &Name) -> Option<Value> {
        None
    }
}

/// 몇 번째 확인에서 중지가 눌렸는지 센다 — 결정적.
struct StopAfter(AtomicUsize, usize);

impl Environment for StopAfter {
    fn cancelled(&self) -> bool {
        self.0.fetch_add(1, Ordering::Relaxed) >= self.1
    }
    fn lookup(&self, _: &Name) -> Option<Value> {
        None
    }
}

const HEAVY: &str = "h := integrate(sin(t), t, 0, 1000000)";

#[test]
fn regression_cancel_stops_evaluation_and_next_compute_is_full() {
    let units = UnitTable::builtin();
    let env = StopAfter(AtomicUsize::new(0), 30);
    let mut engine = Engine::new(doc(&[("a", "a := 2"), ("h", HEAVY)]));
    engine.recompute_all(&env, &units);
    assert!(env.0.load(Ordering::Relaxed) < 2000, "중지를 눌렀는데 평가가 계속 확인 없이 돌았다");
    assert_eq!(code(&engine.results().regions["h"]), "cancelled");

    // 중지 뒤 결과는 재사용하지 않는다: 다음 편집이 낡은 '중지됨' 값을 남기지 않고 전체 평가와 같아진다.
    engine.apply(set("h", "h := 5"), &(), &units).unwrap();
    assert_eq!(number(&engine, "h"), 5.0);
    same_as_full(&engine);
}

#[test]
fn edge_cancel_flag_set_from_another_thread_stops_within_a_bounded_time() {
    let units = UnitTable::builtin();
    let flag = AtomicBool::new(false);
    let mut engine = Engine::new(doc(&[("h", "h := sum(i, i, 1, 100000000)")]));
    let (stopped, elapsed) = std::thread::scope(|scope| {
        let handle = scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(20));
            flag.store(true, Ordering::Relaxed);
            Instant::now()
        });
        engine.recompute_all(&Stop(&flag), &units);
        let finished = Instant::now();
        let stopped = handle.join().unwrap();
        (stopped, finished.saturating_duration_since(stopped))
    });
    let _ = stopped;
    assert_eq!(code(&engine.results().regions["h"]), "cancelled");
    // 확인 간격은 약 1 ms 분량이지만 느린 시험 PC 를 위해 넉넉히 둔다.
    assert!(elapsed < Duration::from_millis(1000), "{elapsed:?}");
}

// ---- 값 고정 ----

#[test]
fn regression_capture_freezes_value_and_undo_unfreezes() {
    let (mut engine, units) = engine(&[("a", "a := 2"), ("b", "b := a*3 m")]);
    let op = engine.capture_op("b").unwrap();
    engine.apply(op, &(), &units).unwrap();
    let before = number(&engine, "b");

    engine.apply(set("a", "a := 100"), &(), &units).unwrap();
    assert_eq!(number(&engine, "b"), before, "고정한 영역은 의존이 바뀌어도 그대로");
    assert_eq!(number(&engine, "a"), 100.0);

    // 고정 풀기 = 고정 op 를 되돌리기 (사이의 a 편집을 먼저 되돌린다).
    engine.undo(&(), &units).unwrap();
    engine.undo(&(), &units).unwrap();
    engine.apply(set("a", "a := 100"), &(), &units).unwrap();
    assert_eq!(number(&engine, "b"), 300.0, "고정을 풀면 다시 의존을 따른다");
    same_as_full(&engine);
}

#[test]
fn golden_capture_is_lossless_and_keeps_dimension() {
    // 0.1+0.2 = 0.30000000000000004(IEEE 754 배정밀도): 둥글리지 않고 그대로 굳어야 한다.
    let (mut engine, units) = engine(&[("x", "x := 0.1 + 0.2"), ("f", "f := 5 / (2 s)"), ("g", "g := 4 N*m"), ("small", "small := 1.5e-7"), ("big", "big := 2e20")]);
    for id in ["x", "f", "g", "small", "big"] {
        let before = value(&engine, id);
        let op = engine.capture_op(id).unwrap();
        engine.apply(op, &(), &units).unwrap();
        assert_eq!(value(&engine, id), before, "{id}: {:?}", engine.document().sections[0].regions);
    }
    let sources: Vec<_> = engine.document().sections[0]
        .regions
        .iter()
        .map(|r| match &r.body {
            RegionBody::Math { source } => source.clone(),
            _ => String::new(),
        })
        .collect();
    assert_eq!(sources[0], "x := 0.30000000000000004");
    assert_eq!(sources[1], "f := 2.5*(1/s)");
    assert_eq!(sources[3], "small := 1.5e-7");
    assert_eq!(sources[4], "big := 2e20");
}

#[test]
fn edge_capture_refuses_what_it_cannot_freeze() {
    let (mut engine, units) = engine(&[("a", "a := 2"), ("e", "a + 1 ="), ("m", "m := [1, 2]"), ("z", "z := 1 + 2i"), ("w", "w := \"hi\""), ("f", "f(x) := x + a"), ("deg", "deg := 30 deg")]);
    for id in ["e", "m", "z", "w", "f", "deg", "nope"] {
        assert!(engine.capture_op(id).is_err(), "{id}");
    }
    engine.set_manual(true, &(), &units);
    engine.apply(set("a", "a := 3"), &(), &units).unwrap();
    assert!(engine.capture_op("a").is_err(), "계산하지 않은 편집이 있으면 고정하지 않는다");
}

// ---- 시스템 변수 ----

#[test]
fn regression_system_variables_report_defaults_and_defining_region() {
    let (engine, _) = engine(&[("o", "ORIGIN := 1"), ("a", "a := 2")]);
    let vars = engine.system_variables();
    let by = |name: &str| vars.iter().find(|v| v.name == name).unwrap().clone();
    assert_eq!(by("ORIGIN").region.as_deref(), Some("o"));
    assert_eq!(by("ORIGIN").default, Some(0.0));
    assert_eq!(by("TOL").region, None);
    assert_eq!(by("TOL").default, Some(0.001));
    assert_eq!(by("PRNCOLWIDTH").default, None);
}
