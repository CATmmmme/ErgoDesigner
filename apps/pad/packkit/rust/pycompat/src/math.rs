//! `math` 모듈 함수와 `**` — 정의역·넘침을 조용한 `NaN`·`inf` 가 아니라 `Result` 로 돌려준다.
//!
//! 값 계산은 시스템 libm(리눅스 glibc)을 그대로 부른다 — CPython 도 같은 함수다. wasm32 에서는 Rust 의 `libm`
//! 이식이라 마지막 한두 자리가 다를 수 있다(비교는 상대 1e-12 안). `pow`·`exp`·`ln`·`log10` 만은 glibc 알고리즘을 이식해 비트까지 같다. 오류 판정과 메시지는 CPython 3.14 와 같다.

use crate::error::{PyError, PyResult};
use crate::floatfmt::repr_float;

fn got(x: f64) -> String {
    repr_float(x)
}

/// `math.sqrt` — 음수는 `ValueError`.
pub fn sqrt(x: f64) -> PyResult<f64> {
    if x < 0.0 {
        return Err(PyError::value(format!("expected a nonnegative input, got {}", got(x))));
    }
    Ok(x.sqrt())
}

/// `exp`·`ln` 값. 네이티브는 시스템 libm(= 파이썬이 쓰는 glibc), wasm32 는 같은 알고리즘의 이식(`glibc_explog`) —
/// wasm32 의 `exp`·`ln` 은 다른 알고리즘이라 마지막 자리가 가끔 달라 반올림 동점의 글자로 퍼진다.
#[inline]
fn libm_exp(x: f64) -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        crate::glibc_explog::exp(x)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        x.exp()
    }
}

#[inline]
fn libm_ln(x: f64) -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        crate::glibc_explog::log(x)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        x.ln()
    }
}

#[inline]
fn libm_log10(x: f64) -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        crate::glibc_explog::log10(x)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        x.log10()
    }
}

/// `math.exp` — 넘치면 `OverflowError`.
pub fn exp(x: f64) -> PyResult<f64> {
    let r = libm_exp(x);
    if r.is_infinite() && x.is_finite() {
        return Err(PyError::overflow("math range error"));
    }
    Ok(r)
}

fn positive_input(x: f64) -> PyResult<()> {
    if x <= 0.0 {
        return Err(PyError::value(format!("expected a positive input, got {}", got(x))));
    }
    Ok(())
}

/// `math.log(x)` — 0 이하는 `ValueError`.
pub fn ln(x: f64) -> PyResult<f64> {
    positive_input(x)?;
    Ok(libm_ln(x))
}

/// `math.log10`.
pub fn log10(x: f64) -> PyResult<f64> {
    positive_input(x)?;
    Ok(libm_log10(x))
}

/// `math.log(x, base)` = `log(x) / log(base)` (밑이 1 이면 `ZeroDivisionError`).
pub fn log_base(x: f64, base: f64) -> PyResult<f64> {
    let num = ln(x)?;
    let den = ln(base)?;
    if den == 0.0 {
        return Err(PyError::zero_division("division by zero"));
    }
    Ok(num / den)
}

fn finite_input(x: f64) -> PyResult<()> {
    if x.is_infinite() {
        return Err(PyError::value(format!("expected a finite input, got {}", got(x))));
    }
    Ok(())
}

/// `math.sin` — 무한대는 `ValueError`.
pub fn sin(x: f64) -> PyResult<f64> {
    finite_input(x)?;
    Ok(x.sin())
}

/// `math.cos`.
pub fn cos(x: f64) -> PyResult<f64> {
    finite_input(x)?;
    Ok(x.cos())
}

/// `math.tan`.
pub fn tan(x: f64) -> PyResult<f64> {
    finite_input(x)?;
    Ok(x.tan())
}

fn unit_range(x: f64) -> PyResult<()> {
    if x.abs() > 1.0 {
        return Err(PyError::value(format!(
            "expected a number in range from -1 up to 1, got {}",
            got(x)
        )));
    }
    Ok(())
}

/// `math.acos` — 정의역 밖은 `ValueError`.
pub fn acos(x: f64) -> PyResult<f64> {
    unit_range(x)?;
    Ok(x.acos())
}

/// `math.asin`.
pub fn asin(x: f64) -> PyResult<f64> {
    unit_range(x)?;
    Ok(x.asin())
}

