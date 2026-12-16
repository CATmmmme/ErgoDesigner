// 단위 함수(P2 X9, W4-7): Compatible·Magnitude·Unit·UnitsOf·SIUnitsOf·UnitConvert.
// 정답: Blockpad 도움말 deep-dive/functions 의 예(Compatible(1 ft, 3 m) = 참, UnitConvert(5 m, 1 in)) + NIST SP 811 B.8 정확값.
use pad_core::{Value, evaluate};
use pad_parse::Kind;
use pad_units::{Axis, Dim, UnitTable};
use std::error::Error;

type TestResult = Result<(), Box<dyn Error>>;

fn run(text: &str) -> Result<Value, Box<dyn Error>> {
    let source = pad_parse::parse(text, Kind::Fragment)?;
    Ok(evaluate(&source, &(), &UnitTable::builtin()).value)
}

fn code(v: &Value) -> &str {
    match v {
        Value::Error { code, .. } => code,
        _ => "",
    }
}

#[test]
fn golden_compatible_blockpad_example() -> TestResult {
    assert_eq!(run("Compatible(1 ft, 3 m)")?, Value::Bool(true));
    assert_eq!(run("Compatible(1 ft, 3 s)")?, Value::Bool(false));
    assert_eq!(run("Compatible(1 N, 1 kg*m/s^2)")?, Value::Bool(true));
    Ok(())
}

#[test]
fn regression_unit_functions_return_unit_quantity() -> TestResult {
    for f in ["Unit", "UnitsOf", "SIUnitsOf"] {
        let v = run(&format!("{f}(5 kN)"))?;
        let Value::Quantity { v, meta, .. } = &v else { return Err(format!("{v:?}").into()) };
        assert_eq!(*v, 1.0);
        assert_eq!(meta.dim, Dim::from_integers([1, 1, -2, 0, 0, 0, 0, 0]));
    }
    Ok(())
}

#[test]
fn regression_magnitude_strips_unit_to_si_or_given_unit() -> TestResult {
    // NIST SP 811 B.8: 1 ft = 0.3048 m (정확)
    let Value::Quantity { v, meta, .. } = run("Magnitude(5 ft)")? else { return Err("스칼라 아님".into()) };
    assert!((v - 1.524).abs() < 1e-12 && meta.dim.is_dimensionless());
    let Value::Quantity { v, meta, .. } = run("Magnitude(5 ft, 1 ft)")? else { return Err("스칼라 아님".into()) };
    assert!((v - 5.0).abs() < 1e-12 && meta.dim.is_dimensionless());
    let Value::Matrix { data, meta, .. } = run("Magnitude([1 ft, 2 ft], 1 ft)")? else { return Err("행렬 아님".into()) };
    assert!((data[1].re - 2.0).abs() < 1e-12 && meta.dim.is_dimensionless());
    Ok(())
}

#[test]
fn regression_unit_convert_checks_dimension_only() -> TestResult {
    // 표시 단위는 바뀌지 않는다: 값은 SI 로 그대로
    let Value::Quantity { v, meta, .. } = run("UnitConvert(5 m, 1 in)")? else { return Err("스칼라 아님".into()) };
    assert_eq!(v, 5.0);
    assert_eq!(meta.dim, Dim::base(Axis::Length));
    assert_eq!(code(&run("UnitConvert(5 m, 1 s)")?), "unit_mismatch");
    Ok(())
}

#[test]
fn edge_unit_functions_arity_and_types() -> TestResult {
    assert_eq!(code(&run("Compatible(1 ft)")?), "arity_error");
    assert_eq!(code(&run("Unit(1, 2)")?), "arity_error");
    assert_eq!(code(&run("Magnitude(1 ft, 0 ft)")?), "domain_error");
    assert_eq!(code(&run("Magnitude(1 ft, 1 s)")?), "unit_mismatch");
    assert_eq!(code(&run("Compatible(\"a\", 1 m)")?), "type_error");
    // 오류 인자는 그대로 전파
    assert_eq!(code(&run("Unit(1 m + 1 s)")?), "unit_mismatch");
    // 온도: 절대 온도 단위 수량으로 나누면 오류, 차이는 허용
    assert_eq!(code(&run("Magnitude(5 K, 1 °C)")?), "temperature_error");
    Ok(())
}
