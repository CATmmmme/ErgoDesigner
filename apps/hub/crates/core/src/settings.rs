//! 앱 설정 — JSON 파일 하나(`user_path("settings.json")`)에 도구별 섹션으로 둔다. 원본: drawbom/core/settings.py
//!
//! - 저장은 원자적이다(같은 폴더의 임시 파일에 쓰고 바꿔 끼움 — 읽는 쪽이 잡고 있으면 잠깐 재시도).
//! - DrawBOM·DrawBOM_filer(그리고 이 Rust 판)가 같은 파일을 쓴다. 섹션 저장([`update_section`]·[`modify`])은
//!   잠금 파일(`settings.json.lock`) 안에서 최신 파일을 다시 읽어 얹는다([`locked`]).
//! - 파일이 없거나 깨졌으면 기본값을 돌려준다([`load_ex`] 는 오류 문구도 반환). 저장할 때 깨진 원본은
//!   `.broken_날짜_시각` 으로 보존하고, 읽기·보존에 실패하면 저장하지 않는다.
//! - 모르는 키(다음 판이 넣은 것·이전된 옛 값)는 지우지 않고 그대로 둔다 — 키 순서도 파이썬 판과 같다
//!   (기본값 키가 먼저, 그 뒤에 파일에만 있던 키가 읽은 순서대로).
//! - 형식 번호(`schema`): 읽을 때 옛 형식이면 [`MIGRATIONS`] 로 올린다. 이 판보다 새 형식으로 저장된 파일은 덮어쓰지
//!   않는다([`Error::NewerSchema`]).
//! - `settings.json` 을 쓰기 직전 정상 원본을 `settings.json.prev` 한 벌로 남긴다(내용이 바뀔 때만).
//!
//! 쓰는 글 모양은 `json.dumps(data, ensure_ascii=False, indent=2) + "\n"` 과 같다 — 파이썬 판이 다시 읽고,
//! 파이썬 판이 쓴 파일은 같은 글자로 되쓴다(시험이 파이썬 판 출력과 바이트로 견준다).

use std::collections::HashMap;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Condvar, LazyLock, Mutex, MutexGuard};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use crate::paths;

pub const SETTINGS_FILE: &str = "settings.json";
pub const SCHEMA: i64 = 1;
/// 형식 이전 — `MIGRATIONS[n - 1]` 이 schema n 의 설정을 n + 1 로 고쳐 돌려준다. 판이 [`SCHEMA`] 를 올릴 때 함수 하나를
/// 끝에 더한다(늘 `MIGRATIONS.len() == SCHEMA - 1`). 지금은 이전할 것이 없다.
pub const MIGRATIONS: &[fn(Value) -> Value] = &[];
pub const PREV_SUFFIX: &str = ".prev";

/// 바꿔 끼우기 재시도 시간(다른 프로그램이 그 파일을 읽는 중일 때).
pub const REPLACE_RETRY_SEC: f64 = 3.0;
/// 읽기 재시도 시간(다른 프로그램이 바꿔 끼우는 순간) — 화면 스레드가 오래 멈추지 않게 짧게.
pub const READ_RETRY_SEC: f64 = 0.8;
/// 설정 잠금 대기 상한 — 넘으면 저장을 중단하고 재시도 안내.
pub const LOCK_TIMEOUT_SEC: f64 = 10.0;
pub const LOCK_SUFFIX: &str = ".lock";

