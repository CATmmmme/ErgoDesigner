//! 금융 함수 (W2-9): pv·fv·pmt·nper·rate·npv·irr.
//!
//! 부호 규약: 현금 유입은 양수, 유출은 음수(Excel/Mathcad 공통). 기본 식은 Microsoft 공개 도움말 FV/PV/PMT/NPER/RATE 의 식
//! (https://support.microsoft.com/office/fv-function-2eef9f44-a084-4c61-bdd8-4fe4bb1b71b3 등)과 같다:
//!   `pv(1+r)^n + pmt(1+r·t)((1+r)^n - 1)/r + fv = 0`   (t = 기초 지급이면 1, 기말이면 0; r = 0 이면 `pv + pmt·n + fv = 0`)
//! `begin = true` 가 t = 1. 반복 해(rate·irr)는 최대 20회, 못 찾으면 `NoConvergence`(값 아님). 루프가 짧아 Cancel 은 받지 않는다.

use crate::{NumError, Result};

/// 반복 해 상한 20회 [사용자 2026-11-09]. rate·irr의 함수별 정확도는 아래 상수 참조.
const MAX_ITER: usize = 20;
/// rate 정확도 1e-7% = 소수 이율 1e-9 [사용자 2026-11-09].
/// 출처: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/interest_rate.html (조회 2026-11-09).
const RATE_TOL: f64 = 1e-9;
/// irr 정확도 1e-5% = 소수 이율 1e-7 [사용자 2026-11-09].
/// 출처: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/internal_rate.html (조회 2026-11-09).
const IRR_TOL: f64 = 1e-7;

fn domain<T>(msg: impl Into<String>) -> Result<T> {
    Err(NumError::Domain(msg.into()))
}

fn check_finite(vals: &[f64]) -> Result<()> {
    if vals.iter().all(|v| v.is_finite()) { Ok(()) } else { domain("유한하지 않은 인수") }
}

fn check_nper(nper: f64) -> Result<()> {
    if nper > 0.0 && nper.is_finite() { Ok(()) } else { domain(format!("기간 수는 양의 유한수여야 함: {nper}")) }
}

fn check_rate(rate: f64) -> Result<()> {
    if rate > -1.0 && rate.is_finite() { Ok(()) } else { domain(format!("이율은 -1 보다 커야 함: {rate}")) }
}

fn due(begin: bool) -> f64 {
    if begin { 1.0 } else { 0.0 }
}

/// ((1+r)^n - 1)/r, r → 0 에서 n (상쇄 오차를 피해 expm1·ln_1p).
fn annuity_factor(rate: f64, nper: f64) -> f64 {
    if rate.abs() < 1e-10 { nper } else { (nper * rate.ln_1p()).exp_m1() / rate }
}

/// 위 식의 좌변. rate·pmt 계산에서 0 을 찾는 함수.
fn balance(rate: f64, nper: f64, pmt: f64, pv: f64, fv: f64, begin: bool) -> f64 {
    pv * (nper * rate.ln_1p()).exp() + pmt * (1.0 + rate * due(begin)) * annuity_factor(rate, nper) + fv
}

/// 현재가치. 위 식에서 pv 를 푼다.
pub fn pv(rate: f64, nper: f64, pmt: f64, fv: f64, begin: bool) -> Result<f64> {
    check_rate(rate)?;
    check_nper(nper)?;
    check_finite(&[pmt, fv])?;
    let g = (nper * rate.ln_1p()).exp();
    Ok(-(fv + pmt * (1.0 + rate * due(begin)) * annuity_factor(rate, nper)) / g)
}

/// 미래가치. 위 식에서 fv 를 푼다.
pub fn fv(rate: f64, nper: f64, pmt: f64, pv: f64, begin: bool) -> Result<f64> {
    check_rate(rate)?;
    check_nper(nper)?;
    check_finite(&[pmt, pv])?;
    Ok(-balance(rate, nper, pmt, pv, 0.0, begin))
}

/// 정기 지급액. 위 식에서 pmt 를 푼다.
pub fn pmt(rate: f64, nper: f64, pv: f64, fv: f64, begin: bool) -> Result<f64> {
    check_rate(rate)?;
    check_nper(nper)?;
    check_finite(&[pv, fv])?;
    let g = (nper * rate.ln_1p()).exp();
    Ok(-(fv + pv * g) / ((1.0 + rate * due(begin)) * annuity_factor(rate, nper)))
}

/// 지급 횟수. 해가 없으면(로그의 진수 ≤ 0, pmt = 0 등) `Domain`.
pub fn nper(rate: f64, pmt: f64, pv: f64, fv: f64, begin: bool) -> Result<f64> {
    check_rate(rate)?;
    check_finite(&[pmt, pv, fv])?;
    if rate.abs() < 1e-10 {
        if pmt == 0.0 {
            return domain("nper: 이율 0 에서 pmt = 0 이면 기간을 정할 수 없음");
        }
        return Ok(-(pv + fv) / pmt);
    }
    let p = pmt * (1.0 + rate * due(begin));
    let (num, den) = (p - fv * rate, p + pv * rate);
    if num / den <= 0.0 || !(num / den).is_finite() {
        return domain("nper: 현금흐름 부호가 맞지 않아 해가 없음");
    }
    Ok((num / den).ln() / rate.ln_1p())
}

