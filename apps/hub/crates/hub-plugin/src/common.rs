//! 도구가 함께 쓰는 **공통 명령** — 설정 섹션·색상 라벨·열기·파일 고르기·클립보드·상태줄 알림. 도구 여섯이 각자 만들지 않게 틀이 한 벌만 둔다.
//! 이름·인자·돌려주는 꼴은 docs/설계도.md 5절 표, 화면 쪽 함수는 `web/js/api.js`. 도구는 이 파일을 고치지 않는다(빠진 것은 오디세이에 알린다).
//! 규칙은 `drawbom-core`(settings·labeltags·paths·dialogs·explorer)에 있고 여기는 창 쪽 일(대화 상자·클립보드·스레드)만 한다.

use std::sync::atomic::{AtomicBool, Ordering};

use drawbom_core::dialogs;
use drawbom_core::explorer::{Opener, SystemOpener};
use drawbom_core::{labeltags, paths, settings};
use serde::Deserialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter};
#[cfg(desktop)]
use tauri::Manager;
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::DialogExt;

use crate::cmd::AppState;
use serde_json::json;
use tauri::State;

/// 틀이 소유한 설정 섹션 — 도구가 저장 명령으로 쓰지 못한다(틀의 메모리 사본과 어긋난다). 읽기는 된다.
const FRAME_SECTIONS: [&str; 2] = ["ui", "ui_filer"];

fn base_name(section: &str) -> &str {
    section.split('#').next().unwrap_or(section)
}

fn section_ok(section: &str) -> Result<(), String> {
    if section.trim().is_empty() {
        return Err("섹션 이름이 비었습니다".to_string());
    }
    Ok(())
}

fn writable(section: &str, values: &Value) -> Result<(), String> {
    section_ok(section)?;
    if FRAME_SECTIONS.contains(&base_name(section)) {
        return Err(format!("`{section}` 섹션은 틀이 관리합니다 — 화면 설정은 ui_set·ui_mem_set 을 쓰세요"));
    }
    if !values.is_object() {
        return Err("저장할 값은 객체여야 합니다".to_string());
    }
    Ok(())
}

// ---- 설정

/// 섹션 하나(기본값이 채워진 사본). `todo#2` 꼴이면 그 도구 기본값 위에 얹는다. 객체가 아닌 섹션은 `{}`.
#[tauri::command(async)]
pub fn settings_get(section: String) -> Result<Value, String> {
    section_ok(&section)?;
    Ok(settings::get_instance_section(&section, None))
}

/// 섹션에 값을 **얹어**(안쪽 객체까지 합침 — 원본 `update_section`) 저장하고 저장된 섹션을 돌려준다. 잠금 안에서 최신 파일을 다시 읽는다.
#[tauri::command(async)]
pub fn settings_save(section: String, values: Value) -> Result<Value, String> {
    writable(&section, &values)?;
    let data = settings::update_section(&section, &values, None).map_err(|e| e.to_string())?;
    Ok(data.get(&section).cloned().unwrap_or(Value::Null))
}

/// 섹션의 넘긴 키들을 **통째로 바꿔** 저장한다(안쪽 객체를 합치지 않음 — 원본 `replace_in_section`: 지운 키가 남으면 안 되는 값).
#[tauri::command(async)]
pub fn settings_replace(section: String, values: Value) -> Result<Value, String> {
    writable(&section, &values)?;
    let data = settings::replace_in_section(&section, &values, None).map_err(|e| e.to_string())?;
    Ok(data.get(&section).cloned().unwrap_or(Value::Null))
}

// ---- 색상 라벨

/// 색상 라벨 고르기 목록 — `{scope, choices:[{key,hex,text,group,tip}]}`. `scope` 는 tabs·shortcuts·todo(그 도구의 로컬 태그를 먼저), 없으면 글로벌만.
#[tauri::command(async)]
pub fn labels_get(scope: Option<String>) -> Value {
    let scope = scope.filter(|s| labeltags::SCOPES.contains(&s.as_str()));
    labeltags::view(scope.as_deref(), &labeltags::load())
}

// ---- 태그 관리(원본 ui/tags_ui.py `TagPage` — 규칙·저장은 `drawbom_core::labeltags`, 화면은 web/js/tags.js)

