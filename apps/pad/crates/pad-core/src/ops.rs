use crate::{
    Value, matrix,
    value::{error, numeric, take_result, unit_result},
};
use num_complex::Complex64;
use pad_parse::{BinOp, UnOp};
use pad_units::{Meta, Period, ScalarOp, exponent};

/// [사용자 지시서] 분모 64 이하, 상대 오차 1e-12 이내의 첫 유리수로 환원한다.
pub(crate) fn rational(v: f64) -> Result<pad_units::Ratio<i32>, Value> {
    if !v.is_finite() {
        return Err(error("invalid_exponent", "지수는 유한해야 합니다"));
    }
    for den in 1..=64 {
        let num = (v * f64::from(den)).round();
        if num < f64::from(i32::MIN) || num > f64::from(i32::MAX) {
            continue;
        }
        let candidate = num / f64::from(den);
        if candidate == v || (candidate - v).abs() <= v.abs() * 1e-12 {
            return unit_result(exponent(num as i32, den));
        }
    }
    Err(error(
        "invalid_exponent",
        "차원 지수는 분모 64 이하, 상대 오차 1e-12 이내의 유리수여야 합니다",
    ))
}

pub(crate) fn unary(work: &crate::value::Work<'_>, op: UnOp, value: Value) -> Value {
    take_result((|| {
        work.tick()?;
        value.ready()?;
        match op {
            UnOp::Not => Ok(Value::Bool(!value.truth()?)),
            UnOp::Pos | UnOp::Neg => {
                if matches!(value, Value::Matrix { .. }) {
                    return Ok(matrix::scalar_map(work, op, value));
                }
                let (v, meta) = value.scalar()?;
                // 단항 부호도 절대 온도에 대한 배율 연산이므로 Meta 규칙을 따른다.
                if op == UnOp::Neg {
                    unit_result(meta.scale(-1.0, ScalarOp::Mul))?;
                }
                Ok(numeric(if op == UnOp::Neg { -v } else { v }, meta))
            }
        }
    })())
}

