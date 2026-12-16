//! 정적 영역 `frozen`(파일 판 1.5, W6-3 P2-X6 `[사용자 2026-11-13]` '결과만 보이는 영역으로').
//! 배포용 저장이 보호 구역의 모든 종류 영역을 이 종류 하나로 바꾼다. 남는 키는 넷뿐이다 — 식·입력·프로그램 글·표 셀 식은 남기지 않는다.
//! - `kind`: 원래 종류 이름(`regions::name`).
//! - `sha256`: 원래 영역 정규 직렬화(pad-file `protect.rs`)의 sha256 — 같은 입력인지 대조할 수는 있어도 식은 되살릴 수 없다.
//! - `result`: 저장 시점 결과(화면의 `result_json` 모양 중 표시 글 `text` 하나만 — 식·입력이 섞일 수 있는 나머지 키는 남기지 않는다, pad-file `protect.rs`) — 화면은 기존 결과 줄을 다시 쓴다.
//! - `values`: 이 영역이 정의한 이름 → 값 리터럴(글) 또는 null. 리터럴은 아래 영역이 읽으면 그 값으로 계산되고, null 은 읽을 때 명시 오류다.
//!
//! 값 리터럴은 스칼라 수량·실수 행렬·문자열만이다. 만든 글을 다시 읽어 원래 값과 같을 때만 쓰고(왕복 확인), 아니면 null 이다 — 조용히 다른 값을 굳히지 않는다.
use super::RawSpec;
use crate::{Evaluation, Value, value::error};
use pad_parse::{Expr, Kind, Source, parse, print};
use pad_units::{Affine, Meta, Period, UnitTable};

pub type Spec = RawSpec;

/// 영역 객체에서 이 종류가 가져가는 키(순서 = 새 영역을 쓸 때의 순서).
pub const KEYS: &[&str] = &["kind", "sha256", "result", "values"];

/// 값이 리터럴이 아닌 이름을 읽을 때의 오류 글.
pub const UNREADABLE: &str = "보호된 영역의 값은 읽을 수 없습니다";

pub fn signature(spec: &Spec) -> String {
    format!("{spec:?}")
}

/// 이 영역이 정의한 이름(`values` 의 키, 파일 순서).
pub fn defines(spec: &Spec) -> Vec<String> {
    values(spec).map_or_else(|_| Vec::new(), |v| v.into_iter().map(|(name, _)| name).collect())
}

pub fn reads(_: &Spec) -> Vec<String> {
    Vec::new()
}

/// 모양 검사: 키 넷이 모두 있고, `kind` 는 비지 않은 글, `sha256` 은 소문자 16진 64자, `result` 는 객체, `values` 는 이름 → 글|null 객체.
pub fn check(spec: &Spec) -> Result<(), String> {
    spec.check(KEYS)?;
    let json = |key: &str| -> Result<serde_json::Value, String> {
        let raw = spec.get(key).ok_or_else(|| format!("정적 영역에 '{key}' 가 필요합니다"))?;
        serde_json::from_str(raw).map_err(|e| e.to_string())
    };
    if json("kind")?.as_str().is_none_or(str::is_empty) {
        return Err("kind 는 비지 않은 글이어야 합니다".into());
    }
    let hash = json("sha256")?;
    if !hash.as_str().is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))) {
        return Err("sha256 은 소문자 16진 64자여야 합니다".into());
    }
    if !json("result")?.is_object() {
        return Err("result 는 객체여야 합니다".into());
    }
    values(spec).map(|_| ())
}

/// `values` 의 (이름, 리터럴|None) 목록.
pub fn values(spec: &Spec) -> Result<Vec<(String, Option<String>)>, String> {
    let raw = spec.get("values").ok_or("정적 영역에 'values' 가 필요합니다")?;
    let serde_json::Value::Object(map) = serde_json::from_str(raw).map_err(|e| e.to_string())? else {
        return Err("values 는 객체여야 합니다".into());
    };
    map.into_iter()
        .map(|(name, v)| match v {
            serde_json::Value::Null => Ok((name, None)),
            serde_json::Value::String(s) => Ok((name, Some(s))),
            _ => Err(format!("values.{name} 는 글이나 null 이어야 합니다")),
        })
        .collect()
}

