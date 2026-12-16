//! pad-sym 시험. 앞 절은 보조 없이(encode·decode), 뒤 절은 개발 PC 의 파이썬(SymPy 1.14)으로 실제 보조 프로세스를 띄운다.
//! 파이썬 위치: 환경변수 `PAD_SYM_PYTHON`, 없으면 `py -3` 의 `sys.executable`. 없으면 건너뛰지 않고 실패한다.
use pad_parse::ast::Expr;
use pad_parse::{Kind as PKind, Source};
use pad_sym::{Arg, Config, Dim, Kind, Query, Scope, Service, decode_expr, encode_expr};
use pad_units::{Axis, UnitTable};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

fn parse(src: &str) -> Expr {
    match pad_parse::parse(src, PKind::Fragment) {
        Ok(Source::Fragment(e)) => e,
        other => panic!("{src}: {other:?}"),
    }
}

fn dims(pairs: &[(&str, Dim)]) -> BTreeMap<String, Dim> {
    pairs.iter().map(|(n, d)| ((*n).to_string(), d.clone())).collect()
}

fn length() -> Dim {
    Dim::base(Axis::Length)
}

fn time() -> Dim {
    Dim::base(Axis::Time)
}

// ---- 보조 없이 ---------------------------------------------------------------------------------------------------------

