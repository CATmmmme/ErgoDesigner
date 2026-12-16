//! 종단간 암호 — 볼트 암호 → scrypt → AES-256-GCM 키 + HMAC-SHA256 키. 노트 동기화(ErgoNote)와 바이트까지 같은 암호문·경로 표식·내용 표식을 만든다.
//!
//! 출처(복사, 같은 저자·MIT): ErgoNote 저장소 `core/src/crypto.rs`(암호화·복호화·메타·경로 id·내용 표식·볼트 머리)와 `core/src/scrypt.rs`(scrypt 인자 검사·상한·HMAC·SHA-256),
//! 기준 커밋 `a5fc3f1`(2026-11-24). 빼고 옮긴 것: 큰 파일 조각 형식(`BIG_*`·`BigMac`, 할 일 파일은 작다)·PBKDF2·JS 숫자 인자(f64) 검사의 옛 JS 흉내.
//! 바뀐 점: `CoreError` 대신 이 모듈의 `CryptoError`, 난수는 부르는 쪽이 넣는다(`getrandom` 은 `random_bytes`).
//! 또 하나: 볼트 검증 글(`CHECK_TEXT`)은 허브 전용 값이다(R0688 검토 4) — 노트 볼트(`NOTE_CHECK_TEXT`)를 만나면 열지 않고 거절한다.
//! 계약(서버가 모르는 것): 파일 id = HMAC("path\0"+NFC 경로) 64자리 16진 · 내용 표식 = HMAC("data\0"+바이트) · 암호문 `[1][IV 12][암호문+태그]` ·
//! AAD = `<id>|data`(내용) · `<id>|meta`(메타) · 볼트 검사 글 AAD `vault-check`. 이 값들이 바뀌면 노트 서버·옛 자료와 호환되지 않는다.

use std::fmt;

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use unicode_normalization::UnicodeNormalization;
use zeroize::{Zeroize, Zeroizing};

/// 허브 전용 볼트 검증 글(R0688 검토 4) — 노트 서버 주소를 잘못 넣어도 허브가 노트 볼트에 붙어 자료를 올리지 않게 허브 볼트와 노트 볼트를 가려낸다.
/// 운영 서버에 허브 볼트가 아직 없을 때 바꿨다(깨지는 자료 없음). 열쇠 유도(scrypt 인자)·암호문 형식(AES-256-GCM)·AAD `vault-check` 는 노트와 같다.
pub const CHECK_TEXT: &str = "ergohub-todo-vault-check-v1";
/// 노트(ErgoNote)의 볼트 검증 글 — 옛 이름 그대로(이미 암호화된 노트 볼트가 이 글자로 암호를 확인한다). 허브는 이 글자의 볼트를 만나면 거절한다
pub const NOTE_CHECK_TEXT: &str = "odyssey-notes-vault-check-v1";
/// 디자이너 동기화(R0726 4b, `docs/연동.md` 5절)의 볼트 확인문 — 노트·허브·패드 영역이 한 볼트를 같이 쓴다. 옛 노트·허브 판은 이 볼트를 '암호 틀림'으로 열지 못하고,
/// 이 판은 옛 두 볼트(`CHECK_TEXT`·`NOTE_CHECK_TEXT`)를 '다른 앱 자료'로 거절한다.
pub const DESIGNER_CHECK_TEXT: &str = "ergo-designer-vault-check-v1";
/// 알려진 볼트 확인문과 그 앱 이름 — 열린 볼트의 확인문이 이 중 **자기 것이 아닌** 것이면 '암호 틀림'이 아니라 그 앱의 '다른 앱 자료'로 거절한다(R0726 4a: 확인문을 인자로 받게 되면서 목록으로, 4b: 디자이너 확인문을 더함).
pub const KNOWN_CHECK_TEXTS: [(&str, &str); 3] = [(CHECK_TEXT, "ErgoHub"), (NOTE_CHECK_TEXT, "ErgoNote"), (DESIGNER_CHECK_TEXT, "ErgoDesigner")];
pub const FORMAT: u8 = 1;
const IV_LEN: usize = 12;
const TAG_LEN: usize = 16;