/// `math.atan2` — 어떤 입력도 오류가 없다.
pub fn atan2(y: f64, x: f64) -> f64 {
    y.atan2(x)
}

/// `math.radians` = `x * (pi / 180.0)`.
pub fn radians(x: f64) -> f64 {
    x * (std::f64::consts::PI / 180.0)
}

/// `math.degrees` = `x * (180.0 / pi)` — 실행 때 나눈 값(Rust `to_degrees` 의 상수와 마지막 자리가 다를 수 있어 쓰지 않는다).
pub fn degrees(x: f64) -> f64 {
    x * (180.0 / std::f64::consts::PI)
}

/// `math.isclose(a, b, rel_tol=rel_tol, abs_tol=0.0)`.
pub fn isclose(a: f64, b: f64, rel_tol: f64) -> bool {
    if a == b {
        return true;
    }
    if a.is_infinite() || b.is_infinite() {
        return false;
    }
    let diff = (b - a).abs();
    diff <= (rel_tol * b).abs() || diff <= (rel_tol * a).abs() || diff <= 0.0
}

/// `frexp` 의 지수만(0 이 아닌 유한한 값): `x = m * 2**e`, `0.5 <= |m| < 1`.
fn frexp_exp(x: f64) -> i32 {
    let bits = x.to_bits();
    let e = ((bits >> 52) & 0x7ff) as i32;
    if e == 0 {
        // 비정규: 앞자리 0 을 세어 정규화
        let m = bits & ((1u64 << 52) - 1);
        return -1022 - (m.leading_zeros() as i32 - 12);
    }
    e - 1022
}

/// `ldexp(1.0, e)` — 정규 범위(`-1022..=1023`)의 2 의 거듭제곱.
fn pow2(e: i32) -> f64 {
    f64::from_bits(((e + 1023) as u64) << 52)
}

// 아래 `vector_norm` 은 CPython `Modules/mathmodule.c` 의 `vector_norm` 을 옮긴 것이다 — PSF License Version 2,
// Copyright (c) 2001 Python Software Foundation; All Rights Reserved. 바꾼 점: C 를 Rust 로 옮겼다.
// 손실 없는 곱의 오차 항(CPython `dl_mul`)은 Rust `f64::mul_add`(FMA)로 구한다.
// 라이선스 전문은 패드 THIRD_PARTY_NOTICES.txt [4] 4번.
/// CPython `vector_norm`(`math.hypot` 의 본체, 3.10+): 2 의 거듭제곱으로 줄이고 이중 길이 합산 후 차분 보정 — libm `hypot` 와 마지막 자리가 다를 수 있다.
/// `max` 는 절댓값 가운데 가장 큰 수.
fn vector_norm(vec: &mut [f64], max: f64, found_nan: bool) -> f64 {
    if max.is_infinite() {
        return max;
    }
    if found_nan {
        return f64::NAN;
    }
    if max == 0.0 || vec.len() <= 1 {
        return max;
    }
    let max_e = frexp_exp(max);
    if max_e < -1023 {
        for v in vec.iter_mut() {
            *v /= f64::MIN_POSITIVE; // 비정규 → 정규
        }
        return f64::MIN_POSITIVE * vector_norm(vec, max / f64::MIN_POSITIVE, found_nan);
    }
    let scale = pow2(-max_e);
    let (mut csum, mut frac1, mut frac2) = (1.0f64, 0.0f64, 0.0f64);
    for &v in vec.iter() {
        let x = v * scale; // 손실 없는 줄임
        let hi = x * x; // dl_mul: 손실 없는 제곱
        let lo = x.mul_add(x, -hi);
        let sum = csum + hi; // dl_fast_sum: 손실 없는 덧셈
        let sum_lo = (csum - sum) + hi;
        csum = sum;
        frac1 += lo;
        frac2 += sum_lo;
    }
    let mut h = (csum - 1.0 + (frac1 + frac2)).sqrt();
    let hi = -h * h;
    let lo = (-h).mul_add(h, -hi);
    let sum = csum + hi;
    let sum_lo = (csum - sum) + hi;
    csum = sum;
    frac1 += lo;
    frac2 += sum_lo;
    let x = csum - 1.0 + (frac1 + frac2);
    h += x / (2.0 * h); // 차분 보정
    h / scale
}

