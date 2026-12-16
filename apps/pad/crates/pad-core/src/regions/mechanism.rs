//! mechanism 영역(design-plan 2.1) 저장 모양: 알려진 키 `kind`(기구 종류)·`params`(엔진 입력 키 → 패드 식)·`source`·`diagram`(quantitative|qualitative)·`figure`(계산 없는 메커니즘북 기구의 도식 id, R4) 만 JSON 원문으로 `RawSpec` 에 쥐고 나머지 키는 `Region.extra`.
//! 평가(P3-M2, [`evaluate_mechanism`]): 식을 영역 환경에서 풀어 엔진 도구 `mechanism_calc`(OdysseySelector E5, docs/mechanism_calc.md)의 입력 단위로 바꿔 부르고,
//! 결과를 `Record`(값 키 → 단위 붙은 수치, `report_json` = 화면용 보고)로 돌려준다. 식·계수·출처는 엔진이 쥔다 — 패드는 계산하지 않고 응답의 `source` 를 그대로 싣는다.
use super::RawSpec;
use crate::{Environment, Evaluation, Validity, Value, evaluate, unit_expr::resolve_with, value::{error, unit_result}};
use indexmap::IndexMap;
use pad_parse::{Expr, Kind, Name, Source, deps, parse};
use pad_units::{Meta, Unit, UnitTable, from_unit, to_unit};
use serde_json::{Value as Json, json};

pub type Spec = RawSpec;

/// 영역 객체에서 이 종류가 가져가는 키(순서 = 새 영역을 쓸 때의 순서).
pub const KEYS: &[&str] = &["kind", "params", "source", "diagram", "figure"];

/// 부르는 엔진 도구 이름.
pub const TOOL: &str = "mechanism_calc";

/// 엔진 `mechanism` 값 → (입력 키·단위, 출력 키·단위). 단위 글은 패드 단위 식, `""` 는 무차원, `"text"` 는 글.
/// 근거: docs/mechanism_calc.md "입력과 출력" 표, webapp/tools/mechanism_calc/tool.json 의 `inputs[].unit` (OdysseySelector f541758d).
type Table = &'static [(&'static str, &'static str)];
const MECHANISMS: &[(&str, Table, Table)] = &[
    (
        "slider_crank",
        &[("crank_mm", "mm"), ("rod_mm", "mm"), ("offset_mm", "mm"), ("theta_deg", "deg"), ("omega_rad_s", "rad/s"), ("alpha_rad_s2", "rad/s^2"), ("branch", "text")],
        &[("position_mm", "mm"), ("velocity_mm_s", "mm/s"), ("acceleration_mm_s2", "mm/s^2"), ("rod_angle_deg", "deg"), ("rod_omega_rad_s", "rad/s"), ("rod_alpha_rad_s2", "rad/s^2")],
    ),
    (
        "four_bar",
        &[("ground_mm", "mm"), ("crank_mm", "mm"), ("coupler_mm", "mm"), ("rocker_mm", "mm"), ("theta_deg", "deg"), ("branch", "text")],
        &[("coupler_angle_deg", "deg"), ("rocker_angle_deg", "deg"), ("transmission_angle_deg", "deg"), ("grashof", "text")],
    ),
    (
        "gear_train",
        &[
            ("stage_count", ""), ("stage1_driver_teeth", ""), ("stage1_driven_teeth", ""), ("stage1_mesh", "text"),
            ("stage2_driver_teeth", ""), ("stage2_driven_teeth", ""), ("stage2_mesh", "text"),
            ("stage3_driver_teeth", ""), ("stage3_driven_teeth", ""), ("stage3_mesh", "text"),
            ("input_speed_rad_s", "rad/s"), ("input_torque_Nm", "N*m"),
        ],
        &[("speed_ratio", ""), ("torque_ratio", ""), ("output_speed_rad_s", "rad/s"), ("output_torque_Nm", "N*m")],
    ),
];

/// 기구 종류 이름들. 시험이 목록·순서를 지킨다(화면은 안 부른다).
#[doc(hidden)]
pub fn mechanisms() -> impl Iterator<Item = &'static str> {
    MECHANISMS.iter().map(|m| m.0)
}

pub fn signature(spec: &Spec) -> String {
    format!("{spec:?}")
}

pub fn defines(_: &Spec) -> Vec<String> {
    Vec::new()
}

fn text(spec: &Spec, key: &str) -> Option<String> {
    serde_json::from_str::<String>(spec.get(key)?).ok()
}

/// `params` 의 (키, 식 글) 목록. 숫자 리터럴(JSON 수)도 식 글로 받는다. 빈 식은 건너뛴다(엔진 기본값).
fn params(spec: &Spec) -> Result<Vec<(String, String)>, Value> {
    let Some(raw) = spec.get("params") else { return Ok(Vec::new()) };
    let Ok(Json::Object(map)) = serde_json::from_str::<Json>(raw) else {
        return Err(error("bad_params", "params 는 {입력 키: 식} 객체여야 합니다"));
    };
    let mut out = Vec::new();
    for (k, v) in map {
        let expr = match v {
            Json::String(s) => s,
            Json::Number(n) => n.to_string(),
            _ => return Err(error("bad_params", format!("params.{k}: 식은 글이나 수여야 합니다"))),
        };
        if !expr.trim().is_empty() {
            out.push((k, expr));
        }
    }
    Ok(out)
}

