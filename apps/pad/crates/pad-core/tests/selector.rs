//! 셀렉터 영역 계약 시험(design-plan 5절, 지시서 p1-g2).
//! 엔진은 가짜다. 정답은 계획 5절의 대응표와 셀렉터 결과 계약(`webapp/py/tools/ballscrew.py` 머리말의
//! calc 결과 키: ok·verdict·complete·items[key,value,allowed,unit,status,value_state])에서 나온다.
//! 항목 값·단위는 그 계약 예(볼나사 한 사례)의 모양을 따른 입력이고, 기대값은 단위 정의(1 min = 60 s, 1 h = 3600 s)에서 센다.
use pad_core::{
    CachedSelector, Document, EditOp, Engine, Environment, Evaluation, Region, RegionBody, Section, SectionKind,
    SelectorEngine, SelectorPins, SelectorSpec, ToolInfo, Validity, Value, current_pins, evaluate_document,
};
use pad_units::UnitTable;
use serde_json::{Value as Json, json};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex},
};

/// 가짜 엔진: 순서대로 답을 꺼내 주고(마지막 답은 반복) 받은 입력을 모두 적어 둔다.
struct Fake {
    tools: BTreeMap<String, ToolInfo>,
    version: Mutex<String>,
    replies: Mutex<VecDeque<Result<String, String>>>,
    calls: Mutex<Vec<(String, String)>>,
}

impl Fake {
    fn set_version(&self, v: &str) {
        *self.version.lock().unwrap_or_else(|e| e.into_inner()) = v.into();
    }
    fn new(replies: Vec<Result<String, String>>) -> Arc<Self> {
        // 단위 글은 셀렉터 도구 명세(tool.json inputs[].unit)에 실제로 있는 철자다.
        let pins = [
            ("mass_kg", "kg"), ("speed_m_s", "m/s"), ("stroke_mm", "mm"), ("mu", ""), ("orientation", ""), ("vibration_or_impact", ""),
            ("cycles_per_min", "회/min"), ("n_rpm", "min⁻¹"), ("rpm", "RPM"), ("small_teeth", "T"), ("starts", "회"), ("holding_mNm", "mNm"),
            ("time_s", "sec"), ("lh_hours", "시간"), ("hardness_HRC", "HRC"), ("n1_cpm", "cpm"), ("required_life_rev", "rev."), ("model", ""),
            ("angle_deg", "°"), ("ratio_pct", "%"), ("bm_E_MPa", "MPa"),
        ]
            .into_iter()
            .map(|(k, u)| (k.to_owned(), u.to_owned()))
            .collect();
        // 입력 계약의 키: 볼나사는 series·model, LM가이드는 series 가 아니라 series_filter(도구 모듈 WEB_KEYS 모양).
        let keys = |ks: &[&str]| Some(ks.iter().map(|k| (*k).to_owned()).collect());
        let info = ToolInfo { pins, catalog_sha256: Some("cafe".into()), input_keys: keys(&["model", "series", "mass_kg"]) };
        let lm = ToolInfo { pins: BTreeMap::new(), catalog_sha256: None, input_keys: keys(&["model", "series_filter"]) };
        Arc::new(Self {
            tools: BTreeMap::from([("ballscrew".to_owned(), info), ("lmguide".to_owned(), lm), ("old".to_owned(), ToolInfo::default())]),
            version: Mutex::new("v1".into()),
            replies: Mutex::new(replies.into()),
            calls: Mutex::new(Vec::new()),
        })
    }
    fn count(&self) -> usize {
        self.calls.lock().map(|c| c.len()).unwrap_or(0)
    }
    fn sent(&self, n: usize) -> Json {
        let calls = self.calls.lock().unwrap_or_else(|e| e.into_inner());
        serde_json::from_str(&calls[n].1).expect("보낸 입력은 JSON")
    }
}

impl SelectorEngine for Fake {
    fn version(&self) -> String {
        self.version.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        self.tools.get(tool_id).cloned()
    }
    fn calc(&self, tool_id: &str, input: &str) -> Result<String, String> {
        self.calls.lock().unwrap_or_else(|e| e.into_inner()).push((tool_id.into(), input.into()));
        let mut replies = self.replies.lock().unwrap_or_else(|e| e.into_inner());
        if replies.len() > 1 { replies.pop_front().unwrap_or(Err("답 없음".into())) } else { replies.front().cloned().unwrap_or(Err("답 없음".into())) }
    }
}

/// 같은 가짜 엔진을 여러 곳에서 쓰기 위한 껍데기(Arc 에는 트레이트를 직접 달 수 없다).
struct Shared(Arc<Fake>);
impl SelectorEngine for Shared {
    fn version(&self) -> String {
        self.0.version()
    }
    fn tool(&self, t: &str) -> Option<ToolInfo> {
        self.0.tool(t)
    }
    fn calc(&self, t: &str, i: &str) -> Result<String, String> {
        self.0.calc(t, i)
    }
}

struct Env(Option<Arc<Fake>>);
impl Environment for Env {
    fn parallel_environment(&self) -> Option<&(dyn Environment + Sync)> {
        Some(self)
    }
    fn selector(&self) -> Option<&dyn SelectorEngine> {
        self.0.as_deref().map(|e| e as &dyn SelectorEngine)
    }
    fn lookup(&self, _: &pad_parse::Name) -> Option<Value> {
        None
    }
}

fn item(key: &str, value: Json, allowed: Json, unit: &str, status: &str, state: &str) -> Json {
    json!({"key": key, "name": key, "value": value, "allowed": allowed, "unit": unit, "status": status, "value_state": state, "required": status != "info"})
}

/// 계약 모양의 calc 결과 글(볼나사 한 사례의 항목 모양).
fn reply(complete: bool, verdict: &str) -> Result<String, String> {
    Ok(json!({
        "ok": true, "model": "BNK 1408", "verdict": verdict, "complete": complete,
        "verdict_label": "충족", "verdict_color": "ok", "headline": "사용할 수 있습니다",
        "items": [
            item("buckling", json!(250.0), json!(4362.2), "N", "pass", "finite"),
            item("rpm", json!(3750.0), json!(4740.0), "min⁻¹", "pass", "finite"),
            item("static_safety", json!(23.2), json!(2.0), "", "pass", "finite"),
            item("life", json!(7200.0), json!(null), "h", "info", "finite"),
            item("pending_item", json!(null), json!(null), "N", "pending", "pending"),
        ],
        "pending": [], "cautions": [], "notes": [], "error": null
    })
    .to_string())
}

