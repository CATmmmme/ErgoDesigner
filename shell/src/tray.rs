//! 트레이·창 닫기·종료(R0714 2차) — 노트·패드·허브 단독판에 따로 있던 규칙을 껍데기 하나로 모았다(셋의 트레이·X 규칙이 서로 비슷하나 어긋나 있었다).
//! - 트레이 메뉴: 열기 / 플로팅 모두 끄기 / 플로팅 다시 띄우기 / 종료. 왼쪽 클릭 = 열기(노트·패드 방식. 허브는 두 번 누르기였다). 플로팅 두 항목은 R0748 로 더했다 — 알람 울림·바탕화면 시계·회의 창을 껍데기가 띄우니
//!   (`hub_extras.rs`) 걷은 허브 단독판 트레이(cc4a4294)와 같은 두 항목이다(전체화면 항목은 없다 — 막대·F11 이 맡는다). 허브 설정 `ui.tray_icon` 은 걷은 단독판 트레이에만 걸렸고 그 설정 줄도 걷었다(R0748) — 디자이너 트레이는 늘 올리고 X 는 `ui.tray_close` 가 정한다(R0748 리더 결정: 디자이너 사용자에게 조용히 동작이 바뀌지 않게).
//! - 창 닫기(X): 설정 `ui.tray_close`(기본 켬 — 허브 설정 `ui` 섹션, 허브 탭의 설정 화면이 같은 값을 바꾼다)이고 아이콘이 올라가 있으면 숨기고 트레이에 남는다.
//!   아니면(설정을 껐거나 아이콘을 못 올렸으면 — 숨기면 다시 열 길이 없다) 종료한다.
//! - 종료(3차, 결함 찾기 2회차에서 두 단계로 가름): ① 준비 — 노트·패드·허브 탭에 `window.__ergoQuit()` 를 불러 **저장만** 하게 하고 답(`quit_flush {dirty, reason?}`, ErgoNote `ui/tray.js`·ErgoPad `shellquit.js`·ErgoHub `web/js/shellquit.js`)을 기다린다
//!   — 탭은 사람에게 묻지 않고 바로 답한다(고정 대기가 아니다). 저장 안 된 것이 있으면 **단독판처럼 끝내지 않고** 창과 그 탭을 보인다(이유가 알림에 실린다).
//!   ② 확정 — 모두 깨끗할 때만: 웹 탭의 `__ergoQuitCommit()` 이 마무리 훅(허브 색인 취소·편집 칸 닫기 …)을 돌린다(탭당 `COMMIT_WAIT_MAX_MS`). 강제 종료는 확정을 건너뛴다.
//!   준비 답이 상한(`FLUSH_WAIT_MAX_MS`, 탭 합쳐 한 번) 안에 안 오면(허브 탭이 새 창 응답 없음을 `quit_flush {dirty:true, timeout:true}` 로 알려도 같다) 글을 잃지 않게 한 번은 끝내지 않고 보이며, **30초 안에**(`FORCE_WINDOW`) 다시 끝내기를 누르면 그때는 끝낸다(멈춘 화면에 갇히지 않게 — 몇 시간 전 시간 초과는 세지 않는다). 그 밖 탭은 `beforeunload` 만 보낸다.
//!
//! 묶음 트레이(런처가 주인, `suite_tray_client.rs`)는 넣지 않는다 — 런처는 은퇴 예정이다.
use crate::report::Store;
use crate::tabs::{self, MAIN};
use serde_json::{json, Value};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager,
};

