//! 폰 웹이 `phone_report` 로 보내는 글을 logcat 한 줄로 만든다 — 같은 웹뷰의 어느 iframe 이든 부를 수 있어(B1) 길이를 자르고 줄바꿈·제어 문자를 걸러
//! 가짜 logcat 줄(`\n[phone] 가짜 …`)을 못 심게 한다(결함 찾기 2회차 4번). 안드로이드에서만 쓰지만 순수 함수라 데스크톱 시험으로 지킨다.

/// 제어 문자(줄바꿈·탭·ESC·U+0085·U+2028·U+2029 포함)는 `?` 로 바꾸고 `max` 글자에서 자른다
pub fn clean(s: &str, max: usize) -> String {
    let mut out: String = s.chars().take(max).map(|c| if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') { '?' } else { c }).collect();
    if s.chars().count() > max {
        out.push('…');
    }
    out
}

/// logcat 한 줄: `[phone] <태그> <자료>` — 태그 64 글자·자료 2000 글자
pub fn line(tag: &str, data: &str) -> String {
    format!("[phone] {} {}", clean(tag, 64), clean(data, 2000))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_cannot_forge_a_second_logcat_line() {
        let l = line("t\n[phone] 가짜 줄\r\u{1b}[31m", "{\"a\":\"x\"}\n[phone] 또 가짜\u{2028}끝");
        assert_eq!(l.lines().count(), 1, "한 줄이어야 한다: {l:?}");
        assert!(!l.chars().any(|c| c.is_control()), "{l:?}");
        assert!(l.starts_with("[phone] t?[phone] 가짜 줄??[31m "), "{l:?}");
    }

    #[test]
    fn long_text_is_cut_by_chars_not_bytes() {
        assert_eq!(clean(&"가".repeat(70), 64).chars().count(), 65);
        assert_eq!(clean("짧다", 64), "짧다");
        assert_eq!(clean(&"a".repeat(2000), 2000), "a".repeat(2000), "딱 상한이면 자르지 않는다");
    }
}
