//! 공개 근거 기능(Craft 대조 `docs/reviews/2026-11-09_craft_gap.md`, 사용자 2026-11-09 "7개 모두 넣기"): g_n·furlong·rod 단위, erf·erfc,
//! median·분산·표준편차, 식 중간 `to` 오류. 정답은 구현값이 아니라 아래 공개 근거의 값이다.
// mpmath 40자리 참값을 17자리로 옮겨 적은 표라 clippy 의 "자리 과다" 경고를 끈다(줄이면 출처 값과 글이 달라진다).
#![allow(clippy::excessive_precision)]
use num_complex::Complex64;
use pad_core::{Environment, Evaluation, Validity, Value, evaluate};
use pad_parse::{Kind, Name};
use pad_units::{Meta, UnitTable};
use std::{collections::BTreeMap, error::Error};

type TestResult = Result<(), Box<dyn Error>>;

#[derive(Default)]
struct Env(BTreeMap<String, Value>);

impl Environment for Env {
    fn lookup(&self, name: &Name) -> Option<Value> {
        self.0.get(&name.to_string()).cloned()
    }
}

fn run_in(text: &str, env: &dyn Environment) -> Result<Evaluation, Box<dyn Error>> {
    Ok(evaluate(&pad_parse::parse(text, Kind::Statement).or_else(|_| pad_parse::parse(text, Kind::Fragment))?, env, &UnitTable::builtin()))
}

fn run(text: &str) -> Result<Evaluation, Box<dyn Error>> {
    run_in(text, &())
}

fn num(text: &str) -> Result<(f64, Meta), Box<dyn Error>> {
    match run(text)?.value {
        Value::Quantity { v, meta, .. } => Ok((v, meta)),
        other => Err(format!("{text}: 실수 값이 아님 {other:?}").into()),
    }
}

fn code(text: &str, env: &dyn Environment, expected: &str) -> TestResult {
    let v = run_in(text, env)?.value;
    assert!(matches!(&v, Value::Error { code, .. } if code == expected), "{text}: {v:?}");
    Ok(())
}

fn rel(actual: f64, expected: f64, tol: f64, what: &str) {
    assert!((actual - expected).abs() <= expected.abs() * tol, "{what}: {actual:e} != {expected:e} (허용 상대 {tol:e})");
}

fn same_dim(a: &Meta, text: &str) -> Result<bool, Box<dyn Error>> {
    Ok(a.dim == num(text)?.1.dim)
}

// ---- 단위 ----

/// NIST SP 811 B.8: g_n = 9.806 65 E+00 m/s²(정확). HB 44 (2026) App. C: 16 1/2 ft = 1 rod, 40 rods = 1 furlong = 660 ft, 국제 피트 0.3048 m(B.8 정확).
#[test]
fn golden_g_n_furlong_rod_against_nist() -> TestResult {
    let (g, meta) = num("g_n")?;
    assert_eq!(g, 9.80665);
    assert!(same_dim(&meta, "1 m/s^2")?);
    rel(num("3 g_n")?.0, 29.41995, 1e-15, "3 g_n");
    assert_eq!(num("(1 kgf) / (1 g_n * 1 kg)")?.0, 1.0); // kgf 는 B.8 에서 같은 g_n 으로 정의(표 `table.rs`).

    let (rod, meta) = num("1 rod")?;
    assert!(same_dim(&meta, "1 m")?);
    rel(rod, 5.0292, 1e-15, "rod = 16.5 ft = 5.0292 m");
    rel(num("1 furlong")?.0, 201.168, 1e-15, "furlong = 660 ft = 201.168 m");
    rel(num("(1 furlong) / (1 rod)")?.0, 40.0, 1e-15, "40 rods = 1 furlong");
    rel(num("(8 furlong) / (1 mi)")?.0, 1.0, 1e-15, "8 furlongs = 1 mile = 5280 ft");
    rel(num("(1 rod) / (1 ft)")?.0, 16.5, 1e-15, "16 1/2 ft = 1 rod");

    let shown = run("1 furlong to m")?.display.ok_or("표시 수치 없음")?;
    assert_eq!(shown.unit_text, "m");
    Ok(())
}

