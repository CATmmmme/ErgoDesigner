use crate::{
    Value, builtin_p1, matrix, ops,
    value::{Work, error, numeric, take_result},
};
use num_complex::Complex64;
use pad_units::{Meta, Period};

// 분류 파일(F1 함수 연결 계약). 새 함수는 해당 파일의 NAMES·call 에만 더한다 — 이 파일은 건드리지 않는다.
// 기존 P1 함수는 그대로 이 파일과 builtin_p1.rs 에 있다.
mod calc;
mod clock;
mod convert;
mod date;
mod fileio;
mod finance;
mod image;
mod library;
mod linalg;
pub(crate) mod ode;
mod pde;
mod psychro;
mod signal;
mod special;
mod stats;
mod units;
mod userfunc;
mod wasm;

// 식 본문 모양 수치 함수(F2): eval.rs 가 본문을 평가하지 않고 넘기는 길.
pub(crate) use clock::volatile;
pub(crate) use calc::{Form as CalcForm, form as calc_form, run_form as calc_run};

type Call = fn(&Work<'_>, &str, &[Value], &Value) -> Result<Value, Value>;

const CATEGORIES: [(&[&str], Call); 17] = [
    (clock::NAMES, clock::call),
    (linalg::NAMES, linalg::call),
    (calc::NAMES, calc::call),
    (stats::NAMES, stats::call),
    (signal::NAMES, signal::call),
    (special::NAMES, special::call),
    (finance::NAMES, finance::call),
    (date::NAMES, date::call),
    (units::NAMES, units::call),
    (image::NAMES, image::call),
    (psychro::NAMES, psychro::call),
    (ode::NAMES, ode::call),
    (pde::NAMES, pde::call),
    (fileio::NAMES, fileio::call),
    (library::NAMES, library::call),
    (userfunc::NAMES, userfunc::call),
    (wasm::NAMES, wasm::call),
];

fn category(name: &str) -> Option<Call> {
    CATEGORIES.iter().find(|(names, _)| names.contains(&name)).map(|(_, call)| *call)
}

/// 분류 파일에 자리만 있고 구현이 없을 때(채우기 갈래 전).
pub(super) fn unregistered(name: &str) -> Value {
    error("unsupported", format!("아직 연결되지 않은 함수: {name}"))
}

pub(super) fn arity(name: &str) -> Value {
    error("arity_error", format!("{name}의 인자 수가 다릅니다"))
}

// P1 목록은 grammar §7.1. Try·IsError는 design-plan §3.5.
pub(crate) fn known(name: &str) -> bool {
    matches!(
        name,
        "sin"
            | "cos"
            | "tan"
            | "exp"
            | "ln"
            | "log"
            | "sqrt"
            | "root"
            | "abs"
            | "transpose"
            | "dot"
            | "cross"
            | "row"
            | "col"
            | "if"
            | "Try"
            | "IsError"
    ) || builtin_p1::known(name)
        || category(name).is_some()
}

/// 오염 규칙 `[리더 2026-11-08]`: 표지(Cycle·Angle·Lost)를 가진 인자가 있으면 아래 보존 함수 말고는 결과 표지를 모두 Lost 로 둔다
/// (sin·exp·ln·log·역삼각·atan2·sign·arg·sqrt·root 같은 값 변환은 표지를 지우므로 2π 를 짐작하지 않는다).
/// 보존: abs·mod·반올림 계열·Re·Im·min·max·median(자기 규칙으로 표지를 정함), 배열을 옮기기만 하는 transpose·row·col·dot·cross, 크기를 세는 rows·cols·length·last.
fn keeps_period(name: &str) -> bool {
    matches!(
        name,
        "abs" | "mod" | "Round" | "Floor" | "Ceil" | "Trunc" | "round" | "floor" | "ceil" | "trunc" | "Re" | "Im" | "min" | "max" | "median"
            | "transpose" | "row" | "col" | "dot" | "cross" | "rows" | "cols" | "length" | "last"
    )
}

fn marked(v: &Value) -> bool {
    match v {
        Value::Quantity { meta, .. } | Value::Complex { meta, .. } | Value::Matrix { meta, .. } => meta.period != Period::None,
        _ => false,
    }
}

fn mark_lost(v: Value) -> Value {
    match v {
        Value::Quantity { v, mut meta, validity } => {
            meta.period = Period::Lost;
            Value::Quantity { v, meta, validity }
        }
        Value::Complex { v, mut meta, validity } => {
            meta.period = Period::Lost;
            Value::Complex { v, meta, validity }
        }
        Value::Matrix { rows, cols, data, mut meta, validity } => {
            meta.period = Period::Lost;
            Value::Matrix { rows, cols, data, meta, validity }
        }
        other => other,
    }
}

pub(crate) fn call(
    work: &crate::value::Work<'_>,
    name: &str,
    args: &[Value],
    origin: &Value,
) -> Value {
    let out = call_plain(work, name, args, origin);
    if !keeps_period(name) && args.iter().any(marked) { mark_lost(out) } else { out }
}

fn call_plain(
    work: &crate::value::Work<'_>,
    name: &str,
    args: &[Value],
    origin: &Value,
) -> Value {
    take_result((|| {
        if let Some(e) = args.iter().find(|v| v.is_error()) {
            return Err(e.clone());
        }
        for arg in args {
            arg.ready()?;
            if matches!(
                name,
                "abs"
                    | "sign"
                    | "mod"
                    | "Round"
                    | "Floor"
                    | "Ceil"
                    | "Trunc"
                    | "round"
                    | "floor"
                    | "ceil"
                    | "trunc"
                    | "Re"
                    | "Im"
                    | "arg"
                    | "variance"
                    | "pvariance"
                    | "stdev"
                    | "pstdev"
            ) {
                let meta = match arg {
                    Value::Quantity { meta, .. }
                    | Value::Complex { meta, .. }
                    | Value::Matrix { meta, .. } => Some(meta),
                    _ => None,
                };
                if meta.is_some_and(|m| m.affine == pad_units::Affine::AbsTemp) {
                    return Err(crate::value::unit_error(
                        pad_units::UnitError::AbsoluteTemperature,
                    ));
                }
            }
        }
        match (name, args) {
            // 함수 값이 첫 인자인 root 는 수치 근 찾기(calc), 숫자면 아래 n 제곱근.
            ("root", [Value::Function(_), ..]) => calc::call(work, name, args, origin),
            ("transpose", [a]) => Ok(matrix::transpose(work, a)),
            ("dot", [a, b]) => Ok(matrix::dot(work, a, b)),
            ("cross", [a, b]) => Ok(matrix::cross(work, a, b)),
            ("row" | "col", [a, i]) => {
                let m = matrix::view(work, a)?;
                let origin = origin.real_number()?;
                let index =
                    matrix::integer_index(i, origin, if name == "row" { m.rows } else { m.cols })?;
                let size = if name == "row" { m.cols } else { m.rows };
                let mut items = crate::value::buffer(size)?;
                for i in 0..size {
                    work.tick()?;
                    let offset = if name == "row" {
                        index * m.cols + i
                    } else {
                        i * m.cols + index
                    };
                    items.push(numeric(m.data[offset], m.meta.clone()));
                }
                Ok(matrix::literal(
                    work,
                    if name == "row" { 1 } else { m.rows },
                    if name == "row" { m.cols } else { 1 },
                    items,
                ))
            }
            ("sqrt", [a]) => Ok(ops::binary(
                work,
                pad_parse::BinOp::Pow,
                a.clone(),
                Value::number(0.5),
            )),
            ("root", [a, n]) => {
                // PTC Square Root and Nth Root Operator: 양의 정수, 음수의 홀수 근은 실수.
                // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/square_root_and_nth_root_operator.html
                let n = n.real_number()?;
                if n <= 0.0 || n.fract() != 0.0 {
                    return Err(error("domain_error", "근 차수는 양의 정수여야 합니다"));
                }
                let (z, meta) = a.scalar()?;
                if z.im == 0.0 && z.re < 0.0 && n % 2.0 == 1.0 {
                    let meta = if meta.dim.is_dimensionless() {
                        Meta::default()
                    } else {
                        crate::value::unit_result(meta.pow(ops::rational(1.0 / n)?))?
                    };
                    Ok(numeric(Complex64::new(-(-z.re).powf(1.0 / n), 0.0), meta))
                } else {
                    Ok(ops::binary(
                        work,
                        pad_parse::BinOp::Pow,
                        a.clone(),
                        Value::number(1.0 / n),
                    ))
                }
            }
            ("abs", [a]) => {
                let (v, meta) = a.scalar()?;
                Ok(numeric(Complex64::new(v.norm(), 0.0), meta))
            }
            ("sin" | "cos" | "tan" | "exp" | "ln", [a]) => {
                let z = a.dimensionless()?;
                if matches!(name, "sin" | "cos" | "tan") && z.norm() > 1e12 {
                    return Err(error(
                        "domain_error",
                        "삼각함수 인자의 크기가 10^12를 넘습니다",
                    ));
                }
                if name == "ln" && z == Complex64::new(0.0, 0.0) {
                    return Err(error("domain_error", "0의 로그는 정의되지 않습니다"));
                }
                let v = if z.im == 0.0 && (name != "ln" || z.re > 0.0) {
                    Complex64::new(
                        match name {
                            "sin" => z.re.sin(),
                            "cos" => z.re.cos(),
                            "tan" => z.re.tan(),
                            "exp" => z.re.exp(),
                            _ => z.re.ln(),
                        },
                        0.0,
                    )
                } else {
                    match name {
                        "sin" => z.sin(),
                        "cos" => z.cos(),
                        "tan" => z.tan(),
                        "exp" => z.exp(),
                        _ => z.ln(),
                    }
                };
                if name == "tan" {
                    pole(z, v)?;
                }
                Ok(numeric(v, Meta::default()))
            }
            ("log", [a]) => log(a, &Value::number(10.0)),
            ("log", [a, base]) => log(a, base),
            _ if builtin_p1::known(name) => builtin_p1::call(work, name, args, origin),
            _ => match category(name) {
                Some(call) => call(work, name, args, origin),
                None if known(name) => Err(arity(name)),
                None => Err(error(
                    "unsupported",
                    format!("P1에서 지원하지 않는 함수: {name}"),
                )),
            },
        }
    })())
}

fn log(a: &Value, base: &Value) -> Result<Value, Value> {
    // PTC Exponential and Logarithmic Functions: 기본 밑 10, 양의 실수 밑, 복소 주가지.
    // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/exponential_and_logarithmic_functions.html
    let z = a.dimensionless()?;
    let b = base.real_number()?;
    if z == Complex64::new(0.0, 0.0) || b <= 0.0 || b == 1.0 {
        return Err(error(
            "domain_error",
            "로그의 입력 또는 밑이 올바르지 않습니다",
        ));
    }
    let v = if z.im == 0.0 && z.re > 0.0 {
        Complex64::new(
            if b == 10.0 {
                z.re.log10()
            } else if b == 2.0 {
                z.re.log2()
            } else {
                z.re.log(b)
            },
            0.0,
        )
    } else {
        z.ln() / b.ln()
    };
    Ok(numeric(v, Meta::default()))
}

pub(crate) fn pole(z: Complex64, v: Complex64) -> Result<(), Value> {
    if z.norm() > 1e12 || v.norm() > 1e12 || !crate::value::finite(v) {
        return Err(error(
            "domain_error",
            "삼각함수 인자·결과 크기가 10^12를 넘거나 극점입니다",
        ));
    }
    Ok(())
}
