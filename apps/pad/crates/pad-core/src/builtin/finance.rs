//! 금융 함수 연결(W4-6 F4): pv fv pmt nper rate npv irr. 인수 순서·생략값은 Mathcad 도움말을 따른다.
//!   pv(rate, nper, pmt, [[fv], [type]]) · fv(rate, nper, pmt, [[pv], [type]]) · pmt(rate, nper, pv, [[fv], [type]]) · nper(rate, pmt, pv, [[fv], [type]])
//!   rate(nper, pmt, pv, [[fv], [type], [guess]]) · npv(rate, v) · irr(v, [guess])   (fv 생략 0, type 생략 0 = 기말, 1 = 기초, guess 생략 0.1)
//! https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/present_value.html · interest_rate.html (조회 2026-11-09)
//! 수치(부호 규약·반복 20회·허용값)는 pad-num finance.rs. 금액(pmt·pv·fv·현금흐름)은 같은 차원이어야 하고 결과 금액은 그 차원을 받는다.
//! 무차원 0 은 어느 금액 단위와도 맞는다(`pv(r, n, 100 USD, 0)`).
use super::{
    arity,
    convert::{num, real_vec, scalar_value},
};
use crate::{
    Value,
    value::{Work, error},
};
use pad_num::finance as fin;
use pad_units::{Dim, Meta};

pub(super) const NAMES: &[&str] = &["pv", "fv", "pmt", "nper", "rate", "npv", "irr"];

/// 금액 인수들을 f64 로 풀고 공통 차원을 돌려준다.
fn amounts(vals: &[&Value]) -> Result<(Vec<f64>, Dim), Value> {
    let (mut out, mut dim) = (Vec::new(), None::<Dim>);
    for v in vals {
        let (x, meta) = v.real()?;
        if !(x == 0.0 && meta.dim.is_dimensionless()) {
            match &dim {
                Some(d) if *d != meta.dim => {
                    return Err(error("unit_mismatch", "금액들의 단위가 같아야 합니다"));
                }
                _ => dim = Some(meta.dim.clone()),
            }
        }
        out.push(x);
    }
    Ok((out, dim.unwrap_or_default()))
}

/// 생략된 선택 인수는 0.
fn optional(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or_else(|| Value::number(0.0))
}

/// type: 0 기말, 1 기초.
fn begin(v: &Value) -> Result<bool, Value> {
    match v.real_number()? {
        0.0 => Ok(false),
        1.0 => Ok(true),
        t => Err(error(
            "domain_error",
            format!("type 은 0(기말) 또는 1(기초): {t}"),
        )),
    }
}

