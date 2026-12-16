//! 업데이트 확인 폴더 — 정해 둔 폴더에서 **자기 프로그램**의 배포 zip 을 찾아 지금보다 높은 판 중 가장 높은 것을 고른다.
//! 원본: drawbom/core/update_check.py(상수·함수 이름·기대값 그대로) + drawbom/ui/update_ui.py 의 글(확인 문구·저장 실패 문구·이전 판 줄).
//!
//! - 파일 이름은 `<배포 이름 pack>-<판>.zip`(`ErgoHub-0.5.1.zip`, filer 는 `DrawBOM_filer-0.5.1.zip`)만 본다. 판이 높은 것부터
//!   [`crate::update::inspect_zip`] 으로 검증해 처음 통과한 것을 고른다(손상·다른 앱·판 불일치는 `ignored` 에 이유와 함께).
//! - 같거나 낮은 판은 무시(`latest`). `skip` 과 같은 판이면 `skipped`. `allow_same`([지금 확인])이면 같은 판 zip 을 `same` 으로.
//! - 폴더는 **읽기만** 한다. 설치할 zip 은 [`fetch_local`] 로 로컬 임시 폴더에 복사한 뒤 끌어놓기와 같은 흐름에 넘긴다.
//! - 접근이 안 되거나 느리면 [`check_with_timeout`] 이 8초(`TIMEOUT_SEC`) 뒤 "시간 초과"로 끝낸다(늦게 끝난 결과는 버린다).
//!
//! 설정 키(`ui` 섹션 — 이 PC 값, 내보내기에 안 넣는다): `update_dir`(기본 빈 값 — 사내 경로를 코드에 두지 않는다)·`update_on_start`·
//! `update_skip`·`update_last`·`update_ask_off`.
//!
//! 원본과 다른 점: 새 판 zip 안의 변경 내역 파일은 원본 위치(`<최상위>/_internal/drawbom/changelog.json`)만 본다 — 이 판 zip 에는
//! 그 파일이 없으므로 이 판 zip 의 새 판 내역은 비어 있다("이 zip 에 업데이트 내역이 없습니다").

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

use chrono::NaiveDateTime;
use regex::Regex;
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::appinfo::{self, AppProfile};
use crate::changelog::{self, Entry};
use crate::update::{self as U, Inspect, RollbackInfo};

pub const KEYS: [&str; 5] = ["update_dir", "update_on_start", "update_skip", "update_last", "update_ask_off"];
pub const TIMEOUT_SEC: f64 = 8.0;
pub const CHANGELOG_REL: &str = "_internal/drawbom/changelog.json";

/// 폴더 항목 하나 — `(파일 이름, 전체 경로, 파일인가)`. 시험은 가짜 목록으로 바꿔 끼운다(원본 `scandir` 인수).
pub type DirItem = (String, PathBuf, bool);
pub type Lister = dyn Fn(&Path) -> io::Result<Vec<DirItem>> + Send + Sync;
pub type Inspector = dyn Fn(&Path, &str) -> Inspect + Send + Sync;

/// 폴더를 실제로 읽는다(원본 `os.scandir`)
pub fn scan_dir(folder: &Path) -> io::Result<Vec<DirItem>> {
    let mut out = vec![];
    for e in fs::read_dir(folder)? {
        let e = e?;
        let is_file = e.file_type().map(|t| t.is_file()).unwrap_or(false);
        out.push((e.file_name().to_string_lossy().to_string(), e.path(), is_file));
    }
    Ok(out)
}

/// 확인 인수(원본 `check_folder` 의 키워드 인수)
#[derive(Clone)]
pub struct CheckOpts {
    /// 지금 판(없으면 이 프로그램의 판)
    pub current: String,
    pub skip: String,
    pub app: AppProfile,
    pub allow_same: bool,
    pub lister: Option<Arc<Lister>>,
    pub inspect: Option<Arc<Inspector>>,
}

impl CheckOpts {
    pub fn new(current: &str, app: AppProfile) -> Self {
        CheckOpts { current: current.to_string(), skip: String::new(), app, allow_same: false, lister: None, inspect: None }
    }
}

