//! 서명된 `pack.json` 의 `files` 위에서만 읽는 팩 파일 읽개(M8-R1 A1).
//! 설치된 팩의 서명·`files` 대조(`PackStore::scan`)는 한 번이고 결과는 캐시된다. 그 뒤 팩 폴더가 바뀌어도(손으로 고침·설치 도중) 읽는 쪽이 모르면 안 되므로,
//! 실제로 읽을 때마다 **읽은 바이트 그대로** 크기·sha256 을 행과 대조한다(대조한 바이트가 곧 쓰는 바이트라 대조와 읽기 사이 바꿔치기가 없다).
//! `files` 에 없는 파일은 읽지 않고, 글로브는 폴더를 다시 나열하지 않고 `files` 목록 위에서 펼친다. 어긋나면 `손상:` 으로 시작하는 오류다.
use crate::engine::{FileRow, sha256_hex};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// 오류 글 머리 — 사용자에게 '손상' 으로 보인다.
pub const DAMAGED: &str = "손상";

/// 팩 폴더 하나와 서명된 `files` 표(경로 → 크기·sha256). 복제는 표를 나눠 쓴다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    root: PathBuf,
    rows: Arc<BTreeMap<String, (u64, String)>>,
}

impl Listed {
    pub fn new(root: PathBuf, files: &[FileRow]) -> Listed {
        Listed { root, rows: Arc::new(files.iter().map(|r| (r.path.clone(), (r.bytes, r.sha256.clone()))).collect()) }
    }

    pub fn contains(&self, rel: &str) -> bool {
        self.rows.contains_key(rel)
    }

    /// 서명된 목록의 모든 경로(이름순).
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.rows.keys().map(String::as_str)
    }

    /// `folder`(팩 폴더 기준, 끝 `/` 없음) 바로 아래 파일 이름(이름순, 하위 폴더 제외). `None` = 그 폴더 아래 목록이 하나도 없음.
    pub fn names_in(&self, folder: &str) -> Option<Vec<String>> {
        let prefix = if folder.is_empty() { String::new() } else { format!("{folder}/") };
        let mut any = false;
        let mut names = Vec::new();
        for path in self.rows.range(prefix.clone()..).map(|(p, _)| p).take_while(|p| p.starts_with(&prefix)) {
            any = true;
            if let Some(rest) = path.strip_prefix(&prefix).filter(|r| !r.contains('/')) {
                names.push(rest.to_owned());
            }
        }
        any.then_some(names)
    }

    /// 팩 폴더 기준 상대 경로(`/` 구분). 폴더 밖이면 None.
    pub fn rel_of(&self, abs: &Path) -> Option<String> {
        let rel = abs.strip_prefix(&self.root).ok()?;
        rel.components().map(|c| c.as_os_str().to_str()).collect::<Option<Vec<_>>>().map(|parts| parts.join("/"))
    }

    /// 팩 폴더 기준 상대 경로로 읽는다. 목록에 없거나, 일반 파일이 아니거나, 크기·sha256 이 행과 다르면 `손상:` 오류.
    pub fn read(&self, rel: &str, cap: u64) -> Result<Vec<u8>, String> {
        let damaged = |why: &str| format!("{DAMAGED}: {rel} {why}");
        let &(bytes, ref sha256) = self.rows.get(rel).ok_or_else(|| damaged("은 서명된 목록(files)에 없어 읽지 않습니다"))?;
        if bytes > cap {
            return Err(damaged(&format!("이 너무 큽니다(상한 {cap} 바이트)")));
        }
        let path = self.root.join(rel);
        let meta = std::fs::symlink_metadata(&path).map_err(|e| damaged(&format!("을 읽지 못했습니다({})", e.kind())))?;
        if !meta.is_file() {
            return Err(damaged("이 일반 파일이 아닙니다(링크?)"));
        }
        let mut data = Vec::new();
        std::fs::File::open(&path)
            .and_then(|f| f.take(bytes + 1).read_to_end(&mut data))
            .map_err(|e| damaged(&format!("을 읽지 못했습니다({})", e.kind())))?;
        if data.len() as u64 != bytes || sha256_hex(&data) != *sha256 {
            return Err(damaged("이 서명된 pack.json 의 files 와 다릅니다(설치 뒤 바뀜)"));
        }
        Ok(data)
    }

    /// 팩 폴더 안 절대 경로로 읽는다(`PackSpec` 이 절대 경로를 들고 있다).
    pub fn read_abs(&self, abs: &Path, cap: u64) -> Result<Vec<u8>, String> {
        let rel = self.rel_of(abs).ok_or_else(|| format!("{DAMAGED}: 팩 폴더 밖 경로는 읽지 않습니다"))?;
        self.read(&rel, cap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(path: &str, data: &[u8]) -> FileRow {
        FileRow { path: path.into(), bytes: data.len() as u64, sha256: sha256_hex(data) }
    }

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pad-sel-listed-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert!(std::fs::create_dir_all(d.join("app/cat")).is_ok());
        d
    }

    #[test]
    fn reads_only_listed_files_with_matching_bytes() {
        let d = dir("read");
        for (p, c) in [("app/cat/a.json", "A"), ("app/cat/b.json", "BB"), ("app/x.json", "X")] {
            assert!(std::fs::write(d.join(p), c).is_ok());
        }
        let listed = Listed::new(d.clone(), &[row("app/cat/a.json", b"A"), row("app/cat/b.json", b"BB"), row("app/x.json", b"X")]);
        assert_eq!(listed.read("app/cat/a.json", 10).unwrap_or_default(), b"A");
        assert_eq!(listed.read_abs(&d.join("app/x.json"), 10).unwrap_or_default(), b"X");
        assert_eq!(listed.names_in("app/cat"), Some(vec!["a.json".to_owned(), "b.json".to_owned()]), "하위 폴더 파일은 안 센다");
        assert_eq!(listed.names_in("app"), Some(vec!["x.json".to_owned()]));
        assert_eq!(listed.names_in("nope"), None);
        // 같은 크기로 내용만 바뀜 · 크기가 바뀜 · 없어짐 · 목록에 없는 새 파일
        assert!(std::fs::write(d.join("app/cat/a.json"), "Z").is_ok());
        assert!(listed.read("app/cat/a.json", 10).is_err_and(|e| e.starts_with(DAMAGED)));
        assert!(std::fs::write(d.join("app/cat/b.json"), "BBB").is_ok());
        assert!(listed.read("app/cat/b.json", 10).is_err_and(|e| e.starts_with(DAMAGED)));
        assert!(std::fs::remove_file(d.join("app/x.json")).is_ok());
        assert!(listed.read("app/x.json", 10).is_err_and(|e| e.starts_with(DAMAGED)));
        assert!(std::fs::write(d.join("app/cat/new.json"), "N").is_ok());
        assert!(listed.read("app/cat/new.json", 10).is_err_and(|e| e.contains("files")), "목록에 없는 파일은 읽지 않는다");
        assert_eq!(listed.names_in("app/cat"), Some(vec!["a.json".to_owned(), "b.json".to_owned()]), "새 파일은 펼침에 안 든다");
        assert!(listed.read("app/cat/a.json", 0).is_err(), "상한");
        let _ = std::fs::remove_dir_all(&d);
    }
}
