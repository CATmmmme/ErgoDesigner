//! W5-2 P3-R2 시험: solve 영역 평가(가정값·제약·find/minerr/minimize/maximize/odesolve, 매개변수화, 단위 무차원화, 미수렴 오류, 취소).
//! 정답은 공개 교과서·문서 값이고 허용오차는 각 시험 주석에 근거를 적는다. 풀이기 기본값은 pad-num `Options::default()`(tol·ctol 1e-8).
use pad_core::regions::solve::{DEFAULT_ODE_POINTS, HOST_PREFIX, call, evaluate_solve, evaluate_solve_with};
use pad_core::{Environment, Function, RawSpec, Validity, Value};
use pad_num::optim::Options;
use pad_parse::Name;
use pad_units::UnitTable;
use std::cell::Cell;

/// 바깥 환경: 이름 `k`=3 만 있고, `cancel_after` 번째 취소 확인부터 취소. `fun` 이 있으면 `program:solve:F` 호출을 [`call`] 로 잇는다.
struct Env {
    cancel_after: Option<usize>,
    polls: Cell<usize>,
    fun: Option<(RawSpec, Vec<String>)>,
}

impl Environment for Env {
    fn lookup(&self, name: &Name) -> Option<Value> {
        match name.to_string().as_str() {
            "k" => Some(Value::number(3.0)),
            "F" if self.fun.is_some() => Some(Value::Function(Function::Builtin(format!("{HOST_PREFIX}F")))),
            _ => None,
        }
    }

    fn cancelled(&self) -> bool {
        self.polls.set(self.polls.get() + 1);
        self.cancel_after.is_some_and(|n| self.polls.get() > n)
    }

    fn host_call(&self, name: &str, args: &[Value]) -> Option<Value> {
        let (spec, lines) = self.fun.as_ref()?;
        name.starts_with(HOST_PREFIX).then(|| call(spec, lines, args, self, &UnitTable::builtin()))
    }
}

fn plain() -> Env {
    Env { cancel_after: None, polls: Cell::new(0), fun: None }
}

fn spec(source: &str) -> RawSpec {
    RawSpec { fields: vec![("source".to_owned(), serde_json::to_string(source).unwrap())] }
}

fn lines(l: &[&str]) -> Vec<String> {
    l.iter().map(|s| (*s).to_owned()).collect()
}

fn solve(source: &str, l: &[&str]) -> Value {
    evaluate_solve(&spec(source), &lines(l), &plain(), &UnitTable::builtin()).value
}

fn num(v: &Value) -> f64 {
    match v {
        Value::Quantity { v, .. } => *v,
        other => panic!("수가 아님: {other:?}"),
    }
}

/// 열벡터(또는 행렬) 원소.
fn items(v: &Value) -> Vec<f64> {
    match v {
        Value::Matrix { data, .. } => data.iter().map(|z| z.re).collect(),
        other => panic!("행렬이 아님: {other:?}"),
    }
}

fn code(v: &Value) -> &str {
    match v {
        Value::Error { code, .. } => code,
        other => panic!("오류가 아님: {other:?}"),
    }
}

fn close(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} vs {b} (허용 {tol})");
}

// ---------------------------------------------------------------- golden

/// 제곱근 2 = 1.4142135623730951 (수학 상수). 허용오차 1e-7: 풀이기 걸음 허용치 1e-8·(1+|x|) 의 몇 배(Newton 은 2차 수렴이라 실제 오차는 훨씬 작다).
#[test]
fn golden_find_square_root_of_two() {
    let v = solve("find(x)", &["x := 1", "x^2 == 2"]);
    close(num(&v), std::f64::consts::SQRT_2, 1e-7);
}

/// 단위원 위 2cos15°·2sin15°: x²+y²=4, x·y=1 의 해 (2cos15°, 2sin15°) = (1.9318516525781366, 0.5176380902050415)
/// (삼각 항등식 sin30° = 2 sin15° cos15° = 1/2 → x·y = 4 sin15° cos15° = 1, 반지름 2). 허용 1e-7.
#[test]
fn golden_find_two_variable_system() {
    let v = solve("sol := find(x, y)", &["x := 2", "y := 0.5", "x^2 + y^2 == 4", "x*y == 1"]);
    let s = items(&v);
    close(s[0], 1.9318516525781366, 1e-7);
    close(s[1], 0.5176380902050415, 1e-7);
}