/// 기간당 이율. Newton(유한차분 도함수), 시작값 `guess`는 호출자가 준다.
/// Mathcad에서 생략 시 guess=0.1 [사용자 2026-11-09]. 못 찾으면 `NoConvergence`.
/// 출처: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/interest_rate.html (조회 2026-11-09).
pub fn rate(nper: f64, pmt: f64, pv: f64, fv: f64, begin: bool, guess: f64) -> Result<f64> {
    check_nper(nper)?;
    check_finite(&[pmt, pv, fv])?;
    check_rate(guess)?;
    let f = |r: f64| balance(r, nper, pmt, pv, fv, begin);
    newton(f, guess, RATE_TOL)
}

/// 유한차분 Newton. r ≤ -1 로 가는 걸음은 반으로 줄인다.
fn newton(f: impl Fn(f64) -> f64, mut r: f64, tol: f64) -> Result<f64> {
    let mut resid = f64::NAN;
    let mut iterations = 0;
    for _ in 0..MAX_ITER {
        iterations += 1;
        let fr = f(r);
        let h = 1e-7 * r.abs().max(1e-3);
        let d = (f(r + h) - f(r - h)) / (2.0 * h);
        resid = fr;
        if fr == 0.0 {
            return Ok(r);
        }
        if d == 0.0 || !d.is_finite() || !fr.is_finite() {
            break;
        }
        let mut step = fr / d;
        while r - step <= -1.0 {
            step /= 2.0;
        }
        r -= step;
        if step.abs() <= tol {
            return Ok(r);
        }
    }
    Err(NumError::NoConvergence { iterations, residual: resid })
}

/// 순현재가치. 첫 값이 한 기간 뒤(Excel NPV 규약): Σ flows[i]/(1+rate)^(i+1). 기초 투자는 호출자가 더한다.
pub fn npv(rate: f64, flows: &[f64]) -> Result<f64> {
    if flows.is_empty() {
        return domain("npv: 현금흐름이 비었음");
    }
    check_rate(rate)?;
    check_finite(flows)?;
    // Horner 식 아님: 큰 기간에서 (1+r)^-k 를 곱으로 누적
    let d = 1.0 / (1.0 + rate);
    let (mut k, mut s) = (1.0, 0.0);
    for &c in flows {
        k *= d;
        s += c * k;
    }
    Ok(s)
}