/// 확인 결과(원본 dict — 키 이름 그대로). `status`: new | skipped | same | latest | none | error | nofolder
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct CheckResult {
    pub status: String,
    pub version: String,
    pub path: String,
    pub info: Option<Inspect>,
    pub message: String,
    /// `[(파일 이름, 이유)]`
    pub ignored: Vec<(String, String)>,
    pub current: String,
    pub folder: String,
}

/// `^<배포 이름 pack>-<판>.zip$`(대소문자 무시)
pub fn zip_pattern(app_name: &str) -> Regex {
    Regex::new(&format!(r"(?i)^{}-(\d+(?:\.\d+){{0,3}})\.zip$", regex::escape(app_name))).expect("정규식")
}

/// 설정 섹션에서 읽은 업데이트 확인 값(기본값 채움, 형이 틀리면 기본값) — 원본 `state`
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FolderState {
    pub update_dir: String,
    pub update_on_start: bool,
    pub update_skip: String,
    pub update_last: Value,
    pub update_ask_off: bool,
}

pub fn state(sec: &Value) -> FolderState {
    let mut out = FolderState { update_dir: String::new(), update_on_start: true, update_skip: String::new(), update_last: json!({}), update_ask_off: false };
    if let Some(s) = sec.get("update_dir").and_then(Value::as_str) {
        out.update_dir = s.to_string();
    }
    if let Some(b) = sec.get("update_on_start").and_then(Value::as_bool) {
        out.update_on_start = b;
    }
    if let Some(s) = sec.get("update_skip").and_then(Value::as_str) {
        out.update_skip = s.to_string();
    }
    if let Some(o) = sec.get("update_last").filter(|v| v.is_object()) {
        out.update_last = o.clone();
    }
    if let Some(b) = sec.get("update_ask_off").and_then(Value::as_bool) {
        out.update_ask_off = b;
    }
    out
}

/// 앱 시작 때 '업데이트 확인 폴더 지정' 창을 먼저 띄울까 — 폴더가 비었고 '다시 묻지 않기'가 아닐 때(0.7.0)
pub fn should_ask_folder(st: &FolderState) -> bool {
    st.update_dir.trim().is_empty() && !st.update_ask_off
}

