//! 미적분·근: pad-num `quad`·`roots` 연결(F2). 수치 함수는 피호출 함수를 두 모양으로 받는다.
//!
//! - 함수 값: `root(f, a, b)`·`root(f, x0)`·`integrate(f, a, b)`·`derivative(f, x0[, n])`·`gradient(f, 점)` — f 는 내장·사용자 함수 값.
//! - 식 본문(Mathcad 식 모양): `root(f(x), x, a, b)`·`root(f(x), x, x0)`·`integrate(f(x), x, a, b)`·`derivative(f(x), x, x0[, n])`·`gradient(f(a,b,c), a, c)`.
//!   본문은 평가 전의 식이라 평가기(eval.rs)가 [`form`] 으로 알아보고 변수를 묶는 닫힘을 만들어 [`run_form`] 에 넘긴다.
//!   `∫`(`integral(f, x, a, b)`)도 같은 길이다. 둘째 인수가 이름이 아니거나 첫 인수가 이름 하나(함수 값)면 함수 값 모양이다.
//!
//! 단위: x 는 구간·점의 단위로 묶이고, 적분은 f 단위 × x 단위, 미분(n 계)은 f 단위 / x 단위^n, 기울기는 성분마다 f / x_i 단위다.
//! 근 찾기는 f 단위와 무관하게 x 단위의 값을 돌려준다. f 의 단위는 첫 호출이 정하고 이후 호출은 같은 차원이어야 한다.
//! `root(x, n)` 처럼 둘째 인수가 숫자 하나인 두 인수 형은 n 제곱근이라 builtin.rs 가 먼저 가져간다.
//! 허용오차: `[사용자 2026-11-09]` pad-num 기본값(근 `RootOpts` tol 1e-12·100회, 적분 상대 1e-10·절대 0, 미분 1e-9/1e-6, note-0374)이되, 문서에 시스템 변수 `TOL` 이 있으면(식 `TOL := …` 정의 또는 문서 설정의 계산 옵션) 근 tol·적분·미분의 절대·상대 허용오차를 그 값으로 바꾼다 `[AI 제안 2026-11-17]`.
use super::convert::{Callback, func_value, real_vec, scalar_value};
use crate::{
    Value,
    value::{Work, error, unit_result},
};
use pad_num::{
    quad::{self, DiffOpts},
    roots::{self, RootOpts},
};
use pad_parse::Expr;
use pad_units::{Meta, Ratio};

/// 문서의 `TOL`(정의 또는 계산 옵션). 없거나 양의 유한 실수가 아니면 None — 그때는 pad-num 기본값이다.
fn doc_tol(work: &Work<'_>) -> Option<f64> {
    let name = pad_parse::Name(vec![pad_parse::Piece { sub: false, text: "TOL".into() }]);
    work.env().lookup(&name)?.real_number().ok().filter(|t| t.is_finite() && *t > 0.0)
}

pub(super) const NAMES: &[&str] = &["root", "integrate", "derivative", "gradient"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    Root,
    Integrate,
    Derivative,
    Gradient,
}

/// 식 본문 모양인가. 인수는 평가하기 전의 AST.
pub(crate) fn form(name: &str, args: &[Expr]) -> Option<Form> {
    let ident = |i: usize| matches!(args.get(i), Some(Expr::Ident(_)));
    // 첫 인수가 이름 하나면 함수 값(`root(f, a, b)`)이다. 단 `integrate(x, x, 0, 1)` 꼴(본문 = 변수)과 인수 네 개짜리는 식 본문.
    let body = |len: &[usize]| len.contains(&args.len()) && ident(1) && (!ident(0) || args[0] == args[1] || args.len() == 4);
    match name {
        "root" if body(&[3, 4]) => Some(Form::Root),
        "integrate" if args.len() == 4 && ident(1) => Some(Form::Integrate),
        "derivative" if body(&[3, 4]) => Some(Form::Derivative),
        "gradient" if args.len() >= 2 && args[1..].iter().all(|a| matches!(a, Expr::Ident(_))) && (!ident(0) || args[0] == args[1]) => {
            Some(Form::Gradient)
        }
        _ => None,
    }
}

/// 함수 값 모양의 호출. 첫 인수가 함수 값이다.
pub(super) fn call(work: &Work<'_>, name: &str, args: &[Value], origin: &Value) -> Result<Value, Value> {
    let (form, rest) = match (name, args) {
        ("root", [f, rest @ ..]) if matches!(rest.len(), 1 | 2) => (Form::Root, (f, rest)),
        ("integrate", [f, rest @ ..]) if rest.len() == 2 => (Form::Integrate, (f, rest)),
        ("derivative", [f, rest @ ..]) if matches!(rest.len(), 1 | 2) => (Form::Derivative, (f, rest)),
        ("gradient", [f, point]) => {
            let f = func_value(work, f, origin)?;
            let (p, m) = real_vec(work, point)?;
            let point: Vec<Value> = p.iter().map(|&v| scalar_value(v, m.clone())).collect();
            return run_form(work, Form::Gradient, &f, &point);
        }
        _ => return Err(super::arity(name)),
    };
    run_form(work, form, &func_value(work, rest.0, origin)?, rest.1)
}

