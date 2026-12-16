//! 개선 요청 쓰기(원본 1.1.0 `drawbom/core/feedback.py`) — 순수 규칙. 화면·창은 모른다.
//!
//! 쓴 제목·내용을 **요청 하나당 파일 하나**로 공유 폴더에 저장한다(여러 사람이 동시에 써도 충돌 없게).
//! - 파일 이름: `YYYYMMDD-HHMMSS_<사용자명>_<제목 앞 20자>.md` — 못 쓰는 글자는 `_`, 같은 이름이면 `_2`·`_3`…
//!   쓰기는 같은 폴더 임시 파일(`~` 로 시작, `.tmp`) → 이름 붙이기(남의 파일을 덮지 않는다).
//! - 저장 폴더는 **배포판에 고정**: 빌드 때 `config/config.local.json` 의 `feedback_dir` 를 설치 폴더의 `resources/site.json` 에
//!   적어 넣고 앱은 그 파일에서 읽는다(원본과 같은 키·같은 모양). 개발 실행(디버그 빌드)에서 그 값이 없으면 `config/config.local.json` 을
//!   읽는다. 둘 다 없으면 빈 값("정해지지 않은 판"). **이 코드에는 폴더·주소가 들어 있지 않다.**
//! - 공유 폴더에 쓰지 못하면(끊김·권한·[`TIMEOUT`] 시간 초과) 이 PC 보관함(`<사용자 자리>/feedback_outbox`)에 저장하고,
//!   다음 시작 때 [`resend_outbox`] 가 공유 폴더로 옮긴다.
//! - 처음 한 번 안내(메뉴 위치): 설정 `ui.feedback_hint_shown` — [`should_show_hint`].
//!
//! 원본과 다른 점(`shortcut`): 이름 붙이기는 `fs::hard_link`(이미 있으면 실패 = 남의 파일을 덮지 않음)로 하고, 하드 링크를 못 쓰는 공유 폴더면
//! 있는지 보고 `fs::rename`(윈도 std 는 대상이 있으면 덮어쓰므로 그 사이 겹침 틈이 아주 작게 남는다 — 원본은 윈도 `os.rename` 이 거절).

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use chrono::NaiveDateTime;
use serde_json::{json, Value};

use crate::paths;

pub const SITE_REL: &str = "resources/site.json"; // 설치 폴더 아래(원본: drawbom/resources/site.json)
pub const CONFIG_REL: &str = "config/config.local.json"; // 저장소 루트 아래(개발 실행만)
pub const KEY: &str = "feedback_dir";
pub const OUTBOX_NAME: &str = "feedback_outbox";
pub const TIMEOUT: Duration = Duration::from_secs(5);
pub const TITLE_CHARS: usize = 20;
pub const EXT: &str = ".md";
pub const HINT_KEY: &str = "feedback_hint_shown";
pub const HINT_TEXT: &str = "개선 요청은 메뉴 줄 맨 오른쪽 [개선 요청 쓰기]에서 보낼 수 있습니다";
pub const NO_FOLDER_TEXT: &str = "개선 요청 폴더가 정해지지 않은 판입니다";
pub const SENT_TEXT: &str = "개선 요청을 보냈습니다";
pub const KEPT_TEXT: &str = "공유 폴더에 쓰지 못해 이 PC 에 보관했습니다 — 다음 실행 때 다시 보냅니다";
pub const TITLE_REQUIRED: &str = "제목을 쓰세요";
pub const BODY_REQUIRED: &str = "내용을 쓰세요";

/// 파일 이름에 못 쓰는 글자(원본 `_BAD` = `[<>:"/\\|?*\x00-\x1f]`)
fn is_bad(c: char) -> bool {
    matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (c as u32) < 0x20
}

// ── 저장 폴더(배포판 site.json → 개발 실행이면 config.local.json) ──────────────────────

fn read_json(path: &Path) -> Value {
    let Ok(text) = fs::read_to_string(path) else { return Value::Null };
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    match serde_json::from_str::<Value>(text) {
        Ok(v @ Value::Object(_)) => v,
        _ => Value::Null,
    }
}

fn value_of(d: &Value) -> String {
    d.get(KEY).and_then(Value::as_str).map(|s| s.trim().to_string()).unwrap_or_default()
}

