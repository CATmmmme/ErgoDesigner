//! W9 설정·업데이트 명령(`update_*`·`conf_*`·`feedback_*`) — 규칙은 모두 `drawbom-core`(update·update_check·settings_io·migrate·feedback)에 있고
//! 여기는 창·스레드·이벤트를 잇는 얇은 층이다. 화면은 `web/js/conf/`.
//!
//! 업데이트 흐름(원본 `drawbom/ui/update_ui.py`): 끌어놓기 `update_drop` → 확인 → `update_stage`(풀기+sha256 검증, 진행은 `update:progress` 이벤트)
//! → 화면이 종료 훅(저장)을 돌림 → `update_handover`(교체 스크립트 실행 후 종료). 폴더 확인은 `update_check`·`update_fetch`.
//! 교체 스크립트·결과·정상 시작 표식 계약은 docs/설계도.md 3절.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use std::collections::BTreeMap;

use drawbom_core::migrate::{self as M, location as LOC};
use drawbom_core::settings_io::{self as SIO, pages as PG, restart as RS};
use drawbom_core::{appinfo, changelog as CL, diagnostics as D, feedback as FB, paths, settings, update as U, update_check as UC, update_mark};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, State};

use crate::cmd::AppState;

/// 업데이트·되돌리기가 진행 중인가(원본 `update_ui._state["busy"]`)
static BUSY: AtomicBool = AtomicBool::new(false);
/// 폴더 확인이 진행 중인가(원본 `_check["busy"]`)
static CHECK_BUSY: AtomicBool = AtomicBool::new(false);
/// 풀어 둔 새 판(교체 스크립트에 넘기기 직전까지)
static STAGED: Mutex<Option<U::Staged>> = Mutex::new(None);

/// 실행 중인 프로그램의 판
const RUNNING: &str = env!("CARGO_PKG_VERSION");

/// 개발 실행(cargo run — 디버그 빌드)이면 업데이트하지 않는다(원본: `sys.frozen` 이 아닐 때)
const DEV: bool = cfg!(debug_assertions);

fn title() -> String {
    format!("{} 업데이트", appinfo::drawbom().label())
}

fn lock_err<T>(_: T) -> String {
    "상태 잠금 오류".to_string()
}

/// 지금 실행 중인 설치 폴더 판정(원본 `install_info()`)
fn install(state: &AppState) -> U::InstallInfo {
    let exe = std::env::current_exe().unwrap_or_default();
    U::install_info(&exe, DEV, state.portable, &appinfo::drawbom(), &|p: &Path| U::can_write_dir(p))
}

fn exe_name() -> String {
    appinfo::drawbom().exe_name()
}

/// `ui` 섹션 값을 파일에서 다시 읽는다 — 업데이트 확인 키는 PC 값이라 화면 상태 사본이 필요 없다
fn folder_state() -> UC::FolderState {
    UC::state(&settings::get_section(&appinfo::drawbom().ui_section, None))
}

fn save_ui(state: &AppState, updates: &[(&str, Value)]) -> Result<(), String> {
    state.save_ui(updates)
}

fn message(title: String, text: String, level: &str) -> Value {
    json!({"kind": "message", "title": title, "text": text, "level": level})
}

// ════════════════════════════════════════════════════════════════════════
//  상태·끌어놓기
// ════════════════════════════════════════════════════════════════════════

/// 설정 [업데이트] 가 그리는 값 — 지금 판·설치 폴더 판정·이전 판·확인 폴더 설정
#[tauri::command(async)]
pub fn update_state(state: State<AppState>) -> Value {
    let inst = install(&state);
    let rb = U::rollback_info(&inst, &exe_name());
    let st = folder_state();
    json!({
        "running": RUNNING, "title": title(), "busy": BUSY.load(Ordering::SeqCst), "install": inst,
        "rollback": rb, "rollback_line": UC::rollback_line(&rb),
        "folder": st, "last_text": UC::last_text(&st.update_last),
    })
}

/// 끌어놓은 경로들 처리 — 업데이트 zip 이면 `{kind:"confirm"|"message"}`, 아니면 `{kind:"none"}`(다음 처리기에게). 원본 `handle_drop`.
#[tauri::command(async)]
pub fn update_drop(state: State<AppState>, files: Vec<String>) -> Value {
    let app = appinfo::drawbom();
    let zips: Vec<&String> = files.iter().filter(|p| p.to_lowercase().ends_with(".zip")).collect();
    if zips.is_empty() {
        return json!({"kind": "none"});
    }
    let infos: Vec<U::Inspect> = zips.iter().map(|p| U::inspect_zip(Path::new(p), RUNNING, &app)).collect();
    let Some(info) = infos.iter().find(|i| i.is_update).cloned() else { return json!({"kind": "none"}) };
    let t = title();
    if files.len() > 1 {
        return message(t, format!("업데이트 zip 은 하나만 끌어놓으세요(함께 놓은 파일 {}개).", files.len()), "warn");
    }
    if info.demo {
        let mut m = message(t, format!("시연판은 업데이트가 아닙니다.\n\n{}\n\n파일: {}", info.error, info.path), "");
        m["status"] = json!({"text": "시연판 zip — 업데이트가 아닙니다(설치하지 않았습니다)", "level": "warn"});
        return m;
    }
    if !info.other_app.is_empty() {
        let mut m = message(t, format!("{}\n\n파일: {}", info.error, info.path), "warn");
        m["status"] = json!({"text": format!("다른 프로그램({})의 업데이트 zip — 설치하지 않았습니다", appinfo::display_name(Some(&info.other_app))), "level": "warn"});
        return m;
    }
    if BUSY.load(Ordering::SeqCst) {
        return message(t, "업데이트를 이미 진행 중입니다.".into(), "warn");
    }
    if !info.ok {
        return message(t, format!("업데이트 zip 을 쓸 수 없습니다.\n\n{}\n\n파일: {}", info.error, info.path), "error");
    }
    let inst = install(&state);
    if !inst.ok {
        return message(t, format!("{}\n\n(끌어놓은 zip: 버전 {})", inst.reason, info.version), "warn");
    }
    let (text, level) = UC::confirm_text(&info);
    json!({"kind": "confirm", "title": t, "text": text, "level": level, "path": info.path, "version": info.version})
}

