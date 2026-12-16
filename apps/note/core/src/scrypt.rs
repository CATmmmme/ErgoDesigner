//! scrypt(RFC 7914)·PBKDF2-HMAC-SHA256·HMAC-SHA256·SHA-256 — `web/js/scrypt.js` 의 Rust 판.
//! 계산은 RustCrypto 크레이트(scrypt·pbkdf2·hmac·sha2)가 하고, 이 모듈은 옛 판과 같은 인자 검사·오류 글을 얹는다.
//! 빈 암호도 다룬다(WebCrypto 는 빈 키를 거절하는 곳이 있어 옛 판도 직접 구현이었다).

use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};

use crate::CoreError;

// 인자 상한 — 볼트 머리의 kdf 인자는 서버가 주는 값이라 조작된 머리로 탭이 오래 얼거나 메모리가 GiB 로 불어나지 않게 막는다(R0625 결함 찾기 E).
// 값은 모두 [AI 제안]: 앱이 만드는 N=32768·r=8·p=1(메모리 32 MiB·일량 N·r·p=2^18, 서버컴 WASM 86 ms)을 기준으로
// 일량은 그 16배(2^22, 같은 기계 약 1.4 초 — 느린 웹뷰에서도 수 초), 메모리는 4배(V 128 MiB = N=2^17·r=8, OWASP 권장 N=2^17)까지 읽는다.
// WASM 메모리는 한 번 커지면 줄지 않으므로 128 MiB 가 상한이다. 옛 JS 판은 한도 없이 메모리 부족까지 갔다.
/// 작업 배열 V(N·r·128 바이트) 상한
pub const MAX_V_BYTES: u128 = 128 << 20;
/// 첫 블록 B(p·r·128 바이트) 상한
pub const MAX_B_BYTES: u128 = 16 << 20;
/// 일량 N·r·p 상한(앱 기본의 16배)
pub const MAX_WORK: u128 = 1 << 22;
/// 도출 길이 상한(열쇠는 64바이트다)
pub const MAX_DK_LEN: u64 = 1 << 24;

pub fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    // HMAC 은 키 길이 제한이 없다(긴 키는 해시로 줄임) — new_from_slice 는 실패하지 않는다
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(key).expect("HMAC 키는 길이 제한이 없다");
    mac.update(data);
    mac.finalize().into_bytes().into()
}

pub fn pbkdf2_sha256(password: &[u8], salt: &[u8], iterations: u32, dk_len: usize) -> Vec<u8> {
    let mut out = vec![0u8; dk_len];
    pbkdf2::pbkdf2_hmac::<Sha256>(password, salt, iterations, &mut out);
    out
}

/// JS 숫자 인자를 옛 `pbkdf2Sha256` 처럼 받는다: 반복 횟수는 `for (j = 1; j < iterations; j++)` 라 1 이하·NaN 은 1회, 소수는 올림.
/// dkLen 은 `new Uint8Array(dkLen)` 처럼 소수는 버림, 음수·범위 밖은 거절. 32비트 인자로 접히거나(2^32 이상 → 짧은 키·끝나지 않음) 메모리를 잡지 않는다(R0625 결함 찾기 F).
pub fn pbkdf2_sha256_checked(password: &[u8], salt: &[u8], iterations: f64, dk_len: f64) -> Result<Vec<u8>, CoreError> {
    let it = if iterations.is_nan() || iterations <= 1.0 { 1.0 } else { iterations.ceil() };
    let len = if dk_len.is_nan() { 0.0 } else { dk_len.trunc() };
    if it > f64::from(u32::MAX) || !(0.0..=MAX_DK_LEN as f64).contains(&len) {
        return Err(CoreError::new("PBKDF2 인자(반복 횟수·길이)가 범위를 벗어났어요"));
    }
    Ok(pbkdf2_sha256(password, salt, it as u32, len as usize))
}

/// `Number.isSafeInteger(v) && v > 0` 와 같은 검사 뒤 정수로
fn pos_int(v: f64) -> Option<u64> {
    (v.is_finite() && v.fract() == 0.0 && v > 0.0 && v <= 9_007_199_254_740_991.0).then_some(v as u64)
}

/// 위 상한 안인지(메모리 V·B, 일량, 도출 길이). 곱이 넘치면 상한 밖이다 — 큰 인자가 감싸 돌아 안으로 보이면 조작된 머리가 통과한다(결함 찾기 2회차 3)
pub fn within_limits(n: u64, r: u64, p: u64, dk_len: u64) -> bool {
    let (n, r, p) = (u128::from(n), u128::from(r), u128::from(p));
    let fits = |a: u128, b: u128, c: u128, max: u128| a.checked_mul(b).and_then(|x| x.checked_mul(c)).is_some_and(|x| x <= max);
    fits(n, r, 128, MAX_V_BYTES) && fits(p, r, 128, MAX_B_BYTES) && fits(n, r, p, MAX_WORK) && dk_len <= MAX_DK_LEN
}

