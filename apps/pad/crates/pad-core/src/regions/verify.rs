//! 검증 블록. 저장 키는 C1 의 `reference`·`tol`·`tol_source` 에 비교 대상 식 `target` 하나를 더했다(R-pad-imgver, 오디세이 결정 2026-11-17).
//! 재계산(`evaluate_verify`)이 `target` 을 그 자리의 범위로 평가해 `compare` 로 통과/실패/미지원을 낸다. `target` 이 없는 옛 블록은 미지원이다.
use super::RawSpec;
use crate::{
    Environment, Evaluation, Validity, Value, evaluate,
    value::{error, unit_error},
};
use indexmap::IndexMap;
use pad_units::{Meta, UnitTable};
use serde_json::{Value as Json, json};

pub type Spec = RawSpec;

/// 영역 객체에서 이 종류가 가져가는 키(순서 = 새 영역을 쓸 때의 순서).
/// `target`(비교 대상 식 글 — 변수 이름이나 식)만 선택이고 앞의 셋은 필수다.
pub const KEYS: &[&str] = &["reference", "tol", "tol_source", "target"];

/// 판정과 입력 오류는 별개다. 지원하지 않는 자료형·미완료 결과는 실패 판정이 아니다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Fail,
    Unsupported,
}

impl Verdict {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pass => "통과",
            Self::Fail => "실패",
            Self::Unsupported => "미지원",
        }
    }

    /// 콘솔·화면이 읽는 판정 이름(영문 소문자).
    pub fn code(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::Unsupported => "unsupported",
        }
    }
}

/// 평가 전에 필수값을 검사한다. 모르는 본문 모양은 보존하고 판정 시 미지원으로 둔다.
/// 비어 있는 초안도 저장은 가능하다. 필수값 부재를 기본값으로 채우지 않는다.
/// `target` 은 선택이다 — 없거나 빈 글이면 옛 블록으로 보고 판정은 미지원이다.
pub fn check(spec: &Spec) -> Result<(), String> {
    spec.check(KEYS)?;
    for key in KEYS {
        let Some(raw) = spec.get(key) else {
            if *key == "target" {
                continue;
            }
            return Err(format!("검증 블록에 '{key}' 값이 필요합니다"));
        };
        let value: serde_json::Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        if *key == "target" {
            if !(value.is_null() || value.is_string()) {
                return Err("target 은 비교 대상 식을 적은 문자열이어야 합니다".into());
            }
            continue;
        }
        if value.is_null() || value.as_str().is_some_and(|s| s.trim().is_empty()) {
            return Err(format!("검증 블록의 '{key}' 값이 비어 있습니다"));
        }
        if *key == "tol_source" && !value.is_string() {
            return Err("tol_source 는 허용치 근거를 적은 문자열이어야 합니다".into());
        }
        if *key == "tol" && value.as_f64().is_some_and(|v| v < 0.0) {
            return Err("허용치는 음수일 수 없습니다".into());
        }
    }
    Ok(())
}

/// 이미 평가된 실제값·기준값·허용치를 비교한다(수치는 SI, 표시 단위는 사용하지 않음).
/// [사용자 2026-11-09] 허용치는 절대 오차 한계이며 `|actual-reference| <= tolerance`이면 통과.
/// 상대 허용치·기본 허용치·추가 epsilon은 추측하지 않는다. 출처는 호출 시에도 필수다.
pub fn compare(
    actual: &Value,
    reference: &Value,
    tolerance: &Value,
    tol_source: &str,
) -> Result<Verdict, Value> {
    if tol_source.trim().is_empty() {
        return Err(error(
            "verify_input",
            "허용치 근거(tol_source)가 필요합니다",
        ));
    }
    // 오류는 미지원으로 숨기지 않는다. unsupported 오류만 미지원 판정으로 바꾼다.
    for value in [actual, reference, tolerance] {
        if let Value::Error { code, .. } = value
            && code != "unsupported"
        {
            return Err(value.clone());
        }
    }
    let scalar = |value: &Value| -> Result<Option<(f64, Meta)>, Value> {
        let Value::Quantity { v, meta, validity } = value else {
            return Ok(None);
        };
        if !v.is_finite() {
            return Err(error("non_finite", "검증 수치는 유한해야 합니다"));
        }
        meta.validate_value(*v).map_err(unit_error)?;
        Ok((*validity == Validity::Complete).then(|| (*v, meta.clone())))
    };
    // 지원하지 않는 실제값도 잘못된 허용치를 가리지 않게 세 입력을 먼저 검사한다.
    let (a, r, t) = (scalar(actual)?, scalar(reference)?, scalar(tolerance)?);
    if matches!(tolerance, Value::Quantity { v, .. } if *v < 0.0) {
        return Err(error("verify_input", "허용치는 음수일 수 없습니다"));
    }
    let (Some((a, am)), Some((r, rm)), Some((t, tm))) = (a, r, t) else {
        return Ok(Verdict::Unsupported);
    };
    am.compare(&rm).map_err(unit_error)?;
    // 절대 온도의 차이는 온도 간격이다. °C 자체를 허용치로 쓰는 실수를 막는다.
    let delta_meta = am.sub(&rm).map_err(unit_error)?;
    delta_meta.compare(&tm).map_err(unit_error)?;
    Ok(if (a - r).abs() <= t {
        Verdict::Pass
    } else {
        Verdict::Fail
    })
}