/// 설정 저장·읽기 오류. 원본의 OSError·TimeoutError·NewerSchemaError(OSError 의 하위) 에 해당한다.
#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// 잠금을 얻지 못함(다른 창이 저장 중).
    Timeout(String),
    /// 저장된 설정이 이 판보다 새 형식 — 덮어쓰지 않는다.
    NewerSchema(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::Timeout(m) | Error::NewerSchema(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

// ════════════════════════════════════════════════════════════════════════
//  기본값·합치기·형식 번호
// ════════════════════════════════════════════════════════════════════════

/// 도구별 섹션 기본값. 경로·목록은 비워 둔다. 키 순서가 저장 파일의 키 순서다(원본 `DEFAULTS`).
fn build_defaults() -> Value {
    json!({
        "schema": SCHEMA,
        // 도면 경로 채우기 (옛 settings.ini [설정]) — 키 이름은 옛 도구 내부 cfg 이름.
        "drawing_path": {
            "excel": "",
            "sheet": "",
            "dirs": [],
            "recursive": true,
            "exts": ".pdf, .dwg",
            "header_text": "도면번호",
            "source_col": "E",
            "write_col": "K",
            "status_col": "",
            "path_type": "file",
            "hyperlink": true,
            "strip_paren": true,
            "skip_if_filled": false,
            "overwrite_excel": false,
            "do_copy": true,
            "copy_dir": "도면파일",
            "dup_action": "keep_first",
            "copy_all": false,
            "excl_kws": "폐기",
            "excl_mode": "search",
            // 대체 문구(원본 1.0.0 — core.drawing_path.DEFAULT_SUBST 와 같다): 못 찾으면 A↔B 로 바꿔 다시 찾기
            "subst": [{"a": "O000", "b": "O00", "mode": "both", "ic": true, "on": true,
                       "memo": "영문 O 뒤 0 셋 = 0 둘(조항 1, 2026-09-29)"}],
        },
        // 분류별 배포 (옛 classmap.ini)
        "classify": {
            "class_map": {},          // 분류명칭 -> 폴더 (키 대소문자 보존)
            "work_dir": "",
            "class_col": "I",
            "path_col": "",
            "result_col": "",
            "class_excl_kws": "",     // 이 단어가 들어 있는 분류명칭은 배포 제외(| 또는 쉼표로 여러 개)
        },
        // 도면 위치 검색 (옛 drawing_index_rules.json). 정확히 일치 폴더 이름·경로는 비워 둔다.
        "drawing_index": {
            "exclude_classes": [],
            "exclude_keywords": ["폐기"],
            "link_to_server": true,
            "max_results": 1000,
            "target_root": "",
            "target_roots": [],
            // 앱 안 검색기(drawbom.core.drawing_search) — 색인 파일은 user_path("data/drawing_search")
            "max_results_view": 500,  // 결과 표에 보일 최대 행 수(전체 건수는 따로 보인다)
            "stale_days": 7,          // 색인이 이보다 오래되면 "경로색인 권장"
            "recent_queries": [],     // 최근 검색어(이 PC 에만 — 설정 내보내기에서 뺀다)
            "auto_index": true,       // 자동 경로색인 매일 09:00·17:00
        },
        "bom_compare": {
            "last_export_dir": "",
        },
        // 할 일 관리 — PC 개인 상태. 할 일 데이터 자체는 설정이 아니라 user_path("data/todo") 에 있다.
        "todo": {
            "page": "kanban",         // kanban / calendar / trash / board
            "hide_done": false,       // 달력에서 완료 숨기기
        },
    })
}

static DEFAULTS: LazyLock<Value> = LazyLock::new(build_defaults);

/// 기본값의 사본.
pub fn defaults() -> Value {
    DEFAULTS.clone()
}

/// 설정 파일 경로(`user_root()/settings.json`). 사용자 자리를 만든다.
pub fn settings_path() -> io::Result<PathBuf> {
    paths::user_path(SETTINGS_FILE)
}

/// `over` 를 `base` 위에 얹는다. 둘 다 객체인 키만 안으로 들어가 합친다. 키 순서는 `base` 먼저, 새 키는 뒤에.
pub fn deep_merge(base: &Value, over: &Value) -> Value {
    let mut out = base.clone();
    if let (Some(o), Some(ov)) = (out.as_object_mut(), over.as_object()) {
        for (k, v) in ov {
            match o.get_mut(k) {
                Some(cur) if cur.is_object() && v.is_object() => *cur = deep_merge(cur, v),
                _ => {
                    o.insert(k.clone(), v.clone());
                }
            }
        }
    }
    out
}

/// 저장된 설정의 형식 번호(없거나 정수가 아니거나 1보다 작으면 1 — 처음 형식. bool·실수도 1).
pub fn file_schema(raw: &Value) -> i64 {
    let Some(Value::Number(n)) = raw.get("schema") else { return 1 };
    match n.as_i64() {
        Some(v) if v >= 1 => v,
        Some(_) => 1,
        // i64 를 넘는 큰 양의 정수도 정수다(파이썬 int) — 새 형식으로 본다.
        None if n.to_string().bytes().all(|b| b.is_ascii_digit()) => i64::MAX,
        None => 1,
    }
}

/// 옛 형식 설정을 [`MIGRATIONS`] 로 한 단계씩 지금 형식([`SCHEMA`])까지 올린다. 같거나 새 형식은 그대로.
pub fn migrate(mut raw: Value) -> Value {
    let mut n = file_schema(&raw);
    while n < SCHEMA {
        raw = MIGRATIONS[(n - 1) as usize](raw);
        n += 1;
        if let Some(o) = raw.as_object_mut() {
            o.insert("schema".to_string(), json!(n));
        }
    }
    raw
}

/// 이 판보다 새 판이 저장한 설정이면 알림 문구, 아니면 "".
pub fn newer_warning(data: &Value) -> String {
    let n = file_schema(data);
    if n <= SCHEMA {
        return String::new();
    }
    format!(
        "설정 파일을 더 새 판(형식 {n})이 저장해, 이 판(형식 {SCHEMA})은 설정을 저장하지 않습니다(바꾼 설정은 끄면 사라짐). 새 판으로 업데이트하세요."
    )
}

/// `json.dumps(value, ensure_ascii=False, indent=2)` 와 같은 글.
pub fn dumps(value: &Value) -> String {
    serde_json::to_string_pretty(value).expect("JSON 값은 늘 글로 바꿀 수 있다")
}

// ════════════════════════════════════════════════════════════════════════
//  읽기
// ════════════════════════════════════════════════════════════════════════

/// 파이썬 예외 이름으로 부르는 오류 종류 — 화면에 보이는 문구("(PermissionError: …)")를 원본과 맞춘다.
fn py_error_name(e: &io::Error) -> &'static str {
    use io::ErrorKind::*;
    match e.kind() {
        NotFound => "FileNotFoundError",
        PermissionDenied => "PermissionError",
        AlreadyExists => "FileExistsError",
        TimedOut => "TimeoutError",
        IsADirectory => "IsADirectoryError",
        NotADirectory => "NotADirectoryError",
        Interrupted => "InterruptedError",
        _ => "OSError",
    }
}

/// 원본·해석한 객체·손상 문구. 없는 파일만 허용하고 접근 실패는 `Err`.
type ReadOutcome = (Option<Vec<u8>>, Option<Value>, String);

pub(crate) fn read_settings(p: &Path) -> io::Result<ReadOutcome> {
    let old = match fs::read(p) {
        Ok(b) => b,
        // 저장 경로의 엄격 읽기는 locked() 가 먼저 폴더·잠금 파일을 연 뒤에만 하므로 파일 없음으로 본다.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((None, None, String::new())),
        Err(e) => return Err(e),
    };
    let body = old.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(&old);
    let text = match std::str::from_utf8(body) {
        Ok(t) => t,
        Err(e) => {
            let pos = e.valid_up_to();
            let why = match (body.get(pos), e.error_len()) {
                (_, None) => "unexpected end of data",
                (Some(b), _) if !(0xC2..=0xF4).contains(b) && (*b >= 0x80) => "invalid start byte",
                _ => "invalid continuation byte",
            };
            let msg = format!(
                "설정 파일을 읽지 못해 기본값을 씁니다(UnicodeDecodeError: 'utf-8' codec can't decode byte 0x{:02x} in position {}: {})",
                body.get(pos).copied().unwrap_or(0),
                pos,
                why
            );
            return Ok((Some(old), None, msg));
        }
    };
    match serde_json::from_str::<Value>(text) {
        Err(e) => {
            let msg = format!("설정 파일을 읽지 못해 기본값을 씁니다(JSONDecodeError: {e})");
            Ok((Some(old), None, msg))
        }
        Ok(raw) if raw.is_object() => Ok((Some(old), Some(raw), String::new())),
        Ok(_) => Ok((Some(old), None, "설정 파일 형식이 맞지 않아 기본값을 씁니다(최상위가 객체가 아님)".to_string())),
    }
}

fn resolve(path: Option<&Path>) -> io::Result<PathBuf> {
    match path {
        Some(p) => Ok(p.to_path_buf()),
        None => settings_path(),
    }
}

/// 읽기 접근 실패를 원본 문구("설정 파일을 읽지 못했습니다(PermissionError: …)")로 — 종류(`kind`)는 그대로 둔다.
fn strict_read_error(e: &io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("설정 파일을 읽지 못했습니다({}: {})", py_error_name(e), e))
}

