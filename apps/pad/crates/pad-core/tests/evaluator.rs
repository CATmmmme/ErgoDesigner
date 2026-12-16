use indexmap::IndexMap;
use num_complex::Complex64;
use pad_core::{
    Environment, Evaluation, Function, UserFunction, Validity, Value, evaluate, evaluate_expr,
};
use pad_parse::{Expr, Kind, Name, Piece, Rhs, Source, Stmt, Target};
use pad_units::{Affine, Axis, Dim, Meta, Period, UnitTable};
use std::{cell::RefCell, collections::BTreeMap, error::Error, sync::Arc};

type TestResult = Result<(), Box<dyn Error>>;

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

fn expression(text: &str) -> Result<Expr, Box<dyn Error>> {
    match pad_parse::parse(text, Kind::Fragment)? {
        Source::Fragment(e) => Ok(e),
        _ => Err("식 AST가 아님".into()),
    }
}

fn run(text: &str, env: &dyn Environment) -> Result<Evaluation, Box<dyn Error>> {
    Ok(evaluate(
        &Source::Fragment(expression(text)?),
        env,
        &UnitTable::builtin(),
    ))
}

fn stmt(text: &str, env: &dyn Environment) -> Result<Evaluation, Box<dyn Error>> {
    Ok(evaluate(
        &pad_parse::parse(text, Kind::Statement)?,
        env,
        &UnitTable::builtin(),
    ))
}

fn define(env: &mut Env, text: &str) -> TestResult {
    let source = pad_parse::parse(text, Kind::Statement)?;
    let value = evaluate(&source, env, &UnitTable::builtin()).value;
    assert!(!value.is_error(), "{text}: {value:?}");
    match (source, value) {
        (
            Source::Statement(Stmt::Def {
                target: Target::Name(n),
                ..
            }),
            value,
        ) => {
            env.values.insert(n.to_string(), value);
        }
        (
            Source::Statement(Stmt::Def {
                target: Target::Func(n, _),
                ..
            }),
            Value::Function(Function::User(f)),
        ) => {
            env.functions.insert(n.to_string(), f);
        }
        _ => return Err("이 시험의 정의 대상이 아님".into()),
    }
    Ok(())
}

fn real(value: &Value) -> Result<(f64, &Meta), Box<dyn Error>> {
    match value {
        Value::Quantity { v, meta, .. } => Ok((*v, meta)),
        _ => Err(format!("실수 값이 아님: {value:?}").into()),
    }
}

fn close(actual: f64, expected: f64) {
    // 정의식의 f64 계산 비교. 표시 자릿수나 TOL로 정답을 느슨하게 하지 않는다.
    assert!(
        (actual - expected).abs() <= expected.abs().max(1.0) * 32.0 * f64::EPSILON,
        "{actual} != {expected}"
    );
}

fn code(v: &Value, expected: &str) {
    assert!(
        matches!(v, Value::Error { code, .. } if code == expected),
        "{v:?}"
    );
}

fn name(text: &str) -> Name {
    Name(vec![Piece {
        sub: false,
        text: text.into(),
    }])
}

fn call(text: &str, args: Vec<Expr>) -> Expr {
    Expr::Call(Box::new(Expr::Ident(name(text))), args)
}

#[test]
fn leader_real_functions_use_real_domains_and_stable_f64_paths() -> TestResult {
    for (text, expected) in [
        ("asin(0.5)", std::f64::consts::FRAC_PI_6),
        ("acos(0.5)", std::f64::consts::FRAC_PI_3),
        ("atan(1)", std::f64::consts::FRAC_PI_4),
        ("asinh(-1e8)", -19.11382792451231),
        ("asinh(1e200)", 461.2101657793691),
        ("tanh(400)", 1.0),
        ("acosh(2)", 1.3169578969248166),
        ("atanh(0.5)", 0.5493061443340548),
        ("tan(1.5707963)", 37320539.634354815),
        ("floor(log(1000))", 3.0),
        ("log(536870912,2)", 29.0),
    ] {
        close(real(&run(text, &())?.value)?.0, expected);
    }
    for k in -100..=100 {
        let x = f64::from(k) / 100.0;
        close(real(&run(&format!("asin({x})"), &())?.value)?.0, x.asin());
        close(real(&run(&format!("acos({x})"), &())?.value)?.0, x.acos());
    }
    assert_eq!(run("log(1000)==3", &())?.value, Value::Bool(true));
    for text in ["tan(π/2)", "cot(π)", "sec(π/2)", "csc(π)", "tan(1e13)"] {
        code(&run(text, &())?.value, "domain_error");
    }
    Ok(())
}