/// 태그 관리 화면이 한 번에 받는 것 — `{global, local:{tabs,shortcuts,todo}, scopes, builtin, limits}`(각 항목 `{key,name,desc,hex}`).
#[tauri::command(async)]
pub fn labels_tags_get() -> Value {
    labeltags::manage_view(&labeltags::load())
}

/// 태그 전체를 저장한다(원본 `LT.save` — 잠금 안에서 최신 설정에, 다른 섹션은 그대로). 정리된 결과(`labels_tags_get` 와 같은 모양)를 돌려준다.
#[tauri::command(async)]
pub fn labels_tags_save(tags: Value) -> Result<Value, String> {
    let saved = labeltags::save(&labeltags::Tags::from_value(&tags)).map_err(|e| e.to_string())?;
    Ok(labeltags::manage_view(&saved))
}

/// 그 색 키를 쓰는 곳 수 — `{todo, shortcuts, tabs, total}`(원본 `LT.usage`)
#[tauri::command(async)]
pub fn labels_usage(key: String) -> Value {
    labeltags::usage(&key).to_value()
}

/// 그 색 키를 쓰는 곳을 모두 라벨 없음으로(원본 `LT.clear_usage` + 열린 탭 색 정리) → `{usage, view}`. `view` 는 탭 색이 바뀐 작업 공간 모양(화면이 그대로 받아 그린다).
/// 탭 색은 설정 파일뿐 아니라 틀이 들고 있는 작업 공간 사본에도 반영해야 다음 저장이 되돌려 놓지 않는다.
#[tauri::command(async)]
pub fn labels_clear_usage(state: State<AppState>, key: String) -> Result<Value, String> {
    let usage = labeltags::clear_usage(&key)?;
    let view = state.reload_workspace()?;
    Ok(json!({"usage": usage.to_value(), "view": view}))
}

// ---- 열기

/// 파일·폴더를 연결 프로그램(탐색기)으로 연다 — 원본 `widgets.open_path`(`os.startfile`). 슬래시는 역슬래시로 고친다. 실패하면 오류 글.
#[tauri::command(async)]
pub fn shell_open(path: String) -> Result<(), String> {
    let p = paths::win_path(path.trim());
    if p.is_empty() {
        return Err("열 경로가 비었습니다".to_string());
    }
    SystemOpener.startfile(&p).map_err(|e| format!("{p}\n{e}"))
}

// ---- 파일·폴더 고르기