pub const ICON_ID: &str = "main";
pub const MENU_OPEN: &str = "open";
pub const MENU_QUIT: &str = "quit";
pub const MENU_FLOAT_OFF: &str = "float_off";
pub const MENU_FLOAT_ON: &str = "float_on";
/// 트레이 아이콘을 올렸나 — 닫기(X)를 숨김으로 바꿀 수 있는 조건
static ICON_UP: AtomicBool = AtomicBool::new(false);
/// 종료 흐름이 돌고 있다(한 번만) — 끝내지 않기로 하면 다시 내려간다
static QUITTING: AtomicBool = AtomicBool::new(false);
/// 끝내기로 정했다(`exit` 직전) — 이 뒤 오는 닫기 요청은 막지 않는다
static EXITING: AtomicBool = AtomicBool::new(false);
/// 노트 탭의 저장 끝남 신호를 기다리는 상한(ms) — 넘으면 답 없음(`Flush::Timeout`). 보통은 수십 ms 안에 온다(`docs/껍데기-3차.md`).
pub const FLUSH_WAIT_MAX_MS: u64 = 5000;
/// 확정 단계에서 웹 탭의 마무리 답(`quit_commit`)을 기다리는 상한(ms) — 안 와도 끝낸다
pub const COMMIT_WAIT_MAX_MS: u64 = 2000;
/// 바로 앞 시간 초과로부터 이 안에 다시 끝내기를 누른 것만 '곧바로 다시'다
pub const FORCE_WINDOW: Duration = Duration::from_secs(30);
/// 지난 종료 시도가 답 없음으로 끝난 때(`None` = 그렇지 않았다) — 곧바로 다시 끝내기를 누르면 이번에는 끝낸다
static LAST_TIMEOUT: Mutex<Option<Instant>> = Mutex::new(None);
/// 종료 신호를 받는 탭 웹뷰 이름표들 — 노트(글 저장)·패드(편집 확정)·허브(도구 저장 훅). 각 화면이 `window.__ergoQuit()` 를 달고 `quit_flush {dirty}` 로 답한다(ErgoNote `initShellQuit`·ErgoPad `app.js`·ErgoHub `shellquit.js`). 없으면 저장할 것도 없다고 본다.
const QUIT_TABS: [&str; 3] = ["tab-note", "tab-pad", "tab-hub"];
/// 그 탭이 보내는 종료 신호 종류
const QUIT_ANSWER: &str = "quit_flush";
/// 확정 단계에서 그 탭이 보내는 마무리 끝남 신호
const COMMIT_ANSWER: &str = "quit_commit";

/// 열린 탭에 저장을 밀어 넣게 한 결과
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flush {
    /// 저장이 끝났고 남은 글이 없다(노트 탭이 안 열렸어도)
    Clean,
    /// 저장 안 된 글이 남았다
    Dirty,
    /// 상한 안에 답이 안 왔다
    Timeout,
}

/// 트레이 아이콘을 만든다(주 스레드 — `setup` 에서). 못 만들면 아이콘 없이 계속하고(닫기는 종료가 된다) 까닭을 stderr 에 남긴다.
pub fn start(app: &AppHandle) {
    match build(app) {
        Ok(()) => ICON_UP.store(true, Ordering::SeqCst),
        Err(e) => eprintln!("[ErgoDesigner] 트레이 아이콘을 올리지 못했습니다(닫기는 종료가 됩니다): {e}"),
    }
}

fn build(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, MENU_OPEN, "열기", true, None::<&str>)?;
    let float_off = MenuItem::with_id(app, MENU_FLOAT_OFF, drawbom_core::float::tray::FLOAT_OFF_TEXT, true, None::<&str>)?;
    let float_on = MenuItem::with_id(app, MENU_FLOAT_ON, drawbom_core::float::tray::FLOAT_ON_TEXT, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, "종료", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &float_off, &float_on, &quit])?;
    let mut b = TrayIconBuilder::with_id(ICON_ID)
        .tooltip("ErgoDesigner")
        .menu(&menu)
        .show_menu_on_left_click(false) // 왼쪽 클릭 = 열기, 오른쪽 클릭 = 메뉴
        .on_menu_event(|app, e| on_menu(app, e.id().as_ref()))
        .on_tray_icon_event(|t, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                tabs::raise_main(t.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        b = b.icon(icon.clone());
    }
    b.build(app)?;
    Ok(())
}

