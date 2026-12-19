// 이식 코드 고지(전문·바꾼 점은 패드 THIRD_PARTY_NOTICES.txt [4] 7번):
// 서식 부분은 CPython Lib/_pydecimal.py 이식.
// Copyright (c) 2004 Python Software Foundation. All rights reserved.
// Python Software Foundation License Version 2.
//! 파이썬 `decimal.Decimal` 의 유한한 값 — 식 언어의 `dec`·`dadd`·`dsub`·`dmul`·`dcmp`·`dfloat` 와 `fmt` 서식이 쓰는 만큼.
//!
//! 계수는 십진 글자로 들고(앞 0 없음, 0 은 `"0"`), 지수는 `i64` 다. 산술은 `localcontext(prec=1000)` 에 `Inexact` 를 막은 문맥과 같다:
//! 정확히 나타낼 수 없거나 지수 범위(`Emax=999999`)를 넘으면 `Err`. 서식은 `_pydecimal.Decimal.__format__` 을 옮겼다(C `_decimal` 과 같은
//! 결과임을 1,794 쌍으로 대조했다). 로캘 `n` 은 C 로캘(구분자 없음)이다.

#![allow(clippy::result_unit_err)] // 정확히 나타낼 수 없다는 한 가지 실패뿐이다(파이썬 DecimalException)

use std::cmp::Ordering;

use crate::bigint::BigInt;
use crate::nfkc::decimal_value;

pub const PREC: usize = 1000;
const EMAX: i64 = 999_999;
const EMIN: i64 = -999_999;
/// `Decimal` 생성자가 받는 지수의 절댓값 상한(`MAX_EMAX`, 64 비트).
const MAX_EXP: i64 = 999_999_999_999_999_999;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PyDec {
    pub neg: bool,
    pub digits: String,
    pub exp: i64,
}

/// `Decimal(글자)` 의 결과 갈래.
#[derive(Debug, PartialEq, Eq)]
pub enum Parsed {
    Finite(PyDec),
    /// `Infinity`·`NaN`·`sNaN` 꼴.
    NonFinite,
    /// `InvalidOperation`(문법 오류·지수 범위 밖).
    Invalid,
}

fn py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

impl PyDec {
    /// `Decimal(text)`.
    pub fn parse(text: &str) -> Parsed {
        let mut s = String::with_capacity(text.len());
        for c in text.trim_matches(py_space).chars() {
            if c == '_' {
                continue; // C 구현은 밑줄을 모두 건너뛴다
            }
            match decimal_value(c) {
                Some(d) => s.push(char::from(b'0' + d as u8)),
                None => s.push(c),
            }
        }
        let (neg, body) = match s.strip_prefix('-') {
            Some(r) => (true, r),
            None => (false, s.strip_prefix('+').unwrap_or(&s)),
        };
        let lower = body.to_ascii_lowercase();
        if lower == "inf" || lower == "infinity" {
            return Parsed::NonFinite;
        }
        for pre in ["snan", "nan"] {
            if let Some(rest) = lower.strip_prefix(pre)
                && rest.bytes().all(|b| b.is_ascii_digit())
            {
                return Parsed::NonFinite;
            }
        }
        let (mant, exp_text) = match body.find(['e', 'E']) {
            Some(i) => (&body[..i], Some(&body[i + 1..])),
            None => (body, None),
        };
        let (int_part, frac_part) = match mant.split_once('.') {
            Some((a, b)) => (a, b),
            None => (mant, ""),
        };
        if !int_part.bytes().all(|b| b.is_ascii_digit())
            || !frac_part.bytes().all(|b| b.is_ascii_digit())
            || (int_part.is_empty() && frac_part.is_empty())
        {
            return Parsed::Invalid;
        }
        let mut exp: i128 = 0;
        if let Some(e) = exp_text {
            let (eneg, edigits) = match e.strip_prefix('-') {
                Some(r) => (true, r),
                None => (false, e.strip_prefix('+').unwrap_or(e)),
            };
            if edigits.is_empty() || !edigits.bytes().all(|b| b.is_ascii_digit()) {
                return Parsed::Invalid;
            }
            let t = edigits.trim_start_matches('0');
            if t.len() > 19 {
                return Parsed::Invalid;
            }
            exp = t.parse::<i128>().unwrap_or(0);
            if eneg {
                exp = -exp;
            }
        }
        exp -= frac_part.len() as i128;
        if exp.abs() > i128::from(MAX_EXP) {
            return Parsed::Invalid;
        }
        let all = format!("{int_part}{frac_part}");
        let t = all.trim_start_matches('0');
        let digits = if t.is_empty() { "0".to_string() } else { t.to_string() };
        Parsed::Finite(PyDec {
            neg,
            digits,
            exp: exp as i64,
        })
    }