/// 식들이 읽는 바깥 이름(처음 나온 순서·중복 없음). 읽지 못하는 식은 건너뛴다(평가가 오류로 알린다).
pub fn reads(spec: &Spec) -> Vec<String> {
    let units = UnitTable::builtin();
    let mut out: Vec<String> = Vec::new();
    for (_, expr) in params(spec).unwrap_or_default() {
        let Ok(parsed @ Source::Fragment(_)) = parse(&expr, Kind::Fragment) else { continue };
        let d = deps(&parsed, &|n: &Name| units.is_unit(&n.to_string()));
        for n in d.uses.iter().chain(&d.calls) {
            if !out.contains(&n.to_string()) {
                out.push(n.to_string());
            }
        }
    }
    out
}

fn unsupported(headline: &str) -> Value {
    let fields = IndexMap::from([
        ("verdict".to_owned(), Value::Str("unsupported".into())),
        ("headline".to_owned(), Value::Str(headline.into())),
        ("complete".to_owned(), Value::Bool(false)),
    ]);
    Value::Record { fields, validity: Validity::Unsupported }
}

pub(crate) fn parse_unit(unit: &str, units: &UnitTable) -> Result<Unit, Value> {
    let bad = |why: String| error("unknown_unit", format!("단위 '{unit}' 를 패드 단위 표에서 찾지 못했습니다: {why}"));
    let Ok(Source::Fragment(Expr::Conv(_, u))) = parse(&format!("0 to {unit}"), Kind::Fragment) else { return Err(bad("단위 식이 아닙니다".into())) };
    resolve_with(&u, units, &|_: &Name| None).map_err(|e| match e {
        Value::Error { msg, .. } => bad(msg),
        other => other,
    })
}

/// 식 값 하나 → 엔진 입력 JSON 값. 수치는 입력 키의 엔진 단위 숫자(환산 잡음은 15자리로 걷음), 글 키는 글만.
fn input_json(key: &str, unit: &str, value: &Value, units: &UnitTable) -> Result<Json, Value> {
    let prefix = |e: Value| match e {
        Value::Error { code, msg, origin } => Value::Error { code, msg: format!("입력 {key}: {msg}"), origin },
        other => other,
    };
    value.ready().map_err(prefix)?;
    if unit == "text" {
        return match value {
            Value::Str(s) => Ok(Json::String(s.to_string())),
            _ => Err(error("type_error", format!("입력 {key}: 글(\"plus\" 처럼 따옴표)이 필요합니다"))),
        };
    }
    if !matches!(value, Value::Quantity { .. }) {
        return Err(error("type_error", format!("입력 {key}: 수치가 필요합니다")));
    }
    let (v, meta) = value.real().map_err(prefix)?;
    let number = if unit.is_empty() {
        if !meta.dim.is_dimensionless() {
            return Err(error("unit_mismatch", format!("입력 {key}: 무차원 수치가 필요합니다")));
        }
        v
    } else {
        let u = parse_unit(unit, units).map_err(prefix)?;
        unit_result(to_unit(v, &meta, &u)).map_err(prefix)?
    };
    let clean: f64 = format!("{number:.14e}").parse().unwrap_or(number);
    serde_json::Number::from_f64(clean).map(Json::Number).ok_or_else(|| error("non_finite", format!("입력 {key}: 유한하지 않은 수치입니다")))
}

/// 응답 `values` 한 칸 → 패드 값. 수치는 엔진 단위로 읽어 SI 로 보관한다.
fn output_value(key: &str, unit: &str, raw: &Json, units: &UnitTable) -> Value {
    if unit == "text" {
        return raw.as_str().map_or_else(|| error("bad_reply", format!("{key}: 글이 아닙니다")), |s| Value::Str(s.into()));
    }
    let Some(x) = raw.as_f64() else { return error("bad_reply", format!("{key}: 수치가 아닙니다")) };
    let (v, meta) = if unit.is_empty() {
        (x, Meta::default())
    } else {
        match parse_unit(unit, units).and_then(|u| unit_result(from_unit(x, &u))) {
            Ok(pair) => pair,
            Err(e) => return e,
        }
    };
    Value::Quantity { v, meta, validity: Validity::Complete }
}

