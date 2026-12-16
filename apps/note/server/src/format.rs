//! 저장·응답 형식 정의 — 파이썬 서버(`sync_server.py`)와 바이트까지 같게 쓰는 부분을 모아 둔다.
//!
//! 나중에 노트 순수 논리를 Rust 로 옮길 때(3단계) 같은 암호·형식 코드를 나눠 쓸 수 있게 서버 본체(저장소·HTTP)와 가른다.
//! 파이썬 `json.dumps` 의 출력 모양(구분자·`ensure_ascii`·`indent`), `check_id`·`check_b64` 의 판정, 장치 이름 정리,
//! 조각 형식 크기 계산이 여기 있다.

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;

pub const APP_VERSION: &str = "0.1.0";
pub const MAX_BODY: i128 = 64 * 1024 * 1024;
pub const MAX_PAIR_BODY: i128 = 4096;
pub const MAX_META: usize = 4096;
/// 20MB 넘는 파일(web/js/vaultcrypto.js 큰 파일 절): 작은 형식 암호문 = 평문 + 29 바이트, 이보다 크면 조각 형식(평문 8MiB 조각마다 +28)
pub const BIG_MIN: i64 = 20 * 1024 * 1024 + 29;
pub const BIG_CHUNK: i128 = 8 * 1024 * 1024;
pub const BIG_OVER: i128 = 12 + 16;
pub const BIG_FORMAT: u8 = 2;
pub const MAX_BIG: i128 = 100 * 1024 * 1024 * 1024; // [AI 제안] 파일 하나 상한 — 100GiB (파이썬 서버와 같은 값)
pub const MIN_FREE: i128 = 1024 * 1024 * 1024; // [AI 제안] 올리기 뒤에도 남겨 둘 빈 공간 — 1GiB
pub const UPLOAD_TTL: f64 = 86400.0; // [AI 제안] 끊긴 올리기 임시 파일을 지우는 나이(초) — 24시간
pub const STREAM_PIECE: usize = 1024 * 1024;
pub const HIST_KEYS: [&str; 7] = ["version", "time", "size", "deleted", "hmac", "device", "meta"];
pub const CODE_TTL: f64 = 300.0;
pub const CODE_MAX_TRIES: u32 = 5;
pub const IP_PAIR_FAILS: usize = 5;
pub const IP_PAIR_LOCK: f64 = 900.0;
pub const LOOPBACK: [&str; 3] = ["127.0.0.1", "::1", "localhost"];
/// 주소별 틀린 횟수·속도 제한 통 표가 이 수를 넘으면 오래된 것부터 치운다(새 주소마다 표가 끝없이 커지지 않게) — 파이썬 `TRACK_MAX`
pub const TRACK_MAX: usize = 4096;
/// 자료 폴더 잠금 파일 — 서버(파이썬·Rust 판)가 도는 동안 배타 잠금(유닉스 flock·윈도 LockFileEx)을 쥔다
pub const LOCK_NAME: &str = "server.lock";
pub const CSP: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self' blob: data:; \
font-src 'self'; connect-src 'self'; media-src 'self' blob:; object-src 'none'; frame-src 'none'; base-uri 'none'; \
form-action 'none'; frame-ancestors 'none'";

pub type Obj = Map<String, Value>;

// ---------- json.dumps 와 같은 출력 ----------

/// 파이썬 `json.dumps(obj, separators=..., ensure_ascii=..., indent=...)` 의 출력 모양
#[derive(Clone, Copy)]
pub struct Style {
    pub ensure_ascii: bool,
    pub item_sep: &'static str,
    pub key_sep: &'static str,
    pub indent: Option<usize>,
}

impl Style {
    /// `json.dumps(obj)` — 구분자 `, ` `: `, 한글은 \uXXXX (vault.json·올리기 세션 파일)
    pub const DEFAULT: Style = Style { ensure_ascii: true, item_sep: ", ", key_sep: ": ", indent: None };
    /// `json.dumps(obj, separators=(",", ":"))` — state.json
    pub const COMPACT: Style = Style { ensure_ascii: true, item_sep: ",", key_sep: ":", indent: None };
    /// `json.dumps(obj, ensure_ascii=False)` — HTTP 응답
    pub const RESPONSE: Style = Style { ensure_ascii: false, item_sep: ", ", key_sep: ": ", indent: None };
    /// `json.dumps(obj, ensure_ascii=False, indent=1)` — devices.json
    pub const DEVICES: Style = Style { ensure_ascii: false, item_sep: ",", key_sep: ": ", indent: Some(1) };
}

