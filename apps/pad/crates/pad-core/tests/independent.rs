//! 독립 시험: 구현을 돌려 나온 값이 아니라 문서의 정의식·표에서 손으로 낸 기대값만 쓴다.
//! 근거: crates/pad-parse/grammar.md §2.2·§4.1·§4.2·§5·§7·§7.1, docs/design-plan.md §1.3·§3.3·§3.5.
//! 환산 계수는 NIST SP 811 부록 B.8 정의값(in=0.0254 m, ft=0.3048 m, mi=1609.344 m,
//! lb=0.45359237 kg, lbf=4.4482216152605 N, kgf=9.80665 N, atm=101325 Pa, °F→K=(t+459.67)*5/9).
//! 허용오차: f64 몇 번 연산한 누적 오차(<1e-14)보다 크고, 틀린 상수·단위를 가릴 만큼(>1e-9 급 오차)은
//! 아닌 상대 1e-12(기대값 크기 1 미만이면 절대 1e-12)로 비교한다. 문서가 정하지 않은 곳은 `probe_*`에서
//! 값을 찍기만 하고 단언하지 않는다(`-- --nocapture`로 본다).
use num_complex::Complex64;
use pad_core::{Environment, Evaluation, Function, Range, UserFunction, Value, evaluate};
use pad_parse::{Kind, Name, Source, Stmt, Target};
use pad_units::{Affine, Dim, Meta, Period, Ratio, UnitTable};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    f64::consts::{FRAC_PI_2, FRAC_PI_3, FRAC_PI_4, FRAC_PI_6, PI, TAU},
    sync::Arc,
};

#[derive(Default)]
struct Env {
    values: BTreeMap<String, Value>,
    functions: BTreeMap<String, Arc<UserFunction>>,
    reads: RefCell<Vec<String>>,
}

impl Environment for Env {
    fn lookup(&self, name: &Name) -> Option<Value> {
        self.reads.borrow_mut().push(name.to_string());
        self.values.get(&name.to_string()).cloned()
    }
    fn function(&self, name: &Name) -> Option<Arc<UserFunction>> {
        self.functions.get(&name.to_string()).cloned()
    }
}

fn parse_error(msg: String) -> Value {
    Value::Error { code: "parse_failed".into(), msg, origin: None }
}

fn run_in(text: &str, env: &dyn Environment) -> Evaluation {
    match pad_parse::parse(text, Kind::Fragment) {
        Ok(src @ Source::Fragment(_)) => evaluate(&src, env, &UnitTable::builtin()),
        Ok(_) => parse_error(format!("식이 아님: {text}")).into(),
        Err(e) => parse_error(format!("{text}: {e}")).into(),
    }
}

fn stmt_in(text: &str, env: &dyn Environment) -> Evaluation {
    match pad_parse::parse(text, Kind::Statement) {
        Ok(src) => evaluate(&src, env, &UnitTable::builtin()),
        Err(e) => parse_error(format!("{text}: {e}")).into(),
    }
}

fn ev(text: &str) -> Value {
    run_in(text, &()).value
}

fn evx(text: &str, env: &Env) -> Value {
    run_in(text, env).value
}

fn define(env: &mut Env, text: &str) {
    let source = match pad_parse::parse(text, Kind::Statement) {
        Ok(s) => s,
        Err(e) => panic!("{text}: 파싱 실패 {e}"),
    };
    let value = evaluate(&source, env, &UnitTable::builtin()).value;
    assert!(!value.is_error(), "{text}: {value:?}");
    match (source, value) {
        (Source::Statement(Stmt::Def { target: Target::Name(n), .. }), v) => {
            env.values.insert(n.to_string(), v);
        }
        (
            Source::Statement(Stmt::Def { target: Target::Func(n, _), .. }),
            Value::Function(Function::User(f)),
        ) => {
            env.functions.insert(n.to_string(), f);
        }
        _ => panic!("{text}: 정의 문장이 아님"),
    }
}

fn env_with(defs: &[&str]) -> Env {
    let mut env = Env::default();
    for d in defs {
        define(&mut env, d);
    }
    env
}

fn dim8(e: [i32; 8]) -> Dim {
    Dim::from_integers(e)
}

fn dim_len(num: i32, den: i32) -> Dim {
    let mut e = [Ratio::new(0, 1); 8];
    e[0] = Ratio::new(num, den);
    Dim::new(e).unwrap_or_default()
}

fn near(actual: f64, expected: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= 1e-12 * expected.abs().max(1.0),
        "{what}: 실제 {actual} != 기대 {expected}"
    );
}

fn near_c(actual: Complex64, re: f64, im: f64, what: &str) {
    near(actual.re, re, &format!("{what} 실수부"));
    near(actual.im, im, &format!("{what} 허수부"));
}

fn qty(v: &Value) -> (f64, Meta) {
    match v {
        Value::Quantity { v, meta, .. } => (*v, meta.clone()),
        other => panic!("실수 값이 아님: {other:?}"),
    }
}

fn cx(v: &Value) -> Complex64 {
    match v {
        Value::Quantity { v, .. } => Complex64::new(*v, 0.0),
        Value::Complex { v, .. } => *v,
        Value::Matrix { rows: 1, cols: 1, data, .. } => data[0],
        other => panic!("스칼라 수치가 아님: {other:?}"),
    }
}

fn meta_of(v: &Value) -> Meta {
    match v {
        Value::Quantity { meta, .. } | Value::Complex { meta, .. } | Value::Matrix { meta, .. } => {
            meta.clone()
        }
        other => panic!("메타 없는 값: {other:?}"),
    }
}

/// 값 + 차원 확인.
fn expect_q(text: &str, value: f64, dim: Dim) {
    let v = ev(text);
    let (x, meta) = qty(&v);
    near(x, value, text);
    assert_eq!(meta.dim, dim, "{text}: 차원");
}

fn expect_err(text: &str) {
    let v = ev(text);
    assert!(
        matches!(&v, Value::Error { code, .. } if code != "parse_failed"),
        "{text}: 오류 값이어야 함, 실제 {v:?}"
    );
}

fn expect_err_in(text: &str, env: &Env) {
    let v = evx(text, env);
    assert!(
        matches!(&v, Value::Error { code, .. } if code != "parse_failed"),
        "{text}: 오류 값이어야 함, 실제 {v:?}"
    );
}

/// 목록 전체를 돌리고 실패를 모아 한 번에 알린다(첫 실패에서 멈추지 않는다).
fn soft(items: &[&str], f: impl Fn(&str)) {
    let mut fails = Vec::new();
    for t in items {
        if let Err(p) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(t))) {
            let msg = p
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| (*s).to_string()))
                .unwrap_or_default();
            fails.push(format!("[{t}] {msg}"));
        }
    }
    assert!(fails.is_empty(), "{} 건 실패:\n{}", fails.len(), fails.join("\n"));
}

/// (식, 기대 실수 값) 목록 전체를 검사하고 실패를 모아 알린다.
fn soft_val(items: &[(&str, f64)]) {
    let mut fails = Vec::new();
    for (t, v) in items {
        if let Err(p) = std::panic::catch_unwind(|| near(qty(&ev(t)).0, *v, t)) {
            let msg = p
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| (*s).to_string()))
                .unwrap_or_default();
            fails.push(format!("[{t}] {msg}"));
        }
    }
    assert!(fails.is_empty(), "{} 건 실패:\n{}", fails.len(), fails.join("\n"));
}

fn expect_ok_in(text: &str, env: &Env) -> Value {
    let v = evx(text, env);
    assert!(!v.is_error(), "{text}: 오류가 아니어야 함, 실제 {v:?}");
    v
}

/// 표시 수치와 단위 글자.
fn disp(text: &str) -> (f64, String) {
    let e = run_in(text, &());
    let Some(d) = e.display else { panic!("{text}: 표시 없음 {:?}", e.value) };
    (qty(&d.numeric).0, d.unit_text)
}

fn expect_disp(text: &str, value: f64) {
    near(disp(text).0, value, text);
}

fn mat(v: &Value, rows: usize, cols: usize, expect: &[(f64, f64)], what: &str) -> Meta {
    let (r, c, data, meta) = match v {
        Value::Matrix { rows, cols, data, meta, .. } => (*rows, *cols, data.as_ref().clone(), meta.clone()),
        Value::Quantity { v, meta, .. } => (1, 1, vec![Complex64::new(*v, 0.0)], meta.clone()),
        Value::Complex { v, meta, .. } => (1, 1, vec![*v], meta.clone()),
        other => panic!("{what}: 행렬이 아님 {other:?}"),
    };
    assert_eq!((r, c), (rows, cols), "{what}: 크기");
    for (k, (a, e)) in data.iter().zip(expect).enumerate() {
        near_c(*a, e.0, e.1, &format!("{what}[{k}]"));
    }
    meta
}

fn re(xs: &[f64]) -> Vec<(f64, f64)> {
    xs.iter().map(|x| (*x, 0.0)).collect()
}

fn big_stack(f: impl FnOnce() + Send + 'static) {
    let handle = std::thread::Builder::new().stack_size(64 * 1024 * 1024).spawn(f);
    match handle {
        Ok(h) => {
            if let Err(p) = h.join() {
                std::panic::resume_unwind(p);
            }
        }
        Err(e) => panic!("스레드 생성 실패 {e}"),
    }
}

