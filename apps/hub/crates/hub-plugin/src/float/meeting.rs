//! 바탕화면 회의 창(원본 ui/meeting_desk.py — `--meeting <id>` 프로세스) — 회의 한 건의 주요사항을 읽기 전용으로 바탕에 띄운다.
//! 규칙(`should_close`·`DeskState`·`restore_ids`·`grip_pos`)은 core `float::meet_desk`, 회의 글은 `schedule::desk_text`. 창이 바꾼 `desk` 하위 값(자리·크기·맨 위·내림)만 저장한다.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use drawbom_core::float::{desk, geom, meet_desk as MD};
use drawbom_core::tools::todo::schedule::{self as SC, ItemKind, ItemStore};
use drawbom_core::tools::todo::store::default_data_dir;
use drawbom_core::tools::todo::Obj;
use serde_json::{json, Value};
use tauri::{AppHandle, LogicalSize, Manager, WebviewWindow};

use super::{find_label, front_of, lock, open_window, FloatState, Spec, APP_NAME};

fn store() -> ItemStore {
    ItemStore::new(ItemKind::Meet, default_data_dir())
}

/// 단조 시계(초) — `DeskState` 의 저장 대기 시각용
fn mono() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

fn desk_i(m: &Obj, k: &str, d: i64) -> i64 {
    m.get("desk").and_then(|x| x.get(k)).and_then(Value::as_i64).unwrap_or(d)
}

fn key_of(app: &AppHandle, label: &str) -> Option<String> {
    lock(&app.state::<FloatState>().wins).get(label).map(|w| w.key.clone())
}

/// 회의 창을 띄운다(이미 있으면 앞으로) — 없는 회의·지운 회의·내려 둔(`desk.on` 거짓) 회의는 띄우지 않는다(원본 `should_close`)
pub fn open_meeting(app: &AppHandle, mid: &str) -> Result<(), String> {
    if front_of(app, "meeting", mid) {
        return Ok(());
    }
    super::require_owner()?; // 다른 프로세스(단독판)가 맡고 있으면 띄우지 않는다 — 회의의 desk 값은 그대로 두고 주인이 되면 그 값으로 뜬다
    let m = store().load(mid).ok_or_else(|| "없는 회의입니다".to_string())?;
    if MD::should_close(Some(&m)) {
        return Err("바탕화면에 띄울 회의가 아닙니다(지웠거나 내려 둔 회의)".to_string());
    }
    let (w, h) = (desk_i(&m, "w", 320), desk_i(&m, "h", 260));
    let ontop = m.get("desk").and_then(|d| d.get("ontop")) == Some(&Value::Bool(true));
    let mut saved = serde_json::Map::new();
    saved.insert("width".into(), json!(w));
    saved.insert("height".into(), json!(h));
    let label = open_window(
        app,
        Spec {
            kind: "meeting",
            key: mid,
            url: "float/meeting.html",
            title: &geom::window_title(&format!("회의 {mid}"), APP_NAME),
            size: (w as f64, h as f64),
            min: (SC::DESK_MIN.0 as f64, SC::DESK_MIN.1 as f64),
            resizable: true,
            saved,
            pos: Some((desk_i(&m, "x", 120), desk_i(&m, "y", 120))),
            ontop,
            skip_taskbar: false,
            payload: json!({"ontop": ontop}),
        },
    )?;
    if let Some(win) = app.get_webview_window(&label) {
        let _ = win.set_max_size(Some(LogicalSize::new(SC::DESK_MAX.0 as f64, SC::DESK_MAX.1 as f64)));
    }
    lock(&app.state::<FloatState>().meet).insert(label, MD::DeskState::new(m));
    Ok(())
}

/// 앱을 켤 때 — 바탕화면에 띄워 둔 회의 창을 다시 띄운다(원본 `restore_on_start`)
pub fn restore(app: &AppHandle) {
    let all = store().load_all().0;
    for id in MD::restore_ids(&all, &|id| find_label(app, "meeting", id).is_some()) {
        if let Err(e) = open_meeting(app, &id) {
            eprintln!("[ErgoHub] 회의 창을 띄우지 못했습니다({id}): {e}");
        }
    }
}

/// 회의 창을 띄운다 — 회의 페이지 [바탕화면에 띄우기](회의의 `desk.on` 은 화면이 먼저 저장한다)
#[tauri::command(async)]
pub fn float_meeting_open(app: AppHandle, id: String) -> Result<(), String> {
    open_meeting(&app, &id)
}

