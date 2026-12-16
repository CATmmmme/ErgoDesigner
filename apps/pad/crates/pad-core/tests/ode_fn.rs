// ODE·1D PDE 함수(rkfixed·rkadapt·Radau·Adams·Bulstoer·sbval·bvalfit·pdesolve·numol)를 식에서 부르는 길. 기대값은 닫힌 해이고 허용오차 근거는 시험마다 한 줄.
use pad_core::{Environment, Function, UserFunction, Validity, Value, evaluate};
use pad_parse::{Kind, Name, Source, Stmt, Target};
use pad_units::UnitTable;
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
    /// `cancelled()` 호출이 이 횟수에 이르면 패닉(사용자 함수 안에서 난 패닉 흉내) — 호출 횟수는 첫 칸이 센다.
    panic_after: Option<(AtomicUsize, usize)>,
}

impl Environment for Env {
    fn lookup(&self, name: &Name) -> Option<Value> {
        self.values.get(&name.to_string()).cloned()
    }
    fn function(&self, name: &Name) -> Option<Arc<UserFunction>> {
        self.functions.get(&name.to_string()).cloned()
    }
    fn cancelled(&self) -> bool {
        if let Some((n, limit)) = &self.panic_after
            && n.fetch_add(1, Ordering::Relaxed) >= *limit
        {
            panic!("시험용 패닉");
        }
        self.cancel_after.as_ref().is_some_and(|(n, limit)| n.fetch_add(1, Ordering::Relaxed) >= *limit)
    }
}

fn run_in(text: &str, env: &Env) -> Result<Value, Box<dyn Error>> {
    Ok(evaluate(&pad_parse::parse(text, Kind::Fragment)?, env, &UnitTable::builtin()).value)
}

fn define(env: &mut Env, defs: &[&str]) -> TestResult {
    for text in defs {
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
    }
    Ok(())
}

fn code(v: &Value) -> &str {
    match v {
        Value::Error { code, .. } => code,
        _ => "",
    }
}

fn entries(v: &Value) -> Result<(usize, usize, Vec<f64>), Box<dyn Error>> {
    match v {
        Value::Matrix { rows, cols, data, .. } => Ok((*rows, *cols, data.iter().map(|z| z.re).collect())),
        other => Err(format!("행렬 아님: {other:?}").into()),
    }
}

/// 조화 진동자 y'' = -y 를 연립 1계로: y = [y, y'].
fn env() -> Result<Env, Box<dyn Error>> {
    let mut e = Env::default();
    define(
        &mut e,
        &[
            "osc(x, y) := [y[1]; -y[0]]",
            "grow(x, y) := [y[0]]",
            "decay(x, y) := [-50*y[0]]",
            "load(x1, v) := [0; v[0]]",
            "load2(x2, v) := [1; v[0]]",
            "miss(x2, y) := [y[0] - 1]",
            "same(xf, y) := y",
            "heat(x, t, u, ux, uxx) := uxx",
            "heat2(x, t, u, ux, uxx) := [uxx[0]; 2*uxx[1]]",
            "sin0(x) := sin(x)",
            "cos0(x) := cos(x)",
            "init2(x) := [sin(x); sin(x)]",
            "zero(t) := 0",
            "zero2(t) := [0; 0]",
        ],
    )?;
    Ok(e)
}

/// 표 끝 행 한 줄(마지막 행 전체).
fn last_row(v: &Value) -> Result<Vec<f64>, Box<dyn Error>> {
    let (rows, cols, d) = entries(v)?;
    Ok(d[(rows - 1) * cols..].to_vec())
}

fn near(got: f64, want: f64, tol: f64, what: &str) {
    assert!((got - want).abs() <= tol, "{what}: {got} vs {want} (허용 {tol})");
}

#[test]
fn golden_rkfixed_exponential_growth() -> TestResult {
    // y' = y, y(0)=1 → e. RK4 전역 오차 O(h^4): h=1/20 에서 ≈ 1.3e-7 이므로 1e-6 안.
    let r = last_row(&run_in("rkfixed([1], 0, 1, 20, grow)", &env()?)?)?;
    near(r[0], 1.0, 0.0, "x 열");
    near(r[1], std::f64::consts::E, 1e-6, "y(1)");
    Ok(())
}

