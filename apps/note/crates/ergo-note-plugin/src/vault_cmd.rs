// 볼트 명령(웹 vault-tauri.js 가 IPC 로 부른다): 빨리 열기(목록·본문 묶어 읽기)·저장 디스크 내려 쓰기·기본 앱으로 열기·폴더에서 보기·큰 파일 asset 범위.
// lib.rs 에서 옮겨 왔다(슬롭 정리 10) — 명령 이름·동작은 그대로. 볼트 루트는 대화로 고른 폴더(plugin-fs 범위)만 받는다.
use tauri::Manager;

// ---------- 볼트 빨리 열기(사용자 2026-10-24 "볼트 여는 속도가 너무 느림") ----------
// 웹 쪽이 폴더마다 readDir·파일마다 stat·readFile 을 IPC 로 하나씩 부르던 것을 명령 둘로 묶는다.
// 범위: 대화로 고른 볼트 폴더(plugin-fs 범위에 들어 있는 폴더)만. 볼트 루트 밖은 읽지 않고, 노트 파일은 쓰지 않는다.

/// 웹 vault-tauri.js 의 SKIP 과 같다(.ergo = 디자이너가 한 볼트 안에 두는 앱 자료, R0739)
const VAULT_SKIP: [&str; 3] = [".git", "node_modules", ".ergo"];
/// 한 번에 돌려줄 목록 상한(이보다 많으면 오류 — 웹은 옛 방식으로 돌아감)
const VAULT_LIST_MAX: usize = 500_000;
/// 본문 묶어 읽기: 파일 하나 상한(넘으면 null — 웹이 그 파일만 따로 읽음)·한 번 호출 합계 상한
const VAULT_READ_FILE_MAX: u64 = 8 * 1024 * 1024;
const VAULT_READ_TOTAL_MAX: u64 = 64 * 1024 * 1024;

/// 볼트 루트가 plugin-fs 범위(대화로 고른 폴더)에 들어 있으면 실제 경로를 돌려준다
pub fn vault_root(app: &tauri::AppHandle, root: &str) -> Result<std::path::PathBuf, String> {
    use tauri_plugin_fs::FsExt;
    let real = std::fs::canonicalize(root).map_err(|e| format!("볼트 폴더를 열지 못했어요: {e}"))?;
    if !real.is_dir() || !app.fs_scope().is_allowed(&real) {
        return Err("고른 볼트 폴더가 아니에요".into());
    }
    Ok(real)
}

fn millis(t: std::io::Result<std::time::SystemTime>) -> u64 {
    t.ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64)
}

/// 볼트 전체 목록 [{path,kind,mtime,size}] — 웹 TauriVault.list() 와 같은 순서·규칙(SKIP 이름·심볼릭 링크·연결점 뺌)
#[tauri::command]
pub async fn vault_list(app: tauri::AppHandle, root: String) -> Result<Vec<serde_json::Value>, String> {
    use tauri_plugin_fs::FsExt;
    let base = vault_root(&app, &root)?;
    let scope = app.fs_scope();
    let mut out = Vec::new();
    fn walk(dir: &std::path::Path, rel: &str, scope: &tauri::fs::Scope, out: &mut Vec<serde_json::Value>) -> Result<(), String> {
        if scope.is_forbidden(dir) {
            return Ok(());
        }
        let rd = std::fs::read_dir(dir).map_err(|e| format!("폴더를 읽지 못했어요({rel}): {e}"))?;
        let mut files = Vec::new();
        for e in rd {
            let Ok(e) = e else { continue };
            let Ok(name) = e.file_name().into_string() else { continue };
            let Ok(ft) = e.file_type() else { continue };
            if VAULT_SKIP.contains(&name.as_str()) || ft.is_symlink() {
                continue;
            }
            let p = if rel.is_empty() { name } else { format!("{rel}/{name}") };
            if ft.is_dir() {
                out.push(serde_json::json!({ "path": p, "kind": "folder", "mtime": 0, "size": 0 }));
                if out.len() > VAULT_LIST_MAX {
                    return Err("볼트 파일이 너무 많아요".into());
                }
                walk(&e.path(), &p, scope, out)?;
            } else if ft.is_file() {
                // Windows 는 폴더 읽기 결과에 크기·수정 시각이 함께 와서 파일을 따로 열지 않는다
                if let Ok(m) = e.metadata() {
                    files.push(serde_json::json!({ "path": p, "kind": "file", "mtime": millis(m.modified()), "size": m.len() }));
                }
            }
        }
        out.append(&mut files);
        if out.len() > VAULT_LIST_MAX {
            return Err("볼트 파일이 너무 많아요".into());
        }
        Ok(())
    }
    walk(&base, "", &scope, &mut out)?;
    Ok(out)
}

