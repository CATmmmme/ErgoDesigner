//! IAPWS-IF97 수증기표 (W2-10).
//!
//! 근거: IAPWS R7-97(2012) "Revised Release on the IAPWS Industrial Formulation 1997 for the Thermodynamic
//! Properties of Water and Steam" (iapws.org/relguide/IF97-Rev.pdf). 식·표 번호는 그 문서 번호다.
//! 계수표는 [`coef`](자동 추출, 문서 Table 1·2·6·8·10·11·19~22·25~27·30·34·37·38).
//!
//! 단위(단위 없는 f64): 압력 MPa, 온도 K, 비체적 m³/kg, 엔탈피·내부에너지 kJ/kg, 엔트로피·cp·cv kJ/(kg·K),
//! 음속 m/s. 단위 떼고 붙이기는 F1.
//!
//! 영역: 1(액체, 273.15~623.15 K, p≥ps(T)), 2(증기, 273.15~1073.15 K), 3(임계 부근, 623.15 K~B23, p≤100 MPa),
//! 4(포화선, 습증기), 5(1073.15~2273.15 K, p≤50 MPa). 영역 3 의 (p,T)·(p,h)·(p,s) 는 식 (28) 을 반복해 푼다
//! (문서의 영역 3 역식은 별도 보충 문서 SR3·SR5 라 이 모듈에 넣지 않음).
//! 미수렴·범위 밖은 값이 아니라 오류(설계 3.5), 영역 3 반복은 [`Cancel`] 을 본다.

mod coef;

use crate::{Cancel, NumError, Result};
use coef::*;

/// 식 (1) 기체상수 kJ/(kg·K).
const R: f64 = 0.461_526;
/// 식 (2)~(4) 임계점.
pub const TC: f64 = 647.096;
pub const PC: f64 = 22.064;
const RHOC: f64 = 322.0;
const T_MIN: f64 = 273.15;
const T_13: f64 = 623.15;
const T_23: f64 = 863.15;
const T_25: f64 = 1073.15;
const T_MAX: f64 = 2273.15;
const P_MAX: f64 = 100.0;
const P_5_MAX: f64 = 50.0;
/// 식 (31) 하한: 611.213 Pa(273.15 K 로 외삽한 포화압).
const P_SAT_MIN: f64 = 611.213e-6;
/// 2a/2b 경계 압력(문서 6.3절, 등압선 4 MPa).
const P_2A_MAX: f64 = 4.0;
/// 영역 3 밀도 탐색 범위 kg/m³ 와 걸음. shortcut: 걸음보다 좁은 임계 근처(Tc-0.01 K 안쪽) 루프는 놓침, 필요하면 걸음을 줄인다.
const RHO_LO: f64 = 10.0;
const RHO_HI: f64 = 800.0;
const RHO_STEP: f64 = 2.0;
const MAX_IT: usize = 100;
/// 식 (26) 의 s* kJ/(kg·K). 문서 값 그대로이며 π/4 가 아니다.
#[allow(clippy::approx_constant)]
const S_STAR_2B: f64 = 0.7853;

/// 한 상태의 열물성. 습증기(영역 4)의 cp·cv·w 는 정의되지 않아 `None`(건도 0·1 은 해당 상 값).
#[derive(Debug, Clone, PartialEq)]
pub struct Props {
    /// IF97 영역 번호(1·2·3·4·5).
    pub region: u8,
    pub p: f64,
    pub t: f64,
    pub v: f64,
    pub h: f64,
    pub s: f64,
    pub u: f64,
    pub cp: Option<f64>,
    pub cv: Option<f64>,
    pub w: Option<f64>,
    /// 영역 4 에서만 건도(0~1).
    pub x: Option<f64>,
}

fn domain<T>(m: impl Into<String>) -> Result<T> {
    Err(NumError::Domain(m.into()))
}

// ---------------------------------------------------------------- 공통 수학

/// Σ n x^I y^J 와 도함수 [f, fx, fxx, fy, fyy, fxy]. x·y>0 이어야 한다(음의 지수 허용).
fn poly(terms: &[(i32, i32, f64)], x: f64, y: f64) -> [f64; 6] {
    let mut r = [0.0; 6];
    for &(i, j, n) in terms {
        let (fi, fj) = (f64::from(i), f64::from(j));
        let (xi, yj) = (x.powi(i), y.powi(j));
        r[0] += n * xi * yj;
        r[1] += n * fi * x.powi(i - 1) * yj;
        r[2] += n * fi * (fi - 1.0) * x.powi(i - 2) * yj;
        r[3] += n * fj * xi * y.powi(j - 1);
        r[4] += n * fj * (fj - 1.0) * xi * y.powi(j - 2);
        r[5] += n * fi * fj * x.powi(i - 1) * y.powi(j - 1);
    }
    r
}

/// 역식 Σ n x^I y^J (값만, I 는 정수·분수 모두).
fn back<I: Into<f64> + Copy>(terms: &[(I, i32, f64)], x: f64, y: f64) -> f64 {
    terms
        .iter()
        .map(|&(i, j, n)| n * x.powf(i.into()) * y.powi(j))
        .sum()
}