fn selector(id: &str, tool: &str, inputs: &[(&str, &str)], pins: Option<SelectorPins>) -> Region {
    Region {
        id: id.into(),
        calc_on: true, show_steps: false,
        body: RegionBody::Selector(SelectorSpec {
            tool_id: tool.into(),
            inputs: inputs.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect(),
            pins,
            ..SelectorSpec::default()
        }),
        extra: String::new(),
        ..Default::default()
    }
}

fn math(id: &str, source: &str) -> Region {
    Region { id: id.into(), calc_on: true, show_steps: false, body: RegionBody::Math { source: source.into() }, extra: String::new(), ..Default::default() }
}

fn doc(regions: Vec<Region>) -> Document {
    Document { id: "d".into(), sections: vec![Section { id: "s".into(), kind: SectionKind::Flow, regions, ..Section::default() }], ..Document::default() }
}

fn run(d: &Document, fake: &Arc<Fake>) -> BTreeMap<String, Evaluation> {
    evaluate_document(d, &Env(Some(fake.clone())), &UnitTable::builtin()).regions
}

fn si(e: &Evaluation) -> f64 {
    match &e.value {
        Value::Quantity { v, .. } => *v,
        other => panic!("수치가 아님: {other:?}"),
    }
}

fn code(e: &Evaluation) -> &str {
    match &e.value {
        Value::Error { code, .. } => code,
        other => panic!("오류가 아님: {other:?}"),
    }
}

fn base_doc() -> Document {
    doc(vec![
        selector("R", "ballscrew", &[("mass_kg", "mass"), ("speed_m_s", "0.5 m/s"), ("stroke_mm", "0.6 m")], None),
        math("mass", "mass := 100 kg"),
        math("force", "force := R.buckling + 50 N"),
        math("spin", "spin := R.rpm"),
        math("dbl", "dbl := R.rpm * 2"),
        math("verdict", "R.verdict"),
    ])
}

#[test]
fn p5_ok_result_feeds_downstream_with_units() {
    let fake = Fake::new(vec![reply(true, "ok")]);
    let r = run(&base_doc(), &fake);
    // 계획 5절: R.<key> = unit 을 단위로 가진 Quantity. 250 N + 50 N = 300 N(SI).
    assert!((si(&r["force"]) - 300.0).abs() < 1e-9);
    // 결과 3750 min⁻¹ 은 "분당 3750 번"(회전이든 왕복이든) = 3750/60 s⁻¹ 이다(2차 높음 1: rpm 의 2π 를 섞지 않는다).
    let rpm = 3750.0 / 60.0;
    assert!((si(&r["spin"]) - rpm).abs() < 1e-9);
    assert!((si(&r["dbl"]) - 2.0 * rpm).abs() < 1e-9);
    assert_eq!(r["verdict"].value, Value::Str("ok".into()));
    // 입력은 핀의 도구 단위 숫자: 100 kg → 100, 0.5 m/s → 0.5, 0.6 m → 600 mm(환산 잡음 없이 정확히 600).
    assert_eq!(fake.sent(0), json!({"mass_kg": 100, "speed_m_s": 0.5, "stroke_mm": 600}));
    let Value::Record { validity, .. } = &r["R"].value else { panic!("Record") };
    assert_eq!(*validity, Validity::Complete);
}

#[test]
fn p5_info_and_dimensionless_items_are_quantities() {
    let fake = Fake::new(vec![reply(true, "ng")]);
    let d = doc(vec![
        selector("R", "ballscrew", &[], None),
        math("life", "R.life to h"),
        math("safety", "R.static_safety + 1"),
        math("lifeplus", "R.life + 1 h"),
    ]);
    let r = run(&d, &fake);
    assert!((si(&r["life"]) - 7200.0 * 3600.0).abs() < 1e-6);
    assert!((si(&r["safety"]) - 24.2).abs() < 1e-12);
    // 계획 5절 237줄: complete 는 status pass|fail 만. info(참고) 항목은 partial 이라 하류 산술에 들어가면 incomplete_input.
    assert_eq!(code(&r["lifeplus"]), "incomplete_input");
    // verdict ng 라도 complete 면 값은 쓸 수 있다(계획: complete 여부가 기준).
    assert!(!r["safety"].value.is_error());
}

#[test]
fn p5_not_complete_values_are_errors_downstream_not_zero() {
    for (complete, verdict, want) in [(false, "ok", Validity::Partial), (true, "unsupported", Validity::Unsupported)] {
        let fake = Fake::new(vec![reply(complete, verdict)]);
        let r = run(&base_doc(), &fake);
        let Value::Record { validity, .. } = &r["R"].value else { panic!("Record") };
        assert_eq!(*validity, want, "{verdict}/{complete}");
        // 하류 산술은 오류 값(조용한 0·NaN 금지), 표시용 읽기는 된다.
        assert_eq!(code(&r["force"]), "incomplete_input");
        assert_eq!(code(&r["dbl"]), "incomplete_input");
        // 값을 그대로 읽기만 하는 정의는 값을 두되 불완전 표지가 따라온다.
        assert_eq!(r["spin"].value.validity(), want);
        assert_eq!(r["verdict"].value, Value::Str(verdict.into()));
    }
}

#[test]
fn p5_pending_item_is_error_value_even_when_result_complete() {
    let fake = Fake::new(vec![reply(true, "ok")]);
    let d = doc(vec![selector("R", "ballscrew", &[], None), math("pend", "R.pending_item + 1 N"), math("tried", "Try(R.pending_item + 1 N, 7)")]);
    let r = run(&d, &fake);
    assert_eq!(code(&r["pend"]), "incomplete_input");
    assert!((si(&r["tried"]) - 7.0).abs() < 1e-12);
}

#[test]
fn p5_engine_error_result_is_region_error_and_propagates() {
    let bad = json!({"ok": false, "error": {"code": "calc_rejected", "message": "질량은 0 보다 커야 합니다"}}).to_string();
    let fake = Fake::new(vec![Ok(bad)]);
    let r = run(&base_doc(), &fake);
    assert_eq!(code(&r["R"]), "calc_rejected");
    assert_eq!(code(&r["force"]), "calc_rejected"); // 하류에 같은 오류가 흐른다
    let Value::Error { origin, .. } = &r["force"].value else { panic!() };
    assert_eq!(origin.as_deref(), Some("R"));
}

