//! 떠 있는 창(W8, R0636 3차) — 도구 모음 새 창·탭 새 창·바탕화면 시계·회의 창·알람 울림 창을 Tauri `WebviewWindow` 로 세운다.
//! R0748 로 허브 단독판 실행 파일(`src-tauri`)에서 이 플러그인으로 옮겼다 — 단독판과 ErgoDesigner 껍데기가 **같은 코드 한 벌**을 쓴다. 호스트가 다른 것(화면 주소·허브 열기·웹 자료 폴더)은 `Options::float`(`FloatHost`)로 받는다.
//! 규칙(자리·크기·모니터·제어 파일·알람·쉬는 시간·시계 모양)은 `drawbom_core::float` 에 있고 여기는 창을 만들고 이벤트를 잇는 얇은 층이다.
//! 원본(파이썬 판)은 창마다 **다른 프로세스**(`--window`·`--clock`·`--meeting`·`--toolbox`)였지만 이 판은 한 프로세스 안의 창이다 —
//! 뮤텍스·pid 감시·`--float-host` 감독·우편함(`mailbox`)은 필요 없다(docs/stage3/float.md "원본과 다른 점").
//! 창 이름은 `float-<종류>-<순번>`(`geom::label_of`), 순번 ↔ 대상(탭 id·회의 id)의 대응은 `FloatState` 가 든다.
//! 화면 쪽은 `web/float/*.html`·`web/js/float/*`. 명령은 모두 이름이 `float_` 로 시작하고 `plugin:hub|float_*` 로 부른다(`tools::route` 가 여기로 보낸다). 권한은 `hub:float` 묶음(`hub:default` 와 따로 — 탭 웹뷰는 필요한 것만 하나씩 받는다).
//! **한 프로세스만**(R0748): 알람·시계·회의 창을 띄우는 쪽(`start`)은 자료 폴더의 잠금 파일(`float_owner.lock`)을 쥔 프로세스 하나다 — 단독판과 디자이너가 같이 켜져도 알람이 두 번 울리지 않는다(`owner`).
//! **창을 만지는 명령은 `(async)`**(R0748 멈춤 결함): 플러그인 명령은 Tauri 가 플러그인 저장소 잠금을 쥔 채 부르고, 메인 스레드에서 도는 동기 명령 안에서 창 크기·자리·보임·닫기를 바꾸면 그 사건(`RunEvent::WindowEvent`)이 같은 잠금을 다시 잡으려다 메인 스레드가 영영 멈춘다(윈도 UI 무응답). `(async)` 명령은 일꾼 스레드에서 돌아 잠금이 풀린 뒤 사건이 처리된다. 시험 `tests/window_commands.rs` 가 허브·패드·노트 플러그인의 동기 명령이 창 함수(부르는 함수 포함)에 닿으면 실패시킨다. 같은 까닭으로 메인 스레드 길(창 사건 처리기·동기 명령)은 플러그인 Mutex 를 기다리지 않는다(`tab_closed_off_main`) — 겹쳐 도는 async 명령의 순서는 `WinOrder`.
//! 데스크톱 전용 — 안드로이드는 앱당 창이 하나라 이 모듈이 없고 `float_*` 는 거절된다(`tools::route`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use drawbom_core::float::screen::{self, Monitors};
use drawbom_core::float::tracker::{Driver, Opened, Tracker};
use drawbom_core::float::control;
use drawbom_core::float::geom;
use drawbom_core::workspace as W;
use drawbom_core::{paths, settings};
use serde_json::{json, Map, Value};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use crate::cmd::AppState;
use crate::{FloatHost, Options};

mod alarm;
mod clock;
mod meeting;

pub const APP_NAME: &str = "ErgoHub";
/// 알람·시계·회의 창을 띄우는 프로세스를 하나로 정하는 잠금 파일(기기 로컬 고정 자리 — `lock_dir`) — 프로세스가 끝나면 운영체제가 푼다
const OWNER_LOCK: &str = "float_owner.lock";
const SAVE_DELAY_MS: u64 = 600;
const SHOW_FALLBACK_SEC: u64 = 3;
/// 탭 새 창을 닫을 때 화면이 저장을 끝내길 기다리는 한계 — 넘으면 그냥 닫는다(main.rs 의 본 창 20초와 같은 생각)
const CLOSE_WAIT_SEC: u64 = 20;
/// 새 창 탭 저장을 기다리는 한계(밀리초)의 기본·상한 — 껍데기(ErgoDesigner)의 종료·업데이트는 더 짧게 정해 부른다(`float_flush_all` 의 `wait_ms`, web/js/float/main.js)
const FLUSH_WAIT_MS: u64 = 8000;

#[derive(Clone)]
struct Win {
    kind: &'static str,
    /// 탭 새 창 = 인스턴스 id, 회의 창 = 회의 id, 그 밖 = ""
    key: String,
    /// 창 화면이 `float_info` 로 받아 가는 값(알람 줄 등)
    payload: Value,
}

/// 한 창에 가는 async 명령들의 순서. async 명령은 일꾼 스레드에서 서로 겹쳐 돌고 화면은 기다리지 않고 부르므로(`clock.js` fit) 부른 순서대로 끝난다는 보장이 없다(R0748 결함 찾기 1회차).
/// ① 크기 맞춤은 화면이 매기는 번호가 마지막으로 받은 것보다 오래되면 버린다. ② 설정 읽기→저장→창에 적용(맨 위 고정 등)은 이 잠금을 쥔 채 한 덩이로 한다 — 저장과 적용 순서가 갈리지 않게.
/// 이 잠금은 워커만 쥔다: 메인 스레드(창 사건 처리기·동기 명령)는 기다리지 않는다(플러그인 저장소 잠금을 쥔 메인 스레드가 플러그인 Mutex 를 기다리면 안 된다 — `tab_closed_off_main`).
#[derive(Default)]
pub(crate) struct WinOrder {
    fit_seq: u64,
}

impl WinOrder {
    /// 이 번호의 맞춤을 적용해도 되나 — 마지막 번호보다 새것일 때만 참이고, 그때 마지막 번호를 올린다
    pub(crate) fn newer(&mut self, seq: u64) -> bool {
        if seq <= self.fit_seq {
            return false;
        }
        self.fit_seq = seq;
        true
    }
}

/// 그 창의 순서 잠금(없으면 만든다). 반환된 것을 쥐고 일한다 — 지도 잠금은 여기서만 짧게 쥔다
pub(crate) fn order_of(fs: &FloatState, label: &str) -> Arc<Mutex<WinOrder>> {
    lock(&fs.order).entry(label.to_string()).or_default().clone()
}

/// 새 창 탭이 저장을 마치길 기다리는 부름들. 부를 때마다 번호(id)를 매기고 그 번호가 기다리는 창과 실패 글을 따로 둔다 —
/// 종료 준비·확정·탭 닫기가 겹쳐 불려도 서로의 기다림을 지우거나 끝난 것으로 보이게 하지 않고, 늦게 온 옛 답은 버린다(R0748 결함 찾기 1회차 2·12).
#[derive(Default)]
pub(crate) struct Flushes {
    next: u64,
    calls: BTreeMap<u64, FlushCall>,
}

#[derive(Default)]
struct FlushCall {
    left: BTreeSet<String>,
    errors: Vec<String>,
}

impl Flushes {
    /// 이 창들의 저장을 기다리는 부름을 열고 번호를 돌려준다
    pub(crate) fn begin(&mut self, labels: impl IntoIterator<Item = String>) -> u64 {
        self.next += 1;
        self.calls.insert(self.next, FlushCall { left: labels.into_iter().collect(), errors: Vec::new() });
        self.next
    }

    /// 한 창이 그 번호의 부름에 답했다 — 실패 글이 있으면 모은다. 없는(이미 끝난) 번호의 답은 버린다
    pub(crate) fn done(&mut self, id: u64, label: &str, error: Option<String>) {
        let Some(c) = self.calls.get_mut(&id) else { return };
        if c.left.remove(label) {
            if let Some(e) = error.filter(|e| !e.is_empty()) {
                c.errors.push(e);
            }
        }
    }

