//! 자기 업데이트(R0714 3차) — 허브 업데이트와 같은 방식을 통합 앱 하나에 쓴다. 규칙은 모두 ErgoHub 의 `drawbom-core`(update·update_check·update_mark)에 있고 여기서 복사하지 않는다:
//! 확인 폴더(`update_dir`)가 정해져 있으면 그 폴더만, 비어 있으면 GitHub 의 최신 릴리스(`update_github`)를 본다. 폴더는 **읽기만** 하고 `<배포 이름>-<판>.zip`(`ErgoDesigner-0.1.1.zip`) 중 가장 높은 판을 검증(update.json 의 크기·sha256)해 로컬로 복사·풀고 → 교체 PowerShell 스크립트가 앱이 끝나길 기다려
//! 설치 폴더를 `.bak_<시각>` 으로 비키고 새 폴더를 놓은 뒤 새 판을 띄운다 → 새 판이 첫 화면을 그린 뒤 `started.json`(교체 스크립트가 남긴 stamp 와 같아야 함)을 못 쓰면(60초) 스크립트가 되돌린다.
//! core 를 이름·경로를 인자로 받게 한 것은 두 곳뿐이다(ErgoHub `update.rs` 배포 이름 판정·`update_mark.rs` `write_started_as`) — 나머지는 이미 `AppProfile`·`StageEnv`·`ScriptOpts` 가 인자로 받는다.
//!
//! - 배포 이름 `ErgoDesigner`, 실행 파일 `ergo-designer.exe`, zip 안 꼴은 `ErgoDesigner/{ergo-designer.exe, WebView2Loader.dll, sympy-runtime/…, update.json}`(`test/pack-update.sh`).
//! - 설정(`<자리>/settings.json`, 이 PC 값): `update_dir`(확인 폴더 — **코드에 경로를 두지 않는다**, 기본 빈 값 = GitHub)·`update_on_start`(기본 켬)·`update_skip`·`update_last`, 그리고 같은 파일에 `pad_folder`(패드 폴더, `src/pad_folder.rs`). 허브 설정(`%APPDATA%\ErgoHub`)과 따로다.
//! - 자리 `<자리>` = 윈도 `%LOCALAPPDATA%\ErgoDesigner`, 그 밖 `$XDG_STATE_HOME`(없으면 `~/.local/state`)`/ErgoDesigner`, 시험용 환경변수 `ERGODESIGNER_STATE_DIR` 가 먼저. 풀기·결과·표식은 `<자리>/update/`.
//! - 허브 탭 안의 허브 자기 업데이트(`plugin:hub|update_*`, `hub:owner`)는 탭에 권한을 안 줘서 계속 막힌다 — 통합 앱이 하나로 업데이트한다.
//! - 업데이트·종료 때 노트·패드·허브 탭의 저장 안 된 것을 먼저 본다(`tray::prepare_tabs` — 탭은 저장만 하고 하던 일은 멈추지 않는다) — 남았으면 그 탭을 보이고 업데이트하지 않는다.
//!   탭의 마무리 훅(색인 취소 등)을 부르는 확정(`tray::finish_tabs`)은 교체 스크립트를 띄우기 직전 한 번뿐이다 — 풀기·검증이 실패해도 색인이 그대로다.
use crate::{
    cad_plugin,
    embed::{self, ModelFetch},
    report::Store,
    tabs, tray,
};
use drawbom_core::{
    appinfo::{self, AppProfile},
    settings, update as U, update_check as UC, update_github as UG, update_mark as M,
};
use serde_json::{json, Map, Value};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};

/// 배포 이름·zip 최상위 폴더·update.json 의 `app`·표식의 `app`
pub const APP_NAME: &str = "ErgoDesigner";
const EXE_STEM: &str = "ergo-designer";
/// 지금 판 — `shell/Cargo.toml` 의 version
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub(crate) const ENV_STATE_DIR: &str = "ERGODESIGNER_STATE_DIR";
/// `0` 이면 '정상 시작' 표식을 안 남긴다(시험용 — 멈춘 새 판 흉내, 허브 `ERGOHUB_SMOKE_START_MARK` 와 같은 뜻)
const ENV_NO_MARK: &str = "ERGODESIGNER_SMOKE_START_MARK";
/// 새 판이 첫 화면을 그렸다는 보고를 기다리는 상한 — 넘으면 표식을 안 남기고 교체 스크립트가 되돌린다
const READY_WAIT: Duration = Duration::from_secs(30);

/// 업데이트가 진행 중인가(한 번에 하나)
static BUSY: AtomicBool = AtomicBool::new(false);

/// core 의 프로그램 정보 — 업데이트가 보는 것은 `name`·`pack`·`exe_stem`(이름 판정·zip 모양·설치 폴더 exe)과 화면 이름뿐이고, 허브 전용 칸(탭·설정 섹션·AUMID 등)은 쓰이지 않는다.
pub fn profile() -> AppProfile {
    AppProfile { name: APP_NAME.into(), pack: APP_NAME.into(), exe_stem: EXE_STEM.into(), display: APP_NAME.into(), local_dir: APP_NAME.into(), ..appinfo::drawbom() }
}

// ---- 자리·설정 -----------------------------------------------------------------------------------

/// 이 프로그램의 로컬 자료 자리 — 설정과 업데이트 풀기·결과·표식이 여기 있다
pub fn state_dir() -> PathBuf {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    env(ENV_STATE_DIR).unwrap_or_else(|| {
        let base = if cfg!(windows) { env("LOCALAPPDATA") } else { env("XDG_STATE_HOME").or_else(|| env("HOME").map(|h| h.join(".local").join("state"))) };
        base.unwrap_or_else(std::env::temp_dir).join(APP_NAME)
    })
}

fn update_root() -> PathBuf {
    state_dir().join("update")
}

fn settings_path() -> PathBuf {
    state_dir().join("settings.json")
}

/// 설정 파일을 읽는다 — 파일이 없거나 비었으면 빈 객체, 있는데 읽지 못하거나 객체가 아니면 오류(쓰기 쪽은 이때 거절해 남은 칸을 지우지 않는다)
fn read_settings_strict() -> Result<Map<String, Value>, String> {
    let path = settings_path();
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(format!("설정 파일을 읽지 못해 저장하지 않았어요({}): {e}", path.display())),
    };
    let body = text.trim_start_matches('\u{feff}');
    if body.trim().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str::<Value>(body) {
        Ok(Value::Object(m)) => Ok(m),
        Ok(_) => Err(format!("설정 파일이 객체가 아니어서 저장하지 않았어요({})", path.display())),
        Err(e) => Err(format!("설정 파일이 깨져 있어 저장하지 않았어요({}): {e}", path.display())),
    }
}

