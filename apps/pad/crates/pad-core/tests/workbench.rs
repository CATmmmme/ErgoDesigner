//! 셀렉터 영역의 작업대 상태(`SelectorSpec.workbench`, R0716 ②-B): 엔진에 보내는 요청(`{"v":1,"facets":[…],"checks":[…]}`)과 그 의존성.
//! 정답은 설계안 3.3(요청 모양)과 핀 단위 환산 규칙(식 → 도구 단위 숫자)에서 나온다. 엔진은 가짜다.
use pad_core::{
    CachedSelector, Document, EditOp, Engine, Environment, Evaluation, Region, RegionBody, Section, SectionKind, SelectorEngine,
    SelectorSpec, ToolInfo, Value, evaluate_document,
};
use pad_units::UnitTable;
use serde_json::{Value as Json, json};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

const OK: &str = r#"{"ok":true,"verdict":"ok","complete":true,"verdict_label":"충족","verdict_color":"ok","headline":"가능","items":[{"key":"buckling","value":250.0,"unit":"N","status":"pass","value_state":"finite"}]}"#;

/// 가짜 엔진: 작업대 절이 있는 도구(`wb`)와 없는 도구(`plain`). 받은 입력을 모두 적는다.
struct Fake {
    calls: Mutex<Vec<(String, String)>>,
}

impl SelectorEngine for Fake {
    fn version(&self) -> String {
        "v1".into()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        let pins = BTreeMap::from([("mass_kg".to_owned(), "kg".to_owned()), ("stroke_mm".to_owned(), "mm".to_owned())]);
        matches!(tool_id, "wb" | "plain").then(|| ToolInfo { pins, catalog_sha256: Some("ab".into()), input_keys: None })
    }
    fn has_workbench(&self, tool_id: &str) -> bool {
        tool_id == "wb"
    }
    fn calc(&self, tool_id: &str, input: &str) -> Result<String, String> {
        self.calls.lock().map_err(|e| e.to_string())?.push((tool_id.into(), input.into()));
        Ok(OK.into())
    }
}

struct Env(Arc<Fake>);

impl Environment for Env {
    fn parallel_environment(&self) -> Option<&(dyn Environment + Sync)> {
        Some(self)
    }
    fn selector(&self) -> Option<&dyn SelectorEngine> {
        Some(&*self.0)
    }
    fn lookup(&self, _: &pad_parse::Name) -> Option<Value> {
        None
    }
}

fn fake() -> Arc<Fake> {
    Arc::new(Fake { calls: Mutex::new(Vec::new()) })
}

fn sent(f: &Fake, n: usize) -> Json {
    let calls = f.calls.lock().unwrap_or_else(|e| e.into_inner());
    serde_json::from_str(&calls[n].1).unwrap_or(Json::Null)
}

fn count(f: &Fake) -> usize {
    f.calls.lock().map(|c| c.len()).unwrap_or(0)
}

fn region(id: &str, tool: &str, workbench: &str) -> Region {
    Region {
        id: id.into(),
        calc_on: true,
        body: RegionBody::Selector(SelectorSpec {
            tool_id: tool.into(),
            inputs: vec![("mass_kg".into(), "mass".into())],
            workbench: workbench.into(),
            ..SelectorSpec::default()
        }),
        ..Default::default()
    }
}

fn math(id: &str, source: &str) -> Region {
    Region { id: id.into(), calc_on: true, body: RegionBody::Math { source: source.into() }, ..Default::default() }
}

fn doc(regions: Vec<Region>) -> Document {
    Document { id: "d".into(), sections: vec![Section { id: "s".into(), kind: SectionKind::Flow, regions, ..Section::default() }], ..Document::default() }
}

fn run(d: &Document, f: &Arc<Fake>) -> BTreeMap<String, Evaluation> {
    evaluate_document(d, &Env(f.clone()), &UnitTable::builtin()).regions
}

fn code(e: &Evaluation) -> String {
    match &e.value {
        Value::Error { code, .. } => code.to_string(),
        other => format!("오류가 아님: {other:?}"),
    }
}

const WB: &str = r#"{"facets":[
  {"key":"stroke_mm","text":"0.6 m","unit":"mm","mode":"min","label":"행정"},
  {"key":"mass_kg","text":"2 * mass","unit":"kg"},
  {"key":"lead_mm","text":"","unit":"mm"},
  {"key":"series","value":"BS"}
],"checks":["life","buckling"],"groups":{"x":1},"snapshot":{"model":"A"}}"#;