    /// 창이 없어졌다 — 기다리던 모든 부름에서 답한 것으로 센다(닫기를 사용자가 정했으므로 실패로 보지 않는다)
    pub(crate) fn gone(&mut self, label: &str) {
        for c in self.calls.values_mut() {
            c.left.remove(label);
        }
    }

    pub(crate) fn finished(&self, id: u64) -> bool {
        self.calls.get(&id).is_none_or(|c| c.left.is_empty())
    }

    /// 부름을 닫는다 — (아직 답하지 않은 창 수, 실패 글들)
    pub(crate) fn end(&mut self, id: u64) -> (usize, Vec<String>) {
        self.calls.remove(&id).map_or((0, Vec::new()), |c| (c.left.len(), c.errors))
    }
}

#[derive(Default)]
pub struct FloatState {
    /// 새 창에 있는 탭들. `float_tab_open` 이 창을 만드는 동안 쥐므로(두 번 띄우지 않으려고) 메인 스레드는 이것을 기다리지 않는다 — `tab_closed_off_main`
    tracker: Arc<Mutex<Tracker>>,
    wins: Mutex<BTreeMap<String, Win>>,
    seq: AtomicU32,
    geo_seq: AtomicU64,
    /// 닫기 요청 번호 — 화면이 응답하면(`float_close_ack`) 올려서 20초 안전장치를 멈춘다
    close_seq: AtomicU64,
    /// 저장을 기다리는 부름들(본 창이 끝나기 전·탭이 닫히기 전) — 부른 쪽마다 따로 센다(`Flushes`)
    flushing: Mutex<Flushes>,
    /// 창마다 하나 — 번호 붙은 맞춤(fit)의 마지막 번호와, 읽기→저장→적용을 한 덩이로 묶는 잠금. 워커(async 명령)만 쥔다 — `WinOrder`
    order: Mutex<BTreeMap<String, Arc<Mutex<WinOrder>>>>,
    /// 회의 창(창 이름 → 저장 대기가 있는 회의 값)
    meet: Mutex<BTreeMap<String, drawbom_core::float::meet_desk::DeskState>>,
    /// 허브 화면이 가져가 처리할 일(알람 [열기]·시계 [위치]·[설정…]) — 허브 탭이 아직 안 열렸어도(디자이너) 잃지 않게 쌓아 두었다가 화면이 시작할 때·알림(`float:actions`)을 받을 때 가져간다
    actions: Mutex<Vec<Value>>,
}

const HOST_NONE: &str = "이 앱은 떠 있는 창을 쓰지 않습니다";
/// 쌓아 둔 할 일의 상한 — 화면이 오래 안 가져가도(허브 탭을 안 열었다) 무한히 쌓이지 않게 오래된 것부터 버린다
const ACTIONS_MAX: usize = 50;

fn host(app: &AppHandle) -> Option<FloatHost> {
    app.try_state::<Options>().and_then(|o| o.float.clone())
}

/// 허브 화면을 앞으로 — 호스트가 정한다(단독판: 본 창 · 디자이너: 주 창 + 허브 탭)
pub fn show_hub(app: &AppHandle) {
    if let Some(h) = host(app) {
        (h.show_hub)(app);
    }
}

/// 허브 화면이 처리할 일을 더하고 알린다(`float_actions_take` 로 가져간다). 허브 화면을 앞으로 내는 것은 부른 쪽이 `show_hub` 로 한다
fn push_action(app: &AppHandle, action: Value) {
    let fs = app.state::<FloatState>();
    {
        let mut g = lock(&fs.actions);
        g.push(action);
        let extra = g.len().saturating_sub(ACTIONS_MAX);
        g.drain(..extra);
    }
    let _ = app.emit("float:actions", json!({}));
}

/// 허브 화면이 쌓인 일을 가져간다(비운다) — 시작할 때 한 번, 그 뒤 `float:actions` 알림마다
#[tauri::command]
pub fn float_actions_take(fs: State<FloatState>) -> Vec<Value> {
    std::mem::take(&mut *lock(&fs.actions))
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// 물리 px 의 모니터 작업 영역들 + 마우스 — 시험은 `ERGOHUB_SMOKE_WORKAREA` 로 가짜 한 개(원본 `ENV_WORK`)
pub fn monitors(app: &AppHandle) -> Monitors {
    if let Some(m) = std::env::var(screen::ENV_WORK).ok().and_then(|r| Monitors::from_env_text(&r)) {
        return m;
    }
    let areas = app
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            let r = m.work_area();
            let (p, s) = (r.position, r.size);
            (p.x as i64, p.y as i64, p.x as i64 + s.width as i64, p.y as i64 + s.height as i64)
        })
        .collect();
    Monitors { areas, cursor: app.cursor_position().ok().map(|p| (p.x as i64, p.y as i64)) }
}

pub fn bring_front(w: &WebviewWindow) {
    let _ = w.show();
    let _ = w.unminimize();
    let _ = w.set_focus();
}

/// 창 하나를 세우는 값
struct Spec<'a> {
    kind: &'static str,
    key: &'a str,
    url: &'a str,
    title: &'a str,
    /// 100% 배율 기준(논리 px)
    size: (f64, f64),
    min: (f64, f64),
    resizable: bool,
    /// 기억한 크기(논리 px)·자리(물리 px)
    saved: Map<String, Value>,
    /// 바로 정할 자리(바탕 시계·회의 창의 `x`/`y`) — 없으면 `saved` 의 자리
    pos: Option<(i64, i64)>,
    ontop: bool,
    skip_taskbar: bool,
    payload: Value,
}

fn saved_i64(m: &Map<String, Value>, k: &str) -> Option<i64> {
    m.get(k).and_then(Value::as_i64)
}

/// 창을 만들어 자리·크기를 맞추고(모니터 밖·너무 큼 → 안으로 — core `place_window`) 보인다. 돌려주는 것 = 창 이름
fn open_window(app: &AppHandle, spec: Spec) -> Result<String, String> {
    let fs = app.state::<FloatState>();
    let n = fs.seq.fetch_add(1, Ordering::SeqCst) + 1;
    let label = geom::label_of(spec.kind, n);
    lock(&fs.wins).insert(label.clone(), Win { kind: spec.kind, key: spec.key.to_string(), payload: spec.payload.clone() });
    let Some(host) = host(app) else {
        lock(&fs.wins).remove(&label);
        return Err(HOST_NONE.to_string());
    };
    let mut b = WebviewWindowBuilder::new(app, &label, (host.url)(spec.url))
        .title(spec.title)
        .inner_size(spec.size.0, spec.size.1)
        .min_inner_size(spec.min.0, spec.min.1)
        .resizable(spec.resizable)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(spec.ontop)
        .skip_taskbar(spec.skip_taskbar)
        .visible(false);
    // WebView2 자료 폴더·추가 인자는 한 프로세스 안에서 모든 창이 같아야 한다 — 본 창(들)과 같은 곳. 시연판(portable)은 허브 자료 폴더 안, 그 밖은 호스트가 정한다(디자이너 = 껍데기 웹 자료 폴더)
    let dir = if app.state::<AppState>().portable {
        match paths::user_root() {
            Ok(r) => Some(r.join("webview")),
            Err(e) => {
                lock(&fs.wins).remove(&label);
                return Err(format!("자료 폴더를 만들지 못했습니다: {e}"));
            }
        }
    } else {
        (host.web_data_dir)(app)
    };
    if let Some(dir) = dir {
        b = b.data_directory(dir);
    }
    if let Some(args) = host.browser_args {
        b = b.additional_browser_args(args);
    }
    let w = match b.build() {
        Ok(w) => w,
        Err(e) => {
            lock(&fs.wins).remove(&label);
            return Err(e.to_string());
        }
    };
    place(app, &w, &spec);
    // 화면이 `float_ready` 를 못 불러도 창이 영영 숨어 있지 않게
    let h = app.clone();
    let l = label.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(SHOW_FALLBACK_SEC));
        if let Some(w) = h.get_webview_window(&l) {
            let _ = w.show();
        }
    });
    Ok(label)
}

