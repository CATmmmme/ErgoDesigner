// 이식 코드 고지: CPython Python/formatter_unicode.c 이식 — PSF License Version 2, Copyright (c) 2001 Python Software Foundation; All Rights Reserved.
// 전문·바꾼 점은 패드 THIRD_PARTY_NOTICES.txt [4] 6번.
//! `format(값, 서식)`·f-string `{값:서식}` — CPython 3.14 의 서식 지정 미니 언어(`Python/formatter_unicode.c`)를
//! 같은 순서로 옮긴 것이다: `[[채움]정렬][부호][z][#][0][폭][천단위][.정밀도[천단위]][형식]`.
//!
//! 실수·정수·문자열을 다룬다. 로캘 서식 `n` 은 C 로캘로 본다(`g`·`d` 와 같고 구분자 없음).
//! 오류 종류(`ValueError`)와 거절 여부가 파이썬과 같다 — 메시지는 주요 문구만 같다.

use crate::error::{PyError, PyResult};
use crate::floatfmt::{Code, double_to_string};
use crate::unitables::DECIMAL_DIGIT_STARTS;

/// 천 단위 구분 방식.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sep {
    None,
    Comma,
    Underscore,
    /// 2·8·16진수의 `_` — 네 자리마다.
    UnderFour,
}

impl Sep {
    fn ch(self) -> char {
        match self {
            Sep::Comma => ',',
            _ => '_',
        }
    }
}

#[derive(Debug, Clone)]
struct Spec {
    fill: char,
    align: char,
    alternate: bool,
    no_neg_0: bool,
    sign: Option<char>,
    width: Option<usize>,
    thousands: Sep,
    frac_sep: Sep,
    precision: Option<usize>,
    /// 형식 문자. 없으면 `None`.
    ty: Option<char>,
}

/// 서식 한 자릿수 글자의 값(파이썬 `Py_UNICODE_TODECIMAL` — 모든 십진 숫자 글자).
pub(crate) fn decimal_value(c: char) -> Option<u32> {
    let cp = c as u32;
    if c.is_ascii_digit() {
        return Some(cp - '0' as u32);
    }
    let i = DECIMAL_DIGIT_STARTS.partition_point(|&s| s <= cp);
    if i == 0 {
        return None;
    }
    let start = DECIMAL_DIGIT_STARTS[i - 1];
    (cp < start + 10).then(|| cp - start)
}

fn get_integer(chars: &[char], pos: &mut usize) -> PyResult<Option<usize>> {
    let mut value: usize = 0;
    let mut any = false;
    while let Some(&c) = chars.get(*pos) {
        let Some(d) = decimal_value(c) else { break };
        any = true;
        value = value
            .checked_mul(10)
            .and_then(|v| v.checked_add(d as usize))
            .filter(|&v| v <= isize::MAX as usize)
            .ok_or_else(|| PyError::value("Too many decimal digits in format string"))?;
        *pos += 1;
    }
    Ok(any.then_some(value))
}

fn invalid_both() -> PyError {
    PyError::value("Cannot specify both ',' and '_'.")
}

