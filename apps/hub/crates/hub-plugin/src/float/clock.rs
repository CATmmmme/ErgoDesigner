//! 바탕화면 시계 창(원본 ui/desk_clock.py — `--clock` 프로세스) — 한 프로세스 안의 `float-clock-<n>` 창 하나.
//! 규칙(상태·메뉴·모양·글자·바늘)은 `drawbom_core::float::{desk,clockstyle}` 에 있고 여기는 창과 설정 저장을 잇는다. 알람은 이 창이 따로 울리지 않는다(앱 하나가 본다 — alarm.rs).

use drawbom_core::float::{clockstyle as CS, desk, geom};
use drawbom_core::tools::todo::store::Store;
use serde_json::{json, Value};
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, State, WebviewWindow};

use super::{find_label, front_of, lock, open_window, order_of, FloatState, Spec, APP_NAME};

const DEFAULT_SIZE: (f64, f64) = (220.0, 120.0);
const MIN_SIZE: (f64, f64) = (40.0, 30.0);

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    find_label(app, "clock", "").and_then(|l| app.get_webview_window(&l))
}

/// 시계 창을 띄운다(이미 있으면 앞으로). 자리는 `clock.desktop` 의 x·y — 모니터 밖이면 core 가 안으로 옮긴다
pub fn open_clock(app: &AppHandle) -> Result<(), String> {
    if front_of(app, "clock", "") {
        return Ok(());
    }
    super::require_owner()?; // 다른 프로세스(단독판)가 맡고 있으면 띄우지 않는다 — 설정은 저장돼 있고 주인이 되면 그 값으로 뜬다
    let st = desk::load_state(None);
    open_window(
        app,
        Spec {
            kind: "clock",
            key: "",
            url: "float/clock.html",
            title: &geom::window_title("시계", APP_NAME),
            size: DEFAULT_SIZE,
            min: MIN_SIZE,
            resizable: false,
            saved: Default::default(),
            pos: Some((st.x, st.y)),
            ontop: st.ontop,
            skip_taskbar: false,
            payload: json!({}),
        },
    )
    .map(|_| ())
}

/// 시계를 켜고(`on=true`) 끈다 — `clock.desktop.on` 을 저장하고 창을 띄우거나 닫는다. 저장된 상태를 돌려준다.
/// 할 일 탭 시계가 [위치] 로 바탕화면에 내보낼 때는 `mode`·`size` 도 같이 준다 — 원본 `TodoTab._desk_on`(todo.py:1147–1155): 켬 상태가 지금과 다를 때만 켤 때도 끌 때도 `{on, mode, size}` 를 저장하고 배율(scale)은 건드리지 않는다.
/// 잘못된 값은 `save_state` 끝의 `norm_state` 가 걸러 낸다
#[tauri::command(async)]
pub fn float_clock_set_on(app: AppHandle, on: bool, mode: Option<String>, size: Option<String>) -> Result<Value, String> {
    let cur = desk::load_state(None);
    let mut values = json!({"on": on});
    if cur.on != on {
        if let Some(m) = mode {
            values["mode"] = json!(m);
        }
        if let Some(s) = size {
            values["size"] = json!(s);
        }
    }
    let st = desk::save_state(&values, None).map_err(|e| format!("시계 설정을 저장하지 못했습니다 — {e}"))?;
    if on {
        open_clock(&app)?;
    } else if let Some(w) = window(&app) {
        let _ = w.destroy();
    }
    Ok(st.to_value())
}

/// 창이 1초마다 부른다 — 상태·모양과 그릴 값 전부(설정 창·다른 곳에서 바꾼 것도 이 값으로 따라온다)
#[tauri::command]
pub fn float_clock_tick() -> Value {
    desk::tick_value(&desk::load_state(None), &CS::load_style(None), desk::now())
}