fn place(app: &AppHandle, w: &WebviewWindow, spec: &Spec) {
    let sf = w.scale_factor().unwrap_or(1.0);
    let px = |v: f64| (v * sf).round() as i64;
    let want = (saved_i64(&spec.saved, "width").map(|v| (v as f64 * sf).round() as i64).unwrap_or(px(spec.size.0)), saved_i64(&spec.saved, "height").map(|v| (v as f64 * sf).round() as i64).unwrap_or(px(spec.size.1)));
    let pos = spec.pos.or_else(|| Some((saved_i64(&spec.saved, "x")?, saved_i64(&spec.saved, "y")?)));
    let fit = screen::place_window(&monitors(app), want.0, want.1, px(spec.min.0), px(spec.min.1), pos);
    let _ = w.set_size(PhysicalSize::new(fit.w.max(1) as u32, fit.h.max(1) as u32));
    if let (Some(x), Some(y)) = (fit.x, fit.y) {
        let _ = w.set_position(PhysicalPosition::new(x as i32, y as i32));
    }
}

/// 종류·대상으로 열려 있는 창 이름
fn find_label(app: &AppHandle, kind: &str, key: &str) -> Option<String> {
    lock(&app.state::<FloatState>().wins).iter().find(|(_, w)| w.kind == kind && w.key == key).map(|(l, _)| l.clone())
}

fn labels_of(app: &AppHandle, kind: &str) -> Vec<String> {
    lock(&app.state::<FloatState>().wins).iter().filter(|(_, w)| w.kind == kind).map(|(l, _)| l.clone()).collect()
}

fn front_of(app: &AppHandle, kind: &str, key: &str) -> bool {
    find_label(app, kind, key).and_then(|l| app.get_webview_window(&l)).map(|w| bring_front(&w)).is_some()
}

fn font_scale(ui: &Value) -> f64 {
    ui.get("font_scale").and_then(Value::as_f64).unwrap_or(1.0).clamp(0.8, 1.6)
}

// ---- 창 화면이 부르는 공통 명령

/// 창 화면이 시작할 때 부른다 — 종류·대상·넘겨받은 값과 화면 공통 값(도구 목록·글자 크기·기억·작업 공간). `app_info` 는 부르는 부작용(업데이트 결과 표시)이 있어 따로 둔다.
#[tauri::command]
pub fn float_info(win: WebviewWindow, fs: State<FloatState>, state: State<AppState>) -> Result<Value, String> {
    let label = win.label().to_string();
    let w = lock(&fs.wins).get(&label).cloned().ok_or_else(|| "떠 있는 창 목록에 없는 창입니다".to_string())?;
    let ui = state.ui_snapshot();
    let view = serde_json::to_value(state.view_now()).map_err(|e| e.to_string())?;
    Ok(json!({
        "label": label, "kind": w.kind, "key": w.key, "payload": w.payload, "app": APP_NAME,
        "tools": serde_json::to_value(W::TOOLS).map_err(|e| e.to_string())?,
        "font_scale": font_scale(&ui),
        "mem": {"splits": ui.get("splits").cloned().unwrap_or_else(|| json!({})), "columns": ui.get("columns").cloned().unwrap_or_else(|| json!({}))},
        "toolbox_pinned": ui.get("toolbox_pinned").and_then(Value::as_bool).unwrap_or(false),
        "view": view,
    }))
}

/// 화면이 첫 그림을 마친 뒤 부른다 — 숨겨 둔 창을 보인다
#[tauri::command(async)] // 창을 만진다 — 일꾼 스레드에서(머리말 "창을 만지는 명령은 (async)")
pub fn float_ready(win: WebviewWindow) {
    let _ = win.show();
}

/// 시계 더블클릭 등 — 본 창을 앞으로
#[tauri::command(async)] // 창을 만진다 — 일꾼 스레드에서(머리말 "창을 만지는 명령은 (async)")
pub fn float_show_main(app: AppHandle) {
    show_hub(&app);
}

/// 창 화면의 [×] — 저장 처리가 끝난 뒤 부르면 닫는다
#[tauri::command(async)] // 창을 만진다 — 일꾼 스레드에서(머리말 "창을 만지는 명령은 (async)")
pub fn float_close_me(win: WebviewWindow) {
    let _ = win.destroy();
}

/// 화면이 닫기 요청에 응답했다 — 앱 쪽 20초 안전장치를 멈춘다(저장 확인 상자가 오래 떠 있어도 창이 먼저 닫히지 않게)
#[tauri::command]
pub fn float_close_ack(fs: State<FloatState>) {
    fs.close_seq.fetch_add(1, Ordering::SeqCst);
}

