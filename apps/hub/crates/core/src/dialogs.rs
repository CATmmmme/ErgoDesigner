//! 파일·폴더 고르기 대화 상자의 인수 다듬기 — 원본 drawbom/ui/widgets.py `split_initial`(처음 위치)·`_run_dialog` 의 filters 모양.
//! 대화 상자 자체는 창 쪽(src-tauri `common.rs`)이 연다. 여기는 창 없이 시험할 수 있는 규칙만 둔다.
//!
//! 원본 filters 는 `[("엑셀", "*.xls;*.xlsx"), ("모든 파일", "*.*")]` — 이름과 윈도 패턴(세미콜론으로 여러 개)이다.
//! 이 판은 같은 모양을 받아 확장자 목록으로 바꾼다(`*.*`·`*` 는 모든 파일 `*`).

use std::path::{Path, PathBuf};

/// 윈도 패턴 `"*.xls;*.xlsx"` → 확장자 `["xls", "xlsx"]`. `*.*`·`*` 는 `["*"]`. 비면 `["*"]`.
pub fn pattern_to_exts(spec: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in spec.split([';', ',']) {
        let p = part.trim();
        let ext = p.strip_prefix("*.").or_else(|| p.strip_prefix('.')).unwrap_or(p);
        if ext.is_empty() {
            continue;
        }
        let ext = if ext == "*" { "*".to_string() } else { ext.to_string() };
        if !out.contains(&ext) {
            out.push(ext);
        }
    }
    if out.is_empty() || out.iter().any(|e| e == "*") {
        return vec!["*".to_string()];
    }
    out
}

/// `[("이름", "패턴")…]` → `[("이름", 확장자들)…]`.
pub fn parse_filters(filters: &[(String, String)]) -> Vec<(String, Vec<String>)> {
    filters.iter().map(|(n, s)| (n.clone(), pattern_to_exts(s))).collect()
}

/// 처음 위치 문자열 → (있는 폴더, 파일 이름). 폴더는 존재하는 가장 가까운 조상, 파일 이름은 경로가 폴더가 아닐 때의 끝 이름.
pub fn split_initial(initial: &str) -> (Option<PathBuf>, Option<String>) {
    let s = initial.trim();
    if s.is_empty() {
        return (None, None);
    }
    let mut p = PathBuf::from(s);
    let mut name = None;
    if !p.is_dir() {
        name = p.file_name().map(|n| n.to_string_lossy().into_owned());
        p = p.parent().map(Path::to_path_buf).unwrap_or_default();
    }
    while !p.as_os_str().is_empty() && !p.is_dir() {
        match p.parent() {
            Some(up) if up != p => p = up.to_path_buf(),
            _ => return (None, name),
        }
    }
    if !p.as_os_str().is_empty() && p.is_dir() {
        (Some(p), name)
    } else {
        (None, name)
    }
}

/// 저장 대화 상자에서 사용자가 확장자를 안 적었으면 `default_ext`(점 있든 없든)를 붙인다. 원본 FOS 의 기본 확장자(`SetDefaultExtension`)와 같은 효과.
pub fn with_default_ext(path: &Path, default_ext: &str) -> PathBuf {
    let ext = default_ext.trim().trim_start_matches('.');
    if ext.is_empty() || path.extension().is_some() {
        return path.to_path_buf();
    }
    let mut s = path.as_os_str().to_owned();
    s.push(".");
    s.push(ext);
    PathBuf::from(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns() {
        assert_eq!(pattern_to_exts("*.xls;*.xlsx"), ["xls", "xlsx"]);
        assert_eq!(pattern_to_exts("*.dwg"), ["dwg"]);
        assert_eq!(pattern_to_exts("*.*"), ["*"]);
        assert_eq!(pattern_to_exts("*.pdf;*.*"), ["*"]);
        assert_eq!(pattern_to_exts(""), ["*"]);
        assert_eq!(pattern_to_exts(" *.xls ; *.xls "), ["xls"]);
        let f = parse_filters(&[("엑셀".into(), "*.xls;*.xlsx".into()), ("모든 파일".into(), "*.*".into())]);
        assert_eq!(f, vec![("엑셀".to_string(), vec!["xls".to_string(), "xlsx".to_string()]), ("모든 파일".to_string(), vec!["*".to_string()])]);
    }

    #[test]
    fn initial_walks_up_to_existing_folder() {
        let d = tempfile::tempdir().unwrap();
        let sub = d.path().join("a");
        std::fs::create_dir(&sub).unwrap();
        std::fs::write(sub.join("b.xlsx"), b"x").unwrap();
        assert_eq!(split_initial(""), (None, None));
        assert_eq!(split_initial(sub.to_str().unwrap()), (Some(sub.clone()), None)); // 폴더면 이름 없음
        assert_eq!(split_initial(sub.join("b.xlsx").to_str().unwrap()), (Some(sub.clone()), Some("b.xlsx".into())));
        // 없는 파일·없는 폴더는 있는 조상까지 올라간다
        assert_eq!(split_initial(sub.join("새.xlsx").to_str().unwrap()), (Some(sub.clone()), Some("새.xlsx".into())));
        assert_eq!(split_initial(sub.join("없음").join("더").join("c.txt").to_str().unwrap()).0, Some(sub));
    }

    #[test]
    fn default_ext_only_when_missing() {
        assert_eq!(with_default_ext(Path::new("a/보고"), "xlsx"), PathBuf::from("a/보고.xlsx"));
        assert_eq!(with_default_ext(Path::new("a/보고.csv"), ".xlsx"), PathBuf::from("a/보고.csv"));
        assert_eq!(with_default_ext(Path::new("a/보고"), ""), PathBuf::from("a/보고"));
    }
}