/// 영역 평가의 본체. 실패는 오류 값(엔진의 `out_of_range`·`infeasible`·`singular` 코드를 그대로 싣는다), 엔진이 없으면 unsupported.
fn run(spec: &Spec, env: &dyn Environment, units: &UnitTable) -> Result<Value, Value> {
    let Some(kind) = text(spec, "kind").filter(|k| !k.is_empty()) else {
        // figure 만 있는 영역은 계산 없는 정성 도식이다 — 오류가 아니라 '계산 없음'.
        return Ok(unsupported(if spec.get("figure").is_some() { "계산 없는 정성 도식입니다" } else { "기구 종류를 고르세요" }));
    };
    let Some((_, inputs, outputs)) = MECHANISMS.iter().find(|m| m.0 == kind) else {
        return Err(error("unknown_kind", format!("모르는 기구 종류 '{kind}' (slider_crank·four_bar·gear_train)")));
    };
    if let Some(d) = text(spec, "diagram").filter(|d| !matches!(d.as_str(), "quantitative" | "qualitative")) {
        return Err(error("bad_diagram", format!("diagram '{d}' 은 quantitative 나 qualitative 여야 합니다")));
    }
    let mut body = serde_json::Map::from_iter([("mechanism".to_owned(), Json::String(kind.clone()))]);
    for (key, expr) in params(spec)? {
        let Some((_, unit)) = inputs.iter().find(|i| i.0 == key) else {
            return Err(error("unknown_key", format!("params.{key}: {kind} 기구의 입력이 아닙니다")));
        };
        let parsed = match parse(&expr, Kind::Fragment) {
            Ok(Source::Fragment(e)) => e,
            Ok(_) => return Err(error("parse_error", format!("{key}: 식이 아닙니다"))),
            Err(e) => return Err(error("parse_error", format!("{key}: {e}"))),
        };
        let value = evaluate(&Source::Fragment(parsed), env, units).value;
        body.insert(key.clone(), input_json(&key, unit, &value, units)?);
    }
    let Some(engine) = env.selector() else { return Ok(unsupported("셀렉터 엔진이 묶여 있지 않습니다")) };
    if engine.tool(TOOL).is_none() {
        return Ok(unsupported(&format!("도구 '{TOOL}' 가 없습니다 — 공용(BOOK) 팩을 가져오세요")));
    }
    let reply = engine.calc(TOOL, &Json::Object(body).to_string()).map_err(|why| error("mechanism_failed", why))?;
    let Ok(reply) = serde_json::from_str::<Json>(&reply) else { return Err(error("mechanism_failed", "엔진 응답이 JSON 이 아닙니다")) };
    match reply["ok"].as_bool() {
        Some(true) => {}
        Some(false) => {
            let code = reply["error"]["code"].as_str().unwrap_or("mechanism_error");
            return Err(error(code, reply["error"]["message"].as_str().unwrap_or("기구 계산이 거부되었습니다")));
        }
        None => return Err(error("mechanism_failed", "엔진 응답에 ok 가 없습니다")),
    }
    let mut fields: IndexMap<String, Value> = IndexMap::from([("mechanism".to_owned(), Value::Str(kind.as_str().into())), ("complete".to_owned(), Value::Bool(true))]);
    let mut shown = Vec::new();
    for (key, unit) in *outputs {
        // 출처 없는 값은 화면에 못 보인다(근거 없는 수식 금지) — 계약 위반으로 멈춘다.
        if reply["values"][key].is_null() || !reply["source"][key].is_object() {
            return Err(error("bad_reply", format!("엔진 응답에 {key} 의 값이나 출처가 없습니다")));
        }
        let raw = &reply["values"][key];
        fields.insert((*key).to_owned(), output_value(key, unit, raw, units));
        shown.push(json!({ "key": key, "unit": unit, "value": raw }));
    }
    let report = json!({ "ok": true, "mechanism": kind, "input": reply["input"], "values": shown, "source": reply["source"], "notes": reply["notes"] });
    fields.insert("report_json".into(), Value::Str(report.to_string().as_str().into()));
    Ok(Value::Record { fields, validity: Validity::Complete })
}

/// 영역 하나의 평가(직접 호출 API). 문서 평가기에 잇는 곳은 리더가 정한다.
pub fn evaluate_mechanism(spec: &Spec, env: &dyn Environment, units: &UnitTable) -> Evaluation {
    run(spec, env, units).unwrap_or_else(|e| e).into()
}

/// 평가 값 → 화면용 보고 `{ok, …}`. 성공은 `report_json` 그대로, 오류·unsupported 는 `{ok:false, code, message}`.
pub fn report(value: &Value) -> Json {
    match value {
        Value::Record { fields, validity: Validity::Complete } => match fields.get("report_json") {
            Some(Value::Str(s)) => serde_json::from_str(s).unwrap_or_else(|_| json!({ "ok": false, "code": "bad_report", "message": "보고를 읽지 못했습니다" })),
            _ => json!({ "ok": false, "code": "bad_report", "message": "보고가 없습니다" }),
        },
        Value::Record { fields, .. } => {
            let headline = match fields.get("headline") {
                Some(Value::Str(s)) => s.to_string(),
                _ => String::new(),
            };
            json!({ "ok": false, "code": "unsupported", "message": headline })
        }
        Value::Error { code, msg, .. } => json!({ "ok": false, "code": code, "message": msg }),
        _ => json!({ "ok": false, "code": "bad_report", "message": "기구 영역 값이 아닙니다" }),
    }
}
