//! 부호 있는 큰 정수 — 파이썬 `int` 가 `i64` 를 넘는 자리.
//!
//! 식 언어는 정수를 최대 400 비트까지 계산하고(`MAX_INT_BITS`), 입력 JSON 의 정수는 4300 자리까지 읽힌다(파이썬 `int(str)` 상한).
//! 그 범위의 더하기·빼기·곱·바닥 나눗셈·거듭제곱·비교·실수 변환을 파이썬과 같은 값으로 낸다. 필요한 연산만 둔 작은 구현이다.

#![allow(clippy::needless_range_loop)] // 자리 올림 계산은 두 배열을 같은 색인으로 읽는 쪽이 읽기 쉽다

use std::cmp::Ordering;

use crate::bigrat::{Big, ratio_to_f64};

/// 부호-크기 표현. 크기는 낮은 자리부터 32 비트씩, 끝 0 없음. 0 은 크기가 비고 `neg == false`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BigInt {
    neg: bool,
    mag: Vec<u32>,
}

fn trim(v: &mut Vec<u32>) {
    while v.last() == Some(&0) {
        v.pop();
    }
}

fn cmp_mag(a: &[u32], b: &[u32]) -> Ordering {
    if a.len() != b.len() {
        return a.len().cmp(&b.len());
    }
    for i in (0..a.len()).rev() {
        if a[i] != b[i] {
            return a[i].cmp(&b[i]);
        }
    }
    Ordering::Equal
}

fn add_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
    let (a, b) = if a.len() >= b.len() { (a, b) } else { (b, a) };
    let mut out = Vec::with_capacity(a.len() + 1);
    let mut carry = 0u64;
    for i in 0..a.len() {
        let t = u64::from(a[i]) + u64::from(*b.get(i).unwrap_or(&0)) + carry;
        out.push(t as u32);
        carry = t >> 32;
    }
    if carry != 0 {
        out.push(carry as u32);
    }
    out
}

/// `a - b`, 단 `a >= b`.
fn sub_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(a.len());
    let mut borrow = 0i64;
    for i in 0..a.len() {
        let mut t = i64::from(a[i]) - i64::from(*b.get(i).unwrap_or(&0)) - borrow;
        if t < 0 {
            t += 1 << 32;
            borrow = 1;
        } else {
            borrow = 0;
        }
        out.push(t as u32);
    }
    trim(&mut out);
    out
}

fn mul_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
    if a.is_empty() || b.is_empty() {
        return Vec::new();
    }
    let mut out = vec![0u32; a.len() + b.len()];
    for (i, &x) in a.iter().enumerate() {
        let mut carry = 0u64;
        for (j, &y) in b.iter().enumerate() {
            let t = u64::from(x) * u64::from(y) + u64::from(out[i + j]) + carry;
            out[i + j] = t as u32;
            carry = t >> 32;
        }
        out[i + b.len()] = carry as u32;
    }
    trim(&mut out);
    out
}

/// 작은 수 `d` 로 나눈 몫(제자리)과 나머지.
fn divmod_small(a: &mut Vec<u32>, d: u32) -> u32 {
    let mut rem = 0u64;
    for limb in a.iter_mut().rev() {
        let t = (rem << 32) | u64::from(*limb);
        *limb = (t / u64::from(d)) as u32;
        rem = t % u64::from(d);
    }
    trim(a);
    rem as u32
}

fn shl_mag(a: &[u32], n: usize) -> Vec<u32> {
    if a.is_empty() {
        return Vec::new();
    }
    let (words, bits) = (n / 32, n % 32);
    let mut out = vec![0u32; words];
    if bits == 0 {
        out.extend_from_slice(a);
    } else {
        let mut carry = 0u32;
        for &x in a {
            out.push((x << bits) | carry);
            carry = x >> (32 - bits);
        }
        if carry != 0 {
            out.push(carry);
        }
    }
    out
}