/// `(설정, 오류문구)`. 저장용 `strict` 읽기는 접근 실패 시 기본값 대신 오류.
pub fn load_ex(path: Option<&Path>, strict: bool) -> Result<(Value, String), Error> {
    let p = resolve(path)?;
    match read_settings(&p) {
        Err(e) => {
            if strict {
                Err(Error::Io(strict_read_error(&e)))
            } else {
                Ok((defaults(), format!("설정 파일을 읽지 못해 기본값을 씁니다({}: {})", py_error_name(&e), e)))
            }
        }
        Ok((_old, raw, err)) => {
            let data = match raw {
                Some(r) => deep_merge(&DEFAULTS, &migrate(r)),
                None => defaults(),
            };
            Ok((data, err))
        }
    }
}

/// 설정 전체. 없는 키는 기본값으로 채운다. 읽지 못하면 기본값(오류 문구가 필요하면 [`load_ex`]).
pub fn load(path: Option<&Path>) -> Value {
    load_ex(path, false).map(|(d, _)| d).unwrap_or_else(|_| defaults())
}

/// 섹션 하나(기본값이 채워진 사본). 객체가 아니면 빈 객체.
pub fn get_section(name: &str, path: Option<&Path>) -> Value {
    match load(path).get(name) {
        Some(v) if v.is_object() => v.clone(),
        _ => Value::Object(Map::new()),
    }
}

