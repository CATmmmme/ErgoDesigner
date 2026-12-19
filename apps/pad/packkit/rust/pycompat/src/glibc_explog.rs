//! glibc(2.28 이후, FMA 변형) `exp`·`log` 의 Rust 이식 — WASM 에서 파이썬(`math.exp`·`math.log`)과 마지막 자리까지 같게 한다.
//!
//! 이유: Rust 의 wasm32 `exp`·`ln` 은 옛 FreeBSD(Sun) `e_exp.c`·`e_log.c` 라서 glibc 와 가끔 마지막 자리가 다르다. 그 한 자리가
//! `.4g` 같은 서식의 반올림 동점에서 글자를 뒤집는다.
//! 알고리즘·표: ARM optimized-routines `math/exp.c`·`math/log.c`·`math/exp_data.c`·`math/log_data.c`(glibc `sysdeps/ieee754/dbl-64/e_exp.c`·`e_log.c` 의 원본),
//! MIT OR Apache-2.0 WITH LLVM-exception, Copyright (c) Arm Limited. 지수 표·다항식은 `glibc_pow` 와 같은 `exp_data.c` 표를 쓴다(`exp_inline` 공유).
//! glibc 는 x86-64 에서 FMA 가 있으면 `-mfma` 로 다시 컴파일한 변형을 고르고 컴파일러가 `a*b+c` 를 FMA 하나로 묶는다 — 묶음 자리는 아래 `fma` 호출이며
//! `tests/glibc_explog.rs` 가 파이썬 `math.exp`·`math.log` 와 비트로 맞춰 정했다.
//! 특수값(NaN·무한·0·음수)은 부르는 쪽(`math::exp`·`math::ln`)이 먼저 걸러 이 함수까지 오지 않지만, 안 걸러져도 같은 뜻으로 돌려준다.

use crate::glibc_log_data::{LN2HI, LN2LO, POLY, POLY1, TAB};
use crate::glibc_pow::exp_inline;

const OFF: u64 = 0x3fe6000000000000;
const LO: u64 = 0x3fee000000000000; // asuint64(1.0 - 0x1p-4)
const HI: u64 = 0x3ff1090000000000; // asuint64(1.0 + 0x1.09p-4)
const P27: f64 = f64::from_bits(0x41a0000000000000); // 0x1p27
const P52: f64 = f64::from_bits(0x4330000000000000); // 0x1p52

fn d(b: u64) -> f64 {
    f64::from_bits(b)
}

#[inline]
fn fma(a: f64, b: f64, c: f64) -> f64 {
    a.mul_add(b, c)
}

/// glibc `exp(x)`.
pub fn exp(x: f64) -> f64 {
    if !x.is_finite() {
        return if x == f64::NEG_INFINITY { 0.0 } else { x }; // +무한·NaN 은 그대로
    }
    exp_inline(x, 0.0, 0)
}

