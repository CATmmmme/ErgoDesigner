//! 경로 해석 — 프로그램 어디에도 절대경로를 적지 않고 여기를 거친다. 원본: drawbom/core/paths.py
//!
//! - 사용자 자리 [`user_root`]: `%APPDATA%\ErgoHub`(환경변수 `ERGOHUB_USER_DIR` 로 강제 — 시험용).
//!   순서: 환경변수 > 시연판(포터블) > 저장 위치 지정(`location.json`) > 기본.
//! - 시연판: 설치 폴더(exe 옆)에 `portable.json` 이 있으면 사용자 자리 = 설치 폴더의 `ErgoHub_data\`. 이때
//!   `%APPDATA%\ErgoHub`(`location.json` 포함)은 읽지도 쓰지도 않는다. 캐시(`%LOCALAPPDATA%`)는 그대로.
//!   시험에서는 환경변수 `ERGOHUB_PORTABLE_BASE`가 있으면 그 폴더를 설치 폴더로 본다.
//! - **DrawBOM 과 갈라섰다(R0688)**: 허브의 자료 자리는 `ErgoHub` 이고 옛 `%APPDATA%\DrawBOM`·`%LOCALAPPDATA%\DrawBOM`·시연판 `DrawBOM_data` 는
//!   읽지도 쓰지도 않는다. 예외는 첫 실행에 한 번 자료를 **복사**해 오는 `migrate::split`(옛 자리 위치는 [`drawbom_root`]·[`drawbom_effective_root`]·
//!   [`drawbom_portable_root`] 가 알려 준다 — 만들지 않는다).
//! - 옛 MDesign 자리 [`legacy_dir`]: `%APPDATA%\MDesign`(`ERGOHUB_LEGACY_DIR` 로 강제). 읽기 전용, 만들지 않는다.
//! - 바탕화면 [`desktop_dir`]: OneDrive 리다이렉트를 위해 레지스트리를 먼저 본다(`ERGOHUB_DESKTOP_DIR` 로 강제).
//!
//! 파이썬 판과 다른 점: Rust 실행 파일은 늘 "묶인 exe" 이므로 `is_frozen`·`resource_path` 가 없다
//! (`exe_dir` 는 늘 실행 파일 폴더, 번들 리소스는 창 쪽 Tauri 가 맡는다).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde_json::Value;

use crate::owner;

/// 허브 자료 폴더 이름(`%APPDATA%`·`%LOCALAPPDATA%` 아래, 안드로이드는 앱 자료 폴더 아래). R0688 — 옛 `DrawBOM`
pub const APP_DIR_NAME: &str = "ErgoHub";
/// DrawBOM 의 자료 폴더 이름 — 첫 실행에 한 번 복사해 올 때만 본다(`migrate::split`)
pub const DRAWBOM_DIR_NAME: &str = "DrawBOM";
pub const LEGACY_DIR_NAME: &str = "MDesign";

/// 환경 변수는 `ERGOHUB_…` 만 읽는다(R0688 — 옛 `DRAWBOM_…` 읽기는 끊었다: DrawBOM 에 같은 변수를 둔 PC 에서 허브가 그 값을 따라가지 않게)
pub const ENV_USER_DIR: &str = "ERGOHUB_USER_DIR";
pub const ENV_LEGACY_DIR: &str = "ERGOHUB_LEGACY_DIR";
pub const ENV_DESKTOP_DIR: &str = "ERGOHUB_DESKTOP_DIR";
pub const ENV_PORTABLE_BASE: &str = "ERGOHUB_PORTABLE_BASE";
/// 시연판 표식(설치 폴더 — exe 옆).
pub const PORTABLE_MARK: &str = "portable.json";
/// 시연판 사용자 자리(설치 폴더 안). R0688 — 옛 `DrawBOM_data`
pub const PORTABLE_DATA: &str = "ErgoHub_data";
/// 옛 시연판 사용자 자리 — 첫 실행에 한 번 복사해 올 때만 본다(`migrate::split`)
pub const DRAWBOM_PORTABLE_DATA: &str = "DrawBOM_data";

/// 저장 위치 지정 파일 — 늘 기본 자리에 둔다(부트스트랩).
pub const LOCATION_FILE: &str = "location.json";
/// 고른 폴더가 이 시간 안에 확인되지 않으면 없는 것으로 본다(오프라인 네트워크 경로에서 시작이 멈추지 않게).
pub const LOCATION_TIMEOUT: Duration = Duration::from_secs(3);