fn type_name(kind: ObjKind) -> &'static str {
    match kind {
        ObjKind::Float => "float",
        ObjKind::Int => "int",
        ObjKind::Str => "str",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ObjKind {
    Float,
    Int,
    Str,
}

fn parse(spec: &str, kind: ObjKind, default_type: Option<char>, default_align: char) -> PyResult<Spec> {
    let chars: Vec<char> = spec.chars().collect();
    let end = chars.len();
    let mut pos = 0usize;
    let is_align = |c: char| matches!(c, '<' | '>' | '=' | '^');
    let mut sp = Spec {
        fill: ' ',
        align: default_align,
        alternate: false,
        no_neg_0: false,
        sign: None,
        width: None,
        thousands: Sep::None,
        frac_sep: Sep::None,
        precision: None,
        ty: default_type,
    };
    let (mut align_specified, mut fill_specified) = (false, false);
    if end >= 2 && is_align(chars[1]) {
        sp.align = chars[1];
        sp.fill = chars[0];
        fill_specified = true;
        align_specified = true;
        pos = 2;
    } else if end >= 1 && is_align(chars[0]) {
        sp.align = chars[0];
        align_specified = true;
        pos = 1;
    }
    if let Some(&c) = chars.get(pos)
        && matches!(c, '+' | '-' | ' ')
    {
        sp.sign = Some(c);
        pos += 1;
    }
    if chars.get(pos) == Some(&'z') {
        sp.no_neg_0 = true;
        pos += 1;
    }
    if chars.get(pos) == Some(&'#') {
        sp.alternate = true;
        pos += 1;
    }
    if !fill_specified && chars.get(pos) == Some(&'0') {
        sp.fill = '0';
        if !align_specified && default_align == '>' {
            sp.align = '=';
        }
        pos += 1;
    }
    sp.width = get_integer(&chars, &mut pos)?;
    // 천 단위 구분(폭 뒤)
    if chars.get(pos) == Some(&',') {
        sp.thousands = Sep::Comma;
        pos += 1;
    }
    if chars.get(pos) == Some(&'_') {
        if sp.thousands != Sep::None {
            return Err(invalid_both());
        }
        sp.thousands = Sep::Underscore;
        pos += 1;
    }
    if chars.get(pos) == Some(&',') && sp.thousands == Sep::Underscore {
        return Err(invalid_both());
    }
    if chars.get(pos) == Some(&'.') {
        pos += 1;
        // `.` 뒤에 숫자가 없어도 소수부 구분 기호가 바로 오면 받는다(`'.,'` → 정밀도 없음, 3.14.4 실측)
        sp.precision = get_integer(&chars, &mut pos)?;
        if chars.get(pos) == Some(&',') {
            sp.frac_sep = Sep::Comma;
            pos += 1;
        }
        if chars.get(pos) == Some(&'_') {
            if sp.frac_sep != Sep::None {
                return Err(invalid_both());
            }
            sp.frac_sep = Sep::Underscore;
            pos += 1;
        }
        if chars.get(pos) == Some(&',') && sp.frac_sep == Sep::Underscore {
            return Err(invalid_both());
        }
        if sp.precision.is_none() && sp.frac_sep == Sep::None {
            return Err(PyError::value("Format specifier missing precision"));
        }
    }
    if end - pos > 1 {
        return Err(PyError::value(format!(
            "Invalid format specifier '{spec}' for object of type '{}'",
            type_name(kind)
        )));
    }
    if end - pos == 1 {
        sp.ty = Some(chars[pos]);
    }
    if sp.thousands != Sep::None {
        match sp.ty {
            Some('d' | 'e' | 'f' | 'g' | 'E' | 'G' | '%' | 'F') | None => {}
            Some('b' | 'o' | 'x' | 'X') if sp.thousands == Sep::Underscore => sp.thousands = Sep::UnderFour,
            Some(t) => {
                return Err(PyError::value(format!("Cannot specify '{}' with '{t}'.", sp.thousands.ch())));
            }
        }
    }
    if sp.frac_sep != Sep::None {
        // 소수부 구분 기호는 숫자 서식 글자 전부와 문자열 `s` 에서 받는다(정수·문자열에서는 무시). `n`·모르는 글자만 거절 — 3.14.4 실측.
        match sp.ty {
            Some('e' | 'f' | 'g' | 'E' | 'G' | '%' | 'F' | 's' | 'b' | 'c' | 'd' | 'o' | 'x' | 'X') | None => {}
            Some(t) => {
                return Err(PyError::value(format!("Cannot specify '{}' with '{t}'.", sp.frac_sep.ch())));
            }
        }
    }
    Ok(sp)
}

fn unknown_type(t: char, kind: ObjKind) -> PyError {
    let code = if (' '..='~').contains(&t) {
        format!("'{t}'")
    } else {
        format!("'\\x{:x}'", t as u32)
    };
    PyError::value(format!("Unknown format code {code} for object of type '{}'", type_name(kind)))
}

/// `_PyUnicode_InsertThousandsGrouping`: 숫자 `digits` 를 `min_width` 이상이 되게 0 으로 채우며 구분 기호를 넣는다.
fn insert_grouping(digits: &str, sep: Sep, mut min_width: i64) -> String {
    let d: Vec<char> = digits.chars().collect();
    let mut remaining = d.len() as i64;
    let group = match sep {
        Sep::None => 0,
        Sep::UnderFour => 4,
        _ => 3,
    };
    let mut chunks: Vec<String> = Vec::new(); // 오른쪽부터
    let mut broke = false;
    if group > 0 {
        loop {
            let l = group.min((remaining.max(min_width)).max(1));
            let n_zeros = (l - remaining).max(0);
            let n_chars = remaining.min(l).max(0);
            let mut chunk = "0".repeat(n_zeros as usize);
            chunk.extend(&d[(remaining - n_chars) as usize..remaining as usize]);
            chunks.push(chunk);
            remaining -= n_chars;
            min_width -= l;
            if remaining <= 0 && min_width <= 0 {
                broke = true;
                break;
            }
            min_width -= 1;
        }
    }
    if !broke {
        let l = remaining.max(min_width).max(1);
        let n_zeros = (l - remaining).max(0);
        let n_chars = remaining.min(l).max(0);
        let mut chunk = "0".repeat(n_zeros as usize);
        chunk.extend(&d[(remaining - n_chars) as usize..remaining as usize]);
        chunks.push(chunk);
    }
    chunks.reverse();
    chunks.join(&sep.ch().to_string())
}

fn group_fraction(frac: &str, sep: Sep) -> String {
    if sep == Sep::None {
        return frac.to_string();
    }
    let mut out = String::with_capacity(frac.len() + frac.len() / 3);
    for (i, c) in frac.chars().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(sep.ch());
        }
        out.push(c);
    }
    out
}

