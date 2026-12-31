//! P3-M2 기구 영역 평가 시험. 엔진은 가짜다 — 응답 모양은 OdysseySelector docs/mechanism_calc.md(f541758d) 계약이고,
//! 골든 값은 Norton *Design of Machinery* 6판 인쇄 예제(예제 4-1 p.194~195, 4-2 p.198, 6-8 p.326, 7-3 p.371)다(구현 출력이 아니다).
use pad_core::regions::mechanism::{self, evaluate_mechanism, report};
use pad_core::{Environment, RawSpec, SelectorEngine, ToolInfo, Validity, Value};
use pad_parse::Name;
use pad_units::UnitTable;
use serde_json::{Value as Json, json};
use std::sync::Mutex;

struct Fake {
    present: bool,
    pack: Option<&'static str>,
    reply: Result<String, String>,
    sent: Mutex<Vec<String>>,
}

impl Fake {
    fn new(reply: Json) -> Self {
        Self { present: true, pack: None, reply: Ok(reply.to_string()), sent: Mutex::new(Vec::new()) }
    }
    fn calls(&self) -> usize {
        self.sent.lock().map(|s| s.len()).unwrap_or(0)
    }
    fn input(&self) -> Json {
        let first = self.sent.lock().ok().and_then(|s| s.first().cloned()).unwrap_or_default();
        serde_json::from_str(&first).unwrap_or(Json::Null)
    }
}

impl SelectorEngine for Fake {
    fn version(&self) -> String {
        "test".into()
    }
    fn pack_of(&self, _id: &str) -> Option<String> {
        self.pack.map(str::to_owned)
    }
    fn tool(&self, id: &str) -> Option<ToolInfo> {
        (self.present && id == mechanism::TOOL).then(ToolInfo::default)
    }
    fn calc(&self, tool_id: &str, input: &str) -> Result<String, String> {
        assert_eq!(tool_id, mechanism::TOOL);
        if let Ok(mut s) = self.sent.lock() {
            s.push(input.to_owned());
        }
        self.reply.clone()
    }
}

struct Env(Option<Fake>);

impl Env {
    fn sent(&self) -> Json {
        self.0.as_ref().map_or(Json::Null, Fake::input)
    }
}

impl Environment for Env {
    fn selector(&self) -> Option<&dyn SelectorEngine> {
        self.0.as_ref().map(|f| f as &dyn SelectorEngine)
    }
    fn lookup(&self, _: &Name) -> Option<Value> {
        None
    }
}

fn spec(kind: &str, params: Json) -> RawSpec {
    RawSpec { fields: vec![("kind".into(), json!(kind).to_string()), ("params".into(), params.to_string())] }
}

fn src(pages: &str, eq: &str) -> Json {
    json!({"author": "Robert L. Norton", "book": "Design of Machinery", "edition": "6", "year": 2020, "pages": pages, "equations": eq, "publisher": "McGraw-Hill", "note": ""})
}

fn slider_reply(position: f64, angle: f64) -> Json {
    let s = src("196-198", "(4.14)~(4.17)");
    json!({
        "ok": true, "tool": "mechanism_calc", "mechanism": "slider_crank",
        "input": {"crank_mm": 40.0, "rod_mm": 120.0, "offset_mm": -20.0, "theta_deg": 60.0, "branch": "open"},
        "values": {"position_mm": position, "velocity_mm_s": 1346.0, "acceleration_mm_s2": -7203.0, "rod_angle_deg": angle, "rod_omega_rad_s": 5.616, "rod_alpha_rad_s2": 271.94},
        "source": {"position_mm": s, "velocity_mm_s": s, "acceleration_mm_s2": s, "rod_angle_deg": s, "rod_omega_rad_s": s, "rod_alpha_rad_s2": s},
        "notes": []
    })
}