fn shr_mag(a: &[u32], n: usize) -> Vec<u32> {
    let (words, bits) = (n / 32, n % 32);
    if words >= a.len() {
        return Vec::new();
    }
    let src = &a[words..];
    let mut out = Vec::with_capacity(src.len());
    for i in 0..src.len() {
        let lo = src[i] >> bits;
        let hi = if bits > 0 && i + 1 < src.len() {
            src[i + 1] << (32 - bits)
        } else {
            0
        };
        out.push(lo | hi);
    }
    trim(&mut out);
    out
}

/// 크기 나눗셈(몫, 나머지) — 비트 단위 이진 긴 나눗셈. 이 크레이트의 수(최대 수만 비트)에는 충분하다.
fn divmod_mag(a: &[u32], b: &[u32]) -> (Vec<u32>, Vec<u32>) {
    if cmp_mag(a, b) == Ordering::Less {
        return (Vec::new(), a.to_vec());
    }
    if b.len() == 1 {
        let mut q = a.to_vec();
        let r = divmod_small(&mut q, b[0]);
        return (q, if r == 0 { Vec::new() } else { vec![r] });
    }
    let nbits = a.len() * 32;
    let mut q = vec![0u32; a.len()];
    let mut r: Vec<u32> = Vec::new();
    for i in (0..nbits).rev() {
        r = shl_mag(&r, 1);
        if (a[i / 32] >> (i % 32)) & 1 == 1 {
            if r.is_empty() {
                r.push(1);
            } else {
                r[0] |= 1;
            }
        }
        if cmp_mag(&r, b) != Ordering::Less {
            r = sub_mag(&r, b);
            q[i / 32] |= 1 << (i % 32);
        }
    }
    trim(&mut q);
    (q, r)
}

impl BigInt {
    pub fn zero() -> BigInt {
        BigInt::default()
    }

    fn make(neg: bool, mut mag: Vec<u32>) -> BigInt {
        trim(&mut mag);
        BigInt {
            neg: neg && !mag.is_empty(),
            mag,
        }
    }

    pub fn from_i64(v: i64) -> BigInt {
        let m = v.unsigned_abs();
        BigInt::make(v < 0, vec![m as u32, (m >> 32) as u32])
    }

    pub fn from_u128(m: u128) -> BigInt {
        BigInt::make(false, vec![m as u32, (m >> 32) as u32, (m >> 64) as u32, (m >> 96) as u32])
    }

    /// `[+-]?[0-9]+` (밑줄·공백 없음). 다른 글자가 있으면 `None`.
    pub fn from_dec(text: &str) -> Option<BigInt> {
        let (neg, digits) = match text.strip_prefix('-') {
            Some(r) => (true, r),
            None => (false, text.strip_prefix('+').unwrap_or(text)),
        };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let mut mag: Vec<u32> = Vec::new();
        for chunk in digits.as_bytes().chunks(9) {
            let (mut mul, mut add) = (1u64, 0u64);
            for d in chunk {
                mul *= 10;
                add = add * 10 + u64::from(d - b'0');
            }
            let mut carry = add;
            for limb in mag.iter_mut() {
                let t = u64::from(*limb) * mul + carry;
                *limb = t as u32;
                carry = t >> 32;
            }
            if carry != 0 {
                mag.push(carry as u32);
            }
        }
        Some(BigInt::make(neg, mag))
    }

    pub fn is_zero(&self) -> bool {
        self.mag.is_empty()
    }
    pub fn is_neg(&self) -> bool {
        self.neg
    }
    pub fn is_even(&self) -> bool {
        self.mag.first().is_none_or(|l| l & 1 == 0)
    }

    pub fn to_i64(&self) -> Option<i64> {
        if self.mag.len() > 2 {
            return None;
        }
        let m = u64::from(*self.mag.first().unwrap_or(&0)) | (u64::from(*self.mag.get(1).unwrap_or(&0)) << 32);
        if self.neg {
            if m <= 1u64 << 63 {
                Some((m as i64).wrapping_neg())
            } else {
                None
            }
        } else {
            i64::try_from(m).ok()
        }
    }

    /// `abs(self).bit_length()`.
    pub fn bit_length(&self) -> usize {
        match self.mag.last() {
            None => 0,
            Some(&top) => (self.mag.len() - 1) * 32 + (32 - top.leading_zeros() as usize),
        }
    }