pub fn dumps(v: &Value, st: Style) -> String {
    let mut out = String::new();
    write_value(&mut out, v, st, 0);
    out
}

fn newline(out: &mut String, st: Style, level: usize) {
    if let Some(n) = st.indent {
        out.push('\n');
        for _ in 0..n * level {
            out.push(' ');
        }
    }
}

pub fn write_value(out: &mut String, v: &Value, st: Style, level: usize) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            let _ = write!(out, "{n}");
        }
        Value::String(s) => write_str(out, s, st.ensure_ascii),
        Value::Array(a) => {
            if a.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(st.item_sep);
                }
                newline(out, st, level + 1);
                write_value(out, x, st, level + 1);
            }
            newline(out, st, level);
            out.push(']');
        }
        Value::Object(m) => write_obj(out, m, st, level),
    }
}

pub fn write_obj(out: &mut String, m: &Obj, st: Style, level: usize) {
    if m.is_empty() {
        out.push_str("{}");
        return;
    }
    out.push('{');
    for (i, (k, x)) in m.iter().enumerate() {
        if i > 0 {
            out.push_str(st.item_sep);
        }
        newline(out, st, level + 1);
        write_str(out, k, st.ensure_ascii);
        out.push_str(st.key_sep);
        write_value(out, x, st, level + 1);
    }
    newline(out, st, level);
    out.push('}');
}

