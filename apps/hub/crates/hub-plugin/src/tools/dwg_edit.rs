//! 도면 수정(W6) 의 화면 명령(`dwg_edit_*`) — 규칙은 `drawbom_core::tools::dwg_edit`, 화면은 `web/js/tools/dwg_edit.js`.
//! 미리 보기·실행은 오래 걸리므로 `#[tauri::command(async)]` 이고, 진행은 `dwg_edit:progress` 이벤트(`{tab, frac, text}`)로 알린다.
//! [중지] 는 탭 id 별 표식을 세워 하던 도면까지 끝내고 멈추게 한다(원본 `handle.cancel()`). 실행은 AutoCAD 콘솔이 있는 PC 에서만 된다.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use drawbom_core::tools::dwg_edit::view as V;
use drawbom_core::tools::dwg_edit::{check_folders, console_path, load_rules, preview, run, DwgError, Job, KindSel, RunOptions, SystemEnv};
use serde_json::{json, Map, Value};
use tauri::{AppHandle, Emitter};
use tauri_plugin_clipboard_manager::ClipboardExt;

/// 탭 id → 중지 표식(도는 작업이 있는 동안만 든다)
static STOPS: Mutex<Option<HashMap<String, Arc<AtomicBool>>>> = Mutex::new(None);

fn stop_flag(tab: &str) -> Arc<AtomicBool> {
    let mut g = STOPS.lock().unwrap_or_else(|e| e.into_inner());
    let flag = Arc::new(AtomicBool::new(false));
    g.get_or_insert_with(HashMap::new).insert(tab.to_string(), flag.clone());
    flag
}

fn drop_flag(tab: &str) {
    if let Some(m) = STOPS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        m.remove(tab);
    }
}

/// 진행을 화면에 알리고 중지 표식을 본다(원본 `ui.tasks.Job`).
struct TauriJob {
    app: AppHandle,
    tab: String,
    stop: Arc<AtomicBool>,
}

impl Job for TauriJob {
    fn progress(&self, frac: f64, text: &str) {
        let _ = self.app.emit("dwg_edit:progress", json!({"tab": self.tab, "frac": frac, "text": text}));
    }
    fn log(&self, _msg: &str) {}
    fn cancelled(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }
}

fn kind_of(name: &str) -> Result<KindSel, String> {
    KindSel::from_name(name).ok_or_else(|| format!("모르는 작업입니다: {name}"))
}

/// 고른 작업이 규칙을 쓰면 규칙 파일 내용, 아니면 `None`. 규칙 파일을 못 읽으면 오류 글(상태 줄에 쓴다).
fn rules_for(kind: KindSel) -> Result<Option<Value>, String> {
    if kind.section().is_empty() {
        return Ok(None);
    }
    let rules = load_rules(None).map_err(|e| e.to_string())?;
    serde_json::to_value(rules).map(Some).map_err(|e| e.to_string())
}

/// 화면 정의 — 작업 목록·규칙 창 열·안내문·도움말
#[tauri::command(async)]
pub fn dwg_edit_meta() -> Value {
    let rules: Map<String, Value> = [drawbom_core::tools::dwg_edit::rules::LAYER, drawbom_core::tools::dwg_edit::rules::TEXT]
        .iter()
        .map(|s| ((*s).to_string(), json!({"columns": V::columns(s), "info": V::info(s)})))
        .collect();
    json!({
        "kinds": KindSel::ALL.iter().map(|k| json!({"name": k.name(), "section": k.section()})).collect::<Vec<_>>(),
        "rules": rules,
        "paste_info": V::PASTE_INFO,
        "modes": drawbom_core::tools::dwg_edit::rules::MODES,
        "help": V::HELP,
        "help_title": V::HELP_TITLE,
        "bad": V::BAD,
    })
}

/// 미리 보기 — 도면을 고치지 않고 도면마다 판정만. AutoCAD 가 없어도 된다 → `{rows}` · 중지하면 `{cancelled:true}`
#[tauri::command(async)]
pub fn dwg_edit_preview(app: AppHandle, tab: String, src: String, kind: String) -> Result<Value, String> {
    let kind = kind_of(&kind)?;
    let rules = rules_for(kind)?;
    let stop = stop_flag(&tab);
    let job = TauriJob { app, tab: tab.clone(), stop };
    let got = preview(&SystemEnv, &job, Path::new(&src), kind, rules.as_ref());
    drop_flag(&tab);
    match got {
        Ok(rows) => Ok(json!({"rows": V::preview_rows(&rows)})),
        Err(DwgError::Cancelled) => Ok(json!({"cancelled": true})),
        Err(e) => Err(e.to_string()),
    }
}

