//! glibc(2.28 이후, FMA 변형) `pow` 의 Rust 이식 — WASM 에서 파이썬(`float ** float`, glibc `pow`)과 마지막 자리까지 같게 한다.
//!
//! 이유: Rust 의 wasm32 `powf` 는 옛 FreeBSD(Sun) `e_pow.c` 라서 glibc 와 가끔(약 1/1000~1/100) 마지막 자리가 다르다. 그 한 자리가 뺄셈(상쇄)과 글자(repr)로 퍼진다.
//! 알고리즘·표: ARM optimized-routines `math/pow.c`(glibc `sysdeps/ieee754/dbl-64/e_pow.c` 의 원본), MIT OR Apache-2.0 WITH LLVM-exception, Copyright (c) Arm Limited.
//! glibc 는 x86-64 에서 FMA 가 있으면 `-mfma` 로 다시 컴파일한 변형(e_pow-fma.c)을 고르고, 컴파일러가 `a*b+c` 를 FMA 하나로 묶는다 —
//! 어디를 묶는지는 `tests/glibc_pow.rs` 가 파이썬 `**` 와 비트로 맞춰 정했다(묶음 자리는 아래 `fma` 호출).
//! 모든 목록의 표는 `glibc_pow_data.rs`(생성 파일). 특수값(0·무한·NaN)은 부르는 쪽이 먼저 걸러 이 함수까지 오지 않지만, 안 걸러져도 같은 뜻으로 돌려준다.

use crate::glibc_pow_data::{EXP_POLY, EXP_TAB, LN2HI, LN2LO, LOG_POLY, LOG_TAB};

const OFF: u64 = 0x3fe6955500000000;
// 16진 실수 글자는 Rust 에 없어 비트로 적는다(원본 글자는 각 줄 끝).
const INV_LN2_N: f64 = f64::from_bits(0x40671547652b82fe); // 0x1.71547652b82fep0 * N
const SHIFT: f64 = f64::from_bits(0x4338000000000000); // 0x1.8p52
const NEG_LN2HI_N: f64 = f64::from_bits(0xbf762e42fefa0000); // -0x1.62e42fefa0000p-8
const NEG_LN2LO_N: f64 = f64::from_bits(0xbd0cf79abc9e3b3a); // -0x1.cf79abc9e3b3ap-47
const TINY54: f64 = f64::from_bits(0x3c90000000000000); // 0x1p-54
const P1009: f64 = f64::from_bits(0x7f00000000000000); // 0x1p1009
const M1022: f64 = f64::from_bits(0x0010000000000000); // 0x1p-1022
const P52: f64 = f64::from_bits(0x4330000000000000); // 0x1p52
const SIGN_BIAS: u32 = 0x800 << 7;

fn d(b: u64) -> f64 {
    f64::from_bits(b)
}

#[inline]
fn fma(a: f64, b: f64, c: f64) -> f64 {
    a.mul_add(b, c)
}

fn top12(x: f64) -> u32 {
    (x.to_bits() >> 52) as u32
}

/// 로그 `log(x)` 의 합 y 와 꼬리(약 15 비트 더 정밀).
fn log_inline(ix: u64) -> (f64, f64) {
    let tmp = ix.wrapping_sub(OFF);
    let i = ((tmp >> (52 - 7)) % 128) as usize;
    let k = (tmp as i64) >> 52;
    let iz = ix.wrapping_sub(tmp & (0xfffu64 << 52));
    let z = d(iz);
    let kd = k as f64;
    let [invc, logc, logctail] = LOG_TAB[i].map(d);
    let a: [f64; 7] = LOG_POLY.map(d);
    let r = fma(z, invc, -1.0);
    let t1 = fma(kd, d(LN2HI), logc);
    let t2 = t1 + r;
    let lo1 = fma(kd, d(LN2LO), logctail);
    let lo2 = t1 - t2 + r;
    let ar = a[0] * r;
    let ar2 = r * ar;
    let ar3 = r * ar2;
    let hi = t2 + ar2;
    let lo3 = fma(ar, r, -ar2);
    let lo4 = t2 - hi + ar2;
    let p = ar3 * fma(ar2, fma(ar2, fma(r, a[6], a[5]), fma(r, a[4], a[3])), fma(r, a[2], a[1]));
    let lo = lo1 + lo2 + lo3 + lo4 + p;
    let y = hi + lo;
    (y, hi - y + lo)
}

/// 넘침·밑넘침을 다룬다(`specialcase`).
fn specialcase(tmp: f64, mut sbits: u64, ki: u64) -> f64 {
    if ki & 0x8000_0000 == 0 {
        sbits = sbits.wrapping_sub(1009u64 << 52);
        let scale = d(sbits);
        let y = fma(scale, tmp, scale);
        return y * P1009;
    }
    sbits = sbits.wrapping_add(1022u64 << 52);
    let scale = d(sbits);
    let mut y = scale + scale * tmp;
    if y.abs() < 1.0 {
        let mut one = 1.0;
        if y < 0.0 {
            one = -1.0;
        }
        let mut lo = scale - y + scale * tmp;
        let hi = one + y;
        lo += one - hi + y;
        y = (hi + lo) - one;
        if y == 0.0 {
            y = d(sbits & 0x8000_0000_0000_0000);
        }
    }
    M1022 * y
}

