//! W6 통합 2단계 — include·frozen 영역을 엔진에 연결한 시험(x12b·x6 검토 5번).
//! include: 호스트가 읽어 둔 정의 글(defs)이나 저장값(values)이 아래 영역의 이름이 된다. 순환·깊이·읽기 오류는 그 영역의 오류다.
//! frozen: 배포용 사본의 정적 영역이 정의한 이름을 아래 일반 영역이 그대로 읽는다(값이 null 이면 `protected_value`).
use pad_core::regions::include::Loaded;
use pad_core::{Document, Engine, RawSpec, Region, RegionBody, Section, SectionKind, Value};
use pad_units::UnitTable;

fn m(id: &str, src: &str) -> Region {
    Region { id: id.into(), body: RegionBody::Math { source: src.into() }, ..Default::default() }
}

fn include(id: &str, path: &str, mode: &str, cached: Option<&str>) -> Region {
    let mut fields = vec![("path".to_owned(), format!("{path:?}")), ("mode".to_owned(), format!("{mode:?}"))];
    if let Some(c) = cached {
        fields.push(("cached_at".to_owned(), c.to_owned()));
    }
    Region { id: id.into(), body: RegionBody::Include(RawSpec { fields }), ..Default::default() }
}

fn frozen(id: &str, values: &str) -> Region {
    let fields = vec![
        ("kind".to_owned(), "\"math\"".to_owned()),
        ("sha256".to_owned(), format!("\"{}\"", "a".repeat(64))),
        ("result".to_owned(), r#"{"text":"2 m"}"#.to_owned()),
        ("values".to_owned(), values.to_owned()),
    ];
    Region { id: id.into(), body: RegionBody::Frozen(RawSpec { fields }), ..Default::default() }
}

fn doc(regions: Vec<Region>) -> Document {
    Document { id: "d".into(), sections: vec![Section { id: "s".into(), kind: SectionKind::Flow, regions, ..Default::default() }], ..Default::default() }
}

fn loaded(path: &str, lines: Result<Vec<&str>, &str>) -> Loaded {
    Loaded { path: path.into(), lines: lines.map(|l| l.into_iter().map(str::to_owned).collect()).map_err(str::to_owned) }
}

fn run(engine: &mut Engine) {
    engine.recompute_all(&(), &UnitTable::builtin());
}

fn value(engine: &Engine, id: &str) -> Value {
    engine.results().regions.get(id).map(|e| e.value.clone()).unwrap_or_else(|| Value::number(f64::NAN))
}

fn quantity(v: &Value) -> Option<f64> {
    match v {
        Value::Quantity { v, .. } => Some(*v),
        _ => None,
    }
}

fn is_error(v: &Value) -> bool {
    matches!(v, Value::Error { .. })
}

#[test]
fn golden_include_defs_feed_regions_below() {
    let mut engine = Engine::new(doc(vec![include("inc", "b.odpad", "defs", None), m("y", "y := a + b")]));
    run(&mut engine);
    assert!(is_error(&value(&engine, "y")), "읽기 전에는 a 가 정의되지 않았다");
    assert!(engine.set_include("inc", Some(loaded("b.odpad", Ok(vec!["a := 2", "b := a * 3"])))));
    run(&mut engine);
    assert_eq!(quantity(&value(&engine, "y")), Some(8.0), "a=2, b=6");
    assert!(!is_error(&value(&engine, "inc")));
    assert!(!engine.set_include("inc", Some(loaded("b.odpad", Ok(vec!["a := 2", "b := a * 3"])))), "같은 내용은 바뀐 것이 아니다");
}

#[test]
fn regression_include_lines_change_recomputes_downstream() {
    let mut engine = Engine::new(doc(vec![include("inc", "b.odpad", "defs", None), m("y", "y := a + 1")]));
    engine.set_include("inc", Some(loaded("b.odpad", Ok(vec!["a := 2"]))));
    run(&mut engine);
    assert_eq!(quantity(&value(&engine, "y")), Some(3.0));
    engine.set_include("inc", Some(loaded("b.odpad", Ok(vec!["a := 10"]))));
    run(&mut engine);
    assert_eq!(quantity(&value(&engine, "y")), Some(11.0), "같은 영역 지문이라도 가져온 줄이 바뀌면 다시 계산한다");
    let before = value(&engine, "inc");
    engine.set_include("inc", Some(loaded("b.odpad", Ok(vec!["a := 10", "b := 1"]))));
    run(&mut engine);
    assert_ne!(value(&engine, "inc"), before, "include 영역의 결과 글(줄 수)도 새로 계산된다");
}

#[test]
fn edge_include_read_error_is_that_regions_error_and_doc_still_computes() {
    let mut engine = Engine::new(doc(vec![m("z", "z := 4"), include("inc", "b.odpad", "defs", None), m("y", "y := z + 1")]));
    engine.set_include("inc", Some(loaded("b.odpad", Err("include 순환: 'b.odpad' 이(가) 이미 포함되는 중입니다"))));
    run(&mut engine);
    let Value::Error { msg, .. } = value(&engine, "inc") else { panic!("include 영역이 오류여야 한다") };
    assert!(msg.contains("순환"), "{msg}");
    assert_eq!(quantity(&value(&engine, "y")), Some(5.0), "다른 영역은 그대로 계산된다");
}

#[test]
fn edge_include_stale_load_for_other_path_is_ignored() {
    let mut engine = Engine::new(doc(vec![include("inc", "new.odpad", "defs", None), m("y", "y := a")]));
    engine.set_include("inc", Some(loaded("old.odpad", Ok(vec!["a := 2"]))));
    run(&mut engine);
    assert!(is_error(&value(&engine, "y")), "경로가 바뀐 뒤에는 옛 경로에서 읽은 정의를 쓰지 않는다");
}

#[test]
fn golden_include_values_mode_uses_saved_values_without_host_load() {
    let cached = r#"{"at":"2026-11-13T00:00:00Z","values":{"a":"(2e0 m)"}}"#;
    let mut engine = Engine::new(doc(vec![include("inc", "b.odpad", "values", Some(cached)), m("y", "y := a * 2")]));
    run(&mut engine);
    assert_eq!(quantity(&value(&engine, "y")), Some(4.0));
    let mut none = Engine::new(doc(vec![include("inc", "b.odpad", "values", None), m("y", "y := a * 2")]));
    run(&mut none);
    assert!(is_error(&value(&none, "y")), "저장값이 없으면 정의가 없다");
}

#[test]
fn edge_include_bad_spec_is_region_error() {
    let mut engine = Engine::new(doc(vec![include("inc", "../x.odpad", "defs", None)]));
    run(&mut engine);
    assert!(is_error(&value(&engine, "inc")));
}

#[test]
fn edge_include_calc_off_region_defines_nothing() {
    let mut off = include("inc", "b.odpad", "defs", None);
    off.calc_on = false;
    let mut engine = Engine::new(doc(vec![off, m("y", "y := a")]));
    engine.set_include("inc", Some(loaded("b.odpad", Ok(vec!["a := 2"]))));
    run(&mut engine);
    assert!(is_error(&value(&engine, "y")));
}

#[test]
fn golden_x6_frozen_defines_names_below_regions_read() {
    // 검토 5: 다시 연 배포용 사본의 정적 영역이 정의한 이름을 아래 영역이 읽는다.
    let mut engine = Engine::new(doc(vec![frozen("f", r#"{"x":"2 m"}"#), m("y", "y := x * 3")]));
    run(&mut engine);
    assert_eq!(quantity(&value(&engine, "y")), Some(6.0));
    let mut engine = Engine::new(doc(vec![frozen("f", r#"{"x":null}"#), m("y", "y := x * 3")]));
    run(&mut engine);
    let Value::Error { code, .. } = value(&engine, "y") else { panic!("읽을 수 없는 값은 오류여야 한다") };
    assert_eq!(code, "protected_value");
}

// Codex w6-int 1차 4번: 풀린 정의 줄의 id(`inc#0`)가 문서의 실제 영역 id 와 겹치면 결과 캐시를 나눠 써서 증분 계산이 틀어졌다.
#[test]
fn regression_include_line_id_never_collides_with_real_region_id() {
    use pad_core::EditOp;
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc(vec![include("inc", "b.odpad", "defs", None), m("inc#0", "y := 100"), m("z", "z := x + y")]));
    engine.set_include("inc", Some(loaded("b.odpad", Ok(vec!["x := 2"]))));
    run(&mut engine);
    assert_eq!(quantity(&value(&engine, "z")), Some(102.0));
    assert_eq!(quantity(&value(&engine, "inc#0")), Some(100.0), "실제 영역의 결과는 자기 것");
    engine.apply(EditOp::SetSource { region: "z".into(), source: "z := x + y + 1".into() }, &(), &units).unwrap();
    assert_eq!(quantity(&value(&engine, "z")), Some(103.0), "증분 계산도 가상 x(2)와 실제 y(100)를 섞지 않는다");
    assert_eq!(quantity(&value(&engine, "inc#0")), Some(100.0));
}