#[test]
fn facet_text_becomes_a_tool_unit_value_and_text_unit_are_stripped() {
    let f = fake();
    let r = run(&doc(vec![region("R", "wb", WB), math("mass", "mass := 100 kg")]), &f);
    let want = json!({"v": 1, "facets": [
        {"key": "stroke_mm", "mode": "min", "label": "행정", "value": 600},
        {"key": "mass_kg", "value": 200},
        {"key": "series", "value": "BS"}
    ], "checks": ["life", "buckling"]});
    // 엔진에는 기본 입력 + workbench. text 가 빈 칩은 조건이 아니라 빠지고, 값이 이미 있는 칩은 그대로 간다.
    assert_eq!(sent(&f, 0), json!({"mass_kg": 100, "workbench": want}));
    // 평가 결과는 요청을 그대로 지니고, 3D 도식·후보 그래프가 읽는 입력에는 workbench 가 없다.
    let e = &r["R"];
    assert_eq!(e.workbench.as_deref().and_then(|t| serde_json::from_str::<Json>(t).ok()), Some(want));
    assert_eq!(e.scene_inputs.as_deref().and_then(|t| serde_json::from_str::<Json>(t).ok()), Some(json!({"mass_kg": 100})));
}

#[test]
fn no_workbench_state_or_no_workbench_section_sends_nothing_extra() {
    // 상태가 비었으면(저장에도 키가 없다) 입력이 예전과 같다.
    let f = fake();
    let r = run(&doc(vec![region("R", "wb", ""), math("mass", "mass := 100 kg")]), &f);
    assert_eq!(sent(&f, 0), json!({"mass_kg": 100}));
    assert!(r["R"].workbench.is_none());
    // 도구에 작업대 절이 없으면 상태가 있어도 보내지 않는다(옛 엔진·팩 호환).
    let g = fake();
    let r = run(&doc(vec![region("R", "plain", WB), math("mass", "mass := 100 kg")]), &g);
    assert_eq!(sent(&g, 0), json!({"mass_kg": 100}));
    assert!(r["R"].workbench.is_none());
}

#[test]
fn facet_expressions_are_dependencies_of_the_region() {
    let f = fake();
    let env = Env(f.clone());
    let units = UnitTable::builtin();
    let wb = r#"{"facets":[{"key":"mass_kg","text":"2 * mass","unit":"kg"}],"checks":[]}"#;
    let mut engine = Engine::new(doc(vec![math("mass", "mass := 100 kg"), region("R", "wb", wb)]));
    engine.recompute_all(&env, &units);
    let at = |e: &Engine, id: &str| e.results().regions.get(id).and_then(|r| r.workbench.as_deref().map(str::to_owned));
    assert!(at(&engine, "R").is_some_and(|t| t.contains("200")));
    // 조건 식이 읽는 변수가 바뀌면 영역이 다시 계산되고 요청 값이 바뀐다 — 조건 식은 입력 핀과 같은 의존성이다.
    let _ = engine.apply(EditOp::SetSource { region: "mass".into(), source: "mass := 150 kg".into() }, &env, &units);
    assert!(at(&engine, "R").is_some_and(|t| t.contains("300")), "{:?}", at(&engine, "R"));
    let full = evaluate_document(engine.document(), &env, &units).regions;
    assert_eq!(engine.results().regions.get("R"), full.get("R"), "부분 재계산 = 전체 재계산");
}

#[test]
fn bad_workbench_state_and_unit_mismatch_are_region_errors_not_a_silent_drop() {
    let cases = [
        (r#"[1]"#, "bad_workbench"),
        (r#"{"facets":[3]}"#, "bad_workbench"),
        (r#"{"facets":[{"key":"stroke_mm","text":"0.6 m +","unit":"mm"}]}"#, "parse_error"),
        // 길이 조건에 질량 식 — 핀과 같은 단위 어긋남 오류.
        (r#"{"facets":[{"key":"stroke_mm","text":"mass","unit":"mm"}]}"#, "unit_mismatch"),
    ];
    for (wb, want) in cases {
        let f = fake();
        let r = run(&doc(vec![region("R", "wb", wb), math("mass", "mass := 100 kg")]), &f);
        assert_eq!(code(&r["R"]), want, "{wb}");
        assert_eq!(count(&f), 0, "{wb}: 틀린 조건은 엔진에 보내지 않는다");
    }
}

#[test]
fn cached_selector_delegates_has_workbench() {
    let cached = CachedSelector::new(Fake { calls: Mutex::new(Vec::new()) });
    assert!(cached.has_workbench("wb"));
    assert!(!cached.has_workbench("plain"));
    assert!(!cached.has_workbench("nope"));
}