// ════════════════════════════════════════════════════════════════════════
//  풀기 → 넘기기
// ════════════════════════════════════════════════════════════════════════

/// 풀기 진행 알림(`update:progress` — `{frac, text}`)
fn progress(app: &AppHandle, frac: f64, text: &str) {
    let _ = app.emit("update:progress", json!({"frac": frac, "text": text}));
}

/// zip 을 풀고 sha256·크기를 모두 검증한다(진행은 `update:progress`). 성공하면 새 판 정보 — 이어서 화면이 종료 훅을 돌리고 `update_handover`.
/// 실패하면 아무것도 바꾸지 않은 채 오류 글. 원본 `update_ui._run` 의 `work`.
#[tauri::command(async)]
pub fn update_stage(app: AppHandle, path: String) -> Result<Value, String> {
    if BUSY.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return Err("업데이트를 이미 진행 중입니다.".to_string());
    }
    let profile = appinfo::drawbom();
    let root = update_mark::update_root();
    let env = U::StageEnv { root: &root, app: &profile, current: RUNNING, now: None };
    let h = app.clone();
    let r = U::stage(Path::new(&path), None, &env, &mut |f, t| progress(&h, f, t), &|| false);
    match r {
        Ok(st) => {
            let v = json!({"version": st.version, "files": st.files, "size": st.size, "from": RUNNING});
            *STAGED.lock().map_err(lock_err)? = Some(st);
            Ok(v)
        }
        Err(e) => {
            BUSY.store(false, Ordering::SeqCst);
            eprintln!("[ErgoHub] 업데이트 풀기 실패: {e}");
            Err(e.to_string())
        }
    }
}

/// 풀어 둔 새 판을 버린다(저장 실패를 보고 사용자가 그만둔 경우 — 원본 `cancelled`). 풀어 둔 폴더는 다음 풀기가 지운다.
#[tauri::command]
pub fn update_cancel() {
    if let Ok(mut g) = STAGED.lock() {
        *g = None;
    }
    BUSY.store(false, Ordering::SeqCst);
}

/// 교체 스크립트를 띄우고 앱을 끝낸다 — 화면이 종료 훅(탭 저장)을 마친 뒤에 부른다. 스크립트가 앱 종료를 기다린 뒤 폴더를 바꾸고
/// 새 exe 를 띄운다(원본 `hand_over` + `stop_dearpygui`). 실패하면 아무것도 바꾸지 않은 채 오류 글.
#[tauri::command(async)]
pub fn update_handover(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    let staged = STAGED.lock().map_err(lock_err)?.take().ok_or("풀어 둔 새 판이 없습니다")?;
    let inst = install(&state);
    let r = (|| -> Result<(), String> {
        if !inst.ok {
            return Err(inst.reason.clone());
        }
        let mut o = U::ScriptOpts::new(&update_mark::update_root(), std::process::id(), Path::new(&inst.exe), RUNNING, &staged.version);
        o.expected_files = Some(staged.files + 1);
        let script = U::write_updater_script(Path::new(&staged.staged_dir), Path::new(&inst.install_dir), "update", &o).map_err(|e| e.to_string())?;
        U::launch_updater(&U::powershell_exe(), &script, false).map_err(|e| e.to_string())?;
        Ok(())
    })();
    match r {
        Ok(()) => {
            crate::exit_app(&app);
            Ok(())
        }
        Err(e) => {
            BUSY.store(false, Ordering::SeqCst);
            eprintln!("[ErgoHub] 교체 스크립트를 띄우지 못했습니다: {e}");
            Err(e)
        }
    }
}

// ════════════════════════════════════════════════════════════════════════
//  [이전 판으로]
// ════════════════════════════════════════════════════════════════════════

/// 이전 판으로 되돌릴 확인 글 — 못 하면 `{ok:false, text}`(그 까닭). 원본 `start_rollback` 의 앞부분.
#[tauri::command(async)]
pub fn update_rollback_ask(state: State<AppState>) -> Value {
    if BUSY.load(Ordering::SeqCst) {
        return json!({"ok": false, "text": "업데이트를 이미 진행 중입니다.", "level": "warn"});
    }
    let rb = U::rollback_info(&install(&state), &exe_name());
    if !rb.ok {
        return json!({"ok": false, "text": UC::rollback_line(&rb), "level": ""});
    }
    json!({"ok": true, "title": title(), "text": UC::rollback_confirm_text(&rb, RUNNING), "version": rb.version})
}

/// 화면이 종료 훅을 마친 뒤 부른다 — 되돌리기 모드 교체 스크립트를 띄우고, 떠나는 판을 '건너뛴 판' 으로 적고, 앱을 끝낸다.
#[tauri::command(async)]
pub fn update_rollback_handover(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    if BUSY.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return Err("업데이트를 이미 진행 중입니다.".to_string());
    }
    let r = (|| -> Result<(), String> {
        let rb = U::rollback_info(&install(&state), &exe_name());
        if !rb.ok {
            return Err(UC::rollback_line(&rb));
        }
        let o = U::ScriptOpts::new(&update_mark::update_root(), std::process::id(), Path::new(&rb.exe), RUNNING, &rb.version);
        let script = U::write_rollback_script(Path::new(&rb.backup), Path::new(&rb.install_dir), &o).map_err(|e| e.to_string())?;
        U::launch_updater(&U::powershell_exe(), &script, false).map_err(|e| e.to_string())?;
        // 옛 판에는 이 코드가 없으므로 교체 스크립트를 띄운 뒤 떠나기 전에 적는다(원본 `skip_left_version` — 못 적어도 되돌리기는 막지 않는다)
        let skip = UC::skip_after_rollback(&folder_state().update_skip, RUNNING);
        if let Err(e) = save_ui(&state, &[("update_skip", json!(skip))]) {
            eprintln!("[ErgoHub] 건너뛴 판을 적지 못했습니다: {e}");
        }
        Ok(())
    })();
    match r {
        Ok(()) => {
            crate::exit_app(&app);
            Ok(())
        }
        Err(e) => {
            BUSY.store(false, Ordering::SeqCst);
            Err(e)
        }
    }
}