/// `vals` = 식 본문 모양은 변수 뒤의 인수 값들(기울기는 점), 함수 값 모양은 함수 뒤의 인수 값들. `f` 는 변수 값들을 받아 본문 값을 돌려준다.
pub(crate) fn run_form(work: &Work<'_>, form: Form, f: &dyn Fn(&[Value]) -> Value, vals: &[Value]) -> Result<Value, Value> {
    match (form, vals) {
        (Form::Root, [a, b]) => {
            let (a, b, xm) = interval(a, b)?;
            let cb = Callback::new(work, f, xm.clone());
            // Brent 구간 근. 수렴 기준은 RootOpts 의 상대 1e-12(|f| 는 양끝 |f| 중 큰 값, 구간 폭은 |x| 에 비례).
            let r = roots::root_brent(|x| cb.at_or_nan(x), a, b, root_opts(work), cb.token());
            Ok(scalar_value(cb.finish(r)?, xm))
        }
        (Form::Root, [g]) => {
            let (g, xm) = g.real()?;
            let cb = Callback::new(work, f, xm.clone());
            let r = roots::root_guess(|x| cb.at_or_nan(x), g, root_opts(work), cb.token());
            Ok(scalar_value(cb.finish(r)?, xm))
        }
        (Form::Integrate, [a, b]) => {
            let (a, b, xm) = interval(a, b)?;
            let cb = Callback::new(work, f, xm.clone());
            let mut opts = quad::Opts { cancel: cb.token(), ..quad::Opts::default() };
            if let Some(t) = doc_tol(work) {
                (opts.abs_tol, opts.rel_tol) = (t, t);
            }
            let r = quad::integrate(&mut |x| cb.at(x), a, b, quad::Method::default(), &opts);
            let v = cb.finish(r.map(|e| e.value))?;
            Ok(scalar_value(v, unit_result(cb.y_meta().mul(&xm))?))
        }
        (Form::Derivative, [x0, rest @ ..]) if rest.len() <= 1 => {
            let n = match rest.first() {
                None => 1,
                Some(n) => order(n)?,
            };
            let (x0, xm) = x0.real()?;
            let (d, ym) = partial(work, f, x0, &xm, n)?;
            Ok(scalar_value(d, unit_result(ym.div(&unit_result(xm.pow(Ratio::from_integer(n as i32)))?))?))
        }
        (Form::Gradient, point) if !point.is_empty() => {
            let at: Vec<(f64, Meta)> = point.iter().map(Value::real).collect::<Result<_, _>>()?;
            let mut items = crate::value::buffer(at.len())?;
            for (i, (x, xm)) in at.iter().enumerate() {
                // i 번째 변수만 움직이고 나머지는 점 그대로.
                let g = |t: &[Value]| {
                    let mut p = point.to_vec();
                    p[i] = t[0].clone();
                    f(&p)
                };
                let (d, ym) = partial(work, &g, *x, xm, 1)?;
                items.push(scalar_value(d, unit_result(ym.div(xm))?));
            }
            let n = items.len();
            Ok(crate::matrix::literal(work, n, 1, items))
        }
        _ => Err(error("arity_error", "수치 함수의 인자 수가 다릅니다")),
    }
}

fn root_opts(work: &Work<'_>) -> RootOpts {
    RootOpts { tol: doc_tol(work).unwrap_or(RootOpts::default().tol), ..RootOpts::default() }
}

/// 구간 양 끝: 같은 차원의 실수 둘. 단위는 첫째의 것.
fn interval(a: &Value, b: &Value) -> Result<(f64, f64, Meta), Value> {
    let ((a, am), (b, bm)) = (a.real()?, b.real()?);
    if am.dim != bm.dim {
        return Err(error("unit_mismatch", "구간 양 끝의 단위가 다릅니다"));
    }
    Ok((a, b, am))
}

/// 미분 계수: 0 이상 정수(상한은 pad-num `MAX_DERIV_ORDER`).
fn order(n: &Value) -> Result<usize, Value> {
    let n = n.real_number()?;
    if n < 0.0 || n.fract() != 0.0 || n > quad::MAX_DERIV_ORDER as f64 {
        return Err(error("domain_error", format!("미분 계수는 0 이상 {} 이하의 정수여야 합니다", quad::MAX_DERIV_ORDER)));
    }
    Ok(n as usize)
}

/// x0 에서 f 의 n 계 도함수 수치와 f 의 출력 단위.
fn partial(work: &Work<'_>, f: &dyn Fn(&[Value]) -> Value, x0: f64, xm: &Meta, n: usize) -> Result<(f64, Meta), Value> {
    let cb = Callback::new(work, f, xm.clone());
    let mut o = DiffOpts { cancel: cb.token(), ..DiffOpts::default() };
    if let Some(t) = doc_tol(work) {
        (o.abs_tol, o.rel_tol) = (t, t);
    }
    let r = quad::derivative(&mut |x| cb.at(x), x0, n, &o);
    Ok((cb.finish(r.map(|e| e.value))?, cb.y_meta()))
}