/// 트레이 메뉴 한 항목이 하는 일(시험도 이 함수로 누른다)
pub fn on_menu(app: &AppHandle, id: &str) {
    match id {
        MENU_OPEN => tabs::raise_main(app),
        MENU_QUIT => quit(app),
        // 창을 만드는 일이라 메뉴 스레드(메인)에서 하지 않는다 — 윈도에서 멈춘다(허브 플러그인 float.rs)
        MENU_FLOAT_OFF => {
            let h = app.clone();
            std::thread::spawn(move || report_float(ergo_hub_plugin::float::all_off(&h)));
        }
        MENU_FLOAT_ON => {
            let h = app.clone();
            std::thread::spawn(move || report_float(ergo_hub_plugin::float::all_on(&h)));
        }
        _ => {}
    }
}

fn report_float(r: Result<(), String>) {
    if let Err(e) = r {
        eprintln!("[ErgoDesigner] 트레이 메뉴를 적용하지 못했습니다: {e}");
    }
}

pub fn icon_up() -> bool {
    ICON_UP.load(Ordering::SeqCst)
}

/// JSON 값을 허브 설정 창과 같은 규칙으로 참·거짓으로 읽는다(없으면 기본값) — 허브 core `pages::truthy`
fn truthy(v: Option<&Value>, default: bool) -> bool {
    match v {
        None | Some(Value::Null) => default,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

/// 설정 `ui.tray_close`(기본 켬). 허브 자료를 준비하지 못해 설정 상태가 없으면 기본값.
pub fn tray_close_on(app: &AppHandle) -> bool {
    app.try_state::<ergo_hub_plugin::AppState>().is_none_or(|s| truthy(s.ui_snapshot().get("tray_close"), true))
}

/// 창 닫기(X·Alt+F4·닫기 단추) 요청 — 항상 한 번 막고, 숨길 수 있으면 숨기고 아니면 종료 흐름으로 보낸다.
pub fn on_close_requested(app: &AppHandle, api: &tauri::CloseRequestApi) {
    if EXITING.load(Ordering::SeqCst) {
        return; // 끝내기로 정했다 — 막지 않는다. (저장을 기다리는 중의 닫기 요청은 막고 `quit` 가 한 번만 처리한다)
    }
    api.prevent_close();
    crate::state::Persist::flush_in_background(app); // 숨기든 끝내든 지금 모습을 남긴다 — 디스크 동기화는 주 스레드 밖에서(느린 디스크가 닫기를 늦추지 않게, 끝낼 때는 `RunEvent::Exit` 가 마저 쓴다)
    if icon_up() && tray_close_on(app) {
        if let Some(w) = app.get_window(MAIN) {
            let _ = w.hide();
        }
    } else {
        quit(app);
    }
}

/// 이번 종료 시도(`start` 에 시작)를 끝낼지(멈춘 화면에 갇히지 않게) — 이번에도 답이 없고 바로 앞 시도가 답 없음으로 끝난 지 `FORCE_WINDOW` 안일 때만
fn force_exit(result: Flush, last_timeout: Option<Instant>, start: Instant) -> bool {
    result == Flush::Timeout && last_timeout.and_then(|t| start.checked_duration_since(t)).is_some_and(|ago| ago <= FORCE_WINDOW)
}

/// 준비 단계(탭이 저장만 하고 답한 것)의 결과
#[derive(Debug, Clone, PartialEq)]
pub struct Prepared {
    pub result: Flush,
    /// 걸린 ms
    pub ms: f64,
    /// 끝내지 말아야 하는 탭(저장 안 된 것이 있거나 답이 없는 첫 탭의 id — 노트·패드·허브). 저장 안 됨이 답 없음보다 앞선다.
    pub blame: Option<String>,
    /// 그 탭이 알린 이유(없으면 None)
    pub reason: Option<String>,
}

/// 종료·업데이트가 탭에 거는 일 — 두 단계다(ergo-shell 결함 찾기 2회차 지적 1·2·5).
/// ① 준비 `prepare`: 열린 탭 모두에 저장만 시키고 답(깨끗함·저장 안 됨·답 없음)을 모은다. 탭은 사람에게 묻지 않고 하던 일도 멈추지 않는다 — 종료가 접혀도 그대로다.
/// ② 확정 `commit_web`: 준비가 모두 깨끗해 정말 끝낼 때만 — 웹 탭의 마무리 훅(색인 취소 등)을 부른다.
trait Tabs {
    fn prepare(&self) -> Prepared;
    /// 웹 탭의 마무리 훅을 부르고 짧게 기다린다(안 와도 끝낸다)
    fn commit_web(&self);
}

/// 준비 → (깨끗하면) 확정
fn end_tabs(t: &dyn Tabs) -> Prepared {
    let t0 = Instant::now();
    let mut p = t.prepare();
    if p.result == Flush::Clean {
        t.commit_web();
    }
    p.ms = t0.elapsed().as_secs_f64() * 1000.0;
    p
}

/// 탭이 `quit_flush` 로 보낸 답 하나 → (결과, 이유). 없으면 답 없음(`Timeout`) · `dirty:false` 는 깨끗함 · `timeout:true` 는 저장 실패가 아니라 '답이 오지 않음'(허브 탭의 새 창이 한계 안에 응답 없음 —
/// 껍데기 자체의 시간 초과와 같이 한 번은 끝내지 않고 30초 안에 다시 끝내면 끝낸다, R0748 결함 찾기 2회차 1) · 그 밖은 저장 안 됨(`Dirty`, 강제로도 끝내지 않는다)
fn flush_answer(v: Option<&Value>) -> (Flush, Option<String>) {
    let reason = |v: &Value| v["reason"].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
    match v {
        None => (Flush::Timeout, None),
        Some(v) if v["dirty"].as_bool() == Some(false) => (Flush::Clean, None),
        Some(v) if v["timeout"].as_bool() == Some(true) => (Flush::Timeout, reason(v)),
        Some(v) => (Flush::Dirty, reason(v)),
    }
}

/// 탭별 답 → (결과, 끝내지 말아야 하는 첫 탭, 그 이유). 저장 안 됨이 답 없음보다 앞서고, 같은 등급이면 먼저 온 탭.
fn summarize(answers: Vec<(String, Flush, Option<String>)>) -> (Flush, Option<String>, Option<String>) {
    let (mut result, mut blame, mut reason) = (Flush::Clean, None::<String>, None::<String>);
    for (label, r, why) in answers {
        let worse = matches!((result, r), (Flush::Clean, Flush::Dirty | Flush::Timeout) | (Flush::Timeout, Flush::Dirty));
        if worse {
            (result, blame, reason) = (r, label.strip_prefix("tab-").map(str::to_owned), why);
        }
    }
    (result, blame, reason)
}

struct Real<'a>(&'a AppHandle);

impl Tabs for Real<'_> {
    fn prepare(&self) -> Prepared {
        let app = self.0;
        let t0 = Instant::now();
        let mut asked: Vec<String> = vec![];
        for label in tabs::open_labels(app) {
            let Some(wv) = app.get_webview(&label) else { continue };
            if QUIT_TABS.contains(&label.as_str()) {
                // 화면이 아직 안 떠서 `__ergoQuit` 가 없으면 저장할 것도 없다 — 그대로 '남은 것 없음'으로 답한다
                let _ = wv.eval(format!("window.__ergoQuit ? window.__ergoQuit() : window.__ergo.report('{QUIT_ANSWER}', {{ dirty: false, no_app: true }})"));
                asked.push(label);
            } else {
                let _ = wv.eval("window.dispatchEvent(new Event('beforeunload'))");
            }
        }
        let end = t0 + Duration::from_millis(FLUSH_WAIT_MAX_MS); // 상한은 탭마다가 아니라 한 번에
        let store = app.state::<Store>();
        let answers = asked
            .into_iter()
            .map(|label| {
                let (r, why) = flush_answer(store.find_after(&label, QUIT_ANSWER, t0, end.saturating_duration_since(Instant::now())).map(|(_, v)| v).as_ref());
                (label, r, why)
            })
            .collect();
        let (result, blame, reason) = summarize(answers);
        Prepared { result, ms: t0.elapsed().as_secs_f64() * 1000.0, blame, reason }
    }

    fn commit_web(&self) {
        let app = self.0;
        let t0 = Instant::now();
        let mut asked: Vec<String> = vec![];
        for label in tabs::open_labels(app) {
            let (true, Some(wv)) = (QUIT_TABS.contains(&label.as_str()), app.get_webview(&label)) else { continue };
            // 마무리 훅이 없는 탭(노트·패드)은 바로 답한다
            let _ = wv.eval(format!("window.__ergoQuitCommit ? window.__ergoQuitCommit() : window.__ergo.report('{COMMIT_ANSWER}', {{}})"));
            asked.push(label);
        }
        let end = t0 + Duration::from_millis(COMMIT_WAIT_MAX_MS);
        let store = app.state::<Store>();
        for label in asked {
            // 안 와도 끝낸다 — 저장은 준비 단계에서 끝났고, 마무리는 하던 일을 깔끔히 접는 몫이다
            let _ = store.find_after(&label, COMMIT_ANSWER, t0, end.saturating_duration_since(Instant::now()));
        }
    }
}