// ════════════════════════════════════════════════════════════════════════
//  업데이트 확인 폴더
// ════════════════════════════════════════════════════════════════════════

/// 폴더 확인(최대 8초) — 결과를 `update_last` 에 적고 돌려준다. `manual`([지금 확인]): 건너뛴 판도 묻고 같은 판 zip 도 찾는다.
/// 폴더가 비었거나 확인 중이면 `ran:false` 와 상태 줄 글. 원본 `check_folder_updates`·`handle_check_result`.
#[tauri::command(async)]
pub fn update_check(state: State<AppState>, manual: bool) -> Value {
    let st = folder_state();
    if st.update_dir.trim().is_empty() {
        return json!({"ran": false, "status_text": if manual { "업데이트 확인 폴더를 먼저 정하세요(설정 [업데이트])" } else { "" }, "level": "warn"});
    }
    if CHECK_BUSY.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return json!({"ran": false, "status_text": if manual { "업데이트를 확인하는 중입니다" } else { "" }, "level": ""});
    }
    let mut o = UC::default_opts(RUNNING);
    o.skip = if manual { String::new() } else { st.update_skip.clone() };
    o.allow_same = manual;
    let res = UC::check_with_timeout(&st.update_dir, UC::TIMEOUT_SEC, &o);
    CHECK_BUSY.store(false, Ordering::SeqCst);
    if let Err(e) = save_ui(&state, &[("update_last", UC::last_record(&res, None))]) {
        eprintln!("[ErgoHub] 마지막 확인을 적지 못했습니다: {e}");
    }
    let (text, level) = match (res.status.as_str(), manual) {
        ("error", _) => (if res.message.is_empty() { "업데이트 확인 실패".to_string() } else { res.message.clone() }, "warn"),
        ("new" | "same", _) => (String::new(), ""),
        (s, true) => (res.message.clone(), if s == "latest" { "ok" } else { "" }),
        _ => (String::new(), ""),
    };
    let new_text = (res.status == "new").then(|| UC::new_version_text(&res, RUNNING));
    let same_text = (res.status == "same" && manual).then(|| UC::same_version_text(&res, RUNNING));
    json!({"ran": true, "result": res, "status_text": text, "level": level, "new_text": new_text, "same_text": same_text, "title": title(), "last_text": UC::last_text(&folder_state().update_last)})
}

/// 이 판 건너뛰기 — `update_skip` 에 적는다
#[tauri::command(async)]
pub fn update_skip(state: State<AppState>, version: String) -> Result<String, String> {
    save_ui(&state, &[("update_skip", json!(version))])?;
    Ok(format!("새 판 {version} 는 건너뜁니다(설정 [업데이트] 에서 되돌릴 수 있음)"))
}

/// 폴더의 zip 을 로컬 임시 폴더로 복사하고 다시 검증한다 → 로컬 경로(원본 `start_folder_update` 의 `work`·`done`). 이어서 화면이 `update_stage`.
#[tauri::command(async)]
pub fn update_fetch(state: State<AppState>, path: String, version: String) -> Result<String, String> {
    if BUSY.load(Ordering::SeqCst) {
        return Err("업데이트를 이미 진행 중입니다.".to_string());
    }
    let inst = install(&state);
    if !inst.ok {
        return Err(format!("{}\n\n(업데이트 확인 폴더의 zip: 버전 {})", inst.reason, version));
    }
    let local = UC::fetch_local(Path::new(&path), None).map_err(|e| format!("업데이트 zip 을 로컬로 복사하지 못했습니다 — 아무것도 바꾸지 않았습니다.\n\n{e}"))?;
    let info = U::inspect_zip(&local, RUNNING, &appinfo::drawbom());
    if !info.ok || info.version != version {
        let why = if info.error.is_empty() { "판이 다릅니다".to_string() } else { info.error };
        return Err(format!("복사한 zip 을 쓸 수 없습니다 — 아무것도 바꾸지 않았습니다.\n\n{why}"));
    }
    Ok(local.to_string_lossy().to_string())
}

/// 새 판 zip 안의 업데이트 내역(지금보다 높은 판)
#[tauri::command(async)]
pub fn update_changelog(path: String) -> String {
    let p = appinfo::drawbom();
    let entries = UC::zip_changelog(Path::new(&path), RUNNING, &p.name, &p.pack);
    let text = entries.iter().map(drawbom_core::changelog::entry_text).collect::<Vec<_>>().join("\n\n");
    if text.is_empty() { "이 zip 에 업데이트 내역이 없습니다.".to_string() } else { text }
}