/// 배포판이 폴더를 적어 둔 파일 — 설치 폴더(exe 옆) `resources/site.json`
pub fn site_file() -> PathBuf {
    paths::exe_dir().join(SITE_REL)
}

/// 개발 실행용 설정 파일 — 실행한 자리(저장소 루트)의 `config/config.local.json`
pub fn config_file() -> PathBuf {
    PathBuf::from(CONFIG_REL)
}

/// 개선 요청 저장 폴더. 순서: 배포판 `site.json` → (개발 실행만) `config/config.local.json` → "".
pub fn feedback_dir(site: Option<&Path>, config: Option<&Path>, frozen: bool) -> String {
    let v = value_of(&read_json(&site.map(Path::to_path_buf).unwrap_or_else(site_file)));
    if !v.is_empty() || frozen {
        return v;
    }
    value_of(&read_json(&config.map(Path::to_path_buf).unwrap_or_else(config_file)))
}

/// 이 빌드가 배포판인가(디버그 빌드가 아니면 배포판 — 개발 실행에서만 config.local.json 을 읽는다)
pub const FROZEN: bool = !cfg!(debug_assertions);

/// 빌드 때 `site.json` 에 적을 값(`config/config.local.json` 의 `feedback_dir` — 없으면 빈 값). 다른 키는 넣지 않는다.
pub fn site_payload(config: &Path) -> Value {
    json!({ KEY: value_of(&read_json(config)) })
}

/// 이 PC 보관함 — 사용자 자리 아래 `feedback_outbox`(`ERGOHUB_USER_DIR`·시연판이면 그 자리 아래, 아니면 `%APPDATA%\ErgoHub` 아래). 만들지 않는다.
pub fn outbox_dir() -> PathBuf {
    if paths::env_user_dir().is_some() || paths::portable_root().is_some() {
        if let Ok(r) = paths::user_root() {
            return r.join(OUTBOX_NAME);
        }
    }
    paths::default_root().join(OUTBOX_NAME)
}

// ── 요청 → 파일 이름·내용 ──────────────────────────────────────────────────────

/// 파일 이름 조각 — 줄바꿈·못 쓰는 글자를 `_` 로, 앞뒤 공백·점 제거, `limit` 자까지(원본 `safe_part`)
pub fn safe_part(text: &str, limit: Option<usize>, empty: &str) -> String {
    let mut s = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some(n) = limit {
        s = s.chars().take(n).collect();
    }
    let s: String = s.chars().map(|c| if is_bad(c) { '_' } else { c }).collect();
    let s = s.trim_matches(|c| c == ' ' || c == '.');
    if s.is_empty() {
        empty.to_string()
    } else {
        s.to_string()
    }
}

pub fn windows_user() -> String {
    ["USERNAME", "USER"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty())).unwrap_or_else(|| "unknown".into())
}

pub fn pc_name() -> String {
    ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        .or_else(|| fs::read_to_string("/etc/hostname").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
        .unwrap_or_else(|| "unknown".into())
}

/// 지금 시각(이 PC 시계)
pub fn now_local() -> NaiveDateTime {
    chrono::Local::now().naive_local()
}

/// 요청 한 건
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub title: String,
    pub body: String,
    pub program: String,
    pub version: String,
    pub tab: String,
    pub time: NaiveDateTime,
    pub user: String,
    pub host: String,
}

/// 요청 한 건 — 제목은 한 줄로(줄바꿈 → 공백). 제목·내용이 비면 오류 글(원본 `ValueError`).
#[allow(clippy::too_many_arguments)]
pub fn make_request(title: &str, body: &str, program: &str, version: &str, tab: &str, now: NaiveDateTime, user: &str, host: &str) -> Result<Request, String> {
    let t = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let b = body.replace("\r\n", "\n").trim_matches('\n').to_string();
    if t.is_empty() {
        return Err(TITLE_REQUIRED.into());
    }
    if b.trim().is_empty() {
        return Err(BODY_REQUIRED.into());
    }
    Ok(Request { title: t, body: b, program: program.into(), version: version.into(), tab: tab.trim().into(), time: now, user: user.into(), host: host.into() })
}