/// 열린 탭에 저장을 밀어 넣게 하고 답을 모은다(준비 단계). 업데이트가 부른다 — 하던 일을 멈추지 않으니 여러 번 불러도 된다.
pub fn prepare_tabs(app: &AppHandle) -> Prepared {
    Real(app).prepare()
}

/// 정말 끝낼 때(준비가 모두 깨끗한 뒤) — 웹 탭 마무리 훅을 부른다. 업데이트는 교체 스크립트를 띄우기 직전에 부른다.
pub fn finish_tabs(app: &AppHandle) {
    Real(app).commit_web();
}

/// 준비 → (깨끗하면) 확정을 한 번에 → (결과, 걸린 ms). 종료 시험이 쓴다(끝내는 일은 `quit`).
pub fn flush_tabs(app: &AppHandle) -> (Flush, f64) {
    let p = end_tabs(&Real(app));
    (p.result, p.ms)
}

/// 저장은 이미 확인했다 — 지금 끝낸다(업데이트 건네기가 부른다)
pub fn exit_now(app: &AppHandle) {
    EXITING.store(true, Ordering::SeqCst);
    app.exit(0);
}

/// 종료 한 번의 결정 → (결과, 끝낼지, 다음 시도가 볼 '지난 답 없음' 시각). 준비가 깨끗하지 않으면 확정(마무리 훅)은 하지 않는다 — 그 시도는 접히거나 강제로 끝나기 때문이다. 부수 효과는 `Tabs` 로만 한다.
fn decide_end(t: &dyn Tabs, last_timeout: Option<Instant>, start: Instant) -> (Prepared, bool, Option<Instant>) {
    let p = end_tabs(t);
    let forced = force_exit(p.result, last_timeout, start);
    let next = (p.result == Flush::Timeout).then(Instant::now);
    (p, forced, next)
}