fn four_bar_reply() -> Json {
    let s = src("191-195", "(4.6a,b)");
    json!({
        "ok": true, "tool": "mechanism_calc", "mechanism": "four_bar", "input": {},
        "values": {"coupler_angle_deg": 20.30, "rocker_angle_deg": 57.33, "transmission_angle_deg": 37.03, "grashof": "grashof"},
        "source": {"coupler_angle_deg": s, "rocker_angle_deg": s, "transmission_angle_deg": s, "grashof": s},
        "notes": ["Grashof 판정은 링크 길이의 분류입니다."]
    })
}

fn num(v: &Value, key: &str) -> f64 {
    let Value::Record { fields, .. } = v else { panic!("기록이 아님: {v:?}") };
    let Some(Value::Quantity { v, .. }) = fields.get(key) else { panic!("{key} 가 수치가 아님") };
    *v
}

fn run(spec: &RawSpec, env: &Env) -> Value {
    evaluate_mechanism(spec, env, &UnitTable::builtin()).value
}

fn code(v: &Value) -> &str {
    let Value::Error { code, .. } = v else { panic!("오류가 아님: {v:?}") };
    code
}

#[test]
fn golden_p198_example_4_2_both_branches() {
    // 예제 4-2: open 126.84 mm / 152.91 deg, crossed -86.84 mm / 27.09 deg (인쇄 0.01).
    for (branch, position, angle) in [("open", 126.84, 152.91), ("crossed", -86.84, 27.09)] {
        let env = Env(Some(Fake::new(slider_reply(position, angle))));
        let s = spec("slider_crank", json!({"crank_mm": "40 mm", "rod_mm": "120 mm", "offset_mm": "-20 mm", "theta_deg": "60 deg", "branch": format!("\"{branch}\"")}));
        let v = run(&s, &env);
        assert!((num(&v, "position_mm") - position / 1000.0).abs() < 1e-12);
        assert!((num(&v, "rod_angle_deg").to_degrees() - angle).abs() < 1e-9);
        assert_eq!(v.validity(), Validity::Complete);
        assert_eq!(env.sent(), json!({"mechanism": "slider_crank", "crank_mm": 40.0, "rod_mm": 120.0, "offset_mm": -20.0, "theta_deg": 60.0, "branch": branch}));
    }
}

#[test]
fn golden_p326_p371_velocity_and_acceleration_units() {
    let env = Env(Some(Fake::new(slider_reply(126.84, 152.91))));
    let v = run(&spec("slider_crank", json!({})), &env);
    assert!((num(&v, "velocity_mm_s") - 1.346).abs() < 1e-12); // 예제 6-8: 1346 mm/s
    assert!((num(&v, "acceleration_mm_s2") + 7.203).abs() < 1e-12); // 예제 7-3: -7203 mm/s² = -7.203 m/s²
    assert!((num(&v, "rod_omega_rad_s") - 5.616).abs() < 1e-12);
    assert!((num(&v, "rod_alpha_rad_s2") - 271.94).abs() < 1e-12);
}

#[test]
fn golden_p194_example_4_1_four_bar_with_sources_in_report() {
    let env = Env(Some(Fake::new(four_bar_reply())));
    let v = run(&spec("four_bar", json!({"ground_mm": "100 mm", "crank_mm": "0.04 m", "coupler_mm": "120 mm", "rocker_mm": "80 mm", "theta_deg": "40 deg"})), &env);
    assert!((num(&v, "rocker_angle_deg").to_degrees() - 57.33).abs() < 1e-9);
    assert!((num(&v, "coupler_angle_deg").to_degrees() - 20.30).abs() < 1e-9);
    // 입력 환산: 0.04 m -> 40 mm, 단위 없는 수는 mm 입력에 못 들어간다(아래 edge).
    assert_eq!(env.sent(), json!({"mechanism": "four_bar", "ground_mm": 100.0, "crank_mm": 40.0, "coupler_mm": 120.0, "rocker_mm": 80.0, "theta_deg": 40.0}));
    let r = report(&v);
    assert_eq!(r["ok"], true);
    assert_eq!(r["values"][3], json!({"key": "grashof", "unit": "text", "value": "grashof"}));
    assert_eq!(r["source"]["rocker_angle_deg"]["pages"], "191-195");
    assert_eq!(r["source"]["rocker_angle_deg"]["equations"], "(4.6a,b)");
    assert_eq!(r["notes"][0], "Grashof 판정은 링크 길이의 분류입니다.");
    let Value::Record { fields, .. } = &v else { panic!("기록이 아님") };
    assert_eq!(fields.get("grashof"), Some(&Value::Str("grashof".into())));
}