pub(crate) fn binary(work: &crate::value::Work<'_>, op: BinOp, a: Value, b: Value) -> Value {
    take_result((|| {
        work.tick()?;
        a.ready()?;
        b.ready()?;
        if matches!(a, Value::Array { .. }) || matches!(b, Value::Array { .. }) {
            return Err(error(
                "type_error",
                "혼합 배열은 인덱스 읽기만 할 수 있습니다",
            ));
        }
        if matches!(op, BinOp::Cross) {
            return Ok(matrix::cross(work, &a, &b));
        }
        if matches!(a, Value::Matrix { .. }) || matches!(b, Value::Matrix { .. }) {
            return Ok(matrix::binary(work, op, a, b));
        }
        match op {
            BinOp::And | BinOp::Or => {
                // 이항 논리는 특수 형식이 아니므로 두 피연산자의 타입을 모두 검사한다.
                let (x, y) = (a.truth()?, b.truth()?);
                return Ok(Value::Bool(if op == BinOp::And { x && y } else { x || y }));
            }
            BinOp::Xor => return Ok(Value::Bool(a.truth()? ^ b.truth()?)),
            BinOp::Eq | BinOp::Ne
                if matches!(
                    (&a, &b),
                    (Value::Str(_), Value::Str(_)) | (Value::Bool(_), Value::Bool(_))
                ) =>
            {
                return Ok(Value::Bool(if op == BinOp::Eq { a == b } else { a != b }));
            }
            _ => {}
        }
        let (x, xm) = a.scalar()?;
        let (y, ym) = b.scalar()?;
        let (v, meta) = match op {
            BinOp::Add => (x + y, unit_result(xm.add(&ym))?),
            BinOp::Sub => (x - y, unit_result(xm.sub(&ym))?),
            BinOp::Mul(_) => {
                let mut meta = unit_result(xm.mul(&ym))?;
                // 표지 없는 무차원 수와의 곱만 표지를 보존·전환한다(표지를 가진 무차원 값은 오염 규칙대로 Lost).
                if ym.dim.is_dimensionless() && ym.period == Period::None && y.im == 0.0 {
                    meta.period = unit_result(xm.scale(y.re, ScalarOp::Mul))?.period;
                } else if xm.dim.is_dimensionless() && xm.period == Period::None && x.im == 0.0 {
                    meta.period = unit_result(ym.scale(x.re, ScalarOp::Mul))?.period;
                }
                (x * y, meta)
            }
            BinOp::Div => {
                if y == Complex64::new(0.0, 0.0) {
                    return Err(error("division_by_zero", "0으로 나눌 수 없습니다"));
                }
                let mut meta = unit_result(xm.div(&ym))?;
                if ym.dim.is_dimensionless() && ym.period == Period::None && y.im == 0.0 {
                    meta.period = unit_result(xm.scale(y.re, ScalarOp::Div))?.period;
                }
                // 실수 나눗셈은 복소수의 |y|² 중간값으로 오버플로시키지 않는다.
                let value = divide(x, y);
                (value, meta)
            }
            BinOp::Pow => {
                if !ym.dim.is_dimensionless() {
                    return Err(error("unit_mismatch", "지수는 무차원이어야 합니다"));
                }
                let tainted = xm.period != Period::None || ym.period != Period::None;
                let mut meta = if xm.dim.is_dimensionless() {
                    Meta::default()
                } else {
                    if y.im != 0.0 {
                        return Err(error(
                            "invalid_exponent",
                            "차원 지수는 실수 유리수여야 합니다",
                        ));
                    }
                    unit_result(xm.pow(rational(y.re)?))?
                };
                // 오염 규칙: 거듭제곱·근은 지수가 1 일 때만 표지를 보존하고 그 밖(무차원이 되어도)은 Lost.
                if tainted && meta.period == Period::None {
                    meta.period = Period::Lost;
                }
                if x == Complex64::new(0.0, 0.0) && (y.im != 0.0 || y.re < 0.0) {
                    return Err(error(
                        "division_by_zero",
                        "0의 음수 또는 복소 거듭제곱은 정의되지 않습니다",
                    ));
                }
                let v = if x.im == 0.0 && y.im == 0.0 && (x.re >= 0.0 || y.re.fract() == 0.0) {
                    Complex64::new(x.re.powf(y.re), 0.0)
                } else if x.im == 0.0 && y == Complex64::new(0.5, 0.0) {
                    // 음수 실수의 제곱근은 극좌표 powf의 cos(π/2) 잔차를 만들지 않는다.
                    Complex64::new(x.re, 0.0).sqrt()
                } else if y.im == 0.0 && y.re.fract() == 0.0 {
                    let mut n = y.re.abs();
                    let mut base = if y.re < 0.0 {
                        divide(Complex64::new(1.0, 0.0), x)
                    } else {
                        x
                    };
                    let mut result = Complex64::new(1.0, 0.0);
                    while n >= 1.0 {
                        work.tick()?;
                        if n % 2.0 == 1.0 {
                            result *= base;
                        }
                        n = (n / 2.0).floor();
                        if n >= 1.0 {
                            base *= base;
                        }
                    }
                    result
                } else if y.im == 0.0 {
                    x.powf(y.re)
                } else {
                    x.powc(y)
                };
                (v, meta)
            }
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                unit_result(xm.compare(&ym))?;
                let result = match op {
                    BinOp::Eq => x == y,
                    BinOp::Ne => x != y,
                    _ if x.im != 0.0 || y.im != 0.0 => {
                        return Err(error(
                            "type_error",
                            "복소수의 대소 비교는 정의되지 않습니다",
                        ));
                    }
                    BinOp::Lt => x.re < y.re,
                    BinOp::Le => x.re <= y.re,
                    BinOp::Gt => x.re > y.re,
                    BinOp::Ge => x.re >= y.re,
                    _ => false,
                };
                return Ok(Value::Bool(result));
            }
            _ => return Err(error("type_error", "이 값에 적용할 수 없는 연산입니다")),
        };
        Ok(numeric(v, meta))
    })())
}

/// [리더 2026-11-04] 실수 제수는 성분별, 복소 제수는 지수 스케일을 나눠 중간 넘침을 피한다.
pub(crate) fn divide(x: Complex64, y: Complex64) -> Complex64 {
    if y.im == 0.0 {
        return Complex64::new(x.re / y.re, x.im / y.re);
    }
    let scale = y.re.abs().max(y.im.abs());
    let exponent = scale.log2().floor().clamp(-1022.0, 1023.0) as i32;
    let factor = 2.0_f64.powi(-exponent);
    let yr = y.re * factor;
    let yi = y.im * factor;
    let denom = yr * yr + yi * yi;
    // 먼저 분자를 둘로 나눠 큰 분자의 덧셈 오버플로도 막는다.
    let xr = x.re / denom;
    let xi = x.im / denom;
    Complex64::new((xr * yr + xi * yi) * factor, (xi * yr - xr * yi) * factor)
}

pub(crate) fn factorial(value: Value) -> Value {
    take_result((|| {
        let v = value.real_number()?;
        if v < 0.0 || v.fract() != 0.0 {
            return Err(error(
                "domain_error",
                "계승은 음이 아닌 정수에만 지원합니다",
            ));
        }
        let mut out = 1.0_f64;
        let mut k = 2.0;
        while k <= v {
            out *= k;
            if !out.is_finite() {
                return Err(error("non_finite", "계승 결과가 f64 범위를 넘습니다"));
            }
            k += 1.0;
        }
        Ok(Value::number(out))
    })())
}