#[test]
fn edge_new_unit_names_do_not_swallow_prefixes_or_shadow_users() -> TestResult {
    // 사용자 정의가 단위를 가린다(grammar §5): rod := 3 이면 `2 rod` 는 6. g(그램) 은 그대로.
    let mut env = Env::default();
    env.0.insert("rod".into(), Value::number(3.0));
    assert!(matches!(run_in("2 rod", &env)?.value, Value::Quantity { v, .. } if v == 6.0));
    rel(num("1 g")?.0, 0.001, 1e-15, "g 는 그램");
    code("1 m to g_n", &(), "unit_mismatch")?;
    Ok(())
}

// ---- erf / erfc ----

/// 참값: mpmath 1.3.0 40자리 `erf`·`erfc` 를 17자리로 쓴 것(독립 임의 정밀도 구현, BSD). `refvals.py` 의 출력과 같다.
/// 거친 대조: A&S Table 7.1 / Wikipedia "Error function" 값표 9자리 (0.5→0.520499878, 1→0.842700793, 2→0.995322265, 3→0.999977910).
#[test]
fn golden_erf_erfc_against_mpmath_and_published_table() -> TestResult {
    let rows: [(f64, f64, f64); 13] = [
        (0.01, 0.011283415555849617, 0.98871658444415038),
        (0.1, 0.11246291601828489, 0.88753708398171511),
        (0.5, 0.52049987781304654, 0.47950012218695346),
        (1.0, 0.84270079294971487, 0.15729920705028513),
        (1.5, 0.96610514647531073, 0.033894853524689273),
        (2.0, 0.99532226501895273, 0.0046777349810472658),
        (3.0, 0.99997790950300141, 2.2090496998585441e-5),
        (4.0, 0.9999999845827421, 1.5417257900280019e-8),
        (5.0, 0.99999999999846254, 1.5374597944280349e-12),
        (6.0, 1.0, 2.1519736712498913e-17),
        (10.0, 1.0, 2.0884875837625448e-45),
        (20.0, 1.0, 5.3958656116079009e-176),
        (26.0, 1.0, 5.6631924088561428e-296),
    ];
    let mut worst = 0.0_f64;
    for (x, erf, erfc) in rows {
        for (name, expected) in [("erf", erf), ("erfc", erfc)] {
            let got = num(&format!("{name}({x:e})"))?.0;
            worst = worst.max((got - expected).abs() / expected);
            rel(got, expected, 1e-15, &format!("{name}({x})"));
        }
    }
    println!("erf/erfc 최대 상대 오차 {worst:e}");
    for (x, table) in [(0.5, 0.520499878), (1.0, 0.842700793), (2.0, 0.995322265), (3.0, 0.999977910)] {
        assert!((num(&format!("erf({x})"))?.0 - table).abs() < 5e-10, "표 값 {x}");
    }
    Ok(())
}

#[test]
fn edge_erf_symmetry_zero_limits_and_vectors() -> TestResult {
    assert_eq!(num("erf(0)")?.0, 0.0);
    assert_eq!(num("erfc(0)")?.0, 1.0);
    rel(num("erf(-0.5)")?.0, -0.52049987781304654, 1e-15, "홀함수");
    rel(num("erfc(-3)")?.0, 1.9999779095030014, 1e-15, "erfc(-x)=2-erfc(x)");
    assert_eq!(num("erf(1e300)")?.0, 1.0);
    assert_eq!(num("erfc(1e300)")?.0, 0.0);
    assert_eq!(num("erfc(-1e300)")?.0, 2.0);
    // 벡터는 요소별.
    let Value::Matrix { data, .. } = run("erf([0; 1])")?.value else { return Err("벡터가 아님".into()) };
    assert_eq!(data.len(), 2);
    rel(data[1].re, 0.84270079294971487, 1e-15, "erf([0;1])[1]");
    // 경계: 단위·복소·NaN·인자 수.
    code("erf(1 m)", &(), "unit_mismatch")?;
    code("erf(2i)", &(), "type_error")?;
    code("erf(1, 2)", &(), "arity_error")?;
    let mut env = Env::default();
    env.0.insert("bad".into(), Value::Quantity { v: f64::NAN, meta: Meta::default(), validity: Validity::Complete });
    code("erf(bad)", &env, "non_finite")?;
    code("erfc(bad)", &env, "non_finite")?;
    Ok(())
}

