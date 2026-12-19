//! 큰 정수·정확한 분수 → 실수. 파이썬 `Fraction` 곱과 `float(분수)`(= 정수 `/` 정수, 가장 가까운 짝수 쪽 올림)와 같은 값을 낸다.
//! 여러 팩이 큰 정수 비(기어열 비·속도비)를 계산할 때 같이 쓴다.
//! 약분은 하지 않는다 — 분수의 값이 같으면 실수로 바꾼 결과도 같다. 필요한 연산만 둔 작은 구현이다(곱·비교·이동·뺄셈·나눗셈 한 번).

use std::cmp::Ordering;

use crate::error::{PyError, PyResult};

/// 부호 없는 큰 정수(낮은 자리부터 32 비트씩, 끝 0 없음).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Big(Vec<u32>);

impl Big {
    fn trim(mut self) -> Big {
        while self.0.last() == Some(&0) {
            self.0.pop();
        }
        self
    }

    pub fn from_u64(x: u64) -> Big {
        Big(vec![x as u32, (x >> 32) as u32]).trim()
    }

    /// 십진 글자(부호 없음) → 큰 정수.
    pub fn from_dec(digits: &str) -> Big {
        let mut out = Big(Vec::new());
        for chunk in digits.as_bytes().chunks(9) {
            let mut mul: u64 = 1;
            let mut add: u64 = 0;
            for d in chunk {
                mul *= 10;
                add = add * 10 + u64::from(d - b'0');
            }
            let mut carry = add;
            for limb in out.0.iter_mut() {
                let t = u64::from(*limb) * mul + carry;
                *limb = t as u32;
                carry = t >> 32;
            }
            if carry != 0 {
                out.0.push(carry as u32);
            }
        }
        out.trim()
    }

    /// 유한한 양의 정수값 실수 → 큰 정수(정확히).
    pub fn from_f64_int(x: f64) -> Big {
        let bits = x.to_bits();
        let exp = ((bits >> 52) & 0x7ff) as i64;
        let mant = (bits & ((1u64 << 52) - 1)) | (1u64 << 52);
        let e = exp - 1075;
        if e >= 0 {
            Big::from_u64(mant).shl(e as usize)
        } else {
            Big::from_u64(mant >> (-e) as u32)
        }
    }

    pub fn bit_len(&self) -> usize {
        match self.0.last() {
            None => 0,
            Some(top) => self.0.len() * 32 - top.leading_zeros() as usize,
        }
    }

    pub fn shl(&self, n: usize) -> Big {
        if self.0.is_empty() {
            return self.clone();
        }
        let (words, bits) = (n / 32, (n % 32) as u32);
        let mut out = vec![0u32; words];
        if bits == 0 {
            out.extend_from_slice(&self.0);
        } else {
            let mut carry = 0u32;
            for limb in &self.0 {
                out.push((limb << bits) | carry);
                carry = limb >> (32 - bits);
            }
            if carry != 0 {
                out.push(carry);
            }
        }
        Big(out)
    }

    pub fn mul(&self, o: &Big) -> Big {
        if self.0.is_empty() || o.0.is_empty() {
            return Big(Vec::new());
        }
        let mut out = vec![0u32; self.0.len() + o.0.len()];
        for (i, a) in self.0.iter().enumerate() {
            let mut carry = 0u64;
            for (j, b) in o.0.iter().enumerate() {
                let t = u64::from(*a) * u64::from(*b) + u64::from(out[i + j]) + carry;
                out[i + j] = t as u32;
                carry = t >> 32;
            }
            out[i + o.0.len()] = carry as u32;
        }
        Big(out).trim()
    }

    fn cmp_to(&self, o: &Big) -> Ordering {
        self.0
            .len()
            .cmp(&o.0.len())
            .then_with(|| self.0.iter().rev().cmp(o.0.iter().rev()))
    }

    /// `self -= o`(`self >= o`).
    fn sub_assign(&mut self, o: &Big) {
        let mut borrow = 0i64;
        for i in 0..self.0.len() {
            let t = i64::from(self.0[i]) - i64::from(o.0.get(i).copied().unwrap_or(0)) - borrow;
            self.0[i] = t as u32;
            borrow = i64::from(t < 0);
        }
        let done = std::mem::take(self).trim();
        *self = done;
    }

    fn is_zero(&self) -> bool {
        self.0.is_empty()
    }
}

/// `±a / b` 를 가장 가까운 실수로(동점은 짝수 쪽). 실수 범위를 넘으면 `Err(())`(파이썬 `OverflowError`). 작아서 0 이 되는 것은 `0.0`.
#[allow(clippy::result_unit_err)] // 오류 정보는 '넘침' 하나뿐이다
pub fn ratio_to_f64(neg: bool, a: &Big, b: &Big) -> Result<f64, ()> {
    // 몫이 55~56 비트가 되도록 맞춘다
    let sh = 55 - (a.bit_len() as i64 - b.bit_len() as i64);
    let (mut r, d) = if sh >= 0 {
        (a.shl(sh as usize), b.clone())
    } else {
        (a.clone(), b.shl((-sh) as usize))
    };
    let mut q = 0u64;
    for i in (0..=56usize).rev() {
        let t = d.shl(i);
        if r.cmp_to(&t) != Ordering::Less {
            r.sub_assign(&t);
            q |= 1u64 << i;
        }
    }
    let sticky = !r.is_zero();
    let exp2 = -sh; // 값 = (q + 나머지) · 2^exp2
    let bits = i64::from(64 - q.leading_zeros());
    let lead = bits - 1 + exp2; // 맨 앞 비트의 2 의 거듭제곱
    if lead > 1023 {
        return Err(());
    }
    let keep = if lead >= -1022 { 53 } else { 53 - (-1022 - lead) }; // 남길 비트 수(아래 정규화 범위는 덜 남는다)
    let sign = |x: f64| if neg { -x } else { x };
    if keep < 0 {
        return Ok(sign(0.0));
    }
    let drop = (bits - keep) as u32;
    let mut kept = q >> drop;
    let rem = q & ((1u64 << drop) - 1);
    let half = 1u64 << (drop - 1);
    if rem > half || (rem == half && (sticky || kept & 1 == 1)) {
        kept += 1;
    }
    let k = exp2 + i64::from(drop); // 값 = kept · 2^k
    let value = if kept < (1u64 << 52) {
        f64::from_bits(kept) // 비정규 수(k = -1074)
    } else {
        let packed = (((k + 1075) as u64) << 52) + (kept - (1u64 << 52));
        if (packed >> 52) >= 2047 {
            return Err(());
        }
        f64::from_bits(packed)
    };
    Ok(sign(value))
}