/// 숫자 한 개의 자리 배치(`calc_number_widths` + `fill_number`).
/// `remainder` 는 소수점(있으면) 뒤의 모든 글자(소수부·지수·%·`inf` 등)다.
fn layout_number(sp: &Spec, sign: &str, prefix: &str, digits: &str, has_decimal: bool, remainder: &str) -> String {
    let n_sign = sign.chars().count() as i64;
    let n_prefix = prefix.chars().count() as i64;
    let n_decimal = i64::from(has_decimal);
    let n_remainder = remainder.chars().count() as i64;
    let non_digit = n_sign + n_prefix + n_decimal + n_remainder;
    let width = sp.width.map_or(-1, |w| w as i64);
    let min_width = if sp.fill == '0' && sp.align == '=' {
        width - non_digit
    } else {
        0
    };
    let grouped = if digits.is_empty() {
        String::new()
    } else {
        insert_grouping(digits, sp.thousands, min_width)
    };
    let n_padding = width - (non_digit + grouped.chars().count() as i64);
    let (mut l, mut s, mut r) = (0i64, 0i64, 0i64);
    if n_padding > 0 {
        match sp.align {
            '<' => r = n_padding,
            '^' => {
                l = n_padding / 2;
                r = n_padding - l;
            }
            '=' => s = n_padding,
            _ => l = n_padding,
        }
    }
    let mut out = String::new();
    let fill = |out: &mut String, n: i64| out.extend(core::iter::repeat_n(sp.fill, n as usize));
    fill(&mut out, l);
    out.push_str(sign);
    out.push_str(prefix);
    fill(&mut out, s);
    out.push_str(&grouped);
    if has_decimal {
        out.push('.');
    }
    out.push_str(remainder);
    fill(&mut out, r);
    out
}