/// 창이 2초마다 부른다 — 회의가 지워지거나 내려졌으면 창을 닫고 `{close:true}`, 아니면 그릴 글·제목·맨 위 표시
#[tauri::command(async)]
pub fn float_meeting_poll(app: AppHandle, win: WebviewWindow) -> Value {
    let label = win.label().to_string();
    let Some(mid) = key_of(&app, &label) else { return json!({"close": true}) };
    let cur = store().load(&mid);
    let fs = app.state::<FloatState>();
    let mut g = lock(&fs.meet);
    let Some(ds) = g.get_mut(&label) else { return json!({"close": true}) };
    if MD::should_close(cur.as_ref()) {
        ds.save(&store(), mono(), desk::now()); // 닫기 전 바꾼 값(자리·크기)이 남았으면 저장 — 원본 finally
        drop(g);
        let _ = win.destroy();
        return json!({"close": true});
    }
    if let Some(c) = cur {
        if ds.keys().is_empty() && c != ds.m {
            ds.m = c; // 앱이 바꾼 것(글·맨 위)을 따라간다 — 저장 대기가 없을 때만
        }
    }
    json!({"close": false, "title": format!("회의 · {}", SC::meeting_title(&ds.m)), "text": SC::desk_text(&ds.m), "ontop": ds.m.get("desk").and_then(|d| d.get("ontop")) == Some(&Value::Bool(true))})
}

/// 맨 위에 고정 — 창에 걸고 `desk.ontop` 에 적는다
#[tauri::command(async)]
pub fn float_meeting_ontop(app: AppHandle, win: WebviewWindow, on: bool) -> Result<(), String> {
    let fs = app.state::<FloatState>();
    let ord = super::order_of(&fs, win.label());
    let _one = lock(&ord); // 적용과 저장을 한 덩이로 — 겹친 두 번이 서로 다른 순서로 끝나지 않게
    win.set_always_on_top(on).map_err(|e| e.to_string())?;
    if let Some(ds) = lock(&fs.meet).get_mut(win.label()) {
        ds.change(&[("ontop", json!(on))], 0.0, mono());
        ds.save(&store(), mono(), desk::now());
    }
    Ok(())
}

/// [×] = 바탕화면에서 내리기 — `desk.on=false` 가 저장돼야 닫는다(검증 A1). 못 저장하면 창을 남기고 `RETRY_SEC` 마다 다시 저장해 닫는다. 닫았으면 참
#[tauri::command(async)]
pub fn float_meeting_down(app: AppHandle, win: WebviewWindow) -> Result<bool, String> {
    let label = win.label().to_string();
    let fs = app.state::<FloatState>();
    let done = {
        let mut g = lock(&fs.meet);
        let Some(ds) = g.get_mut(&label) else { return Ok(true) };
        ds.change(&[("on", json!(false))], 0.0, mono());
        ds.save(&store(), mono(), desk::now()) && ds.keys().is_empty()
    };
    if done {
        let _ = win.destroy();
        return Ok(true);
    }
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs_f64(MD::RETRY_SEC));
        let fs = app.state::<FloatState>();
        let ready = match lock(&fs.meet).get_mut(&label) {
            Some(ds) => ds.close_ready(&store(), mono(), desk::now()),
            None => return, // 창이 이미 닫혔다
        };
        if ready {
            if let Some(w) = app.get_webview_window(&label) {
                let _ = w.destroy();
            }
            return;
        }
    });
    Err("저장하지 못해 아직 닫지 않았습니다 — 잠시 뒤 다시 저장합니다".to_string())
}

/// 창을 옮기거나 크기를 바꿨다(멈춘 뒤 한 번) — 달라진 `x`·`y`·`w`·`h` 만 적는다
pub fn save_geometry(app: &AppHandle, label: &str) {
    let Some(w) = app.get_webview_window(label) else { return };
    if w.is_minimized().unwrap_or(false) {
        return;
    }
    let (Ok(pos), Ok(size)) = (w.outer_position(), w.inner_size()) else { return };
    let sf = w.scale_factor().unwrap_or(1.0);
    let fs = app.state::<FloatState>();
    let mut g = lock(&fs.meet);
    let Some(ds) = g.get_mut(label) else { return };
    let want = [("x", pos.x as i64), ("y", pos.y as i64), ("w", (size.width as f64 / sf).round() as i64), ("h", (size.height as f64 / sf).round() as i64)];
    let changes: Vec<(&str, Value)> = want.iter().filter(|(k, v)| desk_i(&ds.m, k, i64::MIN) != *v).map(|(k, v)| (*k, json!(v))).collect();
    if changes.is_empty() {
        return;
    }
    ds.change(&changes, 0.0, mono());
    ds.save(&store(), mono(), desk::now());
}

/// 창이 닫혔다 — 저장 못 한 값이 남았으면 한 번 더 저장하고 기록을 지운다(원본 `finally: st.save()`)
pub fn on_destroyed(app: &AppHandle, label: &str) {
    let fs = app.state::<FloatState>();
    let mut g = lock(&fs.meet);
    if let Some(mut ds) = g.remove(label) {
        if !ds.keys().is_empty() {
            ds.save(&store(), mono(), desk::now());
        }
    }
}