#[test]
fn golden_adaptive_and_multistep_solve_oscillator() -> TestResult {
    // y'' = -y, y(0)=0, y'(0)=1 → y = sin x, y' = cos x. 기본 rtol 1e-8·atol 1e-10 의 전역 오차는 보통 그 몇 배라 1e-6 안.
    // Radau5 는 russell_ode params.rs calc_tolerances(radau5.f 409 줄)가 rtol 을 0.1·rtol^(2/3) 로 낮춰 받아(1e-8 → 2.2e-7) 실측 전역 오차 1.1e-6 이라 1e-5 로 둔다.
    let e = env()?;
    for (name, tol) in [("rkadapt", 1e-6), ("Adams", 1e-6), ("Bulstoer", 1e-6), ("Radau", 1e-5)] {
        let t = run_in(&format!("{name}([0; 1], 0, 1, 4, osc)"), &e)?;
        let (rows, cols, _) = entries(&t)?;
        assert_eq!((rows, cols), (5, 3), "{name} 표 모양");
        let r = last_row(&t)?;
        near(r[1], 1f64.sin(), tol, &format!("{name} y"));
        near(r[2], 1f64.cos(), tol, &format!("{name} y'"));
    }
    Ok(())
}

#[test]
fn golden_radau_stiff_decay() -> TestResult {
    // y' = -50 y → e^{-5} = 6.7379e-3 (x=0.1). 한 스텝 오차는 허용 오차 1e-8 수준이라 절대 1e-7 안.
    let r = last_row(&run_in("Radau([1], 0, 0.1, 5, decay)", &env()?)?)?;
    near(r[1], (-5f64).exp(), 1e-7, "y(0.1)");
    Ok(())
}

#[test]
fn golden_shooting_finds_missing_initial_slope() -> TestResult {
    // y'' = -y, y(0)=0, y(π/2)=1 → y = sin x 이므로 y'(0) = 1. score 잔차 기준 1e-8 → 기울기 오차도 그 정도라 1e-6 안.
    let v = run_in("sbval([0.5], 0, pi_2, osc, load, miss)", &{
        let mut e = env()?;
        define(&mut e, &["pi_2 := π/2"])?;
        e
    })?;
    near(entries(&v)?.2[0], 1.0, 1e-6, "sbval");
    // bvalfit: 같은 문제, 중간점 π/4 에서 맞춤. x1 쪽 y'(0)=1, x2 쪽 y'(π/2)=cos(π/2)=0.
    let mut e = env()?;
    define(&mut e, &["pi_2 := π/2", "pi_4 := π/4"])?;
    let v = run_in("bvalfit([0.5], [0.5], 0, pi_2, pi_4, osc, load, load2, same)", &e)?;
    near(entries(&v)?.2[0], 1.0, 1e-6, "bvalfit");
    Ok(())
}