/// `math.hypot(*args)` — 넘쳐도 오류가 아니라 `inf`(CPython 3.14). 인자는 하나 이상.
pub fn hypot_n(args: &[f64]) -> f64 {
    let mut vec: Vec<f64> = args.iter().map(|v| v.abs()).collect();
    let found_nan = vec.iter().any(|v| v.is_nan());
    let mut max = 0.0f64;
    for &v in &vec {
        if v > max {
            max = v;
        }
    }
    vector_norm(&mut vec, max, found_nan)
}

/// `math.hypot(a, b)`.
pub fn hypot(a: f64, b: f64) -> f64 {
    hypot_n(&[a, b])
}

// 아래 `erf` 의 식·계수는 FreeBSD msun `s_erf.c` 에서 왔다. 그 고지:
// ====================================================
// Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
//
// Developed at SunPro, a Sun Microsystems, Inc. business.
// Permission to use, copy, modify, and distribute this
// software is freely granted, provided that this notice
// is preserved.
// ====================================================
/// `math.erf` — 시스템 libm 의 `erf`(Sun msun `s_erf.c`)와 같은 식. 안의 `exp` 만 쓰는 libm 에 따른다.
/// 계수는 msun 원문의 자릿수를 그대로 둔다(출처 주석 유지) — 컴파일러가 가장 가까운 `f64` 로 줄인다.
#[allow(clippy::excessive_precision)]
pub fn erf(x: f64) -> f64 {
    const TINY: f64 = 1e-300;
    const EFX: f64 = 1.28379167095512586316e-01;
    const EFX8: f64 = 1.02703333676410069053e+00;
    const ERX: f64 = 8.45062911510467529297e-01;
    const PP: [f64; 5] = [
        1.28379167095512558561e-01,
        -3.25042107247001499370e-01,
        -2.84817495755985104766e-02,
        -5.77027029648944159157e-03,
        -2.37630166566501626084e-05,
    ];
    const QQ: [f64; 5] = [
        3.97917223959155352819e-01,
        6.50222499887672944485e-02,
        5.08130628187576562776e-03,
        1.32494738004321644526e-04,
        -3.96022827877536812320e-06,
    ];
    const PA: [f64; 7] = [
        -2.36211856075265944077e-03,
        4.14856118683748331666e-01,
        -3.72207876035701323847e-01,
        3.18346619901161753674e-01,
        -1.10894694282396677476e-01,
        3.54783043256182359371e-02,
        -2.16637559486879084300e-03,
    ];
    const QA: [f64; 6] = [
        1.06420880400844228286e-01,
        5.40397917702171048937e-01,
        7.18286544141962662868e-02,
        1.26171219808761642112e-01,
        1.36370839120290507362e-02,
        1.19844998467991074170e-02,
    ];
    const RA: [f64; 8] = [
        -9.86494403484714822705e-03,
        -6.93858572707181764372e-01,
        -1.05586262253232909814e+01,
        -6.23753324503260060396e+01,
        -1.62396669462573470355e+02,
        -1.84605092906711035994e+02,
        -8.12874355063065934246e+01,
        -9.81432934416914548592e+00,
    ];
    const SA: [f64; 8] = [
        1.96512716674392571292e+01,
        1.37657754143519042600e+02,
        4.34565877475229228821e+02,
        6.45387271733267880336e+02,
        4.29008140027567833386e+02,
        1.08635005541779435134e+02,
        6.57024977031928170135e+00,
        -6.04244152148580987438e-02,
    ];
    const RB: [f64; 7] = [
        -9.86494292470009928597e-03,
        -7.99283237680523006574e-01,
        -1.77579549177547519889e+01,
        -1.60636384855821916062e+02,
        -6.37566443368389627722e+02,
        -1.02509513161107724954e+03,
        -4.83519191608651397019e+02,
    ];
    const SB: [f64; 7] = [
        3.03380607434824582924e+01,
        3.25792512996573918826e+02,
        1.53672958608443695994e+03,
        3.19985821950859553908e+03,
        2.55305040643316442583e+03,
        4.74528541206955367215e+02,
        -2.24409524465858183362e+01,
    ];
    let hx = (x.to_bits() >> 32) as u32 as i32;
    let ix = hx & 0x7fff_ffff;
    if ix >= 0x7ff0_0000 {
        // erf(nan) = nan, erf(±inf) = ±1
        let i = (((hx as u32) >> 31) << 1) as i32;
        return f64::from(1 - i) + 1.0 / x;
    }
    if ix < 0x3feb_0000 {
        // |x| < 0.84375
        if ix < 0x3e30_0000 {
            // |x| < 2**-28
            if ix < 0x0080_0000 {
                return (8.0 * x + EFX8 * x) / 8.0;
            }
            return x + EFX * x;
        }
        let z = x * x;
        let r = PP[0] + z * (PP[1] + z * (PP[2] + z * (PP[3] + z * PP[4])));
        let s = 1.0 + z * (QQ[0] + z * (QQ[1] + z * (QQ[2] + z * (QQ[3] + z * QQ[4]))));
        let y = r / s;
        return x + x * y;
    }
    if ix < 0x3ff4_0000 {
        // 0.84375 <= |x| < 1.25
        let s = x.abs() - 1.0;
        let p = PA[0] + s * (PA[1] + s * (PA[2] + s * (PA[3] + s * (PA[4] + s * (PA[5] + s * PA[6])))));
        let q = 1.0 + s * (QA[0] + s * (QA[1] + s * (QA[2] + s * (QA[3] + s * (QA[4] + s * QA[5])))));
        return if hx >= 0 { ERX + p / q } else { -ERX - p / q };
    }
    if ix >= 0x4018_0000 {
        // |x| >= 6
        return if hx >= 0 { 1.0 - TINY } else { TINY - 1.0 };
    }
    let x = x.abs();
    let s = 1.0 / (x * x);
    let (r, ss) = if ix < 0x4006_db6e {
        // |x| < 1/0.35
        (
            RA[0] + s * (RA[1] + s * (RA[2] + s * (RA[3] + s * (RA[4] + s * (RA[5] + s * (RA[6] + s * RA[7])))))),
            1.0 + s * (SA[0] + s * (SA[1] + s * (SA[2] + s * (SA[3] + s * (SA[4] + s * (SA[5] + s * (SA[6] + s * SA[7]))))))),
        )
    } else {
        (
            RB[0] + s * (RB[1] + s * (RB[2] + s * (RB[3] + s * (RB[4] + s * (RB[5] + s * RB[6]))))),
            1.0 + s * (SB[0] + s * (SB[1] + s * (SB[2] + s * (SB[3] + s * (SB[4] + s * (SB[5] + s * SB[6])))))),
        )
    };
    let z = f64::from_bits(x.to_bits() & 0xffff_ffff_0000_0000);
    let r = (-z * z - 0.5625).exp() * ((z - x) * (z + x) + r / ss).exp();
    if hx >= 0 { 1.0 - r / x } else { r / x - 1.0 }
}

