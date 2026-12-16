// 선형대수·근·적분·미분·기울기·합성곱 함수(W4-4 F2). 식 본문 모양(`root(f(x), x, a, b)`)·함수 값 모양·단위·오류를 평가기와 문서 끝까지 확인한다.
// 기대값은 해석해·손 계산이다(구현값을 정답으로 쓰지 않는다). 출처는 각 시험 주석.
use pad_core::{
    Document, Environment, Function, Region, RegionBody, Section, SectionKind, UserFunction, Value, evaluate, evaluate_document,
};
use pad_parse::{Kind, Name, Source, Stmt, Target};
use pad_units::{Axis, Dim, UnitTable};
use std::{
    collections::BTreeMap,
    error::Error,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

type TestResult = Result<(), Box<dyn Error>>;

#[derive(Default)]
struct Env {
    values: BTreeMap<String, Value>,
    functions: BTreeMap<String, Arc<UserFunction>>,
    cancel_after: Option<(AtomicUsize, usize)>,
}

impl Environment for Env {
    fn lookup(&self, name: &Name) -> Option<Value> {
        self.values.get(&name.to_string()).cloned()
    }
    fn function(&self, name: &Name) -> Option<Arc<UserFunction>> {
        self.functions.get(&name.to_string()).cloned()
    }
    fn cancelled(&self) -> bool {
        self.cancel_after.as_ref().is_some_and(|(n, limit)| n.fetch_add(1, Ordering::Relaxed) >= *limit)
    }
}

fn run_in(text: &str, env: &Env) -> Result<Value, Box<dyn Error>> {
    Ok(evaluate(&pad_parse::parse(text, Kind::Fragment)?, env, &UnitTable::builtin()).value)
}

fn run(text: &str) -> Result<Value, Box<dyn Error>> {
    run_in(text, &Env::default())
}

/// `f(x) := …` 와 `a := …` 를 환경에 넣는다.
fn define(env: &mut Env, text: &str) -> TestResult {
    let source = pad_parse::parse(text, Kind::Statement)?;
    let value = evaluate(&source, env, &UnitTable::builtin()).value;
    match (source, value) {
        (Source::Statement(Stmt::Def { target: Target::Func(n, _), .. }), Value::Function(Function::User(f))) => {
            env.functions.insert(n.to_string(), f);
        }
        (Source::Statement(Stmt::Def { target: Target::Name(n), .. }), v) if !v.is_error() => {
            env.values.insert(n.to_string(), v);
        }
        (_, v) => return Err(format!("정의 실패 {text}: {v:?}").into()),
    }
    Ok(())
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

fn dim_of(v: &Value) -> Option<Dim> {
    match v {
        Value::Quantity { meta, .. } | Value::Matrix { meta, .. } => Some(meta.dim.clone()),
        _ => None,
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

fn length() -> Dim {
    Dim::base(Axis::Length)
}

// ---- 문서 끝에서 끝: f(x) := x^2-2 뒤 root(f(x), x, 0, 2) ----

fn math(id: &str, source: &str) -> Region {
    Region { id: id.into(), calc_on: true, body: RegionBody::Math { source: source.into() }, ..Default::default() }
}

fn doc(lines: &[(&str, &str)]) -> Document {
    Document {
        id: "doc".into(),
        sections: vec![Section {
            id: "flow".into(),
            kind: SectionKind::Flow,
            regions: lines.iter().map(|(id, s)| math(id, s)).collect(),
            ..Section::default()
        }],
        ..Document::default()
    }
}

#[test]
fn golden_document_root_of_user_function_is_sqrt2() {
    // 해석해: x^2 - 2 = 0 의 양근 = √2. Brent 종료 기준은 x 의 상대 오차 tol(기본 1e-12, roots.rs RootOpts) 이라 |x - √2| 는 1e-9 안(f 크기로는 판정하지 않음).
    let results = evaluate_document(
        &doc(&[
            ("f", "f(x) := x^2 - 2"),
            ("a", "r := root(f(x), x, 0, 2)"),
            ("b", "s := root(f, 0, 2)"),
            ("c", "t := root(f(y), y, 1)"),
        ]),
        &(),
        &UnitTable::builtin(),
    );
    assert!(results.diagnostics.is_empty(), "{:?}", results.diagnostics);
    for id in ["a", "b", "c"] {
        let v = real(&results.regions[id].value).unwrap_or(f64::NAN);
        assert!((v - std::f64::consts::SQRT_2).abs() < 1e-9 && !v.is_nan(), "{id}: {:?}", results.regions[id]);
    }
    for id in ["a", "b"] {
        assert!((real(&results.regions[id].value).unwrap_or(0.0) - std::f64::consts::SQRT_2).abs() < 1e-12, "{id}");
    }
}

#[test]
fn golden_document_integral_derivative_keep_units() {
    // ∫_0^2 (3 m/s²)·t dt = 6 m, d/dt (2 m/s²·t²) at 3 s = 12 m/s (해석해).
    let results = evaluate_document(
        &doc(&[
            ("i", "d := integral(3 m/s^2 * t, t, 0 s, 2 s)"),
            ("v", "w := derivative(2 m/s^2 * t^2, t, 3 s)"),
        ]),
        &(),
        &UnitTable::builtin(),
    );
    let Value::Quantity { v, meta, .. } = &results.regions["i"].value else { panic!("{:?}", results.regions["i"]) };
    close(*v, 6.0, 1e-9);
    assert_eq!(meta.dim, length());
    let Value::Quantity { v, meta, .. } = &results.regions["v"].value else { panic!("{:?}", results.regions["v"]) };
    close(*v, 12.0, 1e-6);
    assert_eq!(meta.dim, length().checked_div(&Dim::base(Axis::Time)).unwrap_or_default());
}

#[test]
fn edge_document_empty_sum_and_product_ranges() {
    // Σ·Π: 시작 > 끝이면 합 0, 곱 1(빈 합·빈 곱 관례), 단위는 붙지 않는다.
    let results = evaluate_document(
        &doc(&[("s", "s := sum(5 m, i, 1, 0)"), ("p", "p := product(5 m, i, 1, 0)"), ("t", "t := sum(i^2, i, 1, 4)")]),
        &(),
        &UnitTable::builtin(),
    );
    assert_eq!(results.regions["s"].value, Value::number(0.0));
    assert_eq!(results.regions["p"].value, Value::number(1.0));
    assert_eq!(results.regions["t"].value, Value::number(30.0)); // 1+4+9+16
}

// ---- 식 본문 모양 ----

#[test]
fn golden_integral_forms() -> TestResult {
    close(real(&run("integral(sin(t), t, 0, π)")?)?, 2.0, 1e-9); // ∫_0^π sin = 2
    close(real(&run("integrate(exp(-t^2), t, -5, 5)")?)?, std::f64::consts::PI.sqrt(), 1e-6); // 가우스 적분 √π (꼬리 e^-25)
    close(real(&run("integrate(x, x, 0, 1)")?)?, 0.5, 1e-12); // 본문이 변수 자신
    // 이중 적분은 겹침: ∫_0^1∫_0^1 x·y dy dx = 1/4 — 안쪽 본문이 바깥 변수 x 를 닫힘으로 본다.
    close(real(&run("integral(integral(x*y, y, 0, 1), x, 0, 1)")?)?, 0.25, 1e-9);
    Ok(())
}

#[test]
fn regression_closure_sees_enclosing_function_parameter() -> TestResult {
    let mut env = Env::default();
    define(&mut env, "h(a) := root(x^2 - a, x, 0, 10)")?;
    close(real(&run_in("h(9)", &env)?)?, 3.0, 1e-9);
    define(&mut env, "k(a) := integral(a * t, t, 0, 2)")?;
    close(real(&run_in("k(3)", &env)?)?, 6.0, 1e-9);
    Ok(())
}

// 손 계산: 사각 단면 I = b·h³/12, b = 10 mm, I = 2e-11 m⁴ → h = ∛(12·2e-11/0.01) m = ∛(2.4e-8) m ≈ 2.88 mm.
// SI 원값의 f 가 1e-11 안팎이라 절대 |f| 판정이면 1 % 넘게 먼 h 가 나왔다(결함 찾기 2026-11-19).
#[test]
fn regression_root_small_si_values() -> TestResult {
    let want = 2.4e-8f64.cbrt();
    for text in ["root(10 mm * h^3 / 12 - 2e-11 m^4, h, 0.1 mm, 100 mm)", "root(10 mm * h^3 / 12 - 2e-11 m^4, h, 10 mm)"] {
        let v = run(text)?;
        assert!((real(&v)? / want - 1.0).abs() < 1e-9, "{text}: {v:?}");
        assert_eq!(dim_of(&v), Some(length()));
    }
    Ok(())
}

#[test]
fn golden_derivative_orders_and_units() -> TestResult {
    close(real(&run("derivative(x^3, x, 2)")?)?, 12.0, 1e-6); // 3x^2
    close(real(&run("derivative(x^3, x, 2, 2)")?)?, 12.0, 1e-5); // 6x
    close(real(&run("derivative(sin(x), x, 0)")?)?, 1.0, 1e-8);
    let v = run("derivative(x^2, x, 3 m)")?; // 6 m (m²/m)
    close(real(&v)?, 6.0, 1e-6);
    assert_eq!(dim_of(&v), Some(length()));
    // 함수 값 모양
    close(real(&run("derivative(sin, 0)")?)?, 1.0, 1e-8);
    Ok(())
}

#[test]
fn golden_gradient_mathcad_example() -> TestResult {
    // Mathcad 도움말 gradient_operator 의 f(a,b,c) = a²bc + 3ac. a=1, b=2, c=3 에서 ∂a = 2abc + 3c = 21, ∂b = a²c = 3, ∂c = a²b + 3a = 5.
    let mut env = Env::default();
    for d in ["a := 1", "b := 2", "c := 3", "g(a, b, c) := a^2*b*c + 3*a*c"] {
        define(&mut env, d)?;
    }
    let sub = entries(&run_in("gradient(a^2*b*c + 3*a*c, a, c)", &env)?)?;
    close(sub[0], 21.0, 1e-5);
    close(sub[1], 5.0, 1e-5);
    let all = entries(&run_in("gradient(g, [1; 2; 3])", &env)?)?;
    for (got, want) in all.iter().zip([21.0, 3.0, 5.0]) {
        close(*got, want, 1e-5);
    }
    // 성분마다 단위가 다르면 행렬이 아니라 배열이다: ∂(a b)/∂a = b (s), ∂(a b)/∂b = a (m).
    let mut env = Env::default();
    define(&mut env, "a := 2 m")?;
    define(&mut env, "b := 3 s")?;
    assert!(matches!(run_in("gradient(a*b, a, b)", &env)?, Value::Array { rows: 2, cols: 1, .. }));
    Ok(())
}

// ---- 오류 ----

#[test]
fn edge_calculus_errors() -> TestResult {
    assert_eq!(code(&run("root(x^2 + 1, x, 0, 2)")?), "domain_error"); // 부호 같음 = 근을 둘러싸지 않음
    assert_eq!(code(&run("integral(t, t, 0 s, 1 m)")?), "unit_mismatch"); // 구간 양 끝 단위가 다름
    assert_eq!(code(&run("integral(x, x)")?), "unsupported"); // 부정적분은 기호
    assert_eq!(code(&run("derivative(x, x, 1, 6)")?), "domain_error"); // 계수 상한 5
    assert_eq!(code(&run("derivative(x, x, 1, 1.5)")?), "domain_error");
    assert_eq!(code(&run("integrate(1/x, x, -1, 1)")?), "division_by_zero"); // 중점 x=0 — 본문 오류 code 가 그대로 나온다
    assert_eq!(code(&run("integrate(undefined_name * x, x, 0, 1)")?), "undefined_name"); // 본문 오류 code 보존
    // 같은 f 가 호출마다 다른 단위를 내면 오류.
    assert_eq!(code(&run("integrate(if(x < 0.5, 1 m, 1 s), x, 0, 1)")?), "unit_mismatch");
    Ok(())
}

#[test]
fn edge_nested_callbacks_are_depth_limited_not_a_stack_overflow() -> TestResult {
    let mut env = Env::default();
    define(&mut env, "g(x) := integrate(g(t), t, 0, 1)")?;
    assert_eq!(code(&run_in("g(1)", &env)?), "call_depth");
    define(&mut env, "r(x) := root(r, 0, 1)")?; // 함수 값 모양의 재귀
    assert_eq!(code(&run_in("r(1)", &env)?), "call_depth");
    Ok(())
}

#[test]
fn edge_cancel_reaches_expression_body() -> TestResult {
    let env = Env { cancel_after: Some((AtomicUsize::new(0), 30)), ..Env::default() };
    assert_eq!(code(&run_in("integrate(sin(t), t, 0, 1000000)", &env)?), "cancelled");
    Ok(())
}

// ---- 선형대수 ----

#[test]
fn golden_eigen_rank_svd_cholesky_polyroots() -> TestResult {
    // [2,1;1,2] 의 고유값은 1, 3 (특성다항식 (2-λ)²-1).
    let vals = entries(&run("eigenvals([2,1;1,2])")?)?;
    close(vals[0], 1.0, 1e-12);
    close(vals[1], 3.0, 1e-12);
    // A v = λ v (부호·순서는 정하지 않는 값이라 잔차로 확인).
    let vecs = entries(&run("eigenvecs([2,1;1,2])")?)?;
    for (j, lambda) in vals.iter().enumerate() {
        let (v0, v1) = (vecs[j], vecs[2 + j]);
        close(2.0 * v0 + v1, lambda * v0, 1e-12);
        close(v0 * v0 + v1 * v1, 1.0, 1e-12);
    }
    // 비대칭 [0,1;-2,-3]: 고유값 -1, -2.
    let mut general = entries(&run("eigenvals([0,1;-2,-3])")?)?;
    general.sort_by(f64::total_cmp);
    close(general[0], -2.0, 1e-9);
    close(general[1], -1.0, 1e-9);
    close(real(&run("rank([1,2;2,4])")?)?, 1.0, 0.0);
    close(real(&run("rank([1,0;0,1])")?)?, 2.0, 0.0);
    let s = entries(&run("svds([3,0;0,4])")?)?;
    close(s[0], 4.0, 1e-12);
    close(s[1], 3.0, 1e-12);
    // [4,2;2,3] = L Lᵀ, L = [2,0;1,√2].
    let l = entries(&run("cholesky([4,2;2,3])")?)?;
    for (got, want) in l.iter().zip([2.0, 0.0, 1.0, std::f64::consts::SQRT_2]) {
        close(*got, want, 1e-12);
    }
    // x² - 2 의 근 ±√2 (계수는 낮은 차수부터).
    let mut roots = entries(&run("polyroots([-2, 0, 1])")?)?;
    roots.sort_by(f64::total_cmp);
    close(roots[0], -std::f64::consts::SQRT_2, 1e-12);
    close(roots[1], std::f64::consts::SQRT_2, 1e-12);
    Ok(())
}

#[test]
fn golden_norms_and_trace() -> TestResult {
    // [1,-2;3,4]: 열 합 4,6 → 6, 행 합 3,7 → 7, Frobenius √(1+4+9+16)=√30, tr = 5. norm2 [3,0;0,4] = 4.
    close(real(&run("norm1([1,-2;3,4])")?)?, 6.0, 1e-12);
    close(real(&run("normi([1,-2;3,4])")?)?, 7.0, 1e-12);
    close(real(&run("norme([1,-2;3,4])")?)?, 30.0_f64.sqrt(), 1e-12);
    close(real(&run("tr([1,-2;3,4])")?)?, 5.0, 1e-12);
    close(real(&run("norm2([3,0;0,4])")?)?, 4.0, 1e-12);
    let v = run("norm1([1 m,-2 m;3 m,4 m])")?;
    assert_eq!(dim_of(&v), Some(length()));
    Ok(())
}

#[test]
fn golden_convolve_linear_and_circular() -> TestResult {
    // 손 계산: [1,2,3]*[0,1,0.5] = [0, 1, 2.5, 4, 1.5]. 원형(길이 3)은 인덱스 k 와 k+3 을 합친 [4, 2.5, 2.5].
    assert_eq!(entries(&run("convolve([1;2;3], [0;1;0.5])")?)?, [0.0, 1.0, 2.5, 4.0, 1.5]);
    assert_eq!(entries(&run("convolve([1;2;3], [0;1;0.5], 1)")?)?, [4.0, 2.5, 2.5]);
    // 행 벡터는 행으로, 단위는 곱.
    let v = run("convolve([1 m, 2 m], [1 s, 1 s])")?;
    assert!(matches!(v, Value::Matrix { rows: 1, cols: 3, .. }));
    assert_eq!(entries(&v)?, [1.0, 3.0, 2.0]);
    Ok(())
}

#[test]
fn edge_linear_algebra_errors() -> TestResult {
    assert_eq!(code(&run("lsolve([1,2;2,4],[1;2])")?), "singular"); // 특이 행렬
    assert_eq!(code(&run("inverse([1,2;2,4])")?), "singular");
    assert_eq!(code(&run("cholesky([1,2;2,1])")?), "singular"); // 양의 정부호 아님
    assert_eq!(code(&run("eigenvals([1,2,3;4,5,6])")?), "domain_error"); // 정사각 아님
    assert_eq!(code(&run("tr([1,2,3;4,5,6])")?), "shape_error");
    assert_eq!(code(&run("polyroots([1 m, 2 m])")?), "unit_mismatch");
    assert_eq!(code(&run("convolve([1,2;3,4],[1,2])")?), "shape_error");
    assert_eq!(code(&run("rank()")?), "arity_error");
    Ok(())
}