/// 업데이트 확인 설정 저장 — 허용한 키만(원본 `save_folder_state`)
#[tauri::command(async)]
pub fn update_folder_set(state: State<AppState>, values: Value) -> Result<Value, String> {
    let Some(obj) = values.as_object() else { return Err("저장할 값은 객체여야 합니다".to_string()) };
    let mut ups: Vec<(&str, Value)> = vec![];
    for (k, v) in obj {
        let key = UC::KEYS.iter().copied().find(|x| x == k).ok_or_else(|| format!("저장할 수 없는 값입니다: {k}"))?;
        let ok = match key {
            "update_dir" | "update_skip" => v.is_string(),
            "update_on_start" | "update_ask_off" => v.is_boolean(),
            _ => false, // update_last 는 확인 결과로만 적는다
        };
        if !ok {
            return Err(format!("값 모양이 틀립니다: {k}"));
        }
        let v = if key == "update_dir" { json!(v.as_str().unwrap_or("").trim().trim_matches('"')) } else { v.clone() };
        ups.push((key, v));
    }
    save_ui(&state, &ups)?;
    let st = folder_state();
    Ok(json!({"folder": st, "last_text": UC::last_text(&st.update_last)}))
}

/// 시작 때 — '업데이트 확인 폴더 지정' 창을 띄울지, 시작 확인을 할지(원본 `startup_ask`·`startup_check`)
#[tauri::command]
pub fn update_startup() -> Value {
    // 안드로이드는 업데이트 흐름이 없다(zip 교체 스크립트는 윈도 전용 — 앱 갱신은 설치 파일로) — 폴더 지정 창도 시작 확인도 띄우지 않는다(R0688)
    if cfg!(mobile) {
        return json!({"ask": false, "check": false, "smoke_zip": ""});
    }
    let st = folder_state();
    let smoke = std::env::var(U::SMOKE_ENV).unwrap_or_default();
    json!({
        "ask": UC::should_ask_folder(&st),
        "check": st.update_on_start && !st.update_dir.trim().is_empty(),
        "smoke_zip": smoke.trim(),
    })
}

/// 저장 실패 안내 글과 [그래도 …] 단추 글(원본 `save_fail_text`·`SAVE_FAIL_YES`) — `action`: update | rollback | close | quit
#[tauri::command]
pub fn update_save_fail_text(names: Vec<String>, action: String) -> Value {
    json!({"text": UC::save_fail_text(&names, &action), "yes": UC::save_fail_yes(&action)})
}

/// 지정한 폴더가 폴더인지(지정 창의 끌어놓기 — 파일을 놓으면 그 파일이 든 폴더, 원본 `accept_drop`)
#[tauri::command]
pub fn update_folder_of(path: String) -> String {
    let p = PathBuf::from(&path);
    if p.is_dir() {
        return path;
    }
    p.parent().map(|d| d.to_string_lossy().to_string()).unwrap_or_default()
}

// ════════════════════════════════════════════════════════════════════════
//  시작 — 옛 자료 이전(원본 `app.main` 앞머리). 다시 시작 기다림은 걷은 단독판 `src-tauri` 의 몫이었다(걷음 R0748, cc4a4294)
// ════════════════════════════════════════════════════════════════════════

/// 시작 때 이전한 결과 알림(화면이 한 번 가져간다)
static MIGRATION: Mutex<Option<M::Notice>> = Mutex::new(None);
/// 이번 실행의 첫 복사가 실패했나
static SPLIT_FAILED: AtomicBool = AtomicBool::new(false);

/// 자료를 읽거나 쓰기 전에 한 번 — ① 처음이면 DrawBOM 자료를 허브 전용 자리로 복사한다(R0688). 실패하면 빈 자리로 시작하지 않는다
/// ② 첫 실행이면 옛 MDesign 자료·바로가기를 옮긴다(시연판은 안 옮김). 설정을 읽는 `AppState::load()` 보다 먼저 돌아야 옮긴 값이 첫 화면에 보인다.
/// 걷은 단독판(cc4a4294)은 앱을 만들기 전에 불러 실패를 상자로 알렸고, 플러그인 `setup` 도 부른다(탭만 있는 껍데기를 위해) — 한 프로세스에서 한 번만 돈다(결과를 기억). 돌려주는 값은 ①의 결과다(`Ok(Ok(()))` = 이번 실행에 복사했다).
/// 다시 시작 기다림·진단 기록(`diagnostics::install`)은 프로세스 주인(걷은 단독판 `src-tauri`, cc4a4294)의 몫이라 여기 없다.
pub fn startup_data() -> Result<Result<(), M::split::Skip>, String> {
    static DONE: std::sync::OnceLock<Result<Result<(), M::split::Skip>, String>> = std::sync::OnceLock::new();
    DONE.get_or_init(|| {
        // 자료를 읽거나 쓰기 전에 — 처음이면 DrawBOM 자료를 허브 전용 자리로 복사해 온다(R0688). 실패하면 빈 자리로 시작하지 않는다
        let split = split_from_drawbom()?;
        #[cfg(desktop)]
        {
            // 설정 탭에서 예약한 DrawBOM 자료 합치기 — 지난번에 끊긴 흔적을 못 되돌리면 시작하지 않는다
            if let Some(n) = M::import::run_if_requested()? {
                if let Ok(mut g) = MIGRATION.lock() {
                    *g = Some(n);
                }
            }
            migrate_old_mdesign();
        }
        Ok(split)
    })
    .clone()
}

/// 첫 실행이면 옛 MDesign 자료를 옮기고 알림을 남긴다(시연판은 안 옮김) — 데스크톱만
#[cfg(desktop)]
fn migrate_old_mdesign() {
    let res = M::run_migration_if_needed();
    if res.is_none() {
        return;
    }
    let (data, err) = settings::load_ex(None, false).unwrap_or_else(|e| (settings::defaults(), e.to_string()));
    let notice = M::take_migration_notice(res.as_ref(), &data, &err, &appinfo::drawbom().ui_section);
    if let Ok(mut g) = MIGRATION.lock() {
        if notice.is_some() || g.is_none() {
            *g = notice;
        }
    }
}