pub(super) fn call(work: &Work<'_>, name: &str, args: &[Value], _: &Value) -> Result<Value, Value> {
    work.check()?;
    let (lo, hi) = match name {
        "npv" => (2, 2),
        "irr" => (1, 2),
        "rate" => (3, 6),
        _ => (3, 5),
    };
    if !(lo..=hi).contains(&args.len()) {
        return Err(arity(name));
    }
    let money = |dim: Dim, x| Ok(scalar_value(x, Meta::linear(dim)));
    let pure = |x| Ok(scalar_value(x, Meta::default()));
    match name {
        "pv" | "fv" | "pmt" => {
            // pv(rate, nper, pmt, fv, type) · fv(rate, nper, pmt, pv, type) · pmt(rate, nper, pv, fv, type)
            let (rate, nper) = (args[0].real_number()?, args[1].real_number()?);
            let (a, dim) = amounts(&[&args[2], &optional(args, 3)])?;
            let begin = args.get(4).map_or(Ok(false), begin)?;
            money(
                dim,
                num(match name {
                    "pv" => fin::pv(rate, nper, a[0], a[1], begin),
                    "fv" => fin::fv(rate, nper, a[0], a[1], begin),
                    _ => fin::pmt(rate, nper, a[0], a[1], begin),
                })?,
            )
        }
        "nper" => {
            let rate = args[0].real_number()?;
            let (a, _) = amounts(&[&args[1], &args[2], &optional(args, 3)])?;
            pure(num(fin::nper(
                rate,
                a[0],
                a[1],
                a[2],
                args.get(4).map_or(Ok(false), begin)?,
            ))?)
        }
        "rate" => {
            let nper = args[0].real_number()?;
            let (a, _) = amounts(&[&args[1], &args[2], &optional(args, 3)])?;
            let guess = args.get(5).map_or(Ok(0.1), Value::real_number)?;
            pure(num(fin::rate(
                nper,
                a[0],
                a[1],
                a[2],
                args.get(4).map_or(Ok(false), begin)?,
                guess,
            ))?)
        }
        "npv" => {
            let (flows, meta) = real_vec(work, &args[1])?;
            money(meta.dim, num(fin::npv(args[0].real_number()?, &flows))?)
        }
        _ => {
            let (flows, _) = real_vec(work, &args[0])?;
            let guess = args.get(1).map_or(Ok(0.1), Value::real_number)?;
            pure(num(fin::irr(&flows, guess))?)
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{Value, evaluate};
    use pad_parse::Kind;
    use pad_units::{Axis, UnitTable};

    fn run(text: &str) -> Value {
        match pad_parse::parse(text, Kind::Fragment) {
            Ok(source) => evaluate(&source, &(), &UnitTable::builtin()).value,
            Err(e) => Value::Error {
                code: "parse_error".into(),
                msg: format!("{e:?}"),
                origin: None,
            },
        }
    }

    fn num(text: &str) -> f64 {
        let value = run(text);
        assert!(matches!(value, Value::Quantity { .. }), "{text}: {value:?}");
        if let Value::Quantity { v, .. } = value {
            v
        } else {
            f64::NAN
        }
    }

    fn code(text: &str) -> String {
        let value = run(text);
        assert!(value.is_error(), "{text}: 오류 아님 {value:?}");
        if let Value::Error { code, .. } = value {
            code
        } else {
            String::new()
        }
    }

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} vs {b}");
    }

    // golden: Microsoft 공개 도움말 예제의 인쇄값(Excel 과 같은 부호·식), 허용은 인쇄 자릿수:
    // PMT(8%/12, 10, 10000) = -1,037.03 · FV(6%/12, 10, -200, -500, 1) = 2,581.40 · PV(0.08/12, 12*20, 500) = -59,777.15
    // NPER(12%/12, -100, -1000, 10000, 1) = 59.67 · RATE(4*12, -200, 8000) = 0.0077 · IRR(-70000, 12000, 15000, 18000, 21000) = -2.12 % · NPV(10%, -10000, 3000, 4200, 6800) = 1,188.44
    // https://support.microsoft.com/office/pmt-function-0214da64-9a63-4ce6-a38f-d8f44a9cd1de (나머지 함수도 같은 사이트 각 함수 쪽)
    #[test]
    fn golden_p_microsoft_help_examples() {
        close(num("pmt(0.08/12, 10, 10000)"), -1037.03, 0.005);
        close(num("fv(0.06/12, 10, -200, -500, 1)"), 2581.40, 0.005);
        close(num("pv(0.08/12, 12*20, 500)"), -59777.15, 0.005);
        close(num("nper(0.12/12, -100, -1000, 10000, 1)"), 59.67, 0.005);
        close(num("rate(4*12, -200, 8000)"), 0.0077, 5e-5);
        close(
            num("irr([-70000; 12000; 15000; 18000; 21000], 0.1)"),
            -0.0212,
            5e-5,
        );
        close(num("npv(0.1, [-10000; 3000; 4200; 6800])"), 1188.44, 0.005);
    }

    #[test]
    fn regression_defaults_and_amount_units() {
        // fv·type 생략 = 0·기말 — 명시한 것과 같다.
        close(
            num("pv(0.05, 10, 100)"),
            num("pv(0.05, 10, 100, 0, 0)"),
            0.0,
        );
        // 금액 단위는 pmt·pv·fv 가 같고 결과가 그 단위: 무차원 0 은 어느 단위와도 맞는다.
        let value = run("pmt(0.01, 12, 1000 m, 0)");
        assert!(matches!(value, Value::Quantity { .. }), "{value:?}");
        if let Value::Quantity { v, meta, .. } = value {
            close(v, num("pmt(0.01, 12, 1000, 0)"), 1e-12);
            assert_eq!(meta.dim, pad_units::Dim::base(Axis::Length));
        }
        // 이율 r = 0
        close(num("pmt(0, 10, 1000)"), -100.0, 1e-12);
    }

    #[test]
    fn edge_arity_type_units_and_domain() {
        assert_eq!(code("pv(0.05, 10)"), "arity_error");
        assert_eq!(code("pv(0.05, 10, 100, 0, 0, 1)"), "arity_error");
        assert_eq!(code("irr()"), "arity_error");
        assert_eq!(code("pv(0.05, 10, 100, 0, 2)"), "domain_error"); // type 은 0 또는 1
        assert_eq!(code("pv(0.05, 10, 100 m, 5 s)"), "unit_mismatch");
        assert_eq!(code("pv(0.05 m, 10, 100)"), "unit_mismatch"); // 이율은 무차원
        assert_eq!(code("pv(-1, 10, 100)"), "domain_error");
        assert_eq!(code("irr([1; 2; 3])"), "domain_error"); // 부호 변화 없음
        assert_eq!(code("npv(0.1, 5)"), "type_error"); // 벡터 아님
    }

    // 반복 20회(Mathcad 도움말)에 못 미치는 어려운 추측값은 값이 아니라 오류.
    #[test]
    fn regression_rate_without_convergence_is_an_error() {
        assert_eq!(code("rate(10, 100, 1000, 0, 0, 5000)"), "no_convergence");
    }
}
