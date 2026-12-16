//! 특수 함수 (W2-9): Γ·lnΓ·B·불완전 Γ/B·Bessel J/Y/I/K, 조합(n!·nCr·nPr·gcd·lcm).
//!
//! 수치 핵심은 `puruspe` 0.4.4(Numerical Recipes 3판 방식, MIT/Apache)이고 이 모듈은 정의역을 검사해
//! 패닉·NaN 을 [`NumError::Domain`]·[`NumError::NoConvergence`] 로 바꾼다(설계 3.5: 미수렴은 값이 아니라 오류).
//! 정답 근거: Abramowitz & Stegun(1964) 표 9.1(J·Y 0,1 차)·9.8(I·K), 식 6.1.8·6.1.12(Γ), 식 10.1.11·10.2.17(반정수 차 Bessel).

use crate::{NumError, Result};
use std::panic::{AssertUnwindSafe, catch_unwind};

fn domain<T>(msg: impl Into<String>) -> Result<T> {
    Err(NumError::Domain(msg.into()))
}

fn finite(v: f64, what: &str) -> Result<f64> {
    if v.is_finite() { Ok(v) } else { domain(format!("{what} 결과가 유한하지 않음(범위 밖·넘침)")) }
}

/// 정수에 가까운 0 이하 값이면 Γ 의 극점(0, -1, -2, ...).
fn is_pole(x: f64) -> bool {
    x <= 0.0 && x.fract() == 0.0
}

/// Γ(x). 극점(0·음의 정수)·넘침(x > 171.62)은 `Domain`.
pub fn gamma(x: f64) -> Result<f64> {
    if x.is_nan() || is_pole(x) {
        return domain("Γ: 극점 또는 NaN");
    }
    finite(puruspe::gamma(x), "Γ")
}

/// 양수 lnΓ. puruspe::ln_gamma 는 상대 오차 ~1e-11 이라 Γ 가 넘치기 전(z ≤ 100)은 ln(puruspe::gamma)(Fukushima 구현),
/// 그 위는 Stirling 급수 A&S 6.1.41 `(z-1/2)ln z - z + ln(2π)/2 + 1/(12z) - 1/(360z³) + 1/(1260z⁵) - 1/(1680z⁷)`(z > 100 에서 항 오차 < 1e-20).
fn ln_gamma_pos(z: f64) -> f64 {
    if z <= 100.0 {
        return puruspe::gamma(z).ln();
    }
    let i = 1.0 / z;
    let i2 = i * i;
    (z - 0.5) * z.ln() - z + 0.5 * (2.0 * std::f64::consts::PI).ln() + i * (1.0 / 12.0 - i2 * (1.0 / 360.0 - i2 * (1.0 / 1260.0 - i2 / 1680.0)))
}

/// ln|Γ(x)|. 음의 비정수는 반사식 A&S 6.1.17 `Γ(x)Γ(1-x) = π/sin(πx)` 로.
pub fn ln_gamma(x: f64) -> Result<f64> {
    if x.is_nan() || is_pole(x) || x.is_infinite() {
        return domain("lnΓ: 극점·무한·NaN");
    }
    if x > 0.0 {
        finite(ln_gamma_pos(x), "lnΓ")
    } else {
        finite((std::f64::consts::PI / (std::f64::consts::PI * x).sin().abs()).ln() - ln_gamma_pos(1.0 - x), "lnΓ")
    }
}

/// B(a, b) = Γ(a)Γ(b)/Γ(a+b) (A&S 6.2.2). a, b > 0.
pub fn beta(a: f64, b: f64) -> Result<f64> {
    positive(a, "a")?;
    positive(b, "b")?;
    finite((ln_gamma_pos(a) + ln_gamma_pos(b) - ln_gamma_pos(a + b)).exp(), "B")
}

fn positive(v: f64, name: &str) -> Result<()> {
    if v > 0.0 && v.is_finite() { Ok(()) } else { domain(format!("{name} 는 양의 유한수여야 함: {v}")) }
}

/// (불완전 감마·베타는 puruspe 내부 lnΓ 때문에 상대 오차 ~1e-11.)
/// 정규화 하부 불완전 감마 P(a, x) = γ(a, x)/Γ(a) (A&S 6.5.1). a > 0, x ≥ 0.
pub fn gamma_p(a: f64, x: f64) -> Result<f64> {
    positive(a, "a")?;
    if !(x >= 0.0 && x.is_finite()) {
        return domain(format!("x 는 0 이상의 유한수여야 함: {x}"));
    }
    finite(puruspe::gammp(a, x), "P")
}

/// 정규화 상부 불완전 감마 Q(a, x) = 1 - P(a, x) (A&S 6.5.3).
pub fn gamma_q(a: f64, x: f64) -> Result<f64> {
    positive(a, "a")?;
    if !(x >= 0.0 && x.is_finite()) {
        return domain(format!("x 는 0 이상의 유한수여야 함: {x}"));
    }
    finite(puruspe::gammq(a, x), "Q")
}