// scrypt 인자 상한 — 볼트 머리의 kdf 는 서버가 주는 값이라 조작된 머리로 앱이 얼거나 메모리가 불어나지 않게 막는다(ErgoNote 와 같은 값).
/// 작업 배열 V(N·r·128 바이트) 상한
pub const MAX_V_BYTES: u128 = 128 << 20;
/// 첫 블록 B(p·r·128 바이트) 상한
pub const MAX_B_BYTES: u128 = 16 << 20;
/// 일량 N·r·p 상한(앱 기본 N=32768·r=8·p=1 의 16배)
pub const MAX_WORK: u128 = 1 << 22;

#[derive(Debug, PartialEq, Eq)]
pub enum CryptoError {
    /// 볼트 암호가 맞지 않다
    WrongPassword,
    /// 풀지 못했다(암호·자리가 다르거나 자료가 망가졌다)
    Decrypt(&'static str),
    /// 볼트 머리·kdf 인자가 쓸 수 없다
    Params(&'static str),
    /// 암호는 맞는데 다른 앱(이름)의 볼트다
    OtherApp(&'static str),
}

impl fmt::Display for CryptoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CryptoError::WrongPassword => f.write_str("동기화 암호가 맞지 않아요."),
            CryptoError::Decrypt(m) | CryptoError::Params(m) => f.write_str(m),
            CryptoError::OtherApp(app) => write!(f, "이 서버에는 다른 앱({app})의 자료가 있어요 — 서버 주소가 맞는지 확인해 주세요."),
        }
    }
}

impl std::error::Error for CryptoError {}

const BAD_SHAPE: &str = "암호문 모양이 맞지 않아요.";
const BAD_DECRYPT: &str = "암호를 풀지 못했어요(암호가 다르거나 자료가 망가졌어요).";
const BAD_HEADER: &str = "동기화 머리가 손상되었습니다";

/// 키 도출 인자. 기본은 볼트 기본값(N=32768·r=8·p=1)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kdf {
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

    /// 기기에 보관할 64바이트(내용 키 + 이름 키). 암호 자체가 아니라 이것을 보관한다 — 같은 볼트를 열 수는 있으므로 기기 밖으로 내지 않는다
    pub fn to_bytes(&self) -> Zeroizing<[u8; 64]> {
        let mut out = Zeroizing::new([0u8; 64]);
        out[..32].copy_from_slice(&self.enc);
        out[32..].copy_from_slice(&self.mac);
        out
    }

    pub fn from_bytes(b: &[u8]) -> Option<Keys> {
        if b.len() != 64 {
            return None;
        }
        let mut k = Keys { enc: [0; 32], mac: [0; 32] };
        k.enc.copy_from_slice(&b[..32]);
        k.mac.copy_from_slice(&b[32..]);
        Some(k)
    }
}

/// 볼트 머리(서버에 올려도 되는 것만)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub salt: Vec<u8>,
    /// 검증 블록(암호화된 CHECK_TEXT)
    pub check: Vec<u8>,
    pub kdf: Kdf,
}

pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    // HMAC 은 키 길이 제한이 없다 — new_from_slice 는 실패하지 않는다
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(key).expect("HMAC 키는 길이 제한이 없다");
    mac.update(data);
    mac.finalize().into_bytes().into()
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// 암호 글을 NFKC 로 맞춘다(노트와 같은 암호가 같은 키를 만들게)
pub fn normalize_password(password: &str) -> String {
    password.nfkc().collect()
}

/// 경로를 NFC 로 맞춘다(맥 NFD·윈도 NFC 가 같은 한글 이름에 같은 id)
pub fn normalize_path(path: &str) -> String {
    path.nfc().collect()
}

/// 위 상한 안인지. 곱이 넘치면 상한 밖이다(큰 인자가 감싸 돌아 안으로 보이면 조작된 머리가 통과한다)
pub fn within_limits(n: u64, r: u64, p: u64) -> bool {
    let (n, r, p) = (u128::from(n), u128::from(r), u128::from(p));
    let fits = |a: u128, b: u128, c: u128, max: u128| a.checked_mul(b).and_then(|x| x.checked_mul(c)).is_some_and(|x| x <= max);
    fits(n, r, 128, MAX_V_BYTES) && fits(p, r, 128, MAX_B_BYTES) && fits(n, r, p, MAX_WORK)
}