/// 환경변수 값(앞뒤 공백을 떼고 비면 없는 것).
fn env_nonempty(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// 환경변수 값(공백만이면 없음) — 다른 모듈이 같은 규칙으로 읽는다.
pub fn env_value(name: &str) -> Option<String> {
    env_nonempty(name)
}

/// 사용자 자리를 강제하는 환경변수 값(`ERGOHUB_USER_DIR`).
pub fn env_user_dir() -> Option<String> {
    env_nonempty(ENV_USER_DIR)
}

#[allow(deprecated)]
fn home_dir() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// 기기가 정해 주는 앱 전용 자료 폴더(데이터·로컬) — 안드로이드(Tauri 모바일)에는 `APPDATA`·`LOCALAPPDATA`·홈이 없어(`std::env::home_dir` 가 "." 가 된다) 앱이 시작 때 한 번 알려 준다(R0688).
/// 환경변수가 있으면 환경변수가 이긴다(시험). 데스크톱은 부르지 않는다.
static MOBILE_BASE: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();

/// 앱 전용 자료 폴더를 정한다(처음 한 번만 — 이미 정했으면 false). 사용자 자리를 읽기 **전에** 부른다
pub fn set_mobile_base(data: PathBuf, local: PathBuf) -> bool {
    MOBILE_BASE.set((data, local)).is_ok()
}

/// 기준 폴더 고르기 — 환경변수 > 기기가 알려 준 앱 전용 폴더 > `home()`(홈 아래 자리)
fn pick_base(env: Option<String>, mobile: Option<&Path>, home: impl FnOnce() -> PathBuf) -> PathBuf {
    match (env, mobile) {
        (Some(base), _) => PathBuf::from(base),
        (None, Some(m)) => m.to_path_buf(),
        (None, None) => home(),
    }
}

/// 기본 사용자 자리 `%APPDATA%\ErgoHub`(`APPDATA` 가 없으면 안드로이드는 앱 전용 자료 폴더, 그 밖은 `~/.config/ErgoHub`). 만들지 않는다.
/// 저장 위치 지정 파일(`location.json`)은 늘 여기에 둔다.
pub fn default_root() -> PathBuf {
    data_base().join(APP_DIR_NAME)
}

fn data_base() -> PathBuf {
    pick_base(env_nonempty("APPDATA"), MOBILE_BASE.get().map(|b| b.0.as_path()), || home_dir().join(".config"))
}

/// DrawBOM 의 기본 자리 `%APPDATA%\DrawBOM`(같은 기준 폴더 아래). **허브는 읽지도 쓰지도 않는다** — 첫 실행 복사(`migrate::split`)가 위치만 안다. 만들지 않는다.
pub fn drawbom_root() -> PathBuf {
    data_base().join(DRAWBOM_DIR_NAME)
}

/// 옛 DrawBOM 이 지금 실제로 쓰는 자료 자리 — `drawbom_root()/location.json` 이 가리키는 폴더가 닿고 다른 사용자 표시가 아니면 그 폴더, 아니면 `drawbom_root()`.
/// 두 번째 값은 `location.json` 이 적고 있는 폴더(비었으면 None), 세 번째는 그 폴더에 닿지 않아 물러났나(다른 사용자 표시는 아님). 파이썬 판과 같은 판정(`resolve_under`). 만들지 않는다(소유 표시를 새로 남기지 않는다).
pub fn drawbom_effective_root() -> (PathBuf, Option<String>, bool) {
    let r = resolve_under(&drawbom_root(), false);
    (r.root, r.chosen, r.away)
}

/// 옛 시연판 자리 — 설치 폴더 안 `DrawBOM_data`(만들지 않는다)
pub fn drawbom_portable_root() -> PathBuf {
    portable_base().join(DRAWBOM_PORTABLE_DATA)
}

/// 이 PC 의 기록·캐시 자리 `%LOCALAPPDATA%\ErgoHub`(없으면 안드로이드는 앱 로컬 자료 폴더, 그 밖은 `~/.cache/ErgoHub`). 만들지 않는다.
pub fn local_root() -> PathBuf {
    local_root_with(env_nonempty("LOCALAPPDATA"), || home_dir().join(".cache"))
}

/// [`local_root`] 인데 환경변수를 `env` 로 읽는다(홈은 `HOME`, 없으면 빈 글 아래 `.cache`) — 업데이트 자리 시험이 환경을 흉내 낸다.
pub(crate) fn local_root_from(env: &dyn Fn(&str) -> Option<String>) -> PathBuf {
    let get = |k: &str| env(k).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    local_root_with(get("LOCALAPPDATA"), || PathBuf::from(get("HOME").unwrap_or_default()).join(".cache"))
}

fn local_root_with(local_app_data: Option<String>, home_cache: impl FnOnce() -> PathBuf) -> PathBuf {
    pick_base(local_app_data, MOBILE_BASE.get().map(|b| b.1.as_path()), home_cache).join(APP_DIR_NAME)
}

/// 실행 파일이 있는 폴더(알 수 없으면 ".").
pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| fs::canonicalize(p).ok())
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// 시연판으로 볼 설치 폴더 — `ERGOHUB_PORTABLE_BASE` 가 있으면 그 폴더, 아니면 실행 파일 폴더.
pub fn portable_base() -> PathBuf {
    env_nonempty(ENV_PORTABLE_BASE).map(PathBuf::from).unwrap_or_else(exe_dir)
}

