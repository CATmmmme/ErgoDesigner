//! 컨트롤(K1). 값은 식이 아닌 JSON 스칼라다. 버튼은 누른 횟수만 보관한다(Q-K).
//! 미완성·미지원 본문도 RawSpec 으로 보존한다. 실행·편집 전에는 반드시 `check` 를 부른다.
//! resolve 연결: 계산이 켜진 Control 의 `source(spec)` 를 resolve.rs 가 ResolvedRegion.source 에 싣는다.
use super::RawSpec;
use pad_parse::{Expr, Kind, Name, Rhs, Source, Stmt, Target, UnOp, parse};
use serde_json::Value;

pub type Spec = RawSpec;

/// 영역 객체에서 이 종류가 가져가는 키(순서 = 새 영역을 쓸 때의 순서).
pub const KEYS: &[&str] = &[
    "kind", "bind", "value", "min", "max", "step", "options", "label",
];

/// JS·Rust 에서 똑같이 정확하게 셀 수 있는 마지막 정수(IEEE 754).
pub const MAX_COUNT: u64 = (1_u64 << 53) - 1;

fn field(spec: &Spec, key: &str) -> Result<Value, String> {
    serde_json::from_str(
        spec.get(key)
            .ok_or_else(|| format!("{key} 값이 필요합니다"))?,
    )
    .map_err(|e| format!("{key}: {e}"))
}

fn binding(spec: &Spec) -> Result<Name, String> {
    let Value::String(text) = field(spec, "bind")? else {
        return Err("bind 는 변수 이름이어야 합니다".into());
    };
    // 이름 전체를 파서로 검증한다. 함수·첨자 대입·문장 삽입은 허용하지 않는다.
    match parse(&text, Kind::Fragment).map_err(|e| e.to_string())? {
        Source::Fragment(Expr::Ident(name)) => Ok(name),
        _ => Err("bind 는 변수 이름 하나여야 합니다".into()),
    }
}

fn finite(spec: &Spec, key: &str) -> Result<f64, String> {
    field(spec, key)?
        .as_f64()
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("{key} 는 유한한 수여야 합니다"))
}

fn scalar(value: &Value) -> bool {
    matches!(value, Value::String(_) | Value::Bool(_)) || value.as_f64().is_some_and(f64::is_finite)
}

fn same_value(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(a), Some(b)) => a == b,
        _ => a == b,
    }
}

/// 저장 모양과 값의 형식·범위를 검사한다. 범위·간격·초깃값은 사용자가 명시한다(추정하지 않음).
pub fn check(spec: &Spec) -> Result<(), String> {
    spec.check(KEYS)?;
    binding(spec)?;
    if let Some(label) = spec.get("label")
        && !serde_json::from_str::<Value>(label)
            .map_err(|e| e.to_string())?
            .is_string()
    {
        return Err("label 은 문자열이어야 합니다".into());
    }
    let value = field(spec, "value")?;
    match field(spec, "kind")?.as_str() {
        Some("slider") => {
            let (min, max, step, value) = (
                finite(spec, "min")?,
                finite(spec, "max")?,
                finite(spec, "step")?,
                finite(spec, "value")?,
            );
            if min >= max || step <= 0.0 || value < min || value > max || !(max - min).is_finite() {
                return Err("slider 의 범위·간격·값을 확인하세요".into());
            }
            let ticks = (value - min) / step;
            // [사용자 2026-11-09] 이진 부동소수점의 십진 간격 반올림만 허용한다. 값 자체는 보정하지 않는다.
            if !ticks.is_finite()
                || (ticks - ticks.round()).abs() > f64::EPSILON * 8.0 * ticks.abs().max(1.0)
            {
                return Err("slider 값은 min 에서 step 간격이어야 합니다".into());
            }
        }
        Some("combo" | "radio") => {
            let Value::Array(options) = field(spec, "options")? else {
                return Err("options 는 배열이어야 합니다".into());
            };
            if options.is_empty() {
                return Err("선택 항목이 필요합니다".into());
            }
            let mut values = Vec::new();
            for option in &options {
                let Some(o) = option.as_object() else {
                    return Err("선택 항목은 {label, value} 여야 합니다".into());
                };
                let Some(v) = o.get("value").filter(|v| scalar(v)) else {
                    return Err("선택 값은 스칼라여야 합니다".into());
                };
                if !o.get("label").is_some_and(Value::is_string)
                    || values.iter().any(|prior| same_value(prior, v))
                {
                    return Err("선택 이름이 없거나 선택 값이 중복됩니다".into());
                }
                values.push(v.clone());
            }
            if !values.iter().any(|option| same_value(option, &value)) {
                return Err("값이 선택 항목에 없습니다".into());
            }
        }
        Some("check") if value.is_boolean() => {}
        Some("textbox") if value.is_string() => {
            if value
                .as_str()
                .is_some_and(|s| s.len() > crate::MAX_STRING_BYTES)
            {
                return Err("글자 수 상한을 넘었습니다".into());
            }
        }
        Some("button")
            if value
                .as_f64()
                .is_some_and(|n| n >= 0.0 && n <= MAX_COUNT as f64 && n.fract() == 0.0) => {}
        Some("check" | "textbox" | "button") => {
            return Err("컨트롤 값의 형식이 맞지 않습니다".into());
        }
        _ => return Err("지원하지 않는 컨트롤 종류입니다".into()),
    }
    Ok(())
}