/// 창이 바꾼 값(위젯 상태 키 중 일부)을 저장한다 — 바뀐 것만(`state_delta`)
#[tauri::command(async)] // 창을 만진다 — 일꾼 스레드에서(머리말 "창을 만지는 명령은 (async)")
pub fn float_clock_set(win: WebviewWindow, fs: State<FloatState>, values: Value) -> Result<Value, String> {
    let ord = order_of(&fs, win.label());
    let _one = lock(&ord); // 읽기→저장→적용을 한 덩이로 — 겹친 두 번이 저장과 적용을 서로 다른 순서로 끝내지 않게
    let cur = desk::load_state(None);
    let st = desk::save_state(&values, None).map_err(|e| format!("시계 설정을 저장하지 못했습니다 — {e}"))?;
    if st.ontop != cur.ontop {
        let _ = win.set_always_on_top(st.ontop);
    }
    Ok(st.to_value())
}

/// [−]·[+]·[100%] — 한 단계 크게(1)·작게(-1)·100%(0). 저장하고 새 상태를 돌려준다
#[tauri::command]
pub fn float_clock_scale(delta: i64) -> Result<Value, String> {
    let cur = desk::load_state(None);
    let scale = if delta == 0 { 1.0 } else { CS::scale_step(cur.scale, delta.signum()) };
    let st = desk::save_state(&json!({"scale": scale, "size": CS::size_name(scale)}), None).map_err(|e| e.to_string())?;
    Ok(st.to_value())
}

/// 우클릭 메뉴 한 줄의 ID 앞머리 — 앱의 메뉴 이벤트에서 시계 것만 가려낸다
const MENU_PREFIX: &str = "clk:";

fn native_items(app: &AppHandle, items: &[desk::MenuItem]) -> tauri::Result<Vec<Box<dyn IsMenuItem<tauri::Wry>>>> {
    let mut out: Vec<Box<dyn IsMenuItem<tauri::Wry>>> = vec![];
    for it in items {
        match it {
            desk::MenuItem::Sep => out.push(Box::new(PredefinedMenuItem::separator(app)?)),
            desk::MenuItem::Item { id, text, checked } => out.push(Box::new(CheckMenuItem::with_id(app, format!("{MENU_PREFIX}{id}"), text, true, *checked, None::<&str>)?)),
            desk::MenuItem::Sub { text, items } => {
                let kids = native_items(app, items)?;
                let refs: Vec<&dyn IsMenuItem<tauri::Wry>> = kids.iter().map(|k| k.as_ref()).collect();
                out.push(Box::new(Submenu::with_items(app, text, true, &refs)?));
            }
        }
    }
    Ok(out)
}

/// 우클릭 — core `menu_items` 그대로 윈도 기본 메뉴로 띄운다(원본 `native_menu`). 고른 번호는 앱의 메뉴 이벤트(`on_menu`)로 온다
#[tauri::command(async)]
pub fn float_clock_popup(app: AppHandle, win: WebviewWindow) -> Result<(), String> {
    let items = desk::menu_items(&desk::load_state(None), &CS::load_style(None));
    let kids = native_items(&app, &items).map_err(|e| e.to_string())?;
    let refs: Vec<&dyn IsMenuItem<tauri::Wry>> = kids.iter().map(|k| k.as_ref()).collect();
    let menu = Menu::with_items(&app, &refs).map_err(|e| e.to_string())?;
    win.popup_menu(&menu).map_err(|e| e.to_string())
}

/// 앱 전체 메뉴 이벤트 — `clk:<번호>` 만 받는다(트레이 메뉴 등은 다른 머리말)
pub fn on_menu(app: &AppHandle, id: &str) {
    let Some(choice) = id.strip_prefix(MENU_PREFIX).and_then(|n| n.parse::<i64>().ok()) else { return };
    if let Err(e) = choose(app, choice) {
        eprintln!("[ErgoHub] 시계 메뉴를 적용하지 못했습니다: {e}");
        crate::common::say(app, &e, "error");
    }
}