fn period_msg_mentions_tau(text: &str, env: &Env) {
    match evx(text, env) {
        Value::Error { code, msg, .. } => {
            assert_ne!(code, "parse_failed", "{text}: {msg}");
            assert!(msg.contains("2π"), "{text}: 오류 문구가 2π 를 안내해야 함(§3.3): {msg}");
        }
        other => panic!("{text}: 주기 표지 오류여야 함, 실제 {other:?}"),
    }
}

const VEL: [i32; 8] = [1, 0, -1, 0, 0, 0, 0, 0];
const ACC: [i32; 8] = [1, 0, -2, 0, 0, 0, 0, 0];
const FORCE: [i32; 8] = [1, 1, -2, 0, 0, 0, 0, 0];
const ENERGY: [i32; 8] = [2, 1, -2, 0, 0, 0, 0, 0];
const POWER: [i32; 8] = [2, 1, -3, 0, 0, 0, 0, 0];
const PRESSURE: [i32; 8] = [-1, 1, -2, 0, 0, 0, 0, 0];
const AREA: [i32; 8] = [2, 0, 0, 0, 0, 0, 0, 0];
const LEN: [i32; 8] = [1, 0, 0, 0, 0, 0, 0, 0];
const NONE: [i32; 8] = [0; 8];
const PER_S: [i32; 8] = [0, 0, -1, 0, 0, 0, 0, 0];

// ---------------------------------------------------------------- 1. 각도 골든 (§3.3)

#[test]
fn golden_1500_rpm_to_rad_s_is_50_pi() {
    // rpm = 2π/60 rad/s → 1500 rpm = 1500*2π/60 = 50π rad/s (§3.3)
    let e = run_in("1500 rpm to rad/s", &());
    let (x, meta) = qty(&e.value);
    near(x, 50.0 * PI, "1500 rpm");
    assert_eq!(meta.period, Period::Angle);
    assert_eq!(meta.dim, dim8(PER_S));
    near(qty(&e.display.expect("표시").numeric).0, 50.0 * PI, "표시 수치");
}

#[test]
fn golden_v_equals_omega_r() {
    // ω=1500 rpm=50π rad/s, r=0.1 m → v=ω·r=5π m/s, 주기 표지 없음
    let env = env_with(&["om := 1500 rpm", "rr := 0.1 m"]);
    let (v, meta) = qty(&evx("om*rr", &env));
    near(v, 5.0 * PI, "v=ω·r");
    assert_eq!(meta.dim, dim8(VEL));
    assert_eq!(meta.period, Period::Lost); // 사용자 2026-11-08: 표지를 가진 값이 차원 있는 값과 곱·나눠지면 표지를 잃었다고 Lost 로 남는다(무차원이 되면 None).
}

#[test]
fn golden_p_equals_t_omega() {
    // P=T·ω = 10 N·m × 50π = 500π W
    let env = env_with(&["om := 1500 rpm", "Tq := 10 N*m"]);
    let (p, meta) = qty(&evx("Tq*om", &env));
    near(p, 500.0 * PI, "P=T·ω");
    assert_eq!(meta.dim, dim8(POWER));
    assert_eq!(meta.period, Period::Lost); // 사용자 2026-11-08: 표지를 가진 값이 차원 있는 값과 곱·나눠지면 표지를 잃었다고 Lost 로 남는다(무차원이 되면 None).
}

#[test]
fn golden_omega_equals_two_pi_f() {
    // f=50 Hz → ω=2πf=100π rad/s, 표지 angle
    let env = env_with(&["fq := 50 Hz", "om := 2*π*fq"]);
    let (w, meta) = qty(&evx("om", &env));
    near(w, 100.0 * PI, "ω=2πf");
    assert_eq!(meta.period, Period::Angle);
    assert_eq!(meta.dim, dim8(PER_S));
    // 되돌리기: ω/(2π) 는 cycle, 50 Hz
    let back = evx("om/(2*π)", &env);
    near(qty(&back).0, 50.0, "ω/2π");
    assert_eq!(qty(&back).1.period, Period::Cycle);
    near(qty(&evx("om/(2*π) to Hz", &env)).0, 50.0, "to Hz");
}

#[test]
fn golden_s_equals_r_theta() {
    // θ=30°=π/6, r=0.1 m → s=r·θ=π/60 m (각도는 무차원)
    let env = env_with(&["rr := 0.1 m", "th := 30 deg"]);
    let (s, meta) = qty(&evx("rr*th", &env));
    near(s, PI / 60.0, "s=r·θ");
    assert_eq!(meta.dim, dim8(LEN));
    expect_q("1 rad", 1.0, dim8(NONE));
    expect_q("180 deg", PI, dim8(NONE));
    expect_q("60 rpm", TAU, dim8(PER_S));
    near(qty(&ev("60 rpm to rad/s")).0, TAU, "60 rpm");
}

// ---------------------------------------------------------------- 2. 주기 표지 전 규칙

fn period_env() -> Env {
    env_with(&["fq := 4 Hz", "om := 3 rad/s", "nr := 5 rpm", "fr := 7/s"])
}

#[test]
fn period_mismatch_is_error_with_tau_hint() {
    let env = period_env();
    for t in [
        "fq + om", "om + fq", "fq - om", "fq == om", "fq < om", "fq != om", "fq >= om",
        "fq to rad/s", "om to Hz", "nr to Hz", "fq to rpm", "fq + nr",
    ] {
        period_msg_mentions_tau(t, &env);
    }
}

#[test]
fn period_same_or_unmarked_is_free() {
    let env = period_env();
    for t in [
        "nr + om", "nr to rad/s", "om to rpm", "fq + fr", "fr + om", "fq to 1/s", "fr to Hz",
        "om to 1/s", "fq to Hz", "fq < fr", "1 Hza + 1 rad/s",
    ] {
        expect_ok_in(t, &env);
    }
    // rpm = 2π/60 rad/s 라서 값이 정확하다
    near(qty(&evx("nr + om", &env)).0, 5.0 * TAU / 60.0 + 3.0, "5 rpm + 3 rad/s");
    near(qty(&evx("om to rpm", &env)).0, 3.0, "SI 값은 환산해도 불변");
    let d = run_in("om to rpm", &env).display.expect("표시");
    near(qty(&d.numeric).0, 3.0 * 60.0 / TAU, "3 rad/s in rpm");
    assert_eq!(evx("fq == fr", &env), Value::Bool(false));
    assert_eq!(evx("4 Hz == 4/s", &env), Value::Bool(true));
}

#[test]
fn period_survives_scalar_multiplication_and_division() {
    let env = period_env();
    for (t, p) in [
        ("3*fq", Period::Cycle),
        ("fq*3", Period::Cycle),
        ("fq/3", Period::Cycle),
        ("om*2", Period::Angle),
        ("om/4", Period::Angle),
        ("fq*6.28", Period::Cycle),
        ("2*fq*π", Period::Cycle), // 나눠 곱하면 바뀌지 않는다
        ("fq*2*π", Period::Cycle),
        ("om/2/π", Period::Angle),
    ] {
        assert_eq!(qty(&evx(t, &env)).1.period, p, "{t}");
    }
    // 2π 를 정확히 곱할 때만 cycle→angle, 정확히 나눌 때만 angle→cycle
    assert_eq!(qty(&evx("2*π*fq", &env)).1.period, Period::Angle);
    assert_eq!(qty(&evx("fq*(2*π)", &env)).1.period, Period::Angle);
    assert_eq!(qty(&evx("om/(2*π)", &env)).1.period, Period::Cycle);
    near(qty(&evx("2*π*fq", &env)).0, 8.0 * PI, "2π·4 Hz");
    // 2π 를 angle 에 곱하거나 cycle 을 나누면 전환 없음
    assert_eq!(qty(&evx("om*(2*π)", &env)).1.period, Period::Angle);
    assert_eq!(qty(&evx("fq/(2*π)", &env)).1.period, Period::Cycle);
    // 표지 없는 값에 2π 를 곱해도 표지 없음 → 어느 쪽과도 더할 수 있다
    expect_ok_in("fr*(2*π) + fq", &env);
    expect_ok_in("fr*(2*π) + om", &env);
    // 전환 결과에는 이후 규칙이 걸린다: 2*f*π 는 to rad/s 가 오류
    expect_err_in("2*fq*π to rad/s", &env);
    expect_err_in("fq*2*π + om", &env);
}