/// 원문·선택 항목의 모르는 키는 유지하고 값 하나만 바꾼다. 한 호출 = KindOp::Control(SetSpec) 하나.
pub fn set_value(spec: &Spec, value: Value) -> Result<Spec, String> {
    check(spec)?;
    let mut next = spec.clone();
    if let Some((_, raw)) = next.fields.iter_mut().find(|(k, _)| k == "value") {
        *raw = value.to_string();
    }
    check(&next)?;
    Ok(next)
}

/// 버튼은 부작용 없이 횟수만 늘린다. 넘침은 기존 값을 남긴 채 거절한다.
pub fn press(spec: &Spec) -> Result<Spec, String> {
    check(spec)?;
    if field(spec, "kind")?.as_str() != Some("button") {
        return Err("버튼이 아닙니다".into());
    }
    let count = finite(spec, "value")? as u64;
    if count == MAX_COUNT {
        return Err("누른 횟수 상한입니다".into());
    }
    set_value(spec, Value::from(count + 1))
}

/// textbox 글 전체(앞뒤 공백 제외)가 부호 붙은 수 리터럴 하나(`3`, `-2.5`, `1e5`, `.5`)이면 그 값, 아니면 None — 글 그대로 둔다.
/// 단위·연산·이름은 글이다. 파서를 거치지 않아 문서 변수를 읽거나 날짜가 나눗셈이 되지 않는다. 한계: `3 mm` 같은 단위 붙은 입력은 수가 아니다.
fn number_literal(text: &str) -> Option<Expr> {
    let t = text.trim();
    if !t.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-')) {
        return None;
    }
    let n = t.parse::<f64>().ok().filter(|n| n.is_finite())?;
    let num = Expr::Num(format!("{:e}", n.abs()));
    Some(if n.is_sign_negative() { Expr::Unary(UnOp::Neg, Box::new(num)) } else { num })
}

/// 일반 평가기에 넘길 값 정의 AST. 문자열을 식 글로 이어 붙이지 않아 코드가 실행되지 않는다.
/// textbox 글이 수 리터럴 하나면 수로, 아니면 글로 싣는다.
/// 체크 값은 패드 조건식에서 쓸 수 있는 무차원 0/1 이다 `[사용자 2026-11-09]`.
pub fn source(spec: &Spec) -> Result<Source, String> {
    check(spec)?;
    let value = field(spec, "value")?;
    let rhs = match value {
        Value::String(text) if field(spec, "kind")?.as_str() == Some("textbox") => number_literal(&text).unwrap_or(Expr::Str(text)),
        Value::String(text) => Expr::Str(text),
        Value::Bool(on) => Expr::Num(u8::from(on).to_string()),
        Value::Number(n) => {
            match parse(&n.to_string(), Kind::Fragment).map_err(|e| e.to_string())? {
                Source::Fragment(expr) => expr,
                _ => return Err("값을 읽을 수 없습니다".into()),
            }
        }
        _ => return Err("스칼라가 아닙니다".into()),
    };
    Ok(Source::Statement(Stmt::Def {
        target: Target::Name(binding(spec)?),
        rhs: Rhs::Expr(rhs),
        show: None,
    }))
}

pub fn signature(spec: &Spec) -> String {
    format!("{spec:?}")
}

pub fn defines(spec: &Spec) -> Vec<String> {
    binding(spec)
        .map(|name| vec![name.to_string()])
        .unwrap_or_default()
}