/// 시연판이면 사용자 자리(설치 폴더\ErgoHub_data), 아니면 None. 만들지 않는다.
pub fn portable_root() -> Option<PathBuf> {
    let base = portable_base();
    match fs::metadata(base.join(PORTABLE_MARK)) {
        Ok(m) if m.is_file() => Some(base.join(PORTABLE_DATA)),
        _ => None,
    }
}

/// 지금 시연판(포터블 데이터)으로 도는가 — 환경변수 `ERGOHUB_USER_DIR` 가 있으면(시험) 아님.
pub fn is_portable() -> bool {
    if env_user_dir().is_some() {
        return false;
    }
    portable_root().is_some()
}

pub fn location_file() -> PathBuf {
    default_root().join(LOCATION_FILE)
}

/// `location.json` 에 적힌 폴더(없거나 비었거나 깨졌으면 "").
pub fn read_location() -> String {
    read_location_at(&location_file())
}

/// 그 `location.json` 에 적힌 폴더(없거나 비었거나 깨졌으면 "").
pub fn read_location_at(file: &Path) -> String {
    let Ok(text) = fs::read_to_string(file) else { return String::new() };
    let Ok(raw) = serde_json::from_str::<Value>(&text) else { return String::new() };
    match raw.get("user_root") {
        Some(Value::String(s)) => s.trim().to_string(),
        _ => String::new(),
    }
}

/// 폴더가 있고 `timeout` 안에 확인되나 — 오프라인 네트워크 경로에서 시작이 멈추지 않게 작업 스레드로 본다.
/// 시간이 지나면 그 스레드는 버려 두고 false.
pub fn dir_reachable(p: &Path, timeout: Duration) -> bool {
    let (tx, rx) = mpsc::channel();
    let p = p.to_path_buf();
    std::thread::spawn(move || {
        let _ = tx.send(p.is_dir());
    });
    rx.recv_timeout(timeout).unwrap_or(false)
}

#[derive(Default)]
struct LocCache {
    key: Option<String>,
    root: Option<PathBuf>,
    warn: String,
    chosen: Option<String>,
}

static LOC: Mutex<LocCache> = Mutex::new(LocCache { key: None, root: None, warn: String::new(), chosen: None });

fn loc() -> std::sync::MutexGuard<'static, LocCache> {
    LOC.lock().unwrap_or_else(|e| e.into_inner())
}

/// 정해 둔 자리를 버린다(시험·다시 시작 — 다음 [`user_root`] 가 다시 정한다).
pub fn reset_location_cache() {
    *loc() = LocCache::default();
}

/// 한 프로세스에서는 처음 정한 자리를 끝까지 쓴다(도중에 위치를 바꿔도 다시 시작해야 적용 — 종료 저장이 새 자리의
/// 값을 덮지 않게). 고른 폴더가 사라졌거나 접근할 수 없거나 다른 사용자 표시면 기본 자리로 돌아가고 경고를 남긴다.
fn resolve_root() -> PathBuf {
    let key = std::env::var("APPDATA").unwrap_or_default();
    {
        let c = loc();
        if c.key.as_deref() == Some(key.as_str()) {
            if let Some(r) = &c.root {
                return r.clone();
            }
        }
    }
    let r = resolve_under(&default_root(), true);
    *loc() = LocCache { key: Some(key), root: Some(r.root.clone()), warn: r.warn, chosen: r.chosen };
    r.root
}

struct Resolved {
    root: PathBuf,
    warn: String,
    chosen: Option<String>,
    /// 고른 폴더에 닿지 않았다
    away: bool,
}