/// scrypt(password, salt, N, r, p, dkLen). 인자는 JS 숫자 그대로(f64) 받아 옛 판과 같은 검사·오류 글을 낸다.
pub fn scrypt(password: &[u8], salt: &[u8], n: f64, r: f64, p: f64, dk_len: f64) -> Result<Vec<u8>, CoreError> {
    if !(n.is_finite() && n.fract() == 0.0 && n > 1.0 && n <= 4_294_967_296.0) || (n as u64).count_ones() != 1 {
        return Err(CoreError::new("N 은 2의 거듭제곱이어야 합니다"));
    }
    // RFC 7914 §6: r·p·dkLen 은 양의 정수 — p=0 이면 ROMix 를 건너뛰어 소금이 키에 들지 않는다
    let (Some(r), Some(p), Some(dk_len)) = (pos_int(r), pos_int(p), pos_int(dk_len)) else {
        return Err(CoreError::new("r·p·dkLen 은 양의 정수여야 합니다"));
    };
    if r.saturating_mul(p) >= 1 << 30 {
        return Err(CoreError::new("r·p 가 너무 큽니다"));
    }
    let n = n as u64;
    let log_n = n.trailing_zeros();
    // RFC 7914 §6, 기본 KDF(N=2^15, r=8)는 만족. RustCrypto scrypt 는 이 검사를 일부러 빼므로 옛 판처럼 여기서 한다
    if r < 4 && log_n >= 16 * r as u32 {
        return Err(CoreError::new("N 은 2^(16r) 보다 작아야 합니다"));
    }
    if !within_limits(n, r, p, dk_len) {
        return Err(CoreError::new("scrypt 인자가 너무 커서 이 기기에서 계산할 수 없어요"));
    }
    let params = ::scrypt::Params::new(log_n as u8, r as u32, p as u32).map_err(|_| CoreError::new("r·p 가 너무 큽니다"))?;
    let mut out = vec![0u8; dk_len as usize];
    ::scrypt::scrypt(password, salt, &params, &mut out).map_err(|_| CoreError::new("r·p·dkLen 은 양의 정수여야 합니다"))?;
    Ok(out)
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: Vec<u8>) -> String {
        to_hex(&b)
    }

    #[test]
    fn rfc7914_vectors() {
        assert_eq!(hex(scrypt(b"", b"", 16.0, 1.0, 1.0, 64.0).unwrap()), "77d6576238657b203b19ca42c18a0497f16b4844e3074ae8dfdffa3fede21442fcd0069ded0948f8326a753a0fc81f17e8d3e0fb2e0d3628cf35e20c38d18906");
        assert_eq!(hex(scrypt(b"password", b"NaCl", 1024.0, 8.0, 16.0, 64.0).unwrap()), "fdbabe1c9d3472007856e7190d01e9fe7c6ad7cbc8237830e77376634b3731622eaf30d92e22a3886ff109279d9830dac727afb94a83ee6d8360cbdfa2cc0640");
        assert_eq!(hex(scrypt(b"pleaseletmein", b"SodiumChloride", 16384.0, 8.0, 1.0, 64.0).unwrap()), "7023bdcb3afd7348461c06cd81fd38ebfda8fbba904f8e3ea9b543f6545da1f2d5432955613f0fcf62d49705242a9af9e61e85dc0d651e40dfcf017b45575887");
    }

    #[test]
    fn rfc7914_pbkdf2_and_sha256() {
        assert_eq!(hex(pbkdf2_sha256(b"passwd", b"salt", 1, 64)), "55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc49ca9cccf179b645991664b39d77ef317c71b845b1e30bd509112041d3a19783");
        assert_eq!(to_hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn hmac_rfc4231_case2() {
        assert_eq!(to_hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    }

    #[test]
    fn rejects_bad_params_like_js() {
        let one = [1u8];
        for (n, r, p, dk) in [(16.0, 1.0, 0.0, 16.0), (16.0, 0.0, 1.0, 16.0), (16.0, 1.0, -1.0, 16.0), (16.0, 1.0, 1.5, 16.0), (16.0, 1.0, 1.0, 0.0), (2.5, 1.0, 1.0, 16.0), (16.0, 1.0, 1.0, f64::NAN), (15.0, 1.0, 1.0, 16.0), (1.0, 1.0, 1.0, 16.0)] {
            assert!(scrypt(&one, &one, n, r, p, dk).is_err(), "{n},{r},{p},{dk}");
        }
        // RFC 7914 §6: r=1 이면 N=65536 거절
        assert_eq!(scrypt(&one, &[0; 16], 65536.0, 1.0, 1.0, 64.0).unwrap_err().0, "N 은 2^(16r) 보다 작아야 합니다");
        assert_eq!(scrypt(&one, &[0; 16], 16.0, 1.0, 1.0, 64.0).unwrap().len(), 64);
        // 메모리 상한
        assert!(scrypt(&one, &one, 1_048_576.0, 128.0, 1.0, 64.0).is_err());
    }

    #[test]
    fn limits_accept_app_default_and_stronger_but_reject_tampered_headers() {
        // 앱이 만드는 값과 그보다 센 합리적 범위는 읽힌다
        assert!(within_limits(32768, 8, 1, 64));
        assert!(within_limits(1 << 17, 8, 1, 64)); // OWASP 권장, 메모리 128 MiB
        assert!(within_limits(1 << 17, 8, 4, 64)); // 일량 2^22 딱 맞음
        assert!(within_limits(1 << 14, 8, 32, 64));
        // 조작된 머리는 계산하지 않는다
        assert!(!within_limits(1 << 18, 8, 1, 64), "V 256 MiB");
        assert!(!within_limits(1 << 20, 8, 1, 64), "V 1 GiB(옛 상한)");
        assert!(!within_limits(1 << 17, 8, 5, 64), "일량 2^22 초과");
        assert!(!within_limits(1 << 15, 8, 4096, 64));
        assert!(!within_limits(2, 1 << 20, 8, 64), "B 1 GiB");
        assert!(!within_limits(16, 1, 1, MAX_DK_LEN + 1));
        let one = [1u8];
        assert_eq!(scrypt(&one, &one, 1_048_576.0, 8.0, 1.0, 64.0).unwrap_err().0, "scrypt 인자가 너무 커서 이 기기에서 계산할 수 없어요");
        // 2^32 를 넘는 도출 길이는 32비트로 접히지 않고 거절
        for dk in [4_294_967_296.0, 4_294_967_360.0, 137_438_953_447.0] {
            assert!(scrypt(&one, &one, 16.0, 1.0, 1.0, dk).is_err(), "{dk}");
        }
    }

    #[test]
    fn limits_do_not_overflow_on_huge_arguments() {
        // 곱이 2^128 을 넘어도 감싸 돌아 상한 안으로 보이면 안 된다(디버그에서는 패닉도 안 됨) — 2회차 3
        assert!(!within_limits(1 << 63, 1 << 62, 1 << 59, 64));
        assert!(!within_limits(u64::MAX, u64::MAX, u64::MAX, 64));
        assert!(!within_limits(u64::MAX, 1, 1, 64));
        assert!(!within_limits(1, u64::MAX, 1, 64));
        assert!(!within_limits(1, 1, u64::MAX, 64));
        assert!(within_limits(0, 0, 0, 0));
    }

    #[test]
    fn pbkdf2_checked_follows_old_js_and_rejects_folding() {
        let base = pbkdf2_sha256(b"p", b"s", 1, 8);
        // 옛 판: 반복 ≤1·NaN 은 1회, 소수는 올림
        for it in [-1.0, 0.0, 1.0, f64::NAN, -1e300] {
            assert_eq!(pbkdf2_sha256_checked(b"p", b"s", it, 8.0).unwrap(), base, "{it}");
        }
        assert_eq!(pbkdf2_sha256_checked(b"p", b"s", 1.9, 8.0).unwrap(), pbkdf2_sha256(b"p", b"s", 2, 8));
        assert_eq!(pbkdf2_sha256_checked(b"p", b"s", 1.0, 1.5).unwrap().len(), 1, "Uint8Array(1.5) 는 1");
        assert_eq!(pbkdf2_sha256_checked(b"p", b"s", 1.0, f64::NAN).unwrap().len(), 0);
        // 32비트로 접히던 값은 거절
        for (it, dk) in [(4_294_967_296.0, 8.0), (f64::INFINITY, 8.0), (1.0, -1.0), (1.0, 4_294_967_360.0), (1.0, 137_438_953_447.0), (1.0, f64::INFINITY)] {
            assert!(pbkdf2_sha256_checked(b"p", b"s", it, dk).is_err(), "{it},{dk}");
        }
    }
}