#[test]
fn regression_unit_factor_and_exact_decimal() {
    // NIST SP 811 부록 B.8: 1 ft = 0.3048 m 정확히 → 3048/10000 (약분은 SymPy 몫). 소수 리터럴도 정확한 유리수(정의서 1.2-2).
    let units = UnitTable::builtin();
    let sc = Scope { units: &units, symbols: BTreeMap::new() };
    let (n, m) = encode_expr(&parse("2 ft"), &sc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(n, json!(["Mul", ["Num", "2"], ["Rat", "3048", "10000"]]));
    assert_eq!(m.dim, length());
    let (n, _) = encode_expr(&parse("0.5"), &sc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(n, json!(["Rat", "5", "10"]));
    let (n, _) = encode_expr(&parse("1.5e-3"), &sc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(n, json!(["Rat", "15", "10000"]));
}

#[test]
fn regression_symbol_carries_dim_tag() {
    let units = UnitTable::builtin();
    let accel = length().checked_div(&time().checked_mul(&time()).unwrap_or_default()).unwrap_or_default();
    let sc = Scope { units: &units, symbols: dims(&[("a", accel)]) };
    let (n, m) = encode_expr(&parse("a"), &sc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(n, json!(["Sym", "a", {"dim": {"L": 1, "T": -2}}]));
    assert_eq!(m.dim.exponents()[0], pad_units::Ratio::from_integer(1));
}

#[test]
fn edge_dimension_errors_never_reach_sympy() {
    let units = UnitTable::builtin();
    let sc = Scope { units: &units, symbols: BTreeMap::new() };
    for bad in ["1 m + 1 s", "sin(1 m)", "exp(2 s)", "2^(1 m)", "1 m == 1 s"] {
        let r = encode_expr(&parse(bad), &sc);
        assert!(r.is_err(), "{bad} 는 차원 오류여야 함: {r:?}");
    }
    // 좋은 쪽: 같은 차원의 합·거듭제곱·제곱근.
    let ok = encode_expr(&parse("sqrt(4 m^2) + 1 m"), &sc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(ok.1.dim, length());
    // 온도 오프셋 단위는 기호 식에서 거부.
    assert!(encode_expr(&parse("20 °C"), &sc).is_err());
    // 지수가 리터럴이 아닌 단위 있는 값.
    assert!(encode_expr(&parse("(1 m)^y"), &sc).is_err());
}

#[test]
fn edge_decode_roundtrip_and_unreadable_nodes() {
    let e = decode_expr(&json!(["Add", ["Mul", ["Rat", "-1", "2"], ["Sym", "x"]], ["Pow", ["Sym", "y"], ["Num", "2"]], ["Const", "pi"]]))
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(pad_parse::print(&Source::Fragment(e)), "-(1/2)*x + y^2 + π");
    // 해 목록은 열 벡터.
    let list = decode_expr(&json!(["List", ["Num", "-2"], ["Num", "2"]])).unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(list, Expr::Matrix(rows) if rows.len() == 2 && rows[0].len() == 1));
    // 생성 변수 _z1 도 이름으로 읽힌다.
    assert!(decode_expr(&json!(["Sym", "_z1"])).is_ok());
    // 수치로 못 읽는 것은 이유와 함께 Err.
    assert!(decode_expr(&json!(["Piecewise"])).is_err());
    assert!(decode_expr(&json!(["Integral", ["Sym", "x"]])).is_err());
    assert!(decode_expr(&json!("x")).is_err());
}

// ---- 실제 보조 프로세스 ------------------------------------------------------------------------------------------------

fn python() -> PathBuf {
    if let Ok(p) = std::env::var("PAD_SYM_PYTHON") {
        return p.into();
    }
    let out = Command::new("py").args(["-3", "-c", "import sys;print(sys.executable)"]).output().unwrap_or_else(|e| panic!("py -3 실행 실패: {e}"));
    String::from_utf8_lossy(&out.stdout).trim().into()
}

fn service(timeout_ms: u64, cap: usize) -> Service {
    Service::new(Config {
        python: python(),
        script: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../py/sympy_sidecar.py"),
        timeout: Duration::from_millis(timeout_ms),
        cache_capacity: cap,
    })
}

#[cfg(windows)]
fn pid_alive(pid: u32) -> bool {
    let out = Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/NH"]).output().unwrap_or_else(|e| panic!("{e}"));
    String::from_utf8_lossy(&out.stdout).contains(&pid.to_string())
}

/// 리눅스: /proc/<pid>/stat 의 상태가 Z(좀비, 끝났지만 거두지 않음)이거나 파일이 없으면 죽은 것이다.
#[cfg(not(windows))]
fn pid_alive(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| s.rsplit(')').next().is_some_and(|r| !r.trim_start().starts_with('Z')))
}

fn q(op: &str, src: &str, vars: &[&str]) -> Query {
    let mut q = Query::new(op, parse(src));
    q.vars = vars.iter().map(|s| (*s).to_string()).collect();
    q
}

fn show(a: &pad_sym::Answer) -> String {
    a.expr.clone().map(|e| pad_parse::print(&Source::Fragment(e))).unwrap_or_default()
}

#[test]
fn golden_unit_product_and_derivative() {
    // 정의서 8절 예제: (3 m)(4 m) -> simplify = 12 m² ; d/dt (a t²/2), a: m/s², t: s -> a t (단위 m/s). 손 계산.
    let units = UnitTable::builtin();
    let mut svc = service(10_000, 100);
    let sc = Scope { units: &units, symbols: BTreeMap::new() };
    let a = svc.run(&q("simplify", "(3 m) (4 m)", &[]), &sc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(a.kind, Kind::Expr, "{a:?}");
    assert_eq!(show(&a), "12");
    assert_eq!(a.dim, length().checked_mul(&length()).unwrap_or_default());

    let accel = length().checked_div(&time().checked_mul(&time()).unwrap_or_default()).unwrap_or_default();
    let sc = Scope { units: &units, symbols: dims(&[("a", accel), ("t", time())]) };
    let d = svc.run(&q("diff", "a*t^2/2", &["t"]), &sc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(d.kind, Kind::Expr, "{d:?}");
    assert_eq!(show(&d), "a*t");
    assert_eq!(d.dim, length().checked_div(&time()).unwrap_or_default());
    assert_eq!(svc.spawns(), 1, "보조는 한 번만 띄운다");
}

#[test]
fn golden_solve_with_units() {
    // x^2 == 4 m^2, x: 길이 → x = ±2 (SI 값), 차원 L. 손 계산: x = ±√4.
    let units = UnitTable::builtin();
    let mut svc = service(10_000, 100);
    let sc = Scope { units: &units, symbols: dims(&[("x", length())]) };
    let a = svc.run(&q("solve", "x^2 == 4 m^2", &["x"]), &sc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(a.kind, Kind::Solutions, "{a:?}");
    assert_eq!(a.value, Some(json!(["List", ["Num", "-2"], ["Num", "2"]])));
    assert_eq!(a.dim, length());
    assert!(matches!(a.expr, Some(Expr::Matrix(ref rows)) if rows.len() == 2));
    // 유리수 지수·실제 단위 배율: ∫₀¹ x dx with x in cm 은 차원 L² — 적분 구간 차원 검사.
    let sc = Scope { units: &units, symbols: dims(&[("x", length())]) };
    let mut iq = q("integrate", "x", &["x"]);
    iq.args = vec![Arg::Expr(parse("0 m")), Arg::Expr(parse("2 m"))];
    let i = svc.run(&iq, &sc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(show(&i), "2");
    assert_eq!(i.dim, length().checked_mul(&length()).unwrap_or_default());
    iq.args = vec![Arg::Expr(parse("0 s")), Arg::Expr(parse("2 m"))];
    assert_eq!(svc.run(&iq, &sc).map(|a| a.kind).unwrap_or(Kind::Cancelled), Kind::Error, "구간 차원이 다르면 SymPy 에 가지 않고 오류");
}

#[test]
fn regression_dimension_error_spawns_nothing() {
    let units = UnitTable::builtin();
    let mut svc = service(10_000, 100);
    let sc = Scope { units: &units, symbols: BTreeMap::new() };
    let a = svc.run(&q("simplify", "1 m + 1 s", &[]), &sc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(a.kind, Kind::Error);
    assert!(a.note.is_some_and(|n| n.contains("차원")));
    assert_eq!(svc.spawns(), 0);
    // 단위 있는 식에 아직 차원 규칙이 없는 키워드는 막는다.
    let b = svc.run(&q("laplace", "1 m", &["t"]), &sc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(b.kind, Kind::Error);
}

#[test]
fn regression_second_identical_request_is_cache_hit() {
    let units = UnitTable::builtin();
    let mut svc = service(10_000, 100);
    let sc = Scope { units: &units, symbols: BTreeMap::new() };
    let first = svc.run(&q("expand", "(x + 1)^3", &[]), &sc).unwrap_or_else(|e| panic!("{e}"));
    assert!(!first.cached);
    // 골든: 이항 전개 x³+3x²+3x+1 (정의서 2절 expand 예제 1).
    assert_eq!(terms(&first), ["1", "3*x", "3*x^2", "x^3"]); // 항 순서는 SymPy 몫
    let pid = svc.pid();
    let second = svc.run(&q("expand", "(x + 1)^3", &[]), &sc).unwrap_or_else(|e| panic!("{e}"));
    assert!(second.cached, "같은 식 두 번째는 LRU 적중");
    assert_eq!(show(&second), show(&first));
    assert_eq!(svc.pid(), pid);
    // assume 이 다르면 다른 키(정의서 13절).
    let mut other = q("simplify", "sqrt(x^2)", &[]);
    let plain = svc.run(&other, &sc).unwrap_or_else(|e| panic!("{e}"));
    other.assume.insert("x".into(), vec!["positive".into()]);
    let pos = svc.run(&other, &sc).unwrap_or_else(|e| panic!("{e}"));
    assert!(!pos.cached);
    assert_ne!(show(&plain), show(&pos));
    assert_eq!(show(&pos), "x");
}

#[test]
fn edge_lru_evicts_oldest_and_keeps_recent() {
    let units = UnitTable::builtin();
    let mut svc = service(10_000, 2);
    let sc = Scope { units: &units, symbols: BTreeMap::new() };
    let run = |svc: &mut Service, s: &str| svc.run(&q("expand", s, &[]), &sc).unwrap_or_else(|e| panic!("{e}")).cached;
    assert!(!run(&mut svc, "(x + 1)^2"));
    assert!(!run(&mut svc, "(x + 2)^2"));
    assert!(run(&mut svc, "(x + 1)^2")); // 1번을 최근으로
    assert!(!run(&mut svc, "(x + 3)^2")); // 가득 참 → 가장 오래된 2번이 나감
    assert_eq!(svc.cache_len(), 2);
    assert!(run(&mut svc, "(x + 1)^2"));
    assert!(!run(&mut svc, "(x + 2)^2"));
}

#[test]
fn regression_timeout_kills_process_and_restarts() {
    // (x+y+z)^250 의 전개는 수 초 걸린다(아래에서 시간 초과 300 ms 보다 훨씬 길다).
    let units = UnitTable::builtin();
    let mut svc = service(300, 100);
    let sc = Scope { units: &units, symbols: BTreeMap::new() };
    let mut cold = q("expand", "(x + 1)^2", &[]);
    cold.timeout = Some(Duration::from_secs(20)); // 첫 SymPy 호출은 느리다
    let warm = svc.run(&cold, &sc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(warm.kind, Kind::Expr);
    let old = svc.pid().unwrap_or(0);
    assert!(old != 0 && pid_alive(old));
    let slow = q("expand", "(x + y + z)^250", &[]);
    let t = std::time::Instant::now();
    let a = svc.run(&slow, &sc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(a.kind, Kind::Timeout, "{a:?}");
    assert!(t.elapsed() < Duration::from_secs(5), "시간 초과 뒤 바로 돌아와야 함: {:?}", t.elapsed());
    assert_eq!(a.note.as_deref(), Some(pad_sym::TIMEOUT_NOTE));
    assert_eq!(svc.pid(), None, "죽인 뒤 프로세스 핸들 없음");
    assert!(!pid_alive(old), "프로세스가 실제로 사라져야 함");
    // 시간 초과 답은 캐시하지 않는다 — 다시 물어도 또 시간 초과(캐시 적중이 아님).
    // 재시작: 다음 요청이 새 프로세스로 정상 답한다.
    let mut again = q("expand", "(x + 2)^2", &[]);
    again.timeout = Some(Duration::from_secs(20)); // 새 프로세스의 첫 SymPy 호출은 느리다
    let after = svc.run(&again, &sc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(after.kind, Kind::Expr);
    assert_eq!(svc.spawns(), 2);
    assert_ne!(svc.pid(), Some(old));
    // 대기열: 시간 초과가 나면 남은 요청은 cancelled.
    let results = svc.run_all(&[slow.clone(), q("expand", "(x + 5)^2", &[]), q("expand", "(x + 6)^2", &[])], &sc);
    let kinds: Vec<_> = results.iter().map(|r| r.as_ref().map(|a| a.kind).unwrap_or(Kind::Error)).collect();
    assert_eq!(kinds, [Kind::Timeout, Kind::Cancelled, Kind::Cancelled]);
}

#[test]
fn edge_cancel_handle_stops_running_request() {
    let units = UnitTable::builtin();
    let mut svc = service(30_000, 100);
    let sc = Scope { units: &units, symbols: BTreeMap::new() };
    svc.run(&q("expand", "(x + 1)^2", &[]), &sc).unwrap_or_else(|e| panic!("{e}"));
    let old = svc.pid().unwrap_or(0);
    let flag = svc.cancel_handle();
    let stopper = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        flag.store(true, std::sync::atomic::Ordering::SeqCst);
    });
    let a = svc.run(&q("expand", "(x + y + z)^250", &[]), &sc).unwrap_or_else(|e| panic!("{e}"));
    let _ = stopper.join();
    assert_eq!(a.kind, Kind::Cancelled, "{a:?}");
    assert!(!pid_alive(old));
    // 깃발은 내려가고 다음 요청은 정상.
    assert_eq!(svc.run(&q("expand", "(x + 7)^2", &[]), &sc).map(|a| a.kind).unwrap_or(Kind::Error), Kind::Expr);
}

fn terms(a: &pad_sym::Answer) -> Vec<String> {
    let mut t: Vec<String> = show(a).split(" + ").map(str::to_string).collect();
    t.sort();
    t
}