/// glibc `log(x)`.
pub fn log(x: f64) -> f64 {
    let mut ix = x.to_bits();
    let top = (ix >> 48) as u32;
    if ix.wrapping_sub(LO) < HI - LO {
        // 1 근처
        if ix == 1.0f64.to_bits() {
            return 0.0;
        }
        let b = POLY1.map(d);
        let r = x - 1.0;
        let r2 = r * r;
        let r3 = r * r2;
        let inner2 = fma(r3, b[10], fma(r2, b[9], fma(r, b[8], b[7])));
        let inner1 = fma(r3, inner2, fma(r2, b[6], fma(r, b[5], b[4])));
        let poly = fma(r3, inner1, fma(r2, b[3], fma(r, b[2], b[1])));
        let w0 = r * P27;
        let rhi = r + w0 - w0;
        let rlo = r - rhi;
        let rr = rhi * rhi;
        let hi = fma(rr, b[0], r);
        let mut lo = fma(rr, b[0], r - hi);
        lo = fma(b[0] * rlo, rhi + r, lo);
        // `y = r3 * poly; y += lo` 는 곱셈 결과가 덧셈에만 쓰여 FMA 하나로 묶인다.
        return fma(r3, poly, lo) + hi;
    }
    if top.wrapping_sub(0x0010) >= 0x7ff0 - 0x0010 {
        if ix << 1 == 0 {
            return f64::NEG_INFINITY;
        }
        if ix == f64::INFINITY.to_bits() {
            return x;
        }
        if top & 0x8000 != 0 || top & 0x7ff0 == 0x7ff0 {
            return f64::NAN;
        }
        // 비정규수는 정규화한다.
        ix = (x * P52).to_bits();
        ix = ix.wrapping_sub(52u64 << 52);
    }
    let tmp = ix.wrapping_sub(OFF);
    let i = ((tmp >> (52 - 7)) % 128) as usize;
    let k = (tmp as i64) >> 52;
    let iz = ix.wrapping_sub(tmp & (0xfffu64 << 52));
    let [invc, logc] = TAB[i].map(d);
    let z = d(iz);
    let r = fma(z, invc, -1.0);
    let kd = k as f64;
    let w = fma(kd, d(LN2HI), logc);
    let hi = w + r;
    let lo = fma(kd, d(LN2LO), w - hi + r);
    let r2 = r * r;
    let a = POLY.map(d);
    let t = fma(r2, a[0], lo);
    let inner = fma(r2, fma(r, a[4], a[3]), fma(r, a[2], a[1]));
    fma(r * r2, inner, t) + hi
}

/// glibc `log10(x)` (`sysdeps/ieee754/dbl-64/e_log10.c`, 옛 fdlibm 꼴): `y*log10_2lo + ivln10*log(m) + y*log10_2hi`.
/// 안쪽 `log` 는 위의 glibc `log` 이고, 이 함수 자체는 FMA 변형이 없어 곱셈·덧셈을 묶지 않는다.
pub fn log10(x: f64) -> f64 {
    const TWO54: f64 = 1.801_439_850_948_198_4e16;
    const IVLN10: f64 = core::f64::consts::LOG10_E; // glibc e_log10.c ivln10 = 4.34294481903251816668e-01 (같은 f64 — 시험이 확인)
    const LOG10_2HI: f64 = 3.010_299_956_636_117_7e-1;
    const LOG10_2LO: f64 = 3.694_239_077_158_931e-13;
    let mut x = x;
    let mut hx = (x.to_bits() >> 32) as i32;
    let lx = x.to_bits() as u32;
    let mut k: i32 = 0;
    if hx < 0x0010_0000 {
        if ((hx & 0x7fff_ffff) as u32 | lx) == 0 {
            return f64::NEG_INFINITY; // log10(+-0)
        }
        if hx < 0 {
            return f64::NAN;
        }
        k -= 54;
        x *= TWO54;
        hx = (x.to_bits() >> 32) as i32;
    }
    if hx >= 0x7ff0_0000 {
        return x + x;
    }
    k += (hx >> 20) - 1023;
    let i = ((k as u32) & 0x8000_0000) >> 31;
    hx = (hx & 0x000f_ffff) | ((0x3ff - i as i32) << 20);
    let y = f64::from(k + i as i32);
    x = f64::from_bits((u64::from(hx as u32) << 32) | (x.to_bits() & 0xffff_ffff));
    let z = y * LOG10_2LO + IVLN10 * log(x);
    z + y * LOG10_2HI
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    #[test]
    fn log10_matches_system_libm() {
        let mut s: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut bad = 0;
        for _ in 0..2_000_000 {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            // 지수를 넓게(1e-300~1e300), 가끔 1 근처
            let e = ((s >> 52) % 600) as i32 - 300;
            let m = 1.0 + (s & 0x000f_ffff_ffff_ffff) as f64 / (1u64 << 52) as f64;
            let x = m * 10f64.powi(e) * if s & 1 == 0 { 1.0 } else { 1e-3 };
            if super::log10(x).to_bits() != x.log10().to_bits() {
                bad += 1;
            }
        }
        for i in 1..=100_000 {
            let x = i as f64 / 1000.0;
            if super::log10(x).to_bits() != x.log10().to_bits() {
                bad += 1;
            }
        }
        assert_eq!(bad, 0);
    }
}