/// 설정 파일(없거나 깨졌으면 빈 객체) — 읽기용. 쓰기는 `save_settings`
pub(crate) fn read_settings() -> Map<String, Value> {
    read_settings_strict().unwrap_or_default()
}

fn folder_state() -> UC::FolderState {
    UC::state(&Value::Object(read_settings()))
}

/// 설정 몇 칸을 바꿔 쓴다(다른 칸은 그대로)
pub(crate) fn save_settings(updates: &[(&str, Value)]) -> Result<(), String> {
    // 읽고-바꾸고-쓰기를 한 번에 하나만 — 확인 스레드(`update_last`)와 설정 탭(업데이트 칸·패드 폴더)이 같은 파일을 겹쳐 쓰면 한쪽 칸이 사라진다
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    // 읽다가 실패한 파일에 빈 객체 위에 새 칸만 써서 다른 칸(업데이트 확인 폴더 등)을 지우지 않는다 — 거절하고 오류를 돌려준다
    let mut m = read_settings_strict()?;
    for (k, v) in updates {
        m.insert((*k).to_string(), v.clone());
    }
    let text = serde_json::to_string_pretty(&Value::Object(m)).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(state_dir()).map_err(|e| format!("설정 폴더를 만들지 못했습니다: {e}"))?;
    settings::atomic_write_text(&settings_path(), &text).map_err(|e| format!("설정을 쓰지 못했습니다: {e}"))
}

/// 실행 중인 프로그램 폴더를 업데이트할 수 있는가(개발 실행·쓰기 권한 없음·exe 이름이 다름이면 까닭)
fn install() -> U::InstallInfo {
    let exe = std::env::current_exe().unwrap_or_default();
    U::install_info(&exe, cfg!(debug_assertions), false, &profile(), &U::can_write_dir)
}

// ---- 정상 시작 표식·결과 -------------------------------------------------------------------------

/// 지금보다 `d` 앞의 시각. 윈도의 `Instant` 는 부팅 시각부터라 부팅 직후(예: 1시간 안)에는 `d` 만큼 뺄 수 없다 — 그때는 `None`(앞 제한 없음).
fn ago(d: Duration) -> Option<Instant> {
    Instant::now().checked_sub(d)
}

/// 막대가 첫 화면을 그린 뒤 '정상 시작' 표식을 남긴다(교체 스크립트가 같은 stamp 를 기다린다). 시작 스레드가 부른다.
pub fn mark_started(app: &AppHandle) {
    if std::env::var(ENV_NO_MARK).is_ok_and(|v| v.trim() == "0") {
        return;
    }
    let store = app.state::<Store>();
    if store.find_since("bar", "ready", ago(Duration::from_secs(3600)), READY_WAIT).is_none() {
        eprintln!("[ErgoDesigner] 첫 화면이 안 그려져 '정상 시작' 표식을 안 남깁니다");
        return;
    }
    let root = update_root();
    match std::fs::create_dir_all(&root).and_then(|()| M::write_started_as(APP_NAME, VERSION, &root.join(M::STARTED_NAME), &root.join(M::RESULT_NAME), std::process::id(), &M::now_iso())) {
        Ok(v) => store.push("shell", "started_mark", v),
        Err(e) => eprintln!("[ErgoDesigner] 정상 시작 표식을 쓰지 못했습니다: {e}"),
    }
}

/// 교체 스크립트가 남긴 결과 중 아직 안 알린 것 → (성공인가, 글). 가져가면 알렸다고 표시한다.
fn take_notice() -> Option<Value> {
    let rp = update_root().join(M::RESULT_NAME);
    let res = M::read_result(&rp)?;
    let (ok, text) = M::result_notice(&res, VERSION, &update_root().join(M::LOG_NAME));
    M::mark_result_reported(&rp);
    Some(json!({ "ok": ok, "text": text }))
}

// ---- 화면(설정 탭)이 부르는 명령 -----------------------------------------------------------------

#[tauri::command]
pub fn update_state(app: AppHandle) -> Value {
    let v = state_json();
    badge(&app);
    v
}

pub fn state_json() -> Value {
    let st = folder_state();
    let inst = install();
    let notice = take_notice();
    if notice.is_some() {
        // 알렸으니 '안 알린 결과가 있다'는 점 표식은 끈다(새 판 표시는 그대로)
        let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        if p.as_ref().is_some_and(is_notice_mark) {
            *p = None;
        }
    }
    json!({
        "app": APP_NAME, "version": VERSION, "folder": st, "last_text": last_text(&st),
        "install": { "ok": inst.ok, "reason": inst.reason }, "notice": notice,
        "pending": PENDING.lock().unwrap().clone(),
    })
}

/// '마지막 확인' 줄 — 다른 판이 적은 것(업데이트 전의 "새 판 있음" 등, 옛 기록에는 `current` 가 없다)은 지금 판에 맞지 않아 안 보인다
fn last_text(st: &UC::FolderState) -> String {
    UC::last_text(if st.update_last["current"] == VERSION { &st.update_last } else { &Value::Null })
}

/// 설정 칸 바꾸기 — 허용 키만, 형이 맞아야 한다(`update_last` 는 확인 결과로만 적는다)
#[tauri::command]
pub fn update_set(values: Value) -> Result<Value, String> {
    let obj = values.as_object().ok_or("설정 값이 객체가 아닙니다")?;
    let mut ups = vec![];
    for (k, v) in obj {
        let ok = match k.as_str() {
            "update_dir" | "update_skip" => v.is_string(),
            "update_on_start" => v.is_boolean(),
            _ => false,
        };
        if !ok {
            return Err(format!("바꿀 수 없는 설정입니다: {k}"));
        }
        ups.push((k.as_str(), if k == "update_dir" { json!(v.as_str().unwrap_or("").trim().trim_matches('"')) } else { v.clone() }));
    }
    save_settings(&ups)?;
    let st = folder_state();
    // 폴더를 정하면 그 폴더만 본다 — GitHub 에서 찾아 둔 새 판 단추를 거둔다
    if !st.update_dir.trim().is_empty() && PENDING.lock().unwrap().as_ref().is_some_and(|p| p["path"].as_str().is_some_and(from_github)) {
        set_found(None);
    }
    Ok(json!({ "folder": st, "last_text": last_text(&st) }))
}

/// 새 판의 `path` 가 폴더의 파일이 아니라 GitHub 에서 받을 주소인가
fn from_github(path: &str) -> bool {
    path.starts_with("https://")
}