/// 단위 무차원화: 훅 법칙 F = k·x. k = 2 N/m, F = 10 N → x = 5 m (손 계산). 가정값 1 m 의 단위가 결과에 붙는다.
#[test]
fn golden_find_keeps_units() {
    let v = solve("find(x)", &["k2 := 2 N/m", "F := 10 N", "x := 1 m", "k2 * x == F"]);
    let Value::Quantity { v, meta, .. } = &v else { panic!("{v:?}") };
    close(*v, 5.0, 1e-6);
    assert_eq!(meta.dim, pad_units::Dim::base(pad_units::Axis::Length));
}

/// SI 로 아주 작은 값(밀리미터): x² = 4 mm² → 2 mm = 0.002 m. 변수를 가정값 크기로 나누지 않으면 5점 차분 걸음(7e-4)이 해보다 커서 흔들린다.
#[test]
fn regression_find_millimetre_scale_converges() {
    let v = solve("find(x)", &["x := 1 mm", "x^2 == 4 mm^2"]);
    close(num(&v), 0.002, 1e-10);
}

/// 목적함수·변수 무차원화: (x−2 µm)² 의 SI 값은 1e-12 쯤이라 기울기 허용치 1e-8 을 그대로 쓰면 처음 점에서 이미 끝난 것으로 본다. 해 2 µm = 2e-6 m (허용 1e-12 m = 해의 5e-7 배).
#[test]
fn regression_minimize_micrometre_scale_is_nondimensionalised() {
    let v = solve("minimize((x - 2 um)^2, x)", &["x := 1 um"]);
    close(num(&v), 2e-6, 1e-12);
}

/// Rosenbrock (1960) 함수의 최솟값 (1,1) — 공개 표준 시험 함수(Wikipedia "Rosenbrock function"). 허용 1e-4: L-BFGS 기울기 허용치 1e-8 에서 이 골짜기의 위치 오차 수준.
#[test]
fn golden_minimize_rosenbrock() {
    let v = solve("minimize(f, x, y)", &["f(a, b) := (1 - a)^2 + 100 (b - a^2)^2", "x := -1.2", "y := 1"]);
    let s = items(&v);
    close(s[0], 1.0, 1e-4);
    close(s[1], 1.0, 1e-4);
}

/// 등식 제약 최소화(라그랑주 승수): min x²+y² s.t. x+y = 1 → (1/2, 1/2). 허용 1e-6(SLSQP xtol 1e-8).
#[test]
fn golden_minimize_equality_constraint() {
    let v = solve("minimize(x^2 + y^2, x, y)", &["x := 2", "y := 0", "x + y == 1"]);
    let s = items(&v);
    close(s[0], 0.5, 1e-6);
    close(s[1], 0.5, 1e-6);
}

/// 산술-기하 평균: max x·y s.t. x+y = 10 → (5, 5). maximize 부호 확인.
#[test]
fn golden_maximize_equality_constraint() {
    let v = solve("maximize(x*y, x, y)", &["x := 8", "y := 1", "x + y == 10"]);
    let s = items(&v);
    close(s[0], 5.0, 1e-6);
    close(s[1], 5.0, 1e-6);
}

/// Nocedal & Wright, Numerical Optimization 2판 예제 16.4: min (x₁−1)²+(x₂−2.5)² s.t. x₁−2x₂+2 ≥ 0, −x₁−2x₂+6 ≥ 0, −x₁+2x₂+2 ≥ 0, x ≥ 0
/// → x* = (1.4, 1.7) (활성 제약 첫째, 승수 0.8). 부등식 제약과 가정값 (2, 0) 에서 시작. 허용 1e-5.
#[test]
fn golden_minimize_inequality_constraints() {
    let v = solve(
        "minimize((x - 1)^2 + (y - 2.5)^2, x, y)",
        &["x := 2", "y := 0", "x - 2 y + 2 >= 0", "-x - 2 y + 6 >= 0", "-x + 2 y + 2 >= 0", "x >= 0", "y >= 0"],
    );
    let s = items(&v);
    close(s[0], 1.4, 1e-5);
    close(s[1], 1.7, 1e-5);
}

