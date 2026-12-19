//! 파이썬 원본 `numfmt` 의 순수 숫자 서식 — 화면·사유 문구에 공통으로 쓰는 `fmt_num` 등.
//! 쪽 표기(`page_label`·`source_label`)는 글자 이어붙이기라 여기 두지 않는다.

use crate::error::{PyError, PyResult};
use crate::floatfmt::{Code, double_to_string, repr_float};
use crate::spec;

/// 쉬운 말: 화면에 `NaN`·`inf` 를 그대로 내지 않는다.
pub const NAN_TEXT: &str = "값 없음";
pub const INF_TEXT: &str = "무한대";

const FIXED_LO: f64 = 1e-4;
const FIXED_HI: f64 = 1e6;
const MAX_SIG: i64 = 100_000;

/// `num_text(v)` = `repr(float(v)).removesuffix(".0")` — 입력칸에 넣을 왕복 가능한 글자(35.0 → "35").
pub fn num_text(v: f64) -> String {
    let s = repr_float(v);
    s.strip_suffix(".0").map_or(s.clone(), str::to_string)
}

fn superscript(exp: i32) -> String {
    exp.to_string()
        .chars()
        .map(|c| match c {
            '-' => '⁻',
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            '9' => '⁹',
            other => other,
        })
        .collect()
}

fn trim_fraction_zeros(s: &str) -> &str {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.')
    } else {
        s
    }
}

/// `fmt_num(x, sig)` — `abs(x)` 가 1e-4 이상 1e6 미만이면 지수 없이(정수값은 정수 그대로, 아니면 유효숫자 `sig` 자리 고정소수),
/// 그 밖은 `a.bc×10ⁿ`. NaN·무한대·0 도 다룬다.
pub fn fmt_num(x: f64, sig: i64) -> PyResult<String> {
    if x.is_nan() {
        return Ok(NAN_TEXT.to_string());
    }
    if x.is_infinite() {
        return Ok(if x < 0.0 {
            format!("-{INF_TEXT}")
        } else {
            INF_TEXT.to_string()
        });
    }
    if x == 0.0 {
        return Ok("0".to_string());
    }
    if sig > MAX_SIG {
        return Err(PyError::unsupported("sig 가 너무 크다"));
    }
    let sign = if x < 0.0 { "-" } else { "" };
    let ax = x.abs();
    let sci_precision = (sig - 1).max(0) as usize;
    let sci = double_to_string(ax, Code::E, sci_precision, false, false, false);
    let (mantissa, exp_s) = sci.split_once('e').expect("e 서식은 e 를 낸다");
    let exp: i32 = exp_s.parse().expect("지수는 정수");
    if (FIXED_LO..FIXED_HI).contains(&ax) {
        if ax == ax.trunc() {
            return Ok(format!("{sign}{}", double_to_string(ax, Code::F, 0, false, false, false)));
        }
        let decimals = (sig - 1 - i64::from(exp)).max(0) as usize;
        let fixed = double_to_string(ax, Code::F, decimals, false, false, false);
        return Ok(format!("{sign}{}", trim_fraction_zeros(&fixed)));
    }
    Ok(format!("{sign}{}×10{}", trim_fraction_zeros(mantissa), superscript(exp)))
}

/// `fmt_grouped(x, sig)` — `fmt_num` 과 같은 규칙에 정수부 천 단위 쉼표를 더한 표 칸용 서식.
pub fn fmt_grouped(x: f64, sig: i64) -> PyResult<String> {
    let s = fmt_num(x, sig)?;
    if s.contains('×') || !s.chars().any(|c| c.is_ascii_digit()) {
        return Ok(s);
    }
    let (head, dot, tail) = match s.split_once('.') {
        Some((h, t)) => (h, ".", t),
        None => (s.as_str(), "", ""),
    };
    let sign = if head.starts_with('-') { "-" } else { "" };
    let digits = head.trim_start_matches('-');
    let value = crate::intops::int_from_str(digits)?;
    Ok(format!("{sign}{}{dot}{tail}", spec::format_int(value, ",")?))
}

/// `fmt_dec(x, decimals, min_sig)` — 소수 `decimals` 자리 고정 대신 같은 정밀도의 유효숫자로 `fmt_num`.
/// 내부의 `floor(log10(|x|))` 는 시스템 libm 값을 쓴다(wasm32 에서는 정확히 10 의 거듭제곱 근처에서 한 자리 다를 수 있다).
pub fn fmt_dec(x: f64, decimals: i64, min_sig: i64) -> PyResult<String> {
    if x == 0.0 || !x.is_finite() {
        return fmt_num(x, 4);
    }
    let int_digits = x.abs().log10().floor() as i64 + 1;
    fmt_num(x, min_sig.max(int_digits + decimals.max(0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fmt_num_examples() {
        assert_eq!(fmt_num(25000.0, 4).unwrap(), "25000");
        assert_eq!(fmt_num(1234.5678, 4).unwrap(), "1235");
        assert_eq!(fmt_num(20.2, 4).unwrap(), "20.2");
        assert_eq!(fmt_num(1234567.0, 4).unwrap(), "1.235×10⁶");
        assert_eq!(fmt_num(0.00001234, 3).unwrap(), "1.23×10⁻⁵");
        assert_eq!(fmt_num(-0.0, 4).unwrap(), "0");
        assert_eq!(fmt_num(f64::NAN, 4).unwrap(), "값 없음");
        assert_eq!(fmt_num(f64::NEG_INFINITY, 4).unwrap(), "-무한대");
        assert_eq!(fmt_num(999_990_000.0, 3).unwrap(), "1×10⁹");
    }

    #[test]
    fn grouped_and_dec() {
        assert_eq!(fmt_grouped(123456.7, 4).unwrap(), "123,457");
        assert_eq!(fmt_grouped(1234567.0, 4).unwrap(), "1.235×10⁶");
        assert_eq!(fmt_grouped(0.5, 4).unwrap(), "0.5");
        assert_eq!(fmt_dec(0.004, 2, 3).unwrap(), "0.004");
        assert_eq!(num_text(35.0), "35");
        assert_eq!(num_text(0.5), "0.5");
        assert_eq!(num_text(1e16), "1e+16");
    }
}