#[test]
fn period_is_dropped_when_dimension_changes() {
    let env = period_env();
    // 사용자 2026-11-08 + 리더 2026-11-08 오염 규칙: 표지를 가진 입력이 있는 연산은 보존 연산(표지 없는 무차원 수와의 곱·나눗셈, 같은 표지끼리의 합·비교, 같은 종류 비율, 단위 변환) 말고는 모두 Lost. 무차원이 되어도 Lost.
    for (t, p) in [
        ("fq*(1 s)", Period::Lost), ("om*(2 m)", Period::Lost), ("1/fq", Period::Lost), ("fq*fq", Period::Lost),
        ("fq*fr", Period::Lost), ("om^2", Period::Lost), ("fq/(1 m)", Period::Lost),
    ] {
        let v = expect_ok_in(t, &env);
        assert_eq!(meta_of(&v).period, p, "{t}");
    }
    let (x, m) = qty(&evx("fq*(2 s)", &env));
    near(x, 8.0, "4 Hz × 2 s");
    assert!(m.dim.is_dimensionless());
    let (x, m) = qty(&evx("1/fq", &env));
    near(x, 0.25, "1/4 Hz");
    assert_eq!(m.dim, dim8([0, 0, 1, 0, 0, 0, 0, 0]));
    // 차원이 바뀐 값은 어느 주기와도 섞이지 않는다
    let (x, m) = qty(&ev("2 rad/s*3 s"));
    near(x, 6.0, "2 rad/s × 3 s");
    assert!(m.dim.is_dimensionless());
    // 값을 거친 각도는 추측하지 않는다 (§5): 표지 없는 1/s
    let env2 = env_with(&["th := 2 rad", "fq := 4 Hz", "om := 3 rad/s"]);
    expect_ok_in("th/(1 s) + fq", &env2);
    expect_ok_in("th/(1 s) + om", &env2);
}

#[test]
fn period_unit_folding_per_section_5() {
    let (x, m) = qty(&ev("1 rad/s"));
    near(x, 1.0, "1 rad/s");
    assert_eq!(m.period, Period::Angle);
    assert_eq!(qty(&ev("1 Hz")).1.period, Period::Cycle);
    assert_eq!(qty(&ev("1/s")).1.period, Period::None);
    assert_eq!(qty(&ev("2 rpm")).1.period, Period::Angle);
    expect_err("1 Hz to rad/s");
    expect_err("1 rad/s to Hz");
}

// ---------------------------------------------------------------- 3. 온도

#[test]
fn temperature_absolute_and_interval_arithmetic() {
    let (x, m) = qty(&ev("50 °C + 20 Δ°C"));
    near(x, 343.15, "50°C + 20Δ");
    assert_eq!(m.affine, Affine::AbsTemp);
    let (x, m) = qty(&ev("20 Δ°C + 50 °C"));
    near(x, 343.15, "20Δ + 50°C");
    assert_eq!(m.affine, Affine::AbsTemp);
    let (x, m) = qty(&ev("50 °C - 10 Δ°C"));
    near(x, 313.15, "50°C - 10Δ");
    assert_eq!(m.affine, Affine::AbsTemp);
    let (x, m) = qty(&ev("50 °C - 20 °C"));
    near(x, 30.0, "절대-절대=Δ");
    assert_eq!(m.affine, Affine::Interval);
    let (x, m) = qty(&ev("10 Δ°C + 5 Δ°C"));
    near(x, 15.0, "Δ+Δ");
    assert_eq!(m.affine, Affine::Interval);
    near(qty(&ev("10 Δ°C - 5 Δ°C")).0, 5.0, "Δ-Δ");
    let (x, m) = qty(&ev("2*(10 Δ°C)"));
    near(x, 20.0, "2×Δ");
    assert_eq!(m.affine, Affine::Interval);
    let (x, m) = qty(&ev("(30 °C - 10 °C)/(5 Δ°C)"));
    near(x, 4.0, "Δ/Δ");
    assert!(m.dim.is_dimensionless());
    assert_eq!(m.affine, Affine::None);
    // 70 °F = (70+459.67)*5/9 K
    near(qty(&ev("50 °C - 70 °F")).0, 323.15 - (70.0 + 459.67) * 5.0 / 9.0, "°C-°F");
    // K 끼리는 선형
    let (x, m) = qty(&ev("5 K + 5 K"));
    near(x, 10.0, "K+K");
    assert_eq!(m.affine, Affine::None);
    near(qty(&ev("3 K*2")).0, 6.0, "K×2");
}

#[test]
fn temperature_absolute_misuse_is_error() {
    for t in [
        "20 °C + 20 °C",
        "20 °F + 20 °C",
        "(50 °C)/2",
        "2*(50 °C)",
        "50 °C to Δ°C",
        "5 Δ°C to °C",
        "5 °C/min",
        "2 kg*°C",
        "(20 °C)*(2 °C)",
    ] {
        expect_err(t);
    }
}

#[test]
fn temperature_conversions_use_nist_definitions() {
    // °C→K: +273.15, °F→K: (t+459.67)*5/9, Δ°F = 5/9 K
    let (x, m) = qty(&ev("0 °C"));
    near(x, 273.15, "0 °C");
    assert_eq!(m.affine, Affine::AbsTemp);
    near(qty(&ev("32 °F")).0, 273.15, "32 °F");
    near(qty(&ev("212 °F")).0, 373.15, "212 °F");
    let (x, m) = qty(&ev("1 Δ°F"));
    near(x, 5.0 / 9.0, "1 Δ°F");
    assert_eq!(m.affine, Affine::Interval);
    near(qty(&ev("1 Δ°C")).0, 1.0, "1 Δ°C");
    near(qty(&ev("50 °C to K")).0, 323.15, "50 °C to K");
    expect_disp("50 °C to K", 323.15);
    expect_disp("0 °C to °F", 32.0);
    expect_disp("100 °C to °F", 212.0);
    expect_disp("212 °F to °C", 100.0);
    expect_disp("-40 °C to °F", -40.0);
    expect_disp("-40 °F to °C", -40.0);
    expect_disp("300 K to °C", 26.85);
    expect_disp("9 Δ°F to Δ°C", 5.0);
    expect_disp("10 Δ°C to Δ°F", 18.0);
    expect_disp("(50 °C - 20 °C) to Δ°F", 54.0);
    // §5: 온도 차이 비열
    let (x, m) = qty(&ev("4186 J/(kg*Δ°C)"));
    near(x, 4186.0, "비열");
    assert_eq!(m.dim, dim8([2, 0, -2, -1, 0, 0, 0, 0]));
    // §5 [리더 2026-11-04]: 2*20 °C 는 40 °C
    let (x, m) = qty(&ev("2*20 °C"));
    near(x, 313.15, "2*20 °C");
    assert_eq!(m.affine, Affine::AbsTemp);
}

// ---------------------------------------------------------------- 4. 단위 식 파싱·접기

#[test]
fn unit_expressions_fold_to_si() {
    expect_q("1 kg*m/s^2", 1.0, dim8(FORCE));
    expect_q("1 N*m", 1.0, dim8(ENERGY));
    expect_q("3 m^2", 3.0, dim8(AREA));
    expect_q("1 km/h", 1000.0 / 3600.0, dim8(VEL));
    expect_q("100 kPa", 1.0e5, dim8(PRESSURE));
    expect_q("1 m/s/s", 1.0, dim8(ACC));
    expect_q("2 m*3 m", 6.0, dim8(AREA));
    expect_q("10 N/mm^2", 10.0 / 1.0e-6, dim8(PRESSURE));
    expect_q("9.81 m/s^2", 9.81, dim8(ACC));
    expect_q("(2 m)^2", 4.0, dim8(AREA));
    expect_q("2 m^2", 2.0, dim8(AREA));
    expect_q("1/s", 1.0, dim8(PER_S));
    expect_q("1/2 m", 0.5, dim8(LEN)); // §9-41 (1/2)*m
    expect_q("4 m^0.5", 4.0, dim_len(1, 2));
    expect_q("(4 m)^0.5", 2.0, dim_len(1, 2));
}

#[test]
fn unit_factors_match_nist_b8() {
    let cases: [(&str, f64, [i32; 8]); 12] = [
        ("1 in", 0.0254, LEN),
        ("1 ft", 0.3048, LEN),
        ("1 mi", 1609.344, LEN),
        ("1 lb", 0.45359237, [0, 1, 0, 0, 0, 0, 0, 0]),
        ("1 lbf", 4.4482216152605, FORCE),
        ("1 kgf", 9.80665, FORCE),
        ("1 psi", 4.4482216152605 / (0.0254 * 0.0254), PRESSURE),
        ("1 atm", 101325.0, PRESSURE),
        ("1 bar", 1.0e5, PRESSURE),
        ("1 min", 60.0, [0, 0, 1, 0, 0, 0, 0, 0]),
        ("1 h", 3600.0, [0, 0, 1, 0, 0, 0, 0, 0]),
        ("1 deg", PI / 180.0, NONE),
    ];
    for (t, v, d) in cases {
        expect_q(t, v, dim8(d));
    }
    expect_disp("1 psi to kPa", 4.4482216152605 / (0.0254 * 0.0254) / 1000.0);
    expect_disp("1 in to mm", 25.4);
    expect_disp("100 km/h to m/s", 100.0 / 3.6);
    expect_disp("1 bar to psi", 1.0e5 * 0.0254 * 0.0254 / 4.4482216152605);
    expect_err("1 m to s");
    expect_err("1 N to Pa");
}