/// 새 판 확인(최대 8초) — 폴더가 정해져 있으면 폴더, 비었으면 GitHub. 결과를 `update_last` 에 적고 돌려준다. `manual`([지금 확인]): 건너뛴 판도 묻고 같은 판 zip 도 찾는다.
pub fn check(manual: bool) -> Value {
    check_with(manual, UG::check)
}

fn check_with(manual: bool, github: impl FnOnce(&UC::CheckOpts) -> UC::CheckResult) -> Value {
    // 시작 확인과 [지금 확인]이 겹치면 늦게 끝난 쪽이 앞의 결과를 덮는다 — 한 번에 하나만
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let fail = |message: &str| UC::CheckResult { status: "error".into(), message: message.into(), current: VERSION.into(), ..Default::default() };
    // 못 읽은 설정을 '폴더가 비었다'로 보면 폴더를 쓰는 사람도 GitHub 로 간다 — 확인하지 않는다
    let st = match read_settings_strict() {
        Ok(m) => UC::state(&Value::Object(m)),
        Err(e) => {
            note_check(APP_NAME, &format!("확인하지 않음 — {e}"));
            return json!({ "result": fail("설정 파일을 읽지 못해 확인하지 않았습니다"), "last_text": "" });
        }
    };
    let mut o = UC::CheckOpts::new(VERSION, profile());
    o.skip = if manual { String::new() } else { st.update_skip.clone() };
    o.allow_same = manual;
    let mut res = if st.update_dir.trim().is_empty() { github(&o) } else { UC::check_with_timeout(&st.update_dir, UC::TIMEOUT_SEC, &o) };
    // 새 판이면 표시, 아니면(새 판 없음·오류·건너뜀) 옛 '새 판 있음' 표시를 거둔다 — 설정 탭 화면도 같은 결과로 단추를 숨긴다
    set_found((res.status == "new").then(|| json!({ "version": res.version, "path": res.path })));
    // 확인하는 사이 폴더를 바꿨으면 옛 자리의 결과다. 표시한 **뒤에** 본다 — 이보다 늦게 바꾸면 `update_set` 이 거둔다
    if folder_state().update_dir != st.update_dir {
        set_found(None);
        res = fail("확인하는 사이 업데이트 확인 폴더가 바뀌었습니다. [지금 확인]을 다시 눌러 주세요.");
    }
    note_check(APP_NAME, &format!("{} {}", res.status, res.message));
    let mut last = UC::last_record(&res, None);
    last["current"] = json!(VERSION);
    if let Err(e) = save_settings(&[("update_last", last)]) {
        eprintln!("[ErgoDesigner] 마지막 확인을 적지 못했습니다: {e}");
    }
    json!({ "result": res, "last_text": last_text(&folder_state()) })
}

/// 막대 설정 탭의 점 표시를 켜는 것: 확인에서 찾은 새 판 `{version, path}`(설정 탭을 다시 열어도 단추가 남게) 또는 시작 때 안 알린 업데이트 결과가 있다는 표식 `{notice: true}`
static PENDING: std::sync::Mutex<Option<Value>> = std::sync::Mutex::new(None);

fn is_notice_mark(v: &Value) -> bool {
    v.get("notice").is_some()
}

/// 확인 결과를 반영한다: 새 판이 있으면 그것, 없으면 옛 새 판 표시를 지운다(알림 표식은 알림을 가져갈 때까지 둔다)
fn set_found(found: Option<Value>) {
    let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    if found.is_some() || !p.as_ref().is_some_and(is_notice_mark) {
        *p = found;
    }
}

#[tauri::command(async)]
pub fn update_check(app: AppHandle, manual: bool) -> Value {
    let v = check(manual);
    badge(&app);
    v
}

#[tauri::command]
pub fn update_skip(app: AppHandle, version: String) -> Result<String, String> {
    save_settings(&[("update_skip", json!(version))])?;
    *PENDING.lock().unwrap() = None;
    badge(&app);
    Ok(format!("새 판 {version} 는 건너뜁니다"))
}

/// 새 판 확인 기록 `<자리>/update-check.log` — 화면이 없는 시작 확인이 왜 조용했는지 나중에 본다. 마지막 [`CHECK_LOG_LINES`]줄만 남긴다
const CHECK_LOG: &str = "update-check.log";
const CHECK_LOG_LINES: usize = 200;

pub(crate) fn note_check(what: &str, text: &str) {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let path = state_dir().join(CHECK_LOG);
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let mut lines: Vec<&str> = old.lines().collect();
    let line = format!("{} {what} {}", M::now_iso(), text.split_whitespace().collect::<Vec<_>>().join(" "));
    lines.push(&line);
    let keep = &lines[lines.len().saturating_sub(CHECK_LOG_LINES)..];
    let _ = std::fs::create_dir_all(state_dir()).and_then(|()| std::fs::write(&path, keep.join("\n") + "\n"));
}

/// 막대의 설정 단추에 새 판 표시(점)를 켜거나 끈다 — 디자이너나 에르고캐드플러그인의 새 판, 안 알린 업데이트 결과
pub(crate) fn badge(app: &AppHandle) {
    let on = PENDING.lock().unwrap().is_some() || cad_plugin::new_version().is_some();
    if let Some(bar) = app.get_webview(tabs::BAR) {
        let _ = bar.eval(format!("window.__barBadge && window.__barBadge('settings', {on})"));
    }
}

/// 시작 때의 확인 — 설정이 꺼져 있으면 아무것도 안 본다(`None`). 디자이너를 보고, 깔려 있으면 에르고캐드플러그인도 본다.
/// 확인 폴더를 정한 사람과 설정을 못 읽은 때는 GitHub 로 가지 않으므로 플러그인(GitHub 에만 있다)은 건너뛴다
fn startup_look(github: impl FnOnce(&UC::CheckOpts) -> UC::CheckResult, cad_list: impl FnOnce() -> Result<Vec<(String, u64)>, String>) -> Option<Value> {
    if !folder_state().update_on_start {
        return None;
    }
    let checked = check_with(false, github);
    if read_settings_strict().is_ok_and(|m| UC::state(&Value::Object(m)).update_dir.trim().is_empty()) {
        cad_plugin::startup_look(cad_list);
    }
    Some(checked)
}

/// 막대에 글로 알릴 새 판 `[{cat, text}]` — `cat` 은 [보기]가 여는 설정 갈래. 없으면 빈 목록(조용하다)
fn news() -> Vec<Value> {
    let designer = PENDING.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|p| p["version"].as_str().map(|v| json!({ "cat": "update", "text": format!("디자이너 새 판 {v}") })));
    let cad = cad_plugin::new_version().map(|v| json!({ "cat": "cad", "text": format!("캐드플러그인 새 판 {v}") }));
    designer.into_iter().chain(cad).collect()
}

