//! 종단간 암호화: 볼트 암호 → scrypt → AES-256-GCM 키 + HMAC-SHA256 키 — `web/js/vaultcrypto.js` 의 Rust 판(기능 `aead`).
//! 옛 JS 판과 바이트까지 같은 암호문·경로 표식·내용 표식을 만든다(JS 판이 만든 것을 풀고, 이 판이 만든 것을 JS 판이 푼다 — `tests/crypto_vectors.rs`).
//! 난수는 이 모듈이 뽑지 않는다: IV(nonce)·소금은 부르는 쪽이 넣는다(시험에서 고정할 수 있고 WASM 에서는 브라우저 난수를 쓴다).
//! 웹 판은 이 모듈을 WASM 에 싣지 않고 WebCrypto 를 계속 쓴다(속도·키를 꺼낼 수 없는 CryptoKey — 설계도 'Rust 핵심' 절). 설치형·도구가 Rust 로 직접 동기화할 때(3단계 뒤 묶음) 쓴다.

use std::fmt;

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use unicode_normalization::UnicodeNormalization;
use zeroize::{Zeroize, Zeroizing};

use crate::scrypt::{hmac_sha256, sha256, to_hex};
use crate::CoreError;

pub const CHECK_TEXT: &str = "odyssey-notes-vault-check-v1"; // 옛 이름 — 기존 자료 호환(R0656): 이미 암호화된 볼트가 이 글자로 암호를 확인하므로 바꾸지 않는다
/// 작은 파일·메타 암호문 판 표식
pub const FORMAT: u8 = 1;
/// 큰 파일 조각 형식 판 표식
pub const BIG_FORMAT: u8 = 2;
/// 큰 파일 평문 조각 크기
pub const BIG_CHUNK: usize = 8 * 1024 * 1024;
const IV_LEN: usize = 12;
const TAG_LEN: usize = 16;
const OVER: usize = IV_LEN + TAG_LEN;

#[derive(Debug, PartialEq, Eq)]
pub enum CryptoError {
    /// 볼트 암호가 맞지 않다
    WrongPassword,
    /// 암호를 풀지 못했다(암호·자리가 다르거나 자료가 망가졌다 · 모양이 맞지 않다)
    Decrypt(&'static str),
    /// 인자 오류(scrypt·볼트 머리)
    Params(CoreError),
}

impl fmt::Display for CryptoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CryptoError::WrongPassword => f.write_str("볼트 암호가 맞지 않아요."),
            CryptoError::Decrypt(m) => f.write_str(m),
            CryptoError::Params(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for CryptoError {}

const BAD_SHAPE: &str = "암호문 모양이 맞지 않아요.";
const BAD_DECRYPT: &str = "암호를 풀지 못했어요(암호가 다르거나 자료가 망가졌어요).";

/// 키 도출 인자. 기본은 볼트 기본값(N=32768·r=8·p=1)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kdf {
    /// 알고리즘 이름. 볼트 머리의 `kdf.name` — `"scrypt"` 만 안다
    pub name: String,
    pub n: u64,
    pub r: u64,
    pub p: u64,
}

impl Default for Kdf {
    fn default() -> Self {
        Kdf { name: "scrypt".to_string(), n: 32768, r: 8, p: 1 }
    }
}

/// 암호에서 만든 두 키: 내용 키(AES-256-GCM) · 이름 키(HMAC-SHA256). 버려질 때 0 으로 덮는다
pub struct Keys {
    enc: [u8; 32],
    mac: [u8; 32],
}

impl Drop for Keys {
    fn drop(&mut self) {
        self.enc.zeroize();
        self.mac.zeroize();
    }
}

impl Keys {
    fn cipher(&self) -> Aes256Gcm {
        Aes256Gcm::new_from_slice(&self.enc).expect("AES-256 키는 32바이트")
    }
}

/// 새 볼트 머리 값(서버에 올려도 되는 것만)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub salt: Vec<u8>,
    /// 검증 블록(암호화된 CHECK_TEXT)
    pub check: Vec<u8>,
    pub kdf: Kdf,
}