#[test]
fn unit_expressions_mixed_with_variables() {
    let env = env_with(&["aa := 3", "Fz := 5 N"]);
    for (t, v, d) in [
        ("aa*2 m", 6.0, LEN),
        ("aa*m", 3.0, LEN),
        ("2 m*aa", 6.0, LEN),
        ("aa*(2 m)", 6.0, LEN),
        ("Fz/(2 m^2)", 2.5, PRESSURE),
        ("Fz*3 m", 15.0, ENERGY),
        ("2 Fz", 10.0, FORCE),
    ] {
        let (x, m) = qty(&evx(t, &env));
        near(x, v, t);
        assert_eq!(m.dim, dim8(d), "{t}");
    }
    // 식별자 뒤 식별자는 생략 곱이 아니다(§2.1 4행)
    assert!(evx("aa m", &env).is_error(), "식별자 뒤 식별자는 오류(파싱 오류 포함)");
}

#[test]
fn user_name_shadows_unit_name() {
    // §5: m := 5 이면 2 m, 2*m 모두 10 (단위 m 을 가림)
    let env = env_with(&["m := 5"]);
    for t in ["2 m", "2*m", "m*2"] {
        let (x, meta) = qty(&evx(t, &env));
        near(x, 10.0, t);
        assert!(meta.dim.is_dimensionless(), "{t}: 길이가 아니어야 함");
    }
    // 가리지 않은 다른 단위는 그대로
    let (x, meta) = qty(&evx("2 km", &env));
    near(x, 2000.0, "2 km");
    assert_eq!(meta.dim, dim8(LEN));
    // 3 m/s = (3*5)/s
    let (x, meta) = qty(&evx("3 m/s", &env));
    near(x, 15.0, "3 m/s");
    assert_eq!(meta.dim, dim8(PER_S));
    // 함수 매개변수도 단위 이름을 가린다
    let mut env = Env::default();
    define(&mut env, "dbl(m) := 2 m");
    let (x, meta) = qty(&evx("dbl(7)", &env));
    near(x, 14.0, "dbl(7)");
    assert!(meta.dim.is_dimensionless());
}

// ---------------------------------------------------------------- 5. 행렬

fn mats() -> Env {
    env_with(&["Ma := [1, 2; 3, 4]", "vc := [10; 20; 30]"])
}

#[test]
fn matrix_shapes_and_literals() {
    let env = mats();
    let m = mat(&evx("Ma", &env), 2, 2, &re(&[1.0, 2.0, 3.0, 4.0]), "Ma");
    assert!(m.dim.is_dimensionless());
    mat(&ev("[1, 2, 3]"), 1, 3, &re(&[1.0, 2.0, 3.0]), "행벡터");
    mat(&ev("[1; 2; 3]"), 3, 1, &re(&[1.0, 2.0, 3.0]), "열벡터");
    // 같은 차원이면 matrix, 원소는 SI
    let m = mat(&ev("[1 m, 200 cm]"), 1, 2, &re(&[1.0, 2.0]), "길이");
    assert_eq!(m.dim, dim8(LEN));
    // 혼합 차원은 array
    assert!(matches!(ev("[1 m, 2 s]"), Value::Array { rows: 1, cols: 2, .. }));
    assert!(matches!(ev("[1 m, 1]"), Value::Array { .. }));
    // 크기 함수
    for (t, v) in [
        ("rows(Ma)", 2.0),
        ("cols(Ma)", 2.0),
        ("rows(vc)", 3.0),
        ("cols(vc)", 1.0),
        ("rows(5)", 0.0),
        ("cols(5)", 0.0),
        ("length(vc)", 3.0),
        ("rows([1 m, 2 s])", 1.0),
    ] {
        let (x, m) = qty(&evx(t, &env));
        near(x, v, t);
        assert!(m.dim.is_dimensionless(), "{t}");
    }
    mat(&ev("identity(3)"), 3, 3, &re(&[1., 0., 0., 0., 1., 0., 0., 0., 1.]), "identity(3)");
    for t in ["identity(0)", "identity(-1)", "identity(2.5)", "identity(1 m)", "length(Ma)", "length([1, 2, 3])"] {
        expect_err_in(t, &env);
    }
}

#[test]
fn matrix_scalar_broadcast_and_shape_rules() {
    let env = mats();
    mat(&evx("Ma + 10", &env), 2, 2, &re(&[11., 12., 13., 14.]), "M+10");
    mat(&evx("10 - Ma", &env), 2, 2, &re(&[9., 8., 7., 6.]), "10-M");
    mat(&evx("2*Ma", &env), 2, 2, &re(&[2., 4., 6., 8.]), "2M");
    mat(&evx("Ma/2", &env), 2, 2, &re(&[0.5, 1., 1.5, 2.]), "M/2");
    mat(&evx("12/Ma", &env), 2, 2, &re(&[12., 6., 4., 3.]), "12/M");
    mat(&evx("Ma + Ma", &env), 2, 2, &re(&[2., 4., 6., 8.]), "M+M");
    mat(&evx("Ma - Ma", &env), 2, 2, &re(&[0., 0., 0., 0.]), "M-M");
    // 행렬끼리 + - 는 같은 크기만, 자동 확장 없음
    for t in ["Ma + [1, 2, 3; 4, 5, 6]", "[1, 2] + [1; 2]", "[1, 2] - [1, 2, 3]", "vc + [1; 2]"] {
        expect_err_in(t, &env);
    }
    // 차원 검사
    expect_err("[1 m, 2 m] + 1");
    let m = mat(&ev("[1 m, 2 m] + 1 m"), 1, 2, &re(&[2.0, 3.0]), "m+m");
    assert_eq!(m.dim, dim8(LEN));
    let m = mat(&ev("[1 m, 2 m]*2 s"), 1, 2, &re(&[2.0, 4.0]), "m·s");
    assert_eq!(m.dim, dim8([1, 0, 1, 0, 0, 0, 0, 0]));
    expect_err("[1 m, 2 m] + [1 s, 2 s]");
}

#[test]
fn matrix_product_and_size_errors() {
    let env = mats();
    mat(&evx("Ma*Ma", &env), 2, 2, &re(&[7., 10., 15., 22.]), "M·M");
    mat(&evx("Ma*[1; 1]", &env), 2, 1, &re(&[3., 7.]), "M·v");
    mat(&ev("[1, 2, 3]*[4; 5; 6]"), 1, 1, &re(&[32.0]), "행×열");
    mat(&ev("[1; 2]*[3, 4]"), 2, 2, &re(&[3., 4., 6., 8.]), "열×행");
    for t in ["Ma*[1, 2, 3]", "[1, 2, 3]*[1, 2, 3]", "vc*Ma"] {
        expect_err_in(t, &env);
    }
    // 단위: (1 m 2 m)·(3 N; 4 N) = 11 N·m
    let m = mat(&ev("[1 m, 2 m]*[3 N; 4 N]"), 1, 1, &re(&[11.0]), "단위 행렬곱");
    assert_eq!(m.dim, dim8(ENERGY));
}

#[test]
fn matrix_power_inverse_and_transpose_name() {
    let mut env = mats();
    mat(&evx("Ma^0", &env), 2, 2, &re(&[1., 0., 0., 1.]), "M^0");
    mat(&evx("Ma^1", &env), 2, 2, &re(&[1., 2., 3., 4.]), "M^1");
    mat(&evx("Ma^2", &env), 2, 2, &re(&[7., 10., 15., 22.]), "M^2");
    mat(&evx("Ma^3", &env), 2, 2, &re(&[37., 54., 81., 118.]), "M^3");
    for t in ["[1, 2; 2, 4]^-1", "[1, 2, 3; 4, 5, 6]^2", "[1, 2, 3]^0", "[0, 0; 0, 0]^-1"] {
        expect_err(t);
    }
    // 단위 있는 행렬의 거듭제곱
    let m = mat(&ev("[1 m, 0 m; 0 m, 2 m]^2"), 2, 2, &re(&[1., 0., 0., 4.]), "단위 M^2");
    assert_eq!(m.dim, dim8(AREA));
    let m = mat(&ev("[1 m, 0 m; 0 m, 2 m]^0"), 2, 2, &re(&[1., 0., 0., 1.]), "단위 M^0");
    assert!(m.dim.is_dimensionless());
    // §2.1 2행: M^T 는 이름 T 의 거듭제곱이지 전치가 아니다
    expect_err_in("Ma^T", &env);
    define(&mut env, "T := 2");
    mat(&evx("Ma^T", &env), 2, 2, &re(&[7., 10., 15., 22.]), "M^T (T=2)");
}

#[test]
fn matrix_inverse_by_caret_minus_one() {
    // §4.1: `^-1` 역행렬은 P3(pad-num). P1 은 값 대신 오류 값이다. P3 에서 [−2,1;1.5,−0.5] 로 바꾼다.
    expect_err("[1,2;3,4]^-1");
    expect_err("[2 m, 0 m; 0 m, 4 m]^-1");
}