/// kdf 인자 검사(RFC 7914 §6 + 상한). 통과해야 scrypt 를 돌린다
fn check_kdf(k: &Kdf) -> Result<(), CryptoError> {
    if k.name != "scrypt" || k.n <= 1 || !k.n.is_power_of_two() || k.r == 0 || k.p == 0 || k.n > 1 << 32 {
        return Err(CryptoError::Params(BAD_HEADER));
    }
    if k.r.saturating_mul(k.p) >= 1 << 30 || (k.r < 4 && k.n.trailing_zeros() >= 16 * k.r as u32) {
        return Err(CryptoError::Params(BAD_HEADER));
    }
    if !within_limits(k.n, k.r, k.p) {
        return Err(CryptoError::Params("scrypt 인자가 너무 커서 이 기기에서 계산할 수 없어요"));
    }
    Ok(())
}

pub fn derive_keys(password: &str, salt: &[u8], kdf: &Kdf) -> Result<Keys, CryptoError> {
    check_kdf(kdf)?;
    if salt.is_empty() {
        return Err(CryptoError::Params(BAD_HEADER));
    }
    // 정규화한 암호·scrypt 원자료는 키가 만들어지면 바로 지운다
    let pw = Zeroizing::new(normalize_password(password));
    let params = ::scrypt::Params::new(kdf.n.trailing_zeros() as u8, kdf.r as u32, kdf.p as u32).map_err(|_| CryptoError::Params(BAD_HEADER))?;
    let mut raw = Zeroizing::new([0u8; 64]);
    ::scrypt::scrypt(pw.as_bytes(), salt, &params, &mut *raw).map_err(|_| CryptoError::Params(BAD_HEADER))?;
    let mut keys = Keys { enc: [0u8; 32], mac: [0u8; 32] };
    keys.enc.copy_from_slice(&raw[..32]);
    keys.mac.copy_from_slice(&raw[32..]);
    Ok(keys)
}

/// `[판 1바이트][IV 12바이트][암호문+태그]`. aad 로 자리(파일 id)를 묶는다
pub fn encrypt_bytes(keys: &Keys, nonce: &[u8; IV_LEN], plain: &[u8], aad: &[u8]) -> Vec<u8> {
    // AES-GCM 암호화는 인자 길이 상한(2^36 바이트)을 넘을 때만 실패한다 — 할 일 파일은 작다
    let ct = keys.cipher().encrypt(nonce.into(), Payload { msg: plain, aad }).expect("AES-GCM 암호화는 이 크기에서 실패하지 않는다");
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
    let nonce: &[u8; IV_LEN] = blob[1..1 + IV_LEN].try_into().map_err(|_| CryptoError::Decrypt(BAD_SHAPE))?;
    keys.cipher().decrypt(nonce.into(), Payload { msg: &blob[1 + IV_LEN..], aad }).map_err(|_| CryptoError::Decrypt(BAD_DECRYPT))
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

/// 메타(JSON 글)를 암호화해 base64 로
pub fn encrypt_meta(keys: &Keys, nonce: &[u8; IV_LEN], id: &str, meta_json: &str) -> String {
    B64.encode(encrypt_bytes(keys, nonce, meta_json.as_bytes(), &aad_for(id, "|meta")))
}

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
    create_vault_header_with(password, salt, nonce, kdf, CHECK_TEXT)
}

/// 검증 글을 정해서 만든다 — 허브는 `CHECK_TEXT`, 시험이 노트 볼트를 흉내 낼 때는 `NOTE_CHECK_TEXT`
pub fn create_vault_header_with(password: &str, salt: &[u8; 16], nonce: &[u8; IV_LEN], kdf: &Kdf, check_text: &str) -> Result<(Header, Keys), CryptoError> {
    let keys = derive_keys(password, salt, kdf)?;
    let check = encrypt_bytes(&keys, nonce, check_text.as_bytes(), b"vault-check");
    Ok((Header { salt: salt.to_vec(), check, kdf: kdf.clone() }, keys))
}

/// 암호를 넣어 볼트를 연다. 틀리면 WrongPassword — 아무것도 덮어쓰지 않는다
pub fn open_vault_header(password: &str, header: &Header) -> Result<Keys, CryptoError> {
    open_vault_header_with(password, header, CHECK_TEXT)
}

/// 확인문을 정해서 연다 — 이 글자가 아닌 알려진 확인문의 볼트는 `OtherApp`
pub fn open_vault_header_with(password: &str, header: &Header, check_text: &str) -> Result<Keys, CryptoError> {
    check_header(header)?; // 손상된 머리로 비싼 키 도출을 하지 않는다
    let keys = derive_keys(password, &header.salt, &header.kdf)?;
    verify_keys_with(&keys, header, check_text)?;
    Ok(keys)
}