    pub fn from_bigint(i: &BigInt) -> PyDec {
        PyDec {
            neg: i.is_neg(),
            digits: i.abs().to_dec(),
            exp: 0,
        }
    }

    pub fn from_i64(i: i64) -> PyDec {
        PyDec::from_bigint(&BigInt::from_i64(i))
    }

    /// 유한한 실수의 정확한 십진 값(이진 소수는 유한 십진 소수다).
    pub fn from_f64_exact(x: f64) -> PyDec {
        let bits = x.to_bits();
        let neg = bits >> 63 == 1;
        let e = ((bits >> 52) & 0x7ff) as i64;
        let frac = bits & ((1u64 << 52) - 1);
        let (m, e2) = if e == 0 { (frac, -1074) } else { (frac | (1 << 52), e - 1075) };
        if m == 0 {
            return PyDec {
                neg,
                digits: "0".into(),
                exp: 0,
            };
        }
        let mb = BigInt::from_u128(u128::from(m));
        if e2 >= 0 {
            PyDec {
                neg,
                digits: mb.shl(e2 as usize).to_dec(),
                exp: 0,
            }
        } else {
            let five = BigInt::from_i64(5).pow((-e2) as u32);
            PyDec {
                neg,
                digits: mb.mul(&five).to_dec(),
                exp: e2,
            }
        }
    }

    pub fn is_zero(&self) -> bool {
        self.digits == "0"
    }
    pub fn adjusted(&self) -> i64 {
        self.exp + self.digits.len() as i64 - 1
    }

    /// `str(Decimal)`.
    pub fn to_sci_string(&self) -> String {
        let n = self.digits.len() as i64;
        let leftdigits = self.exp + n;
        let dotplace = if self.exp <= 0 && leftdigits > -6 { leftdigits } else { 1 };
        let (intpart, fracpart) = if dotplace <= 0 {
            (
                "0".to_string(),
                format!(".{}{}", "0".repeat((-dotplace) as usize), self.digits),
            )
        } else if dotplace >= n {
            (
                format!("{}{}", self.digits, "0".repeat((dotplace - n) as usize)),
                String::new(),
            )
        } else {
            (
                self.digits[..dotplace as usize].to_string(),
                format!(".{}", &self.digits[dotplace as usize..]),
            )
        };
        let exp = if leftdigits == dotplace {
            String::new()
        } else {
            format!("E{:+}", leftdigits - dotplace)
        };
        format!("{}{intpart}{fracpart}{exp}", if self.neg { "-" } else { "" })
    }

    /// `float(Decimal)` — `float(str(d))`. 범위를 넘으면 `inf`.
    pub fn to_f64(&self) -> f64 {
        self.to_sci_string().parse::<f64>().unwrap_or(f64::NAN)
    }

    fn coef(&self) -> BigInt {
        BigInt::from_dec(&self.digits).unwrap_or_default()
    }