fn sign_text(sp: &Spec, negative: bool) -> &'static str {
    if negative {
        "-"
    } else {
        match sp.sign {
            Some('+') => "+",
            Some(' ') => " ",
            _ => "",
        }
    }
}

const MAX_DIGITS: usize = 10_000_000;

fn render_float(x: f64, sp: &Spec) -> PyResult<String> {
    let mut x = x;
    let mut add_dot_0 = false;
    let mut pct = false;
    let upper = matches!(sp.ty, Some('E' | 'F' | 'G'));
    let mut code = match sp.ty {
        None => {
            add_dot_0 = true;
            Code::R
        }
        Some('e' | 'E') => Code::E,
        Some('f' | 'F' | '%') => Code::F,
        Some('g' | 'G' | 'n') => Code::G,
        Some(t) => return Err(unknown_type(t, ObjKind::Float)),
    };
    if sp.ty == Some('%') {
        x *= 100.0;
        pct = true;
    }
    let precision = match sp.precision {
        Some(p) => {
            if code == Code::R {
                code = Code::G;
            }
            if p > MAX_DIGITS {
                return Err(PyError::value("precision too big"));
            }
            p
        }
        None => 6,
    };
    let mut buf = double_to_string(x, code, precision, sp.alternate, add_dot_0, upper);
    if sp.no_neg_0 && buf.starts_with('-') {
        let mant = buf.split(['e', 'E']).next().unwrap_or("");
        if mant.chars().filter(char::is_ascii_digit).all(|c| c == '0') && mant.chars().any(|c| c.is_ascii_digit()) {
            buf.remove(0);
        }
    }
    if pct {
        buf.push('%');
    }
    let (sign_ch, body) = match buf.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => (sign_text(sp, false), buf.as_str()),
    };
    // parse_number: 앞 숫자 열, 소수점, 나머지
    let int_end = body.find(|c: char| !c.is_ascii_digit()).unwrap_or(body.len());
    let digits = &body[..int_end];
    let after = &body[int_end..];
    let (has_decimal, remainder) = match after.strip_prefix('.') {
        Some(r) => (true, r),
        None => (false, after),
    };
    let remainder = if has_decimal && sp.frac_sep != Sep::None {
        let k = remainder.find(|c: char| !c.is_ascii_digit()).unwrap_or(remainder.len());
        format!("{}{}", group_fraction(&remainder[..k], sp.frac_sep), &remainder[k..])
    } else {
        remainder.to_string()
    };
    Ok(layout_number(sp, sign_ch, "", digits, has_decimal, &remainder))
}

/// `format(x, spec)` (실수).
pub fn format_float(x: f64, spec: &str) -> PyResult<String> {
    if spec.is_empty() {
        return Ok(crate::floatfmt::repr_float(x));
    }
    let sp = parse(spec, ObjKind::Float, None, '>')?;
    render_float(x, &sp)
}