/// 시작 때 한 번 — 설정이 켜져 있으면 확인하고, 새 판은 막대에 글과 점으로, 안 알린 결과는 점으로 표시한다. 확인 실패는 '마지막 확인' 줄과 확인 기록에만 남는다. 막대가 뜬 뒤 따로 스레드에서 부른다.
/// GitHub 를 쓰는 설치는 그 뒤에 모델도 채운다(이미 최신 판이어도) — 실패하면 적기만 하고 다음에 켤 때 다시 본다.
pub fn startup_check(app: &AppHandle) {
    let checked = startup_look(UG::check, || UG::asset_list(&UC::CheckOpts::new(VERSION, profile())));
    let unreported = M::read_result(&update_root().join(M::RESULT_NAME)).is_some();
    if unreported && PENDING.lock().unwrap().is_none() {
        *PENDING.lock().unwrap() = Some(json!({ "notice": true }));
    }
    badge(app);
    let found = if checked.is_some() { news() } else { vec![] };
    if let Some(bar) = app.get_webview(tabs::BAR).filter(|_| !found.is_empty()) {
        let _ = bar.eval(format!("window.__barNews && window.__barNews({})", Value::from(found)));
    }
    if checked.is_some_and(|r| may_fill_model(&r)) {
        let inst = install();
        if inst.ok {
            note_model(app, fill_model(Path::new(&inst.install_dir)));
        }
    }
}

/// 자동 확인 `checked` 뒤에 모델을 받아도 되는가 — 확인 폴더가 비었고 GitHub 에 닿았을 때만(못 읽은 설정·끊긴 인터넷은 `error`). 확인하는 사이 바꾼 설정도 본다
fn may_fill_model(checked: &Value) -> bool {
    let st = folder_state();
    checked["result"]["status"] != "error" && st.update_on_start && st.update_dir.trim().is_empty()
}

/// 뜻으로 찾기 모델이 없거나 틀릴 때만 GitHub 의 최신 릴리스에서 받아 놓는다. 받은 폴더는 끝나면 지운다
fn fill_model(install_dir: &Path) -> Result<ModelFetch, String> {
    // 시작 때 받는 사이 [업데이트]를 누르면 기다리지 않는다 — 업데이트가 막히지 않게
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let Ok(_one) = ONE_AT_A_TIME.try_lock() else { return Err("이미 받는 중입니다".into()) };
    let mut got = None;
    embed::ensure_model_by(install_dir, |name| {
        got = UG::fetch_asset(name, &UC::CheckOpts::new(VERSION, profile()))?.map(LocalZip);
        Ok(got.as_ref().map(|z| z.0.clone()))
    })
}

/// 모델 놓기 결과를 적는다 — 실패해도 알림은 띄우지 않는다
fn note_model(app: &AppHandle, r: Result<ModelFetch, String>) {
    let note = match r {
        Ok(r) => format!("{r:?}"),
        Err(e) => {
            eprintln!("[ErgoDesigner] 모델 자산을 놓지 못했습니다: {e}");
            format!("실패: {e}")
        }
    };
    app.state::<Store>().push("shell", "update_model", json!({ "result": note }));
}

/// 폴더나 GitHub 의 새 판 zip 을 받아 검증하고 교체 스크립트를 띄운 뒤 앱을 끝낸다(`version` 이 빈 글이면 판 일치는 안 본다 — 시험 `--smoke-update`).
/// 실패하면 아무것도 바꾸지 않은 채 오류 글. 성공하면 앱이 끝나므로 돌아오지 않는다.
pub fn apply(app: &AppHandle, path: &str, version: &str) -> Result<(), String> {
    if BUSY.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return Err("업데이트를 이미 진행 중입니다.".into());
    }
    let r = apply_inner(app, path, version);
    if r.is_err() {
        BUSY.store(false, Ordering::SeqCst);
    }
    r
}

fn apply_inner(app: &AppHandle, path: &str, version: &str) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("업데이트는 윈도에서만 합니다(교체 스크립트가 PowerShell 입니다).".into());
    }
    let inst = install();
    if !inst.ok {
        return Err(inst.reason);
    }
    let prof = profile();
    // GitHub 의 새 판은 먼저 받아 둔다 — 몇 분 걸릴 수 있어 아래 모델 놓기와 같은 까닭으로 저장 확인보다 앞이다
    let got = if from_github(path) {
        let zip = UG::fetch(version, &UC::CheckOpts::new(VERSION, prof.clone())).map_err(|e| format!("새 판을 받지 못했습니다 — 아무것도 바꾸지 않았습니다.\n\n{e}"))?;
        Some(LocalZip(zip))
    } else {
        None
    };
    let src = got.as_ref().map_or(Path::new(path), |z| &z.0);
    // 뜻으로 찾기 모델: 업데이트만 받은 설치에는 models\blink-v1 이 없다 — 업데이트 zip 옆 자산 zip 이나 GitHub 릴리스의 것으로 채운다. 오래 걸리는 일이라 **저장 확인보다 앞에서** 끝낸다
    // (저장 확인 뒤에 두면 그 사이에 쓴 글이 확인 밖에 남는다). 없거나 맞지 않으면 적고 넘어간다 — 업데이트는 막지 않는다.
    let dir = Path::new(&inst.install_dir);
    note_model(app, if got.is_some() { fill_model(dir) } else { embed::ensure_model_from(src, dir) });
    // 노트에 저장 안 된 글이 있으면 풀기 전에 멈춘다 — 풀기는 수십 MB 라 오래 걸릴 수 있다. 풀고 난 뒤 건네기 직전에 한 번 더 본다.
    // (둘 다 '준비' 뿐이라 탭이 저장만 한다 — 업데이트가 중간에 실패해도 색인·쓰던 글 칸은 그대로다. 마무리 훅은 스크립트를 띄우기 직전에 한 번)
    ensure_saved(app)?;
    let local = match got {
        Some(z) => z,
        None => LocalZip(UC::fetch_local(src, None).map_err(|e| format!("업데이트 zip 을 로컬로 복사하지 못했습니다 — 아무것도 바꾸지 않았습니다.\n\n{e}"))?),
    };
    let r = (|| {
        let info = U::inspect_zip(&local.0, VERSION, &prof);
        if !info.ok || (!version.is_empty() && info.version != version) {
            let why = if info.error.is_empty() { "판이 다릅니다".to_string() } else { info.error.clone() };
            return Err(format!("복사한 zip 을 쓸 수 없습니다 — 아무것도 바꾸지 않았습니다.\n\n{why}"));
        }
        let root = update_root();
        let env = U::StageEnv { root: &root, app: &prof, current: VERSION, now: None };
        let staged = U::stage(&local.0, Some(info), &env, &mut |_, _| {}, &|| false).map_err(|e| e.to_string())?;
        ensure_saved(app)?;
        let mut o = U::ScriptOpts::new(&root, std::process::id(), Path::new(&inst.exe), VERSION, &staged.version);
        o.expected_files = Some(staged.files + 1); // update.json 하나가 더 있다
        o.mark_seconds = Some(M::MARK_WAIT_SEC as i64); // 판 번호와 관계없이 새 판의 '정상 시작' 표식을 기다린다(허브 0.x 이전 판 예외를 안 쓴다)
        let script = U::write_updater_script(Path::new(&staged.staged_dir), Path::new(&inst.install_dir), "update", &o).map_err(|e| e.to_string())?;
        // 확정: 여기서부터는 되돌릴 수 없다
        tray::finish_tabs(app);
        U::launch_updater(&U::powershell_exe(), &script, false).map_err(|e| format!("교체 스크립트를 띄우지 못했습니다: {e}"))?;
        Ok(())
    })();
    drop(local); // 풀기 끝났다 — 아래 `exit_now` 는 돌아오지 않으므로 여기서 지운다
    r?;
    app.state::<Store>().push("shell", "update_handover", json!({ "from": VERSION }));
    tray::exit_now(app);
    Ok(())
}