    /// 문맥(`prec=1000`, `Emax=999999`, `Inexact` 막음)에 맞추기. 정확히 안 되면 `Err`.
    fn finalize(neg: bool, digits: String, exp: i64) -> Result<PyDec, ()> {
        let mut digits = digits;
        let mut exp = exp;
        let t = digits.trim_start_matches('0');
        digits = if t.is_empty() { "0".to_string() } else { t.to_string() };
        if digits.len() > PREC {
            let drop = digits.len() - PREC;
            if !digits[PREC..].bytes().all(|b| b == b'0') {
                return Err(());
            }
            digits.truncate(PREC);
            exp += drop as i64;
        }
        let etiny = EMIN - PREC as i64 + 1;
        if exp < etiny {
            if digits == "0" {
                exp = etiny;
            } else {
                let k = (etiny - exp) as usize;
                let n = digits.len();
                if k >= n || !digits[n - k..].bytes().all(|b| b == b'0') {
                    return Err(());
                }
                digits.truncate(n - k);
                exp = etiny;
            }
        }
        let d = PyDec { neg, digits, exp };
        if !d.is_zero() && d.adjusted() > EMAX {
            return Err(());
        }
        if d.is_zero() && d.exp > EMAX - PREC as i64 + 1 {
            return Err(()); // 0E+999999 를 넘는 0 은 클램프(Clamped, 막히지 않음)지만 이 범위는 실제로 쓰이지 않는다
        }
        Ok(d)
    }

    pub fn add(&self, o: &PyDec) -> Result<PyDec, ()> {
        let exp = self.exp.min(o.exp);
        let (a, b) = (self.scaled(exp)?, o.scaled(exp)?);
        let (a, b) = (if self.neg { a.neg() } else { a }, if o.neg { b.neg() } else { b });
        let sum = a.add(&b);
        let neg = if sum.is_zero() { self.neg && o.neg } else { sum.is_neg() };
        PyDec::finalize(neg, sum.abs().to_dec(), exp)
    }

    pub fn sub(&self, o: &PyDec) -> Result<PyDec, ()> {
        self.add(&PyDec {
            neg: !o.neg,
            digits: o.digits.clone(),
            exp: o.exp,
        })
    }

    pub fn mul(&self, o: &PyDec) -> Result<PyDec, ()> {
        let p = self.coef().mul(&o.coef());
        PyDec::finalize(self.neg != o.neg, p.to_dec(), self.exp + o.exp)
    }

    /// 계수에 `10^(self.exp - exp)` 를 곱한 정수(맞추려는 지수가 더 작을 때). 너무 큰 자리는 `Err`.
    fn scaled(&self, exp: i64) -> Result<BigInt, ()> {
        let shift = self.exp - exp;
        if shift > 20_000 + PREC as i64 {
            return Err(());
        }
        Ok(self.coef().mul(&BigInt::from_i64(10).pow(shift as u32)))
    }

    /// 값의 크기 비교(0 의 부호는 무시).
    pub fn cmp_dec(&self, o: &PyDec) -> Ordering {
        let (az, bz) = (self.is_zero(), o.is_zero());
        let sa = if az {
            0
        } else if self.neg {
            -1
        } else {
            1
        };
        let sb = if bz {
            0
        } else if o.neg {
            -1
        } else {
            1
        };
        if sa != sb {
            return sa.cmp(&sb);
        }
        if sa == 0 {
            return Ordering::Equal;
        }
        let mag = match self.adjusted().cmp(&o.adjusted()) {
            Ordering::Equal => {
                let n = self.digits.len().max(o.digits.len());
                let pad = |d: &PyDec| format!("{}{}", d.digits, "0".repeat(n - d.digits.len()));
                pad(self).cmp(&pad(o))
            }
            other => other,
        };
        if sa < 0 { mag.reverse() } else { mag }
    }

    pub fn cmp_int(&self, i: &BigInt) -> Ordering {
        self.cmp_dec(&PyDec::from_bigint(i))
    }

    /// 유한한 실수와의 정확한 비교. NaN·무한대는 호출한 쪽이 먼저 거른다.
    pub fn cmp_f64(&self, x: f64) -> Ordering {
        self.cmp_dec(&PyDec::from_f64_exact(x))
    }

    // ------------------------------------------------------------ 서식

