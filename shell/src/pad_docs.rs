//! 패드 문서 목록의 공용 몫(데스크톱 `links::recent_pad_docs` 와 폰 `phone::recent_pad_docs` 가 같은 훑기·같은 글자 규칙을 쓴다, R0748 결함 찾기 1회차).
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

#[allow(dead_code)] // 폰(`phone_open_pad`)만 쓴다 — 데스크톱 bin 은 같은 파일을 컴파일만 한다
/// 앱(웹)이 준 상대 경로 `rel` 을 `folder` 안 경로로 — `..`·절대 경로·빈 글자는 거절(폴더 밖을 못 열게)
pub fn inside_folder(folder: &Path, rel: &str) -> Result<PathBuf, String> {
    let r = Path::new(rel);
    if rel.is_empty() || r.is_absolute() || r.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err("패드 폴더 안의 문서만 열 수 있어요".into());
    }
    Ok(folder.join(r))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inside_folder_rejects_escapes() {
        let f = Path::new("/v/패드");
        assert_eq!(inside_folder(f, "a/b.odpad").unwrap(), Path::new("/v/패드/a/b.odpad"));
        for bad in ["", "/etc/passwd", "../x.odpad", "a/../../x", "./a", "C:/x"] {
            // `C:/x` 는 윈도에서는 절대 경로라 거절하고, 리눅스(안드로이드)에서는 폴더 안의 평범한 이름이라 폴더 밖이 아니다
            if bad == "C:/x" && !cfg!(windows) {
                assert!(inside_folder(f, bad).unwrap().starts_with(f));
            } else {
                assert!(inside_folder(f, bad).is_err(), "{bad}");
            }
        }
    }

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