/// 첫 실행이면 옛 DrawBOM 의 자료를 허브 전용 자리로 복사한다(`migrate::split`, 설계도 2절). 복사했으면 상태줄 알림을 남긴다. 실패는 한국어 글 — 새 자리는 생기지 않는다.
pub fn split_from_drawbom() -> Result<Result<(), M::split::Skip>, String> {
    let res = M::split::run_if_needed().inspect_err(|_| SPLIT_FAILED.store(true, Ordering::SeqCst))?;
    Ok(res.map(|rep| {
        if let Ok(mut g) = MIGRATION.lock() {
            *g = Some(M::Notice { kind: "status".into(), level: "ok".into(), text: rep.notice_text() });
        }
    }))
}

/// 첫 복사가 실패해 허브가 안 열렸나 — 실패 화면이 [DrawBOM 자료 없이 시작] 을 보일지 정한다(합치기를 못 되돌린 실패에는 안 보인다)
#[tauri::command]
pub fn conf_split_failed() -> bool {
    SPLIT_FAILED.load(Ordering::SeqCst)
}

/// [DrawBOM 자료 없이 시작] — 다음에 켤 때부터 첫 복사 없이 빈 허브로 시작한다
#[tauri::command(async)] // DrawBOM 저장 위치(네트워크일 수 있다)를 본다
pub fn conf_start_empty() -> Result<(), String> {
    if !conf_split_failed() {
        return Err("첫 복사가 실패했을 때만 쓸 수 있습니다".into());
    }
    M::split::choose_empty()
}

/// 시작 때 옛 자료를 옮겼으면 알림 `{kind:"modal"|"status", level, text}`, 아니면 null — 한 번만 돌려준다
#[tauri::command]
pub fn conf_migration() -> Value {
    MIGRATION.lock().ok().and_then(|mut g| g.take()).map_or(Value::Null, |n| json!(n))
}

// ════════════════════════════════════════════════════════════════════════
//  버전 단추 — 업데이트 내역(원본 version_tooltip·changelog 창)
// ════════════════════════════════════════════════════════════════════════

/// 머리 줄 버전 단추의 툴팁(최신 5판)과 눌렀을 때 창에 보일 전체 내역 — 내장 changelog.json 을 이 판 이하로 거른 것
#[tauri::command]
pub fn conf_changelog() -> Value {
    let p = appinfo::drawbom();
    let entries = CL::for_app(&p.name, CL::VERSION, &CL::embedded());
    let (tip, more) = CL::tooltip_text(&entries, CL::TOOLTIP_LIMIT);
    json!({"title": format!("{} {} 업데이트 내역", p.label(), CL::VERSION), "tooltip": tip, "more": more, "text": CL::full_text(&entries)})
}

// ════════════════════════════════════════════════════════════════════════
//  진단 기록(원본 diagnostics) — 화면 신호·화면 오류
// ════════════════════════════════════════════════════════════════════════

/// 화면이 1초마다 보내는 살아 있음 신호. `pause` 이면 감시를 쉰다(화면이 안 보임 — 최소화·가려짐)
#[tauri::command]
pub fn conf_diag_heartbeat(pause: bool) {
    if let Some(r) = D::current() {
        if pause {
            r.pause();
        } else {
            r.heartbeat();
        }
    }
}

/// 화면 안 오류 한 건을 기록(원본 `record_exception` 의 화면 쪽) — 종류는 아래 둘만
#[tauri::command]
pub fn conf_diag_report(kind: String, text: String) {
    if matches!(kind.as_str(), "js-error" | "js-rejection") {
        D::record_report(&kind, &text);
    }
}

// ════════════════════════════════════════════════════════════════════════
//  개선 요청 쓰기(원본 feedback_ui) — 규칙은 core feedback
// ════════════════════════════════════════════════════════════════════════

/// 쓰기 창이 그릴 값 — 이 프로그램에 단추가 있는가·폴더가 정해진 판인가·화면 이름과 판. 폴더 값 자체는 화면에 주지 않는다.
#[tauri::command]
pub fn feedback_state() -> Value {
    let p = appinfo::drawbom();
    json!({
        "enabled": p.feedback,
        "folder_set": !FB::feedback_dir(None, None, FB::FROZEN).trim().is_empty(),
        "label": p.label(),
        "version": RUNNING,
        "no_folder_text": FB::NO_FOLDER_TEXT,
        "title_chars": FB::TITLE_CHARS,
    })
}

/// 요청을 저장한다(최대 5초) — 제목·내용이 비면 오류 글(창에 보임). 돌려주는 값은 core `Saved`(status·message·error·path)
#[tauri::command(async)]
pub fn feedback_send(title: String, body: String, tab: String) -> Result<Value, String> {
    let p = appinfo::drawbom();
    let req = FB::make_request(&title, &body, &p.name, RUNNING, &tab, FB::now_local(), &FB::windows_user(), &FB::pc_name())?;
    let s = FB::save(&req, &FB::feedback_dir(None, None, FB::FROZEN), None, FB::TIMEOUT);
    Ok(json!({"status": s.status, "path": s.path, "message": s.message, "error": s.error}))
}

/// 시작 끝무렵 한 번 — 보관함에 남은 요청을 백그라운드로 공유 폴더에 옮기고(끝나면 `feedback:resent` 이벤트 `{sent,left}`),
/// 처음 한 번 안내를 띄울지 알려 준다. 시연판·시험(smoke) 실행이면 아무것도 하지 않는다.
#[tauri::command(async)]
pub fn feedback_startup(app: AppHandle, state: State<AppState>) -> Value {
    let smoke = std::env::vars().any(|(k, _)| k.starts_with("ERGOHUB_SMOKE"));
    if state.portable || smoke || !appinfo::drawbom().feedback {
        return json!({"hint": false, "text": FB::HINT_TEXT});
    }
    let folder = FB::feedback_dir(None, None, FB::FROZEN);
    if !folder.trim().is_empty() && !FB::pending(None).is_empty() {
        std::thread::spawn(move || {
            let r = FB::resend_outbox(&folder, None, FB::TIMEOUT);
            if r.sent > 0 {
                let _ = app.emit("feedback:resent", json!({"sent": r.sent, "left": r.left}));
            }
        });
    }
    let sec = settings::get_section(&appinfo::drawbom().ui_section, None);
    json!({"hint": FB::should_show_hint(&sec, state.portable, smoke), "text": FB::HINT_TEXT})
}