/// 증가함수 f(x)=(값, 기울기) 의 [lo,hi] 안 근. 갱신 뉴턴, 벗어나면 이분(f(lo)≤0≤f(hi) 여야 한다).
fn root_inc(
    mut lo: f64,
    mut hi: f64,
    mut f: impl FnMut(f64) -> Result<(f64, f64)>,
    cancel: Cancel<'_>,
) -> Result<f64> {
    let mut x = 0.5 * (lo + hi);
    let mut res = f64::NAN;
    for it in 0..MAX_IT {
        cancel.check()?;
        let (fx, dfx) = f(x)?;
        res = fx;
        if !fx.is_finite() {
            return Err(NumError::NoConvergence {
                iterations: it,
                residual: fx,
            });
        }
        if fx == 0.0 {
            return Ok(x);
        }
        if fx < 0.0 {
            lo = x;
        } else {
            hi = x;
        }
        let newton = x - fx / dfx;
        let xn = if newton > lo && newton < hi {
            newton
        } else {
            0.5 * (lo + hi)
        };
        if (xn - x).abs() <= 1e-13 * xn.abs() || hi - lo <= 1e-13 * hi.abs() {
            return Ok(xn);
        }
        x = xn;
    }
    Err(NumError::NoConvergence {
        iterations: MAX_IT,
        residual: res,
    })
}

// ---------------------------------------------------------------- 깁스 영역(1·2·5)

/// 무차원 깁스 γ 와 π·τ 도함수.
struct Gd {
    g: f64,
    gp: f64,
    gpp: f64,
    gt: f64,
    gtt: f64,
    gpt: f64,
}

/// 표 3·12·39(Table 3 의 관계식은 γ 가 이상기체부를 포함해도 그대로) 로 γ 에서 열물성.
fn from_gibbs(region: u8, p: f64, t: f64, g: &Gd, pstar: f64, tstar: f64) -> Props {
    let (pi, tau) = (p / pstar, tstar / t);
    let a = g.gp - tau * g.gpt;
    Props {
        region,
        p,
        t,
        v: R * t * g.gp / (pstar * 1000.0),
        h: R * t * tau * g.gt,
        s: R * (tau * g.gt - g.g),
        u: R * t * (tau * g.gt - pi * g.gp),
        cp: Some(-R * tau * tau * g.gtt),
        cv: Some(R * (-tau * tau * g.gtt + a * a / g.gpp)),
        w: Some((1000.0 * R * t * g.gp * g.gp / (a * a / (tau * tau * g.gtt) - g.gpp)).sqrt()),
        x: None,
    }
}

/// 영역 1, 식 (7), Table 2: π=p/16.53 MPa, τ=1386 K/T, 항 (7.1-π)^I (τ-1.222)^J.
fn eval1(p: f64, t: f64) -> Props {
    let (pi, tau) = (p / 16.53, 1386.0 / t);
    let f = poly(&R1_G, 7.1 - pi, tau - 1.222);
    let g = Gd {
        g: f[0],
        gp: -f[1],
        gpp: f[2],
        gt: f[3],
        gtt: f[4],
        gpt: -f[5],
    };
    from_gibbs(1, p, t, &g, 16.53, 1386.0)
}

/// 이상기체부 ln π(영역 2·5 만) + Σ n° τ^J° 의 (값 제외) τ 도함수 [Σ, 1차, 2차].
fn ideal_tau(terms: &[(i32, f64)], tau: f64) -> [f64; 3] {
    let mut r = [0.0; 3];
    for &(j, n) in terms {
        let fj = f64::from(j);
        r[0] += n * tau.powi(j);
        r[1] += n * fj * tau.powi(j - 1);
        r[2] += n * fj * (fj - 1.0) * tau.powi(j - 2);
    }
    r
}

/// 영역 2·5: γ = ln π + Σ n° τ^J° + Σ n π^I (τ-shift)^J (식 15~17 / 32~34), p*=1 MPa.
fn eval_ideal_residual(
    region: u8,
    p: f64,
    t: f64,
    tstar: f64,
    ideal: &[(i32, f64)],
    res: &[(i32, i32, f64)],
    shift: f64,
) -> Props {
    let tau = tstar / t;
    let (f, i) = (poly(res, p, tau - shift), ideal_tau(ideal, tau));
    let g = Gd {
        g: p.ln() + i[0] + f[0],
        gp: 1.0 / p + f[1],
        gpp: -1.0 / (p * p) + f[2],
        gt: i[1] + f[3],
        gtt: i[2] + f[4],
        gpt: f[5],
    };
    from_gibbs(region, p, t, &g, 1.0, tstar)
}

/// 영역 2, 식 (15)~(17), Table 10·11: T*=540 K, 잔류부 (τ-0.5)^J.
fn eval2(p: f64, t: f64) -> Props {
    eval_ideal_residual(2, p, t, 540.0, &R2_G0, &R2_GR, 0.5)
}

/// 영역 5, 식 (32)~(34), Table 37·38: T*=1000 K.
fn eval5(p: f64, t: f64) -> Props {
    eval_ideal_residual(5, p, t, 1000.0, &R5_G0, &R5_GR, 0.0)
}

// ---------------------------------------------------------------- 영역 3 (헬름홀츠)

/// 영역 3, 식 (28), Table 30·31: φ=n1 ln δ+Σ n δ^I τ^J, δ=ρ/322, τ=647.096 K/T. 압력은 ρ,T 에서 나온다.
fn eval3_rho(rho: f64, t: f64) -> Props {
    let (d, tau) = (rho / RHOC, TC / t);
    let n1 = R3_F[0].2;
    let f = poly(&R3_F[1..], d, tau);
    let (phid, phidd) = (n1 / d + f[1], -n1 / (d * d) + f[2]);
    let (phit, phitt, phidt) = (f[3], f[4], f[5]);
    let a = d * phid - d * tau * phidt;
    let b = 2.0 * d * phid + d * d * phidd;
    Props {
        region: 3,
        p: rho * R * t * d * phid / 1000.0,
        t,
        v: 1.0 / rho,
        h: R * t * (tau * phit + d * phid),
        s: R * (tau * phit - (n1 * d.ln() + f[0])),
        u: R * t * tau * phit,
        cp: Some(R * (-tau * tau * phitt + a * a / b)),
        cv: Some(-R * tau * tau * phitt),
        w: Some((1000.0 * R * t * (b - a * a / (tau * tau * phitt))).sqrt()),
        x: None,
    }
}

