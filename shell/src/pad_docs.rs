//! 패드 문서 목록의 몫(`links::recent_pad_docs` 가 쓰는 훑기·글자 규칙).
//! 폴더 훑기·문서 확장자·링크 글자 규칙·폴더 안 경로 검사만 — 답의 꼴(`uri`·`rel`)은 부르는 쪽이 만든다.
use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

/// 훑는 깊이·항목 수 상한(끊긴 네트워크 폴더·거대한 폴더가 붙잡지 않게)
const SCAN_DEPTH: usize = 4;
const SCAN_ITEMS: usize = 5000;
/// 목록 한 번에 돌려주는 문서 수의 상한
pub const RECENT_MAX: usize = 30;

/// 그대로 둘 글자는 `A-Za-z0-9-._~` 뿐(RFC 3986 의 비예약 글자 — 링크 글자 규칙)
pub const KEEP: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');

/// 한 토막 퍼센트 인코딩
pub fn enc(s: &str) -> String {
    utf8_percent_encode(s, KEEP).to_string()
}

/// 패드 문서 확장자 — 계산서 `.odpad`·프로젝트 보드 `.odboard`·옛 `.mdproj`(허브 `padarea::DOC_EXTS` 와 같은 셋)
pub fn is_pad_doc(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| ["odpad", "odboard", "mdproj"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// 최근 목록의 `kind` — 확장자 그대로(`odpad`·`odboard`·`mdproj`), 모르면 `odpad`
pub fn kind_of(rel: &str) -> &'static str {
    let lower = rel.to_ascii_lowercase();
    if lower.ends_with(".mdproj") {
        "mdproj"
    } else if lower.ends_with(".odboard") {
        "odboard"
    } else {
        "odpad"
    }
}

/// 폴더 안 패드 문서(`.odboard`·`.mdproj`)를 (수정 시각, 경로) 로 — 최근 순(같으면 경로 순). 패드가 더 열지 않는 옛 계산서 `.odpad`·숨김 폴더(`.ergo` 등)와 바로 가기(심볼릭 링크)는 훑지 않는다.
pub fn scan(folder: &Path) -> Vec<(SystemTime, PathBuf)> {
    let mut found: Vec<(SystemTime, PathBuf)> = Vec::new();
    let mut stack = vec![(folder.to_path_buf(), 0usize)];
    let mut seen = 0usize;
    'scan: while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            seen += 1;
            if seen > SCAN_ITEMS {
                break 'scan;
            }
            let name = e.file_name();
            let Some(n) = name.to_str().filter(|n| !n.starts_with('.')) else { continue };
            let Ok(ft) = e.file_type() else { continue }; // 링크를 따라가지 않는다
            if ft.is_dir() {
                if depth < SCAN_DEPTH {
                    stack.push((e.path(), depth + 1));
                }
            } else if ft.is_file() && is_pad_doc(n) && kind_of(n) != "odpad" {
                if let Ok(m) = e.metadata().and_then(|m| m.modified()) {
                    found.push((m, e.path()));
                }
            }
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_boards_count_as_pad_documents() {
        for ok in ["a.odpad", "b/보드.odboard", "C.ODBOARD", "p.mdproj"] {
            assert!(is_pad_doc(ok), "{ok}");
        }
        for no in ["a.odboard.journal", "a.odboardz", "a.md", "a.odboard.bak", "odboard"] {
            assert!(!is_pad_doc(no), "{no}");
        }
        assert_eq!((kind_of("a.odpad"), kind_of("b/보드.ODBOARD"), kind_of("p.mdproj")), ("odpad", "odboard", "mdproj"));
    }

    #[test]
    fn enc_keeps_only_unreserved() {
        assert_eq!(enc("계산서 1.odpad"), "%EA%B3%84%EC%82%B0%EC%84%9C%201.odpad");
        assert_eq!(enc("a-b_c.d~e"), "a-b_c.d~e");
    }
}
