//! `repr(str)` — 따옴표 고르기와 이스케이프. 한글 같은 인쇄 가능한 글자는 그대로 둔다.
//!
//! 인쇄 가능 여부는 파이썬 `str.isprintable()` 의 표(`unitables`, 쓰는 파이썬의 유니코드 데이터)를 쓴다.

use crate::unitables::NONPRINTABLE;

/// 파이썬 `str.isprintable()` 이 글자 하나에 대해 참인지.
pub fn is_printable(c: char) -> bool {
    let cp = c as u32;
    let i = NONPRINTABLE.partition_point(|&(_, hi)| hi < cp);
    !NONPRINTABLE.get(i).is_some_and(|&(lo, _)| lo <= cp)
}

/// `repr(s)` 와 같은 글자. (`{s!r}`)
pub fn repr_str(s: &str) -> String {
    let has_single = s.contains('\'');
    let has_double = s.contains('"');
    let quote = if has_single && !has_double { '"' } else { '\'' };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(quote);
    for c in s.chars() {
        match c {
            _ if c == quote || c == '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            ' '..='~' => out.push(c),
            _ if (c as u32) <= 0x7F => out.push_str(&format!("\\x{:02x}", c as u32)),
            _ if is_printable(c) => out.push(c),
            _ => {
                let cp = c as u32;
                if cp < 0x100 {
                    out.push_str(&format!("\\x{cp:02x}"));
                } else if cp < 0x1_0000 {
                    out.push_str(&format!("\\u{cp:04x}"));
                } else {
                    out.push_str(&format!("\\U{cp:08x}"));
                }
            }
        }
    }
    out.push(quote);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_and_escapes() {
        assert_eq!(repr_str("abc"), "'abc'");
        assert_eq!(repr_str("it's"), "\"it's\"");
        assert_eq!(repr_str("say \"hi\""), "'say \"hi\"'");
        assert_eq!(repr_str("a'b\"c"), "'a\\'b\"c'");
        assert_eq!(repr_str("한글 mm²·min⁻¹"), "'한글 mm²·min⁻¹'");
        assert_eq!(repr_str("a\tb\n\\"), "'a\\tb\\n\\\\'");
        assert_eq!(
            repr_str("\u{1}\u{7f}\u{a0}\u{ad}\u{200b}\u{e000}"),
            "'\\x01\\x7f\\xa0\\xad\\u200b\\ue000'"
        );
        assert_eq!(repr_str("\u{10ffff}"), "'\\U0010ffff'");
    }
}