/// `sign * exp(x + xtail)`.
pub(crate) fn exp_inline(x: f64, xtail: f64, sign_bias: u32) -> f64 {
    let mut abstop = top12(x) & 0x7ff;
    let t54 = top12(TINY54);
    if abstop.wrapping_sub(t54) >= top12(512.0).wrapping_sub(t54) {
        if abstop.wrapping_sub(t54) >= 0x8000_0000 {
            let one = 1.0 + x;
            return if sign_bias != 0 { -one } else { one };
        }
        if abstop >= top12(1024.0) {
            let neg = x.to_bits() >> 63 != 0;
            let sign = sign_bias != 0;
            return if neg {
                if sign { -0.0 } else { 0.0 }
            } else if sign {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            };
        }
        abstop = 0;
    }
    let z_plus = fma(INV_LN2_N, x, SHIFT);
    let mut kd = z_plus;
    let ki = kd.to_bits();
    kd -= SHIFT;
    let mut r = fma(kd, NEG_LN2LO_N, fma(kd, NEG_LN2HI_N, x));
    r += xtail;
    let idx = (2 * (ki % 128)) as usize;
    let top = (ki.wrapping_add(sign_bias as u64)) << (52 - 7);
    let tail = d(EXP_TAB[idx]);
    let sbits = EXP_TAB[idx + 1].wrapping_add(top);
    let r2 = r * r;
    let [c2, c3, c4, c5] = EXP_POLY.map(d);
    let tmp = fma(r2 * r2, fma(r, c5, c4), fma(r2, fma(r, c3, c2), tail + r));
    if abstop == 0 {
        return specialcase(tmp, sbits, ki);
    }
    let scale = d(sbits);
    fma(scale, tmp, scale)
}

/// 정수 여부: 0 = 정수 아님, 1 = 홀수, 2 = 짝수.
fn checkint(iy: u64) -> u32 {
    let e = ((iy >> 52) & 0x7ff) as i64;
    if e < 0x3ff {
        return 0;
    }
    if e > 0x3ff + 52 {
        return 2;
    }
    let sh = (0x3ff + 52 - e) as u32;
    if iy & ((1u64 << sh) - 1) != 0 {
        return 0;
    }
    if iy & (1u64 << sh) != 0 {
        return 1;
    }
    2
}

fn zeroinfnan(i: u64) -> bool {
    (i << 1).wrapping_sub(1) >= (f64::INFINITY.to_bits() << 1) - 1
}

/// glibc `pow(x, y)`.
pub fn pow(x: f64, y: f64) -> f64 {
    let mut sign_bias: u32 = 0;
    let mut ix = x.to_bits();
    let iy = y.to_bits();
    let mut topx = top12(x);
    let topy = top12(y);
    if topx.wrapping_sub(0x001) >= 0x7ff - 0x001 || (topy & 0x7ff).wrapping_sub(0x3be) >= 0x43e - 0x3be {
        if zeroinfnan(iy) {
            if iy << 1 == 0 {
                return 1.0;
            }
            if ix == 1.0f64.to_bits() {
                return 1.0;
            }
            if ix << 1 > f64::INFINITY.to_bits() << 1 || iy << 1 > f64::INFINITY.to_bits() << 1 {
                return x + y;
            }
            if ix << 1 == 1.0f64.to_bits() << 1 {
                return 1.0;
            }
            if (ix << 1 < 1.0f64.to_bits() << 1) == (iy >> 63 == 0) {
                return 0.0;
            }
            return y * y;
        }
        if zeroinfnan(ix) {
            let mut x2 = x * x;
            if ix >> 63 != 0 && checkint(iy) == 1 {
                x2 = -x2;
            }
            return if iy >> 63 != 0 { 1.0 / x2 } else { x2 };
        }
        if ix >> 63 != 0 {
            let yint = checkint(iy);
            if yint == 0 {
                return f64::NAN;
            }
            if yint == 1 {
                sign_bias = SIGN_BIAS;
            }
            ix &= 0x7fff_ffff_ffff_ffff;
            topx &= 0x7ff;
        }
        if (topy & 0x7ff).wrapping_sub(0x3be) >= 0x43e - 0x3be {
            if ix == 1.0f64.to_bits() {
                return 1.0;
            }
            if (topy & 0x7ff) < 0x3be {
                return if ix > 1.0f64.to_bits() { 1.0 + y } else { 1.0 - y };
            }
            let over = (ix > 1.0f64.to_bits()) == (topy < 0x800);
            return if over { f64::INFINITY } else { 0.0 };
        }
        if topx == 0 {
            ix = (x * P52).to_bits();
            ix &= 0x7fff_ffff_ffff_ffff;
            ix = ix.wrapping_sub(52u64 << 52);
        }
    }
    let (hi, lo) = log_inline(ix);
    let ehi = y * hi;
    let elo = fma(y, lo, fma(y, hi, -ehi));
    exp_inline(ehi, elo, sign_bias)
}