/// 폴더의 자기 프로그램 배포 zip `[(판, 경로)]` — 판이 높은 것부터. 폴더를 못 읽으면 `Err`.
pub fn list_candidates(folder: &Path, app_name: &str, lister: Option<&Lister>) -> io::Result<Vec<(String, PathBuf)>> {
    let pat = zip_pattern(app_name);
    let items = match lister {
        Some(l) => l(folder)?,
        None => scan_dir(folder)?,
    };
    let mut out: Vec<(String, PathBuf)> = vec![];
    for (name, path, is_file) in items {
        let Some(m) = pat.captures(&name) else { continue };
        if !is_file {
            continue;
        }
        if U::parse_version(&m[1]).is_some() {
            out.push((m[1].to_string(), path));
        }
    }
    // 판이 높은 것부터(파이썬 `sort(key=parse_version, reverse=True)` — 같은 판은 처음 나온 순서를 지키는 안정 정렬)
    out.sort_by_key(|a| std::cmp::Reverse(U::parse_version(&a.0)));
    Ok(out)
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

fn run_inspect(o: &CheckOpts, p: &Path, cur: &str) -> Inspect {
    match &o.inspect {
        Some(f) => f(p, cur),
        None => U::inspect_zip(p, cur, &o.app),
    }
}

/// 폴더 확인(예외 없음). 원본 `check_folder`.
pub fn check_folder(folder: &str, o: &CheckOpts) -> CheckResult {
    let mut out = CheckResult { current: o.current.clone(), folder: folder.to_string(), ..Default::default() };
    if folder.trim().is_empty() {
        out.status = "nofolder".into();
        out.message = "업데이트 확인 폴더가 정해지지 않았습니다".into();
        return out;
    }
    let cands = match list_candidates(Path::new(folder), &o.app.pack, o.lister.as_deref()) {
        Ok(c) => c,
        Err(e) => {
            out.status = "error".into();
            out.message = format!("업데이트 확인 폴더를 읽지 못했습니다: {}", io_text(&e));
            return out;
        }
    };
    pick(out, cands, o, "폴더")
}

/// 찾은 배포 zip(판이 높은 것부터) 중 쓸 것을 고른다 — 폴더와 GitHub([`crate::update_github`])가 같은 규칙을 쓴다. `place` 는 글에 넣을 찾은 곳.
pub(crate) fn pick(mut out: CheckResult, cands: Vec<(String, PathBuf)>, o: &CheckOpts, place: &str) -> CheckResult {
    let cur = o.current.clone();
    if cands.is_empty() {
        out.status = "none".into();
        out.message = format!("{place}에 {} 배포 zip 이 없습니다", o.app.pack);
        return out;
    }
    let newer: Vec<&(String, PathBuf)> = cands.iter().filter(|(v, _)| U::compare_versions(v, &cur) == Some("new")).collect();
    if newer.is_empty() {
        if o.allow_same && pick_same(&mut out, &cands, &cur, o, place) {
            return out;
        }
        out.status = "latest".into();
        out.message = format!("최신입니다(현재 {}, {place}에서 가장 높은 판 {})", cur, cands[0].0);
        return out;
    }
    for (v, p) in newer {
        let info = run_inspect(o, p, &cur);
        let name = file_name(p);
        if !info.is_update || !info.ok {
            out.ignored.push((name, if info.error.is_empty() { "업데이트 zip 이 아닙니다".into() } else { info.error.clone() }));
            continue;
        }
        if info.version != *v {
            out.ignored.push((name, format!("파일 이름의 판({v})과 update.json 판({})이 다릅니다", info.version)));
            continue;
        }
        if info.compare.as_deref() != Some("new") {
            out.ignored.push((name, "지금보다 높은 판이 아닙니다".into()));
            continue;
        }
        out.version = v.clone();
        out.path = p.to_string_lossy().to_string();
        out.info = Some(info);
        if !o.skip.is_empty() && *v == o.skip {
            out.status = "skipped".into();
            out.message = format!("새 판 {v} 는 건너뛰기로 했습니다");
        } else {
            out.status = "new".into();
            out.message = format!("새 판 {v} 가 있습니다");
        }
        return out;
    }
    if o.allow_same && pick_same(&mut out, &cands, &cur, o, place) {
        return out;
    }
    out.status = "latest".into();
    out.message = format!("쓸 수 있는 새 판이 없습니다(무시한 zip {}개)", out.ignored.len());
    out
}

/// 파이썬 `e.strerror or e` — 운영체제 오류 글(괄호의 `(os error N)` 는 뗀다)
fn io_text(e: &io::Error) -> String {
    let s = e.to_string();
    match s.rfind(" (os error") {
        Some(i) => s[..i].to_string(),
        None => s,
    }
}

/// 지금과 같은 판 zip 중 검증을 통과한 첫 것을 `status="same"` 으로 채운다(1.0.1). 없으면 false.
fn pick_same(out: &mut CheckResult, cands: &[(String, PathBuf)], cur: &str, o: &CheckOpts, place: &str) -> bool {
    for (v, p) in cands {
        if U::compare_versions(v, cur) != Some("same") {
            continue;
        }
        let info = run_inspect(o, p, cur);
        let name = file_name(p);
        if !info.is_update || !info.ok {
            out.ignored.push((name, if info.error.is_empty() { "업데이트 zip 이 아닙니다".into() } else { info.error.clone() }));
            continue;
        }
        if info.version != *v || info.compare.as_deref() != Some("same") {
            out.ignored.push((name, format!("파일 이름의 판({v})과 update.json 판({})이 다릅니다", info.version)));
            continue;
        }
        out.status = "same".into();
        out.version = v.clone();
        out.path = p.to_string_lossy().to_string();
        out.info = Some(info);
        out.message = format!("같은 판({v})이 {place}에 있습니다 — 다시 설치할 수 있습니다");
        return true;
    }
    false
}

/// [`check_folder`] 를 따로 스레드에서 돌리고 `timeout` 초 안에 안 끝나면 "시간 초과"(네트워크 폴더가 응답하지 않을 때 —
/// 늦게 끝난 결과는 버린다). 원본 `check_with_timeout`.
pub fn check_with_timeout(folder: &str, timeout_sec: f64, o: &CheckOpts) -> CheckResult {
    let (tx, rx) = mpsc::channel();
    let (f, oo) = (folder.to_string(), o.clone());
    let spawned = std::thread::Builder::new().name("drawbom-update-check".into()).spawn(move || {
        let _ = tx.send(check_folder(&f, &oo));
    });
    let wait = Duration::from_secs_f64(timeout_sec.max(0.1));
    let timed_out = |folder: &str, timeout: f64| CheckResult {
        status: "error".into(), version: String::new(), path: String::new(), info: None, ignored: vec![], current: String::new(),
        folder: folder.to_string(), message: format!("업데이트 확인 폴더에 접근하지 못했습니다({}초 시간 초과)", fmt_g(timeout)),
    };
    match (spawned, rx.recv_timeout(wait)) {
        (Ok(_), Ok(r)) => r,
        _ => timed_out(folder, timeout_sec),
    }
}

/// 파이썬 `%g` — 정수면 소수점 없이(8.0 → 8, 0.3 → 0.3)
fn fmt_g(x: f64) -> String {
    if x.fract() == 0.0 { format!("{}", x as i64) } else { format!("{x}") }
}

/// 받은 zip 을 둘 새 임시 폴더 — 다 쓰면 부르는 쪽이 지운다
pub(crate) fn new_temp_dir() -> io::Result<PathBuf> {
    let base = std::env::temp_dir();
    let mut n = 0u32;
    loop {
        let cand = base.join(format!("drawbom_update_dl_{}_{n}", std::process::id()));
        match fs::create_dir(&cand) {
            Ok(()) => return Ok(cand),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && n < 1000 => n += 1,
            Err(e) => return Err(e),
        }
    }
}

/// 배포 zip 을 로컬 임시 폴더로 복사한 경로(네트워크 폴더에서는 읽기만). 원본 `fetch_local`.
pub fn fetch_local(path: &Path, dest_dir: Option<&Path>) -> io::Result<PathBuf> {
    let d = match dest_dir {
        Some(d) => d.to_path_buf(),
        None => new_temp_dir()?,
    };
    fs::create_dir_all(&d)?;
    let dst = d.join(path.file_name().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "파일 이름이 없습니다"))?);
    let copied = fs::copy(path, &dst);
    if copied.is_err() && dest_dir.is_none() {
        let _ = fs::remove_dir_all(&d); // 여기서 만든 폴더는 부르는 쪽이 모른다
    }
    copied.map(|_| dst)
}