/// 이 창의 맨 위 고정 — 창 자체에 걸고 `ui_window` 의 같은 자리에 기억한다(원본 `save_ontop`). 시계·회의 창은 자기 섹션에 따로 적는다(각 명령).
#[tauri::command(async)] // 창을 만진다 — 일꾼 스레드에서(머리말 "창을 만지는 명령은 (async)")
pub fn float_set_ontop(win: WebviewWindow, fs: State<FloatState>, on: bool) -> Result<(), String> {
    let ord = order_of(&fs, win.label());
    let _one = lock(&ord); // 적용과 저장을 한 덩이로 — 겹친 두 번이 서로 다른 순서로 끝나지 않게
    win.set_always_on_top(on).map_err(|e| e.to_string())?;
    let w = lock(&fs.wins).get(win.label()).cloned();
    if let Some(w) = w {
        let key = if w.kind == "toolbox" { geom::TOOLBOX_KEY } else { w.key.as_str() };
        if matches!(w.kind, "toolbox" | "tab") {
            geom::save_ontop(key, on, None).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

// ---- 도구 모음 새 창(원본 ui/toolbox_window.py)

const TOOLBOX_DEFAULT: (f64, f64) = (300.0, 460.0); // 원본 DEFAULT_HEIGHT = 460
const TOOLBOX_MIN: (f64, f64) = (240.0, 240.0);

/// 도구 모음 새 창을 띄운다(이미 있으면 앞으로) — `side` 는 띄울 때의 칸. 창 하나만
#[tauri::command(async)] // 창을 만든다 — 윈도에서 동기 명령(본 스레드)이 창을 만들면 멈춘다(Tauri 문서). 일꾼 스레드에서
pub fn float_toolbox_open(app: AppHandle, side: Option<String>) -> Result<(), String> {
    require_owner_to_open()?;
    if front_of(&app, "toolbox", "") {
        return Ok(());
    }
    let data = settings::load(None);
    let side = side.filter(|s| s == "left" || s == "right").unwrap_or_else(|| "left".to_string());
    open_window(
        &app,
        Spec {
            kind: "toolbox",
            key: "",
            url: "float/toolbox.html",
            title: &geom::window_title("도구 모음", APP_NAME),
            size: TOOLBOX_DEFAULT,
            min: TOOLBOX_MIN,
            resizable: true,
            saved: geom::geom_of(&data, geom::TOOLBOX_KEY),
            pos: None,
            ontop: geom::ontop_of(&data, geom::TOOLBOX_KEY),
            skip_taskbar: false,
            payload: json!({"side": side, "ontop": geom::ontop_of(&data, geom::TOOLBOX_KEY)}),
        },
    )
    .map(|_| ())
}

/// 새 창의 도구 줄을 눌렀다 — 본 창의 칸에 연다(칸 규칙은 팝업과 같다: 분할이 꺼졌으면 오른쪽 → 왼쪽, `ws_open`). 본 창을 앞으로 보이고 새 모양을 본 창에 알린다
#[tauri::command(async)] // 창을 만진다 — 일꾼 스레드에서(머리말 "창을 만지는 명령은 (async)")
pub fn float_toolbox_choose(app: AppHandle, state: State<AppState>, tool: String, side: Option<String>) -> Result<Value, String> {
    let v = crate::cmd::ws_open(state, tool, side, None)?;
    let v = serde_json::to_value(&v).map_err(|e| e.to_string())?;
    let _ = app.emit("float:view", &v);
    show_hub(&app);
    Ok(v)
}

// ---- 탭 새 창(원본 ui/float_window.py)

const TAB_DEFAULT: (f64, f64) = (1000.0, 700.0);
const TAB_MIN: (f64, f64) = (480.0, 320.0);

struct TabDriver<'a> {
    app: &'a AppHandle,
}

impl Driver for TabDriver<'_> {
    fn is_open(&self, iid: &str) -> bool {
        find_label(self.app, "tab", iid).is_some()
    }

    fn spawn(&mut self, iid: &str) -> bool {
        open_tab_window(self.app, iid).is_ok()
    }

    fn bring(&mut self, iid: &str) -> bool {
        front_of(self.app, "tab", iid)
    }
}

fn open_tab_window(app: &AppHandle, iid: &str) -> Result<String, String> {
    let st = app.state::<AppState>();
    let v = serde_json::to_value(st.view_now()).map_err(|e| e.to_string())?;
    if v.pointer(&format!("/ws/instances/{}", escape_pointer(iid))).is_none() {
        return Err(format!("없는 탭입니다: {iid}"));
    }
    let label = v.pointer(&format!("/labels/{}", escape_pointer(iid))).and_then(Value::as_str).unwrap_or(iid).to_string();
    let data = settings::load(None);
    open_window(
        app,
        Spec {
            kind: "tab",
            key: iid,
            url: "float/tab.html",
            title: &geom::window_title(&label, APP_NAME),
            size: TAB_DEFAULT,
            min: TAB_MIN,
            resizable: true,
            saved: geom::geom_of(&data, iid),
            pos: None,
            ontop: geom::ontop_of(&data, iid),
            skip_taskbar: false,
            payload: json!({"ontop": geom::ontop_of(&data, iid)}),
        },
    )
}

/// JSON 포인터 한 칸 이스케이프(`~`·`/`)
fn escape_pointer(s: &str) -> String {
    s.replace('~', "~0").replace('/', "~1")
}

/// [새 창으로 열기] — 화면이 먼저 그 탭을 저장·닫고 자리표시를 그린 뒤 부른다. "opened" | "front" | "failed"(화면이 탭을 되돌린다). 주인이 아니면 오류(`require_owner_to_open`) — 화면이 이유를 알리고 탭을 되돌린다
#[tauri::command(async)] // 창을 만든다 — 윈도에서 동기 명령(본 스레드)이 창을 만들면 멈춘다(Tauri 문서). 일꾼 스레드에서
pub fn float_tab_open(app: AppHandle, fs: State<FloatState>, id: String) -> Result<String, String> {
    require_owner_to_open()?;
    let r = lock(&fs.tracker).open(&id, &mut TabDriver { app: &app });
    Ok(match r {
        Opened::Opened => "opened",
        Opened::Front => "front",
        Opened::Failed => "failed",
    }
    .to_string())
}

/// 자리표시의 [그 창 앞으로]
#[tauri::command(async)] // 창을 만진다 — 일꾼 스레드에서(머리말 "창을 만지는 명령은 (async)")
pub fn float_tab_front(app: AppHandle, fs: State<FloatState>, id: String) -> bool {
    lock(&fs.tracker).front(&id, &mut TabDriver { app: &app })
}

/// 작업 공간이 바뀔 때마다 `float:ws`(새 모양)를 모든 창에 알리는 일꾼을 세운다 — 새 창 도구 모음이 본 창과 같은 탭 목록을 보게. 예전에는 본 화면이 이벤트를 내보내 허브 탭에 emit 권한이 필요했다(R0748 결함 찾기 1회차 9).
/// 바뀐 순서 그대로 알리려고 상태 쪽(`AppState::notify_ws`)은 보내기만 하고 여기 한 스레드가 낸다
pub(crate) fn start_ws_emitter(app: &AppHandle) {
    let (tx, rx) = std::sync::mpsc::channel::<Value>();
    if !app.state::<AppState>().set_ws_sender(tx) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        for v in rx {
            let _ = app.emit("float:ws", &v);
        }
    });
}

/// 지금 새 창에 있는 탭 id 들 — 허브 탭이 새로 고쳐져(껍데기 안 허브 탭 다시 읽기) 메모리의 '새 창에 있음' 표시가 사라졌어도 시작할 때 다시 채운다(R0748 결함 찾기 1회차 5)
#[tauri::command]
pub fn float_tab_list(fs: State<FloatState>) -> Vec<String> {
    lock(&fs.wins).values().filter(|w| w.kind == "tab").map(|w| w.key.clone()).collect()
}

/// 탭을 새 창으로 열어도 되나 — 화면이 그 탭을 저장·닫기 **전에** 묻는다(주인이 아니면 거절을 뒤늦게 알리지 않게, 저장·마무리 훅이 먼저 돌지 않게). 안 되면 이유 글
#[tauri::command]
pub fn float_can_open() -> Result<(), String> {
    require_owner_to_open()
}

/// 새 창에 있는 할 일 관리 탭에 일을 맡긴다(알람 [열기]·찾기·링크 — `float:action`). 화면이 직접 이벤트를 내보내지 않게(탭에 emit 권한을 주지 않는다) Rust 가 낸다.
/// `find` 는 찾기 탭의 검색어 — 편집 상자가 첫 일치를 짚는다(`editTask(id, {find})`)
#[tauri::command]
pub fn float_task_edit(app: AppHandle, key: String, id: String, find: Option<String>) {
    let _ = app.emit("float:action", json!({"action": "edit_task", "key": key, "id": id, "find": find.unwrap_or_default()}));
}

/// 새 창 탭들에 저장을 시키고(`float:flush`) 모두 답할 때까지 `wait_ms` 안에서 기다린다. 실패한 창이 있거나 시간이 넘으면 오류 글.
/// `save_only` 는 새 창 화면이 저장 훅만 돌릴지(껍데기 종료·업데이트 준비 단계) 마무리 훅까지 돌릴지를 가른다 — web/js/float/tab.js
fn flush_windows(app: &AppHandle, labels: Vec<String>, save_only: bool, wait_ms: u64) -> Result<(), FlushError> {
    if labels.is_empty() {
        return Ok(());
    }
    let fs = app.state::<FloatState>();
    let id = lock(&fs.flushing).begin(labels.iter().cloned());
    let _ = app.emit("float:flush", json!({"id": id, "labels": labels, "save_only": save_only}));
    let t0 = std::time::Instant::now();
    let limit = Duration::from_millis(wait_ms.min(FLUSH_WAIT_MS));
    while !lock(&fs.flushing).finished(id) && t0.elapsed() < limit {
        std::thread::sleep(Duration::from_millis(25));
    }
    let (left, errors) = lock(&fs.flushing).end(id);
    flush_result(left, &errors)
}

/// 저장을 시킨 부름이 실패한 까닭 — 화면이 둘을 다르게 다룬다(R0748 결함 찾기 2회차 1): `failed` 는 새 창이 저장하지 못했다고 **답한** 것(글을 잃을 수 있다 → 끝내기를 막는다),
/// `timeout` 은 새 창이 한계 안에 **답하지 않은** 것(껍데기의 '답 없음'과 같다 — 한 번은 막고 30초 안에 다시 끝내면 끝낸다). 둘 다 `{kind, message}` 로 화면에 간다
#[derive(Debug, serde::Serialize)]
pub struct FlushError {
    pub kind: &'static str,
    pub message: String,
}

impl std::fmt::Display for FlushError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// 기다림의 끝 — 못 끝낸 창이나 실패 글이 있으면 사람이 읽을 오류. 실패 글이 하나라도 있으면 `failed`, 답 없는 창만 있으면 `timeout`
pub(crate) fn flush_result(left: usize, errors: &[String]) -> Result<(), FlushError> {
    let mut parts = Vec::new();
    if left > 0 {
        parts.push(format!("새 창 {left}개가 저장을 마치지 못했습니다"));
    }
    parts.extend(errors.iter().map(|e| format!("새 창 저장 실패 — {e}")));
    if parts.is_empty() {
        return Ok(());
    }
    Err(FlushError { kind: if errors.is_empty() { "timeout" } else { "failed" }, message: parts.join("\n") })
}