/// 실행 — 폴더·AutoCAD·규칙을 먼저 본 뒤 도면마다 고친다 → `{rows, result, status:{text, level}}` · 중지하면 하던 도면까지 끝낸 결과
#[tauri::command(async)]
pub fn dwg_edit_run(app: AppHandle, tab: String, src: String, out: String, kind: String) -> Result<Value, String> {
    let kind = kind_of(&kind)?;
    check_folders(Path::new(&src), Path::new(&out)).map_err(|e| e.to_string())?;
    let Some(console) = console_path(None) else { return Err(V::NO_ACAD.to_string()) };
    let rules = rules_for(kind)?;
    let stop = stop_flag(&tab);
    let job = TauriJob { app, tab: tab.clone(), stop };
    let opts = RunOptions { console: Some(console.to_string_lossy().into_owned()), ..RunOptions::default() };
    let got = run(&SystemEnv, &job, Path::new(&src), Path::new(&out), kind, rules.as_ref(), &opts);
    drop_flag(&tab);
    let result = got.map_err(|e| e.to_string())?.to_json();
    let (text, level) = V::run_status(&result);
    Ok(json!({"rows": V::run_rows(&result), "status": {"text": text, "level": level}, "result": result}))
}

/// 폴더 줄에 끌어놓은 경로 — 딱 하나이고 폴더일 때만 그 경로(원본 `PathRow.accept_drop`: 여럿·파일이면 받지 않는다)
#[tauri::command(async)]
pub fn dwg_edit_drop_folder(paths: Vec<String>) -> Option<String> {
    match paths.as_slice() {
        [p] if Path::new(p).is_dir() => Some(p.clone()),
        _ => None,
    }
}

/// [중지] — 하던 도면까지 끝내고 멈춘다
#[tauri::command(async)]
pub fn dwg_edit_stop(tab: String) {
    if let Some(f) = STOPS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&tab)) {
        f.store(true, Ordering::SeqCst);
    }
}

/// 표·요약 — 거르기 항목은 미리 보기/실행에 따라 다르고, 없는 항목이면 전체로 돌린다
#[tauri::command(async)]
pub fn dwg_edit_view(rows: Vec<Map<String, Value>>, preview: bool, filter: String, result: Option<Value>, folder: String) -> Value {
    let items = V::filter_items(preview);
    let filter = if items.contains(&filter.as_str()) { filter } else { "전체".to_string() };
    let where_ = if folder.is_empty() { String::new() } else { V::where_text(if preview { "도면 폴더" } else { "결과 폴더" }, &folder) };
    let shown: Vec<Value> = V::filter_rows(&rows, &filter)
        .into_iter()
        .map(|i| {
            let bad = V::BAD.contains(&rows[i].get("결과").and_then(Value::as_str).unwrap_or(""));
            json!({"i": i, "values": V::row_values(&rows[i]), "bad": bad})
        })
        .collect();
    json!({"items": items, "filter": filter, "rows": shown, "summary": V::summary_line(&rows, preview, result.as_ref(), &where_)})
}

/// 규칙 편집 창이 보일 표 줄 — 규칙 파일을 못 읽으면 오류 글(창을 열지 않는다: 다른 작업의 규칙을 덮어쓰지 않게)
#[tauri::command(async)]
pub fn dwg_edit_rules_load(kind: String) -> Result<Vec<Vec<String>>, String> {
    let sel = kind_of(&kind)?;
    let rules = load_rules(None).map_err(|e| e.to_string())?;
    Ok(V::rules_to_rows(sel.section(), &rules))
}

/// 클립보드(엑셀 탭 구분)를 표 줄로 — 글이 없거나 읽을 줄이 없으면 빈 목록
#[tauri::command(async)]
pub fn dwg_edit_rules_paste(app: AppHandle, section: String) -> Result<Vec<Vec<String>>, String> {
    let text = app.clipboard().read_text().unwrap_or_default();
    V::paste_rows(&text, &section)
}

/// 규칙 저장 → `{ok, count, error, rows}` — `rows` 는 빈 줄을 뺀 표 줄(검사 글의 줄 번호가 표와 맞게). 저장 직전 파일을 다시 읽어 그 구역만 바꾼다.
#[tauri::command(async)]
pub fn dwg_edit_rules_save(section: String, rows: Vec<Vec<String>>) -> Value {
    let kept: Vec<Vec<String>> = rows.into_iter().filter(|r| !V::blank_row(&section, r)).collect();
    match V::save_section(&section, &kept, None) {
        Ok(n) => json!({"ok": true, "count": n, "error": "", "rows": kept}),
        Err(e) => json!({"ok": false, "count": 0, "error": e, "rows": kept}),
    }
}

pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        dwg_edit_meta,
        dwg_edit_preview,
        dwg_edit_run,
        dwg_edit_stop,
        dwg_edit_drop_folder,
        dwg_edit_view,
        dwg_edit_rules_load,
        dwg_edit_rules_paste,
        dwg_edit_rules_save
    ]
}