/// 배포 zip 안의 업데이트 내역(`<최상위>/_internal/drawbom/changelog.json`)에서 지금보다 높은 판(새 판 먼저). 없거나 못 읽으면 [].
pub fn zip_changelog(path: &Path, current: &str, app_label: &str, top: &str) -> Vec<Entry> {
    let read = || -> Option<Value> {
        let f = fs::File::open(path).ok()?;
        let mut z = zip::ZipArchive::new(f).ok()?;
        let mut e = z.by_name(&format!("{top}/{CHANGELOG_REL}")).ok()?;
        let mut buf = Vec::new();
        e.read_to_end(&mut buf).ok()?;
        let text = String::from_utf8(buf).ok()?;
        serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
    };
    let Some(raw) = read() else { return vec![] };
    let Some(vs) = raw.get("versions").and_then(Value::as_array) else { return vec![] };
    let data: Vec<Value> = vs.iter().filter(|v| v.is_object() && v.get("version").is_some()).cloned().collect();
    changelog::for_app(app_label, "999.0.0", &data).into_iter().filter(|e| U::compare_versions(&e.version, current) == Some("new")).collect()
}

/// [이전 판으로] 뒤 '건너뛴 판'(1.26.2, 사용자 결정 2026-10-28 "그 판은 건너뜀") — 떠난 판 `left` 를 건너뛰어 다시 권하지 않는다.
/// 이미 더 높은 판을 건너뛰기로 했으면 그것을 둔다. 원본 `skip_after_rollback`.
pub fn skip_after_rollback(prev_skip: &str, left: &str) -> String {
    if U::compare_versions(prev_skip, left) == Some("new") {
        return prev_skip.to_string();
    }
    if left.is_empty() { prev_skip.to_string() } else { left.to_string() }
}

