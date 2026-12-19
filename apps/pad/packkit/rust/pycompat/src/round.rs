//! 반올림: 파이썬 `round()` 와 엔진의 half-up(`numfmt.round_half_up` — `Decimal` `ROUND_HALF_UP`).

use crate::error::{PyError, PyResult};
use crate::exact::{Exact, Tie};
use crate::floatfmt::repr_float;

/// 2^63 — `i64` 범위의 열린 끝(정확히 표현되는 `f64`).
pub(crate) const TWO_POW_63: f64 = (1u64 << 63) as f64;

/// `round(x)` — 가장 가까운 정수, 동점은 짝수(2.5 → 2, 3.5 → 4). `NaN` 은 `ValueError`, 무한대는 `OverflowError`.
/// 결과가 `i64` 를 넘으면 `Unsupported`(파이썬은 큰 정수를 돌려준다).
pub fn round_to_int(x: f64) -> PyResult<i64> {
    float_to_int(x.round_ties_even())
}

/// `int(x)` — 0 쪽 절삭. 오류는 `round_to_int` 와 같다.
pub fn trunc_to_int(x: f64) -> PyResult<i64> {
    float_to_int(x.trunc())
}

fn float_to_int(r: f64) -> PyResult<i64> {
    if r.is_nan() {
        return Err(PyError::value("cannot convert float NaN to integer"));
    }
    if r.is_infinite() {
        return Err(PyError::overflow("cannot convert float infinity to integer"));
    }
    if !(-TWO_POW_63..TWO_POW_63).contains(&r) {
        return Err(PyError::unsupported("정수가 i64 범위를 넘는다(파이썬은 큰 정수로 돌려준다)"));
    }
    Ok(r as i64)
}

const NDIGITS_MAX: i64 = 323;
const NDIGITS_MIN: i64 = -308;

/// `round(x, ndigits)` — 이진값을 정확히 십진으로 펼쳐 `ndigits` 자리 짝수 쪽 반올림한 뒤 가장 가까운 `f64` 로
/// 돌아간다(`round(2.675, 2) == 2.67`). 유한하지 않은 `x` 는 그대로, 결과가 넘치면 `OverflowError`.
pub fn round_ndigits(x: f64, ndigits: i64) -> PyResult<f64> {
    if !x.is_finite() {
        return Ok(x);
    }
    if ndigits > NDIGITS_MAX {
        return Ok(x);
    }
    if ndigits < NDIGITS_MIN {
        return Ok(0.0 * x);
    }
    let n = Exact::from_f64(x.abs()).round_at(-(ndigits as i32), Tie::Even);
    let rounded = digits_to_f64(x.is_sign_negative(), &n, -(ndigits as i32));
    if rounded.is_infinite() {
        return Err(PyError::overflow("rounded value too large to represent"));
    }
    Ok(rounded)
}

/// ±(`n` 자릿수 정수) × 10^`exp10` 을 가장 가까운 `f64`(동점 짝수)로. `n` 이 비면 ±0.
pub(crate) fn digits_to_f64(negative: bool, n: &[u8], exp10: i32) -> f64 {
    let mut text = String::with_capacity(n.len() + 12);
    if negative {
        text.push('-');
    }
    if n.is_empty() {
        text.push('0');
    } else {
        text.extend(n.iter().map(|&d| char::from(b'0' + d)));
    }
    text.push('e');
    text.push_str(&exp10.to_string());
    text.parse::<f64>().expect("정수 자릿수와 지수는 항상 읽힌다")
}

/// `repr(x)` 의 최단 자릿수로 만든 `Decimal(repr(x))` — 부동소수 잡음(2.675 가 2.67499… 로 저장되는 것)을 피한다.
pub(crate) fn decimal_of_repr(x: f64) -> Exact {
    let s = format!("{:e}", x.abs());
    let (mant, exp) = s.split_once('e').expect("LowerExp 는 e 를 낸다");
    let mut digits: Vec<u8> = mant.bytes().filter(u8::is_ascii_digit).map(|b| b - b'0').collect();
    let e: i32 = exp.parse().expect("지수는 정수");
    if digits == [0] {
        return Exact {
            digits: Vec::new(),
            exp: 0,
        };
    }
    let n = digits.len() as i32;
    let trailing = digits.iter().rev().take_while(|&&d| d == 0).count();
    digits.truncate(digits.len() - trailing);
    Exact {
        digits,
        exp: e - (n - 1) + trailing as i32,
    }
}