#[test]
fn p5_tool_missing_from_init_tools_is_unsupported_without_calling() {
    let fake = Fake::new(vec![reply(true, "ok")]);
    let d = doc(vec![selector("R", "nonexistent_tool", &[], None), math("force", "R.buckling + 1 N"), math("verdict", "R.verdict")]);
    let r = run(&d, &fake);
    assert_eq!(fake.count(), 0);
    assert_eq!(r["R"].value.validity(), Validity::Unsupported);
    assert_eq!(r["verdict"].value, Value::Str("unsupported".into()));
    assert!(r["force"].value.is_error()); // 필드가 없거나 불완전 — 어느 쪽이든 오류 값
}

#[test]
fn p5_no_engine_is_unsupported() {
    let d = doc(vec![selector("R", "ballscrew", &[], None)]);
    let r = evaluate_document(&d, &Env(None), &UnitTable::builtin()).regions;
    assert_eq!(r["R"].value.validity(), Validity::Unsupported);
}

#[test]
fn p5_pins_mismatch_is_stale_but_recalculated() {
    let pin = |v: &str, c: &str| Some(SelectorPins { selector_version: v.into(), catalog_sha256: c.into(), extra: String::new() });
    for (pins, want) in [
        (None, Validity::Complete),
        (pin("v1", "cafe"), Validity::Complete),
        (pin("v0", "cafe"), Validity::Stale),
        (pin("v1", "beef"), Validity::Stale),
    ] {
        let fake = Fake::new(vec![reply(true, "ok")]);
        let d = doc(vec![selector("R", "ballscrew", &[], pins.clone()), math("force", "R.buckling + 50 N")]);
        let r = run(&d, &fake);
        assert_eq!(fake.count(), 1, "값은 다시 계산한다 {pins:?}");
        assert_eq!(r["R"].value.validity(), want, "{pins:?}");
        assert_eq!(r["force"].value.is_error(), want == Validity::Stale, "{pins:?}");
    }
}

#[test]
fn p5_current_pins_match_the_bound_engine() {
    let fake = Fake::new(vec![reply(true, "ok")]);
    let pins = current_pins(&*fake, "ballscrew").expect("도구 있음");
    assert_eq!((pins.selector_version.as_str(), pins.catalog_sha256.as_str()), ("v1", "cafe"));
    assert!(current_pins(&*fake, "nonexistent_tool").is_none());
    let d = doc(vec![selector("R", "ballscrew", &[], Some(pins))]);
    assert_eq!(run(&d, &fake)["R"].value.validity(), Validity::Complete);
}

#[test]
fn p5_wrong_unit_is_not_sent() {
    for (pin, text, want) in [
        ("mass_kg", "1 m", "unit_mismatch"),
        ("stroke_mm", "5", "unit_mismatch"),
        ("mass_kg", "2 s", "unit_mismatch"),
        ("cycles_per_min", "5", "unit_mismatch"), // "회/min" = rpm 이라 맨 숫자는 단위가 없어 거절
        ("hardness_HRC", "5", "unknown_unit"), // 뜻이 애매한 HRC·cpm·rev. 는 별칭 없이 거절
        ("n1_cpm", "5", "unknown_unit"),
        ("required_life_rev", "5", "unknown_unit"),
        ("small_teeth", "20 T", "unit_mismatch"), // 잇수 T 는 개수라 테슬라 값은 거절
        ("nonexistent_pin", "5", "unknown_pin"),
        // °·% 핀의 맨 숫자는 rad·비율인지 도구 단위인지 알 수 없어 거절(40 rad = 2291.83°, 5 = 500 % 로 보내지 않는다)
        ("angle_deg", "40", "unit_mismatch"),
        ("angle_deg", "-(40)", "unit_mismatch"),
        ("ratio_pct", "5", "unit_mismatch"),
        ("mass_kg", "\"abc\"", ""), // 글은 그대로 보낸다(엔진이 거절)
    ] {
        let fake = Fake::new(vec![reply(true, "ok")]);
        let r = run(&doc(vec![selector("R", "ballscrew", &[(pin, text)], None)]), &fake);
        if want.is_empty() {
            assert_eq!(fake.count(), 1);
        } else {
            assert_eq!(fake.count(), 0, "{pin}={text}");
            assert_eq!(code(&r["R"]), want, "{pin}={text}");
        }
    }
}

/// 단위 있는 핀에 맨 숫자가 오면 "차원이 서로 다릅니다" 대신 무엇을 하라는지 알려 준다(오류 코드 unit_mismatch 는 그대로, 값을 조용히 해석하지 않는다).
/// 식·변수에서 온 무차원은 지금 글 그대로.
#[test]
fn p5_bare_number_on_unit_pin_says_to_add_unit() {
    let msg_of = |pin: &str, text: &str| {
        let fake = Fake::new(vec![reply(true, "ok")]);
        let r = run(&doc(vec![selector("R", "ballscrew", &[(pin, text)], None)]), &fake);
        assert_eq!(fake.count(), 0, "{pin}={text}: 거절하고 보내지 않는다");
        assert_eq!(code(&r["R"]), "unit_mismatch", "{pin}={text}");
        match &r["R"].value {
            Value::Error { msg, .. } => msg.clone(),
            other => panic!("오류가 아님: {other:?}"),
        }
    };
    assert_eq!(msg_of("bm_E_MPa", "28000"), "입력 bm_E_MPa: 단위 없는 숫자입니다 — 단위를 붙여 적으세요(예: 28000 MPa)");
    assert_eq!(msg_of("stroke_mm", "2.1e5"), "입력 stroke_mm: 단위 없는 숫자입니다 — 단위를 붙여 적으세요(예: 210000 mm)");
    assert_eq!(msg_of("mass_kg", "-(2.5)"), "입력 mass_kg: 단위 없는 숫자입니다 — 단위를 붙여 적으세요(예: -2.5 kg)");
    assert_eq!(msg_of("cycles_per_min", "5"), "입력 cycles_per_min: 단위 없는 숫자입니다 — 단위를 붙여 적으세요(예: 5/min)");
    // 식에서 온 무차원은 안내가 아니라 차원 오류 그대로
    assert_eq!(msg_of("mass_kg", "2*3"), "입력 mass_kg: 차원이 서로 다릅니다");
    // °·% 안내는 그대로
    assert!(msg_of("angle_deg", "40").contains("rad·비율인지 알 수 없습니다"));
}

