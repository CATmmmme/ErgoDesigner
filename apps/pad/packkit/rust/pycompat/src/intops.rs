//! 정수·실수 나눗셈·나머지, 글자 → 수 변환. 파이썬은 바닥 기준이고(`-7 // 2 == -4`) 0 으로 나누면 예외다.
//!
//! Rust 의 `/`·`%` 는 0 쪽 절삭이고, 실수는 조용히 `inf`·`NaN` 이 된다.

use crate::error::{PyError, PyResult};
use crate::spec::decimal_value;
use crate::strrepr::repr_str;

fn zero_division() -> PyError {
    PyError::zero_division("division by zero")
}

/// `a / b` (실수 참나눗셈). `b == 0` 은 `ZeroDivisionError`.
pub fn truediv_f64(a: f64, b: f64) -> PyResult<f64> {
    if b == 0.0 { Err(zero_division()) } else { Ok(a / b) }
}

/// CPython `_float_div_mod`: (바닥 몫, 나머지). 나머지는 나누는 수와 같은 부호.
fn float_div_mod(vx: f64, wx: f64) -> (f64, f64) {
    let mut modulus = vx % wx; // fmod
    let mut div = (vx - modulus) / wx;
    if modulus != 0.0 {
        if (wx < 0.0) != (modulus < 0.0) {
            modulus += wx;
            div -= 1.0;
        }
    } else {
        modulus = 0.0f64.copysign(wx);
    }
    let floordiv = if div != 0.0 {
        let mut f = div.floor();
        if div - f > 0.5 {
            f += 1.0;
        }
        f
    } else {
        0.0f64.copysign(vx / wx)
    };
    (floordiv, modulus)
}

/// `a // b` (실수).
pub fn floordiv_f64(a: f64, b: f64) -> PyResult<f64> {
    if b == 0.0 {
        return Err(zero_division());
    }
    Ok(float_div_mod(a, b).0)
}

/// `a % b` (실수) — 결과는 `b` 와 같은 부호.
pub fn mod_f64(a: f64, b: f64) -> PyResult<f64> {
    if b == 0.0 {
        return Err(zero_division());
    }
    let mut m = a % b;
    if m != 0.0 {
        if (b < 0.0) != (m < 0.0) {
            m += b;
        }
    } else {
        m = 0.0f64.copysign(b);
    }
    Ok(m)
}

/// `divmod(a, b)` (실수).
pub fn divmod_f64(a: f64, b: f64) -> PyResult<(f64, f64)> {
    if b == 0.0 {
        return Err(zero_division());
    }
    Ok(float_div_mod(a, b))
}

/// `a // b` (정수, 바닥). `i64::MIN // -1` 은 `Unsupported`.
pub fn floordiv_i64(a: i64, b: i64) -> PyResult<i64> {
    if b == 0 {
        return Err(zero_division());
    }
    let q = a
        .checked_div(b)
        .ok_or_else(|| PyError::unsupported("정수 몫이 i64 범위를 넘는다"))?;
    Ok(if a % b != 0 && ((a < 0) != (b < 0)) { q - 1 } else { q })
}

/// `a % b` (정수) — 결과는 `b` 와 같은 부호.
pub fn mod_i64(a: i64, b: i64) -> PyResult<i64> {
    if b == 0 {
        return Err(zero_division());
    }
    let r = a.checked_rem(b).unwrap_or(0); // i64::MIN % -1 == 0
    Ok(if r != 0 && ((r < 0) != (b < 0)) { r + b } else { r })
}

/// `divmod(a, b)` (정수).
pub fn divmod_i64(a: i64, b: i64) -> PyResult<(i64, i64)> {
    Ok((floordiv_i64(a, b)?, mod_i64(a, b)?))
}

/// `int(s)`·`float(s)` 가 앞뒤에서 떼는 공백. ASCII 는 C 의 `isspace`(탭·줄바꿈·수직탭·쪽바꿈·복귀·띄어쓰기)뿐이고
/// 0x1C~0x1F 는 `str.strip()` 은 떼지만 숫자 변환은 거절한다(3.14.4 실측). ASCII 밖은 유니코드 공백.
pub(crate) fn is_numeric_space(c: char) -> bool {
    if c.is_ascii() {
        matches!(c, '\t' | '\n' | '\x0b' | '\x0c' | '\r' | ' ')
    } else {
        c.is_whitespace()
    }
}

