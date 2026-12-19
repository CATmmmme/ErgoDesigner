// 이식 코드 고지: `fsum` 은 CPython Modules/mathmodule.c 의 `math_fsum` 이식 — PSF License Version 2, Copyright (c) 2001 Python Software Foundation; All Rights Reserved.
// 전문·바꾼 점은 패드 THIRD_PARTY_NOTICES.txt [4] 5번.
//! 합: 파이썬 3.12+ `sum()`(보정 합산)과 `math.fsum`(정확한 합).
//!
//! Rust 의 `iter().sum::<f64>()` 는 앞에서부터 그냥 더해 `sum([0.1] * 10)` 이 `0.9999999999999999` 지만
//! 파이썬은 `1.0` 이다. 엔진의 `sum(` 54곳이 이 차이를 지나므로 같은 알고리즘을 쓴다.

use crate::error::{PyError, PyResult};
use crate::num::Num;

/// `sum(items)` — 모두 `float` 일 때. 빈 입력은 파이썬이 정수 `0` 을 돌려주지만 여기서는 `0.0`.
/// 첫 항은 `0 + x` 로 더하고, 이후는 Neumaier(개선 Kahan–Babuška) 보정을 한다.
pub fn sum_f64<I: IntoIterator<Item = f64>>(items: I) -> f64 {
    let mut it = items.into_iter();
    let Some(first) = it.next() else { return 0.0 };
    sum_float_phase(0.0 + first, it)
}

/// `sum(items, start)` — `start` 가 `float` 일 때.
pub fn sum_f64_start<I: IntoIterator<Item = f64>>(start: f64, items: I) -> f64 {
    sum_float_phase(start, items.into_iter())
}

fn sum_float_phase(start: f64, items: impl Iterator<Item = f64>) -> f64 {
    let mut f_result = start;
    let mut c = 0.0f64;
    for x in items {
        let t = f_result + x;
        if f_result.abs() >= x.abs() {
            c += (f_result - t) + x;
        } else {
            c += (x - t) + f_result;
        }
        f_result = t;
    }
    // 음수 부호를 잃지 않고, 보정값이 무한대·넘침을 NaN 으로 바꾸지 않게
    if c != 0.0 && c.is_finite() {
        f_result += c;
    }
    f_result
}

/// `sum(items, start)` — `int`·`float` 이 섞인 입력. 정수 구간은 정확히 더하고(넘치면 `Unsupported`),
/// 첫 `float` 에서 보정 합산으로 넘어간다. 보정 구간의 `int` 도 `float` 로 바꿔 보정 합산에 넣는다 —
/// 3.14.4 를 15만 줄 대조해 확인했다(정수를 그냥 더하는 3.12 식은 9,303줄이 어긋났다).
pub fn sum_num(start: Num, items: &[Num]) -> PyResult<Num> {
    let mut idx = 0;
    let (mut f_result, float_phase) = match start {
        Num::Float(s) => (s, true),
        Num::Int(s0) => {
            // 파이썬은 `long` 을 넘으면 큰 정수로 이어 간다 — i128 로 모아 중간 넘침이 끝 값에 영향 없게 한다
            let mut acc = i128::from(s0);
            let mut found = None;
            while idx < items.len() {
                match items[idx] {
                    Num::Int(v) => {
                        acc += i128::from(v);
                        idx += 1;
                    }
                    Num::Float(f) => {
                        found = Some(acc as f64 + f);
                        idx += 1;
                        break;
                    }
                }
            }
            match found {
                None => return int_result(acc).map(Num::Int),
                Some(v) => (v, true),
            }
        }
    };
    debug_assert!(float_phase);
    let mut c = 0.0f64;
    for item in &items[idx..] {
        let x = item.to_f64();
        let t = f_result + x;
        if f_result.abs() >= x.abs() {
            c += (f_result - t) + x;
        } else {
            c += (x - t) + f_result;
        }
        f_result = t;
    }
    if c != 0.0 && c.is_finite() {
        f_result += c;
    }
    Ok(Num::Float(f_result))
}

/// `sum(items)` — 모두 정수. 끝 값이 `i64` 를 넘으면 `Unsupported`(중간에 넘쳤다 돌아와도 파이썬과 같다).
pub fn sum_i64<I: IntoIterator<Item = i64>>(items: I) -> PyResult<i64> {
    let acc: i128 = items.into_iter().map(i128::from).sum();
    int_result(acc)
}