/// 파이썬 `int / int` — 십진 글자(`-` 허용, 앞 0 허용)로 받은 두 정수의 참 나눗셈. 0 으로 나누면 `ZeroDivisionError`,
/// 실수 범위를 넘으면 `OverflowError`(CPython 문구). 0 을 나누면 피제수가 0 이라도 부호는 분모 부호(`0 / -5 == -0.0`).
pub fn int_truediv_dec(a: &str, b: &str) -> PyResult<f64> {
    let split = |t: &str| -> (bool, String) {
        match t.strip_prefix('-') {
            Some(rest) => (true, rest.to_string()),
            None => (false, t.to_string()),
        }
    };
    let (na, da) = split(a);
    let (nb, db) = split(b);
    let (ba, bb) = (Big::from_dec(&da), Big::from_dec(&db));
    if bb.is_zero() {
        return Err(PyError::zero_division("division by zero"));
    }
    // 0 은 부호 없는 0 으로 본다(CPython: 크기 0 의 부호는 음수가 아니다).
    let neg = (na && !ba.is_zero()) != (nb && !bb.is_zero());
    if ba.is_zero() {
        return Ok(if neg { -0.0 } else { 0.0 });
    }
    ratio_to_f64(neg, &ba, &bb).map_err(|()| PyError::overflow("integer division result too large for a float"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn big(s: &str) -> Big {
        Big::from_dec(s)
    }

    #[test]
    fn decimal_roundtrip_and_mul() {
        assert_eq!(big("4294967296"), Big::from_u64(1 << 32));
        assert_eq!(
            big("12345678901234567890").mul(&big("98765432109876543210")),
            big("1219326311370217952237463801111263526900")
        );
        assert_eq!(Big::from_f64_int(1e22), big("10000000000000000000000"));
    }

    #[test]
    fn int_truediv_text() {
        assert_eq!(int_truediv_dec("7", "2"), Ok(3.5));
        assert_eq!(int_truediv_dec("-7", "2"), Ok(-3.5));
        assert_eq!(int_truediv_dec("0", "-5").unwrap().to_bits(), (-0.0f64).to_bits());
        assert_eq!(int_truediv_dec("1", "0").unwrap_err().class_name(), "ZeroDivisionError");
        let huge = format!("1{}", "0".repeat(400));
        assert_eq!(int_truediv_dec(&huge, "1").unwrap_err().class_name(), "OverflowError");
    }

    #[test]
    fn simple_ratios() {
        let r = |n: u64, d: u64| ratio_to_f64(false, &Big::from_u64(n), &Big::from_u64(d)).unwrap();
        assert_eq!(r(1, 3), 1.0 / 3.0);
        assert_eq!(r(14 * 14 * 14, 84 * 84 * 70), 2744.0 / 493_920.0);
        assert_eq!(r(1, 1), 1.0);
        assert_eq!(ratio_to_f64(true, &Big::from_u64(7), &Big::from_u64(2)), Ok(-3.5));
    }

    #[test]
    fn range_edges() {
        let huge = Big::from_dec(&format!("1{}", "0".repeat(400)));
        assert_eq!(ratio_to_f64(false, &huge, &Big::from_u64(1)), Err(()));
        assert_eq!(ratio_to_f64(false, &Big::from_u64(1), &huge), Ok(0.0));
        // 가장 작은 비정규 수 2^-1074 = 1 / 2^1074
        let tiny = Big::from_u64(1).shl(1074);
        assert_eq!(ratio_to_f64(false, &Big::from_u64(1), &tiny), Ok(f64::from_bits(1)));
        // 2^-1075 는 동점이라 0 쪽(짝수), 그보다 조금 크면 올림
        assert_eq!(ratio_to_f64(false, &Big::from_u64(1), &Big::from_u64(1).shl(1075)), Ok(0.0));
        assert_eq!(
            ratio_to_f64(false, &Big::from_u64(3), &Big::from_u64(1).shl(1076)),
            Ok(f64::from_bits(1))
        );
        // f64::MAX 와 그 다음(넘침)
        let max_int = Big::from_f64_int(f64::MAX);
        assert_eq!(ratio_to_f64(false, &max_int, &Big::from_u64(1)), Ok(f64::MAX));
        assert_eq!(
            ratio_to_f64(false, &max_int.mul(&Big::from_u64(2)), &Big::from_u64(1)),
            Err(())
        );
    }
}
