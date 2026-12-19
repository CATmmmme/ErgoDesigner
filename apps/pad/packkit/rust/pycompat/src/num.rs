//! 파이썬의 `int`/`float` 구분을 지키는 수 — JSON `1` 과 `1.0` 은 글자도 `1` 과 `1.0` 으로 나간다.
//!
//! 정수는 `i64` 다. 파이썬의 임의 정밀도 정수가 `i64` 를 넘는 순간은 `Unsupported` 오류로 드러난다.
//! 산술은 CPython 규칙을 따른다: 정수끼리 `+ - *` 는 정수, `/` 는 항상 실수(정확히 반올림), `//`·`%` 는 바닥 기준,
//! 정수와 실수를 섞으면 실수, 비교는 정수와 실수를 **정확히** 견준다(`2**53 + 1 != 2.0**53`).

use core::cmp::Ordering;

use crate::error::{PyError, PyResult};
use crate::floatfmt::repr_float;
use crate::intops;
use crate::math;
use crate::round;
use crate::spec;

/// 파이썬 수(`bool` 제외).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Num {
    Int(i64),
    Float(f64),
}

fn overflow_int() -> PyError {
    PyError::unsupported("정수가 i64 범위를 넘는다(파이썬은 큰 정수로 계산한다)")
}

/// 크기 `a`·`b`(양수)의 몫을 가장 가까운 `f64`(동점 짝수)로 — `int / int` 의 정확한 반올림.
fn ratio_to_f64(a: u64, b: u64) -> f64 {
    const EXACT: u64 = 1 << 53;
    if a <= EXACT && b <= EXACT {
        return a as f64 / b as f64; // 두 값이 정확히 표현되므로 나눗셈 한 번의 반올림이 정답
    }
    if a == 0 {
        return 0.0;
    }
    // q = floor(a * 2^s / b) 가 55 비트 이상이 되게 s 를 고르고, 나머지는 끈적 비트로 둔다.
    let la = 64 - a.leading_zeros() as i32;
    let lb = 64 - b.leading_zeros() as i32;
    let s = (56 + lb - la).max(0);
    let num = u128::from(a) << s;
    let (q, r) = (num / u128::from(b), num % u128::from(b));
    let sticky = r != 0;
    let bits = 128 - q.leading_zeros() as i32;
    let extra = bits - 53;
    let (mut mant, shift) = if extra > 0 {
        let rem = q & ((1u128 << extra) - 1);
        let half = 1u128 << (extra - 1);
        let mut m = q >> extra;
        if rem > half || (rem == half && (sticky || m & 1 == 1)) {
            m += 1;
        }
        (m, extra)
    } else {
        (q, 0)
    };
    if mant == 1u128 << 53 {
        mant >>= 1;
        return scale(mant as f64, i64::from(shift) + 1 - i64::from(s));
    }
    scale(mant as f64, i64::from(shift) - i64::from(s))
}

/// `m * 2^e` — 2 의 거듭제곱 곱은 정확하다.
fn scale(m: f64, e: i64) -> f64 {
    let mut r = m;
    let mut e = e;
    while e > 0 {
        let step = e.min(512);
        r *= f64::from_bits(((1023 + step) as u64) << 52);
        e -= step;
    }
    while e < 0 {
        let step = (-e).min(512);
        r *= f64::from_bits(((1023 - step) as u64) << 52);
        e += step;
    }
    r
}

#[allow(clippy::should_implement_trait)] // 연산자 트레잇은 `Result` 를 돌려줄 수 없어 이름만 같은 메서드로 둔다
impl Num {
    /// JSON 숫자 글자 → 수. 소수점·지수가 없으면 정수, 있으면 실수(`json.loads` 와 같다).
    /// `i64` 를 넘는 정수는 `Unsupported`.
    pub fn from_json_token(token: &str) -> PyResult<Num> {
        let is_float = token.contains(['.', 'e', 'E']);
        if is_float {
            token
                .parse::<f64>()
                .map(Num::Float)
                .map_err(|_| PyError::value(format!("JSON 숫자가 아니다: {token}")))
        } else {
            token.parse::<i64>().map(Num::Int).map_err(|_| overflow_int())
        }
    }

    /// `float(x)`.
    pub fn to_f64(self) -> f64 {
        match self {
            Num::Int(i) => i as f64,
            Num::Float(f) => f,
        }
    }

    /// `repr(x)` / `str(x)`.
    pub fn repr(self) -> String {
        match self {
            Num::Int(i) => i.to_string(),
            Num::Float(f) => repr_float(f),
        }
    }