/// 비정규화 하부 불완전 감마 γ(a, x) = P·Γ(a).
pub fn lower_gamma(a: f64, x: f64) -> Result<f64> {
    finite(gamma_p(a, x)? * gamma(a)?, "γ")
}

/// 비정규화 상부 불완전 감마 Γ(a, x) = Q·Γ(a).
pub fn upper_gamma(a: f64, x: f64) -> Result<f64> {
    finite(gamma_q(a, x)? * gamma(a)?, "Γ(a,x)")
}

/// 정규화 불완전 베타 I_x(a, b) = B(x; a, b)/B(a, b) (A&S 6.6.2). a, b > 0, 0 ≤ x ≤ 1.
pub fn beta_inc(a: f64, b: f64, x: f64) -> Result<f64> {
    positive(a, "a")?;
    positive(b, "b")?;
    if !(0.0..=1.0).contains(&x) {
        return domain(format!("x 는 [0, 1] 이어야 함: {x}"));
    }
    finite(puruspe::betai(a, b, x), "I_x")
}

/// puruspe 의 Bessel 은 수렴 실패·x 과대에서 패닉하므로 오류로 바꾼다.
fn guarded<T>(f: impl FnOnce() -> T) -> Result<T> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|_| NumError::NoConvergence { iterations: 10_000, residual: f64::NAN })
}

fn bessel_args(nu: f64, x: f64) -> Result<()> {
    if !(nu >= 0.0 && nu.is_finite()) {
        return domain(format!("차수 nu 는 0 이상의 유한수여야 함: {nu}"));
    }
    if x.is_nan() || x.is_infinite() {
        return domain("x 는 유한수여야 함");
    }
    Ok(())
}

/// 음수 x 는 정수 차수만 (J_n(-x) = (-1)^n J_n(x), I_n 도 같음 — A&S 9.1.5, 9.6.30).
fn parity(nu: f64, x: f64) -> Result<f64> {
    if x >= 0.0 {
        return Ok(1.0);
    }
    if nu.fract() != 0.0 {
        return domain("음수 x 는 정수 차수만 지원(비정수 차수는 복소수)");
    }
    Ok(if (nu as u64).is_multiple_of(2) { 1.0 } else { -1.0 })
}

/// 제1종 Bessel J_nu(x), nu ≥ 0 실수.
pub fn bessel_j(nu: f64, x: f64) -> Result<f64> {
    bessel_args(nu, x)?;
    let s = parity(nu, x)?;
    if x == 0.0 {
        return Ok(if nu == 0.0 { 1.0 } else { 0.0 });
    }
    finite(s * guarded(|| puruspe::bessel::besseljy(nu, x.abs()).0)?, "J")
}

/// 제2종 Bessel Y_nu(x), nu ≥ 0, x > 0 (x = 0 은 특이점).
pub fn bessel_y(nu: f64, x: f64) -> Result<f64> {
    bessel_args(nu, x)?;
    if x <= 0.0 {
        return domain("Y 는 x > 0 에서만 정의(x = 0 특이, 음수는 복소)");
    }
    finite(guarded(|| puruspe::bessel::besseljy(nu, x).1)?, "Y")
}

/// 변형 Bessel I_nu(x), nu ≥ 0 실수.
pub fn bessel_i(nu: f64, x: f64) -> Result<f64> {
    bessel_args(nu, x)?;
    let s = parity(nu, x)?;
    if x == 0.0 {
        return Ok(if nu == 0.0 { 1.0 } else { 0.0 });
    }
    finite(s * guarded(|| puruspe::bessel::besselik(nu, x.abs()).0)?, "I")
}

/// 변형 Bessel K_nu(x), nu ≥ 0, x > 0 (x = 0 은 특이점).
pub fn bessel_k(nu: f64, x: f64) -> Result<f64> {
    bessel_args(nu, x)?;
    if x <= 0.0 {
        return domain("K 는 x > 0 에서만 정의(x = 0 특이, 음수는 복소)");
    }
    finite(guarded(|| puruspe::bessel::besselik(nu, x).1)?, "K")
}

/// n! (n ≤ 170, 그 위는 f64 넘침으로 `Domain`).
pub fn factorial(n: u64) -> Result<f64> {
    if n > 170 {
        return domain(format!("{n}! 은 f64 범위 밖(n ≤ 170)"));
    }
    Ok((1..=n).fold(1.0, |acc, i| acc * i as f64))
}