/// minerr: 모순 연립 x=1, x=3 의 최소제곱해는 평균 2 (수학). 값은 부분 표지 없이 완전하거나 있어도 값은 2.
#[test]
fn golden_minerr_least_squares() {
    let v = solve("minerr(x)", &["x := 0", "x == 1", "x == 3"]);
    close(num(&v), 2.0, 1e-5);
}

/// odesolve 1계: y′ = −y, y(0)=1 → y(1) = e⁻¹ = 0.36787944117144233. 허용 1e-7: DoPri5 rtol 1e-8 의 누적 상한.
#[test]
fn golden_odesolve_exponential_decay() {
    let v = solve("odesolve(t, 1)", &["y′(t) == -y(t)", "y(0) == 1"]);
    let Value::Record { fields, .. } = &v else { panic!("{v:?}") };
    assert_eq!(fields.keys().collect::<Vec<_>>(), ["t", "y"]);
    let (t, y) = (items(&fields["t"]), items(&fields["y"]));
    assert_eq!(t.len(), DEFAULT_ODE_POINTS + 1);
    close(t[0], 0.0, 0.0);
    close(t[t.len() - 1], 1.0, 1e-12);
    close(y[0], 1.0, 0.0);
    close(y[y.len() - 1], (-1.0_f64).exp(), 1e-7);
}

/// odesolve 2계: 조화 진동자 y″ = −y, y(0)=0, y′(0)=1 → y = sin t, y(1) = 0.8414709848078965. 점 수 인수 사용.
#[test]
fn golden_odesolve_second_order() {
    let v = solve("odesolve(t, 1, 10)", &["y′′(t) == -y(t)", "y(0) == 0", "y′(0) == 1"]);
    let Value::Record { fields, .. } = &v else { panic!("{v:?}") };
    let y = items(&fields["y"]);
    assert_eq!(y.len(), 11);
    close(y[10], 1.0_f64.sin(), 1e-7);
    close(y[5], 0.5_f64.sin(), 1e-7);
}

/// 연립(함수 둘): x′ = y, y′ = −x, x(0)=1, y(0)=0 → x = cos t, y = −sin t. x(1) = 0.5403023058681398.
#[test]
fn golden_odesolve_system_of_two_functions() {
    let v = solve("odesolve(t, 1, 4)", &["x′(t) == yy(t)", "yy′(t) == -x(t)", "x(0) == 1", "yy(0) == 0"]);
    let Value::Record { fields, .. } = &v else { panic!("{v:?}") };
    close(*items(&fields["x"]).last().unwrap(), 1.0_f64.cos(), 1e-7);
    close(*items(&fields["yy"]).last().unwrap(), -1.0_f64.sin(), 1e-7);
}

/// 단위가 붙은 ODE: y′ = −r·y, r = 0.5 1/s, y(0)=10 m, t_f = 4 s → y = 10 e⁻² m = 1.353352832366127 m. t 열은 s, y 열은 m 단위.
#[test]
fn golden_odesolve_with_units() {
    let v = solve("odesolve(t, 4 s, 8)", &["r := 0.5 / s", "y′(t) == -r * y(t)", "y(0 s) == 10 m"]);
    let Value::Record { fields, .. } = &v else { panic!("{v:?}") };
    let Value::Matrix { meta, .. } = &fields["y"] else { panic!() };
    assert_eq!(meta.dim, pad_units::Dim::base(pad_units::Axis::Length));
    close(*items(&fields["y"]).last().unwrap(), 10.0 * (-2.0_f64).exp(), 1e-6);
    let Value::Matrix { meta, .. } = &fields["t"] else { panic!() };
    assert_eq!(meta.dim, pad_units::Dim::base(pad_units::Axis::Time));
}

// ---------------------------------------------------------------- 구역·변수