/// 암호 글을 NFKC 로 맞춘다(옛 판 `String(password).normalize("NFKC")`)
pub fn normalize_password(password: &str) -> String {
    password.nfkc().collect()
}

/// 경로를 NFC 로 맞춘다(맥 NFD·윈도 NFC 가 같은 한글 이름에 같은 id)
pub fn normalize_path(path: &str) -> String {
    path.nfc().collect()
}

pub fn derive_keys(password: &str, salt: &[u8], kdf: &Kdf) -> Result<Keys, CryptoError> {
    // 정규화한 암호·scrypt 가 돌려준 64바이트는 키가 만들어지면 바로 지운다(결함 찾기 A). 키는 Keys 안에 바로 써서 스택에 사본을 남기지 않는다
    let pw = Zeroizing::new(normalize_password(password));
    let raw = Zeroizing::new(crate::scrypt::scrypt(pw.as_bytes(), salt, kdf.n as f64, kdf.r as f64, kdf.p as f64, 64.0).map_err(CryptoError::Params)?);
    let mut keys = Keys { enc: [0u8; 32], mac: [0u8; 32] };
    keys.enc.copy_from_slice(&raw[..32]);
    keys.mac.copy_from_slice(&raw[32..]);
    Ok(keys)
}

fn seal(keys: &Keys, nonce: &[u8; IV_LEN], plain: &[u8], aad: &[u8]) -> Vec<u8> {
    // AES-GCM 암호화는 인자 길이 상한(2^36 바이트)을 넘을 때만 실패한다 — 평문 한 덩이는 8MiB 조각·메타·소형 파일이다
    keys.cipher().encrypt(nonce.into(), Payload { msg: plain, aad }).expect("AES-GCM 암호화는 이 크기에서 실패하지 않는다")
}

fn open(keys: &Keys, iv: &[u8], ct: &[u8], aad: &[u8]) -> Result<Vec<u8>, CryptoError> {
    let nonce: &[u8; IV_LEN] = iv.try_into().map_err(|_| CryptoError::Decrypt(BAD_SHAPE))?;
    keys.cipher().decrypt(nonce.into(), Payload { msg: ct, aad }).map_err(|_| CryptoError::Decrypt(BAD_DECRYPT))
}

/// 암호화: `[판 1바이트][IV 12바이트][암호문+태그]`. aad 로 자리(파일 id)를 묶는다
pub fn encrypt_bytes(keys: &Keys, nonce: &[u8; IV_LEN], plain: &[u8], aad: &[u8]) -> Vec<u8> {
    let ct = seal(keys, nonce, plain, aad);
    let mut out = Vec::with_capacity(1 + IV_LEN + ct.len());
    out.push(FORMAT);
    out.extend_from_slice(nonce);
    out.extend_from_slice(&ct);
    out
}

pub fn decrypt_bytes(keys: &Keys, blob: &[u8], aad: &[u8]) -> Result<Vec<u8>, CryptoError> {
    if blob.len() < 1 + IV_LEN + TAG_LEN || blob[0] != FORMAT {
        return Err(CryptoError::Decrypt(BAD_SHAPE));
    }
    open(keys, &blob[1..1 + IV_LEN], &blob[1 + IV_LEN..], aad)
}

fn mac_hex(keys: &Keys, label: &str, bytes: &[u8]) -> String {
    let mut msg = Vec::with_capacity(label.len() + 1 + bytes.len());
    msg.extend_from_slice(label.as_bytes());
    msg.push(0);
    msg.extend_from_slice(bytes);
    to_hex(&hmac_sha256(&keys.mac, &msg))
}

/// 경로 → 서버용 파일 id(64자리 16진). 같은 경로는 어느 기기에서나 같은 id
pub fn path_id(keys: &Keys, path: &str) -> String {
    mac_hex(keys, "path", normalize_path(path).as_bytes())
}