/// `default` 폴더의 `location.json` 이 가리키는 자리를 정한다 — 닿지 않거나 다른 사용자 표시면 `default` 로 돌아가고 경고를 남긴다.
/// `claim` 이면 소유 표시가 없는 고른 폴더에 표시를 남긴다(허브 자신의 자리만 — 옛 DrawBOM 자리를 볼 때는 아무것도 쓰지 않는다).
fn resolve_under(default: &Path, claim: bool) -> Resolved {
    let mut root = default.to_path_buf();
    let mut warn = String::new();
    let mut away = false;
    let chosen = read_location_at(&default.join(LOCATION_FILE));
    if !chosen.is_empty() {
        let chosen_path = PathBuf::from(&chosen);
        if !dir_reachable(&chosen_path, LOCATION_TIMEOUT) {
            away = true;
            warn = format!("지정한 저장 위치에 접근할 수 없어 기본 자리를 임시로 씁니다: {} (기본: {})", chosen, default.display());
        } else {
            let st = owner::check(&chosen_path);
            if st == owner::Status::Other {
                warn = format!("지정한 저장 위치의 소유 표시가 다른 사용자로 바뀌어 있어 기본 자리를 씁니다: {} (기본: {})", chosen, default.display());
            } else {
                root = chosen_path.clone();
                if claim && st == owner::Status::None {
                    let _ = owner::claim(&chosen_path); // 못 남겨도 쓴다(원본: OSError·PermissionError 무시)
                }
            }
        }
    }
    Resolved { root, warn, chosen: if chosen.is_empty() { None } else { Some(chosen) }, away }
}

/// 허브가 쓰던 옛 사용자 자리(ErgoDesigner 가 한 볼트로 모으기 전, R0739) — `%APPDATA%\ErgoHub` 또는 `location.json` 이 가리키는 닿는 폴더. **읽기만** 한다:
/// 만들지 않고 소유 표시도 남기지 않으며 `user_root` 의 한 프로세스 고정 자리도 건드리지 않는다. 환경변수·시연판은 보지 않는다(부르는 쪽이 그 경우를 거른다).
pub fn previous_user_root() -> PathBuf {
    resolve_under(&default_root(), false).root
}

fn location_overridden() -> bool {
    env_user_dir().is_some() || portable_root().is_some()
}

/// 지정한 저장 위치를 못 써서 기본 자리로 돌아갔으면 그 알림(아니면 "").
pub fn location_warning() -> String {
    if location_overridden() {
        return String::new();
    }
    resolve_root();
    loc().warn.clone()
}

/// `location.json` 에 적힌 폴더(이번 실행이 정할 때 읽은 값). 없으면 None.
pub fn location_chosen() -> Option<String> {
    if location_overridden() {
        return None;
    }
    resolve_root();
    loc().chosen.clone()
}

/// 사용자 데이터 자리. 없으면 만든다.
///
/// `ERGOHUB_USER_DIR` 가 있으면 그 폴더(최우선), 아니면 시연판(설치 폴더\ErgoHub_data), 아니면 저장 위치
/// 지정(`location.json`)의 폴더, 아니면 `%APPDATA%\ErgoHub`(`APPDATA` 가 없으면 `~/.config/ErgoHub`).
pub fn user_root() -> io::Result<PathBuf> {
    let p = match env_user_dir() {
        Some(env) => PathBuf::from(env),
        None => portable_root().unwrap_or_else(resolve_root),
    };
    fs::create_dir_all(&p)?;
    Ok(p)
}

/// `user_root()/rel`. 부모 폴더를 만들어 둔다(`rel` 자체는 만들지 않는다).
pub fn user_path(rel: impl AsRef<Path>) -> io::Result<PathBuf> {
    let p = user_root()?.join(rel);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent)?;
    }
    Ok(p)
}

/// 옛 MDesign 사용자 자리. **만들지 않는다**(없으면 없는 경로를 그대로 돌려준다).
pub fn legacy_dir() -> PathBuf {
    if let Some(env) = env_nonempty(ENV_LEGACY_DIR) {
        return PathBuf::from(env);
    }
    data_base().join(LEGACY_DIR_NAME)
}

/// `%NAME%` 를 환경변수 값으로 바꾼다(없는 이름은 그대로) — 파이썬 `os.path.expandvars`(Windows 규칙).
pub fn expand_vars(s: &str, get: &dyn Fn(&str) -> Option<String>) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' {
            if let Some(j) = chars[i + 1..].iter().position(|&c| c == '%') {
                let name: String = chars[i + 1..i + 1 + j].iter().collect();
                if j == 0 {
                    out.push('%'); // "%%" 는 '%' 하나
                } else if let Some(v) = get(&name) {
                    out.push_str(&v);
                } else {
                    out.push('%');
                    out.push_str(&name);
                    out.push('%');
                }
                i += j + 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// 바탕화면 경로. `ERGOHUB_DESKTOP_DIR` 가 있으면 그 폴더(만들지 않는다), 아니면 Windows 레지스트리의
/// Shell Folders 의 Desktop(OneDrive 리다이렉트 반영), 못 읽으면 `~/Desktop`.
pub fn desktop_dir() -> PathBuf {
    if let Some(env) = env_nonempty(ENV_DESKTOP_DIR) {
        return PathBuf::from(env);
    }
    #[cfg(windows)]
    if let Some(p) = registry_desktop() {
        return p;
    }
    home_dir().join("Desktop")
}

#[cfg(windows)]
fn registry_desktop() -> Option<PathBuf> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders")
        .ok()?;
    let val: String = key.get_value("Desktop").ok()?;
    let val = expand_vars(&val, &|n| std::env::var(n).ok());
    if !val.is_empty() && Path::new(&val).is_dir() {
        Some(PathBuf::from(val))
    } else {
        None
    }
}