// ════════════════════════════════════════════════════════════════════════
//  재시도·원자적 쓰기
// ════════════════════════════════════════════════════════════════════════

/// 다른 프로세스가 그 파일을 읽느라 열어 두거나 바꿔 끼우는 중이라 나는 접근 거부(파이썬 PermissionError).
/// Windows 의 공유 위반(32)·잠금 위반(33)도 파이썬은 PermissionError 로 올리므로 같이 본다.
fn is_permission_error(e: &io::Error) -> bool {
    if e.kind() == io::ErrorKind::PermissionDenied {
        return true;
    }
    cfg!(windows) && matches!(e.raw_os_error(), Some(5) | Some(32) | Some(33))
}

/// `f()` — Windows 에서 다른 프로세스가 그 파일을 읽느라 열어 두거나 바꿔 끼우는 중이면 접근 거부가 난다
/// (DrawBOM·DrawBOM_filer·다른 창이 같은 설정·색인·할 일을 같이 쓸 때). 잠깐씩 다시 해 본다
/// (최대 `retry_sec`, 기본 [`REPLACE_RETRY_SEC`]). 끝내 안 되면 오류.
pub fn retry_permission<T>(mut f: impl FnMut() -> io::Result<T>, retry_sec: Option<f64>) -> io::Result<T> {
    let deadline = Instant::now() + Duration::from_secs_f64(retry_sec.unwrap_or(REPLACE_RETRY_SEC).max(0.0));
    let mut delay = Duration::from_millis(10);
    loop {
        match f() {
            Err(e) if is_permission_error(&e) => {
                if Instant::now() >= deadline {
                    return Err(e);
                }
                std::thread::sleep(delay);
                delay = (delay * 2).min(Duration::from_millis(100));
            }
            other => return other,
        }
    }
}