/// 안내를 띄웠다 — 다시 띄우지 않게 설정에 적는다(원본 `_mark_hint`)
#[tauri::command(async)]
pub fn feedback_hint_done(state: State<AppState>) -> Result<(), String> {
    save_ui(&state, &[(FB::HINT_KEY, json!(true))])
}

// ════════════════════════════════════════════════════════════════════════
//  설정 내보내기·가져오기(원본 settings_dialog 의 SettingsDialog·PreviewDialog)
// ════════════════════════════════════════════════════════════════════════

/// 미리보기 창이 쥐고 있는 가져올 묶음(원본 `PreviewDialog.bundle`)
static BUNDLE: Mutex<Option<SIO::Bundle>> = Mutex::new(None);

/// 적용 방식 — 원본 `MODES`
const MODES: [(&str, &str); 2] = [("replace", "교체 — 고른 도구의 설정을 가져온 값으로 바꿉니다"), ("merge", "병합 — 가져온 값만 얹고 나머지는 이 PC 값을 둡니다")];

/// 내보내기 창이 그릴 도구·옵션 목록과 적용 방식 글
#[tauri::command]
pub fn conf_tools() -> Value {
    let tools: Vec<Value> = SIO::TOOL_ORDER
        .iter()
        .map(|k| {
            let spec = SIO::TOOLS.iter().find(|t| t.key == *k);
            let what = SIO::TOOL_WHAT.iter().find(|(key, _)| key == k).map_or(SIO::tool_label(k), |(_, w)| w.to_string());
            let options: Vec<Value> = spec.map_or(vec![], |t| t.optional.iter().map(|(opt, label, _)| json!({"key": opt, "label": format!("{label} 포함")})).collect());
            json!({"key": k, "label": SIO::tool_label(k), "what": what, "options": options})
        })
        .collect();
    json!({"tools": tools, "modes": MODES.iter().map(|(k, t)| json!({"key": k, "text": t})).collect::<Vec<_>>()})
}

/// 내보내기 기본 파일 이름(`ErgoHub설정_<도구>_<날짜>.zip`)
#[tauri::command]
pub fn conf_export_name(tools: Vec<String>) -> String {
    SIO::default_export_name(Some(&tools), None)
}