fn check_header(header: &Header) -> Result<(), CryptoError> {
    if header.salt.is_empty() {
        return Err(CryptoError::Params(BAD_HEADER));
    }
    check_kdf(&header.kdf)
}

/// 이 키가 볼트 머리와 맞는지(동기화 전에 확인 — 틀린 키로 올려 서버를 더럽히지 않게)
pub fn verify_keys(keys: &Keys, header: &Header) -> Result<(), CryptoError> {
    verify_keys_with(keys, header, CHECK_TEXT)
}

pub fn verify_keys_with(keys: &Keys, header: &Header, check_text: &str) -> Result<(), CryptoError> {
    check_header(header)?;
    match decrypt_bytes(keys, &header.check, b"vault-check") {
        Ok(pt) if pt == check_text.as_bytes() => Ok(()),
        Ok(pt) => match KNOWN_CHECK_TEXTS.iter().find(|(t, _)| pt == t.as_bytes()) {
            Some((_, app)) => Err(CryptoError::OtherApp(app)), // 암호는 맞는데 다른 앱의 볼트다
            None => Err(CryptoError::WrongPassword),
        },
        Err(_) => Err(CryptoError::WrongPassword),
    }
}

/// 운영체제 난수. 소금·IV 용
pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).expect("운영체제 난수를 얻지 못했다");
    b
}

pub fn b64_encode(b: &[u8]) -> String {
    B64.encode(b)
}