// ---- median / 분산 / 표준편차 ----

/// 참값: Python 3 `statistics` 문서 예제(https://docs.python.org/3/library/statistics.html) — median([1,3,5])=3, median([1,3,5,7])=4.0,
/// variance([2.75,1.75,1.25,0.25,0.5,1.25,3.5])=1.3720238095238095, pvariance([0.0,0.25,0.25,1.25,1.5,1.75,2.75,3.25])=1.25,
/// stdev([1.5,2.5,2.5,2.75,3.25,4.75])=1.0810874155219827, pstdev(같은 자료)=0.986893273527251.
#[test]
fn golden_median_variance_stdev_against_python_docs() -> TestResult {
    assert_eq!(num("median(1, 3, 5)")?.0, 3.0);
    assert_eq!(num("median([1, 3, 5, 7])")?.0, 4.0);
    rel(num("variance(2.75, 1.75, 1.25, 0.25, 0.5, 1.25, 3.5)")?.0, 1.3720238095238095, 1e-15, "variance");
    rel(num("pvariance([0, 0.25, 0.25, 1.25, 1.5, 1.75, 2.75, 3.25])")?.0, 1.25, 1e-15, "pvariance");
    rel(num("stdev([1.5, 2.5, 2.5, 2.75, 3.25, 4.75])")?.0, 1.0810874155219827, 1e-15, "stdev");
    rel(num("pstdev([1.5, 2.5, 2.5, 2.75, 3.25, 4.75])")?.0, 0.986893273527251, 1e-15, "pstdev");
    // 손계산: 1e9+{4,7,13,16} 의 평균 편차 −6,−3,3,6 → 제곱합 90 → 표본 30, 모집단 22.5 (큰 평균에서 상쇄 없음).
    assert_eq!(num("variance(1000000004, 1000000007, 1000000013, 1000000016)")?.0, 30.0);
    assert_eq!(num("pvariance(1000000004, 1000000007, 1000000013, 1000000016)")?.0, 22.5);
    Ok(())
}

