//! 습공기 (W4-13 P5-PS1). 이상기체 혼합 근사 — 증가 계수(enhancement factor)는 쓰지 않는다(Q-PS ②).
//!
//! 근거: ASHRAE Handbook—Fundamentals 1장 Psychrometrics, 2001 SI 판(식 번호는 이 판. 2017 판은 번호가 다르고
//! 물 증기 비열·기체상수만 조금 다르다). 포화 증기압은 Hyland–Wexler(1983) 식에서 유도한 식 (5)·(6).
//! 검증 값은 같은 판 Table 2(표준 대기압 101.325 kPa)에서 옮겼다.
//!
//! 단위(단위 없는 f64): 온도 K, 압력 Pa, 상대습도 0~1, 습도비 kg/kg(건공기), 엔탈피 J/kg(건공기), 비체적 m³/kg(건공기).
//! 단위 떼고 붙이기는 F1. 온도 범위 173.15~473.15 K(−100~200 °C, 식 (5)(6)의 범위).

use crate::{Cancel, NumError, Result, roots};

/// 식 (5) 얼음 위 포화압, −100~0 °C.
const ICE: [f64; 7] = [-5.674_535_9e3, 6.392_524_7, -9.677_843_0e-3, 6.221_570_1e-7, 2.074_782_5e-9, -9.484_024_0e-13, 4.163_501_9];
/// 식 (6) 물 위 포화압, 0~200 °C.
const LIQUID: [f64; 6] = [-5.800_220_6e3, 1.391_499_3, -4.864_023_9e-2, 4.176_476_8e-5, -1.445_209_3e-8, 6.545_967_3];
/// 식 (8): 물과 공기 분자량 비 18.01528/28.9645.
const MW_RATIO: f64 = 0.621_98;
/// 식 (28) 의 1/0.62198 근사값(책에 1.6078 로 인쇄).
const MW_INV: f64 = 1.6078;
/// 건공기 기체상수 J/(kg·K) = 8314.41/28.9645 (식 (16)·(27)).
const R_DA: f64 = 8314.41 / 28.9645;
const T_LO: f64 = 173.15;
const T_HI: f64 = 473.15;
const T_ZERO_C: f64 = 273.15;

fn domain<T>(msg: String) -> Result<T> {
    Err(NumError::Domain(msg))
}

fn check_t(t: f64) -> Result<()> {
    if !(T_LO..=T_HI).contains(&t) {
        return domain(format!("습공기 온도는 173.15~473.15 K(−100~200 °C): T={t}"));
    }
    Ok(())
}

fn check_p(p: f64) -> Result<()> {
    if !p.is_finite() || p <= 0.0 {
        return domain(format!("압력은 0 초과: p={p}"));
    }
    Ok(())
}

fn check_rh(rh: f64) -> Result<()> {
    if !(0.0..=1.0).contains(&rh) {
        return domain(format!("상대습도는 0~1: rh={rh}"));
    }
    Ok(())
}

/// 포화 증기압 pws Pa, 식 (5)(0 °C 미만, 얼음) · 식 (6)(0 °C 이상, 물).
pub fn pws(t: f64) -> Result<f64> {
    check_t(t)?;
    Ok(pws_raw(t))
}

fn pws_raw(t: f64) -> f64 {
    let ln = if t < T_ZERO_C {
        let c = &ICE;
        c[0] / t + c[1] + t * (c[2] + t * (c[3] + t * (c[4] + t * c[5]))) + c[6] * t.ln()
    } else {
        let c = &LIQUID;
        c[0] / t + c[1] + t * (c[2] + t * (c[3] + t * c[4])) + c[5] * t.ln()
    };
    ln.exp()
}

/// 포화 습도비 Ws, 식 (23). 포화 증기압이 전압 이상이면(끓는점 위) 정의되지 않는다.
pub fn humidity_ratio_sat(t: f64, p: f64) -> Result<f64> {
    check_p(p)?;
    humidity_ratio_from_pw(pws(t)?, p)
}

/// 식 (22) W = 0.62198 pw/(p − pw).
fn humidity_ratio_from_pw(pw: f64, p: f64) -> Result<f64> {
    if pw >= p {
        return domain(format!("수증기 분압 {pw} Pa 이 전압 {p} Pa 이상이라 습도비가 정의되지 않음"));
    }
    Ok(MW_RATIO * pw / (p - pw))
}

/// 식 (22) 를 pw 에 대해 뒤집은 pw = p W/(0.62198 + W).
fn pw_from_humidity_ratio(w: f64, p: f64) -> f64 {
    p * w / (MW_RATIO + w)
}