const MAX_DIGITS_ARG: i32 = 100_000;

fn cannot_round(x: f64) -> PyError {
    PyError::value(format!("반올림할 수 없는 값이다: {}", repr_float(x)))
}

/// 엔진의 `numfmt.round_half_up(x, ndigits)` — `Decimal(repr(x))` 를 소수 `ndigits` 자리로 사사오입(0 에서 먼 쪽)한 뒤 `float`.
/// 음수 `ndigits` 는 10ⁿ 자리. 무한대·NaN 은 `ValueError`. 부호 있는 0(−0.4 → −0.0)도 파이썬과 같다.
pub fn round_half_up(x: f64, ndigits: i32) -> PyResult<f64> {
    if !x.is_finite() {
        return Err(cannot_round(x));
    }
    if ndigits.abs() > MAX_DIGITS_ARG {
        return Err(PyError::value("ndigits 가 너무 크다"));
    }
    let n = decimal_of_repr(x).round_at(-ndigits, Tie::AwayFromZero);
    Ok(digits_to_f64(x.is_sign_negative(), &n, -ndigits))
}

/// 파이썬 `float(Decimal(repr(x)).quantize(Decimal(1).scaleb(-ndigits), rounding=ROUND_HALF_UP))` — 기본 `Decimal` 문맥(28 자리).
/// `None` 은 `decimal.InvalidOperation`(무한대, 또는 결과 계수가 28 자리를 넘음). NaN 은 NaN 그대로. 부호 있는 0 도 파이썬과 같다.
pub fn quantize_half_up(x: f64, ndigits: i32) -> Option<f64> {
    if x.is_nan() {
        return Some(x);
    }
    if x.is_infinite() {
        return None;
    }
    let n = decimal_of_repr(x).round_at(-ndigits, Tie::AwayFromZero);
    if n.len() > 28 {
        return None;
    }
    Some(digits_to_f64(x.is_sign_negative(), &n, -ndigits))
}

/// `Decimal(repr(x))` 의 계수(끝의 0 을 남긴 십진 자릿수, 앞 0 없음 — 0 이면 `[0]`)와 지수. `x` 는 유한.
/// `Decimal` 은 `Decimal('100.0')` 의 계수를 1000, 지수를 -1 로 보존한다 — 아래 28 자리 반올림이 계수 자릿수를 센다.
fn decimal_coeff_of_repr(x: f64) -> (Vec<u8>, i32) {
    let r = repr_float(x.abs());
    let (mant, e) = match r.split_once('e') {
        Some((m, e)) => (m, e.parse::<i32>().expect("repr 지수는 정수")),
        None => (r.as_str(), 0),
    };
    let (int_part, frac_part) = mant.split_once('.').unwrap_or((mant, ""));
    let mut digits: Vec<u8> = int_part.bytes().chain(frac_part.bytes()).map(|b| b - b'0').collect();
    let lead = digits.iter().take_while(|&&d| d == 0).count();
    digits.drain(..lead.min(digits.len().saturating_sub(1)));
    (digits, e - frac_part.len() as i32)
}

/// 부호 없는 십진 자릿수 둘의 곱(앞 0 없음).
pub(crate) fn mul_digits(a: &[u8], b: &[u8]) -> Vec<u8> {
    let mut acc = vec![0u32; a.len() + b.len()];
    for (i, &x) in a.iter().rev().enumerate() {
        for (j, &y) in b.iter().rev().enumerate() {
            acc[i + j] += u32::from(x) * u32::from(y);
        }
    }
    let mut carry = 0u32;
    for slot in &mut acc {
        let t = *slot + carry;
        *slot = t % 10;
        carry = t / 10;
    }
    let mut out: Vec<u8> = acc.into_iter().rev().map(|d| d as u8).collect();
    let lead = out.iter().take_while(|&&d| d == 0).count();
    out.drain(..lead.min(out.len().saturating_sub(1)));
    out
}