/// 설정 `update_last` 에 적을 값(원본 `last_record`)
pub fn last_record(res: &CheckResult, now: Option<NaiveDateTime>) -> Value {
    let t = now.unwrap_or_else(|| chrono::Local::now().naive_local()).format("%Y-%m-%dT%H:%M:%S").to_string();
    let mut m = Map::new();
    m.insert("t".into(), json!(t));
    m.insert("status".into(), json!(res.status));
    m.insert("message".into(), json!(res.message));
    m.insert("version".into(), json!(res.version));
    Value::Object(m)
}

pub fn last_text(last: &Value) -> String {
    let t = last.get("t").map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())).unwrap_or_default();
    if t.is_empty() {
        return "아직 확인하지 않았습니다".to_string();
    }
    let head: String = t.chars().take(16).collect::<String>().replace('T', " ");
    format!("마지막 확인 {} — {}", head, last.get("message").and_then(Value::as_str).unwrap_or(""))
}

// ════════════════════════════════════════════════════════════════════════
//  글(원본 drawbom/ui/update_ui.py — 화면 틀과 상관없는 문구)
// ════════════════════════════════════════════════════════════════════════

/// `"%.1f MB" % (n / 1048576)`
pub fn mb(n: u64) -> String {
    format!("{:.1} MB", n as f64 / 1_048_576.0)
}

/// 확인 모달 (문구, 종류) — 원본 `confirm_text`. 종류: warn | question
pub fn confirm_text(info: &Inspect) -> (String, &'static str) {
    let head = match info.compare.as_deref() {
        Some("new") => "새 버전으로 업데이트합니다.",
        Some("same") => "지금과 같은 버전입니다 — 다시 설치합니다.",
        Some("older") => "주의: 지금보다 낮은 버전입니다 — 옛 버전으로 되돌립니다.",
        _ => "업데이트합니다.",
    };
    let mut lines = vec![head.to_string(), String::new(), format!("현재 {}  →  새 {}", info.current, info.version), format!("파일 {}개, {}", info.files, mb(info.size))];
    let extra = built_commit(info);
    if !extra.is_empty() {
        lines.push(extra);
    }
    lines.extend([String::new(), "개인 설정·할 일은 그대로 유지됩니다.".into(), "프로그램이 잠시 꺼졌다가 새 버전으로 다시 열립니다(기존 폴더는 옆에 백업으로 남깁니다).".into()]);
    (lines.join("\n"), if info.compare.as_deref() == Some("older") { "warn" } else { "question" })
}

fn built_commit(info: &Inspect) -> String {
    let mut v = vec![];
    if !info.built.is_empty() {
        v.push(format!("빌드 {}", info.built));
    }
    if !info.commit.is_empty() {
        v.push(format!("커밋 {}", info.commit));
    }
    v.join("  ")
}

/// 새 판 모달 문구(원본 `new_version_text`)
pub fn new_version_text(res: &CheckResult, running: &str) -> String {
    let mut lines = vec![
        format!("새 버전 {} 가 있습니다 — 업데이트할까요?", res.version),
        String::new(),
        format!("현재 {}  →  새 {}", if res.current.is_empty() { running } else { &res.current }, res.version),
        format!("파일: {}", res.path),
    ];
    if let Some(i) = res.info.as_ref().filter(|i| i.files > 0) {
        lines.push(format!("파일 {}개, {}", i.files, mb(i.size)));
    }
    lines.extend([String::new(), "개인 설정·할 일은 그대로 유지됩니다. 프로그램이 잠시 꺼졌다가 새 버전으로 다시 열립니다.".into()]);
    lines.join("\n")
}