/// 본 창에서 그 탭을 닫았다 — 새 창도 닫는다(원본 `forget`). 닫기 전에 그 창이 저장을 끝내게 하고, 저장하지 못하면 닫지 않고(창은 그대로) 오류를 돌려준다 — 화면이 이유를 알린다
#[tauri::command(async)] // 창을 만진다 — 일꾼 스레드에서(머리말 "창을 만지는 명령은 (async)")
pub fn float_tab_forget(app: AppHandle, id: String) -> Result<(), FlushError> {
    let fs = app.state::<FloatState>();
    if let Some(label) = find_label(&app, "tab", &id).filter(|l| app.get_webview_window(l).is_some()) {
        flush_windows(&app, vec![label], false, FLUSH_WAIT_MS)?;
    }
    lock(&fs.tracker).forget(&id);
    if let Some(w) = find_label(&app, "tab", &id).and_then(|l| app.get_webview_window(&l)) {
        let _ = w.destroy();
    }
    Ok(())
}

/// 본 창이 끝나기 전 — 새 창 탭들이 저장을 마치게 하고 기다린다. 하나라도 실패하거나 끝내지 못하면 오류(본 창이 [그래도 종료] 로 묻고, 껍데기는 종료·업데이트를 멈추고 '저장 못 함'으로 답한다).
/// `save_only` — 껍데기(ErgoDesigner)의 종료·업데이트 '준비' 단계(저장만, 다른 탭 때문에 취소될 수 있다)면 참: 새 창 탭도 저장 훅만 돌리고 하던 일은 멈추지 않는다.
/// 정말 끝낼 때(껍데기 확정 단계·단독판 창 닫기)는 거짓(없음) — 전부 돈다. `float:flush` 의 `save_only` 로 새 창 화면에 전한다.
/// `wait_ms` — 기다리는 한계(기본·상한 8초). 껍데기는 준비 5초·확정 2초 안에 답을 받으므로 화면이 그 안에 들어오게 줄여 부른다(web/js/float/main.js).
#[tauri::command(async)]
pub fn float_flush_all(app: AppHandle, save_only: Option<bool>, wait_ms: Option<u64>) -> Result<(), FlushError> {
    flush_windows(&app, labels_of(&app, "tab"), save_only.unwrap_or(false), wait_ms.unwrap_or(FLUSH_WAIT_MS))
}

/// 새 창 탭이 저장을 마쳤다(`float:flush` 에 대한 답, `id` 는 그 알림이 실어 온 번호) — 실패면 `error` 를 적는다. 부른 쪽(`float_flush_all`·`float_tab_forget`)이 그 글을 받는다
#[tauri::command]
pub fn float_flush_done(win: WebviewWindow, fs: State<FloatState>, id: u64, error: Option<String>) {
    lock(&fs.flushing).done(id, win.label(), error);
}

// ---- 앱 시작 복원·[플로팅 모두 끄기]·[플로팅 다시 띄우기](원본 머리 줄 [플로팅] 1.8.0)

fn control_path() -> Result<std::path::PathBuf, String> {
    // 트레이의 [플로팅 모두 끄기]·[다시 띄우기] 도 이 길로 허브 자리에 쓴다
    if let Some(why) = crate::startup_error() {
        return Err(format!("허브 자료를 준비하지 못했습니다: {why}"));
    }
    control::control_path().map_err(|e| format!("자료 폴더를 열지 못했습니다 — {e}"))
}

/// 설정에서 켜 둔 창(시계·회의)을 띄운다 — 원본 `app_start`·`restore_if_on`
fn restore_all(app: &AppHandle) {
    clock::restore(app);
    meeting::restore(app);
}

/// 알람·시계·회의 창을 띄우는 프로세스가 되었나 — `Some(잠금 파일)` 이면 쥐었다(프로세스가 끝날 때까지 들고 있고 운영체제가 풀어 준다), `Some(None)` 이면 잠금을 못 열어 잠금 없이 주인이 된 것
static OWNER: std::sync::OnceLock<Option<std::fs::File>> = std::sync::OnceLock::new();

/// 잠금 파일을 두는 폴더 — 허브 자료 자리(`ERGOHUB_USER_DIR`·`location.json`·볼트 안 `.ergo/hub`·`%APPDATA%`)와 상관없는 **기기 로컬 고정 자리**다.
/// 자료 자리에 두면 볼트를 켠 디자이너(볼트 안)와 단독판(`%APPDATA%\ErgoHub`)이 서로 다른 파일을 쥐어 주인이 둘이 되고, 클라우드 동기화 폴더 안의 잠금 파일은 기기 사이에서 오간다(결함 찾기 1회차 1·4번).
/// - 윈도: `%LOCALAPPDATA%\ErgoHub` — `paths::local_root()` 와 같은 자리·같은 규칙(공백만이면 없는 것).
/// - 그 밖: `$XDG_STATE_HOME/ErgoHub`, 없으면 `~/.local/state/ErgoHub`. 상대 경로·공백 값은 무시한다(XDG 명세) — 상대 경로를 쓰면 실행 폴더마다 잠금이 갈린다(2회차).
/// - 위가 모두 없으면 임시 폴더 아래 고정 이름 `ErgoHub-float-lock`. 자료 자리(`%APPDATA%\ErgoHub`)로는 넘어가지 않는다(시연판은 자료 자리가 따로라 어긋난다)
fn lock_dir_for(windows: bool, get: &dyn Fn(&str) -> Option<String>) -> std::path::PathBuf {
    let val = |k: &str| get(k).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let abs = |k: &str| val(k).map(std::path::PathBuf::from).filter(|p| p.is_absolute());
    let base = if windows {
        val("LOCALAPPDATA").map(|v| std::path::PathBuf::from(v).join(APP_NAME))
    } else {
        abs("XDG_STATE_HOME").or_else(|| abs("HOME").map(|h| h.join(".local").join("state"))).map(|b| b.join(APP_NAME))
    };
    base.unwrap_or_else(|| std::env::temp_dir().join("ErgoHub-float-lock"))
}

fn lock_dir() -> std::path::PathBuf {
    lock_dir_for(cfg!(windows), &|k| std::env::var(k).ok())
}

/// 그 경로의 잠금 파일을 쥐어 본다 — `Ok(Some)` 쥐었다(파일을 들고 있는 동안 유지), `Ok(None)` 다른 열린 파일 핸들(다른 프로세스)이 쥐고 있다
fn lock_path(path: &std::path::Path) -> std::io::Result<Option<std::fs::File>> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path)?;
    match f.try_lock() {
        Ok(()) => Ok(Some(f)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(e),
    }
}

/// 잠금 파일을 쥐어 본다. 이미 다른 프로세스가 쥐었으면 거짓. 파일을 못 열거나 잠그지 못하면(권한·읽기 전용 디스크) 경고를 한 번 남기고 잠금 없이 참 —
/// 알람이 영영 안 울리는 쪽보다 겹쳐 울리는 쪽이 낫다(결함 찾기 1회차 3번, 알려진 한계: 이때는 둘이 주인이 될 수 있다)
fn try_own() -> bool {
    if OWNER.get().is_some() {
        return true;
    }
    match lock_path(&lock_dir().join(OWNER_LOCK)) {
        Ok(Some(f)) => OWNER.set(Some(f)).is_ok(),
        Ok(None) => false,
        Err(e) => {
            eprintln!("[ErgoHub] 알람 담당 잠금을 쥐지 못해 잠금 없이 시작합니다(다른 창과 알람이 겹쳐 울릴 수 있습니다): {e}");
            let _ = OWNER.set(None);
            true
        }
    }
}

