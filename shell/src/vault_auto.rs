//! 새 판 첫 실행에서 한 볼트를 묻지 않고 정하는 후보(R0743, 사용자 2026-12-10 "설치할 때 설정을 볼트로") — 노트가 쓰던 PC 폴더 볼트를 디스크에서 찾는다.
//! 노트가 마지막에 연 볼트의 이름표는 웹뷰 저장소(IndexedDB·localStorage)에 있어 껍데기가 시작할 때 못 읽는다. 대신 노트가 폴더를 고를 때마다 Tauri 가 그 폴더를 파일 범위(`.persisted-scope`)에 적어 두므로
//! 그 파일(껍데기 자기 폴더 `app.ergo.designer`, 없으면 노트 단독판 폴더 `app.odyssey.notes` — `scope_import` 와 같은 차례)에서 폴더만 뽑는다.
//! **노트 볼트 표지(`.odyssey/`)가 있는 폴더가 하나뿐일 때만** 후보다(둘 이상이면 어느 것이 볼트인지 모르므로 정하지 않는다 — 지금처럼 노트가 연 폴더가 '대기 중 볼트'가 되고 설정 탭이 안내한다). 없는 폴더·상대 경로·점으로 시작하는 폴더·앱 자료 폴더·홈 폴더 자체는 뺀다.
//! 파일 형식: `tauri-plugin-persisted-scope =2.4.2` 가 `bincode`(고정 폭 8바이트 길이, 리틀엔디언)로 쓴 `{allowed_paths: Vec<String>, forbidden_patterns: Vec<String>}` — 재귀 폴더는 `<폴더>/**` 패턴으로 적힌다.
use std::path::{Path, PathBuf};

const FILE: &str = ".persisted-scope";
const OWN_IDENT: &str = "app.ergo.designer";
const NOTE_IDENT: &str = "app.odyssey.notes";
/// 노트가 볼트로 연 폴더에 만드는 폴더(`.odyssey/home.md`·`types.json`·`workspace.json`)
const MARK: &str = ".odyssey";

/// bincode 의 `Vec<String>` 두 개 중 앞(허용 패턴)을 읽는다. 모양이 어긋나면 None(후보 없음으로 본다)
fn allowed_patterns(bytes: &[u8]) -> Option<Vec<String>> {
    fn take<'a>(b: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
        (b.len() >= n).then(|| {
            let (h, t) = b.split_at(n);
            *b = t;
            h
        })
    }
    fn len(b: &mut &[u8]) -> Option<usize> {
        usize::try_from(u64::from_le_bytes(take(b, 8)?.try_into().ok()?)).ok()
    }
    let mut b = bytes;
    let count = len(&mut b)?;
    if count > 100_000 {
        return None;
    }
    let mut out = Vec::new();
    for _ in 0..count {
        let n = len(&mut b)?;
        out.push(String::from_utf8(take(&mut b, n)?.to_vec()).ok()?);
    }
    Some(out)
}

/// 범위 패턴 → 폴더 글자(재귀 폴더 `…/**` 만). 플러그인이 이스케이프한 글(`[[]`·`[]]`·`[?]`·`[*]`)과 윈도 긴 경로 머리(`\\?\`)를 푼다
fn dir_of_pattern(p: &str) -> Option<String> {
    let base = p.strip_suffix("**")?;
    let base = base.trim_end_matches(['/', '\\']);
    let unescaped = base.replace("[[]", "[").replace("[]]", "]").replace("[?]", "?").replace("[*]", "*");
    let plain = unescaped.strip_prefix(r"\\?\").unwrap_or(&unescaped);
    (!plain.is_empty()).then(|| plain.to_string())
}

/// 후보로 쓸 수 있는 폴더들(중복 제거) — 시험이 직접 부른다
pub fn dirs_in(bytes: &[u8], home: Option<&Path>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for pat in allowed_patterns(bytes).unwrap_or_default() {
        let Some(text) = dir_of_pattern(&pat) else { continue };
        let p = PathBuf::from(&text);
        let hidden_or_app = p.components().any(|c| {
            let n = c.as_os_str().to_string_lossy();
            (n.starts_with('.') && n.len() > 1 && n != "..") || n == OWN_IDENT || n == NOTE_IDENT || n.starts_with("app.odyssey.") || n.starts_with("app.ergo.")
        });
        let is_home = home.is_some_and(|h| crate::vault::same_path(&p, h));
        // 노트 볼트 표지(`.odyssey/`)가 있는 폴더만 — 바탕화면·내려받기처럼 파일 하나를 연 폴더는 노트 볼트가 아니다(R0743 결함 찾기 1회차 8번)
        if !p.is_absolute() || p.parent().is_none() || hidden_or_app || is_home || !p.is_dir() || !p.join(MARK).is_dir() || out.iter().any(|o| crate::vault::same_path(o, &p)) {
            continue;
        }
        out.push(p);
    }
    out
}

/// 노트가 쓰던 PC 폴더 볼트 후보 — 하나뿐일 때만 Some
pub fn candidate() -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let home = env("HOME").or_else(|| env("USERPROFILE"));
    let data = if cfg!(windows) { env("APPDATA") } else { env("XDG_DATA_HOME").or_else(|| home.as_ref().map(|h| h.join(".local").join("share"))) }?;
    let bytes = [OWN_IDENT, NOTE_IDENT].iter().map(|i| data.join(i).join(FILE)).find(|f| f.is_file()).and_then(|f| std::fs::read(f).ok())?;
    let mut dirs = dirs_in(&bytes, home.as_deref());
    (dirs.len() == 1).then(|| dirs.remove(0))
}

