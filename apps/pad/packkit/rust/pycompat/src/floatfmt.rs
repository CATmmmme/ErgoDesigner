//! 부동소수 → 글자. CPython `PyOS_double_to_string`(`repr`·`e`·`f`·`g`)과 같은 결과를 낸다.
//!
//! - `repr`/`str`: 최단 왕복 자릿수(표준 라이브러리의 `{:e}` 가 같은 최단·최근접 규칙)를 파이썬 배치로 바꾼다.
//! - `e`·`f`·`g`: 이진값의 정확한 십진 전개를 짝수 쪽 동점 처리로 자른다(`exact` 모듈).

use crate::exact::{Exact, Tie};

/// 변환 코드(소문자 기준, 대문자는 `upper` 로).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Code {
    E,
    F,
    G,
    /// 최단 왕복(`repr`).
    R,
}

/// `PyOS_double_to_string` 에 해당한다. `precision` 은 `R` 에서 쓰지 않는다.
/// 음수(−0.0 포함)는 `-` 로 시작하고 NaN 은 부호를 쓰지 않는다.
pub(crate) fn double_to_string(x: f64, code: Code, precision: usize, alt: bool, add_dot_0: bool, upper: bool) -> String {
    if x.is_nan() {
        return if upper { "NAN" } else { "nan" }.to_string();
    }
    let mut out = String::new();
    if x.is_sign_negative() {
        out.push('-');
    }
    if x.is_infinite() {
        out.push_str(if upper { "INF" } else { "inf" });
        return out;
    }
    let ax = x.abs();
    match code {
        Code::F => out.push_str(&fixed(&Exact::from_f64(ax), precision, alt)),
        Code::E => {
            let (d, e) = round_sig(&Exact::from_f64(ax), precision + 1);
            let (mant, exp) = layout(&d, e + 1, true, d.len() as i32, alt, false);
            push_with_exp(&mut out, &mant, exp, upper);
        }
        Code::G => {
            let p = precision.max(1);
            let (mut d, e) = round_sig(&Exact::from_f64(ax), p);
            let zero = ax == 0.0;
            if !alt {
                strip_trailing_zeros(&mut d);
            }
            if zero {
                // dtoa 는 0 을 "0", decpt=1 로 낸다
                d.truncate(1);
            }
            let use_exp = e < -4 || e >= p as i32 - i32::from(add_dot_0);
            let vend = if alt { p as i32 } else { d.len() as i32 };
            let (mant, exp) = layout(&d, e + 1, use_exp, vend, alt, add_dot_0);
            push_with_exp(&mut out, &mant, exp, upper);
        }
        Code::R => {
            let (d, e) = shortest(ax);
            let use_exp = !(-4..16).contains(&e);
            let (mant, exp) = layout(&d, e + 1, use_exp, d.len() as i32, alt, add_dot_0);
            push_with_exp(&mut out, &mant, exp, upper);
        }
    }
    out
}

/// `repr(float)` 과 같은 글자.
pub fn repr_float(x: f64) -> String {
    double_to_string(x, Code::R, 0, false, true, false)
}

fn push_with_exp(out: &mut String, mant: &str, exp: Option<i32>, upper: bool) {
    out.push_str(mant);
    if let Some(e) = exp {
        out.push(if upper { 'E' } else { 'e' });
        out.push(if e < 0 { '-' } else { '+' });
        let a = e.unsigned_abs();
        if a < 10 {
            out.push('0');
        }
        out.push_str(&a.to_string());
    }
}

fn strip_trailing_zeros(d: &mut Vec<u8>) {
    while d.len() > 1 && d.last() == Some(&0) {
        d.pop();
    }
}

/// `p`(≥1)개 유효숫자로 짝수 쪽 반올림한 자릿수(길이 정확히 `p`)와 과학적 표기 지수. 0 은 `[0; p]`, 0.
pub(crate) fn round_sig(x: &Exact, p: usize) -> (Vec<u8>, i32) {
    if x.is_zero() {
        return (vec![0; p], 0);
    }
    let mut e = x.sci_exp();
    let mut n = x.round_at(e - (p as i32 - 1), Tie::Even);
    if n.len() > p {
        // 9.99 → 10.0 처럼 한 자리 올라갔다
        e += 1;
        n.truncate(p);
    }
    (n, e)
}

/// 소수점 아래 `prec` 자리 고정소수.
fn fixed(x: &Exact, prec: usize, alt: bool) -> String {
    let mut n = x.round_at(-(prec as i32), Tie::Even);
    if n.len() < prec + 1 {
        let mut padded = vec![0u8; prec + 1 - n.len()];
        padded.extend(n);
        n = padded;
    }
    let split = n.len() - prec;
    let mut s: String = n[..split].iter().map(|&d| char::from(b'0' + d)).collect();
    if prec > 0 || alt {
        s.push('.');
    }
    s.extend(n[split..].iter().map(|&d| char::from(b'0' + d)));
    s
}