pub fn signature(spec: &Spec) -> String {
    format!("{spec:?}")
}

pub fn defines(_: &Spec) -> Vec<String> {
    Vec::new()
}

/// 키의 JSON 값이 글이면 그 글(없음·null·글이 아닌 값은 None).
fn text(spec: &Spec, key: &str) -> Option<String> {
    serde_json::from_str::<String>(spec.get(key)?).ok()
}

/// 비교 대상·기준값·허용치 식이 읽는 이름 — 이 이름이 바뀌면 판정을 다시 낸다. `is_unit` 은 수식 영역과 같은 규칙(문서가 정의한 이름은 단위 이름과 같아도 변수).
pub fn reads(spec: &Spec, is_unit: &dyn Fn(&str) -> bool) -> Vec<String> {
    ["target", "reference", "tol"]
        .iter()
        .filter_map(|key| text(spec, key))
        .flat_map(|src| super::math::names(&src, is_unit).1)
        .collect()
}

/// 식 글 하나를 영역 환경에서 평가한다. 구문 오류도 오류 값이다.
fn eval_text(src: &str, env: &dyn Environment, units: &UnitTable) -> Value {
    match pad_parse::parse(src, pad_parse::Kind::Fragment) {
        Ok(parsed) => evaluate(&parsed, env, units).value,
        Err(e) => error("parse_error", e.to_string()),
    }
}

/// 기준값·허용치: 수(JSON 숫자)는 무차원 값, 글은 식으로 평가한다. 그 밖의 모양은 입력 오류.
fn operand(spec: &Spec, key: &str, label: &str, env: &dyn Environment, units: &UnitTable) -> Result<Value, Value> {
    let raw = spec.get(key).and_then(|r| serde_json::from_str::<Json>(r).ok());
    match raw {
        Some(Json::Number(n)) => n.as_f64().map(Value::number).ok_or_else(|| error("verify_input", format!("{label}이(가) 수로 읽히지 않습니다"))),
        Some(Json::String(s)) => Ok(eval_text(&s, env, units)),
        _ => Err(error("verify_input", format!("{label}은(는) 수 또는 식 글이어야 합니다"))),
    }
}

fn unsupported_record(reason: String, tol_source: &str) -> Value {
    let verdict = Verdict::Unsupported;
    let fields = IndexMap::from([
        ("verify".to_owned(), Value::Str(verdict.code().into())),
        ("label".to_owned(), Value::Str(verdict.label().into())),
        ("reason".to_owned(), Value::Str(reason.into())),
        ("tol_source".to_owned(), Value::Str(tol_source.into())),
    ]);
    Value::Record { fields, validity: Validity::Unsupported }
}

fn scalar(value: &Value) -> Option<(f64, &Meta)> {
    match value {
        Value::Quantity { v, meta, validity: Validity::Complete } => Some((*v, meta)),
        _ => None,
    }
}