fn int_result(acc: i128) -> PyResult<i64> {
    i64::try_from(acc).map_err(|_| PyError::unsupported("정수 합이 i64 범위를 넘는다"))
}

/// `math.fsum(items)` — Shewchuk 부분합으로 중간 반올림 없이 더하고 마지막에 한 번만 반올림한다.
/// 넘치면 `OverflowError`, `inf + -inf` 는 `ValueError`, `NaN` 이 있으면 `NaN`.
pub fn fsum<I: IntoIterator<Item = f64>>(items: I) -> PyResult<f64> {
    let mut partials: Vec<f64> = Vec::new();
    let mut special_sum = 0.0f64;
    let mut inf_sum = 0.0f64;
    for xsave in items {
        let mut x = xsave;
        let mut i = 0;
        for j in 0..partials.len() {
            let mut y = partials[j];
            if x.abs() < y.abs() {
                core::mem::swap(&mut x, &mut y);
            }
            let hi = x + y;
            let yr = hi - x;
            let lo = y - yr;
            if lo != 0.0 {
                partials[i] = lo;
                i += 1;
            }
            x = hi;
        }
        partials.truncate(i);
        if x != 0.0 {
            if !x.is_finite() {
                // 중간 넘침이거나 입력에 NaN·무한대가 있었다
                if xsave.is_finite() {
                    return Err(PyError::overflow("intermediate overflow in fsum"));
                }
                if xsave.is_infinite() {
                    inf_sum += xsave;
                }
                special_sum += xsave;
                partials.clear();
            } else {
                partials.push(x);
            }
        }
    }
    if special_sum != 0.0 {
        if inf_sum.is_nan() {
            return Err(PyError::value("-inf + inf in fsum"));
        }
        return Ok(special_sum);
    }
    let mut hi = 0.0f64;
    let mut n = partials.len();
    if n > 0 {
        n -= 1;
        hi = partials[n];
        let mut lo = 0.0f64;
        // 위에서부터 더하다 합이 부정확해지면 멈춘다
        while n > 0 {
            let x = hi;
            n -= 1;
            let y = partials[n];
            hi = x + y;
            let yr = hi - x;
            lo = y - yr;
            if lo != 0.0 {
                break;
            }
        }
        // 여러 부분합에 걸친 짝수 쪽 반올림 보정
        if n > 0 && ((lo < 0.0 && partials[n - 1] < 0.0) || (lo > 0.0 && partials[n - 1] > 0.0)) {
            let y = lo * 2.0;
            let x = hi + y;
            let yr = x - hi;
            if y == yr {
                hi = x;
            }
        }
    }
    Ok(hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compensated_sum_differs_from_plain() {
        let v = [0.1f64; 10];
        assert_eq!(v.iter().sum::<f64>(), 0.999_999_999_999_999_9);
        assert_eq!(sum_f64(v.iter().copied()), 1.0);
        assert_eq!(sum_f64([1e100, 1.0, -1e100]), 1.0);
        assert_eq!(sum_f64([]), 0.0);
        assert_eq!(sum_f64_start(0.5, [0.25]), 0.75);
        assert_eq!(sum_num(Num::Int(0), &[Num::Int(1), Num::Int(2)]).unwrap(), Num::Int(3));
        assert_eq!(
            sum_num(Num::Int(0), &[Num::Int(1), Num::Float(0.5)]).unwrap(),
            Num::Float(1.5)
        );
    }

    #[test]
    fn fsum_is_exact() {
        assert_eq!(fsum([0.1; 10]).unwrap(), 1.0);
        assert_eq!(fsum([1e100, 1.0, -1e100]).unwrap(), 1.0);
        assert_eq!(fsum([1e-16, 1.0, 1e16]).unwrap(), 1.000_000_000_000_000_2e16);
        assert_eq!(
            fsum([f64::INFINITY, f64::NEG_INFINITY]).unwrap_err().class_name(),
            "ValueError"
        );
        assert_eq!(fsum([1e308, 1e308]).unwrap_err().class_name(), "OverflowError");
        assert!(fsum([f64::NAN, 1.0]).unwrap().is_nan());
    }
}
