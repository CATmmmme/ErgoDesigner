// 함수 연결 계약 F1(W3-10): pad-num 함수가 식 평가기에서 끝까지 이어지는지. 변환 단위 시험은 src/builtin/convert.rs 안에 있다.
use pad_core::{Environment, Value, evaluate};
use pad_parse::{Kind, Name};
use pad_units::{Axis, Dim, UnitTable};
use std::{
    error::Error,
    sync::atomic::{AtomicUsize, Ordering},
};

type TestResult = Result<(), Box<dyn Error>>;

fn run_in(text: &str, env: &dyn Environment) -> Result<Value, Box<dyn Error>> {
    let source = pad_parse::parse(text, Kind::Fragment)?;
    Ok(evaluate(&source, env, &UnitTable::builtin()).value)
}

fn run(text: &str) -> Result<Value, Box<dyn Error>> {
    run_in(text, &())
}

fn code(v: &Value) -> &str {
    match v {
        Value::Error { code, .. } => code,
        _ => "",
    }
}

fn real(v: &Value) -> Result<f64, Box<dyn Error>> {
    match v {
        Value::Quantity { v, .. } => Ok(*v),
        other => Err(format!("실수 아님: {other:?}").into()),
    }
}

fn entries(v: &Value) -> Result<Vec<f64>, Box<dyn Error>> {
    match v {
        Value::Matrix { data, .. } => Ok(data.iter().map(|z| z.re).collect()),
        other => Err(format!("행렬 아님: {other:?}").into()),
    }
}

fn close(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} vs {b}");
}

#[test]
fn golden_lsolve_matches_hand_solution() -> TestResult {
    // 2x + y = 3, x + 3y = 5 -> x = 0.8, y = 1.4 (손 계산)
    let x = entries(&run("lsolve([2,1;1,3],[3;5])")?)?;
    close(x[0], 0.8, 1e-12);
    close(x[1], 1.4, 1e-12);
    Ok(())
}

#[test]
fn regression_lsolve_unit_is_b_over_a() -> TestResult {
    let v = run("lsolve([2 m,1 m;1 m,3 m],[3 N;5 N])")?;
    let Value::Matrix { meta, .. } = &v else { return Err(format!("{v:?}").into()) };
    // N/m: 힘 / 길이 -> 질량 * 시간^-2 (Axis 이름은 pad-units 정의를 따름)
    assert_eq!(meta.dim, run("1 N/m").map(|n| match n {
        Value::Quantity { meta, .. } => meta.dim,
        _ => Dim::base(Axis::Length),
    })?);
    close(entries(&v)?[0], 0.8, 1e-12);
    Ok(())
}

#[test]
fn golden_det_and_inverse() -> TestResult {
    close(real(&run("det([1,2;3,4])")?)?, -2.0, 1e-12);
    let inv = entries(&run("inverse([2,0;0,4])")?)?;
    assert_eq!(inv, [0.5, 0.0, 0.0, 0.25]);
    Ok(())
}

#[test]
fn regression_det_unit_is_power_of_n() -> TestResult {
    let v = run("det([1 m,2 m;3 m,4 m])")?;
    let Value::Quantity { v: d, meta, .. } = v else { return Err("스칼라 아님".into()) };
    close(d, -2.0, 1e-12);
    assert_eq!(meta.dim, Dim::base(Axis::Length).checked_pow(pad_units::Ratio::from_integer(2))?);
    Ok(())
}

#[test]
fn edge_matrix_errors_become_error_values() -> TestResult {
    assert_eq!(code(&run("inverse([1,2;2,4])")?), "singular");
    assert_eq!(code(&run("det([1,2,3;4,5,6])")?), "domain_error"); // 정사각 아님
    assert_eq!(code(&run("lsolve([1,2;3,4],[1;2;3])")?), "domain_error"); // 차원 불일치
    assert_eq!(code(&run("det(3)")?), "type_error");
    assert_eq!(code(&run("lsolve([1,2;3,4])")?), "arity_error");
    Ok(())
}

#[test]
fn golden_root_and_integrate_with_builtin_function() -> TestResult {
    close(real(&run("root(sin, 3, 4)")?)?, std::f64::consts::PI, 1e-10);
    close(real(&run("root(sin, 3)")?)?, std::f64::consts::PI, 1e-6);
    close(real(&run("integrate(sin, 0, π)")?)?, 2.0, 1e-9);
    // 2 인자 root(x, n) 은 그대로 n 제곱근
    close(real(&run("root(27, 3)")?)?, 3.0, 1e-12);
    Ok(())
}

#[test]
fn edge_callback_errors_keep_their_code() -> TestResult {
    assert_eq!(code(&run("root(ln, 0, 1)")?), "domain_error"); // ln(0)
    assert_eq!(code(&run("root(cos, 3, 4)")?), "domain_error"); // 부호 같음
    assert_eq!(code(&run("integrate(ln, -2, -1)")?), "type_error"); // ln(음수) 복소
    assert_eq!(code(&run("integrate(sin, 0)")?), "arity_error");
    assert_eq!(code(&run("root(2, 0, 1)")?), "type_error"); // 첫 인자가 함수 값이 아님
    Ok(())
}

struct CancelAfter(AtomicUsize, usize);
impl Environment for CancelAfter {
    fn lookup(&self, _: &Name) -> Option<Value> {
        None
    }
    fn cancelled(&self) -> bool {
        self.0.fetch_add(1, Ordering::Relaxed) >= self.1
    }
}

#[test]
fn edge_cancel_token_reaches_pad_num() -> TestResult {
    let env = CancelAfter(AtomicUsize::new(0), 20);
    let v = run_in("integrate(sin, 0, 1000000)", &env)?;
    assert_eq!(code(&v), "cancelled", "{v:?}");
    Ok(())
}
