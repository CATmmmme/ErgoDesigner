//! JS 글·정규식 의미를 Rust 에서 같게 맞추는 작은 도구들(YAML·머리말·속성 모듈이 쓴다). R0625 3단계 둘째 묶음.
//! 글은 글 경계 부호(lib.rs `ESC`)로 담긴 UTF-8 이다 — 짝 없는 서로게이트 하나는 `ESC, U+E000+k` 두 글자, 글자 U+FFFE 는 `ESC ESC` 로 쓴다.

use crate::merge3::is_js_space;
use crate::unicode_tables::{LETTER, NUMBER};
use crate::ESC;
use std::sync::OnceLock;

/// JS `String.prototype.trim` 이 지우는 글자(= 정규식 `\s`: 빈칸·줄끝 글자) — 앞뒤
pub(crate) fn trim(s: &str) -> &str {
    s.trim_matches(is_js_space)
}

pub(crate) fn trim_start(s: &str) -> &str {
    s.trim_start_matches(is_js_space)
}

pub(crate) fn trim_end(s: &str) -> &str {
    s.trim_end_matches(is_js_space)
}

/// JS `글.length`(UTF-16 코드 단위 수). 글 경계 부호의 `ESC + 표지` 한 쌍은 짝 없는 서로게이트 한 낱이라 1 로 센다
pub(crate) fn utf16_len(s: &str) -> usize {
    let mut n = 0;
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == ESC {
            it.next();
            n += 1;
        } else {
            n += c.len_utf16();
        }
    }
    n
}

/// 바이트 위치 → JS 글 안의 UTF-16 위치
pub(crate) fn utf16_at(s: &str, byte: usize) -> usize {
    utf16_len(&s[..byte])
}

/// 정규식 `\p{L}`(/u)
pub(crate) fn is_letter(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_alphabetic(); // 흔한 ASCII 는 표를 찾지 않는다
    }
    in_table(LETTER, &LETTER_BMP, c)
}

/// 정규식 `\p{N}`(/u)
pub(crate) fn is_number(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_digit();
    }
    in_table(NUMBER, &NUMBER_BMP, c)
}

/// 기본 다국어 평면(U+0000~FFFF)은 한 번 만든 비트 표(8 KB)로 곧장 찾는다 — 한글처럼 흔한 글자가 이진 탐색을 안 거친다. 그 위는 범위표를 이진 탐색
type Bmp = OnceLock<Box<[u64; 1024]>>;
static LETTER_BMP: Bmp = OnceLock::new();
static NUMBER_BMP: Bmp = OnceLock::new();

fn in_table(t: &'static [(u32, u32)], bmp: &'static Bmp, c: char) -> bool {
    let cp = c as u32;
    if cp < 0x10000 {
        let bits = bmp.get_or_init(|| {
            let mut b = Box::new([0u64; 1024]);
            for &(a, z) in t.iter().filter(|r| r.0 < 0x10000) {
                for x in a..=z.min(0xFFFF) {
                    b[(x >> 6) as usize] |= 1 << (x & 63);
                }
            }
            b
        });
        return bits[(cp >> 6) as usize] >> (cp & 63) & 1 == 1;
    }
    t.binary_search_by(|&(a, b)| {
        if cp < a {
            std::cmp::Ordering::Greater
        } else if cp > b {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Equal
        }
    })
    .is_ok()
}

/// 정규식 `[\u0000-\u001f]` — U+0000~001F 제어 글자(줄바꿈 포함)가 있나
pub(crate) fn has_control(s: &str) -> bool {
    s.bytes().any(|b| b < 0x20)
}

/// JS `Number.prototype.toString`(수 → 글). 무한·NaN 도 JS 글 그대로
pub(crate) fn number_to_string(x: f64) -> String {
    if x.is_nan() {
        "NaN".into()
    } else if x.is_infinite() {
        if x > 0.0 { "Infinity".into() } else { "-Infinity".into() }
    } else {
        crate::merge3::js_number(x)
    }
}

/// JSON 으로 쓸 수 글(-0 은 `-0` 으로 — 읽는 쪽이 -0 으로 되살린다)
pub(crate) fn number_json(x: f64, out: &mut String) {
    if x == 0.0 && x.is_sign_negative() {
        out.push_str("-0");
    } else if x.is_finite() {
        out.push_str(&crate::merge3::js_number(x));
    } else {
        // 읽기가 만든 값에는 없다(유한만 나온다). 방어: JSON 에 못 쓰므로 null
        out.push_str("null");
    }
}