/// 노트·캔버스 본문 여러 개를 한 번에 읽는다. 자리마다 글(UTF-8, 앞 BOM 뺌) 또는 null(못 읽음·상한 넘음·UTF-8 아님 — 웹이 따로 읽음)
#[tauri::command]
pub async fn vault_read_texts(app: tauri::AppHandle, root: String, paths: Vec<String>) -> Result<Vec<Option<String>>, String> {
    use std::path::Component;
    use std::sync::atomic::{AtomicU64, Ordering};
    use tauri_plugin_fs::FsExt;
    let base = vault_root(&app, &root)?;
    let scope = app.fs_scope();
    let total = AtomicU64::new(0);
    // 확장자를 .md·.canvas 로 묶어 두어 범위의 금지 파일(.persisted-scope 등)은 애초에 읽을 수 없다. 폴더 금지 규칙은 폴더 단위로 본다.
    let read_one = |rel: &str| -> Option<String> {
        let lower = rel.to_ascii_lowercase();
        if !(lower.ends_with(".md") || lower.ends_with(".canvas")) {
            return None;
        }
        let relp = std::path::Path::new(rel);
        if !relp.components().all(|c| matches!(c, Component::Normal(_))) {
            return None; // 절대 경로·..·드라이브 이름 거부
        }
        let real = std::fs::canonicalize(base.join(relp)).ok()?;
        if !real.starts_with(&base) || real.parent().is_some_and(|d| scope.is_forbidden(d)) {
            return None; // 연결점 등으로 볼트 밖을 가리키면 읽지 않음
        }
        let m = std::fs::metadata(&real).ok()?;
        if !m.is_file() || m.len() > VAULT_READ_FILE_MAX || total.fetch_add(m.len(), Ordering::Relaxed) + m.len() > VAULT_READ_TOTAL_MAX {
            return None;
        }
        let s = String::from_utf8(std::fs::read(&real).ok()?).ok()?;
        Some(s.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(s))
    };
    // 파일 열기(백신 검사 포함)가 대부분이라 몇 갈래로 나눠 읽는다
    let n = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 8);
    let per = paths.len().div_ceil(n).max(1);
    let mut out: Vec<Option<String>> = Vec::with_capacity(paths.len());
    std::thread::scope(|s| {
        let r = &read_one;
        let hs: Vec<_> = paths.chunks(per).map(|part| s.spawn(move || part.iter().map(|p| r(p)).collect::<Vec<_>>())).collect();
        for h in hs {
            out.extend(h.join().unwrap_or_default());
        }
    });
    if out.len() != paths.len() {
        return Err("본문을 묶어 읽지 못했어요".into());
    }
    Ok(out)
}

// ---------- 기본 앱으로 열기·폴더에서 보기(사용자 2026-10-25 "옵시디언처럼 pdf나 다른 파일이 보였으면") ----------
// 새 크레이트(opener 플러그인) 없이 Windows 탐색기(explorer.exe)에 맡긴다. 볼트 안 파일만, 실행되는 형식은 열지 않는다(웹 fileview.js RUNNABLE 과 같은 목록).
const RUNNABLE: [&str; 44] = [
    "exe", "com", "bat", "cmd", "ps1", "psm1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "msi", "msp", "scr", "lnk", "url", "hta", "cpl", "reg", "jar",
    "pif", "msc", "appref-ms", "application", "gadget", "inf", "sct", "chm", "dll", "sys", "xll", "website", "py", "pyw", "pyc", "pyz", "pyzw", "sh",
    "bash", "ahk", "au3", "pl", "rb",
];

