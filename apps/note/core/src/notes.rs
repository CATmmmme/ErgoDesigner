//! 노트 글자 수 — `web/js/links.js` 의 `wordCount` Rust 판(R0625 3단계 셋째 묶음).
//! 글은 UTF-16 코드 단위(`&[u16]`)로 받아 짝 없는 서로게이트도 JS 와 같이 한 단위로 센다.
//! 링크·태그·제목·코드 가림·parseNote 도 같은 방식으로 이식해 차분 450만 건 어긋남 0 을 확인했지만, 실측에서 옛 JS 정규식보다 느려 JS 에 남겼다(전체 이식은 커밋 aa4bf36, 설명은 docs/설계도.md).

use crate::jsstr::{is_letter, is_number};

const NL: u16 = b'\n' as u16;
const CR: u16 = b'\r' as u16;

/// 코드 포인트 하나와 그 길이(UTF-16 단위). 짝 없는 서로게이트는 그 단위 하나
#[inline]
fn cp_at(s: &[u16], i: usize) -> (u32, usize) {
    let c = s[i];
    if (0xD800..0xDC00).contains(&c) && i + 1 < s.len() && (0xDC00..0xE000).contains(&s[i + 1]) {
        (0x10000 + (((c as u32) - 0xD800) << 10) + (s[i + 1] as u32 - 0xDC00), 2)
    } else {
        (c as u32, 1)
    }
}

/// 정규식 `[\p{L}\p{N}]` 한 글자인가
fn is_ln(cp: u32) -> bool {
    char::from_u32(cp).is_some_and(|c| is_letter(c) || is_number(c))
}

/// 단어·글자 수(머리말 제외). 단어는 옛 `/[\p{L}\p{N}]+(?:['’_\-.][\p{L}\p{N}]+)*/gu` 맞춤 수, 글자는 공백 포함·줄바꿈(\r\n 한 쌍 또는 \n) 제외
pub fn word_count(text: &[u16], fm_end: usize) -> (usize, usize) {
    let body = &text[fm_end.min(text.len())..];
    let sep = |u: u16| u == b'\'' as u16 || u == 0x2019 || u == b'_' as u16 || u == b'-' as u16 || u == b'.' as u16;
    let mut words = 0;
    let mut i = 0;
    while i < body.len() {
        let (cp, n) = cp_at(body, i);
        if !is_ln(cp) {
            i += n;
            continue;
        }
        i += n;
        loop {
            while i < body.len() {
                let (c, m) = cp_at(body, i);
                if !is_ln(c) {
                    break;
                }
                i += m;
            }
            if i < body.len() && sep(body[i]) && i + 1 < body.len() && is_ln(cp_at(body, i + 1).0) {
                i += 1;
                continue;
            }
            break;
        }
        words += 1;
    }
    let mut removed = 0;
    for (k, &u) in body.iter().enumerate() {
        if u == NL {
            removed += 1 + usize::from(k > 0 && body[k - 1] == CR);
        }
    }
    (words, body.len() - removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn word_count_counts_like_the_regex() {
        let t = u("안녕 hello-world it's 3.14 a_b\r\nx\n");
        assert_eq!(word_count(&t, 0), (6, "안녕 hello-world it's 3.14 a_bx".encode_utf16().count()));
    }

    #[test]
    fn word_count_skips_the_head_and_handles_lone_surrogates() {
        let t = u("---\na: b\n---\nx y");
        assert_eq!(word_count(&t, 13), (2, 3));
        // 짝 없는 서로게이트는 글자도 낱말도 아니고 한 단위로 센다
        assert_eq!(word_count(&[0xD83D, 0x61, 0xDE00], 0), (1, 3));
        // 서로게이트 한 쌍(😀)은 \p{L}·\p{N} 이 아니다, 𝟘(수학 숫자 영, U+1D7D8)은 \p{N}
        assert_eq!(word_count(&u("😀 𝟘"), 0), (1, 5));
    }
}