#[test]
fn p5_degree_and_percent_pins_take_values_with_units() {
    // 기대값: 1° = π/180 rad, 1 % = 0.01 이라 40° → 40, 0.75 rad → 0.75·180/π = 42.97183463481174°, 5 % → 5, 0.05 → 5 %.
    let fake = Fake::new(vec![reply(true, "ok")]);
    run(&doc(vec![selector("R", "ballscrew", &[("angle_deg", "40 °"), ("ratio_pct", "5 %")], None)]), &fake);
    assert_eq!(fake.sent(0), json!({"angle_deg": 40, "ratio_pct": 5}));
    let fake = Fake::new(vec![reply(true, "ok")]);
    run(&doc(vec![selector("R", "ballscrew", &[("angle_deg", "0.75 rad"), ("ratio_pct", "1/20")], None)]), &fake);
    let sent = fake.sent(0);
    assert!((sent["angle_deg"].as_f64().unwrap() - 42.971_834_634_811_74).abs() < 1e-9, "{sent}");
    assert_eq!(sent["ratio_pct"], json!(5));
}

#[test]
fn p5_integer_valued_numbers_go_out_as_json_integers() {
    // 셀렉터 웹의 JS JSON.stringify 와 같은 꼴: 정수값은 `6`, 소수는 `6.5`. 정답은 글 꼴(엔진 에코가 이 글을 그대로 되돌린다).
    let sent = |pin: &str, text: &str| {
        let fake = Fake::new(vec![reply(true, "ok")]);
        run(&doc(vec![selector("R", "ballscrew", &[(pin, text)], None)]), &fake);
        let calls = fake.calls.lock().unwrap_or_else(|e| e.into_inner());
        calls[0].1.clone()
    };
    assert_eq!(sent("mu", "6.0"), r#"{"mu":6}"#);
    assert_eq!(sent("mu", "6.5"), r#"{"mu":6.5}"#);
    assert_eq!(sent("mu", "-6"), r#"{"mu":-6}"#);
    assert_eq!(sent("mu", "-0.0"), r#"{"mu":0}"#);
    assert_eq!(sent("mu", "9007199254740992"), r#"{"mu":9007199254740992}"#); // 2^53 까지 정수
    assert_eq!(sent("mu", "9007199254740994"), r#"{"mu":9007199254740994.0}"#); // 2^53 넘으면 실수 그대로
    assert_eq!(sent("stroke_mm", "2 m"), r#"{"stroke_mm":2000}"#); // 단위 환산 뒤 정수
    assert_eq!(sent("stroke_mm", "1.5 mm"), r#"{"stroke_mm":1.5}"#);
}

#[test]
fn p5_text_bool_and_empty_pins_pass_through() {
    let fake = Fake::new(vec![reply(true, "ok")]);
    let d = doc(vec![selector("R", "ballscrew", &[("orientation", "\"vertical\""), ("vibration_or_impact", "1 == 2"), ("mu", "0.1"), ("speed_m_s", " ")], None)]);
    run(&d, &fake);
    assert_eq!(fake.sent(0), json!({"orientation": "vertical", "vibration_or_impact": false, "mu": 0.1, "speed_m_s": null}));
}

#[test]
fn p5_upstream_error_or_incomplete_input_blocks_the_call() {
    let fake = Fake::new(vec![reply(true, "ok")]);
    let d = doc(vec![selector("R", "ballscrew", &[("mass_kg", "mass")], None), math("mass", "mass := 1/0")]);
    let r = run(&d, &fake);
    assert_eq!(fake.count(), 0);
    assert!(r["R"].value.is_error());
    let d = doc(vec![selector("R", "ballscrew", &[("mass_kg", "(")], None)]);
    assert_eq!(code(&run(&d, &fake)["R"]), "parse_error");
}

/// 못 읽는 핀 글·모르는 이름은 파서 말 대신 그 칸(`입력 <핀>:`)과 넣을 꼴을 말한다(감사 2612 지적 5). 예의 수는 친 글의 첫 수.
#[test]
fn p5_unreadable_pin_text_says_which_pin_and_what_to_type() {
    let msg_of = |pin: &str, text: &str| {
        let fake = Fake::new(vec![reply(true, "ok")]);
        let r = run(&doc(vec![selector("R", "ballscrew", &[(pin, text)], None)]), &fake);
        assert_eq!(fake.count(), 0, "{pin}={text}: 보내지 않는다");
        match &r["R"].value {
            Value::Error { code, msg, .. } => (code.clone(), msg.clone()),
            other => panic!("오류가 아님: {other:?}"),
        }
    };
    assert_eq!(msg_of("mass_kg", "20 kg kg"), ("parse_error".into(), "입력 mass_kg: 숫자와 단위만 넣으세요 — 예: 20 kg".into()));
    assert_eq!(msg_of("stroke_mm", "x := 1"), ("parse_error".into(), "입력 stroke_mm: 숫자와 단위만 넣으세요 — 예: 1 mm".into()), "문장도 같은 안내");
    assert_eq!(msg_of("mu", "0.1 0.2"), ("parse_error".into(), "입력 mu: 숫자만 넣으세요 — 예: 0.1".into()), "무차원 핀은 수만");
    assert_eq!(msg_of("series", "("), ("parse_error".into(), "입력 series: 읽을 수 없는 글입니다 — 보기에서 고르세요".into()), "숫자 핀이 아니면 고르기 안내");
    let (code, msg) = msg_of("mass_kg", "abc");
    assert_eq!(code, "undefined_name");
    assert!(msg.starts_with("입력 mass_kg: ") && msg.ends_with(" — 숫자와 단위(예: 1 kg)나 문서 변수 이름을 넣으세요"), "{msg}");
    assert_eq!(msg_of("stroke_mm", "3 kg"), ("unit_mismatch".into(), "입력 stroke_mm: 차원이 서로 다릅니다 — mm 단위로 적으세요".into()), "단위가 다르면 맞는 단위를 알린다");
}

#[test]
fn p5_region_id_must_be_a_name() {
    let fake = Fake::new(vec![reply(true, "ok")]);
    let r = run(&doc(vec![selector("1bad id", "ballscrew", &[], None)]), &fake);
    assert_eq!(code(&r["1bad id"]), "invalid_name");
    assert_eq!(fake.count(), 0);
}

#[test]
fn p5_cache_skips_identical_input_and_never_keeps_failures_or_incomplete() {
    let inner = Fake::new(vec![reply(true, "ok")]);
    let cached = CachedSelector::new(Shared(inner.clone()));
    assert!(cached.calc("ballscrew", "{\"a\":1}").is_ok());
    assert!(cached.calc("ballscrew", "{\"a\":1}").is_ok());
    assert_eq!(inner.count(), 1);
    assert!(cached.calc("ballscrew", "{\"a\":2}").is_ok());
    assert_eq!(inner.count(), 2);

    for answer in [reply(false, "ok"), Err("시간 초과".into())] {
        let inner = Fake::new(vec![answer]);
        let cached = CachedSelector::new(Shared(inner.clone()));
        let _ = cached.calc("ballscrew", "{}");
        let _ = cached.calc("ballscrew", "{}");
        assert_eq!(inner.count(), 2, "미완료·실패는 캐시하지 않는다");
    }
}

#[test]
fn p5_engine_failure_is_error_value_and_retried_on_next_recompute() {
    let fake = Fake::new(vec![Err("셀렉터 계산 시간 초과".into()), reply(true, "ok")]);
    let env = Env(Some(fake.clone()));
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc(vec![selector("R", "ballscrew", &[], None), math("a", "a := 1"), math("force", "force := R.buckling + 50 N")]));
    engine.recompute_all(&env, &units);
    assert_eq!(code(&engine.results().regions["R"]), "selector_failed");
    assert_eq!(fake.count(), 1);
    // 관계없는 편집이어도 실패는 캐시되지 않아 다시 부른다.
    let _ = engine.apply(EditOp::SetSource { region: "a".into(), source: "a := 2".into() }, &env, &units);
    assert_eq!(fake.count(), 2);
    assert!((si(&engine.results().regions["force"]) - 300.0).abs() < 1e-9);
}

#[test]
fn p5_incremental_engine_calls_only_when_inputs_change_and_matches_full_evaluation() {
    let fake = Fake::new(vec![reply(true, "ok")]);
    let env = Env(Some(fake.clone()));
    let units = UnitTable::builtin();
    let mut engine = Engine::new(base_doc());
    engine.recompute_all(&env, &units);
    assert_eq!(fake.count(), 1);
    // 관계없는 영역 편집 → 엔진 호출 없음.
    let _ = engine.apply(EditOp::InsertRegion { section: "s".into(), after: None, region: math("z", "z := 3") }, &env, &units);
    assert_eq!(fake.count(), 1);
    // 입력 식이 읽는 정의를 바꾸면 한 번 더.
    let _ = engine.apply(EditOp::SetSource { region: "mass".into(), source: "mass := 200 kg".into() }, &env, &units);
    assert_eq!(fake.count(), 2);
    assert_eq!(fake.sent(1)["mass_kg"], json!(200));
    // 증분 == 전체.
    let full = evaluate_document(engine.document(), &env, &units).regions;
    for (id, e) in &full {
        assert_eq!(engine.results().regions.get(id), Some(e), "{id}");
    }
    // 되돌리기도 같은 입력이라 결과가 같다.
    assert!(engine.undo(&env, &units).is_some());
    // 전체 평가 비교가 호출 한 번을 더 썼으므로 마지막 호출이 되돌린 뒤의 호출이다.
    assert_eq!(fake.sent(fake.count() - 1)["mass_kg"], json!(100));
}

#[test]
fn p5_selector_region_defined_after_its_users_still_orders_by_data() {
    let fake = Fake::new(vec![reply(true, "ok")]);
    let d = doc(vec![math("force", "force := R.buckling + 50 N"), selector("R", "ballscrew", &[("mass_kg", "mass")], None), math("mass", "mass := 100 kg")]);
    let r = run(&d, &fake);
    assert!((si(&r["force"]) - 300.0).abs() < 1e-9);
}

#[test]
fn p5_calc_off_selector_makes_no_call() {
    let fake = Fake::new(vec![reply(true, "ok")]);
    let mut region = selector("R", "ballscrew", &[], None);
    region.calc_on = false;
    let r = run(&doc(vec![region]), &fake);
    assert_eq!(fake.count(), 0);
    assert!(!r.contains_key("R"));
}

fn with_raw(mut region: Region, options: &str, selection: &str) -> Region {
    if let RegionBody::Selector(spec) = &mut region.body {
        spec.options = options.into();
        spec.selection = selection.into();
    }
    region
}

#[test]
fn p5_rpm_pins_use_pad_rpm_both_ways() {
    // 1차 높음 1: 10000 rpm 은 10000 으로 가야 한다(1/60 s⁻¹ 로 풀면 62831.853 이 되어 판정이 뒤집힌다).
    // 2차 높음 1: 반대로 왕복수 `60/min` 을 rpm 으로 풀면 9.549 가 된다 — 어느 분당 횟수 핀이든 60/min 과 60 rpm 은 60.
    let fake = Fake::new(vec![reply(true, "ok")]);
    let d = doc(vec![selector("R", "ballscrew", &[("n_rpm", "10000 rpm"), ("rpm", "500 rpm"), ("cycles_per_min", "60 rpm")], None)]);
    run(&d, &fake);
    assert_eq!(fake.sent(0), json!({"n_rpm": 10000, "rpm": 500, "cycles_per_min": 60}));
    let fake = Fake::new(vec![reply(true, "ok")]);
    let d = doc(vec![selector("R", "ballscrew", &[("n_rpm", "10000/min"), ("rpm", "500 /min"), ("cycles_per_min", "60/min")], None)]);
    run(&d, &fake);
    assert_eq!(fake.sent(0), json!({"n_rpm": 10000, "rpm": 500, "cycles_per_min": 60}));
    // 1 Hz = 분당 60 번, 2π rad/s = 1 회전/초 = 분당 60 회전.
    let fake = Fake::new(vec![reply(true, "ok")]);
    let d = doc(vec![selector("R", "ballscrew", &[("n_rpm", "1 Hz"), ("cycles_per_min", "6.283185307179586 rad/s")], None)]);
    run(&d, &fake);
    assert_eq!(fake.sent(0), json!({"n_rpm": 60, "cycles_per_min": 60}));
}

#[test]
fn p5_per_minute_results_follow_the_same_principle_and_round_trip() {
    // 결과 쪽: 3750 min⁻¹ = 분당 3750 번(Cycle), RPM 표기는 패드 rpm(Angle). 다시 분당 횟수 핀에 넣으면 3750 그대로.
    let reply = Ok(json!({
        "ok": true, "verdict": "ok", "complete": true, "verdict_label": "충족", "verdict_color": "ok", "headline": "h",
        "items": [
            item("per_min", json!(3750.0), json!(null), "min⁻¹", "pass", "finite"),
            item("spin", json!(3000.0), json!(null), "RPM", "pass", "finite"),
        ],
    })
    .to_string());
    let fake = Fake::new(vec![reply]);
    let d = doc(vec![
        selector("R", "ballscrew", &[], None),
        math("back", "back := R.per_min * 1 min"),
        math("spin_rpm", "spin_rpm := R.spin / (1 rpm)"),
        math("cvt", "cvt := R.per_min to rpm"), // 회전인지 왕복인지 모르는 횟수를 rpm 으로 바꾸는 것은 주기 불일치 오류
        selector("R2", "ballscrew", &[("n_rpm", "R.per_min"), ("rpm", "R.spin")], None),
    ]);
    let r = run(&d, &fake);
    assert!((si(&r["back"]) - 3750.0).abs() < 1e-9);
    assert!((si(&r["spin_rpm"]) - 3000.0).abs() < 1e-9);
    assert!(r["cvt"].value.is_error(), "{:?}", r["cvt"].value);
    assert_eq!(fake.sent(1), json!({"n_rpm": 3750, "rpm": 3000}));
}

#[test]
fn p5_count_and_spelling_aliases_for_tool_units() {
    // 리뷰 중간 3: 잇수 T·개수(회)는 무차원, mNm·sec·시간 은 뜻이 분명한 철자 별칭.
    let fake = Fake::new(vec![reply(true, "ok")]);
    let d = doc(vec![selector(
        "R",
        "ballscrew",
        &[("small_teeth", "20"), ("starts", "3"), ("holding_mNm", "2 N*m"), ("time_s", "1500 ms"), ("lh_hours", "2 h")],
        None,
    )]);
    run(&d, &fake);
    assert_eq!(fake.sent(0), json!({"small_teeth": 20, "starts": 3, "holding_mNm": 2000, "time_s": 1.5, "lh_hours": 2}));
    // 개수에 길이를 넣으면 거절(개수는 무차원).
    let fake = Fake::new(vec![reply(true, "ok")]);
    let r = run(&doc(vec![selector("R", "ballscrew", &[("starts", "3 m")], None)]), &fake);
    assert_eq!((fake.count(), code(&r["R"])), (0, "unit_mismatch"));
}

#[test]
fn p5_selection_series_and_model_reach_the_engine_input() {
    // 리뷰 높음 2: selection{series, model} 은 도구 입력의 같은 이름 키(ballscrew.py WEB_KEYS "model"·"series")로 간다.
    // 2차 중간 2: 도구 입력 계약(ToolInfo.input_keys)에 있는 키만 간다 — LM가이드는 series 를 받지 않으므로 series 는 떼고 model 만 간다.
    let fake = Fake::new(vec![reply(true, "ok")]);
    let lm = with_raw(selector("R", "lmguide", &[("model", "\"SHS 15C\"")], None), "", r#"{"series":"SHS","model":"SHS 15C"}"#);
    run(&doc(vec![lm]), &fake);
    assert_eq!(fake.sent(0), json!({"model": "SHS 15C"}));
    let fake = Fake::new(vec![reply(true, "ok")]);
    let lm = with_raw(selector("R", "lmguide", &[], None), "", r#"{"series":"SHS","model":"SHS 15C"}"#);
    run(&doc(vec![lm]), &fake);
    assert_eq!(fake.sent(0), json!({"model": "SHS 15C"}));
    let fake = Fake::new(vec![reply(true, "ok")]);
    let region = with_raw(selector("R", "ballscrew", &[("mass_kg", "5 kg")], None), "", r#"{"series":"BNK","model":"BNK 0401-3G0+77LC3Y"}"#);
    run(&doc(vec![region]), &fake);
    assert_eq!(fake.sent(0), json!({"mass_kg": 5, "series": "BNK", "model": "BNK 0401-3G0+77LC3Y"}));
    // 3차 높음: 계약을 모르는 도구(옛 묶음)에서 선택을 버리고 기본 모델로 계산하지 않는다 — 오류. 선택이 비었으면 그대로 계산.
    let fake = Fake::new(vec![reply(true, "ok")]);
    let r = run(&doc(vec![with_raw(selector("R", "old", &[], None), "", r#"{"model":"X"}"#)]), &fake);
    assert_eq!((code(&r["R"]), fake.count()), ("engine_contract_unknown", 0));
    for empty in ["", "null", "{}", r#"{"model":null}"#] {
        let fake = Fake::new(vec![reply(true, "ok")]);
        run(&doc(vec![with_raw(selector("R", "old", &[], None), "", empty)]), &fake);
        assert_eq!(fake.sent(0), json!({}), "{empty}");
    }
    // inputs 에 같은 값이면 문제없고, 다른 값이면 어느 쪽인지 몰라 거절.
    let fake = Fake::new(vec![reply(true, "ok")]);
    let ok = with_raw(selector("R", "ballscrew", &[("model", "\"A\"")], None), "null", r#"{"model":"A"}"#);
    run(&doc(vec![ok]), &fake);
    assert_eq!(fake.sent(0), json!({"model": "A"}));
    let fake = Fake::new(vec![reply(true, "ok")]);
    let bad = with_raw(selector("R", "ballscrew", &[("model", "\"B\"")], None), "", r#"{"model":"A"}"#);
    assert_eq!((code(&run(&doc(vec![bad]), &fake)["R"]), fake.count()), ("selection_conflict", 0));
}

#[test]
fn p5_bad_selection_and_options_are_errors_not_silently_dropped() {
    for (options, selection, want) in [("", "[1]", "bad_selection"), ("", r#"{"model":3}"#, "bad_selection"), (r#"{"a":1}"#, "", "options_unsupported")] {
        let fake = Fake::new(vec![reply(true, "ok")]);
        let r = run(&doc(vec![with_raw(selector("R", "ballscrew", &[], None), options, selection)]), &fake);
        assert_eq!((code(&r["R"]), fake.count()), (want, 0), "{options}/{selection}");
    }
    // 빈 options·명시 null·빈 객체는 없는 것과 같다.
    for options in ["", "null", "{}"] {
        let fake = Fake::new(vec![reply(true, "ok")]);
        run(&doc(vec![with_raw(selector("R", "ballscrew", &[], None), options, "null")]), &fake);
        assert_eq!(fake.count(), 1, "{options}");
    }
}

#[test]
fn p5_dotted_result_keys_are_nested_records_and_numeric_parts_become_subscripts() {
    // 리뷰 중간 4: 실제 엔진 키 `I.life`(베어링)·`lead.0`(미스미 볼나사).
    let reply = Ok(json!({
        "ok": true, "verdict": "ok", "complete": true, "verdict_label": "충족", "verdict_color": "ok", "headline": "h",
        "items": [
            item("I.life", json!(7200.0), json!(null), "h", "pass", "finite"),
            item("I.load", json!(50.0), json!(null), "N", "pass", "finite"),
            item("lead.0", json!(10.0), json!(null), "mm", "pass", "finite"),
            item("lead.1", json!(20.0), json!(null), "mm", "pass", "finite"),
        ],
    })
    .to_string());
    let fake = Fake::new(vec![reply]);
    let d = doc(vec![
        selector("R", "ballscrew", &[], None),
        math("life", "life := R.I.life + 1 h"),
        math("load", "load := R.I.load + 1 N"),
        math("lead0", "lead0 := R.lead_0 + 1 mm"),
        math("lead1", "lead1 := R.lead_1 + 1 mm"),
    ]);
    let r = run(&d, &fake);
    assert!((si(&r["life"]) - (7200.0 + 1.0) * 3600.0).abs() < 1e-6);
    assert!((si(&r["load"]) - 51.0).abs() < 1e-9);
    assert!((si(&r["lead0"]) - 0.011).abs() < 1e-12);
    assert!((si(&r["lead1"]) - 0.021).abs() < 1e-12);
}

#[test]
fn p5_cache_key_includes_engine_version() {
    // 리뷰 중간 5: 같은 입력이어도 엔진 판이 바뀌면 이전 응답을 돌려주지 않는다.
    let inner = Fake::new(vec![reply(true, "ok")]);
    let cached = CachedSelector::new(Shared(inner.clone()));
    assert!(cached.calc("ballscrew", "{}").is_ok());
    assert!(cached.calc("ballscrew", "{}").is_ok());
    assert_eq!(inner.count(), 1);
    inner.set_version("v2");
    assert!(cached.calc("ballscrew", "{}").is_ok());
    assert_eq!(inner.count(), 2);
}

#[test]
fn p5_per_minute_pin_refuses_rotation_values_that_lost_their_marker() {
    // 사용자 2026-11-08: rpm 정의(2π/60 rad/s)는 그대로, 표지를 잃은 회전수를 분당 횟수 핀으로 보내면 2π 를 짐작하지 않고 오류.
    // 리더 2026-11-08 오염 규칙: 표지가 연산마다 새지 않는다 — 거듭제곱·근, 무차원으로 갔다 돌아오는 곱셈, min/max·배열 병합(Codex 1~4).
    for text in [
        "(10000 rpm * 1 m) / (1 m)", "10000 rpm * 1 m / (1 m)", "(1 Hz * 1 m) / (1 m)",
        "sqrt((10000 rpm)^2)", "((10000 rpm)^2)^0.5", "root((10000 rpm)^3, 3)",
        "(10000 rpm * 1 s) / (1 s)", "(10000 rpm * 1 s * 1 m) / (1 m * 1 s)",
        "min(10000/min, 10000 rpm)", "max(10000/min, 10000 rpm)", "min(10000 rpm, 10000/min)",
        "[10000/min, 10000 rpm][0]", "[10000 rpm, (10000 rpm * 1 m)/(1 m)][0]",
        "10000 rpm + 10000/min", "10000/min + 10000 rpm", "sin(10000 rpm * 1 s) / (1 s)",
    ] {
        let fake = Fake::new(vec![reply(true, "ok")]);
        let r = run(&doc(vec![selector("R", "ballscrew", &[("n_rpm", text)], None)]), &fake);
        assert_eq!(fake.count(), 0, "{text}");
        assert_eq!(code(&r["R"]), "period_mismatch", "{text}");
        assert!(matches!(&r["R"].value, Value::Error { msg, .. } if msg.contains("rpm")), "{text}: 고치는 법(rpm)을 안내해야 함");
    }
    // 정상 경로는 그대로 값: rpm·1/min·표지 없는 1/s, 그리고 표지가 살아 있는 곱셈.
    let fake = Fake::new(vec![reply(true, "ok")]);
    let pins = [("n_rpm", "10000 rpm * 2 / 2"), ("rpm", "500/min"), ("cycles_per_min", "7/s * 1 m / (1 m)")];
    run(&doc(vec![selector("R", "ballscrew", &pins, None)]), &fake);
    assert_eq!(fake.sent(0), json!({"n_rpm": 10000, "rpm": 500, "cycles_per_min": 420}));
    // 보존 연산은 그대로 값: 같은 표지끼리의 합·min/max·abs·부호·표지 없는 수와의 곱·나눗셈·단위 변환·같은 종류 비율 × rpm.
    let pins = [
        ("n_rpm", "abs(0 rpm - 10000 rpm) + 0 rpm"), ("rpm", "min(500 rpm, 900 rpm)"),
        ("cycles_per_min", "-(-(60 rpm)) / 3 * 3 * (1 rpm / (1 rpm))"),
    ];
    let fake = Fake::new(vec![reply(true, "ok")]);
    run(&doc(vec![selector("R", "ballscrew", &pins, None)]), &fake);
    assert_eq!(fake.sent(0), json!({"n_rpm": 10000, "rpm": 500, "cycles_per_min": 60}));
    let fake = Fake::new(vec![reply(true, "ok")]);
    run(&doc(vec![selector("R", "ballscrew", &[("n_rpm", "10000/min"), ("rpm", "min(500/min, 900/min)"), ("cycles_per_min", "[60/min, 70/min][0]")], None)]), &fake);
    assert_eq!(fake.sent(0), json!({"n_rpm": 10000, "rpm": 500, "cycles_per_min": 60}));
    let fake = Fake::new(vec![reply(true, "ok")]);
    run(&doc(vec![selector("R", "ballscrew", &[("n_rpm", "[10000 rpm, 9000 rpm][0]"), ("rpm", "max(1 Hz, 2 Hz)")], None)]), &fake);
    assert_eq!(fake.sent(0), json!({"n_rpm": 10000, "rpm": 120}));
}

#[test]
fn p5_cycle_and_angle_ratios_do_not_mix_silently() {
    let reply = Ok(json!({
        "ok": true, "verdict": "ok", "complete": true, "verdict_label": "충족", "verdict_color": "ok", "headline": "h",
        "items": [
            item("per_min", json!(3750.0), json!(null), "min⁻¹", "pass", "finite"),
            item("spin", json!(3000.0), json!(null), "RPM", "pass", "finite"),
        ],
    })
    .to_string());
    let fake = Fake::new(vec![reply]);
    let d = doc(vec![
        selector("R", "ballscrew", &[], None),
        math("cyc_over_rpm", "cyc_over_rpm := R.per_min / (3750 rpm)"), // 회수 ÷ 각속도: 2π 배 틀린 0.159 가 아니라 오류
        math("rpm_over_cyc", "rpm_over_cyc := R.spin / R.per_min"),
        math("rpm_over_rpm", "rpm_over_rpm := R.spin / (1500 rpm)"),
        math("cyc_over_cyc", "cyc_over_cyc := R.per_min / R.per_min"),
        math("cyc_over_hz", "cyc_over_hz := R.per_min / (1 Hz)"),
        math("cyc_over_plain", "cyc_over_plain := R.per_min / (60/min)"),
        math("cyc_plus_rpm", "cyc_plus_rpm := R.per_min + 1 rpm"),
        math("cyc_less_rpm", "cyc_less_rpm := R.per_min < 1 rpm"),
    ]);
    let r = run(&d, &fake);
    for k in ["cyc_over_rpm", "rpm_over_cyc", "cyc_plus_rpm", "cyc_less_rpm"] {
        assert_eq!(code(&r[k]), "period_mismatch", "{k}");
    }
    assert!((si(&r["rpm_over_rpm"]) - 2.0).abs() < 1e-12);
    assert!((si(&r["cyc_over_cyc"]) - 1.0).abs() < 1e-12);
    assert!((si(&r["cyc_over_hz"]) - 62.5).abs() < 1e-9);
    assert!((si(&r["cyc_over_plain"]) - 62.5).abs() < 1e-9);
}

/// 팩의 도구는 엔진 판이 아니라 그 팩의 판이 핀이다(팩 설계 4절 `tool_version`).
struct PackVersioned(Arc<Fake>);
impl SelectorEngine for PackVersioned {
    fn version(&self) -> String {
        self.0.version()
    }
    fn tool_version(&self, tool_id: &str) -> String {
        if tool_id == "ballscrew" { "pack-v2".into() } else { self.0.version() }
    }
    fn tool(&self, t: &str) -> Option<ToolInfo> {
        self.0.tool(t)
    }
    fn calc(&self, t: &str, i: &str) -> Result<String, String> {
        self.0.calc(t, i)
    }
}

#[test]
fn p5_tool_version_defaults_to_engine_version_and_pack_version_drives_pins_and_stale() {
    let fake = Fake::new(vec![reply(true, "ok")]);
    assert_eq!(fake.tool_version("ballscrew"), fake.version(), "기본은 엔진 판");
    let packed = PackVersioned(fake.clone());
    assert_eq!(packed.tool_version("lmguide"), "v1");
    assert_eq!(current_pins(&packed, "ballscrew").map(|p| p.selector_version), Some("pack-v2".into()), "팩 도구의 핀은 팩 판");
    for (version, want) in [("pack-v2", Validity::Complete), ("v1", Validity::Stale)] {
        let pins = Some(SelectorPins { selector_version: version.into(), catalog_sha256: "cafe".into(), extra: String::new() });
        let d = doc(vec![selector("R", "ballscrew", &[], pins)]);
        struct E<'a>(&'a PackVersioned);
        impl Environment for E<'_> {
            fn parallel_environment(&self) -> Option<&(dyn Environment + Sync)> {
                Some(self)
            }
            fn selector(&self) -> Option<&dyn SelectorEngine> {
                Some(self.0)
            }
            fn lookup(&self, _: &pad_parse::Name) -> Option<Value> {
                None
            }
        }
        let r = evaluate_document(&d, &E(&packed), &UnitTable::builtin()).regions;
        assert_eq!(r["R"].value.validity(), want, "핀 판 {version}");
    }
}

#[test]
fn regression_dash_unit_result_item_is_dimensionless_and_feeds_downstream() {
    // 셀렉터 결과 항목의 단위 `-`(사용률·비율, `load_ratio` 등)는 무차원이다. 고치기 전에는 항목이 `unknown_unit` 오류 값이라 식에서 못 썼다.
    // 판정(pass)이 붙은 항목만 산술에 들어가는 규칙(계획 5절)은 그대로라 info 는 incomplete_input.
    let body = json!({
        "ok": true, "verdict": "ok", "complete": true, "verdict_label": "충족", "verdict_color": "ok", "headline": "h",
        "items": [item("load_ratio", json!(0.05), json!(null), "-", "pass", "finite"), item("note_ratio", json!(0.5), json!(null), "-", "info", "finite")]
    })
    .to_string();
    let fake = Fake::new(vec![Ok(body)]);
    let d = doc(vec![selector("R", "ballscrew", &[], None), math("margin", "margin := 1 / R.load_ratio"), math("bad", "bad := R.note_ratio * 2")]);
    let r = run(&d, &fake);
    assert!((si(&r["margin"]) - 20.0).abs() < 1e-12, "1 / 0.05 = 20: {:?}", r["margin"].value);
    assert_eq!(code(&r["bad"]), "incomplete_input");
}