/// 값 → 리터럴 글. 스칼라 수량·실수 행렬·문자열만, 그리고 글을 다시 읽어 `value` 와 같을 때만 `Some`.
pub fn literal(value: &Value, units: &UnitTable) -> Option<String> {
    let text = match value {
        Value::Quantity { v, meta, .. } => number_text(*v, meta, units)?,
        Value::Str(s) => print(&Source::Fragment(Expr::Str((**s).to_owned()))),
        Value::Matrix { rows, cols, data, meta, .. } if *rows > 0 && *cols > 0 => {
            let mut lines = Vec::with_capacity(*rows);
            for row in data.chunks(*cols) {
                let cells = row.iter().map(|c| (c.im == 0.0).then(|| number_text(c.re, meta, units)).flatten()).collect::<Option<Vec<_>>>()?;
                lines.push(cells.join(", "));
            }
            format!("[{}]", lines.join("; "))
        }
        _ => return None,
    };
    (read_literal(&text, units)? == *value).then_some(text)
}

/// 유한한 실수 + SI 기본 단위 글(값 고정 `Engine::capture_op` 과 같은 모양). 각도·섭씨 표지가 있으면 None.
fn number_text(v: f64, meta: &Meta, units: &UnitTable) -> Option<String> {
    if !v.is_finite() || meta.period != Period::None || meta.affine != Affine::None {
        return None;
    }
    let number = if v != 0.0 && (v.abs() >= 1e15 || v.abs() < 1e-6) { format!("{v:e}") } else { v.to_string() };
    Some(match units.si_text(&meta.dim) {
        _ if meta.dim.is_dimensionless() => number,
        unit if unit.starts_with("1/") => format!("{number}*({unit})"),
        unit => format!("{number} {unit}"),
    })
}

/// 리터럴 글을 빈 환경에서 평가한다. 읽히지 않거나 오류면 None.
fn read_literal(text: &str, units: &UnitTable) -> Option<Value> {
    let source = parse(text, Kind::Fragment).ok()?;
    let value = crate::evaluate(&source, &(), units).value;
    (!value.is_error()).then_some(value)
}

