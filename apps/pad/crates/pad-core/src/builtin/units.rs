//! 단위 함수(P2 X9, features 127): Compatible·Magnitude·Unit·UnitsOf·SIUnitsOf·UnitConvert.
//! 값은 항상 SI 로 보관되므로 "단위"는 [`Meta`]만이다. 표시 단위는 `to`·표시 단위계(pad-units `UnitSystem`)가 맡고 함수는 값을 바꾸지 않는다.
//! 인자 규약: Blockpad 도움말 deep-dive/functions(Compatible(1 ft, 3 m)=참, UnitConvert(5 m, 1 in)) — 단위는 수량(1 in)으로 준다.
use super::{arity, unregistered};
use crate::{
    Validity, Value,
    value::{Work, buffer, error, numeric, unit_error, unit_result},
};
use num_complex::Complex64;
use pad_units::{Affine, Meta};

pub(super) const NAMES: &[&str] = &["Compatible", "Magnitude", "Unit", "UnitsOf", "SIUnitsOf", "UnitConvert"];

fn meta_of(v: &Value) -> Result<Meta, Value> {
    match v {
        Value::Quantity { meta, .. } | Value::Complex { meta, .. } | Value::Matrix { meta, .. } => Ok(meta.clone()),
        _ => Err(error("type_error", "단위가 붙을 수 있는 수치가 필요합니다")),
    }
}

/// 모든 원소를 `div` 로 나누고 단위를 뗀다(스칼라·행렬).
fn strip(work: &Work<'_>, x: &Value, div: f64) -> Result<Value, Value> {
    if let Value::Matrix { rows, cols, data, .. } = x {
        let mut out = buffer(data.len())?;
        for z in data.iter() {
            work.tick()?;
            out.push(z / div);
        }
        return Ok(Value::Matrix { rows: *rows, cols: *cols, data: out.into(), meta: Meta::default(), validity: Validity::Complete }.checked(work));
    }
    let (v, _) = x.scalar()?;
    Ok(numeric(v / div, Meta::default()))
}

pub(super) fn call(work: &Work<'_>, name: &str, args: &[Value], _: &Value) -> Result<Value, Value> {
    match (name, args) {
        ("Compatible", [a, b]) => Ok(Value::Bool(meta_of(a)?.conversion(&meta_of(b)?).is_ok())),
        ("Unit" | "UnitsOf" | "SIUnitsOf", [x]) => {
            // 값 1 에 x 의 단위. 온도는 점이 아니라 단위 자체이므로 절대·차이 표지를 뗀다(°C 값의 단위는 K).
            let meta = Meta { affine: Affine::None, ..meta_of(x)? };
            Ok(numeric(Complex64::new(1.0, 0.0), meta))
        }
        // [사용자 2026-11-09] 둘째 인자(단위 수량)를 주면 그 단위로 센 크기: Magnitude(5 ft, 1 ft) = 5. 없으면 SI 수치.
        ("Magnitude", [x]) => strip(work, x, 1.0),
        ("Magnitude", [x, u]) => {
            let (div, um) = u.real()?;
            if um.affine != Affine::None && um.affine != Affine::Interval {
                return Err(unit_error(pad_units::UnitError::AbsoluteTemperature));
            }
            unit_result(meta_of(x)?.conversion(&um))?;
            if div == 0.0 {
                return Err(error("domain_error", "단위 수량이 0 입니다"));
            }
            strip(work, x, div)
        }
        // 값은 SI 로 보관되니 환산해도 그대로이고 단위가 맞는지만 확인한다. 표시 단위는 `to` 가 정한다.
        ("UnitConvert", [x, u]) => {
            unit_result(meta_of(x)?.conversion(&meta_of(u)?))?;
            Ok(x.clone())
        }
        ("Compatible" | "UnitConvert", _) | ("Unit" | "UnitsOf" | "SIUnitsOf" | "Magnitude", _) => Err(arity(name)),
        _ => Err(unregistered(name)),
    }
}