/// 같은 판 모달 문구(원본 `same_version_text`)
pub fn same_version_text(res: &CheckResult, running: &str) -> String {
    let mut lines = vec![
        format!("같은 판({})이 폴더에 있습니다 — 다시 설치할까요?", res.version),
        String::new(),
        format!("현재 {}  →  폴더 {}", if res.current.is_empty() { running } else { &res.current }, res.version),
        format!("파일: {}", res.path),
    ];
    if let Some(i) = &res.info {
        let extra = built_commit(i);
        if !extra.is_empty() {
            lines.push(extra);
        }
        if i.files > 0 {
            lines.push(format!("파일 {}개, {}", i.files, mb(i.size)));
        }
    }
    lines.extend([String::new(), "개인 설정·할 일은 그대로 유지됩니다. 프로그램이 잠시 꺼졌다가 다시 열립니다.".into()]);
    lines.join("\n")
}

/// 저장 실패 안내(1.7.3 업데이트·1.8.0 탭 닫기 `close`·종료 `quit`·1.26.0 `rollback`) — 이름이 없으면 '일부 도구'. 원본 `save_fail_text`.
pub fn save_fail_text(names: &[String], action: &str) -> String {
    let shown = names.iter().filter(|n| !n.is_empty()).cloned().collect::<Vec<_>>().join(", ");
    let shown = if shown.is_empty() { "일부 도구".to_string() } else { shown };
    let (verb, others) = match action {
        "rollback" => ("이전 판으로 되돌리면", true),
        "close" => ("닫으면", false),
        "quit" => ("종료하면", true),
        _ => ("업데이트하면", true),
    };
    let text = format!("저장하지 못한 도구가 있습니다: {shown}\n\n그래도 {verb} 이 도구의 마지막 편집이 저장되지 않았을 수 있습니다.");
    if others { text + " 다른 도구는 저장했습니다." } else { text }
}

/// [그래도 …] 단추 글(원본 `SAVE_FAIL_YES`)
pub fn save_fail_yes(action: &str) -> &'static str {
    if action == "rollback" { "그래도 되돌리기" } else { "그래도 업데이트" }
}

/// 설정 [업데이트] 의 [이전 판으로] 옆 한 줄 — 되돌릴 판, 또는 못 하는 까닭(원본 `rollback_line`)
pub fn rollback_line(info: &RollbackInfo) -> String {
    if !info.ok {
        return if info.reason.is_empty() { "되돌릴 이전 판이 없습니다.".to_string() } else { info.reason.clone() };
    }
    let more = info.backups.len() as i64 - 1;
    format!(
        "{}({} 백업)으로 되돌립니다{}.",
        if info.version.is_empty() { "이전 판" } else { &info.version },
        U::stamp_text(&info.stamp),
        if more > 0 { format!(" — 그 전 판 백업 {more}개 더 있음") } else { String::new() }
    )
}

pub fn rollback_confirm_text(info: &RollbackInfo, running: &str) -> String {
    [
        "이전 판으로 되돌립니다.".to_string(),
        String::new(),
        format!("지금 {}  →  이전 {} ({} 백업)", running, if info.version.is_empty() { "판 모름" } else { &info.version }, U::stamp_text(&info.stamp)),
        String::new(),
        "개인 설정·할 일은 그대로 유지됩니다.".into(),
        "프로그램이 잠시 꺼졌다가 이전 판으로 다시 열립니다. 지금 판 폴더는 지웁니다".into(),
        "(다시 올리려면 업데이트 확인 폴더의 [지금 확인] 또는 zip 끌어놓기).".into(),
    ]
    .join("\n")
}

/// 이 프로그램의 zip 확인에 쓸 기본 인수
pub fn default_opts(current: &str) -> CheckOpts {
    CheckOpts::new(current, appinfo::current())
}