// ════════════════════════════════════════════════════════════════════════
//  윈도 경로 정규화 — 원본 core/drawing_path.py `win_path`(= os.path.normpath, ntpath 규칙)
// ════════════════════════════════════════════════════════════════════════

/// ntpath.splitroot — `(드라이브, 루트, 나머지)`. `/` 와 `\` 를 같게 본다.
fn nt_splitroot(p: &[char]) -> (usize, usize) {
    // 반환: (드라이브 길이, 루트 길이). 나머지는 p[드라이브+루트..].
    let is_sep = |c: Option<&char>| matches!(c, Some('\\') | Some('/'));
    if is_sep(p.first()) {
        if is_sep(p.get(1)) {
            // UNC \\server\share · 장치 \\.\device · \\?\UNC\server\share
            let upper: String = p.iter().take(8).collect::<String>().replace('/', "\\").to_uppercase();
            let start = if upper == "\\\\?\\UNC\\" { 8 } else { 2 };
            let find_sep = |from: usize| p.iter().skip(from).position(|&c| c == '\\' || c == '/').map(|i| i + from);
            let Some(index) = find_sep(start) else { return (p.len(), 0) };
            let Some(index2) = find_sep(index + 1) else { return (p.len(), 0) };
            (index2, 1)
        } else {
            (0, 1) // 루트만 있는 상대 경로 \Windows
        }
    } else if p.get(1) == Some(&':') {
        if is_sep(p.get(2)) {
            (2, 1) // X:\Windows
        } else {
            (2, 0) // X:Windows
        }
    } else {
        (0, 0)
    }
}