/// 바깥 환경의 이름(`k`=3)과 구역 안 함수·위 줄의 정의를 읽는다.
#[test]
fn regression_block_reads_outer_names_and_local_functions() {
    let v = solve("find(x)", &["g(a) := a * k", "x := 1", "g(x) == 12"]);
    close(num(&v), 4.0, 1e-7);
}

/// 벡터 변수: 가정값 [1; 1] 에서 x₀²+x₁² = 4, x₀x₁ = 1 (위 골든과 같은 해), 인덱스 원점 0.
#[test]
fn regression_vector_variable() {
    let v = solve("find(v)", &["v := [2; 0.5]", "v[0]^2 + v[1]^2 == 4", "v[0] * v[1] == 1"]);
    let s = items(&v);
    close(s[0], 1.9318516525781366, 1e-7);
    close(s[1], 0.5176380902050415, 1e-7);
}

/// 가정값이 둘 이상이고 단위가 다르면 배열로 돌려준다.
#[test]
fn regression_mixed_unit_variables_give_array() {
    let v = solve("find(x, t)", &["x := 1 m", "t := 1 s", "x == 3 m", "t == 2 s"]);
    let Value::Array { rows, cols, items } = &v else { panic!("{v:?}") };
    assert_eq!((*rows, *cols), (2, 1));
    close(num(&items[0]), 3.0, 1e-7);
    close(num(&items[1]), 2.0, 1e-7);
}

/// `and` 로 이은 관계식은 낱개 제약. 부등식만 있는 find 는 만족하는 점을 찾는다(처음부터 만족하면 그 자리).
#[test]
fn regression_and_splits_and_inequality_only_find() {
    let v = solve("find(x)", &["x := 5", "x > 1 and x < 3"]);
    let x = num(&v);
    assert!((1.0 - 1e-6..=3.0 + 1e-6).contains(&x), "{x}");
    close(num(&solve("find(x)", &["x := 2", "x > 1", "x < 3"])), 2.0, 0.0);
}

// ---------------------------------------------------------------- 매개변수화

/// 매개변수화: `F(a) := find(x)` 는 함수 값이고, 부르면 구역을 다시 푼다 — √a. 인수 단위가 맞지 않으면 오류.
#[test]
fn golden_parametrized_block_is_a_function() {
    let s = spec("F(a) := find(x)");
    let l = lines(&["x := 1", "x^2 == a"]);
    let value = evaluate_solve(&s, &l, &plain(), &UnitTable::builtin()).value;
    assert_eq!(value, Value::Function(Function::Builtin(format!("{HOST_PREFIX}F"))));
    let env = Env { cancel_after: None, polls: Cell::new(0), fun: Some((s.clone(), l.clone())) };
    for (a, root) in [(9.0, 3.0), (2.0, std::f64::consts::SQRT_2), (100.0, 10.0)] {
        close(num(&call(&s, &l, &[Value::number(a)], &env, &UnitTable::builtin())), root, 1e-6);
    }
    assert_eq!(code(&call(&s, &l, &[], &env, &UnitTable::builtin())), "arity_error");
    assert_eq!(code(&call(&spec("find(x)"), &l, &[], &env, &UnitTable::builtin())), "type_error");
}

/// 블록이 자기 자신을 부르면(제약 안 재귀) 무한히 가지 않고 `call_depth` 오류로 끝난다.
#[test]
fn edge_parametrized_block_recursion_is_bounded() {
    let s = spec("F(a) := find(x)");
    let l = lines(&["x := 1", "x == F(x)"]);
    let env = Env { cancel_after: None, polls: Cell::new(0), fun: Some((s.clone(), l.clone())) };
    let v = call(&s, &l, &[Value::number(1.0)], &env, &UnitTable::builtin());
    assert_eq!(code(&v), "call_depth");
    // 깊이 계수는 풀려 나와 다음 호출은 정상.
    assert_eq!(code(&call(&s, &l, &[Value::number(1.0)], &env, &UnitTable::builtin())), "call_depth");
}

// ---------------------------------------------------------------- edge