/// 최단 왕복 자릿수(끝 0 없음, 0 은 `[0]`)와 과학적 표기 지수.
fn shortest(ax: f64) -> (Vec<u8>, i32) {
    if ax == 0.0 {
        return (vec![0], 0);
    }
    let s = format!("{ax:e}");
    let (mant, exp) = s.split_once('e').expect("LowerExp 는 e 를 낸다");
    let digits: Vec<u8> = mant.bytes().filter(|b| b.is_ascii_digit()).map(|b| b - b'0').collect();
    let exp: i32 = exp.parse().expect("지수는 정수");
    match even_tie(ax, &digits) {
        Some(better) => better,
        None => (digits, exp),
    }
}

/// 최단 자릿수 후보가 둘 다 정확히 같은 거리(참값이 `n+1` 자리에서 끝의 5)일 때 파이썬(`dtoa` 모드 0)은 짝수 쪽을 고른다.
/// Rust 표준 라이브러리는 올림 쪽을 낼 수 있어(예: `149521.734619140625` → `…063`, 파이썬은 `…062`) 여기서 바로잡는다.
fn even_tie(ax: f64, digits: &[u8]) -> Option<(Vec<u8>, i32)> {
    let exact = Exact::from_f64(ax);
    let n = digits.len();
    if exact.digits.len() != n + 1 || exact.digits[n] != 5 {
        return None;
    }
    let even = exact.round_at(exact.exp + 1, Tie::Even);
    let text: String = even.iter().map(|&d| char::from(b'0' + d)).collect();
    let pos = exact.exp + 1;
    if format!("{text}e{pos}").parse::<f64>().ok() != Some(ax) {
        return None; // 짝수 쪽이 왕복하지 않으면(2 의 거듭제곱 경계) 표준 라이브러리 값이 맞다
    }
    let e = pos + even.len() as i32 - 1;
    let mut d = even;
    while d.last() == Some(&0) && d.len() > 1 {
        d.pop();
    }
    Some((d, e))
}

/// CPython `format_float_short` 의 자리 배치. `decpt` 는 소수점 앞 자릿수(= E+1), `vend` 는 채워야 할 자릿수 끝.
/// 돌려주는 것: (가수 글자, 지수 — 지수 표기일 때만).
fn layout(d: &[u8], decpt: i32, use_exp: bool, vend: i32, alt: bool, add_dot_0: bool) -> (String, Option<i32>) {
    let (decpt, exp) = if use_exp { (1, Some(decpt - 1)) } else { (decpt, None) };
    let vend = if !use_exp && add_dot_0 {
        vend.max(decpt + 1)
    } else {
        vend.max(decpt)
    };
    let digit = |i: i32| -> char {
        if i < 0 || i as usize >= d.len() {
            '0'
        } else {
            char::from(b'0' + d[i as usize])
        }
    };
    let mut s = String::new();
    if decpt <= 0 {
        s.push('0');
    } else {
        for i in 0..decpt {
            s.push(digit(i));
        }
    }
    if vend > decpt || alt {
        s.push('.');
    }
    for i in decpt..vend {
        s.push(digit(i));
    }
    (s, exp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repr_matches_python_layout() {
        for (x, want) in [
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (1.0, "1.0"),
            (0.1, "0.1"),
            (1e15, "1000000000000000.0"),
            (1e16, "1e+16"),
            (1.2345678901234568e17, "1.2345678901234568e+17"),
            (1e-4, "0.0001"),
            (1e-5, "1e-05"),
            (5e-324, "5e-324"),
            (1.7976931348623157e308, "1.7976931348623157e+308"),
            (f64::INFINITY, "inf"),
            (f64::NEG_INFINITY, "-inf"),
            (f64::NAN, "nan"),
        ] {
            assert_eq!(repr_float(x), want, "{x:e}");
        }
    }

    #[test]
    fn fixed_exp_general() {
        let f = |x, c, p, alt| double_to_string(x, c, p, alt, false, false);
        assert_eq!(f(2.5, Code::F, 0, false), "2");
        assert_eq!(f(0.5, Code::F, 0, false), "0");
        assert_eq!(f(3.5, Code::F, 0, false), "4");
        assert_eq!(f(1234567.0, Code::F, 0, true), "1234567.");
        assert_eq!(f(1234567.891, Code::E, 6, false), "1.234568e+06");
        assert_eq!(f(0.0, Code::E, 2, false), "0.00e+00");
        assert_eq!(f(1234567.891, Code::G, 6, false), "1.23457e+06");
        assert_eq!(f(100000.0, Code::G, 6, false), "100000");
        assert_eq!(f(1e-5, Code::G, 6, false), "1e-05");
        assert_eq!(f(0.0, Code::G, 6, true), "0.00000");
        assert_eq!(f(1.0, Code::G, 6, true), "1.00000");
        assert_eq!(double_to_string(123.0, Code::G, 5, false, true, false), "123.0");
        assert_eq!(double_to_string(12345.0, Code::G, 5, false, true, false), "1.2345e+04");
        assert_eq!(double_to_string(1.5, Code::E, 3, false, false, true), "1.500E+00");
    }
}