/// 창(시계·회의)을 띄우기 전에 부른다 — 알람·시계·회의 창의 주인이 아니면(다른 프로세스가 쥐고 있다) 띄우지 않는다. 설정 값 저장은 부른 쪽이 그대로 하고, 주인이 되면 `start` 가 그 값으로 띄운다
pub(crate) fn require_owner() -> Result<(), String> {
    if is_owner() {
        Ok(())
    } else {
        Err("다른 창이 맡고 있어 지금은 못 띄워요 — 설정은 저장했고 넘겨받으면 떠요".to_string())
    }
}

/// 도구 모음 새 창·탭 새 창을 띄우기 전에 부른다(R0748 도구 모음 이음) — 시계·회의 창과 같은 주인 잠금으로 한 프로세스만 연다. 단독판과 디자이너가 함께 떠 있으면(`ERGO_ALLOW_STANDALONE` 시험, 또는 단독판이 비켜 주기 전)
/// 두 프로세스가 같은 작업 공간 파일·같은 창 자리(`ui_window`)를 읽어 **같은 탭(`todo#1` …)을 새 창으로 두 번** 띄울 수 있다 — 두 곳에서 같은 자료를 고치지 않게 주인만 연다.
/// 주인이 아닌 쪽의 본 화면은 이 거절 글을 그대로 알리고, 탭 새 창은 저장·자리표시를 되돌린다(`float/main.js` `openInWindow`). 시계·회의 창과 달리 '넘겨받으면 뜬다'가 아니라 그때 사용자가 다시 누른다.
pub(crate) fn require_owner_to_open() -> Result<(), String> {
    if is_owner() {
        Ok(())
    } else {
        Err(NOT_OWNER_OPEN.to_string())
    }
}

const NOT_OWNER_OPEN: &str = "다른 창(허브 단독판 또는 ErgoDesigner)이 떠 있는 창을 맡고 있어 여기서는 새 창을 열 수 없어요 — 그쪽에서 여세요";

/// 앱을 켠 뒤 한 번 — 알람·쉬는 시간 서비스를 돌리고 제어 파일이 "꺼 둠"이 아니면 켜 둔 창(시계·회의)을 띄운다. 창은 일꾼 스레드에서 만든다.
/// 다른 프로세스(단독판·디자이너)가 이미 쥐고 있으면 그 프로세스가 끝나 잠금이 풀릴 때까지 2초마다 다시 보고, 풀리면 이어받는다(`owner` 문서) — 알람이 두 번 울리지 않는다.
/// 허브 자료를 준비하지 못했거나(상태 없음) 이 호스트가 떠 있는 창을 안 쓰면(`Options::float` 없음) 아무것도 안 한다. 두 번 불러도 한 번만 돈다.
pub fn start(app: &AppHandle) {
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if app.try_state::<FloatState>().is_none() || host(app).is_none() || STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    app.on_menu_event(|app, e| clock::on_menu(app, e.id().as_ref()));
    let h = app.clone();
    std::thread::spawn(move || {
        while !try_own() {
            std::thread::sleep(Duration::from_secs(2));
        }
        alarm::start(&h);
        std::thread::sleep(Duration::from_secs(1));
        if control_path().is_ok_and(|p| control::app_start(&p) == "start") {
            restore_all(&h);
        }
    });
}

/// 이 프로세스가 알람·시계·회의 창을 맡고 있나(시험·진단용)
pub fn is_owner() -> bool {
    OWNER.get().is_some()
}

/// 시계·회의 창만 닫는다 — 켜 둔 목록(`on`)은 그대로 두려고 설정을 쓰지 않는다
fn close_desktop_windows(app: &AppHandle) {
    for kind in ["clock", "meeting"] {
        for l in labels_of(app, kind) {
            if let Some(w) = app.get_webview_window(&l) {
                let _ = w.destroy();
            }
        }
    }
}

/// [플로팅 모두 끄기] — 켜 둔 목록은 두고 창만 닫는다. 앱을 다시 켜도 꺼 둔 채(제어 파일 `off`). 트레이 메뉴도 부른다(호스트)
pub fn all_off(app: &AppHandle) -> Result<(), String> {
    control::stop_all(&control_path()?)?;
    close_desktop_windows(app);
    Ok(())
}

/// [플로팅 다시 띄우기] — 꺼 둠을 풀고 목록의 창을 띄운다. 창을 만드는 일이라 메뉴 스레드(메인)에서 부르지 않는다(윈도에서 멈춘다) — 일꾼 스레드에서
pub fn all_on(app: &AppHandle) -> Result<(), String> {
    control::relaunch(&control_path()?)?;
    restore_all(app);
    Ok(())
}

#[tauri::command(async)] // 창을 만진다 — 일꾼 스레드에서(머리말 "창을 만지는 명령은 (async)")
pub fn float_all_off(app: AppHandle) -> Result<(), String> {
    all_off(&app)
}

#[tauri::command(async)]
pub fn float_all_on(app: AppHandle) -> Result<(), String> {
    all_on(&app)
}

// ---- 창 이벤트(플러그인의 `on_window_event` 가 `float-` 창만 여기로 보낸다)

pub fn on_window_event(app: &AppHandle, label: &str, e: &WindowEvent) {
    if !label.starts_with("float-") {
        return;
    }
    let app = app.clone();
    let Some(fs) = app.try_state::<FloatState>() else { return };
    let label = label.to_string();
    let Some(win) = lock(&fs.wins).get(&label).cloned() else { return };
    match e {
        // 색 파일이 바뀌었으면(다른 앱이 썼다) 다시 읽어 이 창에도 반영 — 본 창이 초점을 받을 때와 같은 일
        WindowEvent::Focused(true) => crate::accent::on_focus(&app),
        // 움직이거나 크기를 바꾸면 멈춘 뒤(0.6초) 한 번 저장한다
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            let fs = app.state::<FloatState>();
            let seq = fs.geo_seq.fetch_add(1, Ordering::SeqCst) + 1;
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(SAVE_DELAY_MS));
                if app.state::<FloatState>().geo_seq.load(Ordering::SeqCst) == seq {
                    save_geometry(&app, &label);
                }
            });
        }
        // 탭 새 창은 닫기 전에 화면이 저장(종료 훅)을 거친다 — 20초 안에 끝나지 않으면 그냥 닫는다
        WindowEvent::CloseRequested { api, .. } if win.kind == "tab" => {
            save_geometry(&app, &label);
            api.prevent_close();
            let seq = app.state::<FloatState>().close_seq.fetch_add(1, Ordering::SeqCst) + 1;
            let _ = app.emit("float:close-request", json!({"label": label}));
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(CLOSE_WAIT_SEC));
                if app.state::<FloatState>().close_seq.load(Ordering::SeqCst) != seq {
                    return; // 화면이 응답했다 — 저장·확인이 끝날 때까지 화면이 맡는다
                }
                if let Some(w) = app.get_webview_window(&label) {
                    let _ = w.destroy();
                }
            });
        }
        WindowEvent::CloseRequested { .. } => save_geometry(&app, &label),
        WindowEvent::Destroyed => {
            let fs = app.state::<FloatState>();
            meeting::on_destroyed(&app, &label); // 창 목록에서 지우기 전에(키가 필요하다)
            lock(&fs.wins).remove(&label);
            lock(&fs.flushing).gone(&label);
            lock(&fs.order).remove(&label);
            // 새 창이 닫혔다 = 본 창에 되돌아온다 — 본 창이 본문을 새로 만든다(저장한 내용을 다시 읽는다)
            if win.kind == "tab" {
                let app = app.clone();
                tab_closed_off_main(fs.tracker.clone(), win.key.clone(), move |back| {
                    if back {
                        let _ = app.emit("float:tab-closed", json!({"id": win.key}));
                    }
                });
            }
        }
        _ => {}
    }
}