/// 내용 → 내용 표식(키 넣은 HMAC). 서버는 같은지 다른지만 안다
pub fn content_mac(keys: &Keys, bytes: &[u8]) -> String {
    mac_hex(keys, "data", bytes)
}

fn aad_for(id: &str, tail: &str) -> Vec<u8> {
    format!("{id}{tail}").into_bytes()
}

/// 메타(JSON 글 — JS 의 JSON.stringify 결과)를 암호화해 base64 로
pub fn encrypt_meta(keys: &Keys, nonce: &[u8; IV_LEN], id: &str, meta_json: &str) -> String {
    B64.encode(encrypt_bytes(keys, nonce, meta_json.as_bytes(), &aad_for(id, "|meta")))
}

/// 메타 복호화 → JSON 글
pub fn decrypt_meta(keys: &Keys, id: &str, text: &str) -> Result<String, CryptoError> {
    let blob = B64.decode(text).map_err(|_| CryptoError::Decrypt(BAD_SHAPE))?;
    String::from_utf8(decrypt_bytes(keys, &blob, &aad_for(id, "|meta"))?).map_err(|_| CryptoError::Decrypt(BAD_DECRYPT))
}

pub fn encrypt_file(keys: &Keys, nonce: &[u8; IV_LEN], id: &str, plain: &[u8]) -> Vec<u8> {
    encrypt_bytes(keys, nonce, plain, &aad_for(id, "|data"))
}

pub fn decrypt_file(keys: &Keys, id: &str, blob: &[u8]) -> Result<Vec<u8>, CryptoError> {
    decrypt_bytes(keys, blob, &aad_for(id, "|data"))
}

/// 새 볼트 머리: 소금·검증 블록·kdf
pub fn create_vault_header(password: &str, salt: &[u8; 16], nonce: &[u8; IV_LEN], kdf: &Kdf) -> Result<(Header, Keys), CryptoError> {
    let keys = derive_keys(password, salt, kdf)?;
    let check = encrypt_bytes(&keys, nonce, CHECK_TEXT.as_bytes(), b"vault-check");
    Ok((Header { salt: salt.to_vec(), check, kdf: kdf.clone() }, keys))
}

/// 암호를 넣어 볼트를 연다. 틀리면 WrongPassword — 아무것도 덮어쓰지 않는다
pub fn open_vault_header(password: &str, header: &Header) -> Result<Keys, CryptoError> {
    check_header(header)?; // 손상된 머리로 비싼 키 도출을 하지 않는다
    let keys = derive_keys(password, &header.salt, &header.kdf)?;
    verify_keys(&keys, header)?;
    Ok(keys)
}

const BAD_HEADER: &str = "볼트 머리가 손상되었습니다";

/// 다시 열기에 쓰일 소금·kdf 가 손상됐으면 거절 — 틀린 암호와 구별해 일반 오류로(옛 판 `verifyKeys` 앞부분, 결함 찾기 G)
fn check_header(header: &Header) -> Result<(), CryptoError> {
    let k = &header.kdf;
    if header.salt.is_empty() || k.name != "scrypt" || k.n == 0 || k.r == 0 || k.p == 0 {
        return Err(CryptoError::Params(CoreError::new(BAD_HEADER)));
    }
    Ok(())
}

/// 이 키가 볼트 머리와 맞는지(동기화 전에 확인 — 틀린 키로 올려 서버를 더럽히지 않게)
pub fn verify_keys(keys: &Keys, header: &Header) -> Result<(), CryptoError> {
    check_header(header)?;
    match decrypt_bytes(keys, &header.check, b"vault-check") {
        Ok(pt) if pt == CHECK_TEXT.as_bytes() => Ok(()),
        _ => Err(CryptoError::WrongPassword),
    }
}

