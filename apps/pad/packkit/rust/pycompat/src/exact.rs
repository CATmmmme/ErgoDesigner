//! 이진 부동소수의 **정확한** 십진 전개와 자리 반올림.
//!
//! 파이썬 서식·`round(x, n)` 은 이진값을 그대로 십진으로 펼쳐 반올림한다(David Gay `dtoa` 모드 2·3).
//! 표준 라이브러리의 서식에 기대지 않고 직접 펼치면 "정확히 반쯤"인 경우의 짝수 선택까지 우리가 정한다.
//! 값 = `digits`(정수) × 10^`exp`. 0 이면 `digits` 가 비어 있다. 앞·뒤 0 은 없다.

/// 정확한 십진 전개(절댓값).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Exact {
    pub digits: Vec<u8>,
    pub exp: i32,
}

/// 동점 처리.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tie {
    /// 짝수 쪽(파이썬 서식·`round`).
    Even,
    /// 0 에서 먼 쪽(`Decimal` `ROUND_HALF_UP`).
    AwayFromZero,
}

const BASE: u64 = 1_000_000_000;

/// 십억 진법 큰 정수(작은 쪽 먼저).
struct Big(Vec<u32>);

impl Big {
    fn from_u64(mut v: u64) -> Self {
        let mut limbs = Vec::new();
        while v > 0 {
            limbs.push((v % BASE) as u32);
            v /= BASE;
        }
        Big(limbs)
    }
    /// `self *= m` (m ≤ 2^31).
    fn mul_small(&mut self, m: u64) {
        let mut carry = 0u64;
        for limb in &mut self.0 {
            let t = u64::from(*limb) * m + carry;
            *limb = (t % BASE) as u32;
            carry = t / BASE;
        }
        while carry > 0 {
            self.0.push((carry % BASE) as u32);
            carry /= BASE;
        }
    }
    fn to_digits(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.0.len() * 9);
        for (i, limb) in self.0.iter().rev().enumerate() {
            let s = limb.to_string();
            if i > 0 {
                out.extend(core::iter::repeat_n(0u8, 9 - s.len()));
            }
            out.extend(s.bytes().map(|b| b - b'0'));
        }
        out
    }
}

impl Exact {
    /// 유한한 `x` 의 절댓값을 정확히 펼친다.
    pub fn from_f64(x: f64) -> Exact {
        debug_assert!(x.is_finite());
        let bits = x.to_bits();
        let exp_bits = ((bits >> 52) & 0x7ff) as i32;
        let frac = bits & ((1u64 << 52) - 1);
        let (mut m, mut e) = if exp_bits == 0 {
            (frac, -1074)
        } else {
            (frac | (1u64 << 52), exp_bits - 1075)
        };
        if m == 0 {
            return Exact {
                digits: Vec::new(),
                exp: 0,
            };
        }
        while m & 1 == 0 && e < 0 {
            m >>= 1;
            e += 1;
        }
        let mut big = Big::from_u64(m);
        let mut exp10 = 0;
        if e >= 0 {
            let mut left = e;
            while left > 0 {
                let step = left.min(30);
                big.mul_small(1u64 << step);
                left -= step;
            }
        } else {
            // m / 2^k = m * 5^k / 10^k
            let mut left = -e;
            exp10 = e;
            while left > 0 {
                let step = left.min(13);
                big.mul_small(5u64.pow(step as u32));
                left -= step;
            }
        }
        let mut digits = big.to_digits();
        let trailing = digits.iter().rev().take_while(|&&d| d == 0).count();
        digits.truncate(digits.len() - trailing);
        Exact {
            digits,
            exp: exp10 + trailing as i32,
        }
    }

    pub fn is_zero(&self) -> bool {
        self.digits.is_empty()
    }

    /// 과학적 표기의 지수 E (값 = d.ddd × 10^E). 0 이면 0.
    pub fn sci_exp(&self) -> i32 {
        if self.is_zero() {
            0
        } else {
            self.exp + self.digits.len() as i32 - 1
        }
    }

    /// 10^`pos` 의 배수로 반올림한 정수 N 의 자릿수(앞 0 없음, 0 이면 빈 벡터). 값 ≈ N × 10^`pos`.
    pub fn round_at(&self, pos: i32, tie: Tie) -> Vec<u8> {
        let n = self.digits.len() as i64;
        if n == 0 {
            return Vec::new();
        }
        let cut = i64::from(pos) - i64::from(self.exp); // 버릴 아래 자릿수
        if cut <= 0 {
            let mut out = self.digits.clone();
            out.extend(core::iter::repeat_n(0u8, (-cut) as usize));
            return out;
        }
        if cut > n {
            return Vec::new(); // 반의 반도 안 된다
        }
        let keep = (n - cut) as usize;
        let (kept, dropped) = self.digits.split_at(keep);
        let first = dropped[0];
        let rest_nonzero = dropped[1..].iter().any(|&d| d != 0);
        let up = match first.cmp(&5) {
            core::cmp::Ordering::Greater => true,
            core::cmp::Ordering::Less => false,
            core::cmp::Ordering::Equal => {
                if rest_nonzero {
                    true
                } else {
                    match tie {
                        Tie::AwayFromZero => true,
                        Tie::Even => kept.last().is_some_and(|&d| d % 2 == 1),
                    }
                }
            }
        };
        let mut out = kept.to_vec();
        if up {
            let mut i = out.len();
            loop {
                if i == 0 {
                    out.insert(0, 1);
                    break;
                }
                i -= 1;
                if out[i] == 9 {
                    out[i] = 0;
                } else {
                    out[i] += 1;
                    break;
                }
            }
        }
        // 앞 0 제거(kept 가 비어 있던 경우 등)
        let lead = out.iter().take_while(|&&d| d == 0).count();
        out.drain(..lead);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(d: &[u8]) -> String {
        d.iter().map(|d| char::from(b'0' + d)).collect()
    }

    #[test]
    fn exact_expansion_of_simple_values() {
        let e = Exact::from_f64(0.5);
        assert_eq!((s(&e.digits), e.exp), ("5".into(), -1));
        let e = Exact::from_f64(1e22);
        assert_eq!((s(&e.digits), e.exp), ("1".into(), 22));
        let e = Exact::from_f64(0.1); // 0.1000000000000000055511151231257827…
        assert!(s(&e.digits).starts_with("1000000000000000055511151231257827"));
        assert!(Exact::from_f64(0.0).is_zero());
    }

    #[test]
    fn ties_follow_the_requested_mode() {
        let two_half = Exact::from_f64(2.5);
        assert_eq!(s(&two_half.round_at(0, Tie::Even)), "2");
        assert_eq!(s(&two_half.round_at(0, Tie::AwayFromZero)), "3");
        let three_half = Exact::from_f64(3.5);
        assert_eq!(s(&three_half.round_at(0, Tie::Even)), "4");
        let half = Exact::from_f64(0.5);
        assert_eq!(s(&half.round_at(0, Tie::Even)), "");
        assert_eq!(s(&half.round_at(0, Tie::AwayFromZero)), "1");
        // 2.675 는 이진값이 2.67499999… 라 올림되지 않는다
        let v = Exact::from_f64(2.675);
        assert_eq!(s(&v.round_at(-2, Tie::Even)), "267");
        assert_eq!(s(&Exact::from_f64(9.99).round_at(-1, Tie::Even)), "100");
    }
}