#[test]
fn leader_complex_integer_powers_and_scaled_division_keep_exact_zero_parts() -> TestResult {
    for text in [
        "(1i)^2 == -1",
        "sqrt(-4)^2 == -4",
        "(1+1i)^2 == 2i",
        "(1i)^0 == 1",
    ] {
        assert_eq!(run(text, &())?.value, Value::Bool(true), "{text}");
    }
    for (text, expected) in [
        ("(1+1i)/1e200", Complex64::new(1e-200, 1e-200)),
        ("(1+1i)/1e-170", Complex64::new(1e170, 1e170)),
        ("1i/1e160", Complex64::new(0.0, 1e-160)),
        ("(1e308+1e308i)/(1e308+1e308i)", Complex64::new(1.0, 0.0)),
        (
            "(1e-300+1e-300i)/(1e-300+1e-300i)",
            Complex64::new(1.0, 0.0),
        ),
    ] {
        let v = run(text, &())?.value;
        let actual = match v {
            Value::Complex { v, .. } => v,
            Value::Quantity { v, .. } => Complex64::new(v, 0.0),
            _ => return Err(format!("{text}: {v:?}").into()),
        };
        for (a, e) in [(actual.re, expected.re), (actual.im, expected.im)] {
            if e == 0.0 {
                assert_eq!(a, 0.0);
            } else {
                assert!(
                    (a / e - 1.0).abs() <= 64.0 * f64::EPSILON,
                    "{text}: {actual:?}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn user_absolute_zero_and_kelvin_operand_rules() -> TestResult {
    for text in ["-300 °C", "20 °C - 300 K", "-1 K"] {
        code(&run(text, &())?.value, "temperature_error");
    }
    for (text, expected) in [
        ("20 °C + 5 K to °C", 25.0),
        ("20 °C - 5 K to °C", 15.0),
        ("300 K + 20 °C to °C", 320.0),
    ] {
        close(
            real(&run(text, &())?.display.ok_or("표시 없음")?.numeric)?.0,
            expected,
        );
    }
    assert_eq!(run("300 K > 20 °C", &())?.value, Value::Bool(true));
    let v = run("300 K - 20 °C", &())?.value;
    let (v, m) = real(&v)?;
    close(v, 6.85);
    assert_eq!(m.affine, Affine::Interval);
    close(real(&run("-300 Δ°C", &())?.value)?.0, -300.0);
    Ok(())
}

#[test]
fn user_absolute_functions_and_matrix_zero_or_one_powers_are_errors() -> TestResult {
    for f in [
        "abs", "sign", "round", "floor", "ceil", "trunc", "Re", "Im", "arg",
    ] {
        for arg in ["20 °C", "[20 °C]"] {
            code(
                &run(&format!("{f}({arg})"), &())?.value,
                "temperature_error",
            );
        }
    }
    for text in [
        "mod(25 °C,10 °C)",
        "Round(23.4 °C,1 Δ°C)",
        "Floor(23 °C,5 °C)",
        "Ceil(23 °C,5 °C)",
        "Trunc(23 °C,5 °C)",
        "[20 °C]^0",
        "[20 °C]^1",
        "(20 °C)^1",
    ] {
        code(&run(text, &())?.value, "temperature_error");
    }
    for (text, expected) in [
        ("abs(-5 Δ°C)", 5.0),
        ("sign(-5 Δ°C)", -1.0),
        ("mod(-7 Δ°C,3 Δ°C)", -1.0),
        ("Round(2.5 Δ°C,1 Δ°C)", 3.0),
        ("Re(-5 Δ°C)", -5.0),
        ("Im(-5 Δ°C)", 0.0),
        ("arg(-5 Δ°C)", std::f64::consts::PI),
    ] {
        close(real(&run(text, &())?.value)?.0, expected);
    }
    close(
        real(
            &run("max(20 °C,30 °C) to °C", &())?
                .display
                .ok_or("표시 없음")?
                .numeric,
        )?
        .0,
        30.0,
    );
    Ok(())
}

#[test]
fn leader_error_arguments_and_literal_errors_reach_lazy_handlers() -> TestResult {
    let mut env = Env::default();
    define(&mut env, "f(x) := IsError(x)")?;
    assert_eq!(run("f(1/0)", &env)?.value, Value::Bool(true));
    define(&mut env, "g(x) := Try(x,0)")?;
    assert_eq!(run("g(1/0)", &env)?.value, Value::number(0.0));
    define(&mut env, "h(f,x) := f(x)")?;
    assert_eq!(run("h(IsError,1/0)", &env)?.value, Value::Bool(true));
    assert_eq!(run("IsError([1,1/0])", &())?.value, Value::Bool(true));
    assert_eq!(run("Try([1,1/0],0)", &())?.value, Value::number(0.0));
    code(&run("[1,zzz]", &())?.value, "undefined_name");
    Ok(())
}

#[test]
fn leader_literal_promotion_is_order_independent_and_merges_kelvin_as_absolute() -> TestResult {
    for text in [
        "[1 Hz,1 rad/s]",
        "[1 rad/s,1 Hz]",
        "[20 °C,1 Δ°C]",
        "[20 °C,300 K,\"a\"]",
        "[\"a\",20 °C,300 K]",
    ] {
        assert!(
            matches!(run(text, &())?.value, Value::Array { .. }),
            "{text}"
        );
    }
    for text in ["[20 °C,300 K]", "[300 K,20 °C]"] {
        assert!(
            matches!(
                run(text, &())?.value,
                Value::Matrix {
                    meta: Meta {
                        affine: Affine::AbsTemp,
                        ..
                    },
                    ..
                }
            ),
            "{text}"
        );
    }
    Ok(())
}

#[test]
fn leader_period_conversion_uses_only_the_scalar_operand() -> TestResult {
    for text in ["2*π*Hz to rad/s", "2*π*(1 Hz) to rad/s"] {
        close(
            real(&run(text, &())?.display.ok_or("표시 없음")?.numeric)?.0,
            std::f64::consts::TAU,
        );
    }
    let mut env = Env::default();
    define(&mut env, "x := 2*π")?;
    assert_eq!(run("x*Hz", &env)?.value, run("x*(1 Hz)", &env)?.value);
    assert!(matches!(
        run("[2*π,1]*(1 Hz)", &())?.value,
        Value::Matrix {
            meta: Meta {
                period: Period::Cycle,
                ..
            },
            ..
        }
    ));
    assert!(matches!(
        run("(2*π)*[1 Hz,2 Hz]", &())?.value,
        Value::Matrix {
            meta: Meta {
                period: Period::Angle,
                ..
            },
            ..
        }
    ));
    Ok(())
}

#[test]
fn leader_range_endpoint_and_matrix_folds_use_arithmetic_rules() -> TestResult {
    for (def, n) in [
        ("i := 0,0.1..0.3", 4.0),
        ("i := 0,0.1..0.7", 8.0),
        ("i := 1,1.1..1.3", 4.0),
    ] {
        let mut env = Env::default();
        define(&mut env, def)?;
        assert_eq!(run("sum(1,i)", &env)?.value, Value::number(n));
    }
    assert_eq!(
        run("sum([1,2],i,0,1)", &())?.value,
        run("[2,4]", &())?.value
    );
    assert_eq!(
        run("product([1,2;3,4],i,0,1)", &())?.value,
        run("[7,10;15,22]", &())?.value
    );
    for (text, n) in [("sum(5 m,i,1,0)", 0.0), ("product(5 m,i,1,0)", 1.0)] {
        let v = run(text, &())?.value;
        let (v, m) = real(&v)?;
        assert_eq!(v, n);
        assert!(m.dim.is_dimensionless());
    }
    code(&run("sum(20 °C,i,0,1)", &())?.value, "temperature_error");
    code(
        &run("product(20 °C,i,0,0)", &())?.value,
        "temperature_error",
    );
    Ok(())
}

#[test]
fn leader_root_rounding_underflow_and_negative_zero_boundaries() -> TestResult {
    // PTC Square Root and Nth Root Operator: 음수의 홀수 근은 실수.
    for (text, n) in [
        ("root(-8,3)", -2.0),
        ("root(8,3)", 2.0),
        ("0^0", 1.0),
        ("arg(0)", 0.0),
        ("round(1.005,2)", 1.01),
        ("round(-2.5)", -3.0),
        ("round(7e22,-22)", 7e22),
    ] {
        close(real(&run(text, &())?.value)?.0, n);
    }
    assert_eq!(run("root(-4,2)", &())?.value, run("2i", &())?.value);
    for text in ["root(1,0)", "root(1,-3)", "root(1,1.5)"] {
        code(&run(text, &())?.value, "domain_error");
    }
    assert_eq!(
        run("round(0.15,1)", &())?.value,
        run("Round(0.15,0.1)", &())?.value
    );
    code(&run("1e-400", &())?.value, "non_finite");
    for text in ["round(-0.4)", "ceil(-0.5)", "-0.0"] {
        assert_eq!(real(&run(text, &())?.value)?.0.to_bits(), 0.0_f64.to_bits());
    }
    assert_eq!(run("2 if(1,2,3)", &())?.value, Value::number(4.0));
    Ok(())
}

#[test]
fn leader_unit_depth_matches_parser_for_unrelated_left_terms() -> TestResult {
    let text = format!(
        "1 to {}/({})",
        vec!["m"; 30].join("/"),
        vec!["m"; 40].join("/")
    );
    assert!(
        !run(&text, &())?.value.is_error()
            || !matches!(run(&text,&())?.value,Value::Error{code,..} if code=="depth_limit")
    );
    let flat = format!("1 to {}", vec!["m"; 42].join("/"));
    assert!(!matches!(run(&flat,&())?.value,Value::Error{code,..} if code=="depth_limit"));
    Ok(())
}

#[test]
fn leader_resource_guards_reject_large_shapes_and_shared_nested_arrays() -> TestResult {
    code(&run("identity(20000)", &())?.value, "resource_limit");
    code(&run("identity(4294967296)", &())?.value, "resource_limit");
    let mut env = Env::default();
    let data = Arc::new(vec![Complex64::new(1.0, 0.0); 5000]);
    for (name, rows, cols) in [("a", 5000, 1), ("b", 1, 5000)] {
        env.values.insert(
            name.into(),
            Value::Matrix {
                rows,
                cols,
                data: data.clone(),
                meta: Meta::default(),
                validity: Validity::Complete,
            },
        );
    }
    code(&run("a*b", &env)?.value, "resource_limit");
    define(&mut env, "grow(a,n) := if(n==0,a,grow([a,a],n-1))")?;
    code(&run("grow(\"x\",30)", &env)?.value, "resource_limit");
    // 결과 길이만 2^26을 넘고 입력 문자열은 공유한다. 큰 결과를 할당하지 않는다.
    env.values
        .insert("s".into(), Value::Str("x".repeat(1 << 20).into()));
    code(
        &run(&format!("concat({})", vec!["s"; 65].join(",")), &env)?.value,
        "resource_limit",
    );
    Ok(())
}

#[test]
fn leader_arc_sharing_array_validity_and_iterative_deep_drop() -> TestResult {
    let mut env = Env::default();
    define(&mut env, "a := identity(2)")?;
    let a = env.values.get("a").ok_or("a 없음")?;
    if let (Value::Matrix { data: a, .. }, Value::Matrix { data: b, .. }) =
        (a, run("a", &env)?.value)
    {
        assert!(Arc::ptr_eq(a, &b));
    } else {
        return Err("행렬 아님".into());
    }
    define(&mut env, "arr := [1,\"x\"]")?;
    if let (Some(Value::Array { items: a, .. }), Value::Array { items: b, .. }) =
        (env.values.get("arr"), run("arr", &env)?.value)
    {
        assert!(a.ptr_eq(&b));
    } else {
        return Err("배열 아님".into());
    }
    define(&mut env, "text := \"shared\"")?;
    if let (Some(Value::Str(a)), Value::Str(b)) = (env.values.get("text"), run("text", &env)?.value)
    {
        assert!(a.ptr_eq(&b));
    } else {
        return Err("문자열 아님".into());
    }
    let partial = Value::Quantity {
        v: 1.0,
        meta: Meta::default(),
        validity: Validity::Partial,
    };
    let stale = Value::Quantity {
        v: 1.0,
        meta: Meta::default(),
        validity: Validity::Stale,
    };
    let a = Value::Array {
        rows: 1,
        cols: 2,
        items: vec![stale, partial].into(),
    };
    assert_eq!(a.validity(), Validity::Stale);
    let mut deep = Value::Str("leaf".into());
    for _ in 0..20000 {
        deep = Value::Array {
            rows: 1,
            cols: 1,
            items: vec![deep].into(),
        };
    }
    env.values.insert("deep".into(), deep);
    assert!(!run("deep", &env)?.value.is_error());
    Ok(())
}

#[test]
fn leader_cancelled_flag_stops_large_folds_matrix_and_string_work() -> TestResult {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    struct CancelEnv {
        flag: AtomicBool,
        checks: AtomicUsize,
        env: Env,
        after: usize,
    }
    impl Environment for CancelEnv {
        fn lookup(&self, n: &Name) -> Option<Value> {
            self.env.lookup(n)
        }
        fn cancelled(&self) -> bool {
            if self.checks.fetch_add(1, Ordering::Relaxed) >= self.after {
                self.flag.store(true, Ordering::Relaxed);
            }
            self.flag.load(Ordering::Relaxed)
        }
    }
    for text in [
        "sum(1,i,0,1e15)",
        "product(1,i,0,1e15)",
        "identity(100)*identity(100)",
        "strlen(s)",
        "concat(s,s)",
        "substr(s,0,3000)",
        "a*b",
    ] {
        let mut env = Env::default();
        env.values
            .insert("s".into(), Value::Str("한".repeat(5000).into()));
        let data = Arc::new(vec![Complex64::new(1.0, 0.0); 2500]);
        for n in ["a", "b"] {
            env.values.insert(
                n.into(),
                Value::Matrix {
                    rows: 50,
                    cols: 50,
                    data: data.clone(),
                    meta: Meta::default(),
                    validity: Validity::Complete,
                },
            );
        }
        let env = CancelEnv {
            flag: AtomicBool::new(false),
            checks: AtomicUsize::new(0),
            env,
            after: if text == "a*b" { 10 } else { 2 },
        };
        code(&run(text, &env)?.value, "cancelled");
        assert!(env.flag.load(Ordering::Relaxed));
    }
    assert_eq!(run("[1]^1000000", &())?.value, run("[1]", &())?.value);
    Ok(())
}

#[test]
fn design_3_3_rotation_power_frequency_and_arc_length() -> TestResult {
    let mut env = Env::default();
    for s in [
        "f := 25 Hz",
        "r := 0.2 m",
        "T := 10 N*m",
        "θ := 90 deg",
        "ω := 2*π*f",
        "v := ω*r",
        "P := T*ω",
        "s_arc := r*θ",
    ] {
        define(&mut env, s)?;
    }
    let omega = run("ω", &env)?.value;
    let (w, meta) = real(&omega)?;
    close(w, std::f64::consts::TAU * 25.0);
    assert_eq!(meta.period, Period::Angle);
    let v = run("v", &env)?.value;
    let (v, meta) = real(&v)?;
    close(v, std::f64::consts::TAU * 25.0 * 0.2);
    assert_eq!(meta.dim, Dim::from_integers([1, 0, -1, 0, 0, 0, 0, 0]));
    assert_eq!(meta.period, Period::Lost); // 사용자 2026-11-08: 표지를 가진 값이 차원 있는 값과 곱·나눠지면 표지를 잃었다고 Lost 로 남는다(무차원이 되면 None).
    let p = run("P", &env)?.value;
    let (p, meta) = real(&p)?;
    close(p, 10.0 * std::f64::consts::TAU * 25.0);
    assert_eq!(meta.dim, Dim::from_integers([2, 1, -3, 0, 0, 0, 0, 0]));
    let arc = run("s_arc", &env)?.value;
    let (arc, meta) = real(&arc)?;
    close(arc, 0.2 * std::f64::consts::FRAC_PI_2);
    assert_eq!(meta.dim, Dim::base(Axis::Length));
    Ok(())
}

#[test]
fn conversion_is_display_only_and_uses_original_temperature_meta() -> TestResult {
    let rpm = run("1500 rpm to rad/s", &())?;
    let (si, meta) = real(&rpm.value)?;
    close(si, 1500.0 * std::f64::consts::TAU / 60.0);
    assert_eq!(meta.period, Period::Angle);
    let displayed = rpm.display.ok_or("표시 수치 없음")?;
    assert_eq!(displayed.unit_text, "rad/s");
    close(real(&displayed.numeric)?.0, si);
    let celsius = run("50 °C to K", &())?;
    close(real(&celsius.value)?.0, 50.0 + 273.15);
    assert_eq!(real(&celsius.value)?.1.affine, Affine::AbsTemp);
    close(
        real(&celsius.display.ok_or("온도 표시 없음")?.numeric)?.0,
        50.0 + 273.15,
    );
    let length = stmt("d := 2000 mm = m", &())?;
    close(real(&length.value)?.0, 2000.0 / 1000.0);
    let length = stmt("2000 mm = mm", &())?;
    close(
        real(&length.display.ok_or("길이 표시 없음")?.numeric)?.0,
        2000.0,
    );
    // 식 중간 `to` 는 표시 환산이 조용히 버려지므로 오류다(Craft 대조 12번, 사용자 2026-11-09 "넣기"). 예전에는 SI 값 3 으로 계산됐다.
    code(&run("(2 m to mm) + 1 m", &())?.value, "misplaced_to");
    code(&run("1 m to s", &())?.value, "unit_mismatch");
    code(&run("50 °C + 20 °C", &())?.value, "temperature_error");
    let delta = run("50 °C - 20 °C", &())?.value;
    close(real(&delta)?.0, 50.0 - 20.0);
    assert_eq!(real(&delta)?.1.affine, Affine::Interval);
    code(&run("2*(50 °C)", &())?.value, "temperature_error");
    Ok(())
}

#[test]
fn periods_only_convert_by_the_units_exact_tau_rule() -> TestResult {
    let mut env = Env::default();
    define(&mut env, "f := 4 Hz")?;
    define(&mut env, "ω := 2*π*f")?;
    close(real(&run("ω/(2*π) to Hz", &env)?.value)?.0, 4.0);
    for text in ["f to rad/s", "2*f*π to rad/s", "f + ω", "f == ω"] {
        code(&run(text, &env)?.value, "period_mismatch");
    }
    assert!(!run("f + 1/s", &env)?.value.is_error());
    assert!(!run("ω to 1/s", &env)?.value.is_error());
    let ordinary_rate = run("1 rad/s", &())?.value;
    close(real(&ordinary_rate)?.0, 1.0);
    assert_eq!(real(&ordinary_rate)?.1.period, Period::Angle);
    Ok(())
}

#[test]
fn matrix_promotion_broadcast_arithmetic_and_array_index_only() -> TestResult {
    let v = run("[1,2]+3", &())?.value;
    assert!(
        matches!(v, Value::Matrix { rows: 1, cols: 2, ref data, .. } if data.as_ref() == &vec![Complex64::new(4.0, 0.0), Complex64::new(5.0, 0.0)])
    );
    code(&run("[1,2]+[1,2,3]", &())?.value, "shape_error");
    let array = run("[1 m, 2 s]", &())?.value;
    assert!(matches!(
        array,
        Value::Array {
            rows: 1,
            cols: 2,
            ..
        }
    ));
    code(&run("[1 m, 2 s]+3", &())?.value, "type_error");
    let same = run("[1 m, 2 mm]", &())?.value;
    match same {
        Value::Matrix { data, meta, .. } => {
            close(data[0].re, 1.0);
            close(data[1].re, 2.0 / 1000.0);
            assert_eq!(meta.dim, Dim::base(Axis::Length));
        }
        _ => return Err("같은 차원 원소가 Matrix로 승격되지 않음".into()),
    }
    code(&run("[1 m, 2 mm] + 3", &())?.value, "unit_mismatch");
    let squared = run("[1,2;3,4]^2", &())?.value;
    assert!(
        matches!(squared, Value::Matrix { ref data, .. } if data.iter().map(|z| z.re).collect::<Vec<_>>() == vec![7.0,10.0,15.0,22.0])
    );
    let identity = run("[1 m,2 m;3 m,4 m]^0", &())?.value;
    assert!(
        matches!(identity, Value::Matrix { ref data, ref meta, .. } if data.iter().map(|z| z.re).collect::<Vec<_>>() == vec![1.0,0.0,0.0,1.0] && meta.dim.is_dimensionless())
    );
    code(&run("[1,2;3,4]^-1", &())?.value, "unsupported");
    close(real(&run("det([1,2;3,4])", &())?.value)?.0, -2.0); // F1 이후 pad-num 연결
    code(&run("[1,2]^2", &())?.value, "shape_error");
    code(&run("[1,2]/[1,2]", &())?.value, "unsupported");
    close(
        real(&run("([1,2]*[3;4])[0,0]", &())?.value)?.0,
        1.0 * 3.0 + 2.0 * 4.0,
    );
    close(real(&run("(3-[1,2])[0]", &())?.value)?.0, 3.0 - 1.0);
    close(real(&run("(6/[2,3])[1]", &())?.value)?.0, 6.0 / 3.0);
    Ok(())
}

#[test]
fn transpose_dot_cross_and_origin() -> TestResult {
    close(real(&run("transpose([1,2;3,4])[0,1]", &())?.value)?.0, 3.0);
    close(
        real(&run("dot([1,2,3],[4;5;6])", &())?.value)?.0,
        1.0 * 4.0 + 2.0 * 5.0 + 3.0 * 6.0,
    );
    close(real(&run("dot([1i,2],[1i,2])", &())?.value)?.0, 1.0 + 4.0);
    close(real(&run("cross([1,0,0],[0,1,0])[2]", &())?.value)?.0, 1.0);
    close(real(&run("([1,0,0] × [0,1,0])[2]", &())?.value)?.0, 1.0);
    code(&run("2 × 3", &())?.value, "type_error");
    code(&run("[1,2][2]", &())?.value, "index_error");
    close(real(&run("[1 m,2 s][1]", &())?.value)?.0, 2.0);
    let mut env = Env::default();
    define(&mut env, "ORIGIN := 1")?;
    close(real(&run("[7,8][1]", &env)?.value)?.0, 7.0);
    close(real(&run("[1,2;3,4][2,1]", &env)?.value)?.0, 3.0);
    close(real(&run("row([1,2;3,4],2)[2]", &env)?.value)?.0, 4.0);
    close(real(&run("col([1,2;3,4],1)[2]", &env)?.value)?.0, 3.0);
    code(&run("[7,8][0]", &env)?.value, "index_error");
    define(&mut env, "ORIGIN := -2")?;
    close(real(&run("[7,8][-1]", &env)?.value)?.0, 8.0);
    define(&mut env, "ORIGIN := 0.5")?;
    code(&run("[7,8][1]", &env)?.value, "index_error");
    Ok(())
}

#[test]
fn rational_dimensions_complex_principal_branch_and_nonfinite_errors() -> TestResult {
    for (expr, numerator, denominator) in
        [("m^0.5", 1, 2), ("m^(1/3)", 1, 3), ("m^(-1/64)", -1, 64)]
    {
        let v = run(expr, &())?.value;
        let p = real(&v)?.1.dim.exponents()[0];
        assert_eq!(*p.numer(), numerator);
        assert_eq!(*p.denom(), denominator);
    }
    for expr in ["m^π", "m^(1/65)", "m^1e-20"] {
        code(&run(expr, &())?.value, "invalid_exponent");
    }
    code(&run("2^(1 m)", &())?.value, "unit_mismatch");
    let sqrt = run("sqrt(9 m^2)", &())?.value;
    close(real(&sqrt)?.0, 3.0);
    assert_eq!(real(&sqrt)?.1.dim, Dim::base(Axis::Length));
    let complex = run("sqrt(-1)", &())?.value;
    assert!(
        matches!(complex, Value::Complex { v, .. } if (v-Complex64::new(0.0,1.0)).norm() < 1e-14)
    );
    let complex = run("(-1)^(1/3)", &())?.value;
    assert!(
        matches!(complex, Value::Complex { v, .. } if (v - Complex64::from_polar(1.0,std::f64::consts::PI/3.0)).norm() < 1e-14)
    );
    close(real(&run("abs(3 m + 4i*m)", &())?.value)?.0, 5.0);
    for expr in ["0/0", "1/0", "0^-1"] {
        code(&run(expr, &())?.value, "division_by_zero");
    }
    for expr in ["1e308*1e308", "exp(10000)", "1e999", "∞"] {
        code(&run(expr, &())?.value, "non_finite");
    }
    code(&run("ln(0)", &())?.value, "domain_error");
    close(real(&run("0^0", &())?.value)?.0, 1.0);
    close(
        real(&run("0x1F + 0b10 + 0o7", &())?.value)?.0,
        31.0 + 2.0 + 7.0,
    );
    close(real(&run("5!", &())?.value)?.0, 5.0 * 4.0 * 3.0 * 2.0);
    code(&run("(-1)!", &())?.value, "domain_error");
    Ok(())
}

#[test]
fn errors_keep_origin_and_special_forms_only_evaluate_selected_branches() -> TestResult {
    let mut env = Env::default();
    let upstream = Value::Error {
        code: "upstream".into(),
        msg: "상류 오류".into(),
        origin: Some("r17".into()),
    };
    env.values.insert("broken".into(), upstream.clone());
    assert_eq!(run("broken + 1", &env)?.value, upstream);
    close(real(&run("Try(broken, 7)", &env)?.value)?.0, 7.0);
    assert_eq!(run("IsError(broken)", &env)?.value, Value::Bool(true));
    assert_eq!(run("IsError(1/0)", &env)?.value, Value::Bool(true));
    assert_eq!(run("IsError(Try(1/0,2))", &env)?.value, Value::Bool(false));
    env.reads.borrow_mut().clear();
    close(real(&run("Try(7, never_read)", &env)?.value)?.0, 7.0);
    assert!(!env.reads.borrow().iter().any(|n| n == "never_read"));
    // pad-parse는 if를 P3 예약어로 거부한다. 공개 AST에서는 지시서의 지연 평가 계약을 제공한다.
    let conditional = call(
        "if",
        vec![
            expression("1 == 1")?,
            expression("7")?,
            expression("never_read")?,
        ],
    );
    close(
        real(&evaluate_expr(&conditional, &env, &UnitTable::builtin()))?.0,
        7.0,
    );
    assert!(!env.reads.borrow().iter().any(|n| n == "never_read"));
    let conditional = call(
        "if",
        vec![expression("0")?, expression("1/0")?, expression("8")?],
    );
    close(
        real(&evaluate_expr(&conditional, &env, &UnitTable::builtin()))?.0,
        8.0,
    );
    code(&run("Try(1)", &env)?.value, "arity_error");
    Ok(())
}

#[test]
fn functions_shadow_parameters_lexically_and_support_function_arguments() -> TestResult {
    let mut env = Env::default();
    for text in [
        "x := 10",
        "f(x) := x^2+1",
        "h(t) := x+t",
        "g(x) := h(1)",
        "apply(fun,x) := fun(x)",
        "shadow(m) := 2 m",
    ] {
        define(&mut env, text)?;
    }
    close(real(&run("f(3)", &env)?.value)?.0, 3.0_f64.powi(2) + 1.0);
    close(real(&run("g(99)", &env)?.value)?.0, 10.0 + 1.0);
    close(
        real(&run("apply(f,4)", &env)?.value)?.0,
        4.0_f64.powi(2) + 1.0,
    );
    close(real(&run("shadow(5)", &env)?.value)?.0, 2.0 * 5.0);
    close(real(&run("(f)(2)", &env)?.value)?.0, 2.0_f64.powi(2) + 1.0);
    code(&run("f(1,2)", &env)?.value, "arity_error");
    code(&run("missing(1)", &env)?.value, "undefined_name");
    Ok(())
}

#[test]
fn function_depth_two_thousand_boundary_on_64_mib_stack() -> TestResult {
    let handle = std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| -> Result<(), String> {
            let mut env = Env::default();
            let parse = |s| expression(s).map_err(|e| e.to_string());
            let body = call(
                "if",
                vec![parse("n == 0")?, parse("0")?, parse("1+f(n-1)")?],
            );
            env.functions.insert(
                "f".into(),
                Arc::new(UserFunction {
                    params: vec![name("n")],
                    body: Rhs::Expr(body),
                }),
            );
            let good = run("f(1999)", &env).map_err(|e| e.to_string())?.value;
            close(real(&good).map_err(|e| e.to_string())?.0, 1999.0);
            code(
                &run("f(2000)", &env).map_err(|e| e.to_string())?.value,
                "call_depth",
            );
            define(&mut env, "loop(x) := loop(x)").map_err(|e| e.to_string())?;
            code(
                &run("loop(0)", &env).map_err(|e| e.to_string())?.value,
                "call_depth",
            );
            define(&mut env, "a(x) := b(x)").map_err(|e| e.to_string())?;
            define(&mut env, "b(x) := a(x)").map_err(|e| e.to_string())?;
            code(
                &run("a(0)", &env).map_err(|e| e.to_string())?.value,
                "call_depth",
            );
            Ok(())
        })?;
    handle
        .join()
        .map_err(|_| "평가 스레드 패닉")?
        .map_err(|e| e.into())
}

#[test]
fn binder_scope_is_only_the_body_and_range_variables_are_not_vectors() -> TestResult {
    let mut env = Env::default();
    define(&mut env, "i := 3")?;
    close(
        real(&run("sum(i^2,i,1,i)", &env)?.value)?.0,
        1.0 + 4.0 + 9.0,
    );
    close(
        real(&run("product(i,i,1,4)", &env)?.value)?.0,
        1.0 * 2.0 * 3.0 * 4.0,
    );
    define(&mut env, "r := 0,0.1..1")?;
    close(
        real(&run("sum(r,r)", &env)?.value)?.0,
        (0..=10).map(|i| f64::from(i) / 10.0).sum(),
    );
    define(&mut env, "down := 3,2..1")?;
    close(
        real(&run("sum(down,down)", &env)?.value)?.0,
        3.0 + 2.0 + 1.0,
    );
    close(real(&run("sum(i,i,3,1)", &env)?.value)?.0, 0.0);
    close(real(&run("product(i,i,3,1)", &env)?.value)?.0, 1.0);
    close(
        real(&run("sum(sum(i+j,j,1,i),i,1,2)", &env)?.value)?.0,
        (1.0 + 1.0) + (2.0 + 1.0) + (2.0 + 2.0),
    );
    close(real(&run("i", &env)?.value)?.0, 3.0);
    code(&run("2*r", &env)?.value, "type_error");
    code(&stmt("r := 1,1..3", &env)?.value, "invalid_range");
    close(real(&run("integral(x,x,0,1)", &env)?.value)?.0, 0.5); // F2(W4-4)부터 정적분은 계산한다
    code(&run("integral(x,x)", &env)?.value, "unsupported"); // 부정적분은 기호 계산
    code(&run("limit(x,x,0)", &env)?.value, "unsupported");
    Ok(())
}

#[test]
fn records_and_validity_survive_field_index_and_display_reading() -> TestResult {
    let mut env = Env::default();
    for validity in [Validity::Partial, Validity::Unsupported, Validity::Stale] {
        let fields = IndexMap::from([
            ("load".into(), Value::number(12.0)),
            ("to".into(), Value::number(3.0)),
        ]);
        env.values
            .insert("R".into(), Value::Record { fields, validity });
        let v = run("R.load", &env)?.value;
        close(real(&v)?.0, 12.0);
        assert_eq!(v.validity(), validity);
        code(&run("R.load+1", &env)?.value, "incomplete_input");
        close(real(&run("Try(R.load+1,7)", &env)?.value)?.0, 7.0);
        assert_eq!(run("IsError(R.load+1)", &env)?.value, Value::Bool(true));
        assert_eq!(run("R.to", &env)?.value.validity(), validity);
        code(&run("R.absent", &env)?.value, "missing_field");
        let v = run("[R.load,2][0]", &env)?.value;
        assert_eq!(v.validity(), validity);
        code(&run("[R.load,2][0]+1", &env)?.value, "incomplete_input");
        let result = run("R.load to %", &env)?;
        assert_eq!(result.value.validity(), validity);
        assert_eq!(
            result
                .display
                .ok_or("불완전 값 표시 없음")?
                .numeric
                .validity(),
            validity
        );
    }
    code(&run("sin(R.load)", &env)?.value, "incomplete_input");
    code(&run("1 + R", &env)?.value, "incomplete_input");
    Ok(())
}

#[test]
fn builtin_constants_and_unambiguous_functions() -> TestResult {
    close(real(&run("TOL", &())?.value)?.0, 0.001);
    close(real(&run("CTOL", &())?.value)?.0, 0.001);
    close(real(&run("sin(90 deg)", &())?.value)?.0, 1.0);
    close(real(&run("cos(0)+tan(0)", &())?.value)?.0, 1.0);
    close(real(&run("ln(e)", &())?.value)?.0, 1.0);
    close(real(&run("log(100)", &())?.value)?.0, 2.0);
    close(real(&run("log(8,2)", &())?.value)?.0, 3.0);
    code(&run("sin(1 m)", &())?.value, "unit_mismatch");
    assert_eq!(
        run("not (1 < 2) or (2 == 2)", &())?.value,
        Value::Bool(true)
    );
    assert_eq!(run("1 xor 0", &())?.value, Value::Bool(true));
    code(&run("0 and \"x\"", &())?.value, "type_error");
    code(&run("log(1,1)", &())?.value, "domain_error");
    assert!(
        matches!(run("ln(-1)", &())?.value, Value::Complex { v, .. } if (v-Complex64::new(0.0,std::f64::consts::PI)).norm() < 1e-14)
    );
    let mut env = Env::default();
    for s in [
        "m := 5",
        "π := 3",
        "TOL := 0.01",
        "sin(x) := x+1",
        "x_1 := 7",
        "x := 9",
    ] {
        define(&mut env, s)?;
    }
    close(real(&run("2 m", &env)?.value)?.0, 10.0);
    close(real(&run("π", &env)?.value)?.0, 3.0);
    close(real(&run("TOL", &env)?.value)?.0, 0.01);
    close(real(&run("sin(3)", &env)?.value)?.0, 4.0);
    close(real(&run("x_1 + x", &env)?.value)?.0, 7.0 + 9.0);
    let result = run("10 to m", &env)?;
    close(
        real(&result.display.ok_or("가린 단위 표시 없음")?.numeric)?.0,
        10.0 / 5.0,
    );
    Ok(())
}

#[test]
fn public_ast_and_environment_values_fail_as_values() -> TestResult {
    let mut expr = Expr::Num("1".into());
    for _ in 0..65 {
        expr = Expr::Paren(Box::new(expr));
    }
    code(
        &evaluate_expr(&expr, &(), &UnitTable::builtin()),
        "depth_limit",
    );
    let mut env = Env::default();
    env.values.insert(
        "bad".into(),
        Value::Quantity {
            v: f64::NAN,
            meta: Meta::default(),
            validity: Validity::Complete,
        },
    );
    code(&run("bad+1", &env)?.value, "non_finite");
    code(&run("bad", &env)?.value, "non_finite");
    close(real(&run("Try(bad,2)", &env)?.value)?.0, 2.0);
    env.values.insert(
        "bad".into(),
        Value::Matrix {
            rows: 2,
            cols: 2,
            data: vec![].into(),
            meta: Meta::default(),
            validity: Validity::Complete,
        },
    );
    code(&run("bad*1", &env)?.value, "shape_error");
    code(&run("bad[0,0]", &env)?.value, "shape_error");
    code(&stmt("x[0] := 1", &env)?.value, "unsupported");
    code(&stmt("unit u := m", &env)?.value, "unsupported");
    code(&stmt("clear(x)", &env)?.value, "unsupported");
    Ok(())
}

#[test]
fn range_indices_read_vectors_matrices_and_mixed_arrays() -> TestResult {
    let mut env = Env::default();
    define(&mut env, "i := 0..1")?;
    let result = run("[4,5,6][i]", &env)?.value;
    assert!(
        matches!(result, Value::Matrix { rows: 1, cols: 2, ref data, .. } if data.iter().map(|z|z.re).collect::<Vec<_>>() == vec![4.0,5.0])
    );
    let result = run("[1,2;3,4][i,1]", &env)?.value;
    assert!(
        matches!(result, Value::Matrix { rows: 2, cols: 1, ref data, .. } if data.iter().map(|z|z.re).collect::<Vec<_>>() == vec![2.0,4.0])
    );
    assert!(matches!(
        run("[1 m,2 s,3 m][i]", &env)?.value,
        Value::Array {
            rows: 1,
            cols: 2,
            ..
        }
    ));
    define(&mut env, "i := 0..5")?;
    code(&run("[4,5,6][i]", &env)?.value, "index_error");
    Ok(())
}

#[test]
fn partial_record_arrays_cannot_lose_validity_through_nested_indexing() -> TestResult {
    let mut env = Env::default();
    let nested = Value::Array {
        rows: 1,
        cols: 1,
        items: vec![Value::Array {
            rows: 1,
            cols: 1,
            items: vec![Value::number(4.0)].into(),
        }]
        .into(),
    };
    env.values.insert(
        "R".into(),
        Value::Record {
            fields: IndexMap::from([("data".into(), nested)]),
            validity: Validity::Partial,
        },
    );
    let v = run("R.data[0][0]", &env)?.value;
    assert_eq!(v.validity(), Validity::Partial);
    code(&run("R.data[0][0]+1", &env)?.value, "incomplete_input");
    Ok(())
}

#[test]
fn public_unit_resolution_supports_user_tables_rational_powers_and_shadowing() -> TestResult {
    let mut units = UnitTable::builtin();
    let definition = pad_parse::parse("unit N_per_mm2 := N/mm^2", Kind::Statement)?;
    let Source::Statement(Stmt::UnitDef { name, unit }) = definition else {
        return Err("단위 정의가 아님".into());
    };
    let resolved = pad_core::resolve_unit(&unit, &(), &units).map_err(|v| format!("{v:?}"))?;
    units.define(name, resolved)?;
    let source = Source::Fragment(expression("200 N_per_mm2 to MPa")?);
    let result = evaluate(&source, &(), &units);
    close(real(&result.value)?.0, 200.0 * 1e6);
    close(
        real(&result.display.ok_or("사용자 단위 표시 없음")?.numeric)?.0,
        200.0,
    );
    let result = run("4 MPa*m^0.5 to Pa*m^(1/2)", &())?;
    close(
        real(&result.display.ok_or("유리수 단위 표시 없음")?.numeric)?.0,
        4.0 * 1e6,
    );
    let source = pad_parse::parse("x = (m/s)^2", Kind::Statement);
    assert!(source.is_err()); // grammar의 단위 묶음 뒤 지수는 범위 밖이다.
    let mut env = Env::default();
    define(&mut env, "m := 5")?;
    let Source::Statement(Stmt::UnitDef { unit, .. }) =
        pad_parse::parse("unit scale := m", Kind::Statement)?
    else {
        return Err("단위 정의가 아님".into());
    };
    let u = pad_core::resolve_unit(&unit, &env, &units).map_err(|v| format!("{v:?}"))?;
    close(u.factor, 5.0);
    assert!(u.dim.is_dimensionless());
    Ok(())
}

#[test]
fn finite_real_quotients_do_not_overflow_complex_intermediates() -> TestResult {
    close(real(&run("1e308/1e308", &())?.value)?.0, 1.0);
    close(real(&run("1e-300/1e-300", &())?.value)?.0, 1.0);
    for input in [
        "[1,2] + 1/0",
        "1/0 + [1,2]",
        "1/0 to m",
        "dot([1 m,2 s],[1,2])",
    ] {
        assert!(run(input, &())?.value.is_error(), "{input}");
    }
    Ok(())
}

#[test]
fn if_source_uses_boolean_or_real_conditions_and_only_the_selected_branch() -> TestResult {
    // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/conditional_branching.html
    for (text, expected) in [
        ("if(1,7,1/0)", 7.0),
        ("if(-2,7,missing)", 7.0),
        ("if (0,1/0,2)", 2.0),
        ("if(1>2,missing,3)", 3.0),
        ("if(1<2,4,missing)", 4.0),
    ] {
        close(real(&run(text, &())?.value)?.0, expected);
    }
    assert_eq!(
        run("if(0,missing,\"yes\")", &())?.value,
        Value::Str("yes".into())
    );
    code(&run("if(1i,1,2)", &())?.value, "type_error");
    code(&run("if(1 m,1,2)", &())?.value, "unit_mismatch");
    code(&run("if(1/0,1,2)", &())?.value, "division_by_zero");
    code(&run("if(1,2)", &())?.value, "arity_error");
    Ok(())
}

#[test]
fn literal_unit_runs_preserve_markers_without_guessing_from_values() -> TestResult {
    for text in ["1 rad/s + 1 Hz", "60 rpm + 1 Hz", "1 rad/s to Hz"] {
        code(&run(text, &())?.value, "period_mismatch");
    }
    for text in ["rad/s", "1*(rad/s)", "1 rad/s", "1*rad^1/s"] {
        let value = run(text, &())?.value;
        assert_eq!(real(&value)?.1.period, Period::Angle, "{text}");
    }
    let mut env = Env::default();
    define(&mut env, "θ := 2 rad")?;
    for text in ["1/s", "θ/(1 s)"] {
        assert_eq!(
            real(&run(text, &env)?.value)?.1.period,
            Period::None,
            "{text}"
        );
    }
    // 리더 2026-11-08 오염 규칙: 표지를 가진 입력이 있는 연산은 보존 연산(표지 없는 무차원 수와의 곱·나눗셈, 같은 표지끼리의 합·비교, 같은 종류 비율, 단위 변환) 말고는 모두 Lost.
    assert_eq!(real(&run("2 rad/s*3 s", &env)?.value)?.1.period, Period::Lost);
    close(real(&run("2 rad/s*3 s", &())?.value)?.0, 6.0);
    for text in ["5 °C/min", "4186 J/(kg*°C)", "2 kg*°C", "kg*°C"] {
        let value = run(text, &())?.value;
        code(&value, "temperature_error");
        assert!(
            matches!(value, Value::Error { ref msg, .. } if msg.contains("Δ°C")),
            "{text}: {value:?}"
        );
    }
    close(real(&run("4186 J/(kg*Δ°C)", &())?.value)?.0, 4186.0);
    close(
        real(
            &run("1 kg*m/s^2 to N", &())?
                .display
                .ok_or("표시 없음")?
                .numeric,
        )?
        .0,
        1.0,
    );
    close(
        real(
            &run("3 m^2 to m^2", &())?
                .display
                .ok_or("표시 없음")?
                .numeric,
        )?
        .0,
        3.0,
    );
    close(
        real(
            &run("2*20 °C to °C", &())?
                .display
                .ok_or("표시 없음")?
                .numeric,
        )?
        .0,
        40.0,
    );
    define(&mut env, "rad := 5")?;
    assert_eq!(real(&run("1 rad/s", &env)?.value)?.1.period, Period::None);
    close(real(&run("1 rad/s", &env)?.value)?.0, 5.0);
    define(&mut env, "s := 2")?;
    close(real(&run("1 rad/s", &env)?.value)?.0, 2.5);
    Ok(())
}

#[test]
fn negative_real_square_roots_have_exactly_zero_real_part() -> TestResult {
    for (text, expected) in [("sqrt(-4)", 2.0), ("(-4)^0.5", 2.0), ("(-1 m)^0.5", 1.0)] {
        match run(text, &())?.value {
            Value::Complex { v, .. } => {
                assert_eq!(v.re, 0.0, "{text}");
                assert_eq!(v.im, expected, "{text}");
            }
            value => panic!("{text}: {value:?}"),
        }
    }
    Ok(())
}

#[test]
fn ptc_polar_angles_use_xy_order_compatible_units_and_principal_branch() -> TestResult {
    // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/polar_angles.html
    for (text, expected) in [
        ("atan2(0,1)", std::f64::consts::FRAC_PI_2),
        ("atan2(1,0)", 0.0),
        ("atan2(-1,0)", std::f64::consts::PI),
        ("atan2(0,-1)", -std::f64::consts::FRAC_PI_2),
        ("atan2(1 m,1000 mm)", std::f64::consts::FRAC_PI_4),
    ] {
        close(real(&run(text, &())?.value)?.0, expected);
    }
    code(&run("atan2(0,0)", &())?.value, "domain_error");
    code(&run("atan2(1 m,1 s)", &())?.value, "unit_mismatch");
    code(&run("atan2(1i,1)", &())?.value, "type_error");
    Ok(())
}

#[test]
fn ptc_inverse_hyperbolic_and_reciprocal_trigonometric_functions() -> TestResult {
    // 아래 각 함수의 정의에서 얻는 항등값(기대값을 구현에서 복사하지 않음).
    // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/inverse_trigonometric_functions.html
    // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/hyperbolic_functions.html
    // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/inverse_hyperbolic_functions.html
    // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/trigonometric_functions.html
    for (text, expected) in [
        ("asin(1)", std::f64::consts::FRAC_PI_2),
        ("acos(1)", 0.0),
        ("atan(1)", std::f64::consts::FRAC_PI_4),
        ("sinh(0)", 0.0),
        ("cosh(0)", 1.0),
        ("tanh(0)", 0.0),
        ("asinh(0)", 0.0),
        ("acosh(1)", 0.0),
        ("atanh(0)", 0.0),
        ("cot(π/4)", 1.0),
        ("sec(0)", 1.0),
        ("csc(π/2)", 1.0),
    ] {
        close(real(&run(text, &())?.value)?.0, expected);
    }
    assert_eq!(run("asin([0;1])", &())?.value, run("[0;π/2]", &())?.value);
    for text in ["asin(1 m)", "cosh(1 s)", "cot(1 m)"] {
        code(&run(text, &())?.value, "unit_mismatch");
    }
    code(&run("cot(0)", &())?.value, "domain_error");
    code(&run("csc(0)", &())?.value, "domain_error");
    code(&run("sec(1e13)", &())?.value, "domain_error");
    code(&run("atan(1,2)", &())?.value, "arity_error");
    code(&run("asin([0,1;0,1])", &())?.value, "type_error");
    let acosh_zero = run("acosh(0)", &())?.value;
    match acosh_zero {
        Value::Complex { v, .. } => {
            close(v.re, 0.0);
            close(v.im, std::f64::consts::FRAC_PI_2);
        }
        value => panic!("복소 주가지가 아님: {value:?}"),
    }
    Ok(())
}

#[test]
fn ptc_rounding_distinguishes_decimal_digits_threshold_units_and_complex_components() -> TestResult
{
    // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/truncation_and_rounding_functions.html
    // floor(-2.6)=-3, trunc(-2.6)=-2는 페이지의 인쇄 예제.
    for (text, expected) in [
        ("floor(-2.6)", -3.0),
        ("trunc(-2.6)", -2.0),
        ("ceil(-2.6)", -2.0),
        ("round(2.5)", 3.0),
        ("round(-2.5)", -3.0),
        ("round(2.125,2)", 2.13),
        ("round(125,-1)", 130.0),
        ("Floor(25,7)", 21.0),
        ("Ceil(25,7)", 28.0),
        ("Round(25,7)", 28.0),
        ("Trunc(-25,7)", -21.0),
        ("Floor(-25,-7)", -28.0),
        ("Ceil(-25,-7)", -21.0),
        ("round(1.25,1000)", 1.25),
        ("round(1.25,-1000)", 0.0),
    ] {
        close(real(&run(text, &())?.value)?.0, expected);
    }
    // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/example_truncation_and_roundoff_functions.html
    // 페이지의 단위·복소수 예제를 그대로 사용.
    close(
        real(
            &run("Ceil(3.23 m,ft) to ft", &())?
                .display
                .ok_or("표시 없음")?
                .numeric,
        )?
        .0,
        11.0,
    );
    close(
        real(
            &run("Round(0.12345678 ft,0.001 ft) to ft", &())?
                .display
                .ok_or("표시 없음")?
                .numeric,
        )?
        .0,
        0.123,
    );
    assert_eq!(
        run("Trunc(25+67i,7)", &())?.value,
        run("21+63i", &())?.value
    );
    assert_eq!(run("round(2.5-2.5i)", &())?.value, run("3-3i", &())?.value);
    assert_eq!(
        run("Floor([2.6;3.4],[1;2])", &())?.value,
        run("[2;2]", &())?.value
    );
    assert_eq!(run("Ceil(2.1,[1;2])", &())?.value, run("[3;4]", &())?.value);
    for text in ["floor(1 m)", "round(1 m)", "Round(1 m,1 s)"] {
        code(&run(text, &())?.value, "unit_mismatch");
    }
    code(&run("Round(1,0)", &())?.value, "domain_error");
    code(&run("round(1,0.5)", &())?.value, "domain_error");
    code(&run("Floor(1,1i)", &())?.value, "type_error");
    code(&run("Floor([1;2],[1;2;3])", &())?.value, "shape_error");
    Ok(())
}

#[test]
fn ptc_sign_and_mod_keep_the_dividend_sign() -> TestResult {
    // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/sign_functions.html
    // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/gcd_lcm_and_mod.html
    for (text, expected) in [
        ("sign(-2)", -1.0),
        ("sign(0)", 0.0),
        ("sign(2 m)", 1.0),
        ("mod(-5,3)", -2.0),
        ("mod(5,-3)", 2.0),
        ("mod(-5,-3)", -2.0),
    ] {
        close(real(&run(text, &())?.value)?.0, expected);
    }
    close(
        real(
            &run("mod(5 m,2000 mm) to m", &())?
                .display
                .ok_or("표시 없음")?
                .numeric,
        )?
        .0,
        1.0,
    );
    assert_eq!(
        run("sign([-2;0;2])", &())?.value,
        run("[-1;0;1]", &())?.value
    );
    code(&run("sign(1i)", &())?.value, "type_error");
    code(&run("mod(1,0)", &())?.value, "division_by_zero");
    code(&run("mod(1 m,1 s)", &())?.value, "unit_mismatch");
    Ok(())
}

#[test]
fn ptc_extrema_accept_matrix_arguments_and_take_complex_components_separately() -> TestResult {
    // 인쇄 예제 V=[3;-2+2i;-1;1]: min=-2, max=3+2i.
    // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/example_finding_min_max_of_an_array.html
    assert_eq!(
        run("min([3;-2+2i;-1;1])", &())?.value,
        run("-2", &())?.value
    );
    assert_eq!(
        run("max([3;-2+2i;-1;1])", &())?.value,
        run("3+2i", &())?.value
    );
    // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/maxima_and_minima_of_an_array.html
    assert_eq!(run("max([1,3;2,4],5)", &())?.value, Value::number(5.0));
    close(
        real(
            &run("min([2 m,3000 mm],1 m) to m", &())?
                .display
                .ok_or("표시 없음")?
                .numeric,
        )?
        .0,
        1.0,
    );
    close(
        real(
            &run("max([2 m,3000 mm],1 m) to m", &())?
                .display
                .ok_or("표시 없음")?
                .numeric,
        )?
        .0,
        3.0,
    );
    code(&run("min(1 m,1 s)", &())?.value, "unit_mismatch");
    code(&run("max(1 Hz,1 rad/s)", &())?.value, "period_mismatch");
    code(&run("min()", &())?.value, "arity_error");
    code(&run("min(\"a\",\"b\")", &())?.value, "unsupported");
    close(
        real(&run("5 min to s", &())?.display.ok_or("표시 없음")?.numeric)?.0,
        300.0,
    );
    close(real(&run("(min)(2,1)", &())?.value)?.0, 1.0);
    let mut env = Env::default();
    define(&mut env, "min(x) := -x")?;
    close(real(&run("min(2)", &env)?.value)?.0, -2.0);
    Ok(())
}

#[test]
fn ptc_complex_parts_preserve_units_and_arg_returns_principal_angle() -> TestResult {
    // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/complex_number_functions.html
    assert_eq!(
        run("Re([1+2i,3;4i,5])", &())?.value,
        run("[1,3;0,5]", &())?.value
    );
    assert_eq!(
        run("Im([1+2i,3;4i,5])", &())?.value,
        run("[2,0;4,0]", &())?.value
    );
    close(
        real(
            &run("Re((3+4i)*m) to m", &())?
                .display
                .ok_or("표시 없음")?
                .numeric,
        )?
        .0,
        3.0,
    );
    close(
        real(
            &run("Im((3+4i)*m) to m", &())?
                .display
                .ok_or("표시 없음")?
                .numeric,
        )?
        .0,
        4.0,
    );
    close(real(&run("arg(-1)", &())?.value)?.0, std::f64::consts::PI);
    close(
        real(&run("arg(1i*m)", &())?.value)?.0,
        std::f64::consts::FRAC_PI_2,
    );
    code(&run("arg([1,2;3,4])", &())?.value, "type_error");
    Ok(())
}

#[test]
fn ptc_strings_count_characters_and_substr_starts_at_zero_independently_of_origin() -> TestResult {
    // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/string_functions.html
    // 페이지의 "yes" 첫 글자 y는 0번이라는 예제.
    let mut env = Env::default();
    define(&mut env, "ORIGIN := 1")?;
    assert_eq!(
        run("substr(\"yes\",0,1)", &env)?.value,
        Value::Str("y".into())
    );
    assert_eq!(
        run("concat(\"yes\",\"!\",\"한글\")", &env)?.value,
        Value::Str("yes!한글".into())
    );
    close(real(&run("strlen(\"한글🙂\")", &env)?.value)?.0, 3.0);
    assert_eq!(
        run("substr(\"한글🙂\",1,2)", &env)?.value,
        Value::Str("글🙂".into())
    );
    assert_eq!(
        run("substr(\"\",0,0)", &env)?.value,
        Value::Str(String::new().into())
    );
    code(&run("substr(\"yes\",-1,1)", &env)?.value, "domain_error");
    code(&run("substr(\"yes\",1,4)", &env)?.value, "index_error");
    code(&run("substr(\"yes\",0.5,1)", &env)?.value, "domain_error");
    code(&run("concat(\"yes\",1)", &env)?.value, "type_error");
    Ok(())
}

#[test]
fn ptc_array_sizes_last_origin_and_identity() -> TestResult {
    // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/dimensions_of_a_matrix.html
    // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/number_of_elements_in_a_vector.html
    // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/functions_for_creating_arrays.html
    let mut env = Env::default();
    define(&mut env, "ORIGIN := 1")?;
    for (text, expected) in [
        ("rows([1,2;3,4])", 2.0),
        ("cols([1,2;3,4])", 2.0),
        ("rows(3)", 0.0),
        ("cols(\"yes\")", 0.0),
        ("length([1 m;2 m;3 m])", 3.0),
        ("last([1;2;3])", 3.0),
        ("rows([1 m,2 s])", 1.0),
        ("cols([1 m,2 s])", 2.0),
        ("length([1 m;2 s])", 2.0),
    ] {
        close(real(&run(text, &env)?.value)?.0, expected);
    }
    close(real(&run("last([1;2;3])", &())?.value)?.0, 2.0);
    assert_eq!(
        run("identity(3)", &env)?.value,
        run("[1,0,0;0,1,0;0,0,1]", &())?.value
    );
    code(&run("length([1,2])", &())?.value, "type_error");
    for text in [
        "identity(0)",
        "identity(-1)",
        "identity(1.5)",
        "identity(1e200)",
    ] {
        code(&run(text, &())?.value, "domain_error");
    }
    code(&run("identity(1 m)", &())?.value, "unit_mismatch");
    let partial = Value::Matrix {
        rows: 1,
        cols: 1,
        data: vec![Complex64::new(1.0, 0.0)].into(),
        meta: Meta::default(),
        validity: Validity::Partial,
    };
    env.values.insert("A".into(), partial);
    code(&run("rows(A)", &env)?.value, "incomplete_input");
    Ok(())
}