/// 종료 — 열린 탭의 저장을 밀어 넣고 끝났으면 끝낸다. 저장 안 된 글이 남았으면(또는 답이 없으면 — 한 번) 끝내지 않고 창과 그 탭을 보인다. 두 번 눌러도 한 번만.
pub fn quit(app: &AppHandle) {
    if QUITTING.swap(true, Ordering::SeqCst) {
        return;
    }
    let h = app.clone();
    std::thread::spawn(move || {
        let start = Instant::now();
        let last = *LAST_TIMEOUT.lock().unwrap_or_else(|e| e.into_inner());
        let (p, forced, next) = decide_end(&Real(&h), last, start);
        *LAST_TIMEOUT.lock().unwrap_or_else(|e| e.into_inner()) = next;
        h.state::<Store>().push("shell", "quit", json!({ "result": format!("{:?}", p.result), "ms": p.ms, "forced": forced, "blame": p.blame, "reason": p.reason }));
        if p.result == Flush::Clean || forced {
            EXITING.store(true, Ordering::SeqCst);
            h.exit(0);
            return;
        }
        QUITTING.store(false, Ordering::SeqCst); // 끝내지 않는다 — 사용자가 저장한 뒤 다시 끝낼 수 있게
        tabs::raise_main(&h);
        let id = p.blame.unwrap_or_else(|| "note".into());
        if let Err(e) = tabs::open_or_show(&h, &id) {
            eprintln!("[ErgoDesigner] {id} 탭을 보이지 못했습니다: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// 지적 2: '곧바로 다시' 는 시각 제한이 있어야 한다 — 몇 시간 전 시간 초과가 이번 시간 초과를 묻지 않고 끝내게 하면 안 된다
    #[test]
    fn flush_answer_kinds() {
        assert_eq!(flush_answer(None), (Flush::Timeout, None));
        assert_eq!(flush_answer(Some(&json!({ "dirty": false }))), (Flush::Clean, None));
        assert_eq!(flush_answer(Some(&json!({ "dirty": true, "reason": "저장 실패" }))), (Flush::Dirty, Some("저장 실패".into())));
        // 새 창이 응답하지 않은 것 — 저장 실패(Dirty)가 아니라 답 없음(Timeout): 두 번째 종료에서 강제 종료할 수 있어야 한다(force_exit)
        let t = flush_answer(Some(&json!({ "dirty": true, "timeout": true, "reason": "새 창 1개가 저장을 마치지 못했습니다" })));
        assert_eq!(t, (Flush::Timeout, Some("새 창 1개가 저장을 마치지 못했습니다".into())));
        assert!(force_exit(t.0, Some(Instant::now()), Instant::now()));
        assert!(!force_exit(flush_answer(Some(&json!({ "dirty": true, "timeout": false }))).0, Some(Instant::now()), Instant::now()));
    }

    #[test]
    fn forced_exit_needs_a_recent_timeout() {
        let t0 = Instant::now();
        let soon = t0 + FORCE_WINDOW / 2;
        let hours_later = t0 + Duration::from_secs(8 * 3600);
        assert!(force_exit(Flush::Timeout, Some(t0), soon), "바로 앞 시도가 방금 시간 초과 — 끝낸다");
        assert!(!force_exit(Flush::Timeout, Some(t0), hours_later), "8시간 전 시간 초과로 묻지 않고 끝냄(저장 안 된 글을 잃을 수 있다)");
        assert!(!force_exit(Flush::Timeout, None, soon), "앞 시도가 없으면 끝내지 않는다");
        assert!(!force_exit(Flush::Dirty, Some(t0), soon), "저장 안 된 글이 있으면 어떤 경우에도 끝내지 않는다");
        assert!(!force_exit(Flush::Timeout, Some(t0 + FORCE_WINDOW * 2), t0), "시계가 거꾸로 가도 끝내지 않는다 — 앞 시도가 이번 시작보다 뒤");
    }

    /// 시험용 탭 묶음 — 어떤 일이 어떤 차례로 불렸는지 적는다
    struct Fake {
        prep: Prepared,
        log: std::cell::RefCell<Vec<&'static str>>,
    }

    impl Fake {
        fn new(result: Flush, blame: Option<&str>) -> Fake {
            let prep = Prepared { result, ms: 0.0, blame: blame.map(str::to_owned), reason: None };
            Fake { prep, log: Default::default() }
        }
    }

    impl Tabs for Fake {
        fn prepare(&self) -> Prepared {
            self.log.borrow_mut().push("prepare");
            self.prep.clone()
        }
        fn commit_web(&self) {
            self.log.borrow_mut().push("commit");
        }
    }

    /// 지적 2: 마무리(탭의 마무리 훅)는 준비가 모두 깨끗해 정말 끝낼 때만 — 다른 탭 때문에 종료가 접혀도 색인 취소가 이미 일어나 있지 않다
    #[test]
    fn finalizing_runs_only_after_a_clean_prepare() {
        let t = Fake::new(Flush::Clean, None);
        let p = end_tabs(&t);
        assert_eq!(p.result, Flush::Clean);
        assert_eq!(*t.log.borrow(), ["prepare", "commit"]);
        for (bad, blame) in [(Flush::Dirty, "pad"), (Flush::Timeout, "hub")] {
            let t = Fake::new(bad, Some(blame));
            let p = end_tabs(&t);
            assert_eq!((p.result, p.blame.as_deref()), (bad, Some(blame)));
            assert_eq!(*t.log.borrow(), ["prepare"], "{bad:?}: 준비가 깨끗하지 않은데 마무리 훅이 불렸다");
        }
    }

    /// 지적 1 의 안전판: 답 없음 한 번은 끝내지 않고(마무리 없음), 30초 안에 또 답이 없으면 끝낸다 — 그때도 마무리는 하지 않는다(답 없는 탭을 또 기다리지 않는다)
    #[test]
    fn timeout_twice_forces_exit_without_finalizing() {
        let t0 = Instant::now();
        let first = Fake::new(Flush::Timeout, Some("hub"));
        let (p, forced, next) = decide_end(&first, None, t0);
        assert_eq!((p.result, forced), (Flush::Timeout, false));
        assert!(next.is_some());
        let second = Fake::new(Flush::Timeout, Some("hub"));
        let (_, forced, _) = decide_end(&second, next, Instant::now());
        assert!(forced, "30초 안에 다시 답 없음 — 끝낸다");
        assert_eq!(*second.log.borrow(), ["prepare"]);
        let clean = Fake::new(Flush::Clean, None);
        let (_, forced, next) = decide_end(&clean, Some(Instant::now()), Instant::now());
        assert!((forced, next) == (false, None), "깨끗하면 강제가 아니고 '지난 답 없음' 도 지운다");
    }

    #[test]
    fn summarize_prefers_dirty_over_timeout_then_first() {
        let a = |l: &str, r: Flush, w: Option<&str>| (l.to_owned(), r, w.map(str::to_owned));
        let (r, b, why) = summarize(vec![a("tab-note", Flush::Clean, None), a("tab-pad", Flush::Timeout, None), a("tab-hub", Flush::Dirty, Some("저장 실패"))]);
        assert_eq!((r, b.as_deref(), why.as_deref()), (Flush::Dirty, Some("hub"), Some("저장 실패")));
        let (r, b, _) = summarize(vec![a("tab-pad", Flush::Timeout, None), a("tab-hub", Flush::Timeout, None)]);
        assert_eq!((r, b.as_deref()), (Flush::Timeout, Some("pad")));
        assert_eq!(summarize(vec![]).0, Flush::Clean);
    }

    #[test]
    fn truthy_matches_hub_settings_page() {
        assert!(truthy(None, true));
        assert!(!truthy(None, false));
        assert!(truthy(Some(&json!(null)), true));
        assert!(!truthy(Some(&json!(false)), true));
        assert!(!truthy(Some(&json!(0)), true)); // 옛 파이썬 판이 적은 0 도 끔
        assert!(!truthy(Some(&json!("")), true));
        assert!(truthy(Some(&json!(1)), false));
    }
}