/// 볼트 안 상대 경로 → 실제 경로(절대·..·드라이브 이름 거부, 연결점으로 밖을 가리키면 거부, 범위 금지 폴더 거부)
pub fn vault_file(app: &tauri::AppHandle, root: &str, rel: &str) -> Result<std::path::PathBuf, String> {
    use std::path::Component;
    use tauri_plugin_fs::FsExt;
    let base = vault_root(app, root)?;
    let relp = std::path::Path::new(rel);
    if rel.is_empty() || !relp.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err("볼트 안 경로가 아니에요".into());
    }
    let real = std::fs::canonicalize(base.join(relp)).map_err(|e| format!("파일을 찾지 못했어요: {e}"))?;
    if !real.starts_with(&base) || real.parent().is_some_and(|d| app.fs_scope().is_forbidden(d)) || !real.is_file() {
        return Err("볼트 안 파일이 아니에요".into());
    }
    Ok(real)
}

/// 저장 임시 파일을 디스크까지 내려 쓴다(FlushFileBuffers) — 전원이 끊겨도 바꿔치기 뒤 새 판이 0 으로 차지 않게(볼트 안 파일만)
#[tauri::command]
pub async fn vault_sync_file(app: tauri::AppHandle, root: String, path: String) -> Result<(), String> {
    let real = vault_file(&app, &root, &path)?;
    std::fs::OpenOptions::new().write(true).open(&real).and_then(|f| f.sync_all()).map_err(|e| format!("디스크에 내려 쓰지 못했어요: {e}"))
}

/// reveal=false: 기본 앱으로 열기, true: 탐색기에서 그 파일을 고른 채 폴더 열기
/// 큰 소리·영상·PDF: 통째로 읽지 않고 asset 프로토콜(Range 요청)로 틀게 그 파일 하나만 범위에 더함 → 실제 경로(\\?\ 뗀 것)
#[tauri::command]
pub fn vault_media_path(app: tauri::AppHandle, root: String, path: String) -> Result<String, String> {
    let real = vault_file(&app, &root, &path)?;
    let s = real.to_string_lossy();
    let plain = match s.strip_prefix(r"\\?\UNC\") {
        Some(rest) => format!(r"\\{rest}"),
        None => s.strip_prefix(r"\\?\").unwrap_or(&s).to_string(),
    };
    app.asset_protocol_scope().allow_file(&plain).map_err(|e| e.to_string())?;
    Ok(plain)
}

#[tauri::command]
pub fn vault_open_path(app: tauri::AppHandle, root: String, path: String, reveal: bool) -> Result<(), String> {
    let real = vault_file(&app, &root, &path)?;
    let ext = real.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if !reveal && RUNNABLE.contains(&ext.as_str()) {
        return Err("실행되는 파일은 앱에서 열지 않아요".into());
    }
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        // canonicalize 는 \\?\ 앞머리를 붙인다 — 탐색기는 그 꼴을 못 읽어 뗀다(경로에 " 는 들어갈 수 없음)
        let s = real.to_string_lossy();
        let shown = match s.strip_prefix(r"\\?\UNC\") {
            Some(rest) => format!(r"\\{rest}"),
            None => s.trim_start_matches(r"\\?\").to_string(),
        };
        let mut cmd = std::process::Command::new("explorer.exe");
        if reveal {
            cmd.raw_arg(format!("/select,\"{shown}\""));
        } else {
            cmd.arg(&shown);
        }
        cmd
    };
    // shortcut: 윈도 밖은 xdg-open 만(리눅스) — '위치 보기'는 파일을 고르지 않고 든 폴더만 연다, 맥을 받게 되면 open -R 갈래를 더한다
    #[cfg(not(windows))]
    let mut cmd = {
        let mut cmd = std::process::Command::new("xdg-open");
        cmd.arg(if reveal { real.parent().unwrap_or(&real) } else { real.as_path() });
        cmd
    };
    cmd.spawn().map(|_| ()).map_err(|e| format!("탐색기를 열지 못했어요: {e}"))
}