    /// `_rescale(exp, ROUND_HALF_EVEN)`.
    fn rescale(&self, exp: i64) -> PyDec {
        if self.is_zero() {
            return PyDec {
                neg: self.neg,
                digits: "0".into(),
                exp,
            };
        }
        if self.exp >= exp {
            let pad = (self.exp - exp) as usize;
            return PyDec {
                neg: self.neg,
                digits: format!("{}{}", self.digits, "0".repeat(pad)),
                exp,
            };
        }
        let mut src = self.clone();
        let mut digits = src.digits.len() as i64 + src.exp - exp;
        if digits < 0 {
            src = PyDec {
                neg: self.neg,
                digits: "1".into(),
                exp: exp - 1,
            };
            digits = 0;
        }
        let d = digits as usize;
        let bytes = src.digits.as_bytes();
        let rest_zero = |from: usize| bytes[from..].iter().all(|&b| b == b'0');
        let exact_half = bytes[d] == b'5' && rest_zero(d + 1);
        let up = if exact_half && (d == 0 || (bytes[d - 1] - b'0').is_multiple_of(2)) {
            false
        } else {
            matches!(bytes[d], b'5'..=b'9')
        };
        let head = if d == 0 {
            "0".to_string()
        } else {
            src.digits[..d].to_string()
        };
        let coeff = if up {
            BigInt::from_dec(&head).unwrap_or_default().add(&BigInt::from_i64(1)).to_dec()
        } else {
            head
        };
        PyDec {
            neg: self.neg,
            digits: coeff,
            exp,
        }
    }

    /// `_round(places, ROUND_HALF_EVEN)`(유효숫자 자리).
    fn round_sig(&self, places: i64) -> PyDec {
        if self.is_zero() {
            return self.clone();
        }
        let ans = self.rescale(self.adjusted() - places + 1);
        if ans.adjusted() != self.adjusted() {
            return ans.rescale(ans.adjusted() - places + 1);
        }
        ans
    }

    /// `format(Decimal, spec)`. `Err` 는 `ValueError` 문구.
    pub fn format(&self, spec_text: &str) -> Result<String, String> {
        let spec = Spec::parse(spec_text)?;
        let mut ty = spec.ty.unwrap_or('G'); // context.capitals == 1
        let mut d = self.clone();
        if ty == '%' {
            d.exp += 2;
        }
        if ty == 'n' {
            ty = 'g';
        }
        let precision = spec.precision;
        if let Some(p) = precision {
            let p = p as i64;
            match ty {
                'e' | 'E' => d = d.round_sig(p + 1),
                'f' | 'F' | '%' => d = d.rescale(-p),
                'g' | 'G' if d.digits.len() as i64 > p => d = d.round_sig(p),
                _ => {}
            }
        }
        if d.is_zero() && d.exp > 0 && matches!(ty, 'f' | 'F' | '%') {
            d = d.rescale(0);
        }
        let neg = if d.is_zero() && spec.no_neg_0 && d.neg { false } else { d.neg };
        let n = d.digits.len() as i64;
        let leftdigits = d.exp + n;
        let dotplace = match ty {
            'e' | 'E' => {
                if d.is_zero() && precision.is_some() {
                    1 - precision.unwrap_or(0) as i64
                } else {
                    1
                }
            }
            'f' | 'F' | '%' => leftdigits,
            _ => {
                if d.exp <= 0 && leftdigits > -6 {
                    leftdigits
                } else {
                    1
                }
            }
        };
        let (intpart, fracpart) = if dotplace < 0 {
            ("0".to_string(), format!("{}{}", "0".repeat((-dotplace) as usize), d.digits))
        } else if dotplace > n {
            (format!("{}{}", d.digits, "0".repeat((dotplace - n) as usize)), String::new())
        } else {
            let ip = &d.digits[..dotplace as usize];
            (
                if ip.is_empty() { "0".to_string() } else { ip.to_string() },
                d.digits[dotplace as usize..].to_string(),
            )
        };
        Ok(spec.format_number(neg, &intpart, &fracpart, leftdigits - dotplace, ty))
    }
}

struct Spec {
    fill: char,
    align: char,
    sign: char,
    no_neg_0: bool,
    alt: bool,
    zeropad: bool,
    width: usize,
    thousands: Option<char>,
    precision: Option<usize>,
    frac_sep: Option<char>,
    ty: Option<char>,
}