#[test]
fn matrix_transpose_dot_cross_units() {
    let m = mat(&ev("transpose([1, 2, 3; 4, 5, 6])"), 3, 2, &re(&[1., 4., 2., 5., 3., 6.]), "전치");
    assert!(m.dim.is_dimensionless());
    let m = mat(&ev("transpose([1 m; 2 m])"), 1, 2, &re(&[1.0, 2.0]), "단위 전치");
    assert_eq!(m.dim, dim8(LEN));
    // 전치는 켤레가 아니다
    mat(&ev("transpose([1+2i; 3])"), 1, 2, &[(1.0, 2.0), (3.0, 0.0)], "복소 전치");
    // dot: 1·4+2·5+3·6 = 32, 단위 m·N
    let d = ev("dot([1 m; 2 m; 3 m], [4 N; 5 N; 6 N])");
    near(cx(&d).re, 32.0, "dot");
    assert_eq!(meta_of(&d).dim, dim8(ENERGY));
    expect_err("dot([1; 2], [1; 2; 3])");
    // cross: [1;2;3]×[4;5;6] = [2·6−3·5, 3·4−1·6, 1·5−2·4] = [−3, 6, −3]
    mat(&ev("cross([1; 2; 3], [4; 5; 6])"), 3, 1, &re(&[-3., 6., -3.]), "cross");
    mat(&ev("[1; 2; 3] × [4; 5; 6]"), 3, 1, &re(&[-3., 6., -3.]), "×");
    let m = mat(&ev("cross([1 m; 0 m; 0 m], [0 N; 1 N; 0 N])"), 3, 1, &re(&[0., 0., 1.]), "cross 단위");
    assert_eq!(m.dim, dim8(ENERGY));
    expect_err("cross([1; 2], [3; 4])");
    expect_err("2 × 3"); // §9-40
}

#[test]
fn matrix_complex_elements() {
    // (1+2i)(1−i) = 3+i, 3(1−i) = 3−3i
    mat(&ev("[1+2i, 3]*(1-1i)"), 1, 2, &[(3.0, 1.0), (3.0, -3.0)], "복소 스칼라곱");
    mat(&ev("[1+2i, 3] + [1, 1]"), 1, 2, &[(2.0, 2.0), (4.0, 0.0)], "복소 합");
    mat(&ev("Re([1+2i; 3-4i])"), 2, 1, &re(&[1.0, 3.0]), "Re");
    mat(&ev("Im([1+2i; 3-4i])"), 2, 1, &re(&[2.0, -4.0]), "Im");
    // (1+2i)(3−i) = 3−i+6i−2i² = 5+5i
    near_c(cx(&ev("[1+2i]*[3-1i]")), 5.0, 5.0, "복소 곱");
}

#[test]
fn matrix_index_origin_zero_and_bounds() {
    let env = mats();
    for (t, v) in [
        ("vc[0]", 10.0),
        ("vc[2]", 30.0),
        ("vc[1.0]", 20.0),
        ("Ma[0, 1]", 2.0),
        ("Ma[1, 0]", 3.0),
        ("Ma[1, 1]", 4.0),
    ] {
        near(qty(&evx(t, &env)).0, v, t);
    }
    for t in [
        "vc[3]", "vc[-1]", "vc[0.5]", "vc[1.5]", "vc[1 m]", "Ma[2, 0]", "Ma[0, 2]", "Ma[-1, 0]",
        "Ma[0, 0.5]", "vc[1/0]",
    ] {
        expect_err_in(t, &env);
    }
    near(qty(&evx("last(vc)", &env)).0, 2.0, "last, ORIGIN=0");
    // 첨자 읽기는 단위를 유지
    let u = env_with(&["lv := [1 m; 2 m]"]);
    let (x, m) = qty(&evx("lv[1]", &u));
    near(x, 2.0, "lv[1]");
    assert_eq!(m.dim, dim8(LEN));
}

#[test]
fn matrix_index_origin_one() {
    let mut env = mats();
    define(&mut env, "ORIGIN := 1");
    for (t, v) in [
        ("vc[1]", 10.0),
        ("vc[3]", 30.0),
        ("Ma[1, 1]", 1.0),
        ("Ma[2, 2]", 4.0),
        ("Ma[1, 2]", 2.0),
        ("last(vc)", 3.0),
        ("length(vc)", 3.0),
    ] {
        near(qty(&evx(t, &env)).0, v, t);
    }
    for t in ["vc[0]", "vc[4]", "Ma[0, 1]", "Ma[3, 1]", "vc[-1]", "vc[1.5]"] {
        expect_err_in(t, &env);
    }
}

#[test]
fn array_arithmetic_is_error_but_index_reads() {
    let env = env_with(&["ar := [1 m, 2 s]"]);
    let (x, m) = qty(&evx("ar[0]", &env));
    near(x, 1.0, "ar[0]");
    assert_eq!(m.dim, dim8(LEN));
    let (x, m) = qty(&evx("ar[1]", &env));
    near(x, 2.0, "ar[1]");
    assert_eq!(m.dim, dim8([0, 0, 1, 0, 0, 0, 0, 0]));
    for t in ["ar + 1", "1 + ar", "ar*2", "2*ar", "-ar", "ar + ar", "ar[2]"] {
        expect_err_in(t, &env);
    }
}

// ---------------------------------------------------------------- 6. 내장 함수 §7.1

#[test]
fn builtin_mod_sign_follows_x() {
    for (t, v) in [
        ("mod(7, 3)", 1.0),
        ("mod(-7, 3)", -1.0),
        ("mod(7, -3)", 1.0),
        ("mod(-7, -3)", -1.0),
        ("mod(5.5, 2)", 1.5),
        ("mod(-5.5, 2)", -1.5),
        ("mod(6, 3)", 0.0),
        ("mod(0, 3)", 0.0),
    ] {
        near(qty(&ev(t)).0, v, t);
    }
    let (x, m) = qty(&ev("mod(7 m, 200 cm)"));
    near(x, 1.0, "mod(7 m, 200 cm)");
    assert_eq!(m.dim, dim8(LEN));
    near(qty(&ev("mod(-7 m, 200 cm)")).0, -1.0, "음수 단위");
    for t in ["mod(1, 0)", "mod(7 m, 3 s)", "mod(7 m, 3)", "mod(1+1i, 2)", "mod(1 m, 0 m)"] {
        expect_err(t);
    }
}

#[test]
fn builtin_round_half_away_and_digits() {
    for (t, v) in [
        ("round(0.5)", 1.0),
        ("round(-0.5)", -1.0),
        ("round(2.5)", 3.0),
        ("round(-2.5)", -3.0),
        ("round(1.5)", 2.0),
        ("round(1.4999)", 1.0),
        ("round(1.23456, 3)", 1.235),
        ("round(1234.5678, -2)", 1200.0),
        ("round(1250, -2)", 1300.0),
        ("round(-1250, -2)", -1300.0),
        ("round(1249.99, -2)", 1200.0),
        ("round(5, -1)", 10.0),
        ("round(1.5, 2)", 1.5),
    ] {
        near(qty(&ev(t)).0, v, t);
    }
    near_c(cx(&ev("round(2.5+3.5i)")), 3.0, 4.0, "복소 성분별");
    for t in ["round(1 m)", "round(2.5, 1.5)", "round(2.5, 1 m)", "round(\"a\")"] {
        expect_err(t);
    }
}

#[test]
fn builtin_floor_ceil_trunc_and_multiples() {
    for (t, v) in [
        ("floor(-1.5)", -2.0),
        ("floor(2.9)", 2.0),
        ("floor(2)", 2.0),
        ("floor(-0.5)", -1.0),
        ("ceil(-1.5)", -1.0),
        ("ceil(0.2)", 1.0),
        ("ceil(3)", 3.0),
        ("trunc(-1.5)", -1.0),
        ("trunc(2.9)", 2.0),
        ("trunc(-0.9)", 0.0),
    ] {
        near(qty(&ev(t)).0, v, t);
    }
    near_c(cx(&ev("floor(1.5+2.5i)")), 1.0, 2.0, "복소 floor");
    mat(&ev("floor([1.5; -1.5])"), 2, 1, &re(&[1.0, -2.0]), "벡터 floor");
    expect_err("floor(1 m)");
    // 배수형: Floor(z, y) = floor(z/y)*y, Round = round(z/y)*y, Trunc = trunc(z/y)*y
    for (t, v) in [
        ("Floor(7, 2)", 6.0),
        ("Floor(-7, 2)", -8.0),
        ("Ceil(7, 2)", 8.0),
        ("Ceil(-7, 2)", -6.0),
        ("Round(7, 2)", 8.0),
        ("Round(5, 2)", 6.0),
        ("Round(-5, 2)", -6.0),
        ("Round(-7, 2)", -8.0),
        ("Trunc(-7, 2)", -6.0),
        ("Trunc(7, 2)", 6.0),
        ("Floor(1.234, 0.01)", 1.23),
    ] {
        near(qty(&ev(t)).0, v, t);
    }
    let (x, m) = qty(&ev("Floor(7 m, 2 m)"));
    near(x, 6.0, "Floor(7 m, 2 m)");
    assert_eq!(m.dim, dim8(LEN));
    near(qty(&ev("Ceil(7.1 m, 2 m)")).0, 8.0, "Ceil 단위");
    near(qty(&ev("Round(7 m, 2 m)")).0, 8.0, "Round 단위");
    near(qty(&ev("Floor(1250 mm, 1 m)")).0, 1.0, "Floor 단위 환산");
    mat(&ev("Floor([1.5; 2.5], 1)"), 2, 1, &re(&[1.0, 2.0]), "벡터 z");
    mat(&ev("Floor([1.5; 2.5], [1; 2])"), 2, 1, &re(&[1.0, 2.0]), "벡터 y");
    for t in [
        "Floor(7 m, 0 m)",
        "Floor(7, 0)",
        "Floor(7 m, 2 s)",
        "Floor(7 m, 2)",
        "Floor([1; 2], [1; 2; 3])",
        "Floor(7, 1+1i)",
    ] {
        expect_err(t);
    }
}