/// 이름 바꿔 끼우기(대상이 있으면 덮어씀) — 읽는 쪽이 `dst` 를 잡고 있으면 잠깐 재시도.
pub fn replace_retry(src: &Path, dst: &Path, retry_sec: Option<f64>) -> io::Result<()> {
    retry_permission(|| fs::rename(src, dst), retry_sec)
}

/// 파일 전체 바이트 — 다른 창이 바꿔 끼우는 순간이면 잠깐(기본 [`READ_RETRY_SEC`]) 다시 읽는다. 없으면 오류.
pub fn read_bytes_retry(path: &Path, retry_sec: Option<f64>) -> io::Result<Vec<u8>> {
    retry_permission(|| fs::read(path), Some(retry_sec.unwrap_or(READ_RETRY_SEC)))
}

/// 임시 파일 이름용 무작위 글(파이썬 `tempfile.mkstemp` 의 8글자와 같은 모양).
fn random_suffix() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    let mut x = nanos ^ (u64::from(std::process::id()) << 32) ^ COUNTER.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789_";
    (0..8)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            ALPHABET[(x % ALPHABET.len() as u64) as usize] as char
        })
        .collect()
}

#[cfg(test)]
thread_local! {
    /// 시험용 — 다음 쓰기를 실패시키거나(`fail`) 쓴 횟수를 센다(원본 시험의 `mock.patch.object(settings, "atomic_write_text")`).
    static WRITE_HOOK: std::cell::RefCell<(bool, u32)> = const { std::cell::RefCell::new((false, 0)) };
    static FIXED_NOW: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) };
}

/// 같은 폴더의 임시 파일에 쓰고 바꿔 끼운다(읽는 쪽이 잡고 있으면 잠깐 재시도). 실패하면 임시 파일을 지우고 오류.
pub fn atomic_write_text(path: &Path, text: &str) -> io::Result<()> {
    #[cfg(test)]
    {
        let fail = WRITE_HOOK.with(|h| {
            let mut h = h.borrow_mut();
            h.1 += 1;
            h.0
        });
        if fail {
            return Err(io::Error::other("offline"));
        }
    }
    atomic_write_bytes(path, text.as_bytes(), false)
}

