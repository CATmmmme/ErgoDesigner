//! 에르고캐드플러그인(TT) 설치·업데이트 — 설정 탭 '에르고캐드플러그인' 칸의 뒤쪽(0.1.6, 요청 2026-12-18 16:10).
//!
//! - 설치판은 공개 ErgoDesigner 릴리스에 따로 올린 `ergo-cad-plugin-<판>.zip` 이다(만드는 쪽: 비공개 ErgoPlugins `m3d/install/Pack-Release.ps1`).
//!   zip 안은 `ErgoCadPlugin/{Install-TT.ps1, 설치.bat, files/…, update.json}` — 디자이너 자기 업데이트와 같은 `update.json`(크기·sha256)이라 판정·풀기는 `drawbom-core` 의 `inspect_zip_with`·`stage` 를 그대로 쓴다.
//!   받기(주소는 GitHub 하나·크기·digest 확인)는 `update_github::fetch_asset`.
//! - 지금 깔린 판은 `%APPDATA%\Mwork\TT\install-state.json` 의 `version`(Install-TT.ps1 이 설치가 실패 없이 끝났을 때만 새로 적는다). 파일이 없으면 '안 깔림', 있는데 `version` 이 없거나 읽지 못하면 '판 모름'(업데이트를 권한다),
//!   깨졌으면 설치기가 스스로 멈추므로 화면은 까닭만 보인다.
//! - 흐름(백그라운드 한 번에 하나): 목록 확인 → 받기 → zip 검사·풀기 → AutoCAD·인벤터가 꺼질 때까지 기다리기(설치기도 켜져 있으면 멈추지만, 받는 동안 닫을 수 있게 먼저 기다린다) → `Install-TT.ps1` 실행 → 풀어 둔 것 치우기.
//!   켜져 있는 프로그램을 억지로 끄거나 설치기의 켜짐 검사를 건너뛰지 않는다(TRUSTEDPATHS·인벤터 설정 덮어쓰기 위험) — 잠긴 DLL 은 설치기가 이름을 바꿔 넣는다(`Copy-One`).
//! - 윈도 밖에서는 설치하지 않는다(상태 확인·시험만 돈다).
use crate::update::{self as upd, VERSION};
use drawbom_core::{
    appinfo::{self, AppProfile},
    update as U, update_check as UC, update_github as UG,
};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Duration,
};
use tauri::AppHandle;

/// zip 최상위 폴더·update.json 의 `app` — 비공개 쪽 `Pack-Release.ps1` 의 `$ReleaseTop` 과 같아야 한다
pub const PACK: &str = "ErgoCadPlugin";
/// 릴리스 자산 이름 앞부분 `ergo-cad-plugin-<판>.zip` — `Pack-Release.ps1` 의 `$ReleaseAssetPrefix` 와 같아야 한다
pub const ASSET_STEM: &str = "ergo-cad-plugin";
/// 설치기 — zip 안의 필수 파일
const INSTALLER: &str = "Install-TT.ps1";
/// 끄고 기다리는 상한 — 넘으면 멈춘다(창 없는 acad.exe 가 남은 때 끝없이 매이지 않게)
const WAIT_MAX: Duration = Duration::from_secs(30 * 60);
const WAIT_STEP: Duration = Duration::from_secs(2);

/// 확인하는 프로그램 — 보이는 이름과 실행 파일 이름(소문자, 설치기 `Get-RunningApps` 와 같은 둘)
const CAD_EXES: [(&str, &str); 2] = [("acad.exe", "AutoCAD"), ("inventor.exe", "인벤터")];

fn profile() -> AppProfile {
    AppProfile { name: PACK.into(), pack: PACK.into(), exe_stem: "Install-TT".into(), display: "에르고캐드플러그인".into(), local_dir: PACK.into(), ..appinfo::drawbom() }
}

// ---- 설치 기록(읽기) -----------------------------------------------------------------------------

/// 지금 깔린 모습
#[derive(Debug, Clone, PartialEq)]
pub enum Installed {
    /// 설치 기록이 없다
    None,
    /// 깔려 있다 — `version` 은 판 번호를 적기 전에 깐 것이거나 읽지 못한 것이면 None
    Ok { version: Option<String> },
    /// 기록 파일이 깨졌다(JSON 아님·객체 아님·읽기 실패)
    Broken(String),
}

/// `install-state.json` 읽기 — 파일이 없으면 None, 깨졌으면 Broken(설치기도 같은 때 멈춘다). 쓰지 않는다.
pub fn read_installed(path: &Path) -> Installed {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Installed::None,
        Err(e) => return Installed::Broken(format!("설치 기록을 읽지 못했어요: {e}")),
    };
    let text = String::from_utf8_lossy(&bytes);
    match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
        Ok(Value::Object(m)) => {
            let version = m.get("version").and_then(Value::as_str).map(str::trim).filter(|v| U::parse_version(v).is_some()).map(str::to_string);
            Installed::Ok { version }
        }
        Ok(_) => Installed::Broken("설치 기록이 객체가 아니에요".into()),
        Err(e) => Installed::Broken(format!("설치 기록이 깨져 있어요: {e}")),
    }
}

// ---- 새 판 고르기 --------------------------------------------------------------------------------

/// 릴리스 자산 하나 — 이름에서 읽은 판
#[derive(Debug, Clone, PartialEq)]
pub struct Latest {
    pub version: String,
    pub name: String,
    pub size: u64,
}

/// 자산 목록에서 `ergo-cad-plugin-<판>.zip` 중 가장 높은 판. 판을 못 읽는 이름은 건너뛴다.
pub fn pick_latest(assets: &[(String, u64)]) -> Option<Latest> {
    let pat = UC::zip_pattern(ASSET_STEM);
    assets
        .iter()
        .filter_map(|(name, size)| {
            let version = pat.captures(name)?[1].to_string();
            Some((U::parse_version(&version)?, Latest { version, name: name.clone(), size: *size }))
        })
        .max_by_key(|(k, _)| *k)
        .map(|(_, l)| l)
}