/// 습도비 W, 식 (24) pw = φ·pws 와 식 (22).
pub fn humidity_ratio(t: f64, rh: f64, p: f64) -> Result<f64> {
    check_rh(rh)?;
    check_p(p)?;
    humidity_ratio_from_pw(rh * pws(t)?, p)
}

/// 상대습도 φ, 식 (22)를 뒤집어 얻은 pw 와 식 (24). 포화(W > Ws)를 넘으면 오류.
pub fn rel_humidity(t: f64, w: f64, p: f64) -> Result<f64> {
    check_p(p)?;
    if !w.is_finite() || w < 0.0 {
        return domain(format!("습도비는 0 이상: W={w}"));
    }
    let rh = pw_from_humidity_ratio(w, p) / pws(t)?;
    if rh > 1.0 + 1e-9 {
        return domain(format!("습도비 {w} 이 포화 습도비를 넘음(상대습도 {rh})"));
    }
    Ok(rh.min(1.0))
}

/// 이슬점 K, 식 (36) pws(td) = pw 를 풀어 얻는다(pw = φ·pws(t), 식 (24)). φ = 0 이면 이슬점이 없다.
pub fn dew_point(t: f64, rh: f64, cancel: Cancel<'_>) -> Result<f64> {
    check_rh(rh)?;
    let pw = rh * pws(t)?;
    if rh == 1.0 {
        return Ok(t);
    }
    dew_point_pw(pw, cancel)
}

fn dew_point_pw(pw: f64, cancel: Cancel<'_>) -> Result<f64> {
    if pw <= 0.0 || pw < pws_raw(T_LO) || pw > pws_raw(T_HI) {
        return domain(format!("수증기 분압 {pw} Pa 에 대한 이슬점이 {T_LO}~{T_HI} K 안에 없음"));
    }
    let target = pw.ln();
    roots::root_brent(|x| pws_raw(x).ln() - target, T_LO, T_HI, roots::RootOpts::default(), cancel)
}

/// 비엔탈피 J/kg(건공기), 식 (32) h = 1.006 t + W(2501 + 1.805 t) (kJ/kg, t °C) 의 J 환산.
pub fn enthalpy(t: f64, rh: f64, p: f64) -> Result<f64> {
    let w = humidity_ratio(t, rh, p)?;
    let tc = t - T_ZERO_C;
    Ok(1000.0 * (1.006 * tc + w * (2501.0 + 1.805 * tc)))
}

/// 비체적 m³/kg(건공기), 식 (28) v = Rda T (1 + 1.6078 W)/p.
pub fn specific_volume(t: f64, rh: f64, p: f64) -> Result<f64> {
    let w = humidity_ratio(t, rh, p)?;
    Ok(R_DA * t * (1.0 + MW_INV * w) / p)
}