/// 대화 상자는 한 번에 하나 — 떠 있으면 거절한다(원본 `_ask_async` 의 잠금)
static DIALOG_OPEN: AtomicBool = AtomicBool::new(false);
struct DialogGuard;
impl DialogGuard {
    fn take() -> Result<DialogGuard, String> {
        DIALOG_OPEN.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).map(|_| DialogGuard).map_err(|_| "이미 열려 있는 대화 상자가 있습니다".to_string())
    }
}
impl Drop for DialogGuard {
    fn drop(&mut self) {
        DIALOG_OPEN.store(false, Ordering::SeqCst);
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct DialogOpts {
    pub title: Option<String>,
    /// `[["엑셀", "*.xls;*.xlsx"], ["모든 파일", "*.*"]]` — 원본 filters 모양
    pub filters: Vec<(String, String)>,
    /// 처음 위치 — 폴더, 또는 파일 경로(그 파일 이름이 이름 칸에 들어간다). 없는 곳이면 있는 가장 가까운 조상
    pub initial: Option<String>,
    /// 저장 대화 상자의 기본 이름
    pub default_name: Option<String>,
    /// 저장 대화 상자: 확장자를 안 적었을 때 붙일 확장자(점 있든 없든)
    pub default_ext: Option<String>,
}

fn build_dialog(app: &AppHandle, o: &DialogOpts, folder: bool, save: bool) -> tauri_plugin_dialog::FileDialogBuilder<tauri::Wry> {
    let mut b = app.dialog().file();
    #[cfg(desktop)]
    if let Some(w) = app.get_webview_window("main") {
        b = b.set_parent(&w);
    }
    if let Some(t) = o.title.as_deref().filter(|t| !t.is_empty()) {
        b = b.set_title(t);
    }
    if !folder {
        for (name, exts) in dialogs::parse_filters(&o.filters) {
            let refs: Vec<&str> = exts.iter().map(String::as_str).collect();
            b = b.add_filter(name, &refs);
        }
    }
    let (dir, name) = o.initial.as_deref().map(dialogs::split_initial).unwrap_or((None, None));
    if let Some(d) = dir {
        b = b.set_directory(d);
    }
    let name = o.default_name.clone().filter(|n| !n.is_empty()).or(if folder { None } else { name });
    if let (Some(n), false) = (name, folder) {
        if save || o.default_name.is_none() {
            b = b.set_file_name(n);
        }
    }
    b
}

fn path_of(p: tauri_plugin_dialog::FilePath) -> Result<String, String> {
    // 안드로이드의 파일 고르기는 경로가 아니라 `content://` 주소를 준다 — 도구는 경로로 읽으므로(`std::fs`) 쓸 수 없다(설계도 안드로이드 절)
    #[cfg(mobile)]
    if let tauri_plugin_dialog::FilePath::Url(u) = &p {
        return Err(format!("안드로이드가 파일 경로 대신 {}:// 주소를 줬습니다 — 아직 읽을 수 없습니다", u.scheme()));
    }
    p.into_path().map(|p| p.to_string_lossy().into_owned()).map_err(|e| e.to_string())
}

/// 파일 하나 고르기 → 경로 또는 null(취소). 대화 상자가 닫힐 때까지 기다린다.
#[tauri::command(async)]
pub fn dialog_open_file(app: AppHandle, opts: Option<DialogOpts>) -> Result<Option<String>, String> {
    let _g = DialogGuard::take()?;
    build_dialog(&app, &opts.unwrap_or_default(), false, false).blocking_pick_file().map(path_of).transpose()
}

/// 저장할 파일 이름 고르기 → 경로 또는 null(취소). 덮어쓰기 확인은 대화 상자가 한다.
#[tauri::command(async)]
pub fn dialog_save_file(app: AppHandle, opts: Option<DialogOpts>) -> Result<Option<String>, String> {
    let _g = DialogGuard::take()?;
    let o = opts.unwrap_or_default();
    let Some(p) = build_dialog(&app, &o, false, true).blocking_save_file() else { return Ok(None) };
    let p = p.into_path().map_err(|e| e.to_string())?;
    Ok(Some(dialogs::with_default_ext(&p, o.default_ext.as_deref().unwrap_or("")).to_string_lossy().into_owned()))
}

/// 폴더 하나 고르기 → 경로 또는 null(취소)
#[tauri::command(async)]
pub fn dialog_folder(app: AppHandle, opts: Option<DialogOpts>) -> Result<Option<String>, String> {
    let _g = DialogGuard::take()?;
    // 안드로이드의 대화 상자 플러그인에는 폴더 고르기가 없다(`pick_folder` 는 데스크톱 전용, tauri-plugin-dialog 2.8.3)
    #[cfg(mobile)]
    {
        let _ = (&app, opts);
        return Err("안드로이드에서는 폴더를 고를 수 없습니다".to_string());
    }
    #[cfg(desktop)]
    build_dialog(&app, &opts.unwrap_or_default(), true, false).blocking_pick_folder().map(path_of).transpose()
}

// ---- 클립보드

/// 클립보드에 글을 쓴다(원본 `set_clipboard_text`)
#[tauri::command(async)]
pub fn clipboard_write(app: AppHandle, text: String) -> Result<(), String> {
    app.clipboard().write_text(text).map_err(|e| e.to_string())
}

// ---- 상태줄 알림(앱 쪽 일꾼 스레드에서 화면 상태줄로)

/// 일꾼 스레드가 상태줄에 알린다 — 화면(`app.js`)이 `status` 이벤트를 받아 `say()` 로 보인다. `level`: "" | ok | warn | error.
/// 탭 단위 상태(보이는 탭만 상태줄을 바꾸는 규칙)가 필요하면 화면 쪽 `ctx.say` 를 쓴다 — 이것은 앱 전체 알림이다.
pub fn say(app: &AppHandle, text: &str, level: &str) {
    let _ = app.emit("status", serde_json::json!({"text": text, "level": level}));
}