/// 화면 단추: `install`(안 깔림) · `update`(새 판이 더 높거나 깐 판을 모름) · `current`(최신 — 다시 설치만) · `none`(새 판을 모름 — 오프라인·릴리스에 없음) · `blocked`(설치 기록이 깨짐)
pub fn decide(installed: &Installed, latest: Option<&Latest>) -> &'static str {
    match (installed, latest) {
        (Installed::Broken(_), _) => "blocked",
        (_, None) => "none",
        (Installed::None, Some(_)) => "install",
        (Installed::Ok { version: None }, Some(_)) => "update",
        (Installed::Ok { version: Some(v) }, Some(l)) => match U::compare_versions(&l.version, v) {
            Some("new") => "update",
            _ => "current",
        },
    }
}

// ---- 켜져 있는 캐드 -------------------------------------------------------------------------------

/// 실행 중인 프로세스 이름 목록에서 AutoCAD·인벤터를 골라 보이는 이름으로(중복 없이, 고정 순서)
pub fn cad_names(processes: &[String]) -> Vec<String> {
    CAD_EXES.iter().filter(|(exe, _)| processes.iter().any(|p| p.eq_ignore_ascii_case(exe))).map(|(_, label)| (*label).to_string()).collect()
}

#[cfg(windows)]
fn process_names() -> Vec<String> {
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS},
    };
    let mut out = vec![];
    // SAFETY: 이 함수 안에서 만든 스냅샷 핸들만 쓰고 닫는다. PROCESSENTRY32W 는 dwSize 를 채운 뒤 넘긴다(sysmem.rs 와 같은 호출).
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut e: PROCESSENTRY32W = zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e);
        while ok != 0 {
            let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            out.push(String::from_utf16_lossy(&e.szExeFile[..n]));
            ok = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
    }
    out
}

#[cfg(not(windows))]
fn process_names() -> Vec<String> {
    vec![]
}

fn running_cad() -> Vec<String> {
    cad_names(&process_names())
}

// ---- 설치기 실행 결과 ----------------------------------------------------------------------------

/// 설치기 실행 한 번의 결과 — 종료 코드와 마지막 출력 줄
#[derive(Debug, Clone, PartialEq)]
pub struct RunOut {
    pub code: i32,
    pub tail: Vec<String>,
}

/// 종료 코드를 사용자가 읽을 글로 — `Install-TT.ps1` 의 exit 0/1/2/3
pub fn exit_text(code: i32) -> &'static str {
    match code {
        0 => "설치를 마쳤어요.",
        1 => "설치하다 실패한 줄이 있어요. 아래 글을 확인한 뒤 [다시 설치]를 눌러 주세요(이미 된 것은 다시 넣지 않아요).",
        2 => "AutoCAD 2025·인벤터 2025 를 찾지 못했어요. 이 PC 에는 설치하지 않았어요.",
        3 => "AutoCAD·인벤터가 켜져 있어 설치기가 멈췄어요. 닫은 뒤 다시 눌러 주세요.",
        _ => "설치기가 알 수 없는 코드로 끝났어요.",
    }
}

/// 출력 마지막 `n` 줄(빈 줄 제외)
pub fn tail_lines(text: &str, n: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().map(str::trim_end).filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(n)..].iter().map(|s| (*s).to_string()).collect()
}

#[cfg(windows)]
fn run_installer(script: &Path, install_dir: &Path, log: &Path) -> Result<RunOut, String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // 콘솔 출력 글자판을 UTF-8 로 맞춰 한글 줄이 깨지지 않게 한다. 경로의 작은따옴표는 두 번 쓴다.
    let q = |p: &Path| p.display().to_string().replace('\'', "''");
    let cmd = format!("[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); & '{}' -InstallDir '{}'; exit $LASTEXITCODE", q(script), q(install_dir));
    let out = Command::new(U::powershell_exe())
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &cmd])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("설치기를 띄우지 못했어요: {e}"))?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::write(log, &text);
    Ok(RunOut { code: out.status.code().unwrap_or(-1), tail: tail_lines(&text, 14) })
}

#[cfg(not(windows))]
fn run_installer(_script: &Path, _install_dir: &Path, _log: &Path) -> Result<RunOut, String> {
    Err("에르고캐드플러그인은 윈도에서만 설치해요.".into())
}

// ---- 설치 한 번(백그라운드) ----------------------------------------------------------------------

/// 바깥 세계를 끼우는 자리 — 시험은 가짜를 넣는다
pub struct Deps<'a> {
    pub list_assets: &'a dyn Fn() -> Result<Vec<(String, u64)>, String>,
    /// 자산 이름 → 받은 zip 경로(없으면 None). 받은 임시 폴더는 부른 쪽이 치운다.
    pub fetch: &'a dyn Fn(&str) -> Result<Option<PathBuf>, String>,
    pub running: &'a dyn Fn() -> Vec<String>,
    /// 풀어 둔 설치기 → 결과
    pub run_install: &'a dyn Fn(&Path) -> Result<RunOut, String>,
    pub sleep: &'a dyn Fn(Duration),
}

/// 설치 한 번에 필요한 자리
pub struct JobEnv<'a> {
    /// 풀기 자리 — 이 아래를 풀고 끝나면 치운다
    pub stage_root: &'a Path,
    pub current: &'a Installed,
}

/// 진행 단계 — 화면이 `phase` 로 글을 고른다
#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    Listing,
    Downloading { version: String },
    Checking,
    Waiting { names: Vec<String> },
    Installing { version: String },
}