/// `numfmt.round_half_up(Decimal(repr(a)) * Decimal(repr(b)))` — 파이썬 기본 `Decimal` 문맥(유효숫자 28 자리, 동점 짝수)으로 곱한 뒤
/// 정수 자리까지 half-up 으로 사사오입해 `float` 로. 체인 대형 잇수의 `_half_up`(입력의 최단 십진 표기로 곱해 부동소수 잡음을 피함).
/// `a`·`b` 는 유한해야 한다(아니면 `ValueError`). 결과가 `f64` 를 넘으면 `inf`(파이썬 `float(Decimal)` 도 `inf`).
pub fn decimal_mul_round_half_up(a: f64, b: f64) -> PyResult<f64> {
    if !a.is_finite() {
        return Err(cannot_round(a));
    }
    if !b.is_finite() {
        return Err(cannot_round(b));
    }
    let negative = a.is_sign_negative() != b.is_sign_negative();
    let (ca, ea) = decimal_coeff_of_repr(a);
    let (cb, eb) = decimal_coeff_of_repr(b);
    let mut p = mul_digits(&ca, &cb);
    let mut exp = ea + eb;
    if p == [0] {
        return Ok(if negative { -0.0 } else { 0.0 });
    }
    if p.len() > 28 {
        let cut = (p.len() - 28) as i32;
        let trailing = p.iter().rev().take_while(|&&d| d == 0).count();
        let exact = Exact {
            digits: p[..p.len() - trailing].to_vec(),
            exp: exp + trailing as i32,
        };
        exp += cut;
        p = exact.round_at(exp, Tie::Even);
    }
    let n = Exact { digits: p, exp }.round_at(0, Tie::AwayFromZero);
    Ok(digits_to_f64(negative, &n, 0))
}

/// 엔진의 `numfmt.round_sig_half_up(x, sig)` — 유효숫자 `sig` 자리 사사오입. 0 은 `0.0`(부호 없음).
/// `sig < 1` 이거나 무한대·NaN 이면 `ValueError`.
pub fn round_sig_half_up(x: f64, sig: i32) -> PyResult<f64> {
    if sig < 1 {
        return Err(PyError::value(format!("유효숫자 자리수는 1 이상이어야 한다: {sig}")));
    }
    if !x.is_finite() {
        return Err(cannot_round(x));
    }
    let d = decimal_of_repr(x);
    if d.is_zero() {
        return Ok(0.0);
    }
    if sig > MAX_DIGITS_ARG {
        return Err(PyError::value("sig 가 너무 크다"));
    }
    let pos = d.sci_exp() - sig + 1;
    let n = d.round_at(pos, Tie::AwayFromZero);
    Ok(digits_to_f64(x.is_sign_negative(), &n, pos))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_round_is_exact_and_bankers() {
        assert_eq!(round_to_int(2.5).unwrap(), 2);
        assert_eq!(round_to_int(3.5).unwrap(), 4);
        assert_eq!(round_to_int(-2.5).unwrap(), -2);
        assert_eq!(round_ndigits(2.675, 2).unwrap(), 2.67);
        assert_eq!(round_ndigits(0.285, 2).unwrap(), 0.28);
        assert_eq!(round_ndigits(1234.5, -2).unwrap(), 1200.0);
        assert!(round_ndigits(-0.4, 0).unwrap().is_sign_negative());
        assert!(round_to_int(f64::NAN).is_err());
        assert_eq!(round_to_int(f64::INFINITY).unwrap_err().class_name(), "OverflowError");
        assert_eq!(round_ndigits(1e300, -5).unwrap(), 1e300);
        assert_eq!(
            round_ndigits(1.7976931348623157e308, -308).unwrap_err().class_name(),
            "OverflowError"
        );
    }

    #[test]
    fn half_up_matches_catalog_convention() {
        assert_eq!(round_half_up(2.675, 2).unwrap(), 2.68);
        assert_eq!(round_half_up(2.5, 0).unwrap(), 3.0);
        assert_eq!(round_half_up(-2.5, 0).unwrap(), -3.0);
        assert!(round_half_up(-0.4, 0).unwrap().is_sign_negative());
        assert_eq!(round_half_up(1234.5, -1).unwrap(), 1230.0);
        assert_eq!(round_sig_half_up(1234.5, 3).unwrap(), 1230.0);
        assert_eq!(round_sig_half_up(0.012345, 3).unwrap(), 0.0123);
        assert_eq!(round_sig_half_up(-0.0, 3).unwrap().to_bits(), 0.0f64.to_bits());
        assert!(round_half_up(f64::INFINITY, 0).is_err());
        assert!(round_sig_half_up(1.0, 0).is_err());
    }
}