#[test]
fn golden_heat_equation_decays_as_exp_minus_t() -> TestResult {
    // u_t = u_xx, u(x,0)=sin x, u(0,t)=u(π,t)=0 → u = e^{-t} sin x. 공간 2차 중앙 차분 오차 ≈ h²/12·t·|u| (h=π/50 이면 t=0.5 에서 ≈ 1e-4) → 5e-4 안.
    let mut e = env()?;
    define(&mut e, &["xe := [0, π]", "te := [0, 0.5]"])?;
    let u = run_in(r#"pdesolve(heat, sin0, "Dirichlet", zero, "dirichlet", zero, xe, te, 51, 3)"#, &e)?;
    let (rows, cols, d) = entries(&u)?;
    assert_eq!((rows, cols), (3, 51));
    near(d[25], 1.0, 1e-12, "t0 행은 초기값 sin(π/2)"); // x = 25·π/50 = π/2
    near(d[2 * 51 + 25], (-0.5f64).exp(), 5e-4, "u(π/2, 0.5)");
    Ok(())
}

#[test]
fn golden_neumann_ends_keep_cosine_mode() -> TestResult {
    // u(x,0)=cos x, u_x(0,t)=u_x(π,t)=0 → u = e^{-t} cos x. 같은 오차 크기 5e-4.
    let mut e = env()?;
    define(&mut e, &["xe := [0, π]", "te := [0, 0.5]"])?;
    let u = run_in(r#"pdesolve(heat, cos0, "Neumann", zero, "Neumann", zero, xe, te, 51, 2)"#, &e)?;
    let (_, cols, d) = entries(&u)?;
    near(d[cols], (-0.5f64).exp(), 5e-4, "u(0, 0.5)");
    near(d[2 * cols - 1], -(-0.5f64).exp(), 5e-4, "u(π, 0.5)");
    Ok(())
}

#[test]
fn golden_numol_two_decoupled_equations() -> TestResult {
    // u_t = u_xx, v_t = 2 v_xx, 둘 다 초기값 sin x → u = e^{-t} sin x, v = e^{-2t} sin x. 허용 오차는 위와 같은 5e-4. 결과는 [u | v] 옆으로 이어 붙임.
    let mut e = env()?;
    define(&mut e, &["xe := [0, π]", "te := [0, 0.5]"])?;
    let m = run_in(r#"numol(heat2, init2, "Dirichlet", zero2, "Dirichlet", zero2, xe, te, 51, 2)"#, &e)?;
    let (rows, cols, d) = entries(&m)?;
    assert_eq!((rows, cols), (2, 102));
    near(d[cols + 25], (-0.5f64).exp(), 5e-4, "u(π/2, 0.5)");
    near(d[cols + 51 + 25], (-1.0f64).exp(), 5e-4, "v(π/2, 0.5)");
    Ok(())
}

#[test]
fn regression_bad_arguments_give_named_errors() -> TestResult {
    let mut e = env()?;
    define(&mut e, &["xe := [0, π]", "te := [0, 0.5]", "bad(x, y) := [y[0]; y[0]]", "boom(x, y) := [ln(0)]", "len := 3 m"])?;
    let case = |text: &str, want: &str| -> TestResult {
        let got = run_in(text, &e)?;
        assert_eq!(code(&got), want, "{text} → {got:?}");
        Ok(())
    };
    // 인자 수
    case("rkfixed([1], 0, 1, 10)", "arity_error")?;
    case("numol(heat2, init2, \"Neumann\", zero2)", "arity_error")?;
    // 함수 값이 아님
    case("rkadapt([1], 0, 1, 10, 3)", "type_error")?;
    case("Radau([1], 0, 1, 10, 3)", "type_error")?;
    // 점 수·구간
    case("rkfixed([1], 0, 1, 0, grow)", "domain_error")?;
    case("Adams([1], 1, 1, 4, grow)", "domain_error")?;
    case("Bulstoer([1], 0, 1, 2.5, grow)", "domain_error")?;
    // 단위가 있는 인수
    case("rkfixed([1], 0, 1 m, 10, grow)", "unit_mismatch")?;
    // 우변이 길이가 다른 벡터 / 안에서 난 오류는 code 그대로
    case("rkfixed([1], 0, 1, 10, bad)", "domain_error")?;
    case("Radau([1], 0, 1, 10, boom)", "domain_error")?;
    // 경계값 문제의 미지수 개수와 맞지 않는 score
    case("sbval([0.5], 0, 1, osc, load, same)", "domain_error")?;
    case("bvalfit([0.5], [0.5], 0, 1, 2, osc, load, load2, same)", "domain_error")?; // xf 가 구간 밖
    // 1D PDE: 경계 종류·끝점·점 수
    case(r#"pdesolve(heat, sin0, "Robin", zero, "Neumann", zero, xe, te)"#, "domain_error")?;
    case(r#"pdesolve(heat, sin0, 1, zero, "Neumann", zero, xe, te)"#, "type_error")?;
    case(r#"pdesolve(heat, sin0, "Neumann", zero, "Neumann", zero, [0, 1, 2], te)"#, "domain_error")?;
    case(r#"pdesolve(heat, sin0, "Neumann", zero, "Neumann", zero, xe, te, 2)"#, "domain_error")?;
    // 경계 함수가 방정식 수와 다른 길이를 돌려줌
    case(r#"numol(heat2, init2, "Dirichlet", zero, "Dirichlet", zero2, xe, te, 11, 2)"#, "shape_error")?;
    Ok(())
}

#[test]
fn edge_cancel_stops_threaded_solver() -> TestResult {
    // 취소는 풀이기 스레드를 거쳐도 `cancelled` 로 끝나야 한다(스레드가 매달리지 않는다).
    let mut e = env()?;
    define(&mut e, &["xe := [0, π]", "te := [0, 0.5]"])?;
    e.cancel_after = Some((AtomicUsize::new(0), 200));
    let got = run_in(r#"pdesolve(heat, sin0, "Dirichlet", zero, "Dirichlet", zero, xe, te, 51, 3)"#, &e)?;
    assert_eq!(code(&got), "cancelled", "{got:?}");
    Ok(())
}

/// 긴 구간 진동자 — Radau 가 우변을 수천 번 부른다.
const LONG_RADAU: &str = "Radau([0; 1], 0, 1000, 4, osc)";

fn counted(limit: usize) -> Result<Env, Box<dyn Error>> {
    let mut e = env()?;
    e.cancel_after = Some((AtomicUsize::new(0), limit));
    Ok(e)
}

fn calls(e: &Env) -> usize {
    e.cancel_after.as_ref().map_or(0, |(n, _)| n.load(Ordering::Relaxed))
}

#[test]
fn edge_cancel_stops_radau_in_the_middle_of_the_solve() -> TestResult {
    // 취소 카운터를 새로 하고, 풀이기가 우변을 충분히 부른 뒤(풀이 도중) 취소되어도 풀이 스레드가 끝나 돌아와야 한다.
    let free = counted(usize::MAX)?;
    assert_eq!(code(&run_in(LONG_RADAU, &free)?), "", "취소 없이는 끝까지 풂");
    assert!(calls(&free) > 2000, "기준 호출 수가 너무 적어 중간 취소를 가릴 수 없음: {}", calls(&free));
    let e = counted(200)?;
    let got = run_in(LONG_RADAU, &e)?;
    assert_eq!(code(&got), "cancelled", "{got:?}");
    let used = calls(&e);
    assert!((200..300).contains(&used), "취소 뒤 풀이기가 곧 멈춰야 함: 우변 확인 {used}번");
    Ok(())
}

/// 패닉이 나도 풀이 스레드가 매달리지 않고 호출한 쪽으로 패닉이 올라와야 한다(제한 시간 안에 돌아오는지로 본다).
fn panics_promptly(text: &'static str, after: usize) -> TestResult {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let outcome = std::panic::catch_unwind(|| {
            let mut e = env().expect("환경");
            e.panic_after = Some((AtomicUsize::new(0), after));
            let _ = run_in(text, &e);
        });
        let _ = tx.send(outcome.is_err());
    });
    match rx.recv_timeout(std::time::Duration::from_secs(20)) {
        Ok(true) => Ok(()),
        Ok(false) => Err("패닉이 나지 않음 — 시험이 패닉을 못 넣음".into()),
        Err(_) => Err("교착: 사용자 함수 패닉 뒤 20초 안에 돌아오지 않음".into()),
    }
}

#[test]
fn regression_callback_panic_does_not_deadlock_the_solver_thread() -> TestResult {
    panics_promptly(LONG_RADAU, 100)?;
    panics_promptly(r#"pdesolve(heat, sin0, "Dirichlet", zero, "Dirichlet", zero, [0, 3], [0, 0.5], 51, 3)"#, 100)
}

#[test]
fn regression_size_check_counts_solver_internal_matrices() -> TestResult {
    // 출력 표는 작아도(40000 원소) Radau 내부 행렬이 xpts² 에 비례해 약 22 GB 를 잡는다 — 풀이를 띄우기 전에 거절해야 한다.
    // 취소 한도를 걸어 두어, 거절하지 않고 풀기 시작해도 시험이 끝나게 한다.
    let mut e = counted(2000)?;
    define(&mut e, &["xe := [0, π]", "te := [0, 0.5]"])?;
    let got = run_in(r#"pdesolve(heat, sin0, "Dirichlet", zero, "Dirichlet", zero, xe, te, 20000, 2)"#, &e)?;
    assert_eq!(code(&got), "resource_limit", "{got:?}");
    // 큰 초기 벡터를 받는 Radau 도 같다(5000² > 2^24).
    // 식 길이·토큰 상한(4096 자·512 개)이 있어 0 열벡터를 값으로 직접 넣는다.
    let mut e = counted(2000)?;
    for (name, n) in [("small", 100), ("big", 5000)] {
        let data = Arc::new(vec![num_complex::Complex64::default(); n]);
        e.values.insert(name.into(), Value::Matrix { rows: n, cols: 1, data, meta: pad_units::Meta::default(), validity: Validity::Complete });
    }
    let got = run_in("Radau(big, 0, 1, 2, grow)", &e)?;
    assert_eq!(code(&got), "resource_limit", "{got:?}");
    // 한계 안은 거절하지 않는다 — 크기 때문이 아닌 오류(우변 길이 불일치)로 끝난다.
    let got = run_in("Radau(small, 0, 1, 2, grow)", &e)?;
    assert_ne!(code(&got), "resource_limit", "{got:?}");
    Ok(())
}

#[test]
fn regression_shooting_recovers_from_a_failed_trial() -> TestResult {
    // score 가 ln(y[0]) 라 첫 Newton 시도(y[0] ≈ -13)에서 실수 변환 오류가 난다. 그 시도는 실패로 받아 보폭을 줄이면 해 [1;0] 에 닿는다.
    // y 는 상수(D=0)이고 load 가 v 를 그대로 초기값으로 주므로 score = [ln v0; v1] = 0 ⇒ v = [1; 0]. 잔차 기준 1e-8 → 1e-6 안.
    let mut e = env()?;
    define(&mut e, &["D0(x, y) := [0; 0]", "ld(x, v) := v", "sc(x, y) := [ln(y[0]); y[1]]"])?;
    let v = run_in("sbval([10; 1], 0, 1, D0, ld, sc)", &e)?;
    let d = entries(&v)?.2;
    near(d[0], 1.0, 1e-6, "v0");
    near(d[1], 0.0, 1e-6, "v1");
    // 끝내 못 맞추면 마지막 오류가 나온다(score 가 항상 오류).
    define(&mut e, &["bad(x, y) := [ln(0); y[1]]"])?;
    let got = run_in("sbval([10; 1], 0, 1, D0, ld, bad)", &e)?;
    assert_eq!(code(&got), "domain_error", "{got:?}");
    Ok(())
}