/// 열역학적 습구온도 t* K. 식 (35) W = ((2501 − 2.381 t*)Ws* − 1.006(t − t*))/(2501 + 1.805 t − 4.186 t*) 에서
/// Ws* 는 식 (23)·(5)(6) 로 t* 에서 구해, 주어진 W 와 같아지는 t* 를 이슬점~건구 사이에서 찾는다.
/// 식 (35) 는 물 위(t* ≥ 0 °C)만 있어 습구가 0 °C 아래면 오류(얼음 위 식은 2001 판 본문에 없다).
pub fn wet_bulb(t: f64, rh: f64, p: f64, cancel: Cancel<'_>) -> Result<f64> {
    let w = humidity_ratio(t, rh, p)?;
    if rh == 1.0 {
        return Ok(t);
    }
    let (tc, hi) = (t - T_ZERO_C, t);
    // 식 (35) 의 t* 에서의 습도비와 W 의 차. t* = t 에서 Ws(t) − W ≥ 0, t* = 이슬점에서 ≤ 0.
    let f = |ts: f64| -> f64 {
        let tsc = ts - T_ZERO_C;
        let Ok(ws) = humidity_ratio_sat(ts, p) else { return f64::NAN };
        ((2501.0 - 2.381 * tsc) * ws - 1.006 * (tc - tsc)) / (2501.0 + 1.805 * tc - 4.186 * tsc) - w
    };
    let td = if rh == 0.0 { T_ZERO_C } else { dew_point(t, rh, cancel)? };
    let lo = td.max(T_ZERO_C);
    let flo = f(lo);
    if flo.is_nan() {
        return domain("습구온도 계산 구간에서 포화 습도비가 정의되지 않음(전압이 포화압보다 낮음)".into());
    }
    if flo >= 0.0 {
        // rh = 0 은 td 를 T_ZERO_C 로 두므로 td < T_ZERO_C 로 가르면 습구 0 °C 를 값으로 돌려준다(결함 찾기 2026-11-19).
        if lo == T_ZERO_C && flo > 1e-9 {
            return domain("습구온도가 0 °C 미만이라 식 (35) 로 구할 수 없음".into());
        }
        return Ok(lo);
    }
    roots::root_brent(f, lo, hi, roots::RootOpts::default(), cancel)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STD: f64 = 101_325.0;

    fn c(t: f64) -> f64 {
        t + 273.15
    }

    // golden: ASHRAE 2001 SI Table 2 (101.325 kPa) 의 pws(kPa) 열. 식 (5)(6) 은 표와 "정확히 일치하지 않을 수 있다"(본문) — 실측 차이 5e-5 안, 시험은 1e-4.
    #[test]
    fn golden_pws_matches_ashrae_table2() {
        for (tc, kpa) in [(-10.0, 0.25991), (10.0, 1.2280), (20.0, 2.3389), (30.0, 4.2462), (40.0, 7.3838), (50.0, 12.3503), (60.0, 19.9439), (80.0, 47.4135)] {
            let got = pws(c(tc)).unwrap() / 1000.0;
            assert!((got / kpa - 1.0).abs() < 1e-4, "{tc} °C: {got} vs {kpa}");
        }
    }

    // golden: Table 2 의 Ws 열(표준 대기압 포화 습도비). 표는 증가 계수 f 를 넣은 값이라 이상기체 식 (23) 보다 0.4~0.6 % 크다(Table 4 의 f≈1.004) — 허용 7e-3.
    #[test]
    fn golden_saturation_humidity_ratio_matches_table2() {
        for (tc, ws) in [(-10.0, 0.0016062), (10.0, 0.007661), (20.0, 0.014758), (30.0, 0.027329), (40.0, 0.049141), (50.0, 0.086858)] {
            let got = humidity_ratio_sat(c(tc), STD).unwrap();
            assert!((got / ws - 1.0).abs() < 7e-3, "{tc} °C: {got} vs {ws}");
        }
    }

    // golden: Table 2 포화 비엔탈피 hs(20 °C: 57.555, 30 °C: 100.006 kJ/kg) — 식 (32) 근사·f 미적용 차이로 0.5 % 안.
    #[test]
    fn golden_saturated_enthalpy_matches_table2() {
        for (tc, hs) in [(20.0, 57.555), (30.0, 100.006)] {
            let got = enthalpy(c(tc), 1.0, STD).unwrap() / 1000.0;
            assert!((got / hs - 1.0).abs() < 5e-3, "{tc} °C: {got} vs {hs}");
        }
    }

    // golden: 같은 장 Example 1 — 건구 40 °C, 습구 20 °C, 101.325 kPa → W ≈ 6.5 g/kg, td ≈ 7 °C, φ ≈ 14 %, v ≈ 0.896 m³/kg(선도 읽음값).
    #[test]
    fn golden_example1_wet_bulb_state() {
        let t = c(40.0);
        let w = 0.0065;
        let rh = rel_humidity(t, w, STD).unwrap();
        assert!((rh - 0.14).abs() < 0.01, "{rh}");
        let wb = wet_bulb(t, rh, STD, Cancel::NONE).unwrap();
        assert!((wb - c(20.0)).abs() < 0.1, "{wb}");
        let td = dew_point(t, rh, Cancel::NONE).unwrap();
        assert!((td - c(7.0)).abs() < 1.0, "{td}");
        let v = specific_volume(t, rh, STD).unwrap();
        assert!((v - 0.896).abs() < 0.003, "{v}");
        // 식 (35) 를 t*=20 °C 에 직접 적용한 W(표의 Ws* 는 f 를 넣은 값이라 0.006462 와 1e-4 안) 에서 습구가 20 °C 로 돌아온다.
        let ws20 = humidity_ratio_sat(c(20.0), STD).unwrap();
        let w35 = ((2501.0 - 2.381 * 20.0) * ws20 - 1.006 * 20.0) / (2501.0 + 1.805 * 40.0 - 4.186 * 20.0);
        assert!((w35 - 0.006462).abs() < 1e-4, "{w35}");
        let wb2 = wet_bulb(t, rel_humidity(t, w35, STD).unwrap(), STD, Cancel::NONE).unwrap();
        assert!((wb2 - c(20.0)).abs() < 0.01, "{wb2}");
    }

    // 증기 Y1: IAPWS-IF97 포화압(식 (29a)(30))과 비교. H–W 는 열역학 온도 눈금이라 0.1 % 안.
    #[test]
    fn golden_pws_matches_iapws_if97() {
        for tc in [0.01_f64, 10.0, 25.0, 50.0, 75.0, 100.0, 150.0, 200.0] {
            let iapws = crate::steam::psat(c(tc)).unwrap() * 1e6;
            let hw = pws(c(tc)).unwrap();
            assert!((hw / iapws - 1.0).abs() < 1e-3, "{tc} °C: H-W {hw} vs IAPWS {iapws}");
        }
    }

    // 경계: 상대습도 0 과 1.
    #[test]
    fn edge_relative_humidity_bounds() {
        let t = c(25.0);
        assert_eq!(humidity_ratio(t, 0.0, STD).unwrap(), 0.0);
        assert_eq!(humidity_ratio(t, 1.0, STD).unwrap(), humidity_ratio_sat(t, STD).unwrap());
        assert!(humidity_ratio(t, -0.01, STD).is_err());
        assert!(humidity_ratio(t, 1.01, STD).is_err());
        assert!(dew_point(t, 0.0, Cancel::NONE).is_err());
        assert_eq!(dew_point(t, 1.0, Cancel::NONE).unwrap(), t);
        assert_eq!(wet_bulb(t, 1.0, STD, Cancel::NONE).unwrap(), t);
        // 완전 건조 공기의 습구는 0 °C 위라면 정해진다(25 °C 건구).
        let wb = wet_bulb(t, 0.0, STD, Cancel::NONE).unwrap();
        assert!(wb > T_ZERO_C && wb < t, "{wb}");
    }

    // 경계: 범위 밖 온도·압력, 끓는점 위 포화.
    #[test]
    fn edge_out_of_range_is_error() {
        assert!(pws(173.0).is_err());
        assert!(pws(473.2).is_err());
        assert!(pws(f64::NAN).is_err());
        assert!(humidity_ratio(c(25.0), 0.5, 0.0).is_err());
        assert!(humidity_ratio(c(110.0), 1.0, STD).is_err()); // pws > p
        assert!(rel_humidity(c(25.0), 0.1, STD).is_err()); // 포화 초과
        assert!(rel_humidity(c(25.0), -0.1, STD).is_err());
    }

    // 회귀: 왕복 — W → φ → W, 이슬점에서 pws 가 pw 로 돌아옴, 습구는 이슬점과 건구 사이.
    #[test]
    fn regression_round_trips() {
        let t = c(30.0);
        for rh in [0.1, 0.35, 0.6, 0.9] {
            let w = humidity_ratio(t, rh, STD).unwrap();
            assert!((rel_humidity(t, w, STD).unwrap() - rh).abs() < 1e-12);
            let td = dew_point(t, rh, Cancel::NONE).unwrap();
            assert!((pws(td).unwrap() / (rh * pws(t).unwrap()) - 1.0).abs() < 1e-9);
            let wb = wet_bulb(t, rh, STD, Cancel::NONE).unwrap();
            assert!(td <= wb && wb <= t, "{td} {wb} {t}");
        }
    }

    // 회귀: 0 °C 미만의 습구는 오류(얼음 위 식이 없음), 이슬점은 얼음 위 식으로 풀림.
    #[test]
    fn regression_below_freezing() {
        assert!(wet_bulb(c(-10.0), 0.5, STD, Cancel::NONE).is_err());
        let td = dew_point(c(-10.0), 0.5, Cancel::NONE).unwrap();
        assert!(td < c(-10.0) && td > c(-25.0));
        // 손 계산: 건구 5 °C·W = 0 에서 식 (35) 를 t* = 0 °C 로 두면 분자 2501·Ws*(0 °C, Table 2 0.003789) − 1.006·5 ≈ 4.45 > 0
        // → W 를 맞추려면 t* < 0 °C. rh = 0 도 rh = 1e-6 처럼 오류여야 한다(결함 찾기 2026-11-19).
        assert!(wet_bulb(c(5.0), 0.0, STD, Cancel::NONE).is_err());
        assert!(wet_bulb(c(5.0), 1e-6, STD, Cancel::NONE).is_err());
        assert!(wet_bulb(c(-5.0), 0.0, STD, Cancel::NONE).is_err());
    }

    // 비체적: 건공기 20 °C 는 Table 2 vda = 0.8302 m³/kg.
    #[test]
    fn golden_dry_air_volume() {
        let v = specific_volume(c(20.0), 0.0, STD).unwrap();
        assert!((v - 0.8302).abs() < 1e-3, "{v}");
    }
}