#[test]
fn golden_gear_train_teeth_sent_as_numbers_and_ratio_dimensionless() {
    let s = src("511-514", "(9.7)");
    let reply = json!({"ok": true, "mechanism": "gear_train", "input": {}, "values": {"speed_ratio": -1.0 / 180.0, "torque_ratio": 180.0, "output_speed_rad_s": -1.0, "output_torque_Nm": 180.0},
        "source": {"speed_ratio": s, "torque_ratio": s, "output_speed_rad_s": s, "output_torque_Nm": s}, "notes": []});
    let env = Env(Some(Fake::new(reply)));
    let v = run(&spec("gear_train", json!({"stage_count": 1, "stage1_driver_teeth": "14", "stage1_driven_teeth": "70", "stage1_mesh": "\"external\"", "input_speed_rad_s": "180 rad/s", "input_torque_Nm": "1 N*m"})), &env);
    assert!((num(&v, "speed_ratio") + 1.0 / 180.0).abs() < 1e-15);
    assert!((num(&v, "output_torque_Nm") - 180.0).abs() < 1e-12);
    let sent = env.sent();
    assert_eq!(sent["stage1_driver_teeth"], 14.0);
    assert_eq!(sent["stage1_mesh"], "external");
    assert_eq!(sent["input_speed_rad_s"], 180.0);
}

#[test]
fn edge_engine_errors_are_shown_with_their_codes() {
    for c in ["out_of_range", "infeasible", "singular"] {
        let env = Env(Some(Fake::new(json!({"ok": false, "tool": "mechanism_calc", "error": {"code": c, "message": "한국어 메시지"}}))));
        let v = run(&spec("four_bar", json!({"crank_mm": "500 mm"})), &env);
        assert_eq!(code(&v), c);
        let r = report(&v);
        assert_eq!((&r["ok"], &r["code"], &r["message"]), (&json!(false), &json!(c), &json!("한국어 메시지")));
    }
    let mut broken = Fake::new(json!({}));
    broken.reply = Err("엔진이 끊겼습니다".into());
    assert_eq!(code(&run(&spec("four_bar", json!({})), &Env(Some(broken)))), "mechanism_failed");
    let mut junk = Fake::new(json!({}));
    junk.reply = Ok("not json".into());
    assert_eq!(code(&run(&spec("four_bar", json!({})), &Env(Some(junk)))), "mechanism_failed");
}

#[test]
fn edge_no_engine_or_tool_is_unsupported_not_a_number() {
    let none = run(&spec("four_bar", json!({})), &Env(None));
    assert_eq!(none.validity(), Validity::Unsupported);
    assert_eq!(report(&none)["code"], "unsupported");
    let mut missing = Fake::new(four_bar_reply());
    missing.present = false;
    let v = run(&spec("four_bar", json!({})), &Env(Some(missing)));
    assert_eq!(v.validity(), Validity::Unsupported);
    // 팩이 도구를 모르면 걷은 옛 도구로 알리고 팩을 권하지 않는다(R0768).
    let why = report(&v)["message"].as_str().unwrap_or_default().to_owned();
    assert!(why.contains("mechanism_calc") && why.contains("걷은 옛 도구") && !why.contains("가져오세요"), "{why}");
    // 옛 BOOK 팩이 깔려 있는데 못 쓰는 때도 그 팩을 권하지 않는다.
    let mut old = Fake::new(four_bar_reply());
    (old.present, old.pack) = (false, Some("BOOK"));
    let why = report(&run(&spec("four_bar", json!({})), &Env(Some(old))))["message"].as_str().unwrap_or_default().to_owned();
    assert!(why.contains("BOOK 팩") && why.contains("제공되지 않습니다") && !why.contains("가져오"), "{why}");
    assert_eq!(run(&RawSpec::default(), &Env(None)).validity(), Validity::Unsupported);
}