#[test]
fn builtin_atan2_takes_x_then_y() {
    // §7.1: atan2(x, y) 는 점 (x,y) 의 각도 — 일반 언어의 atan2(y, x) 와 순서가 반대
    for (t, v) in [
        ("atan2(1, 1)", FRAC_PI_4),
        ("atan2(-1, 1)", 3.0 * FRAC_PI_4),
        ("atan2(-1, -1)", -3.0 * FRAC_PI_4),
        ("atan2(1, -1)", -FRAC_PI_4),
        ("atan2(0, 1)", FRAC_PI_2),
        ("atan2(0, -1)", -FRAC_PI_2),
        ("atan2(1, 0)", 0.0),
        ("atan2(-1, 0)", PI),
        ("atan2(-3, -4)", -(PI - (4.0f64 / 3.0).atan())),
        ("atan2(1 m, 100 cm)", FRAC_PI_4),
    ] {
        let (x, m) = qty(&ev(t));
        near(x, v, t);
        assert!(m.dim.is_dimensionless(), "{t}");
    }
    for t in ["atan2(0, 0)", "atan2(1 m, 1 s)", "atan2(1+1i, 1)", "atan2(0 m, 0 m)"] {
        expect_err(t);
    }
}

#[test]
fn builtin_sign_arg_re_im() {
    for (t, v) in [
        ("sign(-4.2)", -1.0),
        ("sign(0)", 0.0),
        ("sign(7)", 1.0),
        ("arg(3)", 0.0),
        ("arg(-1)", PI),
        ("arg(1i)", FRAC_PI_2),
        ("arg(1-1i)", -FRAC_PI_4),
        ("arg(1+1i)", FRAC_PI_4),
    ] {
        near(qty(&ev(t)).0, v, t);
    }
    mat(&ev("sign([-2; 0; 3])"), 3, 1, &re(&[-1., 0., 1.]), "sign 벡터");
    expect_err("sign(1+1i)");
    near(qty(&ev("Re(3-4i)")).0, 3.0, "Re");
    near(qty(&ev("Im(3-4i)")).0, -4.0, "Im");
    let (x, m) = qty(&ev("Re(5 m)"));
    near(x, 5.0, "Re(5 m)");
    assert_eq!(m.dim, dim8(LEN));
    near(qty(&ev("Im(5 m)")).0, 0.0, "Im(실수)");
}

#[test]
fn builtin_min_max_over_matrices_units_and_complex() {
    for (t, v) in [
        ("min(3, 1, 2)", 1.0),
        ("max(3, 1, 2)", 3.0),
        ("min([4, 2; 3, 8])", 2.0),
        ("max([4, 2; 3, 8])", 8.0),
        ("max([4, 2; 3, 8], 9)", 9.0),
        ("min([4, 2; 3, 8], 1.5)", 1.5),
        ("min(-1, [5; -7], 0)", -7.0),
    ] {
        near(qty(&ev(t)).0, v, t);
    }
    let (x, m) = qty(&ev("min(1 m, 50 cm)"));
    near(x, 0.5, "min 단위");
    assert_eq!(m.dim, dim8(LEN));
    near(qty(&ev("max([1 m, 5 m], 2 m)")).0, 5.0, "max 행렬 단위");
    near(qty(&ev("max(100 cm, 2 m)")).0, 2.0, "max 환산");
    // 복소: 실수부·허수부 각각의 극값
    near_c(cx(&ev("min(1+4i, 2+3i)")), 1.0, 3.0, "min 복소");
    near_c(cx(&ev("max(1+4i, 2+3i)")), 2.0, 4.0, "max 복소");
    for t in ["min(1 m, 1 s)", "min(1 m, 1)", "max([1 m, 2 s])", "min(1 Hz, 1 rad/s)", "min()"] {
        expect_err(t);
    }
}

#[test]
fn builtin_strings() {
    assert_eq!(ev("concat(\"a\", \"bc\", \"d\")"), Value::Str("abcd".into()));
    for (t, v) in [("strlen(\"한글\")", 2.0), ("strlen(\"\")", 0.0), ("strlen(\"hello\")", 5.0)] {
        near(qty(&ev(t)).0, v, t);
    }
    assert_eq!(ev("substr(\"hello\", 1, 3)"), Value::Str("ell".into()));
    assert_eq!(ev("substr(\"hello\", 0, 5)"), Value::Str("hello".into()));
    assert_eq!(ev("substr(\"한글입니다\", 2, 2)"), Value::Str("입니".into()));
    // 문자열 시작 인덱스는 ORIGIN 과 독립
    let mut env = Env::default();
    define(&mut env, "ORIGIN := 1");
    assert_eq!(evx("substr(\"hello\", 1, 3)", &env), Value::Str("ell".into()));
    for t in [
        "substr(\"hello\", -1, 1)",
        "substr(\"hello\", 1, -1)",
        "substr(\"hello\", 0.5, 1)",
        "substr(\"hello\", 1 m, 1)",
        "strlen(5)",
        "concat(\"a\", 1)",
    ] {
        expect_err(t);
    }
}

#[test]
fn builtin_trig_requires_dimensionless() {
    for (t, v) in [
        ("sin(30 deg)", 0.5),
        ("cos(60 deg)", 0.5),
        ("tan(45 deg)", 1.0),
        ("sin(2 rad)", 2.0f64.sin()),
        ("cos(π)", -1.0),
        ("cot(45 deg)", 1.0),
        ("sec(60 deg)", 2.0),
        ("csc(30 deg)", 2.0),
        ("sec(0)", 1.0),
        ("csc(π/2)", 1.0),
    ] {
        near(qty(&ev(t)).0, v, t);
    }
    soft(
        &[
            "sin(1 m)", "cos(1 s)", "sin(1 Hz)", "sin(1 rad/s)", "tan(1 N)", "cot(0)", "csc(0)",
            "sec(π/2)", "cot(π)", "csc(π)", "asin(1 m)", "atan(1 m)", "sinh(1 m)", "cot(1 m)",
        ],
        expect_err,
    );
}

#[test]
fn builtin_inverse_and_hyperbolic_real_values() {
    let e = std::f64::consts::E;
    soft_val(&[
        ("asin(0.5)", FRAC_PI_6),
        ("asin(1)", FRAC_PI_2),
        ("asin(-1)", -FRAC_PI_2),
        ("acos(0.5)", FRAC_PI_3),
        ("acos(-1)", PI),
        ("acos(1)", 0.0),
        ("atan(1)", FRAC_PI_4),
        ("atan(-1)", -FRAC_PI_4),
        ("sinh(1)", (e - 1.0 / e) / 2.0),
        ("cosh(1)", (e + 1.0 / e) / 2.0),
        ("tanh(1)", (e - 1.0 / e) / (e + 1.0 / e)),
        ("asinh(1)", (1.0 + 2.0f64.sqrt()).ln()),
        ("acosh(2)", (2.0 + 3.0f64.sqrt()).ln()),
        ("acosh(1)", 0.0),
        ("atanh(0.5)", 0.5 * 3.0f64.ln()),
        ("asinh(0)", 0.0),
        ("sinh(0)", 0.0),
        ("cosh(0)", 1.0),
    ]);
    near_c(cx(&ev("sinh(1i)")), 0.0, 1.0f64.sin(), "sinh(i)");
    near_c(cx(&ev("cosh(1i)")), 1.0f64.cos(), 0.0, "cosh(i)");
    for t in ["atanh(1)", "atanh(-1)", "cosh(1000)", "sinh(1000)"] {
        expect_err(t);
    }
}

#[test]
fn builtin_complex_branches_outside_real_domain() {
    // 허수부 부호는 가지 관례(Mathematica/C99 가 서로 다름)에 달려 있어 크기만 본다. 실수부는 정의식으로 고정.
    let ln_2_sqrt3 = (2.0 + 3.0f64.sqrt()).ln(); // asin(2) = π/2 ∓ i·ln(2+√3)
    let c = cx(&ev("asin(2)"));
    near(c.re, FRAC_PI_2, "asin(2) 실수부");
    near(c.im.abs(), ln_2_sqrt3, "asin(2) |허수부|");
    let c = cx(&ev("acos(2)"));
    near(c.re, 0.0, "acos(2) 실수부");
    near(c.im.abs(), ln_2_sqrt3, "acos(2) |허수부|");
    let c = cx(&ev("acos(-2)"));
    near(c.re, PI, "acos(-2) 실수부");
    near(c.im.abs(), ln_2_sqrt3, "acos(-2) |허수부|");
    // ln(-1) = iπ (주가지 arg ∈ (−π, π])
    near_c(cx(&ev("ln(-1)")), 0.0, PI, "ln(-1)");
    // acosh(x) = ±i·acos(x), |x|<1
    let c = cx(&ev("acosh(0.5)"));
    near(c.re, 0.0, "acosh(0.5) 실수부");
    near(c.im.abs(), FRAC_PI_3, "acosh(0.5) |허수부|");
    // atanh(2) = ½ln3 ± iπ/2
    let c = cx(&ev("atanh(2)"));
    near(c.re, 0.5 * 3.0f64.ln(), "atanh(2) 실수부");
    near(c.im.abs(), FRAC_PI_2, "atanh(2) |허수부|");
    near_c(cx(&ev("sqrt(-9)")), 0.0, 3.0, "sqrt(-9)");
    expect_err("ln(0)");
}