/// 윈도 셸에 넘기거나 저장하는 경로를 정규화한다 — 역슬래시, 끝 `\` 없음.
/// `explorer.exe` 는 인자에 `/` 가 섞이면 기본 폴더(문서)를 연다(옛 도구 2026-09-22 사고). 빈 값은 그대로.
/// 규칙은 파이썬 `ntpath.normpath` 와 같다(시험이 그 결과와 견주어 옮겼다).
pub fn win_path(p: &str) -> String {
    if p.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = p.chars().map(|c| if c == '/' { '\\' } else { c }).collect();
    let (dlen, rlen) = nt_splitroot(&chars);
    let prefix: String = chars[..dlen + rlen].iter().collect();
    let rest: String = chars[dlen + rlen..].iter().collect();
    let mut comps: Vec<&str> = rest.split('\\').collect();
    let mut i = 0;
    while i < comps.len() {
        if comps[i].is_empty() || comps[i] == "." {
            comps.remove(i);
        } else if comps[i] == ".." {
            if i > 0 && comps[i - 1] != ".." {
                comps.drain(i - 1..=i);
                i -= 1;
            } else if i == 0 && prefix.ends_with('\\') {
                comps.remove(i);
            } else {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    if prefix.is_empty() && comps.is_empty() {
        comps.push(".");
    }
    format!("{}{}", prefix, comps.join("\\"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::EnvGuard;

    fn clean_env() -> EnvGuard {
        EnvGuard::new(&[
            (ENV_USER_DIR, None),
            (ENV_LEGACY_DIR, None),
            (ENV_DESKTOP_DIR, None),
            (ENV_PORTABLE_BASE, Some("")),
            ("APPDATA", None),
            ("LOCALAPPDATA", None),
        ])
    }

    // 원본: tests/test_drawbom_v080.py PortableTest.test_portable_root_order
    #[test]
    fn portable_root_order() {
        let mut g = clean_env();
        let td = tempfile::tempdir().unwrap();
        let base = td.path().join("설치");
        fs::create_dir_all(&base).unwrap();
        g.set(ENV_PORTABLE_BASE, Some(base.to_str().unwrap()));
        reset_location_cache();
        assert!(!is_portable(), "표식이 없으면 아님");
        fs::write(base.join(PORTABLE_MARK), "{}").unwrap();
        let appdata = td.path().join("appdata");
        g.set("APPDATA", Some(appdata.to_str().unwrap()));
        // 시연판이면 location.json 을 읽지 않는다 — 있어도(깨진 값이어도) 무시
        fs::create_dir_all(appdata.join(APP_DIR_NAME)).unwrap();
        fs::write(appdata.join(APP_DIR_NAME).join(LOCATION_FILE), r#"{"user_root": "Z:/없는곳"}"#).unwrap();
        assert!(is_portable());
        assert_eq!(user_root().unwrap(), base.join(PORTABLE_DATA));
        assert_eq!(location_warning(), "");
        assert_eq!(location_chosen(), None);
        assert!(base.join(PORTABLE_DATA).is_dir());
        // 환경변수가 먼저(시험)
        let u = td.path().join("u");
        g.set(ENV_USER_DIR, Some(u.to_str().unwrap()));
        assert!(!is_portable());
        assert_eq!(user_root().unwrap(), u);
        reset_location_cache();
    }

    // 원본: PortableTest.test_dev_run_needs_env — 환경변수가 비어 있으면 실행 파일 폴더를 보고, 표식이 없으니 시연판 아님
    #[test]
    fn no_marker_is_not_portable() {
        let _g = clean_env();
        assert_eq!(portable_root(), None);
        assert!(!is_portable());
    }

    // 원본: tests/test_drawbom_v040_stage2.py LocationTest.test_default_and_change (읽는 쪽만 — 쓰는 쪽 location 은 W9)
    #[test]
    fn default_then_chosen_location_after_restart() {
        let mut g = clean_env();
        let td = tempfile::tempdir().unwrap();
        let appdata = td.path().join("AppData");
        g.set("APPDATA", Some(appdata.to_str().unwrap()));
        reset_location_cache();
        assert_eq!(user_root().unwrap(), appdata.join("ErgoHub"));
        let new = td.path().join("새 자리");
        fs::create_dir_all(&new).unwrap();
        fs::write(location_file(), format!("{{\"user_root\": {}}}", serde_json::to_string(new.to_str().unwrap()).unwrap())).unwrap();
        assert_eq!(read_location(), new.to_str().unwrap());
        assert_eq!(user_root().unwrap(), appdata.join("ErgoHub"), "이 실행은 그대로(다시 시작해야)");
        reset_location_cache(); // = 다시 시작
        assert_eq!(user_root().unwrap(), new);
        assert_eq!(location_chosen().as_deref(), new.to_str());
        assert_eq!(location_warning(), "");
        reset_location_cache();
    }

    // R0746 가2 — ErgoDesigner 한 볼트가 `ERGOHUB_USER_DIR` 로 허브 자리를 정하면 '저장 위치'로 위치를 바꿔도 적용되지 않는다(location.json 만 바뀜).
    // 허브 탭 화면이 그 쪽을 감추고 "디자이너 볼트가 정해요" 한 줄만 보이는 근거 — 다시 시작(캐시 비움)해도 환경변수가 이기고 '다시 시작해야 적용'도 안 뜬다
    #[test]
    fn env_forced_root_ignores_location_json_even_after_restart() {
        let mut g = clean_env();
        let td = tempfile::tempdir().unwrap();
        let appdata = td.path().join("AppData");
        let vault_hub = td.path().join("볼트").join(".ergo").join("hub");
        g.set("APPDATA", Some(appdata.to_str().unwrap()));
        g.set(ENV_USER_DIR, Some(vault_hub.to_str().unwrap()));
        reset_location_cache();
        let new = td.path().join("새 자리");
        fs::create_dir_all(&new).unwrap();
        fs::create_dir_all(appdata.join(APP_DIR_NAME)).unwrap();
        fs::write(location_file(), format!("{{\"user_root\": {}}}", serde_json::to_string(new.to_str().unwrap()).unwrap())).unwrap();
        assert_eq!(user_root().unwrap(), vault_hub);
        reset_location_cache(); // = 다시 시작
        assert_eq!(user_root().unwrap(), vault_hub, "다시 시작해도 환경변수가 이긴다");
        assert!(!crate::migrate::location::restart_needed(), "적용될 것처럼 '다시 시작하면 쓸 위치'를 띄우지 않는다");
        assert!(env_user_dir().is_some());
        reset_location_cache();
    }

    // 원본: LocationTest.test_missing_falls_back
    #[test]
    fn missing_location_falls_back_with_warning() {
        let mut g = clean_env();
        let td = tempfile::tempdir().unwrap();
        let appdata = td.path().join("AppData");
        g.set("APPDATA", Some(appdata.to_str().unwrap()));
        reset_location_cache();
        let gone = td.path().join("사라짐");
        fs::create_dir_all(location_file().parent().unwrap()).unwrap();
        fs::write(location_file(), format!("{{\"user_root\": {}}}", serde_json::to_string(gone.to_str().unwrap()).unwrap())).unwrap();
        assert_eq!(user_root().unwrap(), appdata.join("ErgoHub"));
        assert!(location_warning().contains("접근할 수 없어"));
        assert_eq!(location_chosen().as_deref(), gone.to_str());
        reset_location_cache();
    }

    // 원본: LocationTest.test_owner_one_person
    #[test]
    fn owner_blocks_other_user() {
        let mut g = clean_env();
        let td = tempfile::tempdir().unwrap();
        let appdata = td.path().join("AppData");
        g.set("APPDATA", Some(appdata.to_str().unwrap()));
        let mine = td.path().join("내 폴더");
        let write_loc = |d: &Path| {
            fs::create_dir_all(location_file().parent().unwrap()).unwrap();
            fs::write(location_file(), format!("{{\"user_root\": {}}}", serde_json::to_string(d.to_str().unwrap()).unwrap())).unwrap();
        };
        g.set("USERNAME", Some("가짜사용자A"));
        g.set("COMPUTERNAME", Some("PC-A"));
        fs::create_dir_all(&mine).unwrap();
        owner::claim(&mine).unwrap();
        write_loc(&mine);
        reset_location_cache();
        assert_eq!(user_root().unwrap(), mine);
        // 같은 사용자, 다른 PC — 허용
        g.set("COMPUTERNAME", Some("PC-B"));
        reset_location_cache();
        assert_eq!(user_root().unwrap(), mine);
        // 다른 사용자 — 시작할 때도 기본 자리로
        g.set("USERNAME", Some("가짜사용자B"));
        g.set("COMPUTERNAME", Some("PC-A"));
        reset_location_cache();
        assert_eq!(user_root().unwrap(), appdata.join("ErgoHub"));
        assert!(location_warning().contains("소유 표시"));
        reset_location_cache();
    }

    #[test]
    fn blank_location_and_broken_json_read_as_empty() {
        let mut g = clean_env();
        let td = tempfile::tempdir().unwrap();
        g.set("APPDATA", Some(td.path().to_str().unwrap()));
        assert_eq!(read_location(), "");
        fs::create_dir_all(location_file().parent().unwrap()).unwrap();
        for text in ["{broken", "[]", r#"{"user_root": "  "}"#, r#"{"user_root": 5}"#, r#"{}"#] {
            fs::write(location_file(), text).unwrap();
            assert_eq!(read_location(), "", "{text}");
        }
        fs::write(location_file(), r#"{"user_root": "  D:/x  "}"#).unwrap();
        assert_eq!(read_location(), "D:/x");
    }

    #[test]
    fn dir_reachable_times_out_and_checks() {
        let td = tempfile::tempdir().unwrap();
        assert!(dir_reachable(td.path(), Duration::from_secs(2)));
        assert!(!dir_reachable(&td.path().join("없음"), Duration::from_secs(2)));
        assert!(!dir_reachable(Path::new(""), Duration::from_millis(200)));
    }

    #[test]
    fn default_roots_follow_env() {
        let mut g = clean_env();
        g.set("APPDATA", Some("/가짜/앱데이터"));
        g.set("LOCALAPPDATA", Some("  /가짜/로컬  "));
        assert_eq!(default_root(), PathBuf::from("/가짜/앱데이터").join("ErgoHub"));
        assert_eq!(local_root(), PathBuf::from("/가짜/로컬").join("ErgoHub"));
        assert_eq!(legacy_dir(), PathBuf::from("/가짜/앱데이터").join("MDesign"));
        g.set(ENV_LEGACY_DIR, Some("/가짜/옛"));
        assert_eq!(legacy_dir(), PathBuf::from("/가짜/옛"));
        g.set("APPDATA", Some("  "));
        assert!(default_root().ends_with(".config/ErgoHub"));
        g.set(ENV_DESKTOP_DIR, Some("/가짜/바탕"));
        assert_eq!(desktop_dir(), PathBuf::from("/가짜/바탕"));
    }

    // R0688 — 허브 자리는 ErgoHub, DrawBOM 자리는 알기만 한다. 새 환경변수 이름이 옛 이름보다 먼저
    #[test]
    fn hub_place_is_ergohub_and_drawbom_place_is_known_only() {
        let mut g = clean_env();
        let td = tempfile::tempdir().unwrap();
        let appdata = td.path().join("AppData");
        g.set("APPDATA", Some(appdata.to_str().unwrap()));
        g.set("LOCALAPPDATA", Some(td.path().join("Local").to_str().unwrap()));
        reset_location_cache();
        assert_eq!(default_root(), appdata.join("ErgoHub"));
        assert_eq!(local_root(), td.path().join("Local").join("ErgoHub"));
        assert_eq!(drawbom_root(), appdata.join("DrawBOM"));
        assert_eq!(drawbom_effective_root(), (appdata.join("DrawBOM"), None, false));
        assert_eq!(user_root().unwrap(), appdata.join("ErgoHub"));
        assert!(!appdata.join("DrawBOM").exists(), "옛 자리는 만들지 않는다");
        assert_eq!((PORTABLE_DATA, DRAWBOM_PORTABLE_DATA), ("ErgoHub_data", "DrawBOM_data"));
        // 옛 이름(DRAWBOM_USER_DIR)은 읽지 않는다 — DrawBOM 의 변수에 허브가 끌려가지 않는다(R0688)
        let (a, b) = (td.path().join("신"), td.path().join("구"));
        std::env::set_var("DRAWBOM_USER_DIR", &b);
        assert_eq!(env_user_dir(), None);
        std::env::remove_var("DRAWBOM_USER_DIR");
        g.set(ENV_USER_DIR, Some(a.to_str().unwrap()));
        assert_eq!(user_root().unwrap(), a);
        assert!(!is_portable());
        reset_location_cache();
    }

    #[test]
    fn portable_base_reads_ergohub_name_only() {
        let mut g = clean_env();
        let td = tempfile::tempdir().unwrap();
        let (new, old) = (td.path().join("신"), td.path().join("구"));
        std::env::set_var("DRAWBOM_PORTABLE_BASE", &old);
        assert_eq!(portable_base(), exe_dir(), "옛 이름은 읽지 않는다");
        std::env::remove_var("DRAWBOM_PORTABLE_BASE");
        g.set(ENV_PORTABLE_BASE, Some(new.to_str().unwrap()));
        assert_eq!(portable_base(), new);
        fs::create_dir_all(&new).unwrap();
        fs::write(new.join(PORTABLE_MARK), "{}").unwrap();
        assert_eq!(portable_root(), Some(new.join("ErgoHub_data")));
        assert_eq!(drawbom_portable_root(), new.join("DrawBOM_data"));
    }

    #[test]
    fn pick_base_order_env_then_mobile_then_home() {
        assert_eq!(pick_base(Some("/가짜/환경".into()), Some(Path::new("/가짜/앱")), || home_dir().join(".config")), PathBuf::from("/가짜/환경"));
        assert_eq!(pick_base(None, Some(Path::new("/가짜/앱")), || home_dir().join(".config")), PathBuf::from("/가짜/앱"));
        assert_eq!(pick_base(None, None, || home_dir().join(".config")), home_dir().join(".config"));
    }

    #[test]
    fn user_path_creates_parent_only() {
        let mut g = clean_env();
        let td = tempfile::tempdir().unwrap();
        g.set(ENV_USER_DIR, Some(td.path().to_str().unwrap()));
        let p = user_path("data/todo/board.json").unwrap();
        assert_eq!(p, td.path().join("data/todo/board.json"));
        assert!(p.parent().unwrap().is_dir() && !p.exists());
    }

    #[test]
    fn expand_vars_windows_rules() {
        let get = |n: &str| if n == "USERPROFILE" { Some("C:\\Users\\가짜".to_string()) } else { None };
        assert_eq!(expand_vars("%USERPROFILE%\\Desktop", &get), "C:\\Users\\가짜\\Desktop");
        assert_eq!(expand_vars("%NOPE%\\x", &get), "%NOPE%\\x");
        assert_eq!(expand_vars("100%\\x", &get), "100%\\x");
    }

    // 원본: tests/test_drawbom_drawing_path.py OpenAfterDistributeTest.test_4_win_path
    #[test]
    fn win_path_golden() {
        for (src, exp) in [
            ("Z:/a/b", "Z:\\a\\b"),
            ("Z:/a\\b", "Z:\\a\\b"),
            ("Z:/a/b/", "Z:\\a\\b"),
            ("Z:\\a\\b\\", "Z:\\a\\b"),
            ("", ""),
        ] {
            assert_eq!(win_path(src), exp, "{src}");
        }
    }

    // 파이썬 `ntpath.normpath` 가 낸 값(리눅스 python 3.14.4 로 뽑음)과 같은지 — 생성은 scripts 없이 아래 목록을 그대로 돌린 것.
    #[test]
    fn win_path_matches_ntpath_normpath() {
        let cases: &[(&str, &str)] = include!("data/normpath_cases.in");
        for (src, exp) in cases {
            assert_eq!(win_path(src), *exp, "{src:?}");
        }
    }
}