/// 설치 성공 결과
#[derive(Debug, Clone, PartialEq)]
pub struct Done {
    pub version: String,
    pub tail: Vec<String>,
}

/// 설치 실패 — 사용자에게 보일 글과 설치기의 마지막 줄
#[derive(Debug, Clone, PartialEq)]
pub struct Failed {
    pub message: String,
    pub tail: Vec<String>,
    pub cancelled: bool,
}

impl Failed {
    fn msg(m: impl Into<String>) -> Self {
        Failed { message: m.into(), tail: vec![], cancelled: false }
    }
}

/// 받은 zip 이 든 임시 폴더 — 어느 단계에서 멈추든 치운다
struct TempZip(PathBuf);

impl Drop for TempZip {
    fn drop(&mut self) {
        if let Some(d) = self.0.parent() {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

/// 풀어 둔 폴더 — 끝나면 치운다
struct StageGuard<'a>(&'a Path);

impl Drop for StageGuard<'_> {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.0);
    }
}

/// 목록 → 받기 → 검사·풀기 → 캐드 꺼짐 기다리기 → 설치기. 한 단계라도 실패하면 아무것도 깔지 않은 채 멈춘다(설치기 자체 실패는 설치기가 이미 한 만큼만 남는다).
pub fn run_job(deps: &Deps, env: &JobEnv, phase: &mut dyn FnMut(Phase), cancel: &dyn Fn() -> bool) -> Result<Done, Failed> {
    let stopped = || Failed { message: "취소했어요.".into(), tail: vec![], cancelled: true };
    phase(Phase::Listing);
    let assets = (deps.list_assets)().map_err(Failed::msg)?;
    let latest = pick_latest(&assets).ok_or_else(|| Failed::msg("릴리스에 에르고캐드플러그인 설치 파일(ergo-cad-plugin-<판>.zip)이 아직 없어요."))?;
    if cancel() {
        return Err(stopped());
    }

    phase(Phase::Downloading { version: latest.version.clone() });
    let zip = (deps.fetch)(&latest.name).map_err(Failed::msg)?.ok_or_else(|| Failed::msg("그 사이 릴리스가 바뀌어 설치 파일을 찾지 못했어요. 다시 눌러 주세요."))?;
    let _zip_dir = TempZip(zip.clone());
    if cancel() {
        return Err(stopped());
    }

    phase(Phase::Checking);
    let app = profile();
    let current = match env.current {
        Installed::Ok { version: Some(v) } => v.as_str(),
        _ => "0",
    };
    let info = U::inspect_zip_with(&zip, current, &app, INSTALLER);
    if !info.ok {
        return Err(Failed::msg(if info.error.is_empty() { "받은 파일이 에르고캐드플러그인 설치 파일이 아니에요.".to_string() } else { info.error }));
    }
    if info.version != latest.version {
        return Err(Failed::msg(format!("받은 파일의 판({})이 릴리스 이름의 판({})과 달라 설치하지 않았어요.", info.version, latest.version)));
    }
    let _stage = StageGuard(env.stage_root);
    let senv = U::StageEnv { root: env.stage_root, app: &app, current, now: None };
    let staged = U::stage(&zip, Some(info), &senv, &mut |_, _| {}, cancel).map_err(|e| if cancel() { stopped() } else { Failed::msg(e.to_string()) })?;
    let script = Path::new(&staged.staged_dir).join(INSTALLER);
    if !script.is_file() {
        return Err(Failed::msg("풀린 곳에 설치기(Install-TT.ps1)가 없어요."));
    }

    // 꺼질 때까지 — 받는 동안 이미 닫았으면 바로 지난다
    let mut waited = Duration::ZERO;
    loop {
        let names = (deps.running)();
        if names.is_empty() {
            break;
        }
        phase(Phase::Waiting { names });
        if cancel() {
            return Err(stopped());
        }
        if waited >= WAIT_MAX {
            return Err(Failed::msg("AutoCAD·인벤터가 30분이 지나도 안 꺼져 멈췄어요. 닫은 뒤 다시 눌러 주세요(창이 안 보이면 작업 관리자에서 acad.exe 를 끝내 주세요)."));
        }
        (deps.sleep)(WAIT_STEP);
        waited += WAIT_STEP;
    }
    if cancel() {
        return Err(stopped());
    }

    phase(Phase::Installing { version: latest.version.clone() });
    let out = (deps.run_install)(&script).map_err(Failed::msg)?;
    if out.code == 0 {
        Ok(Done { version: latest.version, tail: out.tail })
    } else {
        Err(Failed { message: exit_text(out.code).to_string(), tail: out.tail, cancelled: false })
    }
}

// ---- 진행 상태(화면이 읽는다) --------------------------------------------------------------------

#[derive(Default)]
struct Job {
    /// "" | listing | downloading | checking | waiting | installing | done | error
    phase: String,
    version: String,
    names: Vec<String>,
    message: String,
    tail: Vec<String>,
}

static JOB: Mutex<Job> = Mutex::new(Job { phase: String::new(), version: String::new(), names: vec![], message: String::new(), tail: vec![] });
static BUSY: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);
/// 마지막 확인에서 본 새 판(화면을 다시 열어도 단추가 남게)
static LATEST: Mutex<Option<Latest>> = Mutex::new(None);

fn set_job(f: impl FnOnce(&mut Job)) {
    f(&mut JOB.lock().unwrap_or_else(|e| e.into_inner()));
}

fn apply_phase(p: Phase) {
    set_job(|j| {
        j.tail.clear();
        j.message.clear();
        j.names.clear();
        match p {
            Phase::Listing => j.phase = "listing".into(),
            Phase::Downloading { version } => (j.phase, j.version) = ("downloading".into(), version),
            Phase::Checking => j.phase = "checking".into(),
            Phase::Waiting { names } => (j.phase, j.names) = ("waiting".into(), names),
            Phase::Installing { version } => (j.phase, j.version) = ("installing".into(), version),
        }
    });
}