#[test]
fn builtin_factorial() {
    for (t, v) in [
        ("0!", 1.0),
        ("1!", 1.0),
        ("5!", 120.0),
        ("10!", 3628800.0),
        ("20!", 2432902008176640000.0),
    ] {
        near(qty(&ev(t)).0, v, t);
    }
    for t in ["(-1)!", "171!", "(1 m)!"] {
        expect_err(t);
    }
}

// ---------------------------------------------------------------- 7. 오류

fn bad_env() -> Env {
    let mut env = env_with(&["id(x) := x", "ok := 3"]);
    env.values.insert(
        "bad".into(),
        Value::Error { code: "upstream".into(), msg: "상류 r17 오류".into(), origin: Some("r17".into()) },
    );
    env
}

#[test]
fn error_values_propagate_unchanged_with_origin() {
    let env = bad_env();
    let bad = env.values["bad"].clone();
    for t in [
        "bad + 1", "1 + bad", "bad*2", "-bad", "bad^2", "2^bad", "sin(bad)", "bad > 1", "bad to m",
        "min(bad, 1)", "id(bad)", "sum(bad, k, 1, 3)", "transpose(bad)", "ok + 2*bad", "bad == bad",
        "[1, 2]*bad",
    ] {
        assert_eq!(evx(t, &env), bad, "{t}: 오류와 origin 이 그대로 흘러야 함");
    }
}

#[test]
fn try_is_error_and_if_read_errors_lazily() {
    let env = bad_env();
    near(qty(&evx("Try(bad, 7)", &env)).0, 7.0, "Try(bad, 7)");
    near(qty(&evx("Try(1 + bad, 7)", &env)).0, 7.0, "Try(1+bad, 7)");
    near(qty(&evx("Try(1/0, 7)", &env)).0, 7.0, "Try(1/0, 7)");
    near(qty(&evx("Try(5, 7)", &env)).0, 5.0, "Try(5, 7)");
    assert_eq!(evx("IsError(bad)", &env), Value::Bool(true));
    assert_eq!(evx("IsError(sin(bad))", &env), Value::Bool(true));
    assert_eq!(evx("IsError(1/0)", &env), Value::Bool(true));
    assert_eq!(evx("IsError(3)", &env), Value::Bool(false));
    assert_eq!(evx("IsError(Try(bad, 2))", &env), Value::Bool(false));
    // 조건이 오류면 오류
    expect_err_in("if(bad, 1, 2)", &env);
    expect_err_in("if(1/0, 1, 2)", &env);
    near(qty(&evx("Try(if(1/0, 1, 2), 9)", &env)).0, 9.0, "Try(if(오류))");
    // 고르지 않은 쪽은 읽지도 않는다
    near(qty(&evx("if(1, 5, bad)", &env)).0, 5.0, "고르지 않은 else 오류");
    near(qty(&evx("if(0, bad, 6)", &env)).0, 6.0, "고르지 않은 then 오류");
    near(qty(&evx("if(1, 5, 1/0)", &env)).0, 5.0, "if(1,5,1/0)");
    near(qty(&evx("if(0, 1/0, 8)", &env)).0, 8.0, "if(0,1/0,8)");
    env.reads.borrow_mut().clear();
    near(qty(&evx("if(1, 5, never_read)", &env)).0, 5.0, "미정의 else");
    near(qty(&evx("if(0, never_read2, 6)", &env)).0, 6.0, "미정의 then");
    near(qty(&evx("Try(7, never_read3)", &env)).0, 7.0, "Try 대체");
    let reads = env.reads.borrow();
    for n in ["never_read", "never_read2", "never_read3"] {
        assert!(!reads.iter().any(|r| r == n), "{n} 를 읽었다(지연 평가 아님): {reads:?}");
    }
}

#[test]
fn if_condition_and_branch_types() {
    for (t, v) in [
        ("if(1 > 0, 1, 2)", 1.0),
        ("if(1 < 0, 1, 2)", 2.0),
        ("if(2, 1, 2)", 1.0),
        ("if(-1, 1, 2)", 1.0),
        ("if(0, 1, 2)", 2.0),
        ("if(0.0, 1, 2)", 2.0),
    ] {
        near(qty(&ev(t)).0, v, t);
    }
    assert_eq!(ev("if(1 == 1, \"yes\", \"no\")"), Value::Str("yes".into()));
    mat(&ev("if(1 > 0, [1, 2], 5)"), 1, 2, &re(&[1.0, 2.0]), "행렬 반환");
    let (x, m) = qty(&ev("if(1, 3 m, 4 s)"));
    near(x, 3.0, "단위 분기");
    assert_eq!(m.dim, dim8(LEN));
    for t in ["if(1 m, 1, 2)", "if(1+1i, 1, 2)", "if(\"a\", 1, 2)", "if(1, 2)"] {
        expect_err(t);
    }
}

#[test]
fn comparisons_and_bool_logic() {
    assert_eq!(ev("1 < 2"), Value::Bool(true));
    assert_eq!(ev("2 <= 2"), Value::Bool(true));
    assert_eq!(ev("3 != 3"), Value::Bool(false));
    assert_eq!(ev("1 m < 2 m"), Value::Bool(true));
    assert_eq!(ev("50 cm < 1 m"), Value::Bool(true));
    assert_eq!(ev("not (1 < 2)"), Value::Bool(false));
    assert_eq!(ev("1 < 2 and 2 < 3"), Value::Bool(true));
    assert_eq!(ev("1 > 2 or 2 < 3"), Value::Bool(true));
    for t in ["1 m < 1 s", "1 m == 1", "1+1i < 2"] {
        expect_err(t);
    }
}