pub fn file_name(req: &Request) -> String {
    format!("{}_{}_{}{}", req.time.format("%Y%m%d-%H%M%S"), safe_part(&req.user, None, "unknown"), safe_part(&req.title, Some(TITLE_CHARS), "요청"), EXT)
}

pub fn render(req: &Request) -> String {
    let mut lines = vec![
        format!("# {}", req.title),
        String::new(),
        format!("- 작성 시각: {}", req.time.format("%Y-%m-%d %H:%M:%S")),
        format!("- Windows 사용자: {}", req.user),
        format!("- PC 이름: {}", req.host),
        format!("- 프로그램: {}", req.program),
        format!("- 판: {}", req.version),
    ];
    if !req.tab.is_empty() {
        lines.push(format!("- 보던 탭: {}", req.tab));
    }
    lines.extend([String::new(), "## 내용".into(), String::new(), req.body.clone(), String::new()]);
    lines.join("\n")
}

// ── 쓰기 ────────────────────────────────────────────────────────────────────

/// 같은 이름 뒤보기 — `name`, `stem_2.ext`, `stem_3.ext`… (원본 `candidates`, 상한 999)
fn candidates(name: &str) -> impl Iterator<Item = String> + '_ {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    std::iter::once(name.to_string()).chain((2..=999).map(move |i| format!("{stem}_{i}{ext}")))
}

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// `folder` 에 `name`(있으면 `_2`…)으로 쓴다 — 임시 파일 → 이름 붙이기. `make` 가 아니면 폴더를 만들지 않는다(없으면 NotFound).
/// `abort` 가 서면(시간 초과) 임시 파일을 지우고 TimedOut.
pub fn write_file(folder: &Path, name: &str, data: &[u8], make: bool, abort: &AtomicBool) -> io::Result<PathBuf> {
    if make {
        fs::create_dir_all(folder)?;
    } else if !folder.is_dir() {
        return Err(io::Error::new(io::ErrorKind::NotFound, format!("폴더가 없거나 접근할 수 없습니다: {}", folder.display())));
    }
    let stem: String = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name).chars().take(40).collect();
    let tmp = folder.join(format!("~{stem}.{}.{}.tmp", std::process::id(), TMP_SEQ.fetch_add(1, Ordering::Relaxed)));
    let result = (|| {
        let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(data)?;
        f.flush()?;
        f.sync_all()?;
        drop(f);
        for cand in candidates(name) {
            if abort.load(Ordering::SeqCst) {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "시간 초과"));
            }
            let dst = folder.join(&cand);
            if dst.exists() {
                continue;
            }
            match fs::hard_link(&tmp, &dst) {
                Ok(()) => return Ok(dst),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(_) => {
                    // 하드 링크를 못 쓰는 폴더 — 있는지 한 번 더 보고 이름 바꾸기(남는 틈은 모듈 설명)
                    if dst.exists() {
                        continue;
                    }
                    fs::rename(&tmp, &dst)?;
                    return Ok(dst);
                }
            }
        }
        Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("같은 이름이 너무 많습니다: {}", folder.join(name).display())))
    })();
    let _ = fs::remove_file(&tmp);
    result
}