/// 압력과 dp/dρ (MPa, MPa·m³/kg).
fn p3(rho: f64, t: f64) -> (f64, f64) {
    let (d, tau) = (rho / RHOC, TC / t);
    let n1 = R3_F[0].2;
    let f = poly(&R3_F[1..], d, tau);
    let (phid, phidd) = (n1 / d + f[1], -n1 / (d * d) + f[2]);
    (
        rho * R * t * d * phid / 1000.0,
        R * t * (2.0 * d * phid + d * d * phidd) / 1000.0,
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Liquid,
    Vapor,
    Auto,
}

/// 영역 3 의 (p,T)→ρ. 액체·초임계는 위에서 내려오며, 증기는 아래에서 올라가며 p3-p 부호가 바뀌는 첫 칸을 잡아 푼다.
fn rho3(p: f64, t: f64, phase: Phase, cancel: Cancel<'_>) -> Result<f64> {
    let phase = match phase {
        Phase::Auto if t < TC => {
            if p > psat(t)? {
                Phase::Liquid
            } else {
                Phase::Vapor
            }
        }
        Phase::Auto => Phase::Liquid,
        ph => ph,
    };
    let f = |rho: f64| {
        let (pp, dp) = p3(rho, t);
        (pp - p, dp)
    };
    let (mut a, mut b);
    if phase == Phase::Liquid {
        b = RHO_HI;
        if f(b).0 < 0.0 {
            return domain(format!("영역 3 밖: p={p} MPa, T={t} K 가 너무 높은 압력"));
        }
        a = b - RHO_STEP;
        while f(a).0 >= 0.0 {
            cancel.check()?;
            b = a;
            a -= RHO_STEP;
            if a < RHO_LO {
                return domain(format!("영역 3 밖: p={p} MPa, T={t} K 에서 액체 해가 없음"));
            }
        }
    } else {
        a = RHO_LO;
        if f(a).0 > 0.0 {
            return domain(format!("영역 3 밖: p={p} MPa, T={t} K 에서 증기 해가 없음"));
        }
        b = a + RHO_STEP;
        while f(b).0 <= 0.0 {
            cancel.check()?;
            a = b;
            b += RHO_STEP;
            if b > RHO_HI {
                return domain(format!("영역 3 밖: p={p} MPa, T={t} K 에서 증기 해가 없음"));
            }
        }
    }
    root_inc(a, b, |x| Ok(f(x)), cancel)
}

fn eval3(p: f64, t: f64, phase: Phase, cancel: Cancel<'_>) -> Result<Props> {
    let mut pr = eval3_rho(rho3(p, t, phase, cancel)?, t);
    pr.p = p;
    Ok(pr)
}

// ---------------------------------------------------------------- 영역 4 포화선, 경계

/// 포화압 MPa, 식 (29a)·(30), Table 34. 273.15 K ≤ T ≤ Tc.
pub fn psat(t: f64) -> Result<f64> {
    if !(T_MIN..=TC).contains(&t) {
        return domain(format!("포화압은 273.15~{TC} K 에서만: T={t}"));
    }
    let n = &SAT_N;
    let th = t + n[8] / (t - n[9]);
    let a = th * th + n[0] * th + n[1];
    let b = n[2] * th * th + n[3] * th + n[4];
    let c = n[5] * th * th + n[6] * th + n[7];
    Ok((2.0 * c / (-b + (b * b - 4.0 * a * c).sqrt())).powi(4))
}

/// 포화온도 K, 식 (29a)·(31), Table 34. 611.213 Pa ≤ p ≤ 22.064 MPa.
pub fn tsat(p: f64) -> Result<f64> {
    if !(P_SAT_MIN..=PC).contains(&p) {
        return domain(format!("포화온도는 611.213 Pa~{PC} MPa 에서만: p={p}"));
    }
    let n = &SAT_N;
    let be = p.powf(0.25);
    let e = be * be + n[2] * be + n[5];
    let f = n[0] * be * be + n[3] * be + n[6];
    let g = n[1] * be * be + n[4] * be + n[7];
    let d = 2.0 * g / (-f - (f * f - 4.0 * e * g).sqrt());
    let k = n[9] + d;
    Ok((k - (k * k - 4.0 * (n[8] + n[9] * d)).sqrt()) / 2.0)
}

/// B23 경계 압력 MPa, 식 (5), Table 1 (623.15~863.15 K).
fn p_b23(t: f64) -> f64 {
    B23_N[0] + B23_N[1] * t + B23_N[2] * t * t
}

/// B23 경계 온도 K, 식 (6) (16.5292~100 MPa).
fn t_b23(p: f64) -> f64 {
    B23_N[3] + ((p - B23_N[4]) / B23_N[2]).sqrt()
}

/// B2bc 경계 엔탈피 kJ/kg, 식 (21), Table 19 (p ≥ n5).
fn h_b2bc(p: f64) -> f64 {
    B2BC_N[3] + ((p - B2BC_N[4]) / B2BC_N[2]).sqrt()
}

/// 영역 번호 결정(p MPa, T K). 포화선 위(액체·증기 구분 불가)와 범위 밖은 오류.
pub fn region_pt(p: f64, t: f64) -> Result<u8> {
    if !p.is_finite() || !t.is_finite() || p <= 0.0 || p > P_MAX {
        return domain(format!("압력은 0 초과 {P_MAX} MPa 이하: p={p}"));
    }
    if !(T_MIN..=T_MAX).contains(&t) {
        return domain(format!("온도는 273.15~2273.15 K: T={t}"));
    }
    let on_sat = |ps: f64| (p - ps).abs() <= 1e-9 * ps;
    if t <= T_13 {
        let ps = psat(t)?;
        if on_sat(ps) {
            return domain("포화선 위의 상태는 건도가 필요해 props_tx/props_px 를 쓴다");
        }
        return Ok(if p > ps { 1 } else { 2 });
    }
    if t <= T_23 {
        if p <= p_b23(t) {
            return Ok(2);
        }
        if t < TC && on_sat(psat(t)?) {
            return domain("포화선 위의 상태는 건도가 필요해 props_tx/props_px 를 쓴다");
        }
        return Ok(3);
    }
    if t <= T_25 {
        return Ok(2);
    }
    if p > P_5_MAX {
        return domain(format!("영역 5 는 50 MPa 이하: p={p}"));
    }
    Ok(5)
}

// ---------------------------------------------------------------- (p,T) 와 포화

/// (p,T) 열물성. 영역은 [`region_pt`].
pub fn props_pt(p: f64, t: f64, cancel: Cancel<'_>) -> Result<Props> {
    match region_pt(p, t)? {
        1 => Ok(eval1(p, t)),
        2 => Ok(eval2(p, t)),
        3 => eval3(p, t, Phase::Auto, cancel),
        _ => Ok(eval5(p, t)),
    }
}

/// 온도 T 의 포화 액체·포화 증기(T≤623.15 K 는 영역 1·2, 그 위는 영역 3 에서 p3(ρ,T)=ps(T) 를 풂).
fn sat_pair(t: f64, cancel: Cancel<'_>) -> Result<(Props, Props)> {
    let p = psat(t)?;
    if t <= T_13 {
        Ok((eval1(p, t), eval2(p, t)))
    } else if t < TC - 1e-9 {
        Ok((
            eval3(p, t, Phase::Liquid, cancel)?,
            eval3(p, t, Phase::Vapor, cancel)?,
        ))
    } else {
        let c = eval3(p, t, Phase::Auto, cancel)?;
        Ok((c.clone(), c))
    }
}

/// 영역 4 혼합: 건도 x 로 v·h·s·u 를 섞는다.
fn mix(l: &Props, g: &Props, x: f64) -> Props {
    let m = |a: f64, b: f64| a + x * (b - a);
    let pick = |a: Option<f64>, b: Option<f64>| {
        if x == 0.0 {
            a
        } else if x == 1.0 {
            b
        } else {
            None
        }
    };
    Props {
        region: 4,
        p: l.p,
        t: l.t,
        v: m(l.v, g.v),
        h: m(l.h, g.h),
        s: m(l.s, g.s),
        u: m(l.u, g.u),
        cp: pick(l.cp, g.cp),
        cv: pick(l.cv, g.cv),
        w: pick(l.w, g.w),
        x: Some(x),
    }
}

fn check_x(x: f64) -> Result<()> {
    if (0.0..=1.0).contains(&x) {
        Ok(())
    } else {
        domain(format!("건도는 0~1: x={x}"))
    }
}

/// 온도와 건도(0 포화액, 1 포화증기)로 영역 4 상태.
pub fn props_tx(t: f64, x: f64, cancel: Cancel<'_>) -> Result<Props> {
    check_x(x)?;
    let (l, g) = sat_pair(t, cancel)?;
    Ok(mix(&l, &g, x))
}

/// 압력과 건도로 영역 4 상태.
pub fn props_px(p: f64, x: f64, cancel: Cancel<'_>) -> Result<Props> {
    check_x(x)?;
    let (l, g) = sat_pair(tsat(p)?, cancel)?;
    let mut m = mix(&l, &g, x);
    m.p = p;
    Ok(m)
}

// ---------------------------------------------------------------- 역식 (p,h)·(p,s)

#[derive(Clone, Copy)]
enum Var {
    H,
    S,
}

fn val(v: Var, pr: &Props) -> f64 {
    match v {
        Var::H => pr.h,
        Var::S => pr.s,
    }
}

/// 영역 1 역식 T(p,h) 식 (11) Table 6 / T(p,s) 식 (13) Table 8.
fn t1_back(p: f64, z: f64, v: Var) -> f64 {
    match v {
        Var::H => back(&R1_TPH, p, z / 2500.0 + 1.0),
        Var::S => back(&R1_TPS, p, z + 2.0),
    }
}

/// 영역 2 역식. (p,h): 2a 식 (22) / 2b 식 (23) / 2c 식 (24), 경계 p=4 MPa 와 B2bc 식 (21).
/// (p,s): 2a 식 (25) / 2b 식 (26) / 2c 식 (27), 경계 p=4 MPa 와 s=5.85 kJ/(kg·K).
fn t2_back(p: f64, z: f64, v: Var) -> f64 {
    match v {
        Var::H => {
            let eta = z / 2000.0;
            if p <= P_2A_MAX {
                back(&R2A_TPH, p, eta - 2.1)
            } else if p < B2BC_N[4] || z >= h_b2bc(p) {
                back(&R2B_TPH, p - 2.0, eta - 2.6)
            } else {
                back(&R2C_TPH, p + 25.0, eta - 1.8)
            }
        }
        Var::S => {
            if p <= P_2A_MAX {
                back(&R2A_TPS, p, z / 2.0 - 2.0)
            } else if z >= 5.85 {
                back(&R2B_TPS, p, 10.0 - z / S_STAR_2B)
            } else {
                back(&R2C_TPS, p, 2.0 - z / 2.9251)
            }
        }
    }
}

/// `[사용자 2026-11-09]`(note-0374: (p,h)·(p,s) 는 역식 뒤 기본식으로 다듬기) 역식이 준 T 를 기본식으로 다듬는다(뉴턴: dh/dT=cp, ds/dT=cp/T). 역식 오차 ~25 mK 를 없애 되돌림이 맞게 한다.
fn polish(p: f64, z: f64, v: Var, mut t: f64, eval: fn(f64, f64) -> Props) -> Props {
    let mut pr = eval(p, t);
    for _ in 0..3 {
        let d = val(v, &pr) - z;
        if d.abs() <= 1e-13 * z.abs().max(1.0) {
            break;
        }
        let cp = pr.cp.unwrap_or(f64::NAN);
        t -= d / if matches!(v, Var::S) { cp / t } else { cp };
        pr = eval(p, t);
    }
    pr
}

/// 한 압력에서 값(h 또는 s)에 맞는 온도를 [lo,hi] 에서 찾는다(값은 T 에 증가). 끝점 밖이면 끝점.
fn solve_t(
    lo: f64,
    hi: f64,
    z: f64,
    v: Var,
    mut eval: impl FnMut(f64) -> Result<Props>,
    cancel: Cancel<'_>,
) -> Result<Props> {
    let g = |pr: &Props| {
        let cp = pr.cp.unwrap_or(f64::NAN);
        (
            val(v, pr) - z,
            if matches!(v, Var::S) { cp / pr.t } else { cp },
        )
    };
    let a = eval(lo)?;
    if g(&a).0 >= 0.0 {
        return Ok(a);
    }
    let b = eval(hi)?;
    if g(&b).0 <= 0.0 {
        return Ok(b);
    }
    let t = root_inc(lo, hi, |t| Ok(g(&eval(t)?)), cancel)?;
    eval(t)
}

fn pz(p: f64, z: f64, v: Var, cancel: Cancel<'_>) -> Result<Props> {
    if !p.is_finite() || !z.is_finite() || !(P_SAT_MIN..=P_MAX).contains(&p) {
        return domain(format!(
            "압력은 611.213 Pa~{P_MAX} MPa 이고 값은 유한해야 함: p={p}, 값={z}"
        ));
    }
    let region1 = || {
        if val(v, &eval1(p, T_MIN)) - z > 1e-9 * z.abs().max(1.0) {
            return domain(format!("273.15 K 아래: p={p} MPa, 값={z}"));
        }
        Ok(polish(p, z, v, t1_back(p, z, v), eval1))
    };
    let region2 = || -> Result<Props> {
        let hot = eval2(p, T_25);
        if val(v, &hot) >= z {
            return Ok(polish(p, z, v, t2_back(p, z, v), eval2));
        }
        if p > P_5_MAX || val(v, &eval5(p, T_MAX)) < z {
            return domain(format!("영역 밖(너무 뜨거움): p={p} MPa, 값={z}"));
        }
        solve_t(T_25, T_MAX, z, v, |t| Ok(eval5(p, t)), cancel)
    };
    let p13 = psat(T_13)?;
    if p <= p13 {
        let ts = tsat(p)?;
        let (l, g) = (eval1(p, ts), eval2(p, ts));
        return if z <= val(v, &l) {
            region1()
        } else if z < val(v, &g) {
            let x = (z - val(v, &l)) / (val(v, &g) - val(v, &l));
            let mut m = mix(&l, &g, x);
            m.p = p;
            Ok(m)
        } else {
            region2()
        };
    }
    if z <= val(v, &eval1(p, T_13)) {
        return region1();
    }
    let tb = t_b23(p);
    let ph = |phase| move |t: f64| eval3(p, t, phase, cancel);
    if p < PC {
        let ts = tsat(p)?;
        let (l, g) = (
            eval3(p, ts, Phase::Liquid, cancel)?,
            eval3(p, ts, Phase::Vapor, cancel)?,
        );
        if z < val(v, &l) {
            return solve_t(T_13, ts, z, v, ph(Phase::Liquid), cancel);
        }
        if z < val(v, &g) {
            let x = (z - val(v, &l)) / (val(v, &g) - val(v, &l));
            let mut m = mix(&l, &g, x);
            m.p = p;
            return Ok(m);
        }
        if z <= val(v, &eval3(p, tb, Phase::Vapor, cancel)?) {
            return solve_t(ts, tb, z, v, ph(Phase::Vapor), cancel);
        }
    } else if z <= val(v, &eval3(p, tb, Phase::Auto, cancel)?) {
        return solve_t(T_13, tb, z, v, ph(Phase::Auto), cancel);
    }
    region2()
}

/// (p,h) 열물성(h kJ/kg). 영역 1·2 는 역식 (11)·(22)~(24) 에 기본식 뉴턴 보정, 영역 3·5 는 기본식을 풂,
/// 포화 사이면 영역 4(건도 x).
pub fn props_ph(p: f64, h: f64, cancel: Cancel<'_>) -> Result<Props> {
    pz(p, h, Var::H, cancel)
}

/// (p,s) 열물성(s kJ/(kg·K)). 역식 (13)·(25)~(27), 나머지는 [`props_ph`] 와 같다.
pub fn props_ps(p: f64, s: f64, cancel: Cancel<'_>) -> Result<Props> {
    pz(p, s, Var::S, cancel)
}

// ---------------------------------------------------------------- 시험

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    const NO: Cancel<'static> = Cancel::NONE;

    fn close(a: f64, b: f64, rel: f64, what: &str) {
        assert!(
            (a - b).abs() <= rel * b.abs().max(1e-300),
            "{what}: {a} vs {b}"
        );
    }

    /// 문서 표는 유효숫자 9자리라 상대 2e-8 까지 본다.
    const TAB: f64 = 2e-8;

    fn check(pr: &Props, exp: [f64; 6], what: &str) {
        close(pr.v, exp[0], TAB, &format!("{what} v"));
        close(pr.h, exp[1], TAB, &format!("{what} h"));
        close(pr.u, exp[2], TAB, &format!("{what} u"));
        close(pr.s, exp[3], TAB, &format!("{what} s"));
        close(pr.cp.unwrap(), exp[4], TAB, &format!("{what} cp"));
        close(pr.w.unwrap(), exp[5], TAB, &format!("{what} w"));
    }

    // Table 5 (영역 1, 식 7): [v, h, u, s, cp, w]
    #[test]
    fn t5_region1() {
        let cases = [
            (
                3.0,
                300.0,
                [
                    0.100215168e-2,
                    0.115331273e3,
                    0.112324818e3,
                    0.392294792,
                    0.417301218e1,
                    0.150773921e4,
                ],
            ),
            (
                80.0,
                300.0,
                [
                    0.971180894e-3,
                    0.184142828e3,
                    0.106448356e3,
                    0.368563852,
                    0.401008987e1,
                    0.163469054e4,
                ],
            ),
            (
                3.0,
                500.0,
                [
                    0.120241800e-2,
                    0.975542239e3,
                    0.971934985e3,
                    0.258041912e1,
                    0.465580682e1,
                    0.124071337e4,
                ],
            ),
        ];
        for (p, t, e) in cases {
            let pr = props_pt(p, t, NO).unwrap();
            assert_eq!(pr.region, 1);
            check(&pr, e, &format!("p={p} T={t}"));
        }
    }

    // Table 15 (영역 2, 식 15)
    #[test]
    fn t15_region2() {
        let cases = [
            (
                0.0035,
                300.0,
                [
                    0.394913866e2,
                    0.254991145e4,
                    0.241169160e4,
                    0.852238967e1,
                    0.191300162e1,
                    0.427920172e3,
                ],
            ),
            (
                0.0035,
                700.0,
                [
                    0.923015898e2,
                    0.333568375e4,
                    0.301262819e4,
                    0.101749996e2,
                    0.208141274e1,
                    0.644289068e3,
                ],
            ),
            (
                30.0,
                700.0,
                [
                    0.542946619e-2,
                    0.263149474e4,
                    0.246861076e4,
                    0.517540298e1,
                    0.103505092e2,
                    0.480386523e3,
                ],
            ),
        ];
        for (p, t, e) in cases {
            let pr = props_pt(p, t, NO).unwrap();
            assert_eq!(pr.region, 2);
            check(&pr, e, &format!("p={p} T={t}"));
        }
    }

    // Table 33 (영역 3, 식 28): (T, ρ) 에서 p·h·u·s·cp·w
    #[test]
    fn t33_region3() {
        let cases = [
            (
                650.0,
                500.0,
                [
                    0.255837018e2,
                    0.186343019e4,
                    0.181226279e4,
                    0.405427273e1,
                    0.138935717e2,
                    0.502005554e3,
                ],
            ),
            (
                650.0,
                200.0,
                [
                    0.222930643e2,
                    0.237512401e4,
                    0.226365868e4,
                    0.485438792e1,
                    0.446579342e2,
                    0.383444594e3,
                ],
            ),
            (
                750.0,
                500.0,
                [
                    0.783095639e2,
                    0.225868845e4,
                    0.210206932e4,
                    0.446971906e1,
                    0.634165359e1,
                    0.760696041e3,
                ],
            ),
        ];
        for (t, rho, e) in cases {
            let pr = eval3_rho(rho, t);
            close(pr.p, e[0], TAB, "p");
            close(pr.h, e[1], TAB, "h");
            close(pr.u, e[2], TAB, "u");
            close(pr.s, e[3], TAB, "s");
            close(pr.cp.unwrap(), e[4], TAB, "cp");
            close(pr.w.unwrap(), e[5], TAB, "w");
            // (p,T) 입력에서 같은 ρ 로 되돌아오는지(영역 3 은 반복해 푼다)
            let back = props_pt(e[0], t, NO).unwrap();
            assert_eq!(back.region, 3);
            close(back.v, 1.0 / rho, 1e-7, "v from p,T");
        }
    }

    // Table 42 (영역 5, 식 32)
    #[test]
    fn t42_region5() {
        let cases = [
            (
                0.5,
                1500.0,
                [
                    0.138455090e1,
                    0.521976855e4,
                    0.452749310e4,
                    0.965408875e1,
                    0.261609445e1,
                    0.917068690e3,
                ],
            ),
            (
                30.0,
                1500.0,
                [
                    0.230761299e-1,
                    0.516723514e4,
                    0.447495124e4,
                    0.772970133e1,
                    0.272724317e1,
                    0.928548002e3,
                ],
            ),
            (
                30.0,
                2000.0,
                [
                    0.311385219e-1,
                    0.657122604e4,
                    0.563707038e4,
                    0.853640523e1,
                    0.288569882e1,
                    0.106736948e4,
                ],
            ),
        ];
        for (p, t, e) in cases {
            let pr = props_pt(p, t, NO).unwrap();
            assert_eq!(pr.region, 5);
            check(&pr, e, &format!("p={p} T={t}"));
        }
    }

    // Table 35·36 (영역 4) 와 B23 식 (5)·(6) 의 문서 검증점
    #[test]
    fn saturation_and_b23() {
        for (t, p) in [
            (300.0, 0.353658941e-2),
            (500.0, 0.263889776e1),
            (600.0, 0.123443146e2),
        ] {
            close(psat(t).unwrap(), p, TAB, "ps");
        }
        for (p, t) in [
            (0.1, 0.372755919e3),
            (1.0, 0.453035632e3),
            (10.0, 0.584149488e3),
        ] {
            close(tsat(p).unwrap(), t, TAB, "Ts");
        }
        close(p_b23(623.15), 0.165291643e2, TAB, "B23 p");
        close(t_b23(0.165291643e2), 623.15, TAB, "B23 T");
        close(h_b2bc(100.0), 0.3516004323e4, 1e-9, "B2bc h");
    }

    // Table 7·9 (영역 1 역식), Table 24·29 (영역 2 역식)
    #[test]
    fn backward_tables() {
        for (p, h, t) in [
            (3.0, 500.0, 0.391798509e3),
            (80.0, 500.0, 0.378108626e3),
            (80.0, 1500.0, 0.611041229e3),
        ] {
            close(t1_back(p, h, Var::H), t, TAB, "T(p,h) r1");
        }
        for (p, s, t) in [
            (3.0, 0.5, 0.307842258e3),
            (80.0, 0.5, 0.309979785e3),
            (80.0, 3.0, 0.565899909e3),
        ] {
            close(t1_back(p, s, Var::S), t, TAB, "T(p,s) r1");
        }
        let ph = [
            (0.001, 3000.0, 0.534433241e3),
            (3.0, 3000.0, 0.575373370e3),
            (3.0, 4000.0, 0.101077577e4), // 식 22
            (5.0, 3500.0, 0.801299102e3),
            (5.0, 4000.0, 0.101531583e4),
            (25.0, 3500.0, 0.875279054e3), // 식 23
            (40.0, 2700.0, 0.743056411e3),
            (60.0, 2700.0, 0.791137067e3),
            (60.0, 3200.0, 0.882756860e3), // 식 24
        ];
        for (p, h, t) in ph {
            close(t2_back(p, h, Var::H), t, TAB, "T(p,h) r2");
        }
        let ps = [
            (0.1, 7.5, 0.399517097e3),
            (0.1, 8.0, 0.514127081e3),
            (2.5, 8.0, 0.103984917e4), // 식 25
            (8.0, 6.0, 0.600484040e3),
            (8.0, 7.5, 0.106495556e4),
            (90.0, 6.0, 0.103801126e4), // 식 26
            (20.0, 5.75, 0.697992849e3),
            (80.0, 5.25, 0.854011484e3),
            (80.0, 5.75, 0.949017998e3), // 식 27
        ];
        for (p, s, t) in ps {
            close(t2_back(p, s, Var::S), t, TAB, "T(p,s) r2");
        }
    }

    /// 열역학 항등식 cp-cv = -T (dv/dT)p² / (dv/dp)T 를 유한차분으로 확인(모든 영역의 cv·cp 서로 검증).
    #[test]
    fn cp_cv_identity() {
        for (p, t, rg) in [
            (3.0, 500.0, 1),
            (0.5, 700.0, 2),
            (30.0, 700.0, 2),
            (30.0, 650.0, 3),
            (50.0, 750.0, 3),
            (30.0, 1500.0, 5),
        ] {
            let f = |p: f64, t: f64| props_pt(p, t, NO).unwrap().v;
            let (dp, dt) = (1e-4 * p, 1e-4 * t);
            let dvdt = (f(p, t + dt) - f(p, t - dt)) / (2.0 * dt);
            let dvdp = (f(p + dp, t) - f(p - dp, t)) / (2.0 * dp);
            let pr = props_pt(p, t, NO).unwrap();
            assert_eq!(pr.region, rg);
            // dvdp 는 (m³/kg)/MPa, cp 는 kJ 단위(1 MPa = 1000 kJ/m³)라 1000 을 곱한다.
            let diff = -t * dvdt * dvdt * 1000.0 / dvdp;
            close(
                pr.cp.unwrap() - pr.cv.unwrap(),
                diff,
                2e-5,
                &format!("cp-cv region {rg}"),
            );
        }
    }

    #[test]
    fn saturated_states() {
        // 0.1 MPa·1 MPa 포화(공개 증기표: h' 417.44·h'' 2675.0, 762.5·2777.1 kJ/kg 부근)
        let l = props_px(0.1, 0.0, NO).unwrap();
        let g = props_px(0.1, 1.0, NO).unwrap();
        assert_eq!(l.region, 4);
        close(l.h, 417.44, 5e-4, "h' 0.1");
        close(g.h, 2675.0, 2e-3, "h'' 0.1");
        close(props_px(1.0, 0.0, NO).unwrap().h, 762.5, 2e-3, "h' 1");
        // 건도 섞기와 기준점(삼중점 포화액 u≈0, s≈0)
        let m = props_px(0.1, 0.5, NO).unwrap();
        close(m.h, 0.5 * (l.h + g.h), 1e-12, "mix h");
        assert!(m.cp.is_none() && m.w.is_none());
        let tp = props_tx(273.16, 0.0, NO).unwrap();
        assert!(tp.u.abs() < 1e-3 && tp.s.abs() < 1e-5, "{tp:?}");
        // 영역 3 포화(T>623.15): 임계압 아래, ρ' > ρc > ρ''
        let c = props_tx(640.0, 0.0, NO).unwrap();
        let v = props_tx(640.0, 1.0, NO).unwrap();
        close(c.p, psat(640.0).unwrap(), 1e-12, "ps 640");
        assert!(1.0 / c.v > RHOC && 1.0 / v.v < RHOC);
        close(p3(1.0 / c.v, 640.0).0, c.p, 1e-9, "p3 액체");
        close(p3(1.0 / v.v, 640.0).0, c.p, 1e-9, "p3 증기");
    }

    #[test]
    fn ph_ps_round_trip() {
        let cases = [
            (3.0, 300.0),
            (80.0, 300.0),
            (3.0, 500.0), // 영역 1
            (0.0035, 300.0),
            (30.0, 700.0),
            (0.5, 700.0), // 영역 2
            (30.0, 650.0),
            (50.0, 750.0),
            (22.0, 645.0),
            (20.0, 635.0),
            (16.6, 623.2),
            (99.0, 860.0),
            (20.0, 645.0),
            (18.0, 635.0),
            (25.0, 700.0), // 영역 3(임계압 아래·위, 증기쪽)
            (0.5, 1500.0),
            (30.0, 2000.0), // 영역 5
        ];
        for (p, t) in cases {
            let a = props_pt(p, t, NO).unwrap();
            let b = props_ph(p, a.h, NO).unwrap();
            close(b.t, t, 1e-8, &format!("T from (p,h) p={p} T={t}"));
            assert_eq!(b.region, a.region, "p={p} T={t}");
            let c = props_ps(p, a.s, NO).unwrap();
            close(c.t, t, 1e-8, &format!("T from (p,s) p={p} T={t}"));
            close(c.v, a.v, 1e-7, "v from (p,s)");
        }
    }

    #[test]
    fn two_phase_from_ph_ps() {
        let (l, g) = (
            props_px(1.0, 0.0, NO).unwrap(),
            props_px(1.0, 1.0, NO).unwrap(),
        );
        let h = 0.3 * g.h + 0.7 * l.h;
        let m = props_ph(1.0, h, NO).unwrap();
        assert_eq!(m.region, 4);
        close(m.x.unwrap(), 0.3, 1e-12, "x");
        let m = props_ps(1.0, 0.8 * g.s + 0.2 * l.s, NO).unwrap();
        close(m.x.unwrap(), 0.8, 1e-12, "x(s)");
        // 영역 3 쪽 포화(p>16.53 MPa)
        let (l, g) = (
            props_px(20.0, 0.0, NO).unwrap(),
            props_px(20.0, 1.0, NO).unwrap(),
        );
        let m = props_ph(20.0, 0.5 * (l.h + g.h), NO).unwrap();
        assert_eq!(m.region, 4);
        close(m.x.unwrap(), 0.5, 1e-12, "x r3");
    }

    #[test]
    fn domain_errors() {
        let bad = |r: Result<Props>| matches!(r, Err(NumError::Domain(_)));
        assert!(bad(props_pt(0.0, 400.0, NO)));
        assert!(bad(props_pt(-1.0, 400.0, NO)));
        assert!(bad(props_pt(f64::NAN, 400.0, NO)));
        assert!(bad(props_pt(1.0, 250.0, NO)));
        assert!(bad(props_pt(1.0, 2300.0, NO)));
        assert!(bad(props_pt(101.0, 400.0, NO)));
        assert!(bad(props_pt(60.0, 1500.0, NO))); // 영역 5 는 50 MPa 까지
        let ps = psat(400.0).unwrap();
        assert!(bad(props_pt(ps, 400.0, NO))); // 포화선 위
        assert!(bad(props_tx(500.0, 1.5, NO)));
        assert!(bad(props_px(30.0, 0.5, NO)));
        assert!(bad(props_ph(0.0, 1000.0, NO)));
        assert!(bad(props_ph(1.0, -10.0, NO))); // 273.15 K 아래
        assert!(bad(props_ph(1.0, 1.0e5, NO))); // 2273.15 K 위
        assert!(bad(props_ps(1.0, f64::INFINITY, NO)));
        assert!(matches!(psat(200.0), Err(NumError::Domain(_))));
        assert!(matches!(tsat(0.0), Err(NumError::Domain(_))));
        assert!(matches!(tsat(23.0), Err(NumError::Domain(_))));
    }

    #[test]
    fn root_inc_no_convergence() {
        let r = root_inc(0.0, 1.0, |x| Ok((x - 0.25, 1.0)), NO).unwrap();
        close(r, 0.25, 1e-12, "root");
        let r = root_inc(0.0, 1.0, |_| Ok((f64::NAN, 1.0)), NO);
        assert!(matches!(r, Err(NumError::NoConvergence { .. })), "{r:?}");
    }

    #[test]
    fn cancel_region3() {
        let flag = AtomicBool::new(true);
        let c = Cancel::new(&flag);
        assert_eq!(props_pt(25.0, 650.0, c), Err(NumError::Cancelled));
        assert_eq!(props_ph(30.0, 2000.0, c), Err(NumError::Cancelled));
        flag.store(false, Ordering::Relaxed);
        assert!(props_pt(25.0, 650.0, c).is_ok());
    }
}