/// 로컬 임시 폴더에 받아 둔 업데이트 zip — 어느 단계에서 멈추든 그 폴더를 지운다
struct LocalZip(PathBuf);

impl Drop for LocalZip {
    fn drop(&mut self) {
        if let Some(d) = self.0.parent() {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

/// 노트·패드·허브 탭에 저장 안 된 것이 있으면(또는 답이 없으면) 그 탭을 보이고 오류로 멈춘다 — 준비 단계뿐(탭은 저장만 한다)
fn ensure_saved(app: &AppHandle) -> Result<(), String> {
    let p = tray::prepare_tabs(app);
    if p.result == tray::Flush::Clean {
        return Ok(());
    }
    Err(blocked(app, p.blame.as_deref().unwrap_or("note"), p.result, p.reason.as_deref()))
}

/// 그 탭을 앞에 내고 멈춤 문구를 만든다. 이유(탭이 알린 것)가 있으면 덧붙인다
fn blocked(app: &AppHandle, id: &str, result: tray::Flush, reason: Option<&str>) -> String {
    tabs::raise_main(app);
    let _ = tabs::open_or_show(app, id);
    let name = app.state::<tabs::Shell>().tabs.iter().find(|t| t.id == id).map_or(id.to_owned(), |t| t.title.clone());
    blocked_text(&name, result, reason)
}

fn blocked_text(name: &str, result: tray::Flush, reason: Option<&str>) -> String {
    let head = if result == tray::Flush::Dirty { format!("{name} 탭에 저장하지 못한 것이 있어 업데이트하지 않았습니다. 저장한 뒤 다시 해 주세요.") } else { format!("{name} 탭이 저장 끝남을 알리지 않아 업데이트하지 않았습니다. {name} 탭을 확인한 뒤 다시 해 주세요.") };
    match reason {
        Some(r) if !r.is_empty() => format!("{head}\n\n{r}"),
        _ => head,
    }
}

#[tauri::command(async)]
pub fn update_apply(app: AppHandle, path: String, version: String) -> Result<(), String> {
    apply(&app, &path, &version)
}

/// 시험 `--smoke-update <zip>`: 막대가 뜬 뒤 그 zip 으로 바로 업데이트를 건다(허브 `ERGOHUB_SMOKE_UPDATE_ZIP` 과 같은 구실). 결과를 `<자리>/smoke-update.txt` 에 남긴다.
pub fn smoke(app: &AppHandle, zip: &Path) {
    let r = apply(app, &zip.to_string_lossy(), "");
    let _ = std::fs::create_dir_all(state_dir());
    let _ = std::fs::write(state_dir().join("smoke-update.txt"), match &r {
        Ok(()) => "ok".to_string(),
        Err(e) => format!("err: {e}"),
    });
    if let Err(e) = r {
        eprintln!("[ErgoDesigner] --smoke-update 실패: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// 시험끼리 환경변수(`ERGODESIGNER_STATE_DIR`)·`PENDING` 을 같이 쓰므로 한 번에 하나
    static SERIAL: Mutex<()> = Mutex::new(());

    fn fresh_state_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ergo-designer-update-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::env::set_var(ENV_STATE_DIR, &d);
        *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = None;
        d
    }

    /// 시작 확인을 지어낸 릴리스로 돌린다: `designer` 는 디자이너 새 판, `installed`·`released` 는 플러그인의 깔린 판·릴리스 판
    fn start_with(tag: &str, designer: Option<&str>, installed: Option<&str>, released: Result<&str, &str>) -> (Vec<Value>, String) {
        let d = fresh_state_dir(tag);
        let tt = d.join("tt");
        std::fs::create_dir_all(&tt).unwrap();
        std::env::set_var(cad_plugin::ENV_TT_DIR, &tt);
        if let Some(v) = installed {
            std::fs::write(tt.join("install-state.json"), json!({ "format": 1, "version": v }).to_string()).unwrap();
        }
        // 앞 시험이 본 새 판을 지운다
        cad_plugin::forget_latest();
        let github = |o: &UC::CheckOpts| match designer {
            Some(v) => UC::CheckResult { status: "new".into(), version: v.into(), path: "https://x/a.zip".into(), current: o.current.clone(), ..Default::default() },
            None => UC::CheckResult { status: "none".into(), message: "새 판이 없습니다".into(), current: o.current.clone(), ..Default::default() },
        };
        startup_look(github, || released.map(|v| vec![(format!("ergo-cad-plugin-{v}.zip"), 5)]).map_err(str::to_owned));
        let got = news();
        std::env::remove_var(cad_plugin::ENV_TT_DIR);
        cad_plugin::forget_latest();
        *PENDING.lock().unwrap() = None;
        (got, std::fs::read_to_string(d.join(CHECK_LOG)).unwrap_or_default())
    }

    fn texts(v: &[Value]) -> Vec<&str> {
        v.iter().map(|x| x["text"].as_str().unwrap()).collect()
    }

    /// 사용자 2026-12-30 "업데이트 발생시 시작시 알람 체크하였음에도 알람 안 옴" — 디자이너와 플러그인 각각
    #[test]
    fn regression_startup_tells_both_the_designer_and_the_cad_plugin() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let _c = cad_plugin::tests::SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let (n, log) = start_with("news-both", Some("9.9.9"), Some("0.2.0"), Ok("0.10.0"));
        assert_eq!(texts(&n), ["디자이너 새 판 9.9.9", "캐드플러그인 새 판 0.10.0"]);
        assert_eq!((n[0]["cat"].as_str(), n[1]["cat"].as_str()), (Some("update"), Some("cad")));
        assert_eq!(log.lines().count(), 2, "{log}");
        assert_eq!(texts(&start_with("news-cad", None, Some("0.2.0"), Ok("0.2.1")).0), ["캐드플러그인 새 판 0.2.1"], "디자이너는 최신이고 플러그인만 새 판");
        assert_eq!(texts(&start_with("news-app", Some("9.9.9"), Some("0.2.0"), Ok("0.2.0")).0), ["디자이너 새 판 9.9.9"]);
    }

    #[test]
    fn golden_startup_is_silent_when_nothing_is_new() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let _c = cad_plugin::tests::SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        assert!(start_with("news-none", None, Some("0.2.0"), Ok("0.2.0")).0.is_empty());
        assert!(start_with("news-absent", None, None, Ok("0.2.0")).0.is_empty(), "플러그인을 안 쓰는 사람에게는 권하지 않는다");
        // 확인에 실패해도 조용하고 까닭은 기록에 남는다
        let (n, log) = start_with("news-fail", None, Some("0.2.0"), Err("GitHub 에 연결하지\n못했습니다"));
        assert!(n.is_empty());
        assert!(log.contains("ergo-cad-plugin 확인 실패 — GitHub 에 연결하지 못했습니다"), "{log}");
    }

    #[test]
    fn edge_startup_respects_the_switch_the_folder_and_a_broken_settings_file() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let _c = cad_plugin::tests::SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let d = fresh_state_dir("news-edge");
        std::fs::write(d.join("install-state.json"), r#"{"format":1,"version":"0.1.0"}"#).unwrap();
        std::env::set_var(cad_plugin::ENV_TT_DIR, &d);
        let run = || startup_look(|o| UC::CheckResult { status: "none".into(), current: o.current.clone(), ..Default::default() }, || panic!("플러그인 목록을 보러 가면 안 된다"));
        save_settings(&[("update_on_start", json!(false))]).unwrap();
        assert!(run().is_none(), "꺼 두면 확인하지 않는다");
        save_settings(&[("update_on_start", json!(true)), ("update_dir", json!(d.to_string_lossy()))]).unwrap();
        assert!(run().is_some(), "폴더를 정했으면 그 폴더만 본다");
        std::fs::write(settings_path(), "깨짐").unwrap();
        assert_eq!(run().unwrap()["result"]["status"], "error");
        assert!(std::fs::read_to_string(d.join(CHECK_LOG)).unwrap().contains("확인하지 않음"));
        std::env::remove_var(cad_plugin::ENV_TT_DIR);
    }

    #[test]
    fn edge_check_log_keeps_only_the_last_lines() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let d = fresh_state_dir("check-log");
        for i in 0..CHECK_LOG_LINES + 5 {
            note_check("시험", &format!("줄{i}"));
        }
        let log = std::fs::read_to_string(d.join(CHECK_LOG)).unwrap();
        assert_eq!(log.lines().count(), CHECK_LOG_LINES);
        assert!(log.lines().next().unwrap().ends_with("줄5") && log.lines().last().unwrap().ends_with(&format!("줄{}", CHECK_LOG_LINES + 4)));
    }

    /// 결함 찾기 2회차 지적 5: 업데이트가 멈춘 문구는 탭이 알린 이유를 덧붙이되, 이유 글 자체는 종료 전용 말("끝내지")이 아니어야 한다
    #[test]
    fn blocked_text_appends_the_tabs_reason() {
        let dirty = blocked_text("패드", tray::Flush::Dirty, Some("편집을 아직 처리하는 중입니다 — 끝난 뒤 다시 해 주세요"));
        assert!(dirty.starts_with("패드 탭에 저장하지 못한 것이 있어 업데이트하지 않았습니다."), "{dirty}");
        assert!(dirty.ends_with("편집을 아직 처리하는 중입니다 — 끝난 뒤 다시 해 주세요"), "{dirty}");
        assert!(blocked_text("허브", tray::Flush::Timeout, None).contains("저장 끝남을 알리지 않아"));
        assert!(!blocked_text("허브", tray::Flush::Dirty, Some("")).contains("\n\n"), "빈 이유는 덧붙이지 않는다");
    }

    /// 지적 1(ergo-shell): 윈도 부팅 1시간 안에는 `Instant::now() - 1시간` 이 패닉한다 — 현재 `Instant` 보다 큰 Duration 이어도 패닉 없이 `None`
    #[test]
    fn ago_does_not_panic_when_duration_exceeds_uptime() {
        assert!(ago(Duration::from_secs(u64::MAX)).is_none()); // 옛 `Instant::now() - d` 는 여기서 패닉
        assert!(ago(Duration::ZERO).is_some());
    }

    /// 앞 제한이 없으면(`None`) 이미 와 있던 보고도 찾는다 — 부팅 1시간 안에서도 막대 '준비' 보고를 본다
    #[test]
    fn find_since_none_sees_earlier_reports() {
        let s = Store::default();
        s.push("bar", "ready", json!({}));
        assert!(s.find_since("bar", "ready", None, Duration::from_millis(50)).is_some());
        assert!(s.find_since("bar", "ready", Some(Instant::now() + Duration::from_secs(1)), Duration::from_millis(10)).is_none());
    }

    /// 지적 4①: 알림(교체 스크립트 결과)을 가져가면 막대 점 표식(PENDING 의 notice)도 꺼져야 한다
    #[test]
    fn taking_the_notice_clears_the_notice_dot() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let d = fresh_state_dir("notice");
        let root = d.join("update");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(M::RESULT_NAME), r#"{"ok":true,"from":"0.1.0","to":"0.1.1"}"#).unwrap();
        *PENDING.lock().unwrap() = Some(json!({ "notice": true })); // 시작 확인이 안 알린 결과를 보고 켠 표식
        let v = state_json();
        assert!(v["notice"].is_object(), "알림을 못 가져옴: {v}");
        assert!(PENDING.lock().unwrap().is_none(), "알림을 가져갔는데 점 표식이 남음");
        assert!(M::read_result(&root.join(M::RESULT_NAME)).is_none(), "알렸다고 표시되지 않음");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 지적 4②: 수동 확인 결과가 새 판 없음(none/latest)·오류여도 옛 '새 판 있음' 표식이 남으면 안 된다 — 설정 탭 화면은 이미 그 결과로 단추를 숨긴다
    #[test]
    fn a_check_without_a_new_version_clears_the_found_version() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let d = fresh_state_dir("check");
        let folder = d.join("share");
        std::fs::create_dir_all(&folder).unwrap(); // zip 없음 → status none
        save_settings(&[("update_dir", json!(folder.to_string_lossy()))]).unwrap();
        *PENDING.lock().unwrap() = Some(json!({ "version": "9.9.9", "path": "/old" }));
        let r = check(true);
        assert_eq!(r["result"]["status"], "none", "{r}");
        assert!(PENDING.lock().unwrap().is_none(), "새 판 없음인데 옛 표식이 남음");
        // 확인 폴더를 못 읽음(error)
        save_settings(&[("update_dir", json!(d.join("없는 폴더").to_string_lossy()))]).unwrap();
        *PENDING.lock().unwrap() = Some(json!({ "version": "9.9.9", "path": "/old" }));
        let r = check(true);
        assert_eq!(r["result"]["status"], "error", "{r}");
        assert!(PENDING.lock().unwrap().is_none(), "오류인데 옛 표식이 남음");
        // 알림 표식({notice:true})은 새 판 확인과 무관 — 가져가기 전에는 남는다
        *PENDING.lock().unwrap() = Some(json!({ "notice": true }));
        check(true);
        assert!(PENDING.lock().unwrap().is_some());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 지적 10: `fetch_local` 이 돌려준 경로의 부모 폴더를 지워도 사용자의 업데이트 폴더(공유 폴더일 수 있음)는 그대로여야 한다 — 원본이 이미 로컬이어도 새 임시 폴더로 복사한다
    #[test]
    fn fetch_local_never_hands_back_the_users_own_folder() {
        let d = std::env::temp_dir().join(format!("ergo-designer-fetch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let share = d.join("share");
        std::fs::create_dir_all(&share).unwrap();
        let zip = share.join("ErgoDesigner-9.9.9.zip");
        std::fs::write(&zip, b"zip bytes").unwrap();
        std::fs::write(share.join("other.txt"), b"keep").unwrap();
        let local = UC::fetch_local(&zip, None).unwrap();
        let local_dir = local.parent().unwrap().to_path_buf();
        assert_ne!(local_dir.canonicalize().unwrap(), share.canonicalize().unwrap(), "원본 폴더를 사본 폴더로 돌려줌");
        assert_ne!(local, zip);
        std::fs::remove_dir_all(&local_dir).unwrap(); // `apply_inner` 가 하는 정리
        assert!(zip.exists() && share.join("other.txt").exists(), "정리가 사용자 폴더를 지움");
        assert_eq!(std::fs::read(&zip).unwrap(), b"zip bytes");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 결함 찾기 2회차 3: 모델 놓기(수 초)는 첫 저장 확인보다 앞 — 뒤에 두면 그 사이에 쓴 글이 저장 확인 밖에 남는다(윈도에서만 도는 길이라 소스 순서로 지킨다)
    #[test]
    fn the_model_is_placed_before_the_first_save_check() {
        let src = include_str!("update.rs");
        let body = &src[src.find("fn apply_inner(").unwrap()..];
        let model = body.find("ensure_model_from(").unwrap();
        let first_save = body.find("ensure_saved(app)?").unwrap();
        assert!(model < first_save, "ensure_model_from 이 첫 ensure_saved 보다 앞이어야 한다");
    }

    /// GitHub 에서 받기는 몇 분 걸릴 수 있다 — 같은 까닭으로 첫 저장 확인보다 앞
    #[test]
    fn regression_the_download_comes_before_the_first_save_check() {
        let src = include_str!("update.rs");
        let body = &src[src.find("fn apply_inner(").unwrap()..];
        for far in ["UG::fetch(", "fill_model("] {
            assert!(body.find(far).unwrap() < body.find("ensure_saved(app)?").unwrap(), "{far}");
        }
    }

    /// 모델은 자동 확인이 켜져 있고 확인 폴더가 비었고 GitHub 에 닿았을 때만 받는다(이미 최신 판이어도)
    #[test]
    fn edge_the_model_is_filled_only_after_a_github_check() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let d = fresh_state_dir("model");
        for (status, want) in [("latest", true), ("new", true), ("none", true), ("error", false)] {
            let r = check_with(false, |_| github_says(status, "", "", ""));
            assert_eq!(may_fill_model(&r), want, "{status}");
        }
        let ok = json!({ "result": { "status": "latest" } });
        save_settings(&[("update_on_start", json!(false))]).unwrap();
        assert!(!may_fill_model(&ok), "자동 확인이 꺼졌다");
        save_settings(&[("update_on_start", json!(true)), ("update_dir", json!("/x"))]).unwrap();
        assert!(!may_fill_model(&ok), "확인 폴더를 쓴다");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 업데이트로 판이 바뀌면 옛 판이 적은 '마지막 확인'은 안 보이고(설정 파일의 다른 칸은 그대로), 지금 판의 확인은 보인다
    #[test]
    fn regression_the_last_check_of_another_version_is_not_shown() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let d = fresh_state_dir("last");
        let none = UC::last_text(&Value::Null);
        for current in [json!("0.0.1"), Value::Null] {
            save_settings(&[("update_skip", json!("9.9.8")), ("update_last", json!({ "t": "2026-12-01T09:00:00", "status": "new", "message": "새 판 있음", "version": VERSION, "current": current }))]).unwrap();
            assert_eq!(state_json()["last_text"], json!(none));
            assert_eq!(update_set(json!({ "update_on_start": true })).unwrap()["last_text"], json!(none));
        }
        let r = check_with(false, |_| github_says("latest", "", "", "지금이 최신 판입니다"));
        assert!(r["last_text"].as_str().unwrap().ends_with("— 지금이 최신 판입니다"), "{r}");
        assert_eq!(state_json()["last_text"], r["last_text"]);
        assert_eq!(folder_state().update_skip, "9.9.8");
        let _ = std::fs::remove_dir_all(&d);
    }

    fn github_says(status: &str, version: &str, path: &str, message: &str) -> UC::CheckResult {
        UC::CheckResult { status: status.into(), version: version.into(), path: path.into(), message: message.into(), ..Default::default() }
    }

    /// 폴더가 정해져 있으면(못 읽는 폴더여도) GitHub 를 부르지 않는다
    #[test]
    fn regression_a_set_folder_never_asks_github() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let d = fresh_state_dir("folder-only");
        for (dir, want) in [(d.clone(), "none"), (d.join("없는 폴더"), "error")] {
            save_settings(&[("update_dir", json!(dir.to_string_lossy()))]).unwrap();
            for manual in [true, false] {
                let r = check_with(manual, |_| panic!("폴더가 있는데 GitHub 를 불렀다"));
                assert_eq!(r["result"]["status"], want, "{r}");
            }
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 폴더가 비었으면 GitHub 를 같은 인수(건너뛴 판·같은 판)로 부르고, 찾은 판을 설정 탭 단추로 남긴다. 폴더를 정하면 그 단추를 거둔다
    #[test]
    fn golden_an_empty_folder_asks_github() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let d = fresh_state_dir("github");
        let url = "https://github.com/x/ErgoDesigner-9.9.9.zip";
        save_settings(&[("update_skip", json!("9.9.8"))]).unwrap();
        for (manual, skip) in [(false, "9.9.8"), (true, "")] {
            let r = check_with(manual, |o| {
                assert_eq!((o.current.as_str(), o.skip.as_str(), o.allow_same), (VERSION, skip, manual));
                github_says("new", "9.9.9", url, "새 판 9.9.9 가 있습니다")
            });
            assert_eq!(r["result"]["version"], "9.9.9");
            assert_eq!(*PENDING.lock().unwrap(), Some(json!({ "version": "9.9.9", "path": url })));
        }
        update_set(json!({ "update_on_start": true })).unwrap();
        assert!(PENDING.lock().unwrap().is_some(), "다른 칸을 바꿔도 단추는 그대로");
        update_set(json!({ "update_dir": d.to_string_lossy() })).unwrap();
        assert!(PENDING.lock().unwrap().is_none());
        assert_eq!(folder_state().update_skip, "9.9.8");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// GitHub 의 답을 기다리는 사이 폴더를 정하면 그 답은 버린다
    #[test]
    fn regression_a_folder_set_during_the_github_check_wins() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let d = fresh_state_dir("late");
        let r = check_with(true, |_| {
            update_set(json!({ "update_dir": d.to_string_lossy() })).unwrap();
            github_says("new", "9.9.9", "https://github.com/x/ErgoDesigner-9.9.9.zip", "새 판")
        });
        assert_eq!(r["result"]["status"], "error", "{r}");
        assert!(PENDING.lock().unwrap().is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 설정 파일이 깨졌으면 폴더를 쓰는 사람인지 알 수 없다 — GitHub 를 부르지 않는다
    #[test]
    fn edge_unreadable_settings_never_ask_github() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let d = fresh_state_dir("broken");
        std::fs::write(settings_path(), "{").unwrap();
        for manual in [true, false] {
            let r = check_with(manual, |_| panic!("설정을 못 읽었는데 GitHub 를 불렀다"));
            assert_eq!(r["result"]["status"], "error", "{r}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// 확인이 실패하면 '마지막 확인' 줄에만 남고 막대 점은 켜지 않는다
    #[test]
    fn edge_a_failed_github_check_only_leaves_the_last_line() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let d = fresh_state_dir("offline");
        let r = check_with(false, |_| github_says("error", "", "", "GitHub 에 연결하지 못했습니다"));
        assert!(r["last_text"].as_str().unwrap().ends_with("— GitHub 에 연결하지 못했습니다"), "{r}");
        assert!(PENDING.lock().unwrap().is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn edge_local_zip_removes_its_folder_when_dropped() {
        let d = std::env::temp_dir().join(format!("ergo-designer-localzip-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.zip"), b"x").unwrap();
        drop(LocalZip(d.join("a.zip")));
        assert!(!d.exists());
    }

    #[test]
    fn profile_names_match_the_release_layout() {
        let p = profile();
        assert_eq!((p.name.as_str(), p.pack.as_str(), p.exe_name().as_str()), ("ErgoDesigner", "ErgoDesigner", "ergo-designer.exe"));
        assert!(UC::zip_pattern(&p.pack).is_match("ErgoDesigner-0.1.1.zip"));
        assert!(!UC::zip_pattern(&p.pack).is_match("ErgoHub-0.1.1.zip")); // 허브 zip 은 후보가 아니다
    }

    #[test]
    fn settings_round_trip_keeps_other_keys_and_defaults_are_empty() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("ergo-designer-update-test-{}", std::process::id()));
        std::env::set_var(ENV_STATE_DIR, &d);
        assert_eq!(folder_state().update_dir, ""); // 사내 경로를 코드에 두지 않는다 — 기본 빈 값
        assert!(folder_state().update_on_start);
        save_settings(&[("update_dir", json!("/x/y"))]).unwrap();
        save_settings(&[("update_skip", json!("0.2.0"))]).unwrap();
        let st = folder_state();
        assert_eq!((st.update_dir.as_str(), st.update_skip.as_str()), ("/x/y", "0.2.0"));
        let bad = update_set(json!({"update_last": {}})).unwrap_err();
        assert!(bad.contains("바꿀 수 없는"), "{bad}");
        assert_eq!(update_set(json!({"update_dir": " \"/a b\" "})).unwrap()["folder"]["update_dir"], json!("/a b"));
        // 같은 파일의 패드 폴더 칸(`src/pad_folder.rs`): 적으면 다음 시작 때 읽히고, 다른 칸은 그대로이며, 웹이 보내는 업데이트 칸으로는 못 바꾼다
        assert_eq!(crate::pad_folder::load_saved(), None, "칸이 없으면 정하지 않음");
        save_settings(&[("pad_folder", json!("/p/패드"))]).unwrap();
        assert_eq!(crate::pad_folder::load_saved(), Some(PathBuf::from("/p/패드")));
        assert_eq!((folder_state().update_dir.as_str(), folder_state().update_skip.as_str()), ("/a b", "0.2.0"), "다른 칸은 그대로");
        assert!(update_set(json!({"pad_folder": "/x"})).is_err(), "패드 폴더는 업데이트 칸 명령으로 못 바꾼다");
        save_settings(&[("pad_folder", Value::Null)]).unwrap();
        assert_eq!(crate::pad_folder::load_saved(), None, "지우면 null");
        assert_eq!(folder_state().update_skip, "0.2.0");
        // 결함 찾기 1회 4: 파일이 있는데 읽지 못하면(깨짐·객체 아님) 쓰기를 거절하고 파일은 그대로 — 남은 칸을 새 칸만 든 파일로 덮지 않는다
        for broken in ["{\"update_dir\": \"/keep\", ", "[1, 2]"] {
            std::fs::write(settings_path(), broken).unwrap();
            let err = save_settings(&[("pad_folder", json!("/p"))]).unwrap_err();
            assert!(err.contains("저장하지 않았어요"), "{err}");
            assert_eq!(std::fs::read_to_string(settings_path()).unwrap(), broken, "거절하면 파일을 안 건드린다");
        }
        std::fs::write(settings_path(), "").unwrap();
        assert!(save_settings(&[("pad_folder", json!("/p"))]).is_ok(), "빈 파일은 잃을 칸이 없다");
        let _ = std::fs::remove_dir_all(&d);
    }
}