/// 메뉴에서 번호를 골랐다 — core `apply_menu` 결과대로 저장·적용한다(원본 desk_clock.py main 의 메뉴 처리)
fn choose(app: &AppHandle, choice: i64) -> Result<(), String> {
    let Some(win) = window(app) else { return Ok(()) };
    let cur = desk::load_state(None);
    let ap = desk::apply_menu(&cur, choice);
    let mut new = ap.state;
    if new.locked && !cur.locked {
        let p = win.outer_position().ok().map(|p| (p.x as i64, p.y as i64));
        new = desk::lock_position(&new, p); // 고정을 켤 때 지금 자리도 기억 — 원본 `lock_position`
    }
    if let Some(key) = ap.show {
        CS::save_style(&CS::toggle(&CS::load_style(None), key).to_value(), None).map_err(|e| format!("시계 모양을 저장하지 못했습니다 — {e}"))?;
    }
    let delta = desk::state_delta(&new, &cur);
    let saved = if delta.as_object().is_some_and(|o| !o.is_empty()) { desk::save_state(&delta, None).map_err(|e| format!("시계 설정을 저장하지 못했습니다 — {e}"))? } else { new.clone() };
    if saved.ontop != cur.ontop {
        let _ = win.set_always_on_top(saved.ontop);
    }
    if let Some(pos) = ap.move_to {
        // 위치 메뉴(원본 `move_clock` → 런처 `clock_pos_request`) — 위젯은 닫히고(`apply_menu` 가 `on=false`), 본 창의 할 일 탭 시계가 그 자리로 옮긴다
        super::push_action(app, json!({"action": "clock_pos", "pos": pos}));
        super::show_hub(app);
    }
    if let Some(a) = ap.action {
        super::push_action(app, json!({"action": a, "page": "clock"}));
        super::show_hub(app);
    }
    if saved.on {
        let _ = app.emit("float:clock", json!({}));
    } else {
        let _ = win.destroy();
    }
    Ok(())
}

/// 다음 알람·할 일 한 줄(모양 `show_next` 가 켜졌을 때) — 원본 `DeskHost.clock_next`
#[tauri::command(async)]
pub fn float_clock_next() -> String {
    let store = Store::open();
    let Ok((board, _)) = store.load_board(false) else { return String::new() };
    let (tasks, _) = store.load_tasks(Some(&board));
    CS::next_line(&tasks, &board, desk::now())
}

/// 창 크기를 시계 내용에 맞춘다(논리 px) — 원본 `set_viewport_width/height`
#[tauri::command(async)] // 창을 만진다 — 일꾼 스레드에서(머리말 "창을 만지는 명령은 (async)")
pub fn float_clock_fit(win: WebviewWindow, fs: State<FloatState>, seq: u64, width: f64, height: f64) {
    let ord = order_of(&fs, win.label());
    let mut o = lock(&ord);
    if !o.newer(seq) {
        return; // 더 늦게 부른 맞춤이 이미 적용됐다 — 겹쳐 돌다 늦게 끝난 옛 크기로 되돌리지 않는다
    }
    let (w, h) = (width.ceil().max(MIN_SIZE.0), height.ceil().max(MIN_SIZE.1));
    let _ = win.set_size(LogicalSize::new(w, h));
}

/// 사용자가 창을 옮겼다(Moved) — 위치 고정이 꺼져 있고 자리가 달라졌을 때만 `clock.desktop` 의 x·y 를 적는다
pub fn save_position(app: &AppHandle) {
    let Some(w) = window(app) else { return };
    let Ok(p) = w.outer_position() else { return };
    if w.is_minimized().unwrap_or(false) {
        return; // 최소화된 창의 자리(-32000)는 적지 않는다
    }
    let cur = desk::load_state(None);
    if cur.locked || (cur.x, cur.y) == (p.x as i64, p.y as i64) {
        return;
    }
    if let Err(e) = desk::save_state(&json!({"x": p.x, "y": p.y}), None) {
        eprintln!("[ErgoHub] 시계 자리를 저장하지 못했습니다: {e}");
    }
}

/// 앱을 켤 때 — 설정에서 켜져 있으면 시계 창을 띄운다(원본 `restore_if_on`)
pub fn restore(app: &AppHandle) {
    if desk::load_state(None).on {
        if let Err(e) = open_clock(app) {
            eprintln!("[ErgoHub] 시계 창을 띄우지 못했습니다: {e}");
        }
    }
}