/// 미수렴은 값이 아니라 오류: x² = −1 은 실수 해가 없다.
#[test]
fn edge_find_without_real_solution_is_no_convergence() {
    assert_eq!(code(&solve("find(x)", &["x := 1", "x^2 == -1"])), "no_convergence");
}

/// 제약 모순: x=1 이면서 x=2. find 는 오류, minimize 도 오류, minerr 는 부분 값(최소제곱 1.5).
#[test]
fn edge_conflicting_constraints() {
    assert_eq!(code(&solve("find(x)", &["x := 0", "x == 1", "x == 2"])), "no_convergence");
    assert_eq!(code(&solve("minimize(x^2, x)", &["x := 0", "x >= 2", "x <= 1"])), "no_convergence");
    assert_eq!(code(&solve("minimize(x^2, x)", &["x := 0", "x == 1", "x == 2"])), "no_convergence");
    let v = solve("minerr(x)", &["x := 0", "x == 1", "x == 2"]);
    close(num(&v), 1.5, 1e-5);
}

/// minerr 가 수렴 못 하면 값은 오류가 아니라 부분(Partial) 표지 — 하류 산술에 들어가면 막힌다. 반복 상한 1 로 강제.
#[test]
fn edge_minerr_partial_when_not_converged() {
    let opt = Options { max_iter: 1, ..Options::default() };
    let r = evaluate_solve_with(&spec("minerr(x, y)"), &lines(&["x := -3", "y := 7", "exp(x) + y^2 == 40", "x*y^3 == 5"]), &plain(), &UnitTable::builtin(), &opt);
    assert_eq!(r.value.validity(), Validity::Partial, "{:?}", r.value);
}

/// 단위 차원이 틀린 제약은 풀이기 전에 단위 오류로 멈춘다(미수렴으로 보이지 않게).
#[test]
fn edge_dimension_mismatch_is_reported_before_solving() {
    assert_eq!(code(&solve("find(x)", &["x := 1", "x == 1 m"])), "unit_mismatch");
    assert_eq!(code(&solve("find(x)", &["x := 1 m", "x == 1 s"])), "unit_mismatch");
    assert_eq!(code(&solve("minimize(x, x)", &["x := 1 m", "x >= 1 s"])), "unit_mismatch");
}

/// 빈 블록·가정값 없음·잘못된 변수.
#[test]
fn edge_empty_block_and_bad_variables() {
    assert_eq!(code(&solve("find(x)", &["x := 1"])), "empty_block");
    assert_eq!(code(&solve("find(x)", &[])), "undefined_name");
    assert_eq!(code(&solve("odesolve(t, 1)", &[])), "empty_block");
    assert_eq!(code(&solve("find(x)", &["x == 1"])), "undefined_name");
    assert_eq!(code(&solve("find(x)", &["x := \"a\"", "x == 1"])), "type_error");
    assert_eq!(code(&solve("find()", &["x := 1", "x == 1"])), "arity_error");
    assert_eq!(code(&solve("find(x, x)", &["x := 1", "x == 1"])), "invalid_function");
    assert_eq!(code(&solve("find(2)", &["x := 1", "x == 1"])), "type_error");
    // 가정값이 복소수면 거절.
    assert_eq!(code(&solve("find(x)", &["x := 1 + 2i", "x == 1"])), "type_error");
}

/// 목적함수 하나뿐인 minimize 는 제약이 없어도 된다(빈 블록 아님), 목적함수가 스칼라가 아니면 오류.
#[test]
fn edge_minimize_unconstrained_and_non_scalar_objective() {
    close(num(&solve("minimize((x - 3)^2, x)", &["x := 0"])), 3.0, 1e-5);
    assert_eq!(code(&solve("minimize([x; x], x)", &["x := 0"])), "type_error");
    assert_eq!(code(&solve("minimize(x, x)", &["x := 0", "1 +"])), "parse_error");
}