/// `f(abort)` 를 따로 스레드에서 돌려 `timeout` 안에 끝난 결과. 안 끝나면 `abort` 를 세우고 TimedOut(네트워크 폴더가 응답하지 않을 때 —
/// 늦게 끝난 쪽은 임시 파일을 지우고 그만둔다).
pub fn with_timeout<T, F>(f: F, timeout: Duration) -> io::Result<T>
where
    T: Send + 'static,
    F: FnOnce(Arc<AtomicBool>) -> io::Result<T> + Send + 'static,
{
    let abort = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let a2 = abort.clone();
    std::thread::Builder::new().name("drawbom-feedback".into()).spawn(move || {
        let _ = tx.send(f(a2));
    })?;
    match rx.recv_timeout(timeout.max(Duration::from_millis(100))) {
        Ok(r) => r,
        Err(_) => {
            abort.store(true, Ordering::SeqCst);
            Err(io::Error::new(io::ErrorKind::TimedOut, format!("공유 폴더 응답 없음({}초 시간 초과)", timeout.as_secs_f32())))
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    /// "sent" | "kept" | "nofolder" | "error"
    pub status: &'static str,
    pub path: String,
    pub message: String,
    pub error: String,
}

/// 파일 쓰는 함수 모양(시험에서 느린 쓰기를 흉내 내려고 바꿔 끼운다)
pub type Writer = Arc<dyn Fn(&Path, &str, &[u8], bool, &AtomicBool) -> io::Result<PathBuf> + Send + Sync>;

fn default_writer() -> Writer {
    Arc::new(write_file)
}

fn err_text(e: &io::Error) -> String {
    format!("{:?}: {}", e.kind(), e)
}

/// 요청을 저장한다(예외 없음). 공유 폴더가 없거나 쓰지 못하면 보관함(`outbox`, 기본 [`outbox_dir`])에 "kept".
pub fn save(req: &Request, folder: &str, outbox: Option<&Path>, timeout: Duration) -> Saved {
    save_with(req, folder, outbox, timeout, default_writer())
}

pub fn save_with(req: &Request, folder: &str, outbox: Option<&Path>, timeout: Duration, writer: Writer) -> Saved {
    let name = file_name(req);
    let data = render(req).into_bytes();
    if folder.trim().is_empty() {
        return Saved { status: "nofolder", path: String::new(), message: NO_FOLDER_TEXT.into(), error: String::new() };
    }
    let (f, n, d, w) = (PathBuf::from(folder), name.clone(), data.clone(), writer.clone());
    let err = match with_timeout(move |abort| w(&f, &n, &d, false, &abort), timeout) {
        Ok(p) => return Saved { status: "sent", path: p.display().to_string(), message: SENT_TEXT.into(), error: String::new() },
        Err(e) => err_text(&e),
    };
    let ob = outbox.map(Path::to_path_buf).unwrap_or_else(outbox_dir);
    match write_file(&ob, &name, &data, true, &AtomicBool::new(false)) {
        Ok(p) => Saved { status: "kept", path: p.display().to_string(), message: KEPT_TEXT.into(), error: err },
        Err(e2) => Saved { status: "error", path: String::new(), message: format!("개선 요청을 저장하지 못했습니다: {e2}"), error: format!("{err} / {}", err_text(&e2)) },
    }
}

/// 보관함에 남은 요청 파일(이름 순). 없으면 비어 있음.
pub fn pending(outbox: Option<&Path>) -> Vec<PathBuf> {
    let d = outbox.map(Path::to_path_buf).unwrap_or_else(outbox_dir);
    let Ok(rd) = fs::read_dir(&d) else { return vec![] };
    let mut v: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension().map(|x| format!(".{}", x.to_string_lossy().to_lowercase()) == EXT).unwrap_or(false)
                && !p.file_name().map(|n| n.to_string_lossy().starts_with('~')).unwrap_or(true)
        })
        .collect();
    v.sort();
    v
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Resent {
    pub sent: usize,
    pub left: usize,
    pub error: String,
}

/// 보관함 파일을 공유 폴더로 옮긴다(같은 이름이 있으면 번호). 한 건이라도 못 쓰면 거기서 멈추고 남은 것은 다음에.
pub fn resend_outbox(folder: &str, outbox: Option<&Path>, timeout: Duration) -> Resent {
    let files = pending(outbox);
    let mut out = Resent { sent: 0, left: files.len(), error: String::new() };
    if files.is_empty() || folder.trim().is_empty() {
        return out;
    }
    for p in files {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let data = match fs::read(&p) {
            Ok(d) => d,
            Err(e) => {
                out.error = err_text(&e);
                break;
            }
        };
        let f = PathBuf::from(folder);
        if let Err(e) = with_timeout(move |abort| write_file(&f, &name, &data, false, &abort), timeout) {
            out.error = err_text(&e);
            break;
        }
        let _ = fs::remove_file(&p);
        out.sent += 1;
        out.left -= 1;
    }
    out
}

// ── 처음 한 번 안내 ───────────────────────────────────────────────────────────

/// 메뉴 위치 안내를 띄울까 — 아직 안 보였고 시연판·시험(smoke) 실행이 아닐 때
pub fn should_show_hint(sec: &Value, portable: bool, smoke: bool) -> bool {
    if portable || smoke {
        return false;
    }
    !sec.get(HINT_KEY).and_then(Value::as_bool).unwrap_or(false)
}