#[test]
fn edge_statistics_units_mixed_arguments_and_errors() -> TestResult {
    // 단위: 분산은 제곱, 표준편차·median 은 원래 단위. 값은 SI.
    let (v, meta) = num("variance(1 m, 2 m, 3 m)")?;
    assert_eq!(v, 1.0);
    assert!(same_dim(&meta, "1 m^2")?);
    let (s, meta) = num("stdev([1 mm, 2 mm, 3 mm])")?;
    rel(s, 1e-3, 1e-15, "stdev mm");
    assert!(same_dim(&meta, "1 m")?);
    // 호환 단위 섞기(m 과 mm)는 SI 로 합쳐 짝수 개 median = 가운데 둘의 평균.
    let (m, meta) = num("median(1 m, 2 mm)")?;
    rel(m, 0.501, 1e-15, "median(1 m, 2 mm)");
    assert!(same_dim(&meta, "1 m")?);
    // 스칼라·벡터를 섞어도 된다. 원소 하나인 모집단은 0, 표본은 오류.
    assert_eq!(num("median(7, [1; 9; 5])")?.0, 6.0);
    assert_eq!(num("pvariance(4)")?.0, 0.0);
    assert_eq!(num("median(4)")?.0, 4.0);
    code("variance(4)", &(), "domain_error")?;
    code("stdev([4])", &(), "domain_error")?;
    // 경계: 다른 차원·복소·문자열·인자 없음·빈 배열·NaN·절대 온도.
    code("median(1 m, 2 s)", &(), "unit_mismatch")?;
    code("median([1 m, 2 s])", &(), "unit_mismatch")?;
    code("variance(1, 2i)", &(), "type_error")?;
    code("median(\"a\", \"b\")", &(), "type_error")?;
    code("median()", &(), "arity_error")?;
    code("variance(20 °C, 30 °C)", &(), "temperature_error")?;
    let mut env = Env::default();
    env.0.insert("empty".into(), Value::Array { rows: 0, cols: 1, items: Vec::new().into() });
    env.0.insert("bad".into(), Value::Quantity { v: f64::NAN, meta: Meta::default(), validity: Validity::Complete });
    for f in ["median", "variance", "pvariance", "stdev", "pstdev"] {
        code(&format!("{f}(empty)"), &env, "shape_error")?;
        code(&format!("{f}(1, bad)"), &env, "non_finite")?;
    }
    // 오염 규칙: 주기 표지(Hz)를 가진 값의 분산·표준편차는 표지를 지우지 않고 Lost 로, median 은 원소 표지를 보존.
    let m = run("median(1 Hz, 3 Hz)")?.value;
    assert!(matches!(&m, Value::Quantity { meta, .. } if meta.period == pad_units::Period::Cycle), "{m:?}");
    let s = run("pstdev(1 Hz, 3 Hz)")?.value;
    assert!(matches!(&s, Value::Quantity { meta, .. } if meta.period == pad_units::Period::Lost), "{s:?}");
    // 복소 인자가 Complex64 로 들어와도 같은 오류.
    let mut env = Env::default();
    env.0.insert("z".into(), Value::Complex { v: Complex64::new(1.0, 1.0), meta: Meta::default(), validity: Validity::Complete });
    code("median(z, 1)", &env, "type_error")?;
    Ok(())
}

// ---- 식 중간 `to` ----

#[test]
fn regression_to_inside_an_expression_is_an_error_not_silently_dropped() -> TestResult {
    for text in [
        "(2 m to mm) + 1 m",
        "1 m + (2 m to mm)",
        "-(2 m to mm)",
        "(2 m to mm) * 3",
        "2 * (2 m to mm)",
        "(2 m to mm)^2",
        "sin((1 rad to rad))",
        "max(1 m to mm, 2 m)",
        "[1 m to mm, 2 m]",
        "((4 m to mm))!",
    ] {
        let v = run(text)?.value;
        assert!(matches!(&v, Value::Error { code, .. } if code == "misplaced_to"), "{text}: {v:?}");
    }
    // 맨 끝·괄호만·Try·if 가 고른 결과는 그대로 표시 환산을 낸다.
    for text in ["2 m to mm", "(2 m to mm)", "Try(2 m to mm, 0)", "if(1, 2 m to mm, 0 m)", "2 m to mm to ft"] {
        let e = run(text)?;
        assert!(!e.value.is_error() && e.display.is_some(), "{text}: {e:?}");
    }
    // 환산 없이 쓰던 식은 그대로.
    rel(num("2 m + 1 m")?.0, 3.0, 1e-15, "2 m + 1 m");
    // 오류는 한국어이고 코드가 `misplaced_to`.
    let Value::Error { msg, .. } = run("(2 m to mm) + 1 m")?.value else { return Err("오류 아님".into()) };
    assert!(msg.contains("맨 끝"), "{msg}");
    Ok(())
}

#[test]
fn regression_to_error_keeps_the_value_stack_consistent_in_nested_calls() -> TestResult {
    // 오류가 난 뒤에도 평가기가 'invalid_ast'(스택 어긋남)로 코드를 덮지 않는다.
    for text in ["max(1, (2 m to mm) + 1 m, 3)", "[1, 2][(1 m to mm) + 0]", "Try((2 m to mm) + 1 m, 5)"] {
        let v = run(text)?.value;
        match (&v, text.starts_with("Try")) {
            (Value::Quantity { v, .. }, true) => assert_eq!(*v, 5.0),
            (Value::Error { code, .. }, false) => assert_ne!(code, "invalid_ast", "{text}"),
            other => return Err(format!("{text}: {other:?}").into()),
        }
    }
    Ok(())
}