/// 정적 영역의 값: 이름이 하나이고 리터럴이면 그 값, 이름이 없으면 저장된 결과 글, 그 밖(여러 이름·리터럴 아님)은 `protected_value` 오류.
/// 엔진 연결(resolve.rs 의 `KindJob::Frozen`)이 이 함수를 부른다 — 이름을 읽는 영역은 값이 있으면 그대로 계산하고 없으면 이 오류를 받는다.
pub fn evaluate(spec: &Spec, units: &UnitTable) -> Evaluation {
    let unreadable = || error("protected_value", UNREADABLE).into();
    let Ok(values) = values(spec) else { return unreadable() };
    match values.as_slice() {
        [] => {
            let text = spec.get("result").and_then(|r| serde_json::from_str::<serde_json::Value>(r).ok()).and_then(|r| r.get("text").and_then(|t| t.as_str()).map(str::to_owned));
            Value::Str(crate::SharedString::from(text.unwrap_or_default())).into()
        }
        [(_, Some(text))] => read_literal(text, units).map_or_else(unreadable, Evaluation::from),
        _ => unreadable(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use pad_parse::Name;

    fn units() -> UnitTable {
        UnitTable::builtin()
    }

    fn value_of(text: &str) -> Value {
        read_literal(text, &units()).unwrap()
    }

    fn spec(values: &str) -> Spec {
        RawSpec {
            fields: vec![
                ("kind".into(), "\"math\"".into()),
                ("sha256".into(), format!("\"{}\"", "a".repeat(64))),
                ("result".into(), r#"{"text":"5 m"}"#.into()),
                ("values".into(), values.into()),
            ],
        }
    }

    #[test]
    fn golden_scalar_matrix_and_string_literals_roundtrip() {
        let units = units();
        for text in ["5 m", "-2.5", "1e-7 m", "3*(1/s)", "[1, 2; 3, 4]", "[1 m, 2 m]", "\"가 나\\n\\\"x\\\"\""] {
            let value = value_of(text);
            let lit = literal(&value, &units);
            assert!(lit.is_some(), "리터럴이 안 됨: {text}");
            let lit = lit.unwrap();
            assert_eq!(read_literal(&lit, &units).unwrap(), value, "{text} → {lit}");
        }
    }

    #[test]
    fn edge_non_literal_values_are_none() {
        let units = units();
        assert!(literal(&Value::Bool(true), &units).is_none());
        assert!(literal(&Value::Function(crate::Function::Builtin("sin".into())), &units).is_none());
        assert!(literal(&Value::number(f64::INFINITY), &units).is_none());
        assert!(literal(&Value::number(f64::NAN), &units).is_none());
        // 허수가 있는 행렬·섭씨 표지는 리터럴로 굳히지 않는다.
        assert!(literal(&value_of("[1, 2i]"), &units).is_none());
        assert!(literal(&value_of("20 °C"), &units).is_none());
    }

    #[test]
    fn regression_check_requires_four_keys_and_shape() {
        assert!(check(&spec(r#"{"x":"5 m","f":null}"#)).is_ok());
        assert!(check(&spec(r#"{"x":5}"#)).is_err());
        assert!(check(&spec("[]")).is_err());
        let mut bad = spec("{}");
        bad.fields.retain(|(k, _)| k != "sha256");
        assert!(check(&bad).is_err());
        let mut upper = spec("{}");
        upper.fields[1].1 = format!("\"{}\"", "A".repeat(64));
        assert!(check(&upper).is_err());
        let mut extra = spec("{}");
        extra.fields.push(("source".into(), "\"x := 1\"".into()));
        assert!(check(&extra).is_err(), "식 키가 끼면 모양 검사가 거른다");
    }

    #[test]
    fn golden_p5_literal_value_feeds_downstream_and_unreadable_is_explicit_error() {
        // 엔진 연결(resolve.rs)은 통합 때 — 같은 `evaluate` 로 아래 영역의 환경을 흉내 낸다.
        struct Env(Evaluation);
        impl crate::Environment for Env {
            fn lookup(&self, name: &Name) -> Option<Value> {
                (name.to_string() == "x").then(|| self.0.value.clone())
            }
        }
        let units = units();
        let literal_region = evaluate(&spec(r#"{"x":"5 m"}"#), &units);
        let down = parse("x * 2", Kind::Fragment).unwrap();
        assert_eq!(crate::evaluate(&down, &Env(literal_region), &units).value, value_of("10 m"));
        for values in [r#"{"f":null}"#, r#"{"a":"1","b":"2"}"#, r#"{"x":"bad ("}"#] {
            let blocked = evaluate(&spec(values), &units);
            assert!(matches!(&blocked.value, Value::Error { code, msg, .. } if code == "protected_value" && msg == UNREADABLE), "{values}");
            let read = crate::evaluate(&down, &Env(blocked), &units);
            assert!(read.value.is_error(), "{values}: 조용히 값이 되면 안 됨");
        }
        assert_eq!(evaluate(&spec("{}"), &units).value, Value::Str("5 m".to_owned().into()));
    }

    /// 통합 2단계(resolve.rs)가 따를 계약 고정(결함 5, rv1-w6-x6): 정의한 이름 → `evaluate` 값, null 이면 `protected_value` 오류,
    /// 상위 환경의 같은 이름은 가려진다(상위 값으로 조용히 계산되지 않는다). 엔진 연결은 통합 몫이라 같은 규칙으로 층 환경을 흉내 낸다.
    #[test]
    fn golden_p5_contract_names_values_errors_and_shadowing() {
        use crate::{Environment, Region, regions};
        struct Layered<'a> {
            frozen: &'a Region,
            outer: Value,
            units: &'a UnitTable,
        }
        impl Environment for Layered<'_> {
            fn lookup(&self, name: &Name) -> Option<Value> {
                match regions::defines(self.frozen, &|n| self.units.is_unit(n)).contains(&name.to_string()) {
                    true => match &self.frozen.body {
                        crate::RegionBody::Frozen(s) => Some(evaluate(s, self.units).value),
                        _ => None,
                    },
                    false => Some(self.outer.clone()),
                }
            }
        }
        let units = units();
        let down = parse("x * 2", Kind::Fragment).unwrap();
        let region = |values: &str| Region { id: "f".into(), body: crate::RegionBody::Frozen(spec(values)), ..Region::default() };
        for (values, expected) in [(r#"{"x":"5 m"}"#, Some("10 m")), (r#"{"x":null}"#, None), (r#"{"x":"bad ("}"#, None)] {
            let frozen = region(values);
            assert_eq!(regions::defines(&frozen, &|n| units.is_unit(n)), ["x"], "{values}");
            let env = Layered { frozen: &frozen, outer: value_of("100 m"), units: &units };
            let got = crate::evaluate(&down, &env, &units).value;
            match expected {
                Some(text) => assert_eq!(got, value_of(text), "{values}: 정적 영역의 값이 상위 100 m 를 가린다"),
                None => assert!(matches!(&got, Value::Error { code, .. } if code == "protected_value"), "{values}: 상위 값 200 m 로 풀리면 안 됨 — {got:?}"),
            }
        }
        // 정의하지 않은 이름은 상위 환경이 준다.
        let frozen = region(r#"{"y":"1"}"#);
        let env = Layered { frozen: &frozen, outer: value_of("100 m"), units: &units };
        assert_eq!(crate::evaluate(&down, &env, &units).value, value_of("200 m"));
    }

    #[test]
    fn regression_defines_follow_values_keys() {
        assert_eq!(defines(&spec(r#"{"b":null,"a":"1"}"#)), ["b", "a"]);
        assert!(defines(&spec("garbage")).is_empty());
        assert!(reads(&spec("{}")).is_empty());
    }
}