/// 탭 새 창이 닫혔다 — `tracker.closed` 를 일꾼 스레드에서 하고 결과(새 창에 있던 탭이었으면 참)를 `done` 으로 알린다.
/// 창 사건 처리기는 메인 스레드에서 플러그인 저장소 잠금을 쥐고 돈다. 같은 때 `float_tab_open`(일꾼)이 `tracker` 를 쥔 채 창을 만들며 메인 스레드의 답·플러그인 저장소 잠금을 기다리므로,
/// 처리기가 `tracker` 를 직접 기다리면 서로 기다려 멈춘다(AB-BA, R0748 결함 찾기 1회차). 처리기는 기다리지 않고 넘기기만 한다.
fn tab_closed_off_main(tracker: Arc<Mutex<Tracker>>, iid: String, done: impl FnOnce(bool) + Send + 'static) {
    std::thread::spawn(move || {
        let back = lock(&tracker).closed(&iid);
        done(back);
    });
}

/// 지금 창 자리·크기를 그 창의 기억 자리에 적는다(최소화·너무 작음은 core `geom_to_save` 가 거른다)
fn save_geometry(app: &AppHandle, label: &str) {
    let Some(w) = app.get_webview_window(label) else { return };
    let Some(win) = lock(&app.state::<FloatState>().wins).get(label).cloned() else { return };
    let (Ok(pos), Ok(size)) = (w.outer_position(), w.inner_size()) else { return };
    let minimized = w.is_minimized().unwrap_or(false);
    let sf = w.scale_factor().unwrap_or(1.0);
    let vals = geom::geom_to_save(pos.x as i64, pos.y as i64, size.width as i64, size.height as i64, sf, minimized);
    let key = match win.kind {
        "toolbox" => geom::TOOLBOX_KEY.to_string(),
        "tab" => win.key.clone(),
        "clock" => return clock::save_position(app), // 시계는 자리만(x·y — 크기는 내용을 따른다)
        "meeting" => return meeting::save_geometry(app, label), // 회의 창은 자기 회의 파일의 `desk`
        _ => return,
    };
    if let Err(e) = geom::save_geom(&key, &vals, None) {
        eprintln!("[ErgoHub] 새 창 자리를 저장하지 못했습니다: {e}");
    }
}

pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        float_actions_take,
        float_info,
        float_ready,
        float_show_main,
        float_close_me,
        float_close_ack,
        float_set_ontop,
        float_toolbox_open,
        float_toolbox_choose,
        float_tab_open,
        float_tab_front,
        float_tab_forget,
        float_tab_list,
        float_can_open,
        float_task_edit,
        float_flush_all,
        float_flush_done,
        float_all_off,
        float_all_on,
        clock::float_clock_set_on,
        clock::float_clock_tick,
        clock::float_clock_set,
        clock::float_clock_scale,
        clock::float_clock_popup,
        clock::float_clock_next,
        clock::float_clock_fit,
        meeting::float_meeting_open,
        meeting::float_meeting_poll,
        meeting::float_meeting_ontop,
        meeting::float_meeting_down,
        alarm::float_alarm_fit,
        alarm::float_alarm_act
    ]
}

#[cfg(test)]
mod tests {
    use super::{lock_dir_for, lock_path, FloatState, Tracker};
    use std::sync::atomic::Ordering;

