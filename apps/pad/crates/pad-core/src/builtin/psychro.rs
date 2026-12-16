//! 습공기 함수: pad-num `psychro`(ASHRAE Fundamentals 1장, Hyland–Wexler 포화압) 연결.
//!
//! 이름·인수 순서 `[사용자 2026-11-09]`(Mathcad 에 습공기 함수가 없어 ASHRAE 기호를 따름): 건구온도 T, 상대습도 rh(0~1 무차원), 전압 p, 습도비 w(kg/kg 무차원).
//! - `psy_pws(T)` 포화 증기압(Pa) · `psy_ws(T, p)` 포화 습도비 · `psy_w(T, rh, p)` 습도비 · `psy_rh(T, w, p)` 상대습도
//! - `psy_tdew(T, rh)` 이슬점(K) · `psy_twb(T, rh, p)` 열역학적 습구온도(K) · `psy_h(T, rh, p)` 비엔탈피(J/kg 건공기) · `psy_v(T, rh, p)` 비체적(m³/kg 건공기)
//!
//! 온도·압력은 단위가 있어야 한다(°C·°F·kPa·bar 등은 값이 SI 로 보관되어 그대로 온다). 단위 없는 수는 `unit_mismatch`.
use super::convert::{num, scalar_value};
use crate::{
    Value,
    value::{Work, error},
};
use pad_num::{Cancel, psychro};
use pad_units::{Axis, Dim, Meta};

pub(super) const NAMES: &[&str] = &["psy_pws", "psy_ws", "psy_w", "psy_rh", "psy_tdew", "psy_twb", "psy_h", "psy_v"];

fn temperature(v: &Value) -> Result<f64, Value> {
    let (x, meta) = v.real()?;
    if meta.dim != Dim::base(Axis::Temperature) {
        return Err(error("unit_mismatch", "온도 단위(K·°C·°F)가 있는 값이 필요합니다"));
    }
    Ok(x)
}

fn pressure(v: &Value) -> Result<f64, Value> {
    let (x, meta) = v.real()?;
    if meta.dim != Dim::from_integers([-1, 1, -2, 0, 0, 0, 0, 0]) {
        return Err(error("unit_mismatch", "압력 단위(Pa·kPa·bar 등)가 있는 값이 필요합니다"));
    }
    Ok(x)
}

fn unit(dim: [i32; 8]) -> Meta {
    Meta::linear(Dim::from_integers(dim))
}

pub(super) fn call(work: &Work<'_>, name: &str, args: &[Value], _origin: &Value) -> Result<Value, Value> {
    work.check()?; // 풀이는 최대 수십 회 반복이라 시작 앞에서만 확인한다
    let (value, meta) = match (name, args) {
        ("psy_pws", [t]) => (num(psychro::pws(temperature(t)?))?, unit([-1, 1, -2, 0, 0, 0, 0, 0])),
        ("psy_ws", [t, p]) => (num(psychro::humidity_ratio_sat(temperature(t)?, pressure(p)?))?, Meta::default()),
        ("psy_w", [t, rh, p]) => (num(psychro::humidity_ratio(temperature(t)?, rh.real_number()?, pressure(p)?))?, Meta::default()),
        ("psy_rh", [t, w, p]) => (num(psychro::rel_humidity(temperature(t)?, w.real_number()?, pressure(p)?))?, Meta::default()),
        ("psy_tdew", [t, rh]) => (num(psychro::dew_point(temperature(t)?, rh.real_number()?, Cancel::NONE))?, unit([0, 0, 0, 1, 0, 0, 0, 0])),
        ("psy_twb", [t, rh, p]) => {
            (num(psychro::wet_bulb(temperature(t)?, rh.real_number()?, pressure(p)?, Cancel::NONE))?, unit([0, 0, 0, 1, 0, 0, 0, 0]))
        }
        ("psy_h", [t, rh, p]) => (num(psychro::enthalpy(temperature(t)?, rh.real_number()?, pressure(p)?))?, unit([2, 0, -2, 0, 0, 0, 0, 0])),
        ("psy_v", [t, rh, p]) => (num(psychro::specific_volume(temperature(t)?, rh.real_number()?, pressure(p)?))?, unit([3, -1, 0, 0, 0, 0, 0, 0])),
        _ => return Err(super::arity(name)),
    };
    Ok(scalar_value(value, meta))
}

#[cfg(test)]
mod tests {
    use crate::{Value, evaluate};
    use pad_parse::Kind;
    use pad_units::{Axis, Dim, UnitTable};
    use std::error::Error;

