//! 무작위 비트 — 원본 `random.getrandbits`. 외부 크레이트 없이 프로세스마다 다른 씨앗(`RandomState`)을 쓴다. 시험은 [`Fixed`] 를 넣는다.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

pub trait Rng {
    /// 아래쪽 `k` 비트(k ≤ 64)가 무작위인 값
    fn getrandbits(&mut self, k: u32) -> u64;
}

/// 프로세스 무작위(xorshift64*, 씨앗은 `RandomState`)
pub struct Sys(u64);

impl Sys {
    pub fn new() -> Sys {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1));
        Sys(h.finish() | 1)
    }
}
impl Default for Sys {
    fn default() -> Self {
        Sys::new()
    }
}
impl Rng for Sys {
    fn getrandbits(&mut self, k: u32) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        let v = x.wrapping_mul(0x2545_F491_4F6C_DD1D);
        if k >= 64 {
            v
        } else {
            v >> (64 - k)
        }
    }
}

/// 시험용 — 정한 값을 차례로(다 쓰면 처음부터), 아래쪽 `k` 비트만
pub struct Fixed(pub Vec<u64>, pub usize);
impl Rng for Fixed {
    fn getrandbits(&mut self, k: u32) -> u64 {
        let v = self.0[self.1 % self.0.len()];
        self.1 += 1;
        if k >= 64 {
            v
        } else {
            v & ((1u64 << k) - 1)
        }
    }
}

/// 128 비트 무작위 16진 32글자 — 원본 `uuid.uuid4().hex`(버전·변형 비트까지 맞춤)
pub fn uuid4_hex(rng: &mut dyn Rng) -> String {
    let mut hi = rng.getrandbits(64);
    let mut lo = rng.getrandbits(64);
    hi = (hi & !0xF000) | 0x4000;
    lo = (lo & !(0xC000_0000_0000_0000)) | 0x8000_0000_0000_0000;
    format!("{hi:016x}{lo:016x}")
}