/// `format(i, spec)` (정수).
pub fn format_int(v: i64, spec: &str) -> PyResult<String> {
    if spec.is_empty() {
        return Ok(v.to_string());
    }
    let sp = parse(spec, ObjKind::Int, Some('d'), '>')?;
    let ty = sp.ty.unwrap_or('d');
    match ty {
        'b' | 'c' | 'd' | 'o' | 'x' | 'X' | 'n' => {}
        'e' | 'E' | 'f' | 'F' | 'g' | 'G' | '%' => return render_float(v as f64, &sp),
        t => return Err(unknown_type(t, ObjKind::Int)),
    }
    if sp.precision.is_some() {
        return Err(PyError::value("Precision not allowed in integer format specifier"));
    }
    if sp.no_neg_0 {
        return Err(PyError::value(
            "Negative zero coercion (z) not allowed in integer format specifier",
        ));
    }
    if ty == 'c' {
        if sp.sign.is_some() {
            return Err(PyError::value("Sign not allowed with integer format specifier 'c'"));
        }
        if sp.alternate {
            return Err(PyError::value(
                "Alternate form (#) not allowed with integer format specifier 'c'",
            ));
        }
        let ch = u32::try_from(v).ok().filter(|&c| c < 0x11_0000);
        let Some(cp) = ch else {
            return Err(PyError::overflow("%c arg not in range(0x110000)"));
        };
        let c = char::from_u32(cp).ok_or_else(|| PyError::unsupported("서로게이트 글자는 Rust char 로 만들 수 없다"))?;
        return Ok(layout_number(&sp, "", "", "", false, &c.to_string()));
    }
    let mag = v.unsigned_abs();
    let (mut digits, prefix) = match ty {
        'b' => (format!("{mag:b}"), "0b"),
        'o' => (format!("{mag:o}"), "0o"),
        'x' => (format!("{mag:x}"), "0x"),
        'X' => (format!("{mag:X}"), "0X"),
        _ => (mag.to_string(), ""),
    };
    if digits.is_empty() {
        digits.push('0');
    }
    let prefix = if sp.alternate { prefix } else { "" };
    Ok(layout_number(&sp, sign_text(&sp, v < 0), prefix, &digits, false, ""))
}

/// `format(i, spec)` (큰 정수 — i64 를 넘는 것). 실수 서식은 `float(i)` 로 바꿔 쓰고 `i` 가 실수로 못 나타내면 `OverflowError` 다.
/// `c`(글자)는 범위 밖이라 늘 `OverflowError`.
pub fn format_bigint(v: &crate::bigint::BigInt, spec: &str) -> PyResult<String> {
    if let Some(small) = v.to_i64() {
        return format_int(small, spec);
    }
    if spec.is_empty() {
        return Ok(v.to_dec());
    }
    let sp = parse(spec, ObjKind::Int, Some('d'), '>')?;
    let ty = sp.ty.unwrap_or('d');
    match ty {
        'b' | 'c' | 'd' | 'o' | 'x' | 'X' | 'n' => {}
        'e' | 'E' | 'f' | 'F' | 'g' | 'G' | '%' => {
            let x = v
                .to_f64()
                .ok_or_else(|| PyError::overflow("int too large to convert to float"))?;
            return render_float(x, &sp);
        }
        t => return Err(unknown_type(t, ObjKind::Int)),
    }
    if sp.precision.is_some() {
        return Err(PyError::value("Precision not allowed in integer format specifier"));
    }
    if sp.no_neg_0 {
        return Err(PyError::value(
            "Negative zero coercion (z) not allowed in integer format specifier",
        ));
    }
    if ty == 'c' {
        if sp.sign.is_some() {
            return Err(PyError::value("Sign not allowed with integer format specifier 'c'"));
        }
        if sp.alternate {
            return Err(PyError::value(
                "Alternate form (#) not allowed with integer format specifier 'c'",
            ));
        }
        return Err(PyError::overflow("Python int too large to convert to C long"));
    }
    let mag = v.abs();
    let (digits, prefix) = match ty {
        'b' => (mag.mag_radix(2), "0b"),
        'o' => (mag.mag_radix(8), "0o"),
        'x' => (mag.mag_radix(16), "0x"),
        'X' => (mag.mag_radix(16).to_uppercase(), "0X"),
        _ => (mag.to_dec(), ""),
    };
    let prefix = if sp.alternate { prefix } else { "" };
    Ok(layout_number(&sp, sign_text(&sp, v.is_neg()), prefix, &digits, false, ""))
}