/// 숫자 열 안의 밑줄(PEP 515)을 검사하고 지운다 — 밑줄은 숫자 사이에 하나씩만. 유니코드 십진 숫자는 ASCII 로 바꾼다.
fn clean_digits(s: &str) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    let mut prev_digit = false;
    let mut prev_underscore = false;
    for c in s.chars() {
        if c == '_' {
            if !prev_digit {
                return None;
            }
            prev_underscore = true;
            prev_digit = false;
            continue;
        }
        if let Some(d) = decimal_value(c) {
            out.push(char::from(b'0' + d as u8));
            prev_digit = true;
            prev_underscore = false;
        } else {
            if prev_underscore {
                return None;
            }
            out.push(c);
            prev_digit = false;
        }
    }
    if prev_underscore {
        return None;
    }
    Some(out)
}

/// `int(s)` (10진) — 앞뒤 공백·부호·숫자 사이 밑줄·유니코드 십진 숫자를 받는다. `i64` 를 넘으면 `Unsupported`.
pub fn int_from_str(s: &str) -> PyResult<i64> {
    let bad = || PyError::value(format!("invalid literal for int() with base 10: {}", repr_str(s)));
    let t = s.trim_matches(is_numeric_space);
    let (neg, body) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let digits = clean_digits(body).ok_or_else(bad)?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    let text = if neg { format!("-{digits}") } else { digits };
    text.parse::<i64>()
        .map_err(|_| PyError::unsupported("정수가 i64 범위를 넘는다(파이썬은 큰 정수로 읽는다)"))
}

/// `float(s)` — 앞뒤 공백·`inf`·`infinity`·`nan`(대소문자 무시)·숫자 사이 밑줄·유니코드 십진 숫자를 받는다.
pub fn float_from_str(s: &str) -> PyResult<f64> {
    let bad = || PyError::value(format!("could not convert string to float: {}", repr_str(s)));
    let t = s.trim_matches(is_numeric_space);
    let cleaned = clean_digits(t).ok_or_else(bad)?;
    if cleaned.is_empty() || !cleaned.is_ascii() {
        return Err(bad());
    }
    // Rust 파서와 파이썬의 문법이 갈리는 곳: `inf`/`nan` 앞의 부호 뒤 글자, 숫자 앞 `.`·`e` 만 있는 꼴은 같이 거절된다.
    cleaned.parse::<f64>().map_err(|_| bad())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floor_semantics() {
        assert_eq!(floordiv_i64(-7, 2).unwrap(), -4);
        assert_eq!(mod_i64(-7, 2).unwrap(), 1);
        assert_eq!(mod_i64(7, -2).unwrap(), -1);
        assert_eq!(divmod_i64(-7, 2).unwrap(), (-4, 1));
        assert_eq!(floordiv_f64(-7.0, 2.0).unwrap(), -4.0);
        assert_eq!(mod_f64(-7.5, 2.0).unwrap(), 0.5);
        assert!(mod_f64(-0.0, 1.0).unwrap().is_sign_positive());
        assert!(mod_f64(0.0, -1.0).unwrap().is_sign_negative());
        assert_eq!(floordiv_i64(1, 0).unwrap_err().class_name(), "ZeroDivisionError");
        assert_eq!(floordiv_i64(i64::MIN, -1).unwrap_err().class_name(), "Unsupported");
        assert_eq!(mod_i64(i64::MIN, -1).unwrap(), 0);
        assert!(floordiv_f64(f64::INFINITY, 1.0).unwrap().is_nan());
    }

    #[test]
    fn string_conversions() {
        assert_eq!(int_from_str(" -1_000 ").unwrap(), -1000);
        assert_eq!(int_from_str("007").unwrap(), 7);
        assert!(int_from_str("1__0").is_err());
        assert!(int_from_str("_1").is_err());
        assert!(int_from_str("").is_err());
        assert!(int_from_str("1.0").is_err());
        assert_eq!(float_from_str(" 1_0.5e1_0 ").unwrap(), 10.5e10);
        assert_eq!(float_from_str("-Infinity").unwrap(), f64::NEG_INFINITY);
        assert!(float_from_str("nan").unwrap().is_nan());
        assert!(float_from_str("1e").is_err());
        assert!(float_from_str("0x10").is_err());
        assert_eq!(float_from_str("١٢.٥").unwrap(), 12.5);
    }
}