    fn temp(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("hubextra-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 창 사건 처리기(메인 스레드, 플러그인 저장소 잠금을 쥔 채)는 `tracker` 를 기다리지 않는다 — `float_tab_open`(일꾼)이 `tracker` 를 쥔 채 창을 만들며 메인 스레드의 답을 기다리는 동안
    /// 처리기가 `tracker` 를 기다리면 서로 기다려 멈춘다(AB-BA, R0748 결함 찾기 1회차). `tab_closed_off_main` 은 `tracker` 가 쥐여 있어도 곧바로 돌아오고, 풀리면 그때 `closed` 를 해 알린다.
    #[test]
    fn tab_closed_never_waits_for_tracker_on_caller() {
        use std::sync::{mpsc, Arc, Mutex};
        use std::time::Duration;
        let tracker = Arc::new(Mutex::new(Tracker::default()));
        let held = super::lock(&tracker); // `float_tab_open` 이 창을 만드는 동안 쥔 것
        let (done_tx, done_rx) = mpsc::channel();
        let (back_tx, back_rx) = mpsc::channel();
        let t = tracker.clone();
        // 처리기 역할 스레드 — 부른 쪽이 기다리면 이 스레드가 끝나지 않는다
        std::thread::spawn(move || {
            super::tab_closed_off_main(t, "iid".into(), move |back| back_tx.send(back).unwrap());
            done_tx.send(()).unwrap();
        });
        assert!(done_rx.recv_timeout(Duration::from_secs(2)).is_ok(), "tracker 가 쥐여 있는 동안 처리기가 막혔다(AB-BA)");
        assert!(back_rx.try_recv().is_err(), "tracker 가 쥐여 있는데 먼저 알렸다");
        drop(held);
        assert_eq!(back_rx.recv_timeout(Duration::from_secs(2)), Ok(false), "풀린 뒤에야 closed 가 돈다(새 창에 없던 탭이면 거짓)");
    }

    /// 창 사건 처리기 본문은 `tracker` 를 직접 건드리지 않는다 — 건드리면 위 시험을 거치지 않는 길이 생긴다
    #[test]
    fn window_event_handler_leaves_tracker_to_helper() {
        let src = include_str!("float.rs");
        let from = src.find("pub fn on_window_event").unwrap();
        let handler = &src[from..from + src[from..].find("\n}\n").unwrap()];
        assert!(!handler.contains("lock(&fs.tracker)") && !handler.contains(".tracker.lock") && handler.contains("tab_closed_off_main"), "on_window_event 가 tracker 를 직접 쥐려 한다");
    }

    /// 크기 맞춤은 겹쳐 돌다 순서가 뒤바뀌어도(화면은 기다리지 않고 부른다) 가장 늦게 부른 것이 남는다 — 옛 번호는 버린다
    #[test]
    fn fit_keeps_latest_call_when_reordered() {
        let mut o = super::WinOrder::default();
        let mut size = 0;
        for seq in [3u64, 1, 2, 3, 5, 4] {
            if o.newer(seq) {
                size = seq;
            }
        }
        assert_eq!(size, 5, "도착 순서 3,1,2,3,5,4 — 마지막으로 부른 5 가 남아야 한다");
    }

    /// 읽기→저장→적용은 창마다 한 덩이 — 겹친 일꾼들이 서로 끼어들지 못해, 저장된 값과 창에 적용된 값이 늘 같다
    #[test]
    fn read_save_apply_is_one_unit_per_window() {
        use std::sync::{atomic::AtomicBool, Arc};
        let app = FloatState::default();
        let saved = Arc::new(AtomicBool::new(false)); // 파일에 적힌 맨 위 고정
        let applied = Arc::new(AtomicBool::new(false)); // 창에 걸린 맨 위 고정
        let mut threads = vec![];
        for n in 0..16 {
            let ord = super::order_of(&app, "float-clock-1");
            let (saved, applied) = (saved.clone(), applied.clone());
            threads.push(std::thread::spawn(move || {
                let on = n % 2 == 0;
                let _one = super::lock(&ord);
                saved.store(on, Ordering::SeqCst);
                std::thread::sleep(std::time::Duration::from_millis(5)); // 저장 뒤 적용 전 — 끼어들 틈
                applied.store(on, Ordering::SeqCst);
            }));
        }
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(saved.load(Ordering::SeqCst), applied.load(Ordering::SeqCst), "저장된 값과 창에 적용된 값이 갈렸다");
        assert!(Arc::ptr_eq(&super::order_of(&app, "float-clock-1"), &super::order_of(&app, "float-clock-1")), "같은 창은 같은 잠금");
        assert!(!Arc::ptr_eq(&super::order_of(&app, "float-clock-1"), &super::order_of(&app, "float-tab-2")), "다른 창은 다른 잠금");
    }

    /// 알람·시계·회의 창의 주인은 한 번에 하나 — 잠금을 쥔 동안 다른 핸들은 못 쥐고, 놓으면(프로세스가 끝나면 운영체제가 풀어 주는 것과 같다) 이어받는다
    #[test]
    fn owner_lock_is_exclusive_until_released() {
        let dir = temp("lock");
        let path = dir.join(super::OWNER_LOCK);
        let first = lock_path(&path).unwrap().expect("처음에는 쥔다");
        assert!(lock_path(&path).unwrap().is_none(), "쥐고 있는 동안 다른 핸들은 못 쥔다");
        drop(first);
        assert!(lock_path(&path).unwrap().is_some(), "놓으면 이어받는다");
        let _ = std::fs::remove_dir_all(&dir); // 시험이 만든 임시 폴더만 지운다
    }

    /// 없는 폴더에도 잠글 수 있다(`lock_path` 가 폴더를 만든다)
    #[test]
    fn lock_creates_its_folder() {
        let dir = temp("mk").join("a").join("b");
        assert!(lock_path(&dir.join(super::OWNER_LOCK)).unwrap().is_some());
        let _ = std::fs::remove_dir_all(dir.parent().unwrap().parent().unwrap());
    }

    /// 잠금 자리는 허브 자료 자리(`ERGOHUB_USER_DIR`·`location.json`·`APPDATA`)와 상관없이 기기 로컬 고정 — 같은 기기의 두 프로세스는 자료 자리가 달라도 같은 파일을 쥔다.
    /// 상대 경로·공백 값은 무시하고(실행 폴더마다 갈리지 않게), 모두 없으면 자료 자리가 아닌 임시 폴더 아래 고정 이름으로 간다
    #[test]
    fn lock_dir_is_machine_local_and_fixed() {
        use std::path::PathBuf;
        // `/h` 는 윈도에서 절대 경로가 아니다(드라이브가 없다)
        const HOME: &str = if cfg!(windows) { "C:/h" } else { "/h" };
        const STATE: &str = if cfg!(windows) { "C:/s" } else { "/s" };
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
        };
        let tmp = std::env::temp_dir().join("ErgoHub-float-lock");
        // 자료 자리 변수는 잠금 자리를 바꾸지 않는다
        let with = env(&[("HOME", HOME), ("XDG_STATE_HOME", STATE), ("LOCALAPPDATA", "L"), ("APPDATA", "R"), ("ERGOHUB_USER_DIR", "/vault/.ergo/hub")]);
        let without = env(&[("HOME", HOME), ("XDG_STATE_HOME", STATE), ("LOCALAPPDATA", "L"), ("APPDATA", "R")]);
        for w in [false, true] {
            assert_eq!(lock_dir_for(w, &with), lock_dir_for(w, &without), "자료 자리 환경변수가 잠금 자리를 바꾸면 안 된다");
        }
        // 리눅스 갈래: XDG_STATE_HOME → ~/.local/state, 상대·공백 값은 무시
        assert_eq!(lock_dir_for(false, &with), PathBuf::from(STATE).join("ErgoHub"));
        assert_eq!(lock_dir_for(false, &env(&[("HOME", HOME)])), PathBuf::from(HOME).join(".local/state/ErgoHub"));
        assert_eq!(lock_dir_for(false, &env(&[("HOME", HOME), ("XDG_STATE_HOME", "st")])), PathBuf::from(HOME).join(".local/state/ErgoHub"), "상대 경로는 무시");
        assert_eq!(lock_dir_for(false, &env(&[("HOME", HOME), ("XDG_STATE_HOME", "  ")])), PathBuf::from(HOME).join(".local/state/ErgoHub"), "공백은 무시");
        assert_eq!(lock_dir_for(false, &env(&[("HOME", "rel"), ("XDG_STATE_HOME", "st")])), tmp, "홈도 상대 경로면 임시 폴더 아래 고정 이름");
        assert_eq!(lock_dir_for(false, &env(&[("APPDATA", "/a")])), tmp, "자료 자리(APPDATA)로 넘어가지 않는다");
        // 윈도 갈래: LOCALAPPDATA 만(공백이면 없는 것), 없으면 APPDATA 가 아니라 임시 폴더 아래 고정 이름
        assert_eq!(lock_dir_for(true, &env(&[("LOCALAPPDATA", "C:/L")])), PathBuf::from("C:/L").join("ErgoHub"));
        assert_eq!(lock_dir_for(true, &env(&[("LOCALAPPDATA", " "), ("APPDATA", "C:/R")])), tmp);
        assert_eq!(lock_dir_for(true, &env(&[("APPDATA", "C:/R")])), tmp);
    }

    /// 주인이 아니면 창을 띄우는 길이 막힌다 — 잠금을 못 열어 잠금 없이 주인이 된 경우(`Some(None)`)는 열린다
    #[test]
    fn windows_need_ownership() {
        assert!(super::require_owner().is_err(), "아직 주인이 아님");
        assert!(super::require_owner_to_open().is_err(), "아직 주인이 아님 — 도구 모음·탭 새 창도 못 연다");
        assert!(super::require_owner_to_open().unwrap_err().contains("그쪽에서 여세요"), "어디서 열어야 하는지 알린다");
        super::OWNER.set(None).unwrap();
        assert!(super::require_owner().is_ok());
        assert!(super::require_owner_to_open().is_ok());
    }

    /// 저장 기다림은 부른 쪽마다 따로 센다 — 겹쳐 불러도 앞 부름의 기다림을 지우지 않는다(옛 `BTreeSet` 은 덮어써서 앞 부름이 끝난 것으로 보였다)
    #[test]
    fn flush_calls_are_counted_per_call() {
        use super::Flushes;
        let mut f = Flushes::default();
        let a = f.begin(["float-tab-1".to_string(), "float-tab-2".to_string()]);
        let b = f.begin(["float-tab-1".to_string()]);
        assert_ne!(a, b);
        assert!(!f.finished(a) && !f.finished(b), "두 부름이 겹쳐도 서로를 끝낸 것으로 만들지 않는다");
        f.done(b, "float-tab-1", None);
        assert!(f.finished(b) && !f.finished(a), "b 의 답이 a 를 끝내지 않는다");
        f.done(a, "float-tab-1", Some("메모 — 디스크가 가득 찼습니다".to_string()));
        f.done(a, "float-tab-2", None);
        assert!(f.finished(a));
        assert_eq!(f.end(a), (0, vec!["메모 — 디스크가 가득 찼습니다".to_string()]), "실패 글이 부른 쪽에 전해진다");
        assert_eq!(f.end(b), (0, vec![]));
        // 끝난 번호에 늦게 온 답은 버린다 · 없는 번호의 끝은 빈 값
        f.done(a, "float-tab-1", Some("늦은 답".into()));
        assert!(f.finished(a) && f.end(a) == (0, vec![]));
    }

    /// 창이 없어지면(닫힘) 기다리던 모든 부름에서 답한 것으로 센다 · 못 끝낸 창 수와 실패 글이 오류 글로 나온다
    #[test]
    fn flush_gone_and_result() {
        use super::{flush_result, Flushes};
        let mut f = Flushes::default();
        let a = f.begin(["w1".to_string(), "w2".to_string()]);
        let b = f.begin(["w1".to_string()]);
        f.gone("w1");
        assert!(f.finished(b) && !f.finished(a));
        assert_eq!(f.end(a), (1, vec![]), "못 끝낸 창 수");
        assert!(flush_result(0, &[]).is_ok());
        let e = flush_result(1, &["메모 — 저장 실패".to_string()]).unwrap_err();
        assert!(e.message.contains("1개가 저장을 마치지 못했습니다") && e.message.contains("새 창 저장 실패 — 메모 — 저장 실패"), "{e}");
        assert_eq!(e.kind, "failed", "실패 글이 하나라도 있으면 failed(답 없는 창이 같이 있어도)");
        assert_eq!(flush_result(0, &["x".to_string()]).unwrap_err().kind, "failed", "실패 글만 있어도 오류(종료 준비가 '저장 못 함' 으로 답한다)");
        let t = flush_result(2, &[]).unwrap_err();
        assert_eq!(t.kind, "timeout", "답 없는 창만 있으면 timeout — 껍데기는 '답 없음'으로 보고 두 번째 종료에서 끝낸다");
        assert_eq!(serde_json::to_value(&t).unwrap()["kind"], "timeout", "화면이 {{kind, message}} 로 받는다");
    }
}
