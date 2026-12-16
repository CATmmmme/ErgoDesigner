//! 설정 저장 위치 바꾸기 — 설정 창 [저장 위치] 쪽이 쓴다. 원본: drawbom/core/location.py (0.4.0, 사용자 요청 2026-09-29)
//!
//! 사용자 자리(설정·할 일·바로가기·도면 검색 색인·판정·백업 — [`paths::user_root`])를 사용자가 고른 폴더로 옮긴다.
//! - 고른 위치는 기본 자리의 `location.json`(`{"user_root": 경로}`)에만 적는다. 적용은 다시 시작해야 한다(한 프로세스는 처음 정한 자리를 끝까지 쓴다).
//! - **지금 데이터 옮기기**([`copy_data`] — 복사 후 파일 수·크기 검증, 옛 자리는 지우거나 이름을 바꾸지 않고 그대로 남김. 단 할 일 동기화 폴더 표식은 옮긴다 — [`move_sync_mark`]) / **새 위치의 데이터 쓰기**(위치만 바꿈) / 취소.
//! - 새 위치에 이미 ErgoHub 데이터가 있으면 옮기기를 하지 않는다(덮어쓰지 않음 — [`LocationError::TargetHasData`]).
//! - 네트워크 경로(UNC·매핑 드라이브)는 경고 문구([`NETWORK_WARNING`]).
//! - **한 사람 전용**(사용자 결정 2026-09-29): 고른 폴더에 소유 표시([`owner`] — 사용자·PC 이름 해시)를 남기고, 다른 사용자의 표시가 있는 폴더는 고를 수 없다.
//!   같은 사용자의 다른 PC 는 허용 + 알림.
//! - 캐시(`%LOCALAPPDATA%`·`%TEMP%` — 글꼴 사본·업데이트 풀기)는 옮기지 않는다(원래 사용자 자리에 없다).
//!
//! - **DrawBOM 의 자리는 고를 수 없다**(R0688, [`super::split::is_drawbom_folder`]) — 같은 폴더를 두 프로그램이 쓰면 서로 영향을 준다.
//!
//! 시연판(`portable.json`)에서는 사용자 자리가 `ErgoHub_data` 라 이 창을 쓰지 않는다([`paths::is_portable`] — 화면이 막는다).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::json;

use crate::{owner, paths, settings};

/// 새 위치에 이것 중 하나라도 있으면 "ErgoHub 데이터가 있다"로 본다
pub const DATA_MARKERS: [&str; 6] = ["settings.json", "data", "backups", "legacy", "migrated_from_mdesign.json", super::split::MARKER_FILE];
const SKIP_SUFFIXES: [&str; 2] = [".tmp", ".lock"];
pub const NETWORK_WARNING: &str = "네트워크 폴더입니다. 여러 PC 가 같은 폴더를 동시에 쓰면 설정이 덮어써질 수 있습니다(파일 잠금으로 줄지만 완전하지 않습니다). 설정·할 일·도면 검색 색인 등 사내 정보가 그 폴더에 저장됩니다. 연결이 끊기면 시작할 때 기본 자리를 임시로 씁니다.";

/// DrawBOM 의 자리를 고르려 할 때 알리는 글(R0688)
pub const DRAWBOM_FOLDER_TEXT: &str = "DrawBOM 이 쓰는 자료 폴더입니다 — ErgoHub 는 DrawBOM 과 같은 폴더를 쓰지 않습니다(서로 영향을 줍니다). 다른 폴더를 고르세요.";

/// 원본의 예외 네 가지 — 글은 사용자에게 그대로 보인다
#[derive(Debug)]
pub enum LocationError {
    /// 옮길 곳에 이미 ErgoHub 데이터가 있다(덮어쓰지 않는다)
    TargetHasData(String),
    /// 다른 사용자의 소유 표시가 있는 폴더
    Owner(String),
    /// 복사한 파일 수·크기가 원본과 다르다
    Verify(String),
    /// 같거나 서로 안에 있는 폴더(원본 ValueError)
    Value(String),
    Io(io::Error),
}

impl std::fmt::Display for LocationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LocationError::TargetHasData(s) | LocationError::Owner(s) | LocationError::Verify(s) | LocationError::Value(s) => f.write_str(s),
            LocationError::Io(e) => write!(f, "{e}"),
        }
    }
}
impl std::error::Error for LocationError {}
impl From<io::Error> for LocationError {
    fn from(e: io::Error) -> Self {
        LocationError::Io(e)
    }
}