#[test]
fn non_finite_never_flows_as_a_value() {
    for t in [
        "1/0", "0/0", "-1/0", "1e308*10", "10^400", "(1e200)^2", "exp(1000)", "2^2000", "[1e308]*10",
    ] {
        expect_err(t);
    }
    // 오류든 유한 값이든 상관없지만 inf·NaN 값이면 안 된다(§3.5 NaN 금지)
    for t in [
        "∞", "∞ - ∞", "0*∞", "tan(π/2)", "1e-200*1e-200", "ln(0)", "0^-1", "asin(2)", "cosh(710)",
        "sqrt(1e308)^2",
    ] {
        match ev(t) {
            Value::Quantity { v, .. } => assert!(v.is_finite(), "{t}: {v}"),
            Value::Complex { v, .. } => assert!(v.re.is_finite() && v.im.is_finite(), "{t}: {v}"),
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- 8. 함수 정의·바인더

#[test]
fn function_params_shadow_and_arity() {
    let mut env = env_with(&["x := 10"]);
    define(&mut env, "dbl(x) := x*2");
    define(&mut env, "sub(p, q) := p - q*10");
    define(&mut env, "addx(y) := y + x");
    near(qty(&evx("dbl(3)", &env)).0, 6.0, "dbl(3)");
    near(qty(&evx("x", &env)).0, 10.0, "매개변수가 바깥 x 를 바꾸지 않음");
    near(qty(&evx("sub(1, 2)", &env)).0, -19.0, "인자 순서");
    near(qty(&evx("addx(1)", &env)).0, 11.0, "바깥 x 읽기");
    near(qty(&evx("dbl(dbl(2))", &env)).0, 8.0, "중첩 호출");
    for t in ["dbl(1, 2)", "dbl()", "sub(1)", "nosuchfn(1)"] {
        expect_err_in(t, &env);
    }
    let (x, m) = qty(&evx("dbl(3 m)", &env));
    near(x, 6.0, "단위 인자");
    assert_eq!(m.dim, dim8(LEN));
}

#[test]
fn recursion_small_values() {
    let mut env = Env::default();
    define(&mut env, "fact(n) := if(n <= 1, 1, n*fact(n - 1))");
    define(&mut env, "fib(n) := if(n < 2, n, fib(n - 1) + fib(n - 2))");
    for (t, v) in [
        ("fact(0)", 1.0),
        ("fact(1)", 1.0),
        ("fact(5)", 120.0),
        ("fact(10)", 3628800.0),
        ("fact(20)", 2432902008176640000.0),
        ("fib(0)", 0.0),
        ("fib(1)", 1.0),
        ("fib(10)", 55.0),
        ("fib(15)", 610.0),
    ] {
        near(qty(&evx(t, &env)).0, v, t);
    }
}

#[test]
fn recursion_depth_limit_is_2000() {
    // §3.5: 호출 깊이 상한 2,000 — 중첩 호출 2,000 개는 되고 2,001 개째는 오류 값
    big_stack(|| {
        let mut env = Env::default();
        define(&mut env, "cnt(n) := if(n <= 0, 0, 1 + cnt(n - 1))");
        define(&mut env, "lp(n) := lp(n + 1)");
        // cnt(1999): cnt(1999)…cnt(0) 로 중첩 호출 2,000 개
        near(qty(&evx("cnt(1999)", &env)).0, 1999.0, "cnt(1999)");
        near(qty(&evx("cnt(100)", &env)).0, 100.0, "cnt(100)");
        let over = evx("cnt(2000)", &env);
        assert!(
            matches!(&over, Value::Error { code, .. } if code != "parse_failed"),
            "중첩 2,001: {over:?}"
        );
        let inf = evx("lp(0)", &env);
        assert!(inf.is_error(), "무한 재귀는 오류 값이어야 함: {inf:?}");
        near(qty(&evx("Try(lp(0), 3)", &env)).0, 3.0, "Try 가 깊이 오류를 잡음");
        near(qty(&evx("if(1, 5, lp(0))", &env)).0, 5.0, "고르지 않은 무한 재귀는 평가 안 됨");
        assert_eq!(evx("IsError(lp(0))", &env), Value::Bool(true));
    });
}

#[test]
fn sum_product_binder_locality() {
    // 바깥에 k 가 있어도 바인더 안의 k 는 지역
    let env = env_with(&["k := 100", "n := 4", "jj := 10", "i := 2"]);
    near(qty(&evx("sum(k, k, 1, 3)", &env)).0, 6.0, "바깥 k 가림");
    near(qty(&evx("sum(k, k, 1, 3) + k", &env)).0, 106.0, "바인더 뒤 바깥 k 불변");
    near(qty(&evx("sum(k, k, 1, n)", &env)).0, 10.0, "경계는 바깥");
    near(qty(&evx("sum(k*jj, k, 1, 3)", &env)).0, 60.0, "본문에서 바깥 변수 읽기");
    near(qty(&evx("sum(i, i, 0, i)", &env)).0, 3.0, "§7: 마지막 i 는 바깥(0+1+2)");
    near(qty(&evx("product(k, k, 1, 5)", &env)).0, 120.0, "product");
    near(qty(&evx("sum(sum(a1*b1, b1, 1, 2), a1, 1, 2)", &env)).0, 9.0, "중첩 (1+2)+(2+4)");
    near(qty(&evx("sum(sum(k, k, 1, 2), k, 1, 3)", &env)).0, 9.0, "안쪽 k 가 바깥 k 를 가림");
    near(qty(&evx("sum(k^2, k, 1, 3)", &env)).0, 14.0, "k²");
    let (x, m) = qty(&evx("sum(k*1 m, k, 1, 3)", &env));
    near(x, 6.0, "단위 합");
    assert_eq!(m.dim, dim8(LEN));
    expect_err_in("sum(if(k == 1, 1 m, 1 s), k, 1, 2)", &env);
    // 누출 없음: k 가 환경에 없으면 바인더 뒤 k 는 정의 안 됨
    let empty = Env::default();
    near(qty(&evx("sum(k, k, 1, 3)", &empty)).0, 6.0, "환경에 k 없이도 합");
    expect_err_in("sum(k, k, 1, 3) + k", &empty);
    let mut fenv = Env::default();
    define(&mut fenv, "tot(m1) := sum(k, k, 1, m1)");
    near(qty(&evx("tot(4)", &fenv)).0, 10.0, "함수 안 바인더");
    expect_err_in("k", &fenv);
}

#[test]
fn range_definitions_and_step_sign() {
    let mut env = Env::default();
    define(&mut env, "r1 := 0..4");
    define(&mut env, "r2 := 0, -1..-3");
    define(&mut env, "r3 := 0, 0.5..2");
    define(&mut env, "r4 := 5, 4..1");
    assert_eq!(env.values["r1"], Value::Range(Range { start: 0.0, step: 1.0, end: 4.0 }));
    assert_eq!(env.values["r2"], Value::Range(Range { start: 0.0, step: -1.0, end: -3.0 }));
    assert_eq!(env.values["r3"], Value::Range(Range { start: 0.0, step: 0.5, end: 2.0 }));
    assert_eq!(env.values["r4"], Value::Range(Range { start: 5.0, step: -1.0, end: 1.0 }));
    near(qty(&evx("sum(r1^2, r1)", &env)).0, 30.0, "0+1+4+9+16");
    near(qty(&evx("sum(r2, r2)", &env)).0, -6.0, "0-1-2-3");
    near(qty(&evx("sum(r3, r3)", &env)).0, 5.0, "0+.5+1+1.5+2");
    near(qty(&evx("sum(r4, r4)", &env)).0, 15.0, "5+4+3+2+1");
    near(qty(&evx("product(r4, r4)", &env)).0, 120.0, "5!");
    // 범위 변수는 벡터가 아니다(§4.2)
    let e = stmt_in("xx := 2*r1", &env).value;
    assert!(matches!(&e, Value::Error { code, .. } if code != "parse_failed"), "{e:?}");
    // 간격 0 은 무한 반복이라 어디선가 오류여야 한다
    let zero = stmt_in("rz := 0, 0..3", &env).value;
    if !zero.is_error() {
        let mut env2 = Env::default();
        env2.values.insert("rz".into(), zero);
        expect_err_in("sum(rz, rz)", &env2);
    }
}

// ---------------------------------------------------------------- 9. 거듭제곱

#[test]
fn power_negative_base_goes_complex() {
    near_c(cx(&ev("(-8)^(1/3)")), 1.0, 3.0f64.sqrt(), "(-8)^(1/3) = 2e^{iπ/3}");
    near_c(cx(&ev("(-4)^0.5")), 0.0, 2.0, "(-4)^0.5");
    near_c(cx(&ev("(-27)^(1/3)")), 1.5, 3.0 * 3.0f64.sqrt() / 2.0, "(-27)^(1/3) = 3e^{iπ/3}");
    near(qty(&ev("(-2)^2")).0, 4.0, "(-2)^2 는 실수");
    near(qty(&ev("(-2)^3")).0, -8.0, "(-2)^3 은 실수");
    near(qty(&ev("-2^2")).0, -4.0, "-2^2");
    near(qty(&ev("2^3^2")).0, 512.0, "오른 결합");
    near(qty(&ev("2^-1")).0, 0.5, "2^-1");
    near(qty(&ev("10^-2")).0, 0.01, "10^-2");
    near(qty(&ev("8^(1/3)")).0, 2.0, "8^(1/3)");
    near(qty(&ev("2^0.5")).0, 2.0f64.sqrt(), "2^0.5");
    near(qty(&ev("1^1000")).0, 1.0, "1^1000");
    near(qty(&ev("0^2")).0, 0.0, "0^2");
    near(qty(&ev("0^0.5")).0, 0.0, "0^0.5");
}

#[test]
fn power_rational_dimension_exponents() {
    expect_q("(4 m^2)^0.5", 2.0, dim_len(1, 1));
    expect_q("(8 m^3)^(1/3)", 2.0, dim_len(1, 1));
    expect_q("(16 m^4)^0.25", 2.0, dim_len(1, 1));
    expect_q("(9 m^2)^-0.5", 1.0 / 3.0, dim_len(-1, 1));
    expect_q("(2 m)^0", 1.0, dim8(NONE));
    expect_q("(2 m)^2", 4.0, dim8(AREA));
    expect_q("(2 m)^(1/64)", 2.0f64.powf(1.0 / 64.0), dim_len(1, 64));
    expect_q("(4 m)^0.5", 2.0, dim_len(1, 2));
    // 차원 있는 지수, 분모 64 초과, 근사 불가능한 지수는 오류
    for t in ["(2 m)^(2 m)", "2^(1 s)", "(2 m)^(1/65)", "(2 m)^(sqrt(2)/2)", "(2 m)^(1+1i)"] {
        expect_err(t);
    }
}

#[test]
fn power_zero_cases() {
    for t in ["0^-1", "0^-0.5", "(0 m)^-1", "0/0"] {
        expect_err(t);
    }
}

// ---------------------------------------------------------------- 문서가 정하지 않은 곳: 값만 찍는다

#[test]
fn probe_undocumented_behaviour() {
    let lines = [
        "0^0", "20 °C + 5 K", "20 °C - 5 K", "5 K + 5 Δ°C", "5 K - 5 Δ°C", "5 K to Δ°C", "5 Δ°C to K",
        "50 °C > 20 °C", "50 °C == 50 °C", "20 Δ°C - 50 °C", "-(5 Δ°C)", "-(50 °C)", "(50 °C)*1", "(50 °C)^2",
        "sum(k, k, 3, 1)", "product(k, k, 3, 1)", "sum(k, k, 1, 0)", "sum(k, k, 1, 1)",
        "substr(\"hello\", 3, 5)", "substr(\"hello\", 6, 1)", "substr(\"hello\", 5, 0)",
        "substr(\"hello\", 0, 0)", "dot([1i; 0], [1i; 0])", "sign(1 m)", "arg(0)", "1 Hza",
        "1 Hza to rad/s", "tan(π/2)", "asin(2)", "acos(2)", "(-8 m^3)^(1/3)", "concat()",
        "min(\"a\", \"b\")", "[1, 1/0]", "Floor(7, -2)", "Ceil(7, -2)", "[1, 2; 3, 4][1]", "5 rpm * 2", "(5 rpm) / (1 rpm)", "log(100)",
        "round(2.675, 2)", "1 m^(1/3)",
    ];
    for t in lines {
        eprintln!("PROBE {t} => {:?}", ev(t));
    }
}