/// CPython `DOUBLE_IS_ODD_INTEGER`: `fmod(fabs(x), 2.0) == 1.0`.
fn is_odd_integer(x: f64) -> bool {
    x.abs() % 2.0 == 1.0
}

/// 밑과 지수가 걸러진 뒤의 `x ** y`. 네이티브는 시스템 libm(= 파이썬이 쓰는 glibc), wasm32 는 같은 알고리즘의 이식(`glibc_pow`) —
/// wasm32 의 `powf` 는 다른 알고리즘이라 마지막 자리가 가끔 달라 상쇄 뺄셈·글자로 퍼진다.
#[inline]
fn libm_pow(x: f64, y: f64) -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        crate::glibc_pow::pow(x, y)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        x.powf(y)
    }
}

/// 실수 `a ** b` (CPython `float_pow`). 0 의 음수 거듭제곱은 `ZeroDivisionError`, 넘침은 `OverflowError`.
/// 음수의 분수 거듭제곱은 파이썬이 복소수를 돌려주므로 `Unsupported`.
#[inline(never)]
pub fn pow(iv: f64, iw: f64) -> PyResult<f64> {
    // 1 의 모든 거듭제곱과 x ** 0 은 1(NaN 포함)
    if iw == 0.0 {
        return Ok(1.0);
    }
    if iv.is_nan() {
        return Ok(iv);
    }
    if iw.is_nan() {
        return Ok(if iv == 1.0 { 1.0 } else { iw });
    }
    if iw.is_infinite() {
        let iv_abs = iv.abs();
        if iv_abs == 1.0 {
            return Ok(1.0);
        }
        return Ok(if (iw > 0.0) == (iv_abs > 1.0) { iw.abs() } else { 0.0 });
    }
    if iv.is_infinite() {
        let odd_y = is_odd_integer(iw);
        return Ok(if iw > 0.0 {
            if odd_y { iv } else { iv.abs() }
        } else if odd_y {
            0.0f64.copysign(iv)
        } else {
            0.0
        });
    }
    if iv == 0.0 {
        let odd_y = is_odd_integer(iw);
        if iw < 0.0 {
            return Err(PyError::zero_division("zero to a negative power"));
        }
        return Ok(if odd_y { iv } else { 0.0 });
    }
    let mut iv = iv;
    let mut negate = false;
    if iv < 0.0 {
        if iw != iw.floor() {
            // 파이썬은 복소수 거듭제곱(`c_pow`)으로 넘어간다: 실수부·허수부 중 하나라도 넘치면 OverflowError, 아니면 복소수 결과(Unsupported)
            let len = iv.abs().powf(iw);
            let phase = 0.0f64.atan2(iv) * iw;
            if (len * phase.cos()).is_infinite() || (len * phase.sin()).is_infinite() {
                return Err(PyError::overflow("complex exponentiation"));
            }
            return Err(PyError::unsupported("음수의 분수 거듭제곱은 파이썬에서 복소수다"));
        }
        iv = -iv;
        negate = is_odd_integer(iw);
    }
    if iv == 1.0 {
        return Ok(if negate { -1.0 } else { 1.0 });
    }
    let mut ix = libm_pow(iv, iw);
    if ix.is_infinite() {
        return Err(PyError::overflow("(34, 'Numerical result out of range')"));
    }
    if negate {
        ix = -ix;
    }
    Ok(ix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domain_and_range_errors() {
        assert_eq!(sqrt(-1.0).unwrap_err().to_string(), "expected a nonnegative input, got -1.0");
        assert_eq!(exp(1000.0).unwrap_err().class_name(), "OverflowError");
        assert_eq!(exp(-1000.0).unwrap(), 0.0);
        assert_eq!(ln(0.0).unwrap_err().to_string(), "expected a positive input, got 0.0");
        assert_eq!(
            sin(f64::INFINITY).unwrap_err().to_string(),
            "expected a finite input, got inf"
        );
        assert_eq!(acos(2.0).unwrap_err().class_name(), "ValueError");
        assert_eq!(pow(0.0, -1.0).unwrap_err().to_string(), "zero to a negative power");
        assert_eq!(pow(10.0, 400.0).unwrap_err().class_name(), "OverflowError");
        assert_eq!(pow(-8.0, 1.0 / 3.0).unwrap_err().class_name(), "Unsupported");
        assert_eq!(pow(-2.0, 3.0).unwrap(), -8.0);
        assert_eq!(pow(2.0, 0.5).unwrap(), 2.0f64.sqrt());
        assert!(sqrt(f64::NAN).unwrap().is_nan());
    }

    fn f(h: &str) -> f64 {
        f64::from_bits(u64::from_str_radix(h, 16).unwrap())
    }

    /// CPython 3.14.4 `math.hypot` 의 비트 그대로(`vector_norm`). 시험값은 같은 씨앗으로 만든 무작위 쌍과 가장자리 값이다.
    #[test]
    fn hypot_matches_cpython_bits() {
        let rows = [
            ("c0519de197a6d4b4", "c06175216d48484c", "40638dc901600bec"),
            ("c06560d0c69df60e", "402cb4a26d69baa0", "4065740dd10a6125"),
            ("bfd0fc98b29e5570", "bffb877d1e131f48", "3ffbdad90b4536fb"),
            ("c06476df990e530c", "c03e313c2b0b62c0", "4064cf37bf4bc6ac"),
            ("c062cf55bbd4149a", "c05bad151f1dff42", "40675a0c175d9d30"),
            ("406662aca9a2fab0", "403ed7578946ee18", "4066b7090e781231"),
            ("4067d010bae1bb1e", "c066abbddf455610", "4070707c8339a7af"),
            ("bfe883aae7092fac", "3ff43b6a0d74bdd4", "3ff7a7c4c18ef5a8"),
            ("c05fed6798b638c5", "404051edaa47b540", "40607a10d6488834"),
            ("bffc2f7e930c44b4", "bff2d1928c0757d8", "4000f1fb7ca3d50b"),
            ("40520a3d43a58138", "c03cf68c432378c0", "4053705ac25d27d9"),
            ("3ff2d71d0970298c", "3fe978a64c7a2ea0", "3ff6bdb219fd4b5e"),
            ("c05997211b7a1062", "403dc4fce9033050", "405aa68e2b6b9bb4"),
            ("3ffebb2f4895ea56", "bff8719c3be78fc4", "4003a2303ec5bdbc"),
            ("bfa69a83940b93c0", "bffd7da0d84dc8f2", "3ffd7fcb28cbfd53"),
            ("4050d2536ff862b0", "405a7503a0f9d7a4", "405f5a17bb1952ae"),
            ("4062c61db19d5d88", "c052a0104cbf9bc4", "4064f4eb54ed4ae9"),
            ("4042dfbcda6ab7fc", "403ff544d7d837a0", "4048bacbcebe42a3"),
            ("4060ff966c55c0ea", "40663beb032fe720", "406bfccac47f9b9e"),
            ("40506a4be4cffff8", "c065f76e6b6e2524", "4067732644d32c2b"),
            ("404d6cff5272db18", "4068a7a0c641fabe", "4069ba99265d917c"),
            ("c0558a5ab88aca83", "c046d77a67d2f130", "40586180a8ae50c5"),
            ("bff88180a40ceab0", "bffc3a173e411c4a", "4002b0b1e61de535"),
            ("bfdbeab862a97108", "3ff7c560abf8d880", "3ff8c63e3651a6b9"),
            ("c064f88f3135d05f", "c0345335cbeaf420", "40651fd05c2b45ab"),
            ("40632b501f5b14f2", "405fed905861ab54", "4068f23255278658"),
            ("c056286bb62b87d3", "c040f0d17d569c58", "4057b8c15339f3b9"),
            ("bff4b8d946ca2414", "bff1279e62bb5b9c", "3ffae6c79b87e858"),
            ("c05aaa98a45965f2", "c0180f4401c802a0", "405ab571057beaf3"),
            ("c057b9afc179d25c", "c068cb9a1496eaf3", "406b7ca6d37e4684"),
            ("c04a263791c13354", "403a89575fee3ab8", "404d52a86fdbdfb7"),
            ("40530ca33b3d723c", "4018c94a7e0b7740", "40531cbc8d2d1735"),
            ("40519eb8dc3f4fac", "c0664ce416655ebc", "4067fa3f82894c5d"),
            ("405bff380de60930", "4062b9c4cd40eb8e", "40676130230627c9"),
            ("3fe1306686683688", "bffc0421b679a1b6", "3ffd4e05f9354b04"),
            ("bfe4791f36636bd0", "bffca299ef2e539c", "3ffe68ecc46694eb"),
            ("bfe1753ae62e21d8", "bffe5e31876ffe64", "3fff98fabd239ba5"),
            ("bfefb60490b6672c", "bfe388bd465d1080", "3ff29f53952b0621"),
            ("c04b2ad4f7256e40", "c062db9e94076f34", "40640b2e3f8cb906"),
            ("4068a7b6ff9c844c", "c02b355bd7f5e2b0", "4068b6b5c91c66fa"),
            ("c064b4ad2419697a", "c063e3ff9e108590", "406cb6364e29f9f1"),
            ("bffe8599865bb83e", "3ffcdcf2979dbd28", "4005010235d2e425"),
            ("40269b1d502cdce0", "c061ab7cccefe452", "4061b9ecc4dc5b14"),
            ("c067a5db2a02f8a6", "40267cd041cf1890", "4067b089ec9325c9"),
            ("bfe10ffb3177c5e4", "bff54f2eed2788c6", "3ff6f41fe3740e05"),
            ("405b319c46c8efd0", "402a12ec4a281e40", "405b636eb859fff9"),
            ("c05108937d0b62c8", "c05bb2221755ab72", "406041de734412e0"),
            ("40683f0daebd50dc", "4061a1a60c383bd0", "406dfaab22086659"),
            ("3fb20fe2bf1379a0", "bfe27ced344dcec4", "3fe2a0167b9b2fef"),
            ("bfeed35fdce6d490", "3fe8a48f19aea640", "3ff3bb86f549c16b"),
            ("4066d3649a26d976", "c0351be2c3925bd0", "4066fa4e4e0fd278"),
            ("406866e31bef3b40", "4066c00211973956", "4070ae52f354bace"),
            ("bff2eb8bfc2386ac", "3fdfc2d0bf8728e0", "3ff484caebbc82e3"),
            ("406403f25c906b60", "4061059322c30da4", "406a4650266bdbcd"),
            ("3fe48e1211eb2010", "3ffa39c9e31bb8a0", "3ffc2aea67641869"),
            ("405c3af42e64c70c", "40590398847dd274", "4062dbe93ab6b096"),
            ("c06012ec0889b84c", "405ce9ddf5f2b1f4", "40659e644984f2d3"),
            ("405e15155753baa4", "406795369ac2eb68", "406bf8a12aafd19e"),
            ("c043b8feb36a8af0", "406657006e47deec", "4066e0a44709951f"),
            ("3ff9e918c3b90b74", "3ff39dba7d3f3294", "40003fccaf4bddbd"),
            ("4008000000000000", "4010000000000000", "4014000000000000"),
            ("0000000000000000", "0000000000000000", "0000000000000000"),
            ("00000000000007e8", "00000000000007e8", "0000000000000b2e"),
            ("7e37e43c8800759c", "7e37e43c8800759c", "7e40e4d50f99b211"),
            ("0000000000000001", "0000000000000000", "0000000000000001"),
            ("3ff0000000000000", "3c670ef54646d497", "3ff0000000000000"),
            ("7ff0000000000000", "7ff8000000000000", "7ff0000000000000"),
            ("7ff8000000000000", "3ff0000000000000", "7ff8000000000000"),
        ];
        for (a, b, want) in rows {
            let got = hypot(f(a), f(b));
            let want = f(want);
            assert!(
                got.to_bits() == want.to_bits() || (got.is_nan() && want.is_nan()),
                "{a} {b}: {got:e} != {want:e}"
            );
        }
    }

    /// `math.erf`(glibc) 의 비트 — `exp` 를 쓰는 구간(|x| ≥ 1.25)은 libm 이 같을 때만 비트가 같으므로 한 자리 오차까지 본다.
    #[test]
    fn erf_matches_cpython() {
        let rows = [
            ("0000000000000000", "0000000000000000"),
            ("39b4484bfeebc2a0", "39b6e2e12dc3773d"),
            ("3e112e0be826d695", "3e1362a9ffc610dd"),
            ("3fd3333333333333", "3fd50838881dea0f"),
            ("3feae147ae147ae1", "3fe87c0c914f1a58"),
            ("3feccccccccccccd", "3fe98045a6c8a2e6"),
            ("3ff0000000000000", "3feaf767a741088b"),
            ("3ff3333333333333", "3fed214ac7b2d067"),
            ("3ff4cccccccccccd", "3fede364a1372d3a"),
            ("4000000000000000", "3fefd9ae142795e3"),
            ("4006db22d0e56042", "3fefff9019809317"),
            ("4007333333333333", "3fefffa9cfbea4e3"),
            ("400c000000000000", "3feffffe710d565e"),
            ("401799999999999a", "3fefffffffffffff"),
            ("4018000000000000", "3ff0000000000000"),
            ("bfd3333333333333", "bfd50838881dea0f"),
            ("bff0000000000000", "bfeaf767a741088b"),
            ("c000000000000000", "bfefd9ae142795e3"),
            ("c01c000000000000", "bff0000000000000"),
        ];
        for (x, want) in rows {
            let (got, want) = (erf(f(x)), f(want));
            assert!(
                got == want || (got - want).abs() <= want.abs() * 2e-16,
                "{x}: {got:e} != {want:e}"
            );
        }
    }

    #[test]
    fn atan2_and_angle_constants() {
        for (y, x, want) in [
            ("3ff0000000000000", "0000000000000000", "3ff921fb54442d18"),
            ("0000000000000000", "bff0000000000000", "400921fb54442d18"),
            ("c004000000000000", "4008000000000000", "bfe63b4bc3f16a8a"),
            ("01a56e1fc2f8f359", "fe37e43c8800759c", "400921fb54442d18"),
            ("3fb999999999999a", "3fb999999999999a", "3fe921fb54442d18"),
            ("8000000000000000", "bff0000000000000", "c00921fb54442d18"),
        ] {
            assert_eq!(atan2(f(y), f(x)).to_bits(), f(want).to_bits(), "{y} {x}");
        }
        assert_eq!(radians(180.0).to_bits(), std::f64::consts::PI.to_bits());
        assert_eq!(degrees(1.0).to_bits(), f("404ca5dc1a63c1f8").to_bits());
        assert!(isclose(1.0, 1.0 + 1e-13, 1e-12) && !isclose(1.0, 1.0 + 1e-11, 1e-12) && !isclose(f64::INFINITY, 1e308, 1e-12));
    }
}