/// [`atomic_write_text`] 의 바이트판(원본 `_atomic_write_bytes`). `private` 이면 유닉스에서 임시 파일을 만드는 순간부터 0600 으로 건다.
pub fn atomic_write_bytes(path: &Path, data: &[u8], private: bool) -> io::Result<()> {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (tmp, mut f) = {
        let mut tries = 0;
        loop {
            let tmp = parent.join(format!("{name}.{}.tmp", random_suffix()));
            let mut o = OpenOptions::new();
            o.write(true).create_new(true);
            #[cfg(unix)]
            if private {
                use std::os::unix::fs::OpenOptionsExt;
                o.mode(0o600);
            }
            let _ = private;
            match o.open(&tmp) {
                Ok(f) => break (tmp, f),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists && tries < 100 => tries += 1,
                Err(e) => return Err(e),
            }
        }
    };
    let result = (|| {
        f.write_all(data)?;
        f.flush()?;
        f.sync_all()?;
        drop(f);
        replace_retry(&tmp, path, None)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn now_stamp() -> i64 {
    #[cfg(test)]
    if let Some(t) = FIXED_NOW.with(|c| c.get()) {
        return t;
    }
    chrono::Local::now().timestamp()
}

/// 손상 원본 `old` 를 `<파일>.broken_날짜_시각` 으로 보존하고 그 경로를 돌려준다. 같은 내용의 보존본이 이미 있으면
/// 새로 만들지 않고 그 경로. 보존하지 못하면 오류(부르는 쪽은 원본을 덮어쓰지 않는다).
pub fn keep_broken(path: &Path, old: &[u8]) -> io::Result<PathBuf> {
    use chrono::TimeZone;
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let prefix = format!("{name}.broken_");
    let mut previous: Vec<PathBuf> = fs::read_dir(parent)?
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with(&prefix))
        .map(|e| e.path())
        .collect();
    previous.sort();
    for p in previous {
        if fs::read(&p)? == old {
            return Ok(p);
        }
    }
    let mut stamp = now_stamp();
    loop {
        let local = chrono::Local.timestamp_opt(stamp, 0).single().unwrap_or_else(chrono::Local::now);
        let broken = parent.join(format!("{prefix}{}", local.format("%Y%m%d_%H%M%S")));
        match OpenOptions::new().write(true).create_new(true).open(&broken) {
            Ok(mut f) => {
                f.write_all(old)?;
                f.flush()?;
                f.sync_all()?;
                return Ok(broken);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => stamp += 1, // 같은 초의 보존본을 덮어쓰지 않는다
            Err(e) => return Err(e),
        }
    }
}

/// 설정 전체를 원자적으로 저장한다. 실패하면 오류. `settings.json` 이면 [`before_write`] 를 먼저.
pub fn save(data: &Value, path: Option<&Path>) -> Result<(), Error> {
    let p = resolve(path)?;
    let text = dumps(data) + "\n";
    let _g = locked(Some(&p), None)?;
    if p.file_name().is_some_and(|n| n == SETTINGS_FILE) && !before_write(&p, &text)? {
        return Ok(());
    }
    atomic_write_text(&p, &text)?;
    Ok(())
}

/// 설정 파일 쓰기 직전 — 디스크 파일이 이 판보다 새 형식이면 [`Error::NewerSchema`](덮어쓰지 않음), 손상 원본은 중복 없이
/// 보존하고 정상 원본만 `settings.json.prev` 로 남긴다. 같은 내용이면 false(쓸 것 없음).
fn before_write(p: &Path, text: &str) -> Result<bool, Error> {
    let (old, disk, err) = read_settings(p).map_err(|e| strict_read_error(&e))?;
    let Some(old) = old else { return Ok(true) };
    if let Some(disk) = &disk {
        let msg = newer_warning(disk);
        if !msg.is_empty() {
            return Err(Error::NewerSchema(msg));
        }
    }
    if old == text.as_bytes() {
        return Ok(false);
    }
    if !err.is_empty() {
        keep_broken(p, &old)?;
        return Ok(true); // 손상 원본으로 마지막 정상 사본(.prev)을 덮어쓰지 않는다
    }
    let mut prev = p.as_os_str().to_owned();
    prev.push(PREV_SUFFIX);
    let _ = fs::write(prev, &old); // 사본은 덤 — 못 남겨도 저장은 한다
    Ok(true)
}

// ════════════════════════════════════════════════════════════════════════
//  여러 프로그램이 같은 설정 파일을 쓸 때 — 잠금
// ════════════════════════════════════════════════════════════════════════
// DrawBOM 과 DrawBOM_filer 가 같은 settings.json 을 쓴다(동시에 켜 둘 수 있다). 섹션 저장은 "읽기 → 얹기 → 쓰기" 라
// 둘이 거의 같은 때 저장하면 한쪽 변경이 사라질 수 있다. 그래서 그 세 단계를 설정 파일 옆 잠금 파일
// (`settings.json.lock`)의 OS 잠금(`File::try_lock` — Windows LockFileEx, 리눅스 flock) 안에서 한다 — 쓰기 직전에
// 늘 최신 파일을 다시 읽으므로 다른 프로그램이 방금 쓴 섹션·키가 그대로 남는다. 같은 프로세스 안(화면·작업 스레드)은
// 되들어올 수 있는 잠금으로 줄 세운다. 잠금을 얻지 못하면 저장을 중단한다.

struct ProcessLock {
    owner: Option<ThreadId>,
    depth: usize,
}

static PROCESS_LOCK: Mutex<ProcessLock> = Mutex::new(ProcessLock { owner: None, depth: 0 });
static PROCESS_CV: Condvar = Condvar::new();

struct Held {
    depth: usize,
    file: File,
    owner: ThreadId,
}

static HELD: Mutex<Option<HashMap<String, Held>>> = Mutex::new(None);

fn held() -> MutexGuard<'static, Option<HashMap<String, Held>>> {
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}

fn process_lock_acquire() {
    let me = std::thread::current().id();
    let mut g = PROCESS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        match g.owner {
            None => {
                g.owner = Some(me);
                g.depth = 1;
                return;
            }
            Some(o) if o == me => {
                g.depth += 1;
                return;
            }
            Some(_) => g = PROCESS_CV.wait(g).unwrap_or_else(|e| e.into_inner()),
        }
    }
}

fn process_lock_release() {
    let mut g = PROCESS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    g.depth -= 1;
    if g.depth == 0 {
        g.owner = None;
        PROCESS_CV.notify_one();
    }
}

fn lock_key(p: &Path) -> String {
    let abs = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    // 없는 파일은 resolve 못 하므로 폴더를 풀고 파일 이름을 붙인다(원본 `Path.resolve()` 와 같은 결과).
    let resolved = match (abs.parent().and_then(|d| fs::canonicalize(d).ok()), abs.file_name()) {
        (Some(d), Some(n)) => d.join(n),
        _ => abs,
    };
    let s = resolved.to_string_lossy().into_owned();
    if cfg!(windows) {
        s.to_lowercase() // os.path.normcase
    } else {
        s
    }
}

fn os_lock(f: &File, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if f.try_lock().is_ok() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// [`locked`] 가 돌려주는 잠금 — 놓으면(drop) 풀린다.
pub struct SettingsLock {
    key: String,
    outer: bool,
}

impl Drop for SettingsLock {
    fn drop(&mut self) {
        let mut h = held();
        if let Some(map) = h.as_mut() {
            if let Some(st) = map.get_mut(&self.key) {
                st.depth -= 1;
            }
            if self.outer {
                if let Some(st) = map.remove(&self.key) {
                    let _ = st.file.unlock();
                }
            }
        }
        drop(h);
        process_lock_release();
    }
}

/// 지금 스레드가 `path` 의 [`locked`] 안인가 — 그 안의 읽기는 읽고-고쳐-쓰기다.
pub fn holds_lock(path: &Path) -> bool {
    let key = lock_key(path);
    held().as_ref().and_then(|m| m.get(&key)).is_some_and(|s| s.owner == std::thread::current().id())
}

/// 설정 파일 잠금 — 잡고 있는 동안 [`load_ex`] → 고치기 → [`save`] 를 하면 다른 프로세스·스레드의 같은 일과 겹치지 않는다.
/// 같은 스레드·같은 경로의 중첩은 바깥에서만 잠근다. 시간 초과는 [`Error::Timeout`], 파일 접근 실패는 `Io` 로 중단한다.
pub fn locked(path: Option<&Path>, timeout: Option<f64>) -> Result<SettingsLock, Error> {
    let p = resolve(path)?;
    let key = lock_key(&p);
    process_lock_acquire();
    let outer = !held().as_ref().is_some_and(|m| m.contains_key(&key));
    if outer {
        let open = || -> Result<File, Error> {
            if let Some(parent) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
                fs::create_dir_all(parent)?;
            }
            let mut lock_name = p.as_os_str().to_owned();
            lock_name.push(LOCK_SUFFIX);
            let f = OpenOptions::new().read(true).append(true).create(true).open(lock_name)?;
            if !os_lock(&f, Duration::from_secs_f64(timeout.unwrap_or(LOCK_TIMEOUT_SEC).max(0.0))) {
                return Err(Error::Timeout("다른 창에서 저장 중입니다. 잠시 뒤 다시 저장하세요.".to_string()));
            }
            Ok(f)
        };
        match open() {
            Ok(file) => {
                held().get_or_insert_with(HashMap::new).insert(key.clone(), Held { depth: 0, file, owner: std::thread::current().id() });
            }
            Err(e) => {
                process_lock_release();
                return Err(e);
            }
        }
    }
    if let Some(st) = held().as_mut().and_then(|m| m.get_mut(&key)) {
        st.depth += 1;
    }
    Ok(SettingsLock { key, outer })
}

/// 섹션 하나에 값을 얹어 저장하고 전체 설정을 돌려준다(다른 섹션은 그대로). 잠금 안에서 최신 파일을 다시 읽고
/// 얹는다 — 다른 프로그램이 방금 저장한 값을 지우지 않는다.
pub fn update_section(name: &str, values: &Value, path: Option<&Path>) -> Result<Value, Error> {
    let _g = locked(path, None)?;
    let (mut data, _err) = load_ex(path, true)?;
    let cur = match data.get(name) {
        Some(v) if v.is_object() => v.clone(),
        _ => Value::Object(Map::new()),
    };
    let mut merged = deep_merge(&cur, values);
    if name.split('#').next() == Some("bom_compare") {
        if let Some(o) = merged.as_object_mut() {
            for key in ["last_file_a", "last_file_b"] {
                o.shift_remove(key); // 나머지 키의 순서를 지킨다(파이썬 dict.pop)
            }
        }
    }
    if let Some(o) = data.as_object_mut() {
        o.insert(name.to_string(), merged);
    }
    save(&data, path)?;
    Ok(data)
}

/// 섹션 `name` 의 키들을 `values` 로 **통째로** 바꿔 저장한다(나머지 키·섹션은 그대로, 키 순서 유지). [`update_section`] 은 안쪽 객체까지
/// 합쳐 지운 키가 남으므로(예: 분류별 폴더 지정에서 해제한 분류, 작업 공간에서 닫은 탭) 그런 값은 이것으로 바꾼다.
/// 저장한 전체 설정을 돌려준다. 원본: drawbom/ui/app.py `replace_in_section`(351줄).
pub fn replace_in_section(name: &str, values: &Value, path: Option<&Path>) -> Result<Value, Error> {
    modify(
        |data| {
            let Some(root) = data.as_object_mut() else { return };
            let sec = root.entry(name).or_insert_with(|| Value::Object(Map::new()));
            if !sec.is_object() {
                *sec = Value::Object(Map::new());
            }
            if let (Some(sec), Some(vals)) = (sec.as_object_mut(), values.as_object()) {
                for (k, v) in vals {
                    sec.insert(k.clone(), v.clone());
                }
            }
        },
        path,
    )
}

/// 도구 인스턴스(`todo#2` 꼴 — 같은 도구를 여러 번 연 두 번째부터)의 섹션 — 그 도구 기본값 위에 얹은 사본. 1번(`todo`)은 [`get_section`] 과 같다.
/// 원본: drawbom/ui/app.py `TabContext.section`(612줄). 두 번째부터는 파일에 있는 `name#n` 섹션을 기본 섹션(`name`) 기본값과 합친다.
pub fn get_instance_section(name: &str, path: Option<&Path>) -> Value {
    let (base, num) = match name.split_once('#') {
        Some((b, n)) => (b, n.parse::<u32>().unwrap_or(1)),
        None => (name, 1),
    };
    if num <= 1 {
        return get_section(name, path);
    }
    let data = load(path);
    let val = match data.get(name) {
        Some(v) if v.is_object() => v.clone(),
        _ => Value::Object(Map::new()),
    };
    match DEFAULTS.get(base) {
        Some(d) if d.is_object() => deep_merge(d, &val),
        _ => val,
    }
}

/// 잠금 안에서 `f(설정 전체)` 로 고쳐 저장하고 전체 설정을 돌려준다. 섹션 값을 통째로 바꿀 때 등.
pub fn modify(f: impl FnOnce(&mut Value), path: Option<&Path>) -> Result<Value, Error> {
    let _g = locked(path, None)?;
    let (mut data, _err) = load_ex(path, true)?;
    f(&mut data);
    save(&data, path)?;
    Ok(data)
}

#[cfg(test)]
mod tests;