/// 줄·결과 식 문법 오류, 관계식이 아닌 줄, 모르는 풀이 함수.
#[test]
fn edge_bad_lines_and_results() {
    assert_eq!(code(&solve("find(x)", &["x := 1", "x + 1"])), "parse_error");
    assert_eq!(code(&solve("find(x", &["x := 1", "x == 1"])), "parse_error");
    assert_eq!(code(&solve("x := 5", &["x := 1"])), "unsupported");
    assert_eq!(code(&solve("solve(x)", &["x := 1", "x == 1"])), "unsupported");
    let none = RawSpec::default();
    assert_eq!(code(&evaluate_solve(&none, &[], &plain(), &UnitTable::builtin()).value), "unsupported");
    // 빈 줄은 건너뛴다.
    close(num(&solve("find(x)", &["", "x := 1", "  ", "x^2 == 2"])), std::f64::consts::SQRT_2, 1e-7);
}

/// ODE 구역 오류: 처음 조건 빠짐·중복, 단위 틀림, 부등식, 없는 함수.
#[test]
fn edge_odesolve_bad_blocks() {
    let ode = |l: &[&str]| code(&solve("odesolve(t, 1)", l)).to_owned();
    assert_eq!(ode(&["y′(t) == -y(t)"]), "domain_error");
    assert_eq!(ode(&["y′′(t) == -y(t)", "y(0) == 1"]), "domain_error");
    assert_eq!(ode(&["y′(t) == -y(t)", "y(0) == 1", "y(0) == 2"]), "domain_error");
    assert_eq!(ode(&["y′(t) == -y(t)", "y(0) == 1", "z(0) == 2"]), "domain_error");
    assert_eq!(ode(&["y′(t) == -y(t)", "y(0) == 1", "y′(0) == 2"]), "domain_error");
    assert_eq!(ode(&["y′(t) == -y(t)", "y(0) < 1"]), "type_error");
    assert_eq!(ode(&["y′(t) == -y(t)", "y(1) == 1", "w′(t) == 1", "w(0) == 1"]), "domain_error");
    // 우변 단위: y(m) 의 시간 미분은 m/s — 우변이 m 이면 틀림. 처음 조건 단위도 확인.
    assert_eq!(code(&solve("odesolve(t, 1 s)", &["y′(t) == y(t)", "y(0) == 1 m"])), "unit_mismatch");
    assert_eq!(code(&solve("odesolve(t, 1 s)", &["y′(t) == 1 m/s", "y(0 m) == 1 m"])), "unit_mismatch");
    assert_eq!(code(&solve("odesolve(t, 1 s)", &["y′′(t) == 1 m/s^2", "y(0 s) == 1 m", "y′(0 s) == 1 m"])), "unit_mismatch");
    // 우변이 미정의 이름을 읽으면 그 오류가 나온다.
    assert_eq!(code(&solve("odesolve(t, 1)", &["y′(t) == -zz", "y(0) == 1"])), "undefined_name");
    assert_eq!(code(&solve("odesolve(t)", &["y′(t) == 1", "y(0) == 1"])), "arity_error");
    assert_eq!(code(&solve("odesolve(t, 1, 0)", &["y′(t) == 1", "y(0) == 1"])), "domain_error");
    assert_eq!(code(&solve("odesolve(t, 1, 2.5)", &["y′(t) == 1", "y(0) == 1"])), "domain_error");
}

/// ODE 가 폭발하는 경우(y′ = y², y(0)=1, t=2 에서 무한대)는 오류.
#[test]
fn edge_odesolve_blow_up_is_error() {
    assert!(solve("odesolve(t, 2)", &["y′(t) == y(t)^2", "y(0) == 1"]).is_error());
}

/// 취소: 풀이 도중 취소 토큰이 서면 `cancelled` 오류(find·minimize·odesolve 모두).
#[test]
fn edge_cancel_stops_every_solver() {
    let run = |source: &str, l: &[&str], after: usize| {
        let env = Env { cancel_after: Some(after), polls: Cell::new(0), fun: None };
        evaluate_solve(&spec(source), &lines(l), &env, &UnitTable::builtin()).value
    };
    assert_eq!(code(&run("find(x)", &["x := 1", "x^2 == 2"], 0)), "cancelled");
    // 풀이기 안에서 서는 취소 — 평가 몇 번 뒤.
    assert_eq!(code(&run("find(x, y)", &["x := 2", "y := 0.5", "x^2 + y^2 == 4", "x*y == 1"], 6)), "cancelled");
    assert_eq!(code(&run("minimize(f, x, y)", &["f(a, b) := (1 - a)^2 + 100 (b - a^2)^2", "x := -1.2", "y := 1"], 10)), "cancelled");
    assert_eq!(code(&run("minimize(x^2 + y^2, x, y)", &["x := 2", "y := 0", "x + y == 1"], 10)), "cancelled");
    assert_eq!(code(&run("odesolve(t, 1)", &["y′(t) == -y(t)", "y(0) == 1"], 5)), "cancelled");
}