impl Spec {
    /// `_parse_format_specifier`.
    fn parse(text: &str) -> Result<Spec, String> {
        let bad = || format!("Invalid format specifier: {text}");
        let c: Vec<char> = text.chars().collect();
        let mut i = 0;
        let is_align = |ch: char| matches!(ch, '<' | '>' | '=' | '^');
        let (mut fill, mut align) = (None, None);
        if c.len() >= 2 && is_align(c[1]) {
            fill = Some(c[0]);
            align = Some(c[1]);
            i = 2;
        } else if !c.is_empty() && is_align(c[0]) {
            align = Some(c[0]);
            i = 1;
        }
        let mut sign = '-';
        if i < c.len() && matches!(c[i], '-' | '+' | ' ') {
            sign = c[i];
            i += 1;
        }
        let mut no_neg_0 = false;
        if i < c.len() && c[i] == 'z' {
            no_neg_0 = true;
            i += 1;
        }
        let mut alt = false;
        if i < c.len() && c[i] == '#' {
            alt = true;
            i += 1;
        }
        let mut zeropad = false;
        if i < c.len() && c[i] == '0' {
            zeropad = true;
            i += 1;
        }
        let read_int = |i: &mut usize| -> Option<usize> {
            let start = *i;
            let mut v: usize = 0;
            while *i < c.len() {
                let Some(d) = decimal_value(c[*i]) else { break };
                v = v.saturating_mul(10).saturating_add(d as usize);
                *i += 1;
            }
            (*i > start).then_some(v)
        };
        let width = read_int(&mut i).unwrap_or(0);
        let mut thousands = None;
        if i < c.len() && matches!(c[i], ',' | '_') {
            thousands = Some(c[i]);
            i += 1;
        }
        let (mut precision, mut frac_sep) = (None, None);
        if i < c.len() && c[i] == '.' {
            let la = c
                .get(i + 1)
                .is_some_and(|&ch| decimal_value(ch).is_some() || matches!(ch, ',' | '_'));
            if !la {
                return Err(bad());
            }
            i += 1;
            precision = read_int(&mut i);
            if i < c.len() && matches!(c[i], ',' | '_') {
                frac_sep = Some(c[i]);
                i += 1;
            }
        }
        let mut ty = None;
        if i < c.len() && matches!(c[i], 'e' | 'E' | 'f' | 'F' | 'g' | 'G' | 'n' | '%') {
            ty = Some(c[i]);
            i += 1;
        }
        if i != c.len() {
            return Err(bad());
        }
        if zeropad {
            if fill.is_some() {
                return Err(format!("Fill character conflicts with '0' in format specifier: {text}"));
            }
            if align.is_some() {
                return Err(format!("Alignment conflicts with '0' in format specifier: {text}"));
            }
        }
        if precision == Some(0) && matches!(ty, None | Some('g' | 'G' | 'n')) {
            precision = Some(1);
        }
        if ty == Some('n') && thousands.is_some() {
            return Err(format!(
                "Explicit thousands separator conflicts with 'n' type in format specifier: {text}"
            ));
        }
        Ok(Spec {
            fill: fill.unwrap_or(' '),
            align: align.unwrap_or('>'),
            sign,
            no_neg_0,
            alt,
            zeropad,
            width,
            thousands: if ty == Some('n') { None } else { thousands },
            precision,
            frac_sep,
            ty,
        })
    }

    fn insert_thousands(&self, digits: &str, min_width: i64) -> String {
        let Some(sep) = self.thousands else {
            let l = (digits.len() as i64).max(min_width).max(1) as usize;
            return format!("{}{digits}", "0".repeat(l - digits.len()));
        };
        let mut digits: Vec<char> = digits.chars().collect();
        let mut min_width = min_width;
        let mut groups: Vec<String> = Vec::new();
        loop {
            let l = (digits.len() as i64).max(min_width).clamp(1, 3) as usize;
            let take = l.min(digits.len());
            let tail: String = digits[digits.len() - take..].iter().collect();
            groups.push(format!("{}{tail}", "0".repeat(l - take)));
            digits.truncate(digits.len() - take);
            min_width -= l as i64;
            if digits.is_empty() && min_width <= 0 {
                break;
            }
            min_width -= 1; // len(sep)
        }
        groups.reverse();
        groups.join(&sep.to_string())
    }

