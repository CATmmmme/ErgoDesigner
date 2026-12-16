//! 노트 단독판이 기억한 볼트 폴더(plugin-fs·asset 범위 파일 `.persisted-scope`·`.persisted-scope-asset`)를 껍데기가 처음 한 번 가져온다.
//! 단독판 폴더(`<자료 폴더>/app.odyssey.notes`)는 읽기만 하고, 껍데기 자기 폴더(`<자료 폴더>/app.ergo.designer`)에 복사한다 — 두 앱의 형식은 같은 persisted-scope 플러그인이 쓴다.
//! 이 플러그인은 `ergo_note_plugin::register`(persisted-scope 가 이 파일을 setup 에서 읽는다)보다 먼저 올려야 한다.
//! 껍데기 폴더에 범위 파일이 하나라도 이미 있으면 가져오지 않는다(껍데기에서 이미 고른 볼트를 덮지 않게).
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use tauri::{
    plugin::{Builder, TauriPlugin},
    Manager, Runtime,
};

const FILES: [&str; 2] = [".persisted-scope", ".persisted-scope-asset"];
/// 옛 노트 단독판의 identifier(자료 폴더 이름)
const NOTE_IDENT: &str = "app.odyssey.notes";

/// 가져온 파일 이름들(껍데기 상태로 둔다 — 시험이 본다)
pub struct Imported(pub Vec<String>);

/// `from` → `to` 로 범위 파일을 복사한다. `to` 에 이미 범위 파일이 있으면 아무것도 안 한다. `from` 은 읽기만 한다.
pub fn import(from: &Path, to: &Path) -> io::Result<Vec<String>> {
    if FILES.iter().any(|f| to.join(f).exists()) {
        return Ok(vec![]);
    }
    let mut done = vec![];
    for f in FILES {
        let src = from.join(f);
        if src.is_file() {
            fs::create_dir_all(to)?;
            fs::copy(&src, to.join(f))?;
            done.push(f.to_string());
        }
    }
    Ok(done)
}

/// `from` 이 None 이면 윈도·리눅스의 `<자료 폴더>/app.odyssey.notes`. `Some("")` 는 가져오지 않는다.
pub fn init<R: Runtime>(from: Option<PathBuf>) -> TauriPlugin<R> {
    Builder::new("scope-import")
        .setup(move |app, _| {
            let src = match &from {
                Some(p) if p.as_os_str().is_empty() => None,
                Some(p) => Some(p.clone()),
                None => app.path().data_dir().ok().map(|d| d.join(NOTE_IDENT)),
            };
            let done = match (src, app.path().app_data_dir()) {
                (Some(src), Ok(to)) => import(&src, &to).unwrap_or_else(|e| {
                    eprintln!("노트 범위 가져오기 실패: {e}");
                    vec![]
                }),
                _ => vec![],
            };
            app.manage(Imported(done));
            Ok(())
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ergo-scope-import-{}-{name}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn copies_once_and_never_overwrites() {
        let (from, to) = (dir("from"), dir("to").join("shell"));
        fs::write(from.join(".persisted-scope"), b"old-fs").unwrap();
        fs::write(from.join(".persisted-scope-asset"), b"old-asset").unwrap();
        assert_eq!(import(&from, &to).unwrap(), vec![".persisted-scope", ".persisted-scope-asset"]);
        assert_eq!(fs::read(to.join(".persisted-scope")).unwrap(), b"old-fs");
        // 껍데기가 이미 자기 범위를 가졌으면(그 뒤 단독판이 바뀌어도) 덮지 않는다
        fs::write(to.join(".persisted-scope"), b"mine").unwrap();
        fs::write(from.join(".persisted-scope"), b"newer").unwrap();
        assert!(import(&from, &to).unwrap().is_empty());
        assert_eq!(fs::read(to.join(".persisted-scope")).unwrap(), b"mine");
        // 원본은 그대로
        assert_eq!(fs::read(from.join(".persisted-scope-asset")).unwrap(), b"old-asset");
    }

    #[test]
    fn missing_source_does_nothing() {
        let (from, to) = (dir("nofrom"), dir("nothere").join("shell"));
        assert!(import(&from, &to).unwrap().is_empty());
        assert!(!to.exists());
    }
}