/// 풀이 중 평가 오류(음수의 제곱근 등)는 풀이기가 끝내 못 풀 때 원인으로 보인다.
#[test]
fn regression_evaluation_error_is_the_reason_when_unsolved() {
    let v = solve("find(x)", &["x := 1", "undefined_thing(x) == 2"]);
    assert!(v.is_error());
    assert_ne!(code(&v), "no_convergence");
}

/// 강성 odesolve: y′ = −k (y − cos t), y(0)=0, k=1e6. 해석해 y = k (k cos t + sin t)/(k²+1) − k²/(k²+1) e^(−k t)
/// (선형 1계 상수계수의 특수해 + 동차해, 처음 조건으로 C = −k²/(k²+1)). DoPri5 는 안정 한계(h·k ≲ 3.3)로 스텝이 못 늘어 끝내 못 풀고(아래에서 직접 확인) Radau5 로 푼다.
/// 허용 1e-5: Radau5 rtol 1e-8 의 누적(식 함수 `Radau` 시험 1e-5 와 같은 기준).
#[test]
fn golden_odesolve_stiff_falls_back_to_radau() {
    const K: f64 = 1.0e6;
    let exact = |t: f64| K * (K * t.cos() + t.sin()) / (K * K + 1.0) - K * K / (K * K + 1.0) * (-K * t).exp();
    let d = |t: f64, y: &[f64]| Ok(vec![-K * (y[0] - t.cos())]);
    assert!(pad_num::ode::rkadapt(&[0.0], 0.0, 1.0, 10, &d, pad_num::ode::OdeTol::default(), pad_num::Cancel::NONE).is_err(), "DoPri5 가 풀면 이 시험이 Radau 길을 안 탄다");
    let v = solve("odesolve(t, 1, 10)", &["y′(t) == -1000000 (y(t) - cos(t))", "y(0) == 0"]);
    let Value::Record { fields, .. } = &v else { panic!("{v:?}") };
    let (t, y) = (items(&fields["t"]), items(&fields["y"]));
    assert_eq!(t.len(), 11);
    for (ti, yi) in t.iter().zip(&y) {
        close(*yi, exact(*ti), 1e-5);
    }
}

/// 비강성은 DoPri5 결과 그대로(Radau 로 안 넘어감): 같은 인수로 pad-num `rkadapt` 를 직접 부른 값과 비트까지 같다.
#[test]
fn regression_odesolve_non_stiff_is_unchanged() {
    let v = solve("odesolve(t, 1, 10)", &["y′(t) == -y(t)", "y(0) == 1"]);
    let Value::Record { fields, .. } = &v else { panic!("{v:?}") };
    let y = items(&fields["y"]);
    let table = pad_num::ode::rkadapt(&[1.0], 0.0, 1.0, 10, &|_, y: &[f64]| Ok(vec![-y[0]]), pad_num::ode::OdeTol::default(), pad_num::Cancel::NONE).unwrap();
    assert_eq!(y, (0..=10).map(|r| table[(r, 1)]).collect::<Vec<_>>());
}