// ---- 자리 ---------------------------------------------------------------------------------------

pub(crate) const ENV_TT_DIR: &str = "ERGODESIGNER_TT_DIR";

/// TT 설치 폴더 — 설치기의 기본 `%APPDATA%\Mwork\TT`(시험용 환경변수가 먼저)
pub fn tt_dir() -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    env(ENV_TT_DIR).or_else(|| env("APPDATA").map(|a| a.join("Mwork").join("TT")))
}

fn state_file() -> Option<PathBuf> {
    tt_dir().map(|d| d.join("install-state.json"))
}

fn installed_now() -> Installed {
    state_file().map_or(Installed::None, |p| read_installed(&p))
}

fn work_dir() -> PathBuf {
    upd::state_dir().join("cad-plugin")
}

fn supported() -> bool {
    cfg!(windows)
}

// ---- 화면이 부르는 명령 --------------------------------------------------------------------------

fn installed_json(i: &Installed) -> Value {
    match i {
        Installed::None => json!({ "status": "none", "version": null, "text": "설치되어 있지 않아요" }),
        Installed::Ok { version: Some(v) } => json!({ "status": "ok", "version": v, "text": format!("설치된 판 {v}") }),
        Installed::Ok { version: None } => json!({ "status": "ok", "version": null, "text": "설치되어 있어요(판 번호를 적기 전에 설치한 것이라 판을 몰라요)" }),
        Installed::Broken(why) => json!({ "status": "broken", "version": null, "text": why }),
    }
}

/// 화면 상태 한 덩어리 — 설치 기록(지금)·마지막 확인한 새 판·진행. 네트워크는 쓰지 않는다.
pub fn state_json() -> Value {
    let installed = installed_now();
    let latest = LATEST.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let job = {
        let j = JOB.lock().unwrap_or_else(|e| e.into_inner());
        json!({ "busy": BUSY.load(Ordering::SeqCst), "phase": j.phase, "version": j.version, "names": j.names, "message": j.message, "tail": j.tail })
    };
    json!({
        "supported": supported(),
        "unsupported_text": if supported() { "" } else { "에르고캐드플러그인은 윈도에서만 설치해요." },
        "installed": installed_json(&installed),
        "latest": latest.as_ref().map(|l| json!({ "version": l.version, "name": l.name, "size": l.size })),
        "action": decide(&installed, latest.as_ref()),
        "job": job,
        "designer": VERSION,
    })
}

#[tauri::command]
pub fn cad_plugin_state(app: AppHandle) -> Value {
    upd::badge(&app); // 설치가 끝나면 막대의 새 판 점을 끈다
    state_json()
}

/// 릴리스의 파일 목록에서 새 판을 골라 적어 둔다. 못 읽으면 지난번에 본 것을 그대로 둔다
fn look(list: impl FnOnce() -> Result<Vec<(String, u64)>, String>) -> Result<(), String> {
    let r = list().map(|assets| pick_latest(&assets));
    let note = match &r {
        Ok(Some(l)) => format!("릴리스의 판 {}", l.version),
        Ok(None) => "릴리스에 설치 파일이 없음".into(),
        Err(e) => format!("확인 실패 — {e}"),
    };
    upd::note_check(ASSET_STEM, &note);
    *LATEST.lock().unwrap_or_else(|e| e.into_inner()) = r?;
    Ok(())
}

/// 디자이너가 켜질 때의 확인 — 플러그인이 깔려 있을 때만(안 쓰는 사람에게 권하지 않는다). 실패는 기록에만 남는다
pub fn startup_look(list: impl FnOnce() -> Result<Vec<(String, u64)>, String>) {
    if matches!(installed_now(), Installed::Ok { .. }) {
        let _ = look(list);
    }
}

#[cfg(test)]
pub(crate) fn forget_latest() {
    *LATEST.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// 깔린 플러그인보다 높은 판을 봤으면 그 판
pub fn new_version() -> Option<String> {
    let latest = LATEST.lock().unwrap_or_else(|e| e.into_inner()).clone();
    (decide(&installed_now(), latest.as_ref()) == "update").then(|| latest.map(|l| l.version)).flatten()
}

/// 릴리스에 올라 있는 새 판 확인(최대 8초쯤, 받지 않는다). 못 확인해도 오류 글만 돌려주고 설치 기록은 그대로 보인다.
#[tauri::command(async)]
pub fn cad_plugin_check(app: AppHandle) -> Value {
    let r = look(|| UG::asset_list(&UC::CheckOpts::new(VERSION, upd::profile())));
    upd::badge(&app);
    let mut v = state_json();
    v["check_error"] = json!(r.err().unwrap_or_default());
    v
}

/// 설치·업데이트를 백그라운드로 시작한다. 한 번에 하나, 윈도에서만.
#[tauri::command]
pub fn cad_plugin_install() -> Result<(), String> {
    if !supported() {
        return Err("에르고캐드플러그인은 윈도에서만 설치해요.".into());
    }
    let Some(state_path) = state_file() else { return Err("설치 폴더(%APPDATA%)를 알 수 없어요.".into()) };
    let installed = read_installed(&state_path);
    if let Installed::Broken(why) = &installed {
        return Err(format!("{why} — 설치 기록 파일을 확인해 주세요: {}", state_path.display()));
    }
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("이미 설치하는 중이에요.".into());
    }
    CANCEL.store(false, Ordering::SeqCst);
    set_job(|j| *j = Job::default());
    std::thread::spawn(move || {
        let result = job_thread(&installed, &state_path);
        set_job(|j| match result {
            Ok(done) => (j.phase, j.version, j.message, j.tail, j.names) = ("done".into(), done.version.clone(), format!("{} 판을 설치했어요.", done.version), done.tail, vec![]),
            Err(f) => (j.phase, j.message, j.tail, j.names) = ("error".into(), f.message, f.tail, vec![]),
        });
        BUSY.store(false, Ordering::SeqCst);
    });
    Ok(())
}