/// 글 앞의 수 리터럴을 뗀 나머지(`250 MPa` → `MPa`). 수로 시작하지 않으면 None.
fn unit_suffix(src: &str) -> Option<&str> {
    let s = src.trim().trim_start_matches('-');
    let digits = |t: &str| t.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(t.len());
    let mut end = digits(s);
    if end == 0 {
        return None;
    }
    if let Some(rest) = s[end..].strip_prefix(['e', 'E']) {
        let sign = usize::from(rest.starts_with(['+', '-']));
        if rest[sign..].starts_with(|c: char| c.is_ascii_digit()) {
            end += 1 + sign + digits(&rest[sign..]);
        }
    }
    Some(s[end..].trim()).filter(|u| !u.is_empty())
}

/// 표시 단위: 기준값·허용치·대상 글에 적은 단위가 먼저(같은 차원이면 네 수치를 그 단위로 환산), 없으면 None(SI 로 보인다).
/// 수식 영역 `-> 단위` 환산과 같은 `to_unit` 을 쓴다. 표시 전용이라 값은 바뀌지 않는다.
fn shown(spec: &Spec, vals: [(&str, f64, &Meta); 4], units: &UnitTable) -> Option<Value> {
    ["reference", "tol", "target"].iter().filter_map(|k| text(spec, k)).find_map(|src| {
        let unit = super::mechanism::parse_unit(unit_suffix(&src)?, units).ok()?;
        let mut fields = IndexMap::new();
        for (key, v, meta) in vals {
            let shown = pad_units::to_unit(v, meta, &unit).ok().filter(|x| x.is_finite())?;
            fields.insert(key.to_owned(), Value::number(shown));
        }
        fields.insert("unit".to_owned(), Value::Str(unit_suffix(&src)?.into()));
        Some(Value::Record { fields, validity: Validity::Complete })
    })
}

fn run(spec: &Spec, env: &dyn Environment, units: &UnitTable) -> Result<Value, Value> {
    check(spec).map_err(|why| error("verify_input", why))?;
    let tol_source = text(spec, "tol_source").unwrap_or_default();
    let Some(target) = text(spec, "target").filter(|t| !t.trim().is_empty()) else {
        return Ok(unsupported_record("비교 대상(target)이 없는 옛 검증 블록입니다 — 비교 대상 식을 적으세요".into(), &tol_source));
    };
    let reference = operand(spec, "reference", "기준값", env, units)?;
    let tol = operand(spec, "tol", "허용치", env, units)?;
    let actual = eval_text(&target, env, units);
    // 대상을 못 구한 것은 실패가 아니다 — 이유를 달아 미지원으로 둔다.
    if let Value::Error { msg, .. } = &actual {
        return Ok(unsupported_record(format!("비교 대상 '{target}' 을(를) 계산하지 못했습니다: {msg}"), &tol_source));
    }
    // 유한하지 않은 수치(입력·차이)는 통과/실패를 낼 수 없다 — 이유를 달아 미지원으로 둔다.
    if let Some((name, _)) = [("비교 대상", &actual), ("기준값", &reference), ("허용치", &tol)].into_iter().find(|(_, v)| matches!(v, Value::Quantity { v, .. } if !v.is_finite())) {
        return Ok(unsupported_record(format!("{name}이(가) 유한한 수치가 아닙니다"), &tol_source));
    }
    let verdict = compare(&actual, &reference, &tol, &tol_source)?;
    let (Some((a, am)), Some((r, rm)), Some((t, tm))) = (scalar(&actual), scalar(&reference), scalar(&tol)) else {
        let which = [("비교 대상", &actual), ("기준값", &reference), ("허용치", &tol)].into_iter().find(|(_, v)| scalar(v).is_none()).map_or("입력", |(n, _)| n);
        return Ok(unsupported_record(format!("{which}이(가) 계산이 끝난 수치가 아닙니다"), &tol_source));
    };
    if !(a - r).is_finite() {
        return Ok(unsupported_record("실제값과 기준값의 차이가 유한하지 않습니다(넘침)".into(), &tol_source));
    }
    // compare 가 통과했으므로 두 단위는 맞는다 — 차이의 단위는 실제값과 기준값의 뺄셈 규칙을 따른다.
    let diff_meta = am.sub(rm).map_err(unit_error)?;
    let shown = shown(spec, [("actual", a, am), ("reference", r, rm), ("diff", a - r, &diff_meta), ("tol", t, tm)], units);
    let mut fields = IndexMap::from([
        ("verify".to_owned(), Value::Str(verdict.code().into())),
        ("label".to_owned(), Value::Str(verdict.label().into())),
        ("actual".to_owned(), actual.clone()),
        ("reference".to_owned(), reference.clone()),
        ("diff".to_owned(), Value::Quantity { v: a - r, meta: diff_meta, validity: Validity::Complete }),
        ("tol".to_owned(), tol),
        ("tol_source".to_owned(), Value::Str(tol_source.into())),
    ]);
    fields.extend(shown.map(|s| ("shown".to_owned(), s)));
    // 환율표가 있는 문서는 화폐 축 단위 글이 기준 화폐 이름이다 — `report` 가 레코드만 보고 단위 글을 내므로 함께 싣는다(환율표 없는 문서의 레코드는 그대로).
    if units.currency_symbol() != "$" {
        fields.insert("currency".to_owned(), Value::Str(units.currency_symbol().into()));
    }
    Ok(Value::Record { fields, validity: Validity::Complete })
}