#[test]
fn edge_bad_inputs_never_reach_the_engine() {
    let cases = [
        (spec("pendulum", json!({})), "unknown_kind"),
        (spec("four_bar", json!({"rod_mm": "1 mm"})), "unknown_key"),
        (spec("four_bar", json!({"crank_mm": "40 s"})), "unit_mismatch"),
        (spec("four_bar", json!({"crank_mm": "40 mm +"})), "parse_error"),
        (spec("four_bar", json!({"branch": "3"})), "type_error"),
        (spec("four_bar", json!({"crank_mm": "\"abc\""})), "type_error"),
        (spec("four_bar", json!({"crank_mm": true})), "bad_params"),
        (spec("four_bar", json!({"ground_mm": 100})), "unit_mismatch"),
        (spec("four_bar", json!([1])), "bad_params"),
        (spec("gear_train", json!({"stage1_driver_teeth": "14 mm"})), "unit_mismatch"),
    ];
    for (s, want) in cases {
        let env = Env(Some(Fake::new(four_bar_reply())));
        assert_eq!(code(&run(&s, &env)), want, "{s:?}");
        assert_eq!(env.0.as_ref().map_or(1, Fake::calls), 0, "{want}: 엔진을 불렀다");
    }
    let mut bad_diagram = spec("four_bar", json!({}));
    bad_diagram.fields.push(("diagram".into(), "\"fancy\"".into()));
    assert_eq!(code(&run(&bad_diagram, &Env(Some(Fake::new(four_bar_reply()))))), "bad_diagram");
}

#[test]
fn edge_reply_without_source_or_value_is_rejected() {
    for key in ["source", "values"] {
        let mut reply = four_bar_reply();
        if let Some(m) = reply[key].as_object_mut() {
            m.remove("rocker_angle_deg");
        }
        assert_eq!(code(&run(&spec("four_bar", json!({})), &Env(Some(Fake::new(reply))))), "bad_reply", "{key}");
    }
}

#[test]
fn regression_reads_signature_and_empty_params() {
    let s = spec("slider_crank", json!({"crank_mm": "r * 2", "rod_mm": "b + r", "theta_deg": "30 deg", "branch": ""}));
    assert_eq!(mechanism::reads(&s), vec!["r".to_owned(), "b".to_owned()]);
    assert!(mechanism::reads(&RawSpec::default()).is_empty());
    assert_ne!(mechanism::signature(&s), mechanism::signature(&spec("slider_crank", json!({}))));
    assert_eq!(mechanism::mechanisms().collect::<Vec<_>>(), ["slider_crank", "four_bar", "gear_train"]);
    // 빈 식은 엔진 기본값 — 보내는 입력은 mechanism 하나뿐.
    let env = Env(Some(Fake::new(four_bar_reply())));
    run(&spec("four_bar", json!({"crank_mm": "  "})), &env);
    assert_eq!(env.sent(), json!({"mechanism": "four_bar"}));
}

#[test]
fn regression_figure_only_region_is_no_calculation_not_an_error() {
    // 계산 없는 메커니즘북 기구(R4): kind 없이 figure 만 — 엔진을 부르지 않고 오류도 아닌 '계산 없음'.
    let fake = Fake::new(four_bar_reply());
    let only = RawSpec { fields: vec![("figure".into(), json!("ball_screw").to_string()), ("diagram".into(), json!("qualitative").to_string())] };
    let env = Env(Some(fake));
    let v = run(&only, &env);
    assert_eq!(v.validity(), Validity::Unsupported);
    assert!(report(&v)["message"].as_str().unwrap_or_default().contains("계산 없는 정성 도식"));
    assert_eq!(env.0.as_ref().map(Fake::calls), Some(0));
    assert!(mechanism::KEYS.contains(&"figure"));
}