    pub fn neg(&self) -> BigInt {
        BigInt::make(!self.neg, self.mag.clone())
    }
    pub fn abs(&self) -> BigInt {
        BigInt {
            neg: false,
            mag: self.mag.clone(),
        }
    }

    pub fn add(&self, o: &BigInt) -> BigInt {
        if self.neg == o.neg {
            return BigInt::make(self.neg, add_mag(&self.mag, &o.mag));
        }
        match cmp_mag(&self.mag, &o.mag) {
            Ordering::Equal => BigInt::zero(),
            Ordering::Greater => BigInt::make(self.neg, sub_mag(&self.mag, &o.mag)),
            Ordering::Less => BigInt::make(o.neg, sub_mag(&o.mag, &self.mag)),
        }
    }
    pub fn sub(&self, o: &BigInt) -> BigInt {
        self.add(&o.neg())
    }
    pub fn mul(&self, o: &BigInt) -> BigInt {
        BigInt::make(self.neg != o.neg, mul_mag(&self.mag, &o.mag))
    }
    pub fn shl(&self, n: usize) -> BigInt {
        BigInt::make(self.neg, shl_mag(&self.mag, n))
    }
    /// 크기를 오른쪽으로 민다(부호 유지, 0 쪽으로 버림).
    pub fn shr_trunc(&self, n: usize) -> BigInt {
        BigInt::make(self.neg, shr_mag(&self.mag, n))
    }

    /// 파이썬 `divmod(self, o)` — 몫은 바닥, 나머지는 `o` 의 부호. `o != 0` 이어야 한다.
    pub fn divmod_floor(&self, o: &BigInt) -> (BigInt, BigInt) {
        let (q, r) = divmod_mag(&self.mag, &o.mag);
        let (mut q, mut r) = (BigInt::make(self.neg != o.neg, q), BigInt::make(self.neg, r));
        if !r.is_zero() && (r.neg != o.neg) {
            q = q.sub(&BigInt::from_i64(1));
            r = r.add(o);
        }
        (q, r)
    }

    /// `self ** n`.
    pub fn pow(&self, mut n: u32) -> BigInt {
        let mut base = self.clone();
        let mut acc = BigInt::from_i64(1);
        while n > 0 {
            if n & 1 == 1 {
                acc = acc.mul(&base);
            }
            n >>= 1;
            if n > 0 {
                base = base.mul(&base);
            }
        }
        acc
    }

    /// 십진 글자(`str(int)`).
    pub fn to_dec(&self) -> String {
        if self.mag.is_empty() {
            return "0".to_string();
        }
        let mut m = self.mag.clone();
        let mut chunks: Vec<u32> = Vec::new();
        while !m.is_empty() {
            chunks.push(divmod_small(&mut m, 1_000_000_000));
        }
        let mut s = String::new();
        if self.neg {
            s.push('-');
        }
        s.push_str(&chunks.pop().unwrap_or(0).to_string());
        for c in chunks.iter().rev() {
            s.push_str(&format!("{c:09}"));
        }
        s
    }

    /// 크기를 `radix`(2·8·16) 진수 글자로(부호 없음, 소문자).
    pub fn mag_radix(&self, radix: u32) -> String {
        if self.mag.is_empty() {
            return "0".to_string();
        }
        let mut m = self.mag.clone();
        let mut digits: Vec<u8> = Vec::new();
        while !m.is_empty() {
            let d = divmod_small(&mut m, radix);
            digits.push(char::from_digit(d, radix).unwrap_or('0') as u8);
        }
        digits.reverse();
        String::from_utf8(digits).unwrap_or_default()
    }

    /// `float(self)` — 가장 가까운 짝수 쪽 반올림. 실수 범위를 넘으면 `None`(파이썬 `OverflowError`).
    pub fn to_f64(&self) -> Option<f64> {
        if let Some(i) = self.to_i64()
            && i.unsigned_abs() <= 1 << 53
        {
            return Some(i as f64);
        }
        let one = Big::from_u64(1);
        ratio_to_f64(self.neg, &Big::from_dec(&self.abs().to_dec()), &one).ok()
    }