#[cfg(test)]
pub(crate) fn encode(allowed: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    for list in [allowed, &[][..]] {
        out.extend((list.len() as u64).to_le_bytes());
        for s in list {
            out.extend((s.len() as u64).to_le_bytes());
            out.extend(s.as_bytes());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ergo-vauto-{}-{tag}", std::process::id()));
        std::fs::create_dir_all(d.join(MARK)).unwrap(); // 노트 볼트 표지
        d
    }

    /// 재귀 폴더 패턴에서 있는 폴더만, 한 번씩 — 파일 항목·`*`(비재귀)·없는 폴더·점 폴더·앱 자료 폴더·홈·상대 경로는 뺀다
    #[test]
    fn only_real_recursive_folders_count() {
        let (a, b, hidden, app) = (dir("a"), dir("b"), dir("x").join(".cache"), dir("y").join("app.odyssey.notes"));
        let plain = { let d = std::env::temp_dir().join(format!("ergo-vauto-{}-plain", std::process::id())); std::fs::create_dir_all(&d).unwrap(); d };
        std::fs::create_dir_all(hidden.join(MARK)).unwrap(); // 표지가 있어도 점 폴더·앱 자료 폴더는 빠진다
        std::fs::create_dir_all(app.join(MARK)).unwrap();
        let (sa, sb, sh, sp) = (a.to_string_lossy().into_owned(), b.to_string_lossy().into_owned(), hidden.to_string_lossy().into_owned(), app.to_string_lossy().into_owned());
        let list: Vec<String> = vec![
            sa.clone(), format!("{sa}/**"), format!("{sa}/**"), // 폴더 항목 + 재귀 항목(중복)
            format!("{sb}/*"), // 비재귀는 노트 볼트 고르기가 아니다
            format!("{sh}/**"), format!("{sp}/**"), "상대/폴더/**".into(), format!("{sa}/없는폴더/**"), "/**".into(),
            format!("{sa}/메모.md"),
            format!("{}/**", plain.to_string_lossy()), // 노트 볼트 표지(.odyssey)가 없는 폴더 — 바탕화면·내려받기처럼 파일 하나를 연 폴더(8번)
        ];
        let bytes = encode(&list.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(dirs_in(&bytes, None), vec![a.clone()]);
        assert_eq!(dirs_in(&encode(&[format!("{sa}/**").as_str()]), Some(&a)), Vec::<PathBuf>::new(), "홈 폴더 자체는 후보가 아니다");
        assert_eq!(dirs_in(&encode(&[format!("{sa}/**").as_str(), format!("{sb}/**").as_str()]), None).len(), 2, "둘이면 호출자가 정하지 않는다");
    }

    #[test]
    fn escapes_and_broken_bytes() {
        assert_eq!(dir_of_pattern("/가/[[]나[]]/**").as_deref(), Some("/가/[나]"));
        assert_eq!(dir_of_pattern(r"\\?\C:\노트\**").as_deref(), Some(r"C:\노트"));
        assert_eq!(dir_of_pattern("/x/*"), None);
        assert!(dirs_in(b"old-fs", None).is_empty(), "scope_import 시험이 쓰는 가짜 바이트도 죽지 않는다");
        assert!(dirs_in(&[], None).is_empty());
        let mut huge = vec![0u8; 8];
        huge[7] = 0xff;
        assert!(dirs_in(&huge, None).is_empty());
    }
}