/// 내부수익률: Σ flows[i]/(1+r)^i = 0 (첫 값이 시각 0). 양·음 흐름이 모두 있어야 한다. 시작값 `guess`(Excel 기본 0.1).
pub fn irr(flows: &[f64], guess: f64) -> Result<f64> {
    if flows.len() < 2 {
        return domain("irr: 현금흐름이 둘 이상 필요");
    }
    check_finite(flows)?;
    check_rate(guess)?;
    if !(flows.iter().any(|&c| c > 0.0) && flows.iter().any(|&c| c < 0.0)) {
        return domain("irr: 양수와 음수 현금흐름이 모두 있어야 함");
    }
    let f = |r: f64| {
        let d = 1.0 / (1.0 + r);
        flows.iter().rev().fold(0.0, |acc, &c| acc * d + c) // Horner: Σ c_i d^i
    };
    newton(f, guess, IRR_TOL)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} != {b}");
    }

    // 정답: Microsoft 공개 도움말 함수별 예제의 인쇄값.
    #[test]
    fn excel_help_examples() {
        // PMT(8%/12, 10, 10000) = -1,037.03
        near(pmt(0.08 / 12.0, 10.0, 10000.0, 0.0, false).unwrap(), -1037.03, 0.005);
        // PMT(8%/12, 10, 10000, 0, 1) = -1,030.16
        near(pmt(0.08 / 12.0, 10.0, 10000.0, 0.0, true).unwrap(), -1030.16, 0.005);
        // FV(6%/12, 10, -200, -500, 1) = 2,581.40
        near(fv(0.06 / 12.0, 10.0, -200.0, -500.0, true).unwrap(), 2581.40, 0.005);
        // PV(8%/12, 20*12, 500, 0, 0) = -59,777.15
        near(pv(0.08 / 12.0, 240.0, 500.0, 0.0, false).unwrap(), -59777.15, 0.005);
        // NPER(12%/12, -100, -1000, 10000, 1) = 59.67
        near(nper(0.01, -100.0, -1000.0, 10000.0, true).unwrap(), 59.67, 0.005);
        // RATE(4*12, -200, 8000) = 0.77 % (월)
        near(rate(48.0, -200.0, 8000.0, 0.0, false, 0.1).unwrap(), 0.0077, 5e-5);
        // IRR({-70000,12000,15000,18000,21000}) = -2.12 %, 다섯 해 = 8.66 %, 추측 -0.1 → -44.35 %
        let f = [-70000.0, 12000.0, 15000.0, 18000.0, 21000.0, 26000.0];
        near(irr(&f[..5], 0.1).unwrap(), -0.0212, 5e-5);
        near(irr(&f, 0.1).unwrap(), 0.0866, 5e-5);
        near(irr(&f[..3], -0.1).unwrap(), -0.4435, 5e-5);
        // NPV(8%, 8000, 9200, 10000, 12000, 14500) - 40000 = 1,922.06
        near(npv(0.08, &[8000.0, 9200.0, 10000.0, 12000.0, 14500.0]).unwrap() - 40000.0, 1922.06, 0.005);
    }

    #[test]
    fn hand_calc_and_zero_rate() {
        // r = 0: pv + pmt·n + fv = 0
        near(pmt(0.0, 10.0, 1000.0, 0.0, false).unwrap(), -100.0, 1e-12);
        near(fv(0.0, 10.0, -100.0, 0.0, false).unwrap(), 1000.0, 1e-12);
        near(pv(0.0, 10.0, -100.0, 0.0, false).unwrap(), 1000.0, 1e-12);
        near(nper(0.0, -100.0, 1000.0, 0.0, false).unwrap(), 10.0, 1e-12);
        // 일시금: 1000 이 5 % 로 2 년 → fv = -1102.5
        near(fv(0.05, 2.0, 0.0, 1000.0, false).unwrap(), -1102.5, 1e-9);
        // IRR({-100, 110}) = 10 %
        near(irr(&[-100.0, 110.0], 0.5).unwrap(), 0.1, 1e-10);
        // RATE 일시금: pv=-100, fv=121, n=2 → 10 %
        near(rate(2.0, 0.0, -100.0, 121.0, false, 0.1).unwrap(), 0.1, 1e-10);
        // 이율 0 근처 연속성
        near(pmt(1e-12, 10.0, 1000.0, 0.0, false).unwrap(), -100.0, 1e-6);
    }

    #[test]
    fn mathcad_help_rate_and_irr() {
        // 공식 금융 예제: 10,000 대출, 60개월, 연 6% → 월 이율 0.005.
        // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/example_finance_functions.html
        // 월 납입액은 등비급수로 손 계산하며 시험 대상 pmt를 정답 생성에 쓰지 않는다.
        let r: f64 = 0.06 / 12.0;
        let monthly = -10000.0 * r / (1.0 - (1.0 + r).powi(-60));
        near(rate(60.0, monthly, 10000.0, 0.0, false, 0.1).unwrap(), r, 1e-9);
        // 손 계산: -100 + 110/(1+r) = 0 → r=0.1 (오차 1e-5% = 1e-7).
        near(irr(&[-100.0, 110.0], 0.5).unwrap(), 0.1, 1e-7);
        // 같은 100기간 일시금 현금흐름: 먼 추정값에서는 20회 안에 수렴하지 않아 값을 반환하지 않는다.
        assert!(matches!(rate(100.0, 0.0, 100.0, -110.0, false, 1.0), Err(NumError::NoConvergence { iterations: 20, .. })));
        let mut flows = vec![0.0; 101];
        flows[0] = -100.0;
        flows[100] = 110.0;
        assert!(matches!(irr(&flows, -0.5), Err(NumError::NoConvergence { iterations: 20, .. })));
    }

    #[test]
    fn edges() {
        assert!(matches!(pv(-1.0, 5.0, 1.0, 0.0, false), Err(NumError::Domain(_))));
        assert!(matches!(pv(0.1, 0.0, 1.0, 0.0, false), Err(NumError::Domain(_))));
        assert!(matches!(pmt(0.1, f64::NAN, 1.0, 0.0, false), Err(NumError::Domain(_))));
        assert!(matches!(nper(0.0, 0.0, 1000.0, 0.0, false), Err(NumError::Domain(_))));
        // 해 없음: 5 % 이자(3000 → 150)가 상환액 100 보다 커서 영영 못 갚음
        assert!(matches!(nper(0.05, -100.0, 3000.0, 0.0, false), Err(NumError::Domain(_))));
        assert!(matches!(npv(0.1, &[]), Err(NumError::Domain(_))));
        assert!(matches!(npv(-1.0, &[1.0]), Err(NumError::Domain(_))));
        assert!(matches!(irr(&[100.0], 0.1), Err(NumError::Domain(_))));
        assert!(matches!(irr(&[100.0, 50.0], 0.1), Err(NumError::Domain(_))));
        // 모두 유입인 rate: 해 없음 → 미수렴 오류(값이 아님)
        assert!(matches!(rate(10.0, 100.0, 100.0, 100.0, false, 0.1), Err(NumError::NoConvergence { .. })));
    }
}