// ---------- 큰 파일(조각 형식) ----------
// 암호문 = [판 2] 다음 조각마다 [IV 12][암호문 + 태그 16]. 조각 = 평문 BIG_CHUNK(마지막만 짧음).
// AAD = 파일 id·조각 번호·마지막 여부 → 조각 순서 바꾸기·잘라내기·덧붙이기는 풀리지 않는다.
// 내용 표식 = HMAC("bigdata", 조각별 SHA-256 을 이어 붙인 것).

fn big_count(size: usize) -> usize {
    size.div_ceil(BIG_CHUNK)
}

fn big_aad(id: &str, i: usize, last: bool) -> Vec<u8> {
    format!("{id}|data|big|{i}|{}", u8::from(last)).into_bytes()
}

/// 평문 크기 → 조각 형식 암호문 크기
pub fn big_cipher_size(size: usize) -> usize {
    1 + size + big_count(size) * OVER
}

/// 암호문 크기 → 평문 크기(조각 형식 크기가 아니면 None)
pub fn big_plain_size(csize: usize) -> Option<usize> {
    let n = (csize.checked_sub(1)?).div_ceil(BIG_CHUNK + OVER);
    let s = csize.checked_sub(1 + n * OVER)?;
    (n > 0 && s > (n - 1) * BIG_CHUNK && s <= n * BIG_CHUNK).then_some(s)
}

/// 큰 파일 내용 표식: 조각(평문)을 차례로 `add` 하고 `done` 으로 낸다
#[derive(Default)]
pub struct BigMac {
    parts: Vec<u8>,
}

impl BigMac {
    pub fn add(&mut self, plain: &[u8]) {
        self.parts.extend_from_slice(&sha256(plain));
    }

    pub fn done(&self, keys: &Keys) -> String {
        mac_hex(keys, "bigdata", &self.parts)
    }
}

/// 조각 하나 암호화: `[IV 12][암호문 + 태그 16]`
pub fn encrypt_big_chunk(keys: &Keys, nonce: &[u8; IV_LEN], id: &str, index: usize, last: bool, plain: &[u8]) -> Vec<u8> {
    let ct = seal(keys, nonce, plain, &big_aad(id, index, last));
    let mut out = Vec::with_capacity(IV_LEN + ct.len());
    out.extend_from_slice(nonce);
    out.extend_from_slice(&ct);
    out
}