/// `format(s, spec)` (문자열).
pub fn format_str(s: &str, spec: &str) -> PyResult<String> {
    if spec.is_empty() {
        return Ok(s.to_string());
    }
    let sp = parse(spec, ObjKind::Str, Some('s'), '<')?;
    if let Some(t) = sp.ty
        && t != 's'
    {
        return Err(unknown_type(t, ObjKind::Str));
    }
    if let Some(sign) = sp.sign {
        return Err(PyError::value(if sign == ' ' {
            "Space not allowed in string format specifier"
        } else {
            "Sign not allowed in string format specifier"
        }));
    }
    if sp.no_neg_0 {
        return Err(PyError::value(
            "Negative zero coercion (z) not allowed in string format specifier",
        ));
    }
    if sp.alternate {
        return Err(PyError::value("Alternate form (#) not allowed in string format specifier"));
    }
    if sp.align == '=' {
        return Err(PyError::value("'=' alignment not allowed in string format specifier"));
    }
    let mut chars: Vec<char> = s.chars().collect();
    if let Some(p) = sp.precision {
        chars.truncate(p);
    }
    let n = chars.len();
    let total = sp.width.map_or(n, |w| w.max(n));
    let lpad = match sp.align {
        '>' => total - n,
        '^' => (total - n) / 2,
        _ => 0,
    };
    let rpad = total - n - lpad;
    if total > MAX_DIGITS * 10 {
        return Err(PyError::unsupported("폭이 너무 크다"));
    }
    let mut out = String::with_capacity(total);
    out.extend(core::iter::repeat_n(sp.fill, lpad));
    out.extend(chars);
    out.extend(core::iter::repeat_n(sp.fill, rpad));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn float_specs_match_python_examples() {
        let x = 1234567.891;
        assert_eq!(format_float(x, ",.3f").unwrap(), "1,234,567.891");
        assert_eq!(format_float(x, "_.3f").unwrap(), "1_234_567.891");
        assert_eq!(format_float(x, "e").unwrap(), "1.234568e+06");
        assert_eq!(format_float(x, "G").unwrap(), "1.23457E+06");
        assert_eq!(format_float(x, "%").unwrap(), "123456789.100000%");
        assert_eq!(format_float(x, "#.0f").unwrap(), "1234568.");
        assert_eq!(format_float(x, "=+10.2f").unwrap(), "+1234567.89");
        assert_eq!(
            format_float(1234.56789012, "030_.9_f").unwrap(),
            "00_000_000_001_234.567_890_120"
        );
        assert_eq!(format_float(1234.0, "0=9,.1f").unwrap(), "001,234.0");
        assert_eq!(format_float(f64::NAN, "010.2f").unwrap(), "0000000nan");
        assert_eq!(format_float(-f64::INFINITY, "+010,.2f").unwrap(), "-000000inf");
        assert_eq!(format_float(-0.001, "z.1f").unwrap(), "0.0");
        assert_eq!(format_float(-0.0, ".1f").unwrap(), "-0.0");
        assert_eq!(format_float(5.5, ".0").unwrap(), "6e+00");
        assert!(format_float(x, ",_f").is_err());
        assert!(format_float(x, ".,3f").is_err());
        assert!(format_float(x, "d").is_err());
    }

    #[test]
    fn int_and_str_specs() {
        assert_eq!(format_int(12345, "08,d").unwrap(), "0,012,345");
        assert_eq!(format_int(12345, "#x").unwrap(), "0x3039");
        assert_eq!(format_int(12345, "_b").unwrap(), "11_0000_0011_1001");
        assert_eq!(format_int(-5, "05").unwrap(), "-0005");
        assert_eq!(format_int(65, "c").unwrap(), "A");
        assert_eq!(format_int(12345, ".3f").unwrap(), "12345.000");
        assert!(format_int(12345, ".2").is_err());
        assert!(format_int(12345, "z").is_err());
        assert_eq!(format_str("héllo", "^8").unwrap(), " héllo  ");
        assert_eq!(format_str("héllo", "08").unwrap(), "héllo000");
        assert_eq!(format_str("héllo", ">5.2").unwrap(), "   hé");
        assert!(format_str("x", "=8").is_err());
        assert!(format_str("x", ",").is_err());
    }
}