/// 조합 C(n, k) = n!/(k!(n-k)!). k > n 이면 `Domain`. 곱셈 점화로 큰 n 에서도 넘침 직전까지 정확.
pub fn ncr(n: u64, k: u64) -> Result<f64> {
    if k > n {
        return domain(format!("nCr: k({k}) > n({n})"));
    }
    let k = k.min(n - k);
    let mut r = 1.0_f64;
    for i in 1..=k {
        // 매 단계가 정수 C(n-k+i, i) 이므로 반올림해도 오차가 쌓이지 않는다.
        r = (r * (n - k + i) as f64 / i as f64).round();
        if !r.is_finite() {
            return domain("nCr: f64 범위 밖");
        }
    }
    Ok(r)
}

/// 순열 P(n, k) = n!/(n-k)!. k > n 이면 `Domain`.
pub fn npr(n: u64, k: u64) -> Result<f64> {
    if k > n {
        return domain(format!("nPr: k({k}) > n({n})"));
    }
    let mut r = 1.0_f64;
    for i in 0..k {
        r *= (n - i) as f64;
        if !r.is_finite() {
            return domain("nPr: f64 범위 밖");
        }
    }
    Ok(r)
}

/// 최대공약수(유클리드 호제법). gcd(0, 0) = 0.
pub fn gcd(a: u64, b: u64) -> u64 {
    let (mut a, mut b) = (a, b);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// 최소공배수. 인수 하나가 0 이면 0, u64 넘침이면 `Domain`.
pub fn lcm(a: u64, b: u64) -> Result<u64> {
    if a == 0 || b == 0 {
        return Ok(0);
    }
    (a / gcd(a, b)).checked_mul(b).ok_or_else(|| NumError::Domain("lcm: u64 넘침".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol * b.abs().max(1.0), "{a} != {b}");
    }

    #[test]
    fn gamma_known_values() {
        close(gamma(5.0).unwrap(), 24.0, 1e-13);
        close(gamma(0.5).unwrap(), PI.sqrt(), 1e-13); // A&S 6.1.8
        close(gamma(-0.5).unwrap(), -2.0 * PI.sqrt(), 1e-12); // 반사식
        close(ln_gamma(10.0).unwrap(), 362880.0_f64.ln(), 1e-13);
        close(ln_gamma(-0.5).unwrap(), (2.0 * PI.sqrt()).ln(), 1e-12);
        // Stirling 구간(z > 100) 이음매: ln(100!) = 363.73937555556347 (z = 101), ln(99!) = 359.1342053695754 (z = 100 쪽)
        close(ln_gamma(101.0).unwrap(), 363.73937555556347, 1e-13);
        close(ln_gamma(100.5).unwrap() - ln_gamma(99.5).unwrap(), 99.5_f64.ln(), 1e-12); // Γ(z+1) = zΓ(z)
    }

    #[test]
    fn gamma_edges() {
        assert!(matches!(gamma(0.0), Err(NumError::Domain(_))));
        assert!(matches!(gamma(-3.0), Err(NumError::Domain(_))));
        assert!(matches!(gamma(200.0), Err(NumError::Domain(_))));
        assert!(matches!(gamma(f64::NAN), Err(NumError::Domain(_))));
        assert!(matches!(ln_gamma(-2.0), Err(NumError::Domain(_))));
        assert!(ln_gamma(1e6).is_ok());
    }

    #[test]
    fn beta_and_incomplete() {
        close(beta(2.0, 3.0).unwrap(), 1.0 / 12.0, 1e-13);
        // P(1, x) = 1 - e^-x, P(1/2, x) = erf(√x), erf(1) = 0.8427007929497149 (A&S 표 7.1)
        close(gamma_p(1.0, 2.0).unwrap(), 1.0 - (-2.0_f64).exp(), 1e-10); // puruspe 불완전 함수는 내부 lnΓ 때문에 ~1e-11
        close(gamma_p(0.5, 1.0).unwrap(), 0.8427007929497149, 1e-10);
        close(gamma_q(0.5, 1.0).unwrap(), 1.0 - 0.8427007929497149, 1e-10);
        close(lower_gamma(1.0, 2.0).unwrap() + upper_gamma(1.0, 2.0).unwrap(), 1.0, 1e-10);
        // I_x(1,1) = x, I_{1/2}(2,2) = 1/2 (대칭), I_x(2,1) = x²
        close(beta_inc(1.0, 1.0, 0.3).unwrap(), 0.3, 1e-10);
        close(beta_inc(2.0, 2.0, 0.5).unwrap(), 0.5, 1e-10);
        close(beta_inc(2.0, 1.0, 0.3).unwrap(), 0.09, 1e-10);
        assert_eq!(beta_inc(2.0, 2.0, 0.0).unwrap(), 0.0);
    }

    #[test]
    fn incomplete_edges() {
        assert!(matches!(beta(0.0, 1.0), Err(NumError::Domain(_))));
        assert!(matches!(gamma_p(0.0, 1.0), Err(NumError::Domain(_))));
        assert!(matches!(gamma_p(1.0, -1.0), Err(NumError::Domain(_))));
        assert!(matches!(gamma_q(1.0, f64::NAN), Err(NumError::Domain(_))));
        assert!(matches!(beta_inc(1.0, 1.0, 1.5), Err(NumError::Domain(_))));
        assert!(matches!(beta_inc(-1.0, 1.0, 0.5), Err(NumError::Domain(_))));
        assert_eq!(gamma_p(2.0, 0.0).unwrap(), 0.0);
    }

    #[test]
    fn bessel_table_values() {
        // A&S 표 9.1·9.8, x = 1 (소수 10자리 이상 인쇄값)
        close(bessel_j(0.0, 1.0).unwrap(), 0.7651976866, 1e-9);
        close(bessel_j(1.0, 1.0).unwrap(), 0.4400505857, 1e-9);
        close(bessel_y(0.0, 1.0).unwrap(), 0.0882569642, 1e-9);
        close(bessel_y(1.0, 1.0).unwrap(), -0.7812128213, 1e-9);
        close(bessel_i(0.0, 1.0).unwrap(), 1.2660658778, 1e-9);
        close(bessel_i(1.0, 1.0).unwrap(), 0.5651591040, 1e-9);
        close(bessel_k(0.0, 1.0).unwrap(), 0.4210244382, 1e-9);
        close(bessel_k(1.0, 1.0).unwrap(), 0.6019072302, 1e-9);
    }

    #[test]
    fn bessel_half_order_closed_form() {
        // A&S 10.1.11·10.2.17: J_{1/2}(x) = √(2/(πx)) sin x, K_{1/2}(x) = √(π/(2x)) e^-x
        let x = 2.3_f64;
        close(bessel_j(0.5, x).unwrap(), (2.0 / (PI * x)).sqrt() * x.sin(), 1e-12);
        close(bessel_k(0.5, x).unwrap(), (PI / (2.0 * x)).sqrt() * (-x).exp(), 1e-12);
        close(bessel_y(0.5, x).unwrap(), -(2.0 / (PI * x)).sqrt() * x.cos(), 1e-12);
        close(bessel_i(0.5, x).unwrap(), (2.0 / (PI * x)).sqrt() * x.sinh(), 1e-12);
    }

    #[test]
    fn bessel_edges() {
        assert_eq!(bessel_j(0.0, 0.0).unwrap(), 1.0);
        assert_eq!(bessel_j(2.0, 0.0).unwrap(), 0.0);
        assert_eq!(bessel_i(0.0, 0.0).unwrap(), 1.0);
        close(bessel_j(1.0, -1.0).unwrap(), -0.4400505857, 1e-9); // 홀수 차 대칭
        close(bessel_j(2.0, -1.0).unwrap(), bessel_j(2.0, 1.0).unwrap(), 1e-12);
        assert!(matches!(bessel_j(0.5, -1.0), Err(NumError::Domain(_))));
        assert!(matches!(bessel_y(0.0, 0.0), Err(NumError::Domain(_))));
        assert!(matches!(bessel_k(1.0, -2.0), Err(NumError::Domain(_))));
        assert!(matches!(bessel_j(-1.0, 1.0), Err(NumError::Domain(_))));
        assert!(matches!(bessel_j(0.0, f64::INFINITY), Err(NumError::Domain(_))));
        // 수렴 실패 패닉 → 오류(큰 x 의 I 는 넘침/미수렴)
        assert!(bessel_i(0.0, 1e5).is_err());
    }

    #[test]
    fn combinatorics() {
        assert_eq!(factorial(0).unwrap(), 1.0);
        assert_eq!(factorial(10).unwrap(), 3_628_800.0);
        assert!(factorial(171).is_err());
        assert_eq!(ncr(5, 2).unwrap(), 10.0);
        assert_eq!(ncr(52, 5).unwrap(), 2_598_960.0);
        assert_eq!(ncr(5, 0).unwrap(), 1.0);
        assert_eq!(ncr(5, 5).unwrap(), 1.0);
        assert!(ncr(3, 4).is_err());
        assert!(ncr(1_000_000, 500_000).is_err()); // 넘침도 오류
        assert_eq!(npr(5, 2).unwrap(), 20.0);
        assert_eq!(npr(5, 0).unwrap(), 1.0);
        assert!(npr(2, 3).is_err());
        assert_eq!(gcd(12, 18), 6);
        assert_eq!(gcd(0, 7), 7);
        assert_eq!(gcd(0, 0), 0);
        assert_eq!(lcm(4, 6).unwrap(), 12);
        assert_eq!(lcm(0, 6).unwrap(), 0);
        assert!(lcm(u64::MAX, u64::MAX - 1).is_err());
    }
}