/// 고른 도구의 설정을 zip 으로 내보낸다 — 결과는 실측(도구·섹션·파일·바이트)
#[tauri::command(async)]
pub fn conf_export(path: String, tools: Vec<String>, options: BTreeMap<String, bool>) -> Result<Value, String> {
    if path.trim().is_empty() {
        return Err("내보낼 파일 경로가 비었습니다".into());
    }
    let r = SIO::export_zip(Path::new(&path), Some(&tools), &options, None)?;
    let text = format!("내보냈습니다: {}\n도구 {}개 · 설정 {}개 · 파일 {}개 · {}바이트(실측)", paths::win_path(&r.path), r.tools.len(), r.sections, r.files, r.bytes);
    Ok(json!({"result": r, "text": text, "status": format!("설정을 내보냈습니다: {}", Path::new(&r.path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())}))
}

/// 백업 폴더(없으면 만든다) — 화면이 `shell_open` 으로 연다
#[tauri::command]
pub fn conf_backups_dir() -> Result<String, String> {
    SIO::backups_dir().map(|p| p.to_string_lossy().to_string()).map_err(|e| e.to_string())
}

/// 이 파일이 설정 zip 인가(끌어놓기가 업데이트 zip 다음에 묻는다)
#[tauri::command(async)]
pub fn conf_is_settings_zip(path: String) -> bool {
    SIO::is_settings_zip(Path::new(&path))
}

/// 가져올 zip 을 읽어 검증하고 미리보기 창이 그릴 값을 돌려준다(원본 `open_preview`) — 못 쓰는 파일이면 `{kind:"message"}`
#[tauri::command(async)]
pub fn conf_import_open(path: String) -> Value {
    let t = "설정 가져오기".to_string();
    let shown = paths::win_path(&path);
    let b = match SIO::read_bundle(Path::new(&path)) {
        Ok(b) => b,
        Err(e) => {
            let mut m = message(t, format!("가져올 수 없는 파일입니다.\n\n{e}\n\n{shown}"), "warn");
            m["status"] = json!({"text": format!("설정 가져오기 실패: {e}"), "level": "warn"});
            return m;
        }
    };
    let have = b.tools();
    if have.is_empty() {
        return message(t, format!("이 설정 파일에는 이 프로그램({})이 쓰는 도구 설정이 없습니다.\n\n{shown}", appinfo::drawbom().label()), "warn");
    }
    let m = &b.manifest;
    let sv = |k: &str, d: &str| m.get(k).map(|v| v.as_str().map_or(v.to_string(), str::to_string)).unwrap_or(d.to_string());
    let out = json!({
        "kind": "preview", "name": Path::new(&path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        "created": sv("created", "?"), "app": appinfo::display_name(Some(&sv("app", "DrawBOM"))), "app_version": sv("app_version", "?"),
        "tools": have.iter().map(|k| json!({"key": k, "label": SIO::tool_label(k)})).collect::<Vec<_>>(),
        "modes": MODES.iter().map(|(k, t)| json!({"key": k, "text": t})).collect::<Vec<_>>(),
        "note": "적용하기 전에 지금 설정을 백업 폴더에 zip 으로 자동 저장합니다. 이 PC 에만 있는 파일은 지우지 않습니다.",
    });
    if let Ok(mut g) = BUNDLE.lock() {
        *g = Some(b);
    }
    out
}

/// 고른 도구·방식으로 적용하면 무엇이 바뀌는지 글로(원본 `PreviewDialog.refresh`)
#[tauri::command(async)]
pub fn conf_import_preview(tools: Vec<String>, mode: String) -> Result<String, String> {
    let g = BUNDLE.lock().map_err(lock_err)?;
    let b = g.as_ref().ok_or("가져올 파일을 먼저 고르세요")?;
    Ok(SIO::preview_text(&SIO::preview(b, Some(&tools), &mode, None), 8))
}

/// 가져오기 적용 — 먼저 지금 설정을 백업하고 섹션·파일을 쓴다. 화면이 종료 훅(저장)을 먼저 돌려야 한다.
#[tauri::command(async)]
pub fn conf_import_apply(tools: Vec<String>, mode: String) -> Result<Value, String> {
    let g = BUNDLE.lock().map_err(lock_err)?;
    let b = g.as_ref().ok_or("가져올 파일을 먼저 고르세요")?;
    if tools.is_empty() {
        return Err("가져올 도구를 하나 이상 고르세요.".into());
    }
    let r = SIO::apply(b, Some(&tools), &mode, true, None)?;
    let mut lines = vec![
        format!("적용했습니다 — {}", r.tools.iter().map(|t| SIO::tool_label(t)).collect::<Vec<_>>().join(", ")),
        format!("설정 섹션 {}개 · 파일 {}개 ({})", r.sections.len(), r.files.len(), if r.mode == "replace" { "교체" } else { "병합" }),
    ];
    if let Some(bk) = &r.backup {
        lines.push(format!("적용 전 백업: {}", paths::win_path(bk)));
    }
    lines.push(String::new());
    lines.push("새 설정은 다시 시작해야 화면에 반영됩니다.".into());
    lines.push("다시 시작하기 전에 바꾼 화면 값은 종료 때 저장되지 않습니다.".into());
    Ok(json!({"result": r, "text": lines.join("\n")}))
}

// ════════════════════════════════════════════════════════════════════════
//  다시 시작
// ════════════════════════════════════════════════════════════════════════

/// 새 프로세스를 띄우고 이 프로세스는 **저장 없이** 끝낸다(원본 `restart(save=False)` — 가져온 설정·옮긴 위치를 옛 화면 값이 덮지 않게).
/// 새 프로세스는 이 프로세스가 끝날 때까지 기다렸다가 시작한다(`RS::ENV_WAIT_PID`). 띄우지 못하면 오류 글(이 프로세스는 그대로).
#[tauri::command]
pub fn conf_restart() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("실행 파일 경로를 알 수 없습니다: {e}"))?;
    let mut cmd = std::process::Command::new(&exe);
    cmd.args(std::env::args().skip(1)).env(RS::ENV_WAIT_PID, std::process::id().to_string());
    for k in RS::SMOKE_ENV {
        cmd.env_remove(k);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0000_0008 | 0x0000_0200); // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
    }
    cmd.spawn().map_err(|e| format!("새 창을 띄우지 못했습니다. 직접 다시 실행하세요.\n{e}"))?;
    D::shutdown(); // 정상 종료 표시 — 안 하면 다음 시작이 '비정상 종료'로 적는다
    std::process::exit(0);
}

// ════════════════════════════════════════════════════════════════════════
//  저장 위치(원본 LocationPage)
// ════════════════════════════════════════════════════════════════════════

/// 저장 위치 쪽 현재 값 — 시연판이면 안내만
#[tauri::command(async)]
pub fn conf_location_state() -> Value {
    if paths::is_portable() {
        return json!({"portable": true, "root": paths::portable_root().map(|p| p.to_string_lossy().to_string()).unwrap_or_default()});
    }
    let cur = LOC::current_root().unwrap_or_default();
    let mut notes: Vec<String> = vec![if LOC::is_default(&cur) { "기본 자리(%APPDATA%\\ErgoHub)".into() } else { "지정한 위치".into() }];
    if LOC::is_network_path(&cur.to_string_lossy()) {
        notes.push("네트워크 폴더".into());
    }
    let w = paths::location_warning();
    if !w.is_empty() {
        notes.push(w);
    }
    let restart = LOC::restart_needed();
    if restart {
        notes.push(format!("다시 시작하면 쓸 위치: {}", paths::win_path(&LOC::pending_root())));
    }
    // forced: 환경변수 `ERGOHUB_USER_DIR` 가 자리를 정한 실행(ErgoDesigner 한 볼트·시험) — location.json 을 바꿔도 적용되지 않는다. 화면(탭 안)은 이 쪽을 감춘다(R0746 가2)
    json!({"portable": false, "root": cur.to_string_lossy(), "note": notes.join(" · "), "restart": restart,
           "default": paths::default_root().to_string_lossy(), "forced": paths::env_user_dir().is_some()})
}

/// 새 위치 후보를 살펴 확인 단계가 그릴 값을 돌려준다(원본 `choose`)
#[tauri::command(async)]
pub fn conf_location_plan(path: String) -> Result<Value, String> {
    if paths::is_portable() {
        return Err("시연판은 저장 위치를 바꾸지 않습니다.".into());
    }
    let p = LOC::plan(&path).map_err(|e| e.to_string())?;
    let same_now = p.same && !LOC::restart_needed();
    Ok(json!({"plan": p, "same_now": same_now}))
}