    /// `format(x, spec)`.
    pub fn format(self, spec_text: &str) -> PyResult<String> {
        match self {
            Num::Int(i) => spec::format_int(i, spec_text),
            Num::Float(f) => spec::format_float(f, spec_text),
        }
    }

    pub fn neg(self) -> PyResult<Num> {
        match self {
            Num::Int(i) => i.checked_neg().map(Num::Int).ok_or_else(overflow_int),
            Num::Float(f) => Ok(Num::Float(-f)),
        }
    }

    pub fn abs(self) -> PyResult<Num> {
        match self {
            Num::Int(i) => i.checked_abs().map(Num::Int).ok_or_else(overflow_int),
            Num::Float(f) => Ok(Num::Float(f.abs())),
        }
    }

    pub fn add(self, o: Num) -> PyResult<Num> {
        match (self, o) {
            (Num::Int(a), Num::Int(b)) => a.checked_add(b).map(Num::Int).ok_or_else(overflow_int),
            _ => Ok(Num::Float(self.to_f64() + o.to_f64())),
        }
    }

    pub fn sub(self, o: Num) -> PyResult<Num> {
        match (self, o) {
            (Num::Int(a), Num::Int(b)) => a.checked_sub(b).map(Num::Int).ok_or_else(overflow_int),
            _ => Ok(Num::Float(self.to_f64() - o.to_f64())),
        }
    }

    pub fn mul(self, o: Num) -> PyResult<Num> {
        match (self, o) {
            (Num::Int(a), Num::Int(b)) => a.checked_mul(b).map(Num::Int).ok_or_else(overflow_int),
            _ => Ok(Num::Float(self.to_f64() * o.to_f64())),
        }
    }

    /// `a / b` — 항상 실수.
    pub fn truediv(self, o: Num) -> PyResult<Num> {
        match (self, o) {
            (Num::Int(a), Num::Int(b)) => {
                if b == 0 {
                    return Err(PyError::zero_division("division by zero"));
                }
                let q = ratio_to_f64(a.unsigned_abs(), b.unsigned_abs());
                Ok(Num::Float(if (a < 0) != (b < 0) { -q } else { q }))
            }
            _ => intops::truediv_f64(self.to_f64(), o.to_f64()).map(Num::Float),
        }
    }

    /// `a // b`.
    pub fn floordiv(self, o: Num) -> PyResult<Num> {
        match (self, o) {
            (Num::Int(a), Num::Int(b)) => intops::floordiv_i64(a, b).map(Num::Int),
            _ => intops::floordiv_f64(self.to_f64(), o.to_f64()).map(Num::Float),
        }
    }

    /// `a % b`.
    pub fn rem(self, o: Num) -> PyResult<Num> {
        match (self, o) {
            (Num::Int(a), Num::Int(b)) => intops::mod_i64(a, b).map(Num::Int),
            _ => intops::mod_f64(self.to_f64(), o.to_f64()).map(Num::Float),
        }
    }

    /// `a ** b` — 정수끼리 음이 아닌 지수는 정수, 음수 지수는 실수.
    pub fn pow(self, o: Num) -> PyResult<Num> {
        match (self, o) {
            (Num::Int(a), Num::Int(b)) if b >= 0 => {
                let r = match a {
                    0 => i64::from(b == 0),
                    1 => 1,
                    -1 => {
                        if b % 2 == 0 {
                            1
                        } else {
                            -1
                        }
                    }
                    _ => {
                        let e = u32::try_from(b).map_err(|_| overflow_int())?;
                        a.checked_pow(e).ok_or_else(overflow_int)?
                    }
                };
                Ok(Num::Int(r))
            }
            _ => math::pow(self.to_f64(), o.to_f64()).map(Num::Float),
        }
    }

    /// 정수와 실수를 정확히 견준다. `NaN` 이 끼면 `None`.
    pub fn compare(self, o: Num) -> Option<Ordering> {
        match (self, o) {
            (Num::Int(a), Num::Int(b)) => Some(a.cmp(&b)),
            (Num::Float(a), Num::Float(b)) => a.partial_cmp(&b),
            (Num::Int(i), Num::Float(f)) => cmp_int_float(i, f),
            (Num::Float(f), Num::Int(i)) => cmp_int_float(i, f).map(Ordering::reverse),
        }
    }