pub fn reads(_: &Spec) -> Vec<String> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Document, Region, RegionBody, Section, Value as PadValue};
    use serde_json::json;

    fn spec(value: Value) -> Spec {
        Spec {
            fields: value
                .as_object()
                .into_iter()
                .flatten()
                .map(|(k, v)| (k.clone(), v.to_string()))
                .collect(),
        }
    }
    fn slider() -> Spec {
        spec(json!({"kind":"slider","bind":"load","value":0.3,"min":0.1,"max":1,"step":0.1}))
    }

    #[test]
    fn slider_decimal_step_and_boundaries() -> Result<(), String> {
        check(&slider())?;
        assert!(set_value(&slider(), json!(0.1)).is_ok());
        assert!(set_value(&slider(), json!(1)).is_ok());
        for value in [
            json!(-0.1),
            json!(1.1),
            json!(0.35),
            json!("0.3"),
            Value::Null,
        ] {
            assert!(set_value(&slider(), value).is_err());
        }
        Ok(())
    }
    #[test]
    fn slider_rejects_invalid_configuration() {
        for (key, value) in [
            ("step", json!(0)),
            ("step", json!(-1)),
            ("max", json!(0.1)),
            ("min", json!(2)),
        ] {
            let mut s = slider();
            if let Some((_, raw)) = s.fields.iter_mut().find(|(k, _)| k == key) {
                *raw = value.to_string();
            }
            assert!(check(&s).is_err());
        }
    }
    #[test]
    fn choices_preserve_types_and_reject_unknown_or_duplicate_values() -> Result<(), String> {
        for kind in ["combo", "radio"] {
            let s = spec(
                json!({"kind":kind,"bind":"choice","value":2,"options":[{"label":"수","value":2},{"label":"글","value":"2"}]}),
            );
            check(&s)?;
            assert!(set_value(&s, json!("2")).is_ok());
            assert!(set_value(&s, json!(3)).is_err());
            assert!(
                check(&spec(
                    json!({"kind":kind,"bind":"x","value":2,"options":[]})
                ))
                .is_err()
            );
            assert!(check(&spec(json!({"kind":kind,"bind":"x","value":2,"options":[{"label":"a","value":2},{"label":"b","value":2}]}))).is_err());
        }
        Ok(())
    }
    #[test]
    fn check_is_numeric_condition_and_text_is_literal() -> Result<(), String> {
        let units = pad_units::UnitTable::default();
        let s = spec(json!({"kind":"check","bind":"enabled","value":true}));
        assert_eq!(
            crate::evaluate(&source(&s)?, &(), &units).value,
            PadValue::number(1.0)
        );
        assert!(set_value(&s, json!(1)).is_err());
        let text = "a\r\n\t\u{0}\"; x := 9";
        let s = spec(json!({"kind":"textbox","bind":"text","value":text}));
        assert!(
            matches!(source(&s)?, Source::Statement(Stmt::Def { rhs: Rhs::Expr(Expr::Str(t)), .. }) if t == text)
        );
        assert!(set_value(&s, json!(false)).is_err());
        Ok(())
    }
    #[test]
    fn button_counts_only_and_rejects_overflow() -> Result<(), String> {
        let s = spec(json!({"kind":"button","bind":"clicks","value":0}));
        assert_eq!(field(&press(&press(&s)?)?, "value")?, json!(2));
        assert_eq!(
            field(&press(&set_value(&s, json!(0.0))?)?, "value")?,
            json!(1)
        );
        assert!(press(&slider()).is_err());
        for n in [json!(-1), json!(0.5), json!(MAX_COUNT + 1)] {
            assert!(set_value(&s, n).is_err());
        }
        assert!(press(&set_value(&s, json!(MAX_COUNT))?).is_err());
        Ok(())
    }
    #[test]
    fn binding_accepts_names_but_never_functions_or_code() {
        for name in ["x+y", "f(x)", "a[0]", "x := 1", "", "2"] {
            let s = spec(json!({"kind":"textbox","bind":name,"value":"hello"}));
            assert!(source(&s).is_err(), "{name}");
            assert!(defines(&s).is_empty());
        }
        let s = spec(json!({"kind":"textbox","bind":"힘_허용","value":"hello"}));
        assert_eq!(defines(&s), ["힘_허용"]);
        assert!(reads(&s).is_empty());
    }
    #[test]
    fn source_contract_value_is_read_by_another_expression() -> Result<(), String> {
        // T1 이 resolve 에 source(s) 를 연결하면 동일한 일반 정의·사용 경로로 들어간다.
        let units = pad_units::UnitTable::default();
        let ast = source(&slider())?;
        let text = pad_parse::print(&ast);
        let doc = Document {
            sections: vec![Section {
                id: "s".into(),
                regions: vec![
                    Region {
                        id: "control".into(),
                        body: RegionBody::Math { source: text },
                        ..Default::default()
                    },
                    Region {
                        id: "read".into(),
                        body: RegionBody::Math {
                            source: "load * 2".into(),
                        },
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(
            crate::evaluate_document(&doc, &(), &units).regions["read"].value,
            PadValue::number(0.6)
        );
        Ok(())
    }
    #[test]
    fn value_edit_is_single_reversible_kind_op() -> Result<(), String> {
        let original = slider();
        let mut body = RegionBody::Control(original.clone());
        let inverse = super::super::apply(
            &mut body,
            super::super::KindOp::Control(super::super::SetSpec(set_value(&original, json!(0.5))?)),
        )?;
        assert_ne!(body, RegionBody::Control(original.clone()));
        super::super::apply(&mut body, inverse)?;
        assert_eq!(body, RegionBody::Control(original));
        Ok(())
    }
}