/// 조각 하나 복호화(`[IV 12][암호문 + 태그 16]`)
pub fn decrypt_big_chunk(keys: &Keys, id: &str, index: usize, last: bool, chunk: &[u8]) -> Result<Vec<u8>, CryptoError> {
    if chunk.len() < OVER {
        return Err(CryptoError::Decrypt(BAD_SHAPE));
    }
    open(keys, &chunk[..IV_LEN], &chunk[IV_LEN..], &big_aad(id, index, last))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fast() -> Kdf {
        Kdf { name: "scrypt".to_string(), n: 16, r: 1, p: 1 }
    }

    #[test]
    fn roundtrip_and_tamper() {
        let (header, keys) = create_vault_header("올바른 암호 1234", &[7; 16], &[9; 12], &fast()).unwrap();
        let k2 = open_vault_header("올바른 암호 1234", &header).unwrap();
        assert_eq!(path_id(&keys, "폴더/노트.md"), path_id(&k2, "폴더/노트.md"));
        assert_eq!(open_vault_header("틀림", &header).err(), Some(CryptoError::WrongPassword));
        let id = path_id(&keys, "a.md");
        let blob = encrypt_file(&keys, &[1; 12], &id, b"hello");
        assert_eq!(decrypt_file(&k2, &id, &blob).unwrap(), b"hello");
        assert!(decrypt_file(&k2, &"b".repeat(64), &blob).is_err());
        let mut bad = blob.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(decrypt_file(&k2, &id, &bad).is_err());
        assert_eq!(decrypt_file(&k2, &id, &blob[..10]).err(), Some(CryptoError::Decrypt(BAD_SHAPE)));
        let meta = encrypt_meta(&keys, &[2; 12], &id, "{\"path\":\"a.md\",\"mtime\":5}");
        assert_eq!(decrypt_meta(&k2, &id, &meta).unwrap(), "{\"path\":\"a.md\",\"mtime\":5}");
    }

    #[test]
    fn corrupted_header_is_rejected_apart_from_wrong_password() {
        let (header, keys) = create_vault_header("pw", &[7; 16], &[9; 12], &fast()).unwrap();
        assert_eq!(verify_keys(&keys, &header), Ok(()));
        let bad = |f: &dyn Fn(&mut Header)| {
            let mut h = header.clone();
            f(&mut h);
            h
        };
        let broken = [
            bad(&|h| h.salt.clear()),
            bad(&|h| h.kdf.name = "argon2".to_string()),
            bad(&|h| h.kdf.name = String::new()),
            bad(&|h| h.kdf.n = 0),
            bad(&|h| h.kdf.r = 0),
            bad(&|h| h.kdf.p = 0),
        ];
        for h in &broken {
            // 틀린 암호(WrongPassword)와 구별되는 일반 오류 — 옛 판 `verifyKeys` 의 "볼트 머리가 손상되었습니다"
            assert_eq!(verify_keys(&keys, h).err(), Some(CryptoError::Params(CoreError::new("볼트 머리가 손상되었습니다"))), "{h:?}");
            assert_eq!(open_vault_header("pw", h).err(), Some(CryptoError::Params(CoreError::new("볼트 머리가 손상되었습니다"))));
        }
        // 멀쩡한 머리에 틀린 키는 그대로 WrongPassword
        let (_, other) = create_vault_header("다른 암호", &[7; 16], &[9; 12], &fast()).unwrap();
        assert_eq!(verify_keys(&other, &header).err(), Some(CryptoError::WrongPassword));
    }

    #[test]
    fn keys_are_zeroed_when_dropped() {
        let (_, keys) = create_vault_header("pw", &[7; 16], &[9; 12], &fast()).unwrap();
        assert!(keys.enc.iter().any(|b| *b != 0) && keys.mac.iter().any(|b| *b != 0));
        let mut slot = std::mem::MaybeUninit::new(keys);
        // SAFETY: slot 은 방금 초기화됐고 여기서 한 번만 drop 한다. drop 뒤 같은 자리를 읽어 0 인지 본다(시험 전용)
        unsafe {
            std::ptr::drop_in_place(slot.as_mut_ptr());
            let after = &*slot.as_ptr();
            assert_eq!((after.enc, after.mac), ([0u8; 32], [0u8; 32]));
        }
    }

    #[test]
    fn nfd_and_nfc_paths_share_an_id() {
        let (_, keys) = create_vault_header("pw", &[0; 16], &[0; 12], &fast()).unwrap();
        assert_eq!(path_id(&keys, "한글.md"), path_id(&keys, "\u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af}.md"));
    }

    #[test]
    fn big_sizes_and_chunks() {
        for size in [1usize, 100, BIG_CHUNK - 1, BIG_CHUNK, BIG_CHUNK + 1, 3 * BIG_CHUNK + 5] {
            assert_eq!(big_plain_size(big_cipher_size(size)), Some(size), "{size}");
        }
        assert_eq!(big_plain_size(0), None);
        assert_eq!(big_plain_size(1), None);
        let (_, keys) = create_vault_header("pw", &[0; 16], &[0; 12], &fast()).unwrap();
        let c = encrypt_big_chunk(&keys, &[3; 12], "id", 1, true, b"tail");
        assert_eq!(decrypt_big_chunk(&keys, "id", 1, true, &c).unwrap(), b"tail");
        assert!(decrypt_big_chunk(&keys, "id", 1, false, &c).is_err(), "마지막 여부가 aad 에 묶인다");
        assert!(decrypt_big_chunk(&keys, "id", 2, true, &c).is_err(), "조각 번호가 aad 에 묶인다");
    }
}