    fn format_number(&self, neg: bool, intpart: &str, fracpart: &str, exp: i64, ty: char) -> String {
        let sign = if neg {
            "-".to_string()
        } else if matches!(self.sign, ' ' | '+') {
            self.sign.to_string()
        } else {
            String::new()
        };
        let mut frac = fracpart.to_string();
        if let (false, Some(fs)) = (frac.is_empty(), self.frac_sep) {
            let cs: Vec<char> = frac.chars().collect();
            frac = cs
                .chunks(3)
                .map(|c| c.iter().collect::<String>())
                .collect::<Vec<_>>()
                .join(&fs.to_string());
        }
        if !frac.is_empty() || self.alt {
            frac.insert(0, '.');
        }
        if exp != 0 || matches!(ty, 'e' | 'E') {
            let echar = match ty {
                'E' | 'G' => 'E',
                _ => 'e',
            };
            frac.push_str(&format!("{echar}{exp:+}"));
        }
        if ty == '%' {
            frac.push('%');
        }
        let min_width = if self.zeropad {
            self.width as i64 - frac.chars().count() as i64 - sign.chars().count() as i64
        } else {
            0
        };
        let ip = self.insert_thousands(intpart, min_width);
        let body = format!("{ip}{frac}");
        let pad_n = (self.width as i64 - sign.chars().count() as i64 - body.chars().count() as i64).max(0) as usize;
        let padding: Vec<char> = std::iter::repeat_n(self.fill, pad_n).collect();
        let pad_str = |s: &[char]| s.iter().collect::<String>();
        match self.align {
            '<' => format!("{sign}{body}{}", pad_str(&padding)),
            '=' => format!("{sign}{}{body}", pad_str(&padding)),
            '^' => {
                let half = padding.len() / 2;
                format!("{}{sign}{body}{}", pad_str(&padding[..half]), pad_str(&padding[half..]))
            }
            _ => format!("{}{sign}{body}", pad_str(&padding)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> PyDec {
        match PyDec::parse(s) {
            Parsed::Finite(x) => x,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn strings_and_formats() {
        assert_eq!(d("1.00").to_sci_string(), "1.00");
        assert_eq!(d("1e6").to_sci_string(), "1E+6");
        assert_eq!(d("0.0000001").to_sci_string(), "1E-7");
        assert_eq!(d("-0.00").to_sci_string(), "-0.00");
        assert_eq!(d("123456.789").format(",.2f").unwrap(), "123,456.79");
        assert_eq!(d("9.995").format(".2f").unwrap(), "10.00");
        assert_eq!(d("1.5E-7").format("g").unwrap(), "1.5e-7");
        assert_eq!(d("0.5").format("%").unwrap(), "50%");
        assert_eq!(d("12.5").format("010.1e").unwrap(), "00001.2e+1");
        assert_eq!(PyDec::parse("inf"), Parsed::NonFinite);
        assert_eq!(PyDec::parse("1e"), Parsed::Invalid);
    }

    #[test]
    fn arithmetic_and_compare() {
        assert_eq!(d("1.1").add(&d("2.20")).unwrap().to_sci_string(), "3.30");
        assert_eq!(
            d("1e30").add(&d("1")).unwrap().to_sci_string(),
            "1000000000000000000000000000001"
        );
        assert_eq!(d("1.5").mul(&d("-2")).unwrap().to_sci_string(), "-3.0");
        assert_eq!(d("1").sub(&d("1")).unwrap().to_sci_string(), "0");
        assert_eq!(d("0.1").cmp_f64(0.1), Ordering::Less);
        assert_eq!(d("0.5").cmp_f64(0.5), Ordering::Equal);
        assert_eq!(d("-0").cmp_dec(&d("0")), Ordering::Equal);
        assert_eq!(d("1E+3").cmp_dec(&d("999.9")), Ordering::Greater);
    }
}
