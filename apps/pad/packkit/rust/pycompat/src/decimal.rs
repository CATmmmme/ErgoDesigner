//! `Decimal(repr(x))` 의 산술 — 파이썬 기본 `Decimal` 문맥(유효숫자 28 자리, 동점 짝수)의 곱·합과 정확한 비교, `float(Decimal)`.
//!
//! 엔진이 경계 판정을 부동소수 오차 없이 하려고 인쇄값을 `Decimal(repr(float(x)))` 로 바꿔 비교·곱·합하는 곳(사양 조회)용이다.
//! 값만 다루고 끝의 0 은 남기지 않는다 — 28 자리 반올림은 값에 대해서라 끝 0 이 있든 없든 결과가 같다.
//! shortcut: 지수 한계(Emax 999999)·NaN·무한대는 다루지 않는다(유한한 `f64` 만 받는다), 필요해지면 그때 올린다.

use core::cmp::Ordering;

use crate::exact::Tie;
use crate::round::{decimal_of_repr, digits_to_f64, mul_digits};

const PREC: usize = 28;

/// 십진 값 = ±digits × 10^exp (digits 는 앞 0·끝 0 이 없고, 0 이면 비어 있다).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dec {
    neg: bool,
    digits: Vec<u8>,
    exp: i32,
}

fn trim_zeros(mut digits: Vec<u8>, mut exp: i32) -> (Vec<u8>, i32) {
    let lead = digits.iter().take_while(|&&d| d == 0).count();
    digits.drain(..lead);
    let trailing = digits.iter().rev().take_while(|&&d| d == 0).count();
    digits.truncate(digits.len() - trailing);
    if digits.is_empty() {
        return (digits, 0);
    }
    exp += trailing as i32;
    (digits, exp)
}

/// 28 자리를 넘으면 동점 짝수로 반올림.
fn round_prec(digits: Vec<u8>, exp: i32) -> Dec {
    let (digits, exp) = trim_zeros(digits, exp);
    if digits.len() <= PREC {
        return Dec { neg: false, digits, exp };
    }
    let pos = exp + (digits.len() - PREC) as i32;
    let n = crate::exact::Exact { digits, exp }.round_at(pos, Tie::Even);
    let (digits, exp) = trim_zeros(n, pos);
    Dec { neg: false, digits, exp }
}

/// 크기 비교(부호 무시).
fn cmp_mag(a: &Dec, b: &Dec) -> Ordering {
    match (a.digits.is_empty(), b.digits.is_empty()) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Less,
        (false, true) => return Ordering::Greater,
        _ => {}
    }
    let ea = a.exp + a.digits.len() as i32;
    let eb = b.exp + b.digits.len() as i32;
    if ea != eb {
        return ea.cmp(&eb);
    }
    let n = a.digits.len().max(b.digits.len());
    for i in 0..n {
        let x = a.digits.get(i).copied().unwrap_or(0);
        let y = b.digits.get(i).copied().unwrap_or(0);
        if x != y {
            return x.cmp(&y);
        }
    }
    Ordering::Equal
}

/// 같은 지수 `e` 로 맞춘 정수 자릿수(`e` 는 두 지수의 작은 쪽).
fn aligned(d: &Dec, e: i32) -> Vec<u8> {
    let mut v = d.digits.clone();
    v.extend(core::iter::repeat_n(0u8, (d.exp - e) as usize));
    v
}

fn add_digits(a: &[u8], b: &[u8]) -> Vec<u8> {
    let n = a.len().max(b.len());
    let mut out = vec![0u8; n + 1];
    let mut carry = 0u8;
    for i in 0..n {
        let x = if i < a.len() { a[a.len() - 1 - i] } else { 0 };
        let y = if i < b.len() { b[b.len() - 1 - i] } else { 0 };
        let t = x + y + carry;
        out[n - i] = t % 10;
        carry = t / 10;
    }
    out[0] = carry;
    out
}

/// `a - b` (a ≥ b, 같은 지수로 맞춘 정수).
fn sub_digits(a: &[u8], b: &[u8]) -> Vec<u8> {
    let mut out = a.to_vec();
    let mut borrow = 0i8;
    for i in 0..a.len() {
        let y = if i < b.len() { b[b.len() - 1 - i] as i8 } else { 0 };
        let mut t = a[a.len() - 1 - i] as i8 - y - borrow;
        if t < 0 {
            t += 10;
            borrow = 1;
        } else {
            borrow = 0;
        }
        let at = out.len() - 1 - i;
        out[at] = t as u8;
    }
    out
}

impl Dec {
    /// `Decimal(repr(float(x)))` — 유한한 `x`.
    pub fn from_f64(x: f64) -> Dec {
        debug_assert!(x.is_finite());
        let e = decimal_of_repr(x);
        Dec {
            neg: x.is_sign_negative() && !e.digits.is_empty(),
            digits: e.digits,
            exp: e.exp,
        }
    }