/// 복사하지 않고 위치만 바꾼다(다시 시작하면 적용 — 원본 `use`). 화면이 종료 훅(저장)을 먼저 돌린다.
#[tauri::command(async)]
pub fn conf_location_use(path: String) -> Result<String, String> {
    if paths::is_portable() {
        return Err("시연판은 저장 위치를 바꾸지 않습니다.".into());
    }
    LOC::set_location(Some(Path::new(&path))).map_err(|e| format!("위치를 바꾸지 못했습니다: {e}"))?;
    Ok("저장 위치를 바꿨습니다 — 다시 시작하면 새 위치의 데이터를 씁니다.".into())
}

/// 지금 데이터를 새 위치로 복사·검증하고 위치를 바꾼다(원본 `move`) — 진행은 `conf:progress` 이벤트
#[tauri::command(async)]
pub fn conf_location_move(app: AppHandle, path: String) -> Result<Value, String> {
    if paths::is_portable() {
        return Err("시연판은 저장 위치를 바꾸지 않습니다.".into());
    }
    let src = LOC::current_root().map_err(|e| e.to_string())?;
    let dst = PathBuf::from(&path);
    let prog = |i: usize, n: usize| {
        let _ = app.emit("conf:progress", json!({"frac": i as f64 / n.max(1) as f64, "text": format!("복사 {i}/{n}")}));
    };
    let r = match LOC::copy_data(&src, &dst, Some(&prog)) {
        Ok(r) => r,
        Err(LOC::LocationError::TargetHasData(m)) => return Ok(json!({"ok": false, "kind": "has_data", "text": format!("{m}\n'새 위치의 데이터 쓰기' 로 그 데이터를 쓸 수 있습니다.")})),
        Err(e) => return Ok(json!({"ok": false, "kind": "error", "text": format!("옮기지 못했습니다(위치는 그대로): {e}")})),
    };
    LOC::set_location(Some(&dst)).map_err(|e| format!("복사했지만 위치를 저장하지 못했습니다: {e}"))?;
    let note = if r.note.is_empty() { String::new() } else { format!("\n{}", r.note) };
    Ok(json!({"ok": true, "text": format!("옮겼습니다 — 파일 {}개 · {}바이트(실측, 크기 검증함). 지금 자리의 파일은 그대로 남아 있습니다.\n다시 시작하면 새 위치를 씁니다.{note}", r.files, r.bytes)}))
}

// ════════════════════════════════════════════════════════════════════════
//  창·알림·색상 라벨 띠·시계(원본 WindowPage·ClockPage) — 값 규칙은 core `settings_io::pages`
// ════════════════════════════════════════════════════════════════════════

fn ui_section() -> Value {
    settings::get_section(&appinfo::drawbom().ui_section, None)
}

/// [창·알림] 쪽 값 — 트레이 두 키 + 색상 라벨 띠 굵기
#[tauri::command(async)]
pub fn conf_window_state() -> Value {
    let ui = ui_section();
    json!({"window": PG::window_state(&ui), "label": PG::label_state(&ui)})
}

/// 트레이 키 하나 저장(`tray_icon` 은 다시 시작하면 적용, `tray_close` 는 바로)
#[tauri::command(async)]
pub fn conf_window_set(state: State<AppState>, key: String, value: Value) -> Result<Value, String> {
    let (k, v) = PG::window_value(&key, &value)?;
    save_ui(&state, &[(k, v)])?;
    Ok(PG::window_state(&ui_section()))
}

/// 색상 라벨 띠 굵기 저장 — `size`: small|normal|large, `px`: 0 = 단계 크기, 1~16 = 직접
#[tauri::command(async)]
pub fn conf_label_set(state: State<AppState>, size: String, px: Option<i64>) -> Result<Value, String> {
    save_ui(&state, &PG::label_values(&size, px))?;
    Ok(PG::label_state(&ui_section()))
}

/// [시계] 쪽 값 — 색·모양·보기 목록
#[tauri::command(async)]
pub fn conf_clock_state() -> Value {
    PG::clock_state()
}

/// 시계 색 저장(바꾼 키만 — 최신 저장값 위에)
#[tauri::command(async)]
pub fn conf_clock_theme_set(values: Value) -> Result<Value, String> {
    PG::clock_theme_set(&values)
}

/// 시계 모양 저장(목록에 있는 키만)
#[tauri::command(async)]
pub fn conf_clock_style_set(values: Value) -> Result<Value, String> {
    PG::clock_style_set(&values)
}

/// 바탕화면 시계 위젯 크기 저장(1.0 = 100%) — 범위·단위는 W8 규칙. 저장한 배율
#[tauri::command(async)]
pub fn conf_clock_desk_scale_set(scale: Value) -> Result<f64, String> {
    PG::clock_desk_scale_set(&scale)
}

pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        update_state,
        update_drop,
        update_stage,
        update_cancel,
        update_handover,
        update_rollback_ask,
        update_rollback_handover,
        update_check,
        update_skip,
        update_fetch,
        update_changelog,
        update_folder_set,
        update_startup,
        update_folder_of,
        update_save_fail_text,
        conf_changelog,
        conf_diag_heartbeat,
        conf_diag_report,
        feedback_state,
        feedback_send,
        feedback_startup,
        feedback_hint_done,
        conf_migration,
        conf_split_failed,
        conf_start_empty,
        conf_tools,
        conf_export_name,
        conf_export,
        conf_backups_dir,
        conf_is_settings_zip,
        conf_import_open,
        conf_import_preview,
        conf_import_apply,
        conf_restart,
        conf_location_state,
        conf_location_plan,
        conf_location_use,
        conf_location_move,
        conf_window_state,
        conf_window_set,
        conf_label_set,
        conf_clock_state,
        conf_clock_theme_set,
        conf_clock_style_set,
        conf_clock_desk_scale_set
    ]
}