    /// 파이썬 `int / int` — 0 으로 나눔은 호출한 쪽이 먼저 거른다. 범위를 넘으면 `None`(`OverflowError`).
    pub fn truediv(&self, o: &BigInt) -> Option<f64> {
        if self.is_zero() {
            return Some(if o.neg { -0.0 } else { 0.0 });
        }
        let (a, b) = (Big::from_dec(&self.abs().to_dec()), Big::from_dec(&o.abs().to_dec()));
        ratio_to_f64(self.neg != o.neg, &a, &b).ok()
    }

    /// 유한한 실수의 정수 부분(0 쪽으로 버림).
    pub fn from_f64_trunc(x: f64) -> BigInt {
        let t = x.trunc();
        if t == 0.0 {
            return BigInt::zero();
        }
        let bits = t.to_bits();
        let exp = ((bits >> 52) & 0x7ff) as i64;
        let mant = (bits & ((1u64 << 52) - 1)) | (1u64 << 52);
        let e = exp - 1075;
        let m = BigInt::make(false, vec![mant as u32, (mant >> 32) as u32]);
        let m = if e >= 0 {
            m.shl(e as usize)
        } else {
            m.shr_trunc((-e) as usize)
        };
        if t < 0.0 { m.neg() } else { m }
    }

    /// `self` 와 실수의 정확한 크기 비교(파이썬 `int < float`). NaN 이면 `None`.
    pub fn cmp_f64(&self, x: f64) -> Option<Ordering> {
        if x.is_nan() {
            return None;
        }
        if x.is_infinite() {
            return Some(if x > 0.0 { Ordering::Less } else { Ordering::Greater });
        }
        let t = BigInt::from_f64_trunc(x);
        match self.cmp(&t) {
            Ordering::Equal => {
                let frac = x - x.trunc();
                Some(if frac > 0.0 {
                    Ordering::Less
                } else if frac < 0.0 {
                    Ordering::Greater
                } else {
                    Ordering::Equal
                })
            }
            o => Some(o),
        }
    }
}

impl PartialOrd for BigInt {
    fn partial_cmp(&self, o: &BigInt) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl Ord for BigInt {
    fn cmp(&self, o: &BigInt) -> Ordering {
        match (self.neg, o.neg) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => cmp_mag(&self.mag, &o.mag),
            (true, true) => cmp_mag(&o.mag, &self.mag),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(s: &str) -> BigInt {
        BigInt::from_dec(s).unwrap()
    }

    #[test]
    fn arithmetic_roundtrip() {
        let x = b("123456789012345678901234567890");
        let y = b("-987654321098765432109876543210");
        assert_eq!(x.add(&y).to_dec(), "-864197532086419753208641975320");
        assert_eq!(
            x.mul(&y).to_dec(),
            "-121932631137021795226185032733622923332237463801111263526900"
        );
        let (q, r) = y.divmod_floor(&x);
        assert_eq!(
            (q.to_dec(), r.to_dec()),
            ("-9".to_string(), "123456780012345678001234567800".to_string())
        );
        let (q, r) = b("7").divmod_floor(&b("-2"));
        assert_eq!((q.to_dec(), r.to_dec()), ("-4".to_string(), "-1".to_string()));
        assert_eq!(b("2").pow(100).to_dec(), "1267650600228229401496703205376");
        assert_eq!(b("2").pow(100).bit_length(), 101);
        assert_eq!(b("255").mag_radix(16), "ff");
    }

    #[test]
    fn float_conversions() {
        assert_eq!(b("9007199254740993").to_f64(), Some(9007199254740992.0));
        assert_eq!(b("1").shl(1024).to_f64(), None);
        assert_eq!(b("1").shl(1023).to_f64(), Some(2f64.powi(1023)));
        assert_eq!(b("9007199254740993").cmp_f64(9007199254740992.0), Some(Ordering::Greater));
        assert_eq!(b("-3").cmp_f64(-2.5), Some(Ordering::Less));
        assert_eq!(BigInt::from_f64_trunc(1e30).to_dec(), "1000000000000000019884624838656");
        assert_eq!(b("1").truediv(&b("3")), Some(1.0 / 3.0));
    }
}