    type TestResult = Result<(), Box<dyn Error>>;

    fn run(text: &str) -> Result<Value, Box<dyn Error>> {
        let source = pad_parse::parse(text, Kind::Fragment)?;
        Ok(evaluate(&source, &(), &UnitTable::builtin()).value)
    }

    fn real(text: &str) -> Result<f64, Box<dyn Error>> {
        match run(text)? {
            Value::Quantity { v, .. } => Ok(v),
            other => Err(format!("{text}: {other:?}").into()),
        }
    }

    fn code(text: &str) -> Result<String, Box<dyn Error>> {
        match run(text)? {
            Value::Error { code, .. } => Ok(code),
            other => Err(format!("{text}: 오류가 아님 {other:?}").into()),
        }
    }

    // golden: ASHRAE Fundamentals 2001 SI Table 2, 20 °C — pws 2.3389 kPa, Ws 0.014758(f 미적용 차이 7e-3), 비체적(건공기) 0.8302 m³/kg.
    #[test]
    fn golden_table2_at_20c_with_units() -> TestResult {
        assert!((real("psy_pws(20 °C)")? / 2338.9 - 1.0).abs() < 1e-4);
        assert!((real("psy_ws(20 °C, 1 atm)")? / 0.014758 - 1.0).abs() < 7e-3);
        assert!((real("psy_v(20 °C, 0, 101.325 kPa)")? - 0.8302).abs() < 1e-3);
        // 같은 온도를 K·°F 로 줘도 같다(값이 SI 로 보관됨).
        assert!((real("psy_pws(293.15 K)")? - real("psy_pws(20 °C)")?).abs() < 1e-9);
        assert!((real("psy_pws(68 °F)")? / real("psy_pws(20 °C)")? - 1.0).abs() < 1e-9);
        Ok(())
    }

    // golden: 같은 장 Example 1 — 40 °C, W≈6.5 g/kg 에서 φ≈14 %, 습구≈20 °C.
    #[test]
    fn golden_example1_state() -> TestResult {
        let rh = real("psy_rh(40 °C, 0.0065, 101.325 kPa)")?;
        assert!((rh - 0.14).abs() < 0.01, "{rh}");
        let wb = real(&format!("psy_twb(40 °C, {rh}, 101.325 kPa)"))?;
        assert!((wb - 293.15).abs() < 0.1, "{wb}");
        Ok(())
    }

    // 회귀: 결과 단위 — 이슬점은 온도 차원, 엔탈피는 J/kg 수치, 습도비는 양수.
    #[test]
    fn regression_result_units() -> TestResult {
        let Value::Quantity { meta, .. } = run("psy_tdew(25 °C, 0.5)")? else {
            return Err("스칼라 아님".into());
        };
        assert_eq!(meta.dim, Dim::base(Axis::Temperature));
        let h = real("psy_h(25 °C, 0.5, 1 atm)")? / 1000.0;
        assert!((h - 50.3).abs() < 0.3, "{h}"); // 식 (32) 손계산: pw=1.5845 kPa → W=0.00988, h=25.15+0.00988(2501+45.1)=50.31
        assert!(real("psy_w(25 °C, 0.5, 1 atm)")? > 0.0);
        assert!(real("psy_tdew(25 °C, 0.5)")? < 298.15);
        Ok(())
    }

    // 경계: 상대습도 0·1, 범위 밖 온도, 단위 없는 인수, 인수 개수.
    #[test]
    fn edge_bounds_and_bad_arguments() -> TestResult {
        assert_eq!(real("psy_w(25 °C, 0, 1 atm)")?, 0.0);
        assert_eq!(real("psy_w(25 °C, 1, 1 atm)")?, real("psy_ws(25 °C, 1 atm)")?);
        assert_eq!(code("psy_w(25 °C, 1.5, 1 atm)")?, "domain_error");
        assert_eq!(code("psy_pws(300 °C)")?, "domain_error");
        assert_eq!(code("psy_pws(-150 °C)")?, "domain_error");
        assert_eq!(code("psy_pws(25)")?, "unit_mismatch");
        assert_eq!(code("psy_ws(25 °C, 101325)")?, "unit_mismatch");
        assert_eq!(code("psy_w(25 °C, 0.5 m, 1 atm)")?, "unit_mismatch");
        assert_eq!(code("psy_w(25 °C, 0.5)")?, "arity_error");
        assert_eq!(code("psy_tdew(25 °C, 0)")?, "domain_error");
        Ok(())
    }
}