/// 재계산 값: 판정 레코드(`report` 가 JSON 으로 읽는다). 입력·단위 오류는 오류 값, 대상이 오류·미완료면 미지원 레코드.
pub fn evaluate_verify(spec: &Spec, env: &dyn Environment, units: &UnitTable) -> Evaluation {
    run(spec, env, units).unwrap_or_else(|e| e).into()
}

/// 판정 레코드 → `{verdict, label, reason?, tol_source, actual?, reference?, diff?, tol?}`(수치는 `{v, unit}` — SI 값과 SI 단위 글). 검증 값이 아니면 None.
pub fn report(value: &Value) -> Option<Json> {
    let Value::Record { fields, .. } = value else { return None };
    let Some(Value::Str(code)) = fields.get("verify") else { return None };
    let mut out = json!({ "verdict": &**code });
    for key in ["label", "reason", "tol_source"] {
        if let Some(Value::Str(s)) = fields.get(key) {
            out[key] = json!(&**s);
        }
    }
    // 표시 단위가 정해졌으면(`shown`) 그 단위의 수치, 아니면 SI 수치와 SI 단위 글.
    let shown = match fields.get("shown") {
        Some(Value::Record { fields, .. }) => Some(fields),
        _ => None,
    };
    let shown_unit = shown.and_then(|f| match f.get("unit") {
        Some(Value::Str(u)) => Some(&**u),
        _ => None,
    });
    let currency = match fields.get("currency") {
        Some(Value::Str(c)) => &**c,
        _ => "$",
    };
    for key in ["actual", "reference", "diff", "tol"] {
        let Some((v, meta)) = fields.get(key).and_then(scalar) else { continue };
        out[key] = match (shown.and_then(|f| f.get(key)).and_then(scalar), shown_unit) {
            (Some((sv, _)), Some(unit)) => {
                out["display"] = json!(unit);
                json!({ "v": sv, "unit": unit })
            }
            _ => json!({ "v": v, "unit": if meta.dim.is_dimensionless() { String::new() } else { pad_units::si_unit_text(&meta.dim, currency) } }),
        };
    }
    Some(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use pad_parse::{Kind, parse};
    use pad_units::UnitTable;

    fn value(text: &str) -> Value {
        crate::evaluate(
            &parse(text, Kind::Fragment).unwrap(),
            &(),
            &UnitTable::builtin(),
        )
        .value
    }

    fn spec() -> Spec {
        Spec {
            fields: vec![
                ("reference".into(), "1".into()),
                ("tol".into(), "0".into()),
                ("tol_source".into(), "\"시험 근거\"".into()),
            ],
        }
    }

    #[test]
    fn regression_three_verdicts_and_labels() {
        let run = |a: Value| compare(&a, &Value::number(1.0), &Value::number(0.0), "시험 근거");
        assert_eq!(run(Value::number(1.0)), Ok(Verdict::Pass));
        assert_eq!(run(Value::number(2.0)), Ok(Verdict::Fail));
        assert_eq!(run(Value::Bool(true)), Ok(Verdict::Unsupported));
        assert_eq!(
            [
                Verdict::Pass.label(),
                Verdict::Fail.label(),
                Verdict::Unsupported.label()
            ],
            ["통과", "실패", "미지원"]
        );
    }

    #[test]
    fn edge_missing_null_blank_and_negative_inputs() {
        for key in KEYS.iter().filter(|k| **k != "target") {
            let mut s = spec();
            s.fields.retain(|(k, _)| k != key);
            assert!(check(&s).is_err(), "{key}");
            for raw in ["null", "\"  \""] {
                s.fields.push((key.to_string(), raw.into()));
                assert!(check(&s).is_err(), "{key}: {raw}");
                s.fields.pop();
            }
        }
        assert!(check(&spec()).is_ok());
        let mut s = spec();
        s.fields[1].1 = "-1".into();
        assert!(check(&s).is_err());
        s = spec();
        s.fields[2].1 = "1".into();
        assert!(check(&s).is_err());
    }

    #[test]
    fn integration_regression_different_units_and_dimensions() {
        assert_eq!(
            compare(
                &value("1000 mm"),
                &value("1 m"),
                &value("0 mm"),
                "SI 단위 환산"
            ),
            Ok(Verdict::Pass)
        );
        assert_eq!(
            compare(
                &value("1002 mm"),
                &value("1 m"),
                &value("1 mm"),
                "시험 한계"
            ),
            Ok(Verdict::Fail)
        );
        assert!(compare(&value("1 s"), &value("1 m"), &value("0 m"), "시험").is_err());
        assert!(compare(&value("1 m"), &value("1 m"), &value("1 s"), "시험").is_err());
        assert!(compare(&value("1 Hz"), &value("1 rad/s"), &value("1 Hz"), "시험").is_err());
    }

    #[test]
    fn golden_edge_inclusive_boundary_zero_and_no_epsilon() {
        // 이진수로 정확한 정수: 차이 1은 허용치 1과 같아서 통과, 0이면 실패.
        assert_eq!(
            compare(
                &Value::number(2.0),
                &Value::number(1.0),
                &Value::number(1.0),
                "정확한 정수 경계"
            ),
            Ok(Verdict::Pass)
        );
        assert_eq!(
            compare(
                &Value::number(f64::MIN_POSITIVE),
                &Value::number(0.0),
                &Value::number(0.0),
                "정확 비교"
            ),
            Ok(Verdict::Fail)
        );
        assert_eq!(
            compare(
                &Value::number(f64::MAX),
                &Value::number(-f64::MAX),
                &Value::number(f64::MAX),
                "넘침 경계"
            ),
            Ok(Verdict::Fail)
        );
    }

    #[test]
    fn edge_incomplete_errors_and_nonfinite_never_pass() {
        for validity in [Validity::Partial, Validity::Unsupported, Validity::Stale] {
            let a = Value::Quantity {
                v: 1.0,
                meta: Meta::default(),
                validity,
            };
            for args in [
                (&a, &Value::number(1.0), &Value::number(0.0)),
                (&Value::number(1.0), &a, &Value::number(0.0)),
                (&Value::number(1.0), &Value::number(1.0), &a),
            ] {
                assert_eq!(
                    compare(args.0, args.1, args.2, "시험"),
                    Ok(Verdict::Unsupported)
                );
            }
        }
        assert_eq!(
            compare(
                &error("unsupported", "미지원"),
                &Value::number(1.0),
                &Value::number(0.0),
                "시험"
            ),
            Ok(Verdict::Unsupported)
        );
        assert!(
            compare(
                &error("division_by_zero", "0 나눗셈"),
                &Value::number(1.0),
                &Value::number(0.0),
                "시험"
            )
            .is_err()
        );
        for n in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let a = Value::Quantity {
                v: n,
                meta: Meta::default(),
                validity: Validity::Complete,
            };
            assert!(compare(&a, &Value::number(1.0), &Value::number(0.0), "시험").is_err());
        }
        assert!(
            compare(
                &Value::number(1.0),
                &Value::number(1.0),
                &Value::number(-1.0),
                "시험"
            )
            .is_err()
        );
        assert!(
            compare(
                &Value::number(1.0),
                &Value::number(1.0),
                &Value::number(0.0),
                " "
            )
            .is_err()
        );
    }

    // --- 재계산 연결(target): 문서를 풀어 판정 레코드를 읽는다 ---
    use crate::{Document, EditOp, Engine, Region, RegionBody, Section, evaluate_document};
    use serde_json::json;

    fn block(fields: serde_json::Value) -> Region {
        let fields = fields.as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.to_string())).collect();
        Region { id: "v".into(), body: RegionBody::Verify(Spec { fields }), ..Default::default() }
    }

    fn math(id: &str, source: &str) -> Region {
        Region { id: id.into(), body: RegionBody::Math { source: source.into() }, ..Default::default() }
    }

    fn doc(regions: Vec<Region>) -> Document {
        Document { sections: vec![Section { regions, ..Default::default() }], ..Default::default() }
    }

    fn judged(regions: Vec<Region>) -> Evaluation {
        evaluate_document(&doc(regions), &(), &UnitTable::builtin()).regions.get("v").unwrap().clone()
    }

    fn verdict(e: &Evaluation) -> String {
        report(&e.value).map_or_else(|| format!("보고 없음: {:?}", e.value), |r| r["verdict"].as_str().unwrap().to_owned())
    }

    fn full(target: serde_json::Value) -> serde_json::Value {
        json!({"reference": "1 m", "tol": "2 mm", "tol_source": "시험 근거", "target": target})
    }

    #[test]
    fn regression_target_gives_pass_fail_and_unsupported() {
        let run = |def: &str| judged(vec![math("x", def), block(full(json!("x")))]);
        let pass = run("x := 1001 mm");
        assert_eq!(verdict(&pass), "pass");
        let r = report(&pass.value).unwrap();
        assert_eq!(r["label"], "통과");
        assert_eq!(r["diff"]["unit"], "m");
        assert!((r["diff"]["v"].as_f64().unwrap() - 0.001).abs() < 1e-12);
        assert_eq!(r["tol_source"], "시험 근거");
        let fail = run("x := 1010 mm");
        assert_eq!((verdict(&fail), report(&fail.value).unwrap()["label"].clone()), ("fail".into(), json!("실패")));
        // 대상이 오류·정의 없음·수치 아님이면 실패가 아니라 미지원이다.
        for e in [judged(vec![block(full(json!("nothing")))]), judged(vec![math("x", "x := \"글\""), block(full(json!("x")))]), judged(vec![block(full(json!("1 +")))])] {
            assert_eq!(verdict(&e), "unsupported", "{:?}", e.value);
            assert!(report(&e.value).unwrap()["reason"].as_str().is_some_and(|s| !s.is_empty()));
            assert_eq!(e.value.validity(), Validity::Unsupported);
        }
    }

    #[test]
    fn regression_target_change_rejudges() {
        let units = UnitTable::builtin();
        let mut engine = Engine::new(doc(vec![math("x", "x := 1 m"), block(full(json!("x")))]));
        engine.recompute_all(&(), &units);
        assert_eq!(verdict(engine.results().regions.get("v").unwrap()), "pass");
        engine.apply(EditOp::SetSource { region: "x".into(), source: "x := 2 m".into() }, &(), &units).unwrap();
        assert_eq!(verdict(engine.results().regions.get("v").unwrap()), "fail");
        let spec = Spec { fields: vec![("target".into(), "\"a + b\"".into())] };
        assert_eq!(reads(&spec, &|_| false), ["a", "b"]);
    }

    #[test]
    fn edge_unit_mismatch_old_block_and_input_errors() {
        // 대상 단위가 기준값과 안 맞으면 기존 단위 오류(판정 아님).
        let e = judged(vec![math("x", "x := 1 s"), block(full(json!("x")))]);
        assert!(matches!(&e.value, Value::Error { .. }), "{:?}", e.value);
        // target 이 없는 옛 블록은 지금처럼 미지원, 필수값이 비면 입력 오류.
        let old = json!({"reference": "1 m", "tol": "2 mm", "tol_source": "근거"});
        assert_eq!(verdict(&judged(vec![block(old.clone())])), "unsupported");
        let mut no_source = old;
        no_source["tol_source"] = json!(" ");
        assert!(matches!(judged(vec![block(no_source)]).value, Value::Error { code, .. } if code == "verify_input"));
        // 숫자 기준값·허용치는 무차원 값이다.
        let numeric = json!({"reference": 3, "tol": 0.5, "tol_source": "근거", "target": "2.9"});
        assert_eq!(verdict(&judged(vec![block(numeric)])), "pass");
        let bad = json!({"reference": [1], "tol": 0, "tol_source": "근거", "target": "1"});
        assert!(matches!(judged(vec![block(bad)]).value, Value::Error { code, .. } if code == "verify_input"));
        // target 이 글이 아니면 형식 오류, 빈 글이면 옛 블록처럼 미지원.
        assert!(check(&Spec { fields: vec![("target".into(), "3".into())] }).is_err());
        assert_eq!(verdict(&judged(vec![block(full(json!("  ")))])), "unsupported");
    }

    #[test]
    fn regression_unit_named_variable_is_a_dependency() {
        // `m := 1` 이 단위 m 과 같은 이름이어도 문서가 정의한 이름이면 기준값이 읽는 의존이다 — m 을 바꾸면 판정이 다시 난다.
        let units = UnitTable::builtin();
        let spec = json!({"target": "x", "reference": "m", "tol": 0, "tol_source": "근거"});
        let mut engine = Engine::new(doc(vec![math("m", "m := 1"), math("x", "x := 1"), block(spec)]));
        engine.recompute_all(&(), &units);
        assert_eq!(verdict(engine.results().regions.get("v").unwrap()), "pass");
        engine.apply(EditOp::SetSource { region: "m".into(), source: "m := 2".into() }, &(), &units).unwrap();
        assert_eq!(verdict(engine.results().regions.get("v").unwrap()), "fail");
    }

    #[test]
    fn edge_nonfinite_difference_is_unsupported_with_reason() {
        // 입력은 모두 유한하지만 차이가 넘쳐 무한대가 된다 — 통과/실패가 아니라 이유가 붙은 미지원.
        let e = judged(vec![block(json!({"reference": "-1e308", "tol": "1e308", "tol_source": "근거", "target": "1e308"}))]);
        assert_eq!(verdict(&e), "unsupported", "{:?}", e.value);
        let r = report(&e.value).unwrap();
        assert!(r["reason"].as_str().is_some_and(|s| !s.is_empty()));
        assert!(r.get("diff").is_none());
    }

    #[test]
    fn regression_display_unit_follows_written_unit() {
        let spec = json!({"reference": "250 MPa", "tol": "5 MPa", "tol_source": "근거", "target": "x"});
        let r = report(&judged(vec![math("x", "x := 251 MPa"), block(spec)]).value).unwrap();
        assert_eq!((r["verdict"].as_str(), r["display"].as_str()), (Some("pass"), Some("MPa")));
        for (key, want) in [("actual", 251.0), ("reference", 250.0), ("diff", 1.0), ("tol", 5.0)] {
            assert_eq!(r[key]["unit"], "MPa", "{key}");
            assert!((r[key]["v"].as_f64().unwrap() - want).abs() < 1e-9, "{key}: {r}");
        }
        // 단위를 적지 않으면 표시 단위가 없다(SI 그대로). 기준값에 단위가 없으면 허용치·대상 글이 다음 후보다.
        let plain = report(&judged(vec![block(json!({"reference": 3, "tol": 0.5, "tol_source": "근거", "target": "2.9"}))]).value).unwrap();
        assert!(plain.get("display").is_none());
        let by_tol = json!({"reference": "x", "tol": "1 mm", "tol_source": "근거", "target": "x"});
        let r = report(&judged(vec![math("x", "x := 2 m"), block(by_tol)]).value).unwrap();
        assert_eq!((r["display"].as_str(), r["actual"]["v"].as_f64()), (Some("mm"), Some(2000.0)));
    }

    #[test]
    fn edge_unit_suffix_reads_number_literals() {
        for (src, want) in [("250 MPa", Some("MPa")), ("-5 mm", Some("mm")), ("2e3 mm", Some("mm")), ("1.5E-2 kg/s", Some("kg/s")), ("3", None), ("x", None), ("2 e", Some("e"))] {
            assert_eq!(unit_suffix(src), want, "{src}");
        }
    }
}