/// Radau 구간에서 선 취소(계속 참)는 `cancelled` 로 끝난다 — 토큰이든 우변 평가기의 오류든 어느 길이어도 좋다(토큰만 가리는 시험은 `edge_cancel_token_reaches_radau_solver`).
/// 끝까지 도는 취소 확인 횟수를 센 뒤 끝 가까이(= Radau 구간)에서 취소를 세운다.
#[test]
fn edge_cancel_stops_radau_branch() {
    let l = lines(&["y′(t) == -1000000 (y(t) - cos(t))", "y(0) == 0"]);
    let run = |after: Option<usize>| {
        let env = Env { cancel_after: after, polls: Cell::new(0), fun: None };
        let v = evaluate_solve(&spec("odesolve(t, 1, 10)"), &l, &env, &UnitTable::builtin()).value;
        (v, env.polls.get())
    };
    let (done, polls) = run(None);
    assert!(!done.is_error());
    let (v, _) = run(Some(polls - 5));
    assert_eq!(code(&v), "cancelled");
}

/// 극을 넘는 해: y′ = 1 + y², y(0)=0 의 해 tan t 는 t=π/2 에서 발산한다. 구간이 극을 넘으면 Radau5 로 넘어가도 값이 아니라 오류여야 한다(확인 필요 R2 — 기준에서도 오류).
/// 둘 다 못 풀었으므로 글은 odesolve 에 맞는다: find 용 안내(가정값·제약)는 없고 DoPri5·Radau5 원인이 함께 있다.
#[test]
fn edge_odesolve_pole_is_error() {
    let v = solve("odesolve(t, 2, 10)", &["y′(t) == 1 + y(t)^2", "y(0) == 0"]);
    let Value::Error { code, msg, .. } = &v else { panic!("극을 넘어 값을 냄: {v:?}") };
    assert_eq!(code, "no_convergence");
    assert!(!msg.contains("가정값"), "find 용 안내가 붙음: {msg}");
    assert!(msg.contains("DoPri5") && msg.contains("Radau5"), "{msg}");
}

/// 취소 확인이 단 한 번만 참인 환경(`at` 번째 확인). 우변 평가기(`Work::tick`)가 연이어 확인해도 두 번째부터 거짓이라,
/// 취소가 풀이기로 가는 길은 slope 가 세운 토큰뿐이다 — 토큰이 풀이기에 안 이어지면 풀이가 값으로 끝난다.
struct Pulse {
    at: usize,
    polls: Cell<usize>,
}

impl Environment for Pulse {
    fn lookup(&self, _: &Name) -> Option<Value> {
        None
    }

    fn cancelled(&self) -> bool {
        self.polls.set(self.polls.get() + 1);
        self.polls.get() == self.at
    }
}

/// Radau5 풀이기 자체가 토큰으로 멈춘다: 강성 풀이의 끝 구간(= Radau5)에서 확인이 한 번만 참이어도 `cancelled` 로 끝난다.
/// 연속 두 확인 중 slope 의 것이 반드시 끼도록 여러 자리에서 세운다 — `ode::radau` 의 토큰을 `Cancel::NONE` 으로 바꾸면 이 시험이 실패한다.
#[test]
fn edge_cancel_token_reaches_radau_solver() {
    let l = lines(&["y′(t) == -1000000 (y(t) - cos(t))", "y(0) == 0"]);
    let run = |at: usize| {
        let env = Pulse { at, polls: Cell::new(0) };
        let v = evaluate_solve(&spec("odesolve(t, 1, 10)"), &l, &env, &UnitTable::builtin()).value;
        (v, env.polls.get())
    };
    let (done, polls) = run(usize::MAX);
    assert!(!done.is_error());
    for back in 10..14 {
        let (v, _) = run(polls - back);
        assert_eq!(code(&v), "cancelled", "끝에서 {back}번째 확인");
    }
}

/// 점 수 1e6 × 상태 16 개 = (1e6+1)×17 > 원소 수 상한: 풀기 전에 `resource_limit`(식 함수 `rkadapt` 와 같은 기준).
#[test]
fn edge_odesolve_table_size_is_limited_before_solving() {
    let mut l = vec![format!("y{}(t) == 0", "′".repeat(16)), "y(0) == 0".to_owned()];
    l.extend((1..16).map(|k| format!("y{}(0) == 0", "′".repeat(k))));
    let l: Vec<&str> = l.iter().map(String::as_str).collect();
    let v = solve("odesolve(t, 1, 1000000)", &l);
    assert_eq!(code(&v), "resource_limit");
}