    /// `round(x)` → 정수.
    pub fn round_int(self) -> PyResult<i64> {
        match self {
            Num::Int(i) => Ok(i),
            Num::Float(f) => round::round_to_int(f),
        }
    }

    /// `round(x, n)` — 정수는 그대로 정수(음수 자리는 정수 반올림), 실수는 실수.
    pub fn round_ndigits(self, n: i64) -> PyResult<Num> {
        match self {
            Num::Float(f) => round::round_ndigits(f, n).map(Num::Float),
            Num::Int(i) => {
                if n >= 0 {
                    return Ok(Num::Int(i));
                }
                // 10^-n 자리로 짝수 쪽 반올림. 중간값이 i64 를 넘을 수 있어 i128 로 계산하고 끝 값만 i64 에 맞춘다.
                let Some(p) = n
                    .checked_neg()
                    .and_then(|m| u32::try_from(m).ok())
                    .filter(|&k| k <= 19)
                    .map(|k| 10i128.pow(k))
                else {
                    return Ok(Num::Int(0)); // 10^20 이상이면 |i| < p/2
                };
                let i = i128::from(i);
                let r = i.rem_euclid(p);
                let down = i - r;
                let up_needed = match (2 * r).cmp(&p) {
                    Ordering::Greater => true,
                    Ordering::Less => false,
                    Ordering::Equal => (down / p) % 2 != 0,
                };
                let rounded = if up_needed { down + p } else { down };
                i64::try_from(rounded).map(Num::Int).map_err(|_| overflow_int())
            }
        }
    }

    /// `int(x)` — 0 쪽 절삭.
    pub fn trunc_int(self) -> PyResult<i64> {
        match self {
            Num::Int(i) => Ok(i),
            Num::Float(f) => round::trunc_to_int(f),
        }
    }
}

/// 정수 `i` 와 실수 `f` 의 정확한 비교(`i` 의 `f` 에 대한 순서).
fn cmp_int_float(i: i64, f: f64) -> Option<Ordering> {
    if f.is_nan() {
        return None;
    }
    if f >= round::TWO_POW_63 {
        return Some(Ordering::Less);
    }
    if f < -round::TWO_POW_63 {
        return Some(Ordering::Greater);
    }
    let t = f.trunc();
    match i.cmp(&(t as i64)) {
        Ordering::Equal => {
            let frac = f - t;
            if frac > 0.0 {
                Some(Ordering::Less)
            } else if frac < 0.0 {
                Some(Ordering::Greater)
            } else {
                Some(Ordering::Equal)
            }
        }
        o => Some(o),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_tokens_keep_int_float_distinction() {
        assert_eq!(Num::from_json_token("1").unwrap().repr(), "1");
        assert_eq!(Num::from_json_token("1.0").unwrap().repr(), "1.0");
        assert_eq!(Num::from_json_token("1e2").unwrap().repr(), "100.0");
        assert_eq!(Num::from_json_token("-0").unwrap().repr(), "0");
        assert_eq!(Num::from_json_token("-0.0").unwrap().repr(), "-0.0");
        assert!(Num::from_json_token("99999999999999999999").is_err());
    }

    #[test]
    fn arithmetic_follows_python() {
        use Num::*;
        assert_eq!(Int(7).truediv(Int(2)).unwrap(), Float(3.5));
        assert_eq!(Int(7).floordiv(Int(-2)).unwrap(), Int(-4));
        assert_eq!(Int(2).pow(Int(10)).unwrap(), Int(1024));
        assert_eq!(Int(2).pow(Int(-1)).unwrap(), Float(0.5));
        assert_eq!(Int(0).pow(Int(-1)).unwrap_err().class_name(), "ZeroDivisionError");
        assert_eq!(Int(3).add(Float(0.5)).unwrap(), Float(3.5));
        assert!(Int(i64::MAX).add(Int(1)).is_err());
        // 큰 정수 참나눗셈은 정확히 반올림
        assert_eq!(Int(i64::MAX).truediv(Int(i64::MAX - 1)).unwrap(), Float(1.0));
        assert_eq!(
            Int(9_007_199_254_740_993).compare(Float(9_007_199_254_740_992.0)),
            Some(Ordering::Greater)
        );
        assert_eq!(Int(1).compare(Float(f64::NAN)), None);
        assert_eq!(Int(25).round_ndigits(-1).unwrap(), Int(20));
        assert_eq!(Int(35).round_ndigits(-1).unwrap(), Int(40));
        assert_eq!(Int(-25).round_ndigits(-1).unwrap(), Int(-20));
    }
}