pub fn b64_decode(s: &str) -> Option<Vec<u8>> {
    B64.decode(s).ok()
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
        assert_eq!(path_id(&keys, "tasks/a.json"), path_id(&k2, "tasks/a.json"));
        assert_eq!(open_vault_header("틀림", &header).err(), Some(CryptoError::WrongPassword));
        let id = path_id(&keys, "a.md");
        let blob = encrypt_file(&keys, &[1; 12], &id, b"hello");
        assert_eq!(decrypt_file(&k2, &id, &blob).unwrap(), b"hello");
        assert!(decrypt_file(&k2, &"b".repeat(64), &blob).is_err(), "AAD 가 자리(id)에 묶인다");
        let mut bad = blob.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(decrypt_file(&k2, &id, &bad).is_err());
        assert_eq!(decrypt_file(&k2, &id, &blob[..10]).err(), Some(CryptoError::Decrypt(BAD_SHAPE)));
        let meta = encrypt_meta(&keys, &[2; 12], &id, "{\"path\":\"a.md\"}");
        assert_eq!(decrypt_meta(&k2, &id, &meta).unwrap(), "{\"path\":\"a.md\"}");
        assert!(decrypt_meta(&k2, &"c".repeat(64), &meta).is_err());
    }

    /// 노트 쪽 정답표(ErgoNote `core/tests/vectors/crypto.json`, 옛 JS 판이 고정 난수로 만든 것, 기준 커밋 a5fc3f1)에서 옮긴 값 — 노트와 바이트까지 같다
    #[test]
    fn contract_matches_ergonote_vectors() {
        let header = Header {
            salt: b64_decode("RnD5aLIj4CvjYp/nRgQRlw==").unwrap(),
            check: b64_decode("AS3YijVTYxh93uODFrOOblImbueswFtZSXc4FxkBDgEh6tIT6NTGZofY0KTkgbfDhwW3WJcLRVFf").unwrap(),
            kdf: Kdf { name: "scrypt".to_string(), n: 16, r: 1, p: 1 },
        };
        // 허브는 노트 볼트를 열지 않는다(허브 전용 검증 글, 검토 4) — 열쇠 유도는 노트와 바이트까지 같다
        assert_eq!(open_vault_header("올바른 암호 1234", &header).err(), Some(CryptoError::OtherApp("ErgoNote")));
        let keys = derive_keys("올바른 암호 1234", &header.salt, &header.kdf).expect("노트와 같은 열쇠가 나온다");
        assert_eq!(&to_hex(&keys.to_bytes()[..]), "5b3a738d5cf82530c459b55cc7d8177999bed60e5a25fef0ace3b057140a6f60ab73aeb0bee7c46a4f9b3f89f3ae17f5757734bce7d64ad670e2ff41c6231bea");
        assert_eq!(path_id(&keys, "a.md"), "e12596c2b4cd667b2e26501dca779587d841bede95ab03d03bbe004268fcc058");
        assert_eq!(path_id(&keys, "한글.md"), "3cfeb6e63c4046cdde0054a2855c3673e06cfb07cc1de4284b3f22c858f7d116");
        assert_eq!(path_id(&keys, "\u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af}.md"), path_id(&keys, "한글.md"), "NFD 도 같은 id");
        assert_eq!(content_mac(&keys, &[0x07]), "e75a86161e33cf255fd1d0cd35a6ddc8eeb768a89f107f6f09adbd6166dcc676");
        assert_eq!(open_vault_header("틀림", &header).err(), Some(CryptoError::WrongPassword));
    }

    #[test]
    fn hub_and_note_vaults_are_told_apart() {
        let (hub, hk) = create_vault_header("pw", &[7; 16], &[9; 12], &fast()).unwrap();
        let (note, nk) = create_vault_header_with("pw", &[7; 16], &[9; 12], &fast(), NOTE_CHECK_TEXT).unwrap();
        assert_eq!(hk.to_bytes()[..], nk.to_bytes()[..], "열쇠 유도는 같다 — 검증 글만 다르다");
        assert!(open_vault_header("pw", &hub).is_ok());
        assert_eq!(open_vault_header("pw", &note).err(), Some(CryptoError::OtherApp("ErgoNote")));
        assert_eq!(open_vault_header("틀림", &note).err(), Some(CryptoError::WrongPassword), "틀린 암호는 노트 볼트인지 알려 주지 않는다");
        assert!(CryptoError::OtherApp("ErgoNote").to_string().contains("다른 앱(ErgoNote)"));
    }

    #[test]
    fn check_text_is_an_argument_and_other_known_texts_are_other_app() {
        let (hub, _) = create_vault_header_with("pw", &[7; 16], &[9; 12], &fast(), CHECK_TEXT).unwrap();
        let (note, _) = create_vault_header_with("pw", &[7; 16], &[9; 12], &fast(), NOTE_CHECK_TEXT).unwrap();
        // 노트 확인문을 '자기 것'으로 주면 노트 볼트가 열리고 허브 볼트가 다른 앱이 된다(기본 인자는 허브 — 위 시험)
        assert!(open_vault_header_with("pw", &note, NOTE_CHECK_TEXT).is_ok());
        assert_eq!(open_vault_header_with("pw", &hub, NOTE_CHECK_TEXT).err(), Some(CryptoError::OtherApp("ErgoHub")));
        // 모르는 확인문의 볼트는 알려 주지 않고 '암호 틀림'이다
        let (unk, _) = create_vault_header_with("pw", &[7; 16], &[9; 12], &fast(), "someone-elses-check").unwrap();
        assert_eq!(open_vault_header_with("pw", &unk, CHECK_TEXT).err(), Some(CryptoError::WrongPassword));
    }

    #[test]
    fn corrupted_or_oversized_headers_are_rejected_without_computing() {
        let (header, _) = create_vault_header("pw", &[7; 16], &[9; 12], &fast()).unwrap();
        let bad = |f: &dyn Fn(&mut Header)| {
            let mut h = header.clone();
            f(&mut h);
            h
        };
        for h in [
            bad(&|h| h.salt.clear()),
            bad(&|h| h.kdf.name = "argon2".to_string()),
            bad(&|h| h.kdf.n = 0),
            bad(&|h| h.kdf.n = 17),
            bad(&|h| h.kdf.r = 0),
            bad(&|h| h.kdf.p = 0),
            bad(&|h| h.kdf.n = 1 << 20), // V 가 1 GiB — 조작된 머리로 메모리가 불어나지 않게
            bad(&|h| h.kdf.p = 1 << 40),
            bad(&|h| {
                h.kdf.n = u64::MAX;
                h.kdf.r = u64::MAX;
            }),
        ] {
            assert!(matches!(open_vault_header("pw", &h), Err(CryptoError::Params(_))), "{h:?}");
        }
        assert!(within_limits(32768, 8, 1) && within_limits(1 << 17, 8, 1) && !within_limits(1 << 18, 8, 1));
    }

    #[test]
    fn keys_roundtrip_through_device_bytes() {
        let (_, keys) = create_vault_header("pw", &[7; 16], &[9; 12], &fast()).unwrap();
        let back = Keys::from_bytes(&keys.to_bytes()[..]).unwrap();
        assert_eq!(path_id(&keys, "a"), path_id(&back, "a"));
        assert!(Keys::from_bytes(&[0; 63]).is_none());
    }
}