    pub fn is_zero(&self) -> bool {
        self.digits.is_empty()
    }

    /// `a * b` — 28 자리, 동점 짝수.
    pub fn mul(&self, other: &Dec) -> Dec {
        if self.is_zero() || other.is_zero() {
            return Dec {
                neg: false,
                digits: Vec::new(),
                exp: 0,
            };
        }
        let mut d = round_prec(mul_digits(&self.digits, &other.digits), self.exp + other.exp);
        d.neg = self.neg != other.neg;
        d
    }

    /// `Fraction(a) * Fraction(b)` 에 해당하는 정확한 곱 — 28 자리 반올림이 없다(경계 비교용).
    pub fn mul_exact(&self, other: &Dec) -> Dec {
        if self.is_zero() || other.is_zero() {
            return Dec {
                neg: false,
                digits: Vec::new(),
                exp: 0,
            };
        }
        let (digits, exp) = trim_zeros(mul_digits(&self.digits, &other.digits), self.exp + other.exp);
        Dec {
            neg: self.neg != other.neg,
            digits,
            exp,
        }
    }

    /// `a + b` — 28 자리, 동점 짝수.
    pub fn add(&self, other: &Dec) -> Dec {
        if self.is_zero() {
            return other.clone();
        }
        if other.is_zero() {
            return self.clone();
        }
        let e = self.exp.min(other.exp);
        let a = aligned(self, e);
        let b = aligned(other, e);
        if self.neg == other.neg {
            let mut d = round_prec(add_digits(&a, &b), e);
            d.neg = self.neg && !d.digits.is_empty();
            return d;
        }
        match cmp_mag(self, other) {
            Ordering::Equal => Dec {
                neg: false,
                digits: Vec::new(),
                exp: 0,
            },
            Ordering::Greater => {
                let mut d = round_prec(sub_digits(&a, &b), e);
                d.neg = self.neg;
                d
            }
            Ordering::Less => {
                let mut d = round_prec(sub_digits(&b, &a), e);
                d.neg = other.neg;
                d
            }
        }
    }

    /// `self / 10**e` — 지수만 옮기므로 반올림이 없다(`Decimal(100)` 으로 나누기).
    pub fn div_pow10(&self, e: i32) -> Dec {
        Dec {
            neg: self.neg,
            digits: self.digits.clone(),
            exp: if self.digits.is_empty() { 0 } else { self.exp - e },
        }
    }

    /// `float(Decimal)` — 가장 가까운 `f64`(넘치면 `inf`).
    pub fn to_f64(&self) -> f64 {
        digits_to_f64(self.neg, &self.digits, self.exp)
    }
}

impl PartialOrd for Dec {
    fn partial_cmp(&self, other: &Dec) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Dec {
    fn cmp(&self, other: &Dec) -> Ordering {
        match (self.neg, other.neg) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => cmp_mag(self, other),
            (true, true) => cmp_mag(other, self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(x: f64) -> Dec {
        Dec::from_f64(x)
    }

    #[test]
    fn products_are_exact_decimal() {
        // 0.1 * 3 = 0.3 (십진), 부동소수 곱은 0.30000000000000004
        assert_eq!(d(0.1).mul(&d(3.0)).to_f64(), 0.3);
        assert_eq!(d(0.785).mul(&d(6.3)).to_f64(), 4.9455);
        assert!(d(0.1).mul(&d(3.0)) == d(0.3));
    }

    #[test]
    fn rounds_to_28_digits_half_even() {
        // 17 자리 둘의 곱은 34 자리 — 28 자리로 줄인다
        let a = d(0.12345678901234568);
        let p = a.mul(&a);
        assert!(p.digits.len() <= 28);
    }

    #[test]
    fn exact_product_keeps_every_digit() {
        // 34 자리 곱 — mul 은 28 자리로 줄이지만 mul_exact 는 줄이지 않는다
        let a = d(0.12345678901234568);
        assert!(a.mul_exact(&a).digits.len() > 28);
        // 0.1 * 3 = 0.3 (십진), 10 * 0.3 = 3 과 정확히 같다
        assert_eq!(d(0.1).mul_exact(&d(3.0)).cmp(&d(0.3)), Ordering::Equal);
        assert_eq!(d(0.3).mul_exact(&d(10.0)).cmp(&d(3.0)), Ordering::Equal);
    }

    #[test]
    fn add_and_compare() {
        assert_eq!(d(1.5).add(&d(2.25)).to_f64(), 3.75);
        assert_eq!(d(1.5).add(&d(-2.25)).to_f64(), -0.75);
        assert!(d(1.0) < d(1.0000000000000002));
        assert!(d(-1.0) < d(0.0));
        assert!(d(0.0) == d(-0.0));
        assert_eq!(d(5.0).cmp(&d(5.0)), Ordering::Equal);
    }
}