pub fn write_str(out: &mut String, s: &str, ensure_ascii: bool) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            // ensure_ascii 는 ' '..='~' 밖을 모두 \uXXXX 로 쓴다(DEL 포함). 아니면 그대로
            c if ensure_ascii && !(' '..='~').contains(&c) => {
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    let _ = write!(out, "\\u{:04x}", u);
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

// ---------- 값 검사 ----------

/// 파이썬 `^[0-9a-f]{64}$` 와 `re.match` — `$` 는 끝의 개행 하나 앞에도 맞는다(그래서 개행 하나가 붙은 id 도 통과, 그대로 옮김)
pub fn id_ok(s: &str) -> bool {
    let b = s.as_bytes();
    let body = match b.len() {
        64 => b,
        65 if b[64] == b'\n' => &b[..64],
        _ => return false,
    };
    body.iter().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

/// 파이썬 `re.fullmatch(r"[0-9a-f]{32}", s)` — 올리기 번호(개행 예외 없음)
pub fn upload_id_ok(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

/// `base64.b64decode(text, validate=True)` 가 통과하는 글인가 — 알파벳 밖 글자·잘못된 채움(=)·4의 배수가 아닌 길이는 거절
pub fn b64_ok(text: &str) -> bool {
    let b = text.as_bytes();
    if !b.len().is_multiple_of(4) {
        return false;
    }
    let pad = b.iter().rev().take_while(|c| **c == b'=').count();
    if pad > 2 {
        return false;
    }
    b[..b.len() - pad].iter().all(|c| c.is_ascii_alphanumeric() || *c == b'+' || *c == b'/')
}

pub const MSG_B64: &str = "암호화된 값이 올바르지 않습니다";

/// `check_b64(text, limit)` — 글자 수(코드 포인트)가 limit 을 넘거나 base64 가 아니면 Err
pub fn check_b64(text: &str, limit: usize) -> Result<(), &'static str> {
    if text.chars().count() > limit || !b64_ok(text) {
        return Err(MSG_B64);
    }
    Ok(())
}

pub fn sanitize_device_name(name: &str) -> String {
    const BAD: &str = "<>:\"|?*\\/()[]#^";
    let cleaned: String = name.chars().filter(|c| !BAD.contains(*c) && (*c as u32) >= 32).collect();
    let cleaned = cleaned.trim();
    let cut: String = cleaned.chars().take(32).collect();
    let cut = cut.trim();
    if cut.is_empty() {
        "기기".to_string()
    } else {
        cut.to_string()
    }
}

/// 조각 형식 암호문 크기 → 평문 크기(조각 형식 크기가 아니면 -1). vaultcrypto.js bigPlainSize 와 같다
pub fn big_plain_size(csize: i128) -> i128 {
    let d = BIG_CHUNK + BIG_OVER;
    let x = csize - 1;
    let n = -((-x).div_euclid(d));
    let s = csize - 1 - n * BIG_OVER;
    if n > 0 && (n - 1) * BIG_CHUNK < s && s <= n * BIG_CHUNK {
        s
    } else {
        -1
    }
}

// ---------- 파이썬 흉내(오류 글·정수 읽기) ----------

/// 파이썬 `repr(str)` 의 근사 — 오류 메시지(`invalid literal for int() ...`)에만 쓴다
pub fn py_repr(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::new();
    out.push(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                let _ = write!(out, "\\x{:02x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

/// 파이썬 `int(text)` — 앞뒤 공백·부호·숫자 사이 밑줄을 받는다. 너무 큰 수는 i128 끝값으로 눌러 둔다(비교에만 쓰임)
/// 파이썬 `int()` 가 받는 십진 숫자(유니코드 Nd — 전각 숫자 등). 영 자리 코드 포인트마다 10개가 이어진다(파이썬 unicodedata 16.0.0 에서 뽑음)
const ND_ZEROS: &[u32] = &[0x30, 0x660, 0x6F0, 0x7C0, 0x966, 0x9E6, 0xA66, 0xAE6, 0xB66, 0xBE6, 0xC66, 0xCE6, 0xD66, 0xDE6, 0xE50, 0xED0, 0xF20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946, 0x19D0, 0x1A80, 0x1A90, 0x1B50, 0x1BB0, 0x1C40, 0x1C50, 0xA620, 0xA8D0, 0xA900, 0xA9D0, 0xA9F0, 0xAA50, 0xABF0, 0xFF10, 0x104A0, 0x10D30, 0x10D40, 0x11066, 0x110F0, 0x11136, 0x111D0, 0x112F0, 0x11450, 0x114D0, 0x11650, 0x116C0, 0x116D0, 0x116DA, 0x11730, 0x118E0, 0x11950, 0x11BF0, 0x11C50, 0x11D50, 0x11DA0, 0x11F50, 0x16130, 0x16A60, 0x16AC0, 0x16B50, 0x16D70, 0x1CCF0, 0x1D7CE, 0x1D7D8, 0x1D7E2, 0x1D7EC, 0x1D7F6, 0x1E140, 0x1E2F0, 0x1E4F0, 0x1E5F1, 0x1E950, 0x1FBF0];

fn py_digit(c: char) -> Option<u32> {
    if c.is_ascii_digit() {
        return c.to_digit(10);
    }
    let u = c as u32;
    ND_ZEROS.iter().find(|z| (**z..**z + 10).contains(&u)).map(|z| u - z)
}

pub fn py_int(text: &str) -> Result<i128, String> {
    let err = || format!("invalid literal for int() with base 10: {}", py_repr(text));
    let t = text.trim();
    let (neg, digits) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    if digits.is_empty() || digits.starts_with('_') || digits.ends_with('_') || digits.contains("__") {
        return Err(err());
    }
    let mut v: i128 = 0;
    for c in digits.chars() {
        if c == '_' {
            continue;
        }
        let d = py_digit(c).ok_or_else(err)? as i128;
        v = v.saturating_mul(10).saturating_add(d);
    }
    Ok(if neg { -v } else { v })
}

/// `int(x or 0)` — 값이 없거나 빈 글이면 0
pub fn py_int_or0(v: Option<&str>) -> Result<i128, String> {
    match v {
        None | Some("") => Ok(0),
        Some(s) => py_int(s),
    }
}

/// 파이썬 `bool(x)` — json 값의 참·거짓
pub fn py_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

// ---------- 해시·무작위 ----------

pub fn sha256_hex(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

pub fn hex(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() * 2);
    for x in b {
        let _ = write!(s, "{x:02x}");
    }
    s
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).expect("운영체제 난수를 못 읽었어요");
    b
}

pub fn token_hex<const N: usize>() -> String {
    hex(&random_bytes::<N>())
}

/// `secrets.token_urlsafe(32)` — 무작위 32바이트의 base64url(채움 없음, 43자)
pub fn token_urlsafe_32() -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let b = random_bytes::<32>();
    let mut out = String::with_capacity(43);
    for ch in b.chunks(3) {
        let n = (ch[0] as u32) << 16 | (*ch.get(1).unwrap_or(&0) as u32) << 8 | *ch.get(2).unwrap_or(&0) as u32;
        let k = ch.len() + 1;
        for i in 0..k {
            out.push(A[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    out
}

/// `secrets.randbelow(n)` — 편향 없이(버림 추출)
pub fn randbelow(n: u32) -> u32 {
    let zone = u32::MAX - (u32::MAX % n + 1) % n;
    loop {
        let v = u32::from_le_bytes(random_bytes::<4>());
        if v <= zone {
            return v % n;
        }
    }
}

/// `hmac.compare_digest` — 길이가 같을 때 걸리는 시간이 내용에 달리지 않게
pub fn compare_digest(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut d = 0u8;
    for (x, y) in a.iter().zip(b) {
        d |= x ^ y;
    }
    d == 0
}

// ---------- 시각 ----------

/// `datetime.fromtimestamp(ts).strftime("%Y-%m-%d %H:%M")` — 서버 PC 의 현지 시각
pub fn now_text(ts: f64) -> String {
    use chrono::{Local, TimeZone};
    let secs = ts.floor() as i64;
    match Local.timestamp_opt(secs, 0).single() {
        Some(t) => t.format("%Y-%m-%d %H:%M").to_string(),
        None => String::new(),
    }
}

/// 파이썬 `str(x)` 의 근사 — 등록 코드(6자리 숫자) 맞춤에만 쓴다. 정수·글은 그대로, 그 밖은 6자리 숫자가 될 수 없는 글
pub fn py_str_for_code(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) if n.is_i64() || n.is_u64() => {
            if n.as_i64() == Some(0) {
                String::new()
            } else {
                n.to_string()
            }
        }
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => String::new(),
        Some(Value::Bool(true)) => "True".into(),
        Some(Value::Array(a)) if a.is_empty() => String::new(),
        Some(Value::Object(o)) if o.is_empty() => String::new(),
        Some(_) => "<json>".into(),
    }
}

/// `host[:port]` 가 서버 PC 의 루프백 이름인가 — `127.0.0.1`·`localhost`·`[::1]`(대소문자 무시), 포트는 ASCII 숫자 1~5자리. 파이썬 `LOOPBACK_HOST_RE`
pub fn is_loopback_authority(s: &str) -> bool {
    let (name, rest) = if s.starts_with('[') {
        match s.find(']') {
            Some(i) => s.split_at(i + 1),
            None => return false,
        }
    } else {
        match s.find(':') {
            Some(i) => s.split_at(i),
            None => (s, ""),
        }
    };
    if !(name.eq_ignore_ascii_case("127.0.0.1") || name.eq_ignore_ascii_case("localhost") || name == "[::1]") {
        return false;
    }
    match rest.strip_prefix(':') {
        None => rest.is_empty(),
        Some(port) => (1..=5).contains(&port.len()) && port.bytes().all(|b| b.is_ascii_digit()),
    }
}

/// `Origin` 이 루프백 출처(`http(s)://루프백 이름[:포트]`)인가. 파이썬 `LOOPBACK_ORIGIN_RE`
pub fn is_loopback_origin(s: &str) -> bool {
    let rest = ["https://", "http://"].iter().find_map(|p| s.get(..p.len()).filter(|h| h.eq_ignore_ascii_case(p)).map(|_| &s[p.len()..]));
    rest.is_some_and(is_loopback_authority)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dumps_matches_python_styles() {
        // 표본은 python3 json.dumps 출력(아래 값이 파이썬 실측)
        let v = json!({"a": [1, {"b": "한\u{7f}😀\n"}], "c": null, "d": {}, "e": []});
        assert_eq!(dumps(&v, Style::DEFAULT), r#"{"a": [1, {"b": "\ud55c\u007f\ud83d\ude00\n"}], "c": null, "d": {}, "e": []}"#);
        assert_eq!(dumps(&v, Style::COMPACT), r#"{"a":[1,{"b":"\ud55c\u007f\ud83d\ude00\n"}],"c":null,"d":{},"e":[]}"#);
        let w = json!({"a": [1, {"b": "한"}], "d": {}, "e": []});
        assert_eq!(dumps(&w, Style::DEVICES), "{\n \"a\": [\n  1,\n  {\n   \"b\": \"한\"\n  }\n ],\n \"d\": {},\n \"e\": []\n}");
        assert_eq!(dumps(&json!({"x": "한\u{7f}"}), Style::RESPONSE), "{\"x\": \"한\u{7f}\"}");
    }

    #[test]
    fn id_check_keeps_python_trailing_newline_quirk() {
        let a = "a".repeat(64);
        assert!(id_ok(&a));
        assert!(id_ok(&format!("{a}\n")));
        assert!(!id_ok(&format!("{a}\n\n")));
        assert!(!id_ok(&"A".repeat(64)));
        assert!(!id_ok(&"a".repeat(63)));
        assert!(!id_ok("../x"));
        assert!(upload_id_ok(&"0".repeat(32)));
        assert!(!upload_id_ok(&format!("{}\n", "0".repeat(32))));
    }

    #[test]
    fn b64_rules_match_binascii_strict() {
        for ok in ["", "c2FsdA==", "QQ==", "QUI=", "QUJD"] {
            assert!(b64_ok(ok), "{ok}");
        }
        for bad in ["not base64 !!", "Q", "QQ=", "====", "QQ===", "QQ=Q", "=QQ=", "QQ\n=="] {
            assert!(!b64_ok(bad), "{bad}");
        }
        assert!(check_b64(&"A".repeat(4097), 4096).is_err());
    }

    #[test]
    fn python_like_int() {
        assert_eq!(py_int(" 12 "), Ok(12));
        assert_eq!(py_int("-3"), Ok(-3));
        assert_eq!(py_int("1_000"), Ok(1000));
        assert_eq!(py_int("abc"), Err("invalid literal for int() with base 10: 'abc'".into()));
        assert!(py_int("1__0").is_err() && py_int("_1").is_err() && py_int("").is_err() && py_int("1.5").is_err());
        assert_eq!(py_int(&"9".repeat(60)), Ok(i128::MAX));
        assert_eq!(py_int_or0(Some("")), Ok(0));
        assert_eq!(py_repr("it's"), "\"it's\"");
    }

    #[test]
    fn big_size_formula() {
        let plain: i128 = 21 * 1024 * 1024 + 3;
        let n = (plain + BIG_CHUNK - 1) / BIG_CHUNK;
        assert_eq!(big_plain_size(1 + plain + n * BIG_OVER), plain);
        assert_eq!(big_plain_size(1 + 3 * (BIG_CHUNK + BIG_OVER) + 10), -1);
        // 1000 바이트는 꼴만 보면 조각 하나(971)로 읽힌다 — 큰 파일이 아님은 upload_start 가 BIG_MIN 으로 먼저 거른다
        assert_eq!(big_plain_size(1000), 971);
    }

    #[test]
    fn device_name_and_tokens() {
        assert_eq!(sanitize_device_name("  내 [폰]/#1 "), "내 폰1");
        assert_eq!(sanitize_device_name("???"), "기기");
        assert_eq!(sanitize_device_name(&"가".repeat(40)).chars().count(), 32);
        assert_eq!(token_urlsafe_32().len(), 43);
        assert_eq!(token_hex::<8>().len(), 16);
        assert!(randbelow(1_000_000) < 1_000_000);
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert!(compare_digest(b"ab", b"ab") && !compare_digest(b"ab", b"ac") && !compare_digest(b"a", b"ab"));
    }

    // 파이썬 HttpTests.test_pair_code_checks_host_and_origin 의 같은 표
    #[test]
    fn loopback_host_and_origin() {
        for ok in ["127.0.0.1:8790", "127.0.0.1", "localhost:8790", "LocalHost:80", "[::1]:8790", "[::1]"] {
            assert!(is_loopback_authority(ok), "{ok}");
        }
        for bad in ["evil.example:8790", "evil.example", "127.0.0.1.evil.example", "localhost.evil.example:80", "127.0.0.1:8790@evil.example", "[::1", "127.0.0.1:8790x", "", "127.0.0.1:", "127.0.0.1:123456", "localhoſt", "127.0.0.1:١٢٣"] {
            assert!(!is_loopback_authority(bad), "{bad}");
        }
        for ok in ["http://127.0.0.1:8790", "http://localhost", "http://[::1]:3000", "HTTPS://LOCALHOST:1"] {
            assert!(is_loopback_origin(ok), "{ok}");
        }
        for bad in ["http://evil.example", "null", "", "http://127.0.0.1.evil.example", "http://127.0.0.1@evil.example", "file://", "chrome-extension://abc", "ftp://127.0.0.1", "127.0.0.1"] {
            assert!(!is_loopback_origin(bad), "{bad}");
        }
    }

    // ---- 파이썬 `bool(x)` 값 변환 — 표본은 python3 실측 ----
    #[test]
    fn python_truthy() {
        for falsy in [json!(null), json!(false), json!(0), json!(0.0), json!(""), json!([]), json!({})] {
            assert!(!py_truthy(&falsy), "{falsy}");
        }
        for truthy in [json!(true), json!(1), json!(-0.5), json!(" "), json!([0]), json!({"a": 0})] {
            assert!(py_truthy(&truthy), "{truthy}");
        }
    }
}