fn job_thread(installed: &Installed, state_path: &Path) -> Result<Done, Failed> {
    let o = UC::CheckOpts::new(VERSION, upd::profile());
    let work = work_dir();
    let install_dir = state_path.parent().map(Path::to_path_buf).unwrap_or_default();
    let log = work.join("last-install.log");
    let _ = std::fs::create_dir_all(&work);
    let list = || UG::asset_list(&o);
    let fetch = |name: &str| UG::fetch_asset(name, &o);
    let install = |script: &Path| run_installer(script, &install_dir, &log);
    let deps = Deps { list_assets: &list, fetch: &fetch, running: &running_cad, run_install: &install, sleep: &std::thread::sleep };
    let stage_root = work.join("stage");
    let env = JobEnv { stage_root: &stage_root, current: installed };
    run_job(&deps, &env, &mut apply_phase, &|| CANCEL.load(Ordering::SeqCst))
}

/// 설치기가 돌기 전(받기·기다리기)까지만 멈출 수 있다 — 설치기가 도는 중에는 끊지 않는다
#[tauri::command]
pub fn cad_plugin_cancel() {
    CANCEL.store(true, Ordering::SeqCst);
}


#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::cell::RefCell;
    use std::io::Write;

    /// 시험끼리 `JOB`·`LATEST`·환경변수를 같이 쓰므로 한 번에 하나
    pub(crate) static SERIAL: Mutex<()> = Mutex::new(());

    fn hex(b: &[u8]) -> String {
        Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
    }

    /// 릴리스 zip 한 벌 — `ErgoCadPlugin/…` + `update.json`. `tamper` 이름의 파일은 update.json 과 다른 내용을 넣는다.
    fn make_zip(dir: &Path, name: &str, version: &str, files: &[(&str, &[u8])], tamper: Option<&str>) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let listed: Vec<Value> = files.iter().map(|(p, d)| json!({ "path": p, "size": d.len(), "sha256": hex(d) })).collect();
        let man = json!({ "kind": "drawbom-update", "format": 1, "app": PACK, "version": version, "built": "2026-12-18 17:00:00", "commit": "abc", "files": listed });
        let path = dir.join(name);
        let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (p, d) in files {
            z.start_file(format!("{PACK}/{p}"), opt).unwrap();
            let mut body = d.to_vec();
            if tamper == Some(*p) {
                body.push(b'!');
            }
            z.write_all(&body).unwrap();
        }
        z.start_file(format!("{PACK}/update.json"), opt).unwrap();
        z.write_all(&serde_json::to_vec(&man).unwrap()).unwrap();
        z.finish().unwrap();
        path
    }

    const FILES: &[(&str, &[u8])] = &[("Install-TT.ps1", b"# installer"), ("files/M3d.dll", b"MZ\x01\x02"), ("files/TT-version.txt", b"0.2.0\n")];

    fn assets(names: &[&str]) -> Vec<(String, u64)> {
        names.iter().map(|n| ((*n).to_string(), 100)).collect()
    }

    /// 시험 도구 한 벌 — 받은 zip 은 `zip` 자리에 있고, 설치기 호출·단계·잠잠한 sleep 을 기록한다
    struct Rig {
        _tmp: tempfile::TempDir,
        zip_dir: PathBuf,
        stage: PathBuf,
        list: Vec<(String, u64)>,
        zip: Option<PathBuf>,
        running: RefCell<Vec<Vec<String>>>,
        installs: RefCell<Vec<(PathBuf, bool, bool)>>,
        exit: i32,
        phases: RefCell<Vec<Phase>>,
        fetched: RefCell<Vec<String>>,
    }

    impl Rig {
        fn new(list: &[&str], version: &str, tamper: Option<&str>, files: &[(&str, &[u8])]) -> Rig {
            let tmp = tempfile::tempdir().unwrap();
            let zip_dir = tmp.path().join("dl");
            let zip = make_zip(&zip_dir, &format!("ergo-cad-plugin-{version}.zip"), version, files, tamper);
            Rig { zip_dir, stage: tmp.path().join("stage"), _tmp: tmp, list: assets(list), zip: Some(zip), running: RefCell::new(vec![]), installs: RefCell::new(vec![]), exit: 0, phases: RefCell::new(vec![]), fetched: RefCell::new(vec![]) }
        }

        fn run(&self, current: &Installed, cancel: &dyn Fn() -> bool) -> Result<Done, Failed> {
            let list = || Ok(self.list.clone());
            let fetch = |n: &str| {
                self.fetched.borrow_mut().push(n.to_string());
                Ok(self.zip.clone())
            };
            let running = || {
                let mut r = self.running.borrow_mut();
                if r.is_empty() { vec![] } else if r.len() == 1 { r[0].clone() } else { r.remove(0) }
            };
            let install = |script: &Path| {
                let top = script.parent().unwrap();
                self.installs.borrow_mut().push((script.to_path_buf(), top.join("files").join("M3d.dll").is_file(), top.join("update.json").exists()));
                Ok(RunOut { code: self.exit, tail: vec!["[알림] 시험".into()] })
            };
            let deps = Deps { list_assets: &list, fetch: &fetch, running: &running, run_install: &install, sleep: &|_| {} };
            let env = JobEnv { stage_root: &self.stage, current };
            run_job(&deps, &env, &mut |p| self.phases.borrow_mut().push(p), cancel)
        }
    }

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_string()).collect()
    }

    // ── 설치 기록 읽기 ──
    #[test]
    fn edge_state_file_missing_is_none_and_garbage_is_broken() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("install-state.json");
        assert_eq!(read_installed(&p), Installed::None, "파일 없음");
        std::fs::write(&p, "{ not json").unwrap();
        assert!(matches!(read_installed(&p), Installed::Broken(m) if m.contains("깨져")));
        std::fs::write(&p, "[1,2]").unwrap();
        assert!(matches!(read_installed(&p), Installed::Broken(m) if m.contains("객체")));
        std::fs::write(&p, "").unwrap();
        assert!(matches!(read_installed(&p), Installed::Broken(_)), "빈 파일은 깨진 것");
        std::fs::create_dir(d.path().join("dir.json")).unwrap();
        assert!(matches!(read_installed(&d.path().join("dir.json")), Installed::Broken(_)), "읽을 수 없는 자리");
    }

    #[test]
    fn golden_state_file_version_is_read_with_bom_and_unknown_when_absent() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("install-state.json");
        // Install-TT.ps1 이 쓰는 모양(utf8bom)
        std::fs::write(&p, "\u{feff}{\"format\":1,\"version\":\"0.2.0\",\"installDir\":\"x\",\"acadApps\":[]}").unwrap();
        assert_eq!(read_installed(&p), Installed::Ok { version: Some("0.2.0".into()) });
        std::fs::write(&p, r#"{"format":1,"version":null}"#).unwrap();
        assert_eq!(read_installed(&p), Installed::Ok { version: None }, "판 번호를 적기 전에 깐 것");
        std::fs::write(&p, r#"{"format":1}"#).unwrap();
        assert_eq!(read_installed(&p), Installed::Ok { version: None });
        std::fs::write(&p, r#"{"version":"새판"}"#).unwrap();
        assert_eq!(read_installed(&p), Installed::Ok { version: None }, "숫자 꼴이 아니면 모름");
        std::fs::write(&p, r#"{"version":7}"#).unwrap();
        assert_eq!(read_installed(&p), Installed::Ok { version: None });
    }

    // ── 새 판 고르기 ──
    #[test]
    fn golden_pick_latest_compares_numbers_not_text() {
        let l = pick_latest(&assets(&["ergo-cad-plugin-0.9.0.zip", "ergo-cad-plugin-0.10.0.zip", "ergo-cad-plugin-0.2.1.zip"])).unwrap();
        assert_eq!((l.version.as_str(), l.name.as_str()), ("0.10.0", "ergo-cad-plugin-0.10.0.zip"));
    }

    #[test]
    fn edge_pick_latest_ignores_other_assets() {
        assert_eq!(pick_latest(&[]), None);
        let other = assets(&["ErgoDesigner-0.1.5.zip", "ergo-cad-plugin-.zip", "ergo-cad-plugin-x.zip", "ergo-cad-plugin-1.2.3.4.5.zip", "ergo-cad-plugin-0.2.0.zip.sig", "xergo-cad-plugin-0.2.0.zip", "ergo-cad-plugin-0.2.0.exe"]);
        assert_eq!(pick_latest(&other), None);
        assert_eq!(pick_latest(&assets(&["ErgoDesigner-0.1.5.zip", "Ergo-CAD-Plugin-0.3.0.zip"])).unwrap().version, "0.3.0", "대소문자는 무시");
    }

    #[test]
    fn golden_decide_covers_every_pair() {
        let l = |v: &str| Latest { version: v.into(), name: format!("ergo-cad-plugin-{v}.zip"), size: 1 };
        let ok = |v: Option<&str>| Installed::Ok { version: v.map(str::to_string) };
        assert_eq!(decide(&Installed::None, Some(&l("0.2.0"))), "install");
        assert_eq!(decide(&ok(Some("0.1.9")), Some(&l("0.2.0"))), "update");
        assert_eq!(decide(&ok(Some("0.9.0")), Some(&l("0.10.0"))), "update", "글자 비교면 틀린다");
        assert_eq!(decide(&ok(Some("0.2.0")), Some(&l("0.2.0"))), "current");
        assert_eq!(decide(&ok(Some("0.3.0")), Some(&l("0.2.0"))), "current", "더 높은 판이 깔려 있으면 낮추지 않는다");
        assert_eq!(decide(&ok(None), Some(&l("0.2.0"))), "update", "판을 모르면 업데이트를 권한다");
        assert_eq!(decide(&Installed::None, None), "none");
        assert_eq!(decide(&ok(Some("0.2.0")), None), "none");
        assert_eq!(decide(&Installed::Broken("x".into()), Some(&l("0.2.0"))), "blocked");
    }

    // ── 켜진 캐드·설치기 결과 ──
    #[test]
    fn cad_names_matches_exact_exe_names_ignoring_case() {
        assert_eq!(cad_names(&names(&["explorer.exe", "ACAD.EXE", "Inventor.exe", "acad.exe"])), names(&["AutoCAD", "인벤터"]), "중복 없이 고정 순서");
        assert!(cad_names(&names(&["acadlt.exe", "acad.exe.bak", "myacad.exe", "InventorServer.exe"])).is_empty(), "이름이 비슷한 것은 아니다");
        assert!(cad_names(&[]).is_empty());
    }

    #[test]
    fn exit_text_and_tail_lines() {
        for c in [0, 1, 2, 3] {
            assert!(!exit_text(c).is_empty());
        }
        assert!(exit_text(3).contains("켜져"));
        assert!(exit_text(99).contains("알 수 없는"));
        assert_eq!(tail_lines("a\n\n b \r\nc\n", 2), names(&[" b", "c"]));
        assert_eq!(tail_lines("", 3), Vec::<String>::new());
    }

    // ── 설치 한 번 ──
    #[test]
    fn golden_job_installs_after_cad_closes_and_cleans_up() {
        let r = Rig::new(&["ErgoDesigner-0.1.5.zip", "ergo-cad-plugin-0.2.0.zip"], "0.2.0", None, FILES);
        *r.running.borrow_mut() = vec![names(&["AutoCAD"]), names(&["AutoCAD", "인벤터"]), vec![]];
        let done = r.run(&Installed::Ok { version: Some("0.1.0".into()) }, &|| false).unwrap();
        assert_eq!(done.version, "0.2.0");
        assert_eq!(r.fetched.borrow().as_slice(), ["ergo-cad-plugin-0.2.0.zip"]);
        let ph = r.phases.borrow();
        assert_eq!(ph.first(), Some(&Phase::Listing));
        assert!(ph.contains(&Phase::Waiting { names: names(&["AutoCAD"]) }) && ph.contains(&Phase::Waiting { names: names(&["AutoCAD", "인벤터"]) }), "{ph:?}");
        assert_eq!(ph.last(), Some(&Phase::Installing { version: "0.2.0".into() }));
        let ins = r.installs.borrow();
        assert_eq!(ins.len(), 1, "설치기는 한 번, 꺼진 뒤에만");
        assert_eq!(ins[0].0.file_name().unwrap(), "Install-TT.ps1");
        assert!(ins[0].1, "files\\M3d.dll 이 풀려 있어야 한다");
        assert!(ins[0].2, "update.json 도 같이 풀린다(디자이너 업데이트와 같다)");
        assert!(!r.stage.exists(), "풀어 둔 것은 끝나면 치운다");
        assert!(!r.zip_dir.exists(), "받은 zip 폴더도 치운다");
    }

    #[test]
    fn edge_job_without_asset_in_release_stops_before_download() {
        let r = Rig::new(&["ErgoDesigner-0.1.5.zip"], "0.2.0", None, FILES);
        let e = r.run(&Installed::None, &|| false).unwrap_err();
        assert!(e.message.contains("아직 없어요"), "{}", e.message);
        assert!(r.fetched.borrow().is_empty() && r.installs.borrow().is_empty());
    }

    #[test]
    fn edge_job_list_failure_and_missing_download_are_reported() {
        let mut r = Rig::new(&["ergo-cad-plugin-0.2.0.zip"], "0.2.0", None, FILES);
        r.zip = None; // 그 사이 릴리스가 바뀜
        let e = r.run(&Installed::None, &|| false).unwrap_err();
        assert!(e.message.contains("릴리스가 바뀌어"), "{}", e.message);
        let failing = Deps { list_assets: &|| Err("네트워크가 안 돼요".into()), fetch: &|_| Ok(None), running: &|| vec![], run_install: &|_| unreachable!(), sleep: &|_| {} };
        let tmp = tempfile::tempdir().unwrap();
        let env = JobEnv { stage_root: tmp.path(), current: &Installed::None };
        assert_eq!(run_job(&failing, &env, &mut |_| {}, &|| false).unwrap_err().message, "네트워크가 안 돼요");
    }

    #[test]
    fn regression_job_rejects_tampered_file_and_never_runs_installer() {
        // update.json 의 크기와 다른 파일 — 검사 단계에서 거절
        let r = Rig::new(&["ergo-cad-plugin-0.2.0.zip"], "0.2.0", Some("files/M3d.dll"), FILES);
        let e = r.run(&Installed::None, &|| false).unwrap_err();
        assert!(e.message.contains("크기") || e.message.contains("sha256"), "{}", e.message);
        assert!(r.installs.borrow().is_empty());
        assert!(!r.stage.exists() && !r.zip_dir.exists(), "실패해도 흔적이 없다");
    }

    #[test]
    fn regression_job_rejects_same_size_swap_by_sha256() {
        // 크기는 같고 내용만 바뀐 파일 — 풀 때 sha256 이 잡는다(설치기가 돌기 전)
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("dl");
        std::fs::create_dir_all(&dir).unwrap();
        let listed: Vec<Value> = FILES.iter().map(|(p, d)| json!({ "path": p, "size": d.len(), "sha256": hex(d) })).collect();
        let man = json!({ "kind": "drawbom-update", "format": 1, "app": PACK, "version": "0.2.0", "files": listed });
        let zp = dir.join("ergo-cad-plugin-0.2.0.zip");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&zp).unwrap());
        let opt = zip::write::SimpleFileOptions::default();
        for (p, d) in FILES {
            z.start_file(format!("{PACK}/{p}"), opt).unwrap();
            let mut b = d.to_vec();
            if *p == "files/M3d.dll" {
                b[0] ^= 0xFF; // 같은 길이
            }
            z.write_all(&b).unwrap();
        }
        z.start_file(format!("{PACK}/update.json"), opt).unwrap();
        z.write_all(&serde_json::to_vec(&man).unwrap()).unwrap();
        z.finish().unwrap();
        let installs = RefCell::new(0);
        let deps = Deps { list_assets: &|| Ok(assets(&["ergo-cad-plugin-0.2.0.zip"])), fetch: &|_| Ok(Some(zp.clone())), running: &|| vec![], run_install: &|_| { *installs.borrow_mut() += 1; unreachable!() }, sleep: &|_| {} };
        let stage = tmp.path().join("stage");
        let env = JobEnv { stage_root: &stage, current: &Installed::None };
        let e = run_job(&deps, &env, &mut |_| {}, &|| false).unwrap_err();
        assert!(e.message.contains("sha256") && e.message.contains("M3d.dll"), "{}", e.message);
        assert_eq!(*installs.borrow(), 0);
        assert!(!stage.exists());
    }

    #[test]
    fn edge_job_requires_the_installer_and_matching_version() {
        let no_installer: &[(&str, &[u8])] = &[("files/M3d.dll", b"MZ")];
        let r = Rig::new(&["ergo-cad-plugin-0.2.0.zip"], "0.2.0", None, no_installer);
        let e = r.run(&Installed::None, &|| false).unwrap_err();
        assert!(e.message.contains("Install-TT.ps1"), "{}", e.message);
        // 릴리스 이름은 0.3.0 인데 안은 0.2.0 — 이름만 바꿔 올린 옛 판
        let r = Rig::new(&["ergo-cad-plugin-0.3.0.zip"], "0.2.0", None, FILES);
        let e = r.run(&Installed::None, &|| false).unwrap_err();
        assert!(e.message.contains("0.2.0") && e.message.contains("0.3.0"), "{}", e.message);
        assert!(r.installs.borrow().is_empty());
    }

    #[test]
    fn edge_job_cancel_while_waiting_does_not_install() {
        let r = Rig::new(&["ergo-cad-plugin-0.2.0.zip"], "0.2.0", None, FILES);
        *r.running.borrow_mut() = vec![names(&["AutoCAD"])];
        let calls = RefCell::new(0);
        let cancel = || {
            // 기다리는 단계에 들어선 뒤에만 취소(앞 단계의 취소 확인은 지나간다)
            *calls.borrow_mut() += 1;
            r.phases.borrow().iter().any(|p| matches!(p, Phase::Waiting { .. }))
        };
        let e = r.run(&Installed::None, &cancel).unwrap_err();
        assert!(e.cancelled && e.message == "취소했어요.", "{e:?}");
        assert!(r.installs.borrow().is_empty());
        assert!(!r.stage.exists() && !r.zip_dir.exists());
    }

    #[test]
    fn edge_job_gives_up_after_the_wait_limit() {
        let r = Rig::new(&["ergo-cad-plugin-0.2.0.zip"], "0.2.0", None, FILES);
        *r.running.borrow_mut() = vec![names(&["AutoCAD"])]; // 끝까지 켜져 있음
        let e = r.run(&Installed::None, &|| false).unwrap_err();
        assert!(e.message.contains("30분") && e.message.contains("acad.exe"), "{}", e.message);
        let waits = r.phases.borrow().iter().filter(|p| matches!(p, Phase::Waiting { .. })).count();
        assert_eq!(waits as u64, WAIT_MAX.as_secs() / WAIT_STEP.as_secs() + 1);
        assert!(r.installs.borrow().is_empty());
    }

    #[test]
    fn golden_job_maps_installer_exit_codes() {
        for (code, want) in [(1, "실패한 줄"), (2, "찾지 못했어요"), (3, "켜져 있어"), (42, "알 수 없는")] {
            let mut r = Rig::new(&["ergo-cad-plugin-0.2.0.zip"], "0.2.0", None, FILES);
            r.exit = code;
            let e = r.run(&Installed::None, &|| false).unwrap_err();
            assert!(e.message.contains(want), "{code}: {}", e.message);
            assert_eq!(e.tail, names(&["[알림] 시험"]), "설치기의 마지막 줄을 보인다");
            assert!(!e.cancelled);
            assert!(!r.stage.exists(), "설치기가 실패해도 풀어 둔 것은 치운다");
        }
    }

    #[test]
    fn regression_job_compare_uses_installed_version_for_the_inspect_label_only() {
        // 깔린 판이 더 높아도(다시 설치) 판정은 통과한다 — 설치 자체를 막는 것은 화면의 단추(decide)이지 작업이 아니다
        let r = Rig::new(&["ergo-cad-plugin-0.2.0.zip"], "0.2.0", None, FILES);
        assert!(r.run(&Installed::Ok { version: Some("0.9.0".into()) }, &|| false).is_ok());
    }

    // ── 화면 상태 ──
    #[test]
    fn golden_state_json_reads_tt_dir_and_picks_the_action() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let d = tempfile::tempdir().unwrap();
        std::env::set_var(ENV_TT_DIR, d.path());
        *LATEST.lock().unwrap() = None;
        let v = state_json();
        assert_eq!((v["installed"]["status"].as_str(), v["action"].as_str()), (Some("none"), Some("none")), "{v}");
        assert_eq!(v["supported"], json!(cfg!(windows)));
        *LATEST.lock().unwrap() = Some(Latest { version: "0.2.0".into(), name: "ergo-cad-plugin-0.2.0.zip".into(), size: 5 });
        assert_eq!(state_json()["action"], "install");
        std::fs::write(d.path().join("install-state.json"), "\u{feff}{\"format\":1,\"version\":\"0.1.0\"}").unwrap();
        let v = state_json();
        assert_eq!((v["installed"]["version"].as_str(), v["action"].as_str(), v["latest"]["version"].as_str()), (Some("0.1.0"), Some("update"), Some("0.2.0")), "{v}");
        std::fs::write(d.path().join("install-state.json"), "깨짐").unwrap();
        let v = state_json();
        assert_eq!((v["installed"]["status"].as_str(), v["action"].as_str()), (Some("broken"), Some("blocked")), "{v}");
        *LATEST.lock().unwrap() = None;
        std::env::remove_var(ENV_TT_DIR);
    }

    #[cfg(not(windows))]
    #[test]
    fn edge_install_is_refused_outside_windows() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        assert!(cad_plugin_install().unwrap_err().contains("윈도"));
        assert!(!BUSY.load(Ordering::SeqCst), "거절했으면 바쁨 표시를 켜지 않는다");
    }

    #[test]
    fn edge_install_refuses_a_broken_state_file_and_does_not_start() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        if !cfg!(windows) {
            return; // 윈도 밖은 위 시험이 맡는다
        }
        let d = tempfile::tempdir().unwrap();
        std::env::set_var(ENV_TT_DIR, d.path());
        std::fs::write(d.path().join("install-state.json"), "깨짐").unwrap();
        assert!(cad_plugin_install().unwrap_err().contains("설치 기록"));
        assert!(!BUSY.load(Ordering::SeqCst));
        std::env::remove_var(ENV_TT_DIR);
    }
}