/// `os.path.normcase(os.path.normpath(os.path.abspath(p)))` — 윈도에서는 소문자·`\`
pub fn norm(p: &Path) -> String {
    let abs = if p.is_absolute() { p.to_path_buf() } else { std::env::current_dir().unwrap_or_default().join(p) };
    let mut out = PathBuf::new();
    for c in abs.components() {
        match c {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    let s = out.to_string_lossy().to_string();
    if cfg!(windows) { s.replace('/', "\\").to_lowercase() } else { s }
}

fn sep() -> char {
    std::path::MAIN_SEPARATOR
}

pub fn current_root() -> io::Result<PathBuf> {
    paths::user_root()
}

pub fn is_default(p: &Path) -> bool {
    norm(p) == norm(&paths::default_root())
}

/// UNC(`\\서버\공유`) 이거나 네트워크 드라이브(매핑 드라이브 — `GetDriveTypeW` == `DRIVE_REMOTE`). `is_remote_drive` 로 드라이브 종류를 가르는 부분만 바꿔 시험한다.
pub fn is_network_path_with(p: &str, is_remote_drive: &dyn Fn(&str) -> bool) -> bool {
    let s = p.trim();
    if s.starts_with("\\\\") || s.starts_with("//") {
        return true;
    }
    let b: Vec<char> = s.chars().collect();
    if b.len() < 2 || b[1] != ':' {
        return false;
    }
    is_remote_drive(&format!("{}:\\", b[0]))
}

pub fn is_network_path(p: &str) -> bool {
    is_network_path_with(p, &drive_is_remote)
}

#[cfg(windows)]
fn drive_is_remote(root: &str) -> bool {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::GetDriveTypeW;
    const DRIVE_REMOTE: u32 = 4;
    // SAFETY: 널 끝 UTF-16 문자열(HSTRING)을 넘기는 읽기 전용 호출이다.
    unsafe { GetDriveTypeW(&HSTRING::from(root)) == DRIVE_REMOTE }
}

#[cfg(not(windows))]
fn drive_is_remote(_root: &str) -> bool {
    false
}

/// 폴더에 ErgoHub 데이터(설정 파일·data 폴더 등)가 있나
pub fn has_data(p: &Path) -> bool {
    DATA_MARKERS.iter().any(|m| p.join(m).exists())
}

/// 바꾸기 전 확인(원본 `plan` 의 dict — 같은 키)
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Plan {
    pub new: String,
    pub current: String,
    pub same: bool,
    /// 한쪽이 다른 쪽 안
    pub nested: bool,
    pub network: bool,
    pub exists: bool,
    pub has_data: bool,
    pub default: bool,
    /// "none" | "mine" | "mine_other_pc" | "other"
    pub owner: String,
    pub blocked: bool,
    /// DrawBOM 이 쓰는(쓰던) 자리이거나 그 안 — 고를 수 없다
    pub drawbom: bool,
    pub warnings: Vec<String>,
}

pub fn plan(new_root: &str) -> io::Result<Plan> {
    plan_with(new_root, &is_network_path)
}

pub fn plan_with(new_root: &str, network: &dyn Fn(&str) -> bool) -> io::Result<Plan> {
    let new = PathBuf::from(new_root);
    let cur = current_root()?;
    let (a, b) = (norm(&new), norm(&cur));
    let nested = a != b && (a.starts_with(&format!("{b}{}", sep())) || b.starts_with(&format!("{a}{}", sep())));
    let exists = new.is_dir();
    let default = is_default(&new);
    let mut p = Plan {
        new: new_root.to_string(),
        current: cur.display().to_string(),
        same: a == b,
        nested,
        network: network(new_root),
        exists,
        has_data: exists && has_data(&new),
        default,
        owner: String::new(),
        blocked: false,
        drawbom: super::split::is_drawbom_folder(&new),
        warnings: vec![],
    };
    let st = if default || !exists { owner::Status::None } else { owner::check(&new) };
    p.owner = st.as_str().to_string();
    p.blocked = st == owner::Status::Other || nested || p.drawbom;
    if matches!(st, owner::Status::Other | owner::Status::MineOtherPc) {
        p.warnings.push(st.text().to_string());
    }
    if p.network {
        p.warnings.push(NETWORK_WARNING.to_string());
    }
    if p.has_data {
        p.warnings.push("새 위치에 이미 ErgoHub 데이터가 있습니다 — '지금 데이터 옮기기' 는 덮어쓰지 않으므로 할 수 없고, '새 위치의 데이터 쓰기' 로 그 데이터를 쓸 수 있습니다.".to_string());
    }
    if nested {
        p.warnings.push("지금 자리와 새 위치가 서로 안에 들어 있습니다 — 다른 폴더를 고르세요.".to_string());
    }
    if p.drawbom {
        p.warnings.push(DRAWBOM_FOLDER_TEXT.to_string());
    }
    Ok(p)
}

fn files_of(root: &Path) -> Vec<PathBuf> {
    fn walk(d: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else {
                let name = e.file_name().to_string_lossy().to_string();
                // 할 일 동기화 폴더 표식(R0688)은 일반 복사에서 뺀다 — 검증(파일 수·크기)은 사용자 자료만 세고, 표식은 복사가 끝난 뒤 [`move_sync_mark`] 가 새 폴더로 옮긴다(옛 자리에는 남기지 않는다)
                let skip = name == paths::LOCATION_FILE || name == "settings.json.lock" || name == owner::OWNER_FILE || name == crate::todosync::state::FOLDER_MARK || SKIP_SUFFIXES.iter().any(|s| name.ends_with(s));
                if !skip {
                    out.push(p);
                }
            }
        }
    }
    let mut out = vec![];
    walk(root, &mut out);
    out.sort();
    out
}

/// 복사 결과(원본 dict) — 수·크기는 실측
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CopyResult {
    pub files: usize,
    pub bytes: u64,
    pub src: String,
    pub dst: String,
    /// 알릴 것이 있으면 한 줄(없으면 빈 글)
    pub note: String,
}

pub(crate) fn copy_default(a: &Path, b: &Path) -> io::Result<()> {
    // shutil.copy2 — 내용과 수정 시각까지
    fs::copy(a, b)?;
    if let Ok(m) = fs::metadata(a).and_then(|m| m.modified()) {
        if let Ok(f) = fs::OpenOptions::new().write(true).open(b) {
            let _ = f.set_modified(m);
        }
    }
    Ok(())
}

/// `src` 의 사용자 데이터를 `dst` 로 복사하고 검증한다(파일 수·크기). 옛 자리는 그대로 둔다.
pub fn copy_data(src: &Path, dst: &Path, progress: Option<&dyn Fn(usize, usize)>) -> Result<CopyResult, LocationError> {
    copy_data_with(src, dst, progress, &copy_default)
}

/// `copier` 로 복사 한 개를 바꿔 끼운다(검증 실패 시험용 — 원본 시험의 `shutil.copy2` 대체)
pub fn copy_data_with(src: &Path, dst: &Path, progress: Option<&dyn Fn(usize, usize)>, copier: &dyn Fn(&Path, &Path) -> io::Result<()>) -> Result<CopyResult, LocationError> {
    if dst.is_dir() && !is_default(dst) && owner::check(dst) == owner::Status::Other {
        return Err(LocationError::Owner(format!("다른 사용자가 쓰는 폴더라 옮길 수 없습니다: {}", dst.display())));
    }
    if super::split::is_drawbom_folder(dst) {
        return Err(LocationError::Value(DRAWBOM_FOLDER_TEXT.to_string()));
    }
    let (a, b) = (norm(src), norm(dst));
    if a == b || b.starts_with(&format!("{a}{}", sep())) || a.starts_with(&format!("{b}{}", sep())) {
        return Err(LocationError::Value(format!("지금 자리와 같거나 서로 안에 있는 폴더로는 옮길 수 없습니다: {}", dst.display())));
    }
    if dst.is_dir() && has_data(dst) {
        return Err(LocationError::TargetHasData(format!("새 위치에 이미 ErgoHub 데이터가 있어 덮어쓰지 않습니다: {}", dst.display())));
    }
    let files = files_of(src);
    fs::create_dir_all(dst)?;
    let mut total = 0u64;
    for (i, f) in files.iter().enumerate() {
        let rel = f.strip_prefix(src).unwrap_or(f);
        let t = dst.join(rel);
        if let Some(parent) = t.parent() {
            fs::create_dir_all(parent)?;
        }
        copier(f, &t)?;
        total += fs::metadata(f)?.len();
        if let Some(p) = progress {
            p(i + 1, files.len());
        }
    }
    // 검증 — 원본 목록의 파일마다 대상에 같은 크기로 있는가 + 수
    let mut bad: Vec<String> = vec![];
    for f in &files {
        let rel = f.strip_prefix(src).unwrap_or(f);
        let same = matches!((fs::metadata(dst.join(rel)), fs::metadata(f)), (Ok(t), Ok(s)) if t.len() == s.len());
        if !same {
            bad.push(rel.display().to_string());
        }
    }
    let copied = files_of(dst);
    if !bad.is_empty() || copied.len() < files.len() {
        return Err(LocationError::Verify(format!(
            "복사 검증 실패 — 다른 파일 {}개({}) · 원본 {}개 / 대상 {}개",
            bad.len(),
            bad.iter().take(5).cloned().collect::<Vec<_>>().join(", "),
            files.len(),
            copied.len()
        )));
    }
    let note = move_sync_mark(src, dst)?;
    Ok(CopyResult { files: files.len(), bytes: total, src: src.display().to_string(), dst: dst.display().to_string(), note })
}

/// 할 일 동기화 폴더 표식(R0688 2회차 고침 4)을 옛 자리에서 새 자리로 **옮긴다** — 새 폴더에 쓰고 옛 폴더에서는 지운다.
/// 표식은 "이 폴더가 연결한 그 폴더"라는 뜻이라 데이터와 같이 가야 옮긴 뒤 다시 연결하지 않아도 이어진다(다시 연결하면 그사이 다른 기기에서 고친 할 일이 충돌 사본이 된다).
/// 옛 폴더에 남기지 않는 것은 옛 사본으로 돌아가면 동기화가 멈추게 하려는 것이다(옛 사본은 낡았다).
/// 옛 폴더의 표식을 지우지 못하면(읽기 전용 등) 옮기기는 성공으로 두고 알릴 글을 돌려준다. 새 폴더에 쓰지 못하면 오류(위치는 바뀌지 않고 옛 표식도 그대로).
/// 표식이 없으면(연결하지 않았다) 아무것도 하지 않고 빈 글.
fn move_sync_mark(src: &Path, dst: &Path) -> Result<String, LocationError> {
    let rel = Path::new(crate::tools::todo::store::DATA_REL).join(crate::todosync::state::FOLDER_MARK);
    let old = src.join(&rel);
    let Ok(id) = fs::read_to_string(&old) else { return Ok(String::new()) };
    crate::todosync::state::write_atomic(&dst.join(&rel), id.as_bytes(), false).map_err(|e| LocationError::Io(io::Error::other(e.to_string())))?;
    Ok(match fs::remove_file(&old) {
        Ok(()) => String::new(),
        Err(e) => format!("할 일 동기화 표식을 옛 자리에서 지우지 못했어요({e}) — 옛 폴더로 돌아가 쓰면 두 폴더가 같은 연결로 보여요. 옛 폴더의 {} 파일을 지워 주세요.", crate::todosync::state::FOLDER_MARK),
    })
}

/// `location.json` 에 새 자리를 적는다(기본 자리면 빈 값 — 기본으로 되돌림). 원자적으로 쓴다.
/// 적용은 다시 시작한 뒤(이 프로세스의 [`paths::user_root`] 는 그대로). 쓴 파일 경로를 돌려준다.
pub fn set_location(new_root: Option<&Path>) -> Result<PathBuf, LocationError> {
    let val = match new_root {
        Some(p) if !is_default(p) => normpath(p),
        _ => String::new(),
    };
    if !val.is_empty() {
        let v = Path::new(&val);
        if super::split::is_drawbom_folder(v) {
            return Err(LocationError::Value(DRAWBOM_FOLDER_TEXT.to_string()));
        }
        if v.is_dir() && owner::check(v) == owner::Status::Other {
            return Err(LocationError::Owner(format!("다른 사용자가 쓰는 폴더라 고를 수 없습니다: {val}")));
        }
        owner::claim(v).map_err(|e| if e.kind() == io::ErrorKind::PermissionDenied { LocationError::Owner(e.to_string()) } else { LocationError::Io(e) })?; // 이 사용자 전용 표시(이미 있으면 그대로)
    }
    let f = paths::location_file();
    if let Some(parent) = f.parent() {
        fs::create_dir_all(parent)?;
    }
    settings::atomic_write_text(&f, &(settings::dumps(&json!({"user_root": val})) + "\n"))?;
    Ok(f)
}

/// `os.path.normpath` — `.`·`..`·겹친 구분자를 정리(경로가 존재하지 않아도 됨, 상대 경로는 그대로 둔다)
fn normpath(p: &Path) -> String {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            std::path::Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out.to_string_lossy().to_string()
}

/// 다시 시작하면 쓸 자리(`location.json` 지금 값 — 비었으면 기본 자리)
pub fn pending_root() -> String {
    let r = paths::read_location();
    if r.is_empty() { paths::default_root().display().to_string() } else { r }
}

/// `location.json` 이 가리키는 자리가 지금 쓰는 자리와 다른가(다시 시작해야 적용)
pub fn restart_needed() -> bool {
    if paths::env_user_dir().is_some() {
        return false;
    }
    match current_root() {
        Ok(cur) => norm(Path::new(&pending_root())) != norm(&cur),
        Err(_) => false,
    }
}
