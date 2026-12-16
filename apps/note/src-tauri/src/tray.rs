// 트레이·묶음 트레이·끝내기 답 기다리기·대표색 아이콘(데스크톱 전용 — lib.rs 에서 `#[cfg(desktop)] mod tray;` 로 모듈째 가린다).
// lib.rs 에서 옮겨 왔다(슬롭 정리 10) — 동작은 그대로. 묶음 트레이 클라이언트 본보기(suite_tray_client.rs)·대표색 약속(app_colors)은 orca-ui 공용 crate(ergo-common)의 것이라 여기서 고치지 않는다.
use crate::suite_tray_client;
use ergo_note_plugin::{app_colors, note_color};
use tauri::{Emitter, Manager};

// ---------- 트레이(사용자 2026-10-25 "트레이아이콘 기능도 추가해줘") ----------
// 창 닫기(X·Alt+F4)는 막고 웹에 "app-close" 를 보낸다 — 웹(ui/tray.js)이 저장을 밀어 넣고 창을 숨긴다.
// 트레이: 왼쪽 클릭 = 창 보이기, 메뉴 = 열기 / 동기화 지금("tray-sync") / 끝내기("tray-quit" → 웹이 저장 뒤 app_quit).
// 묶음 트레이(R0654): 런처가 트레이에 있으면 자기 아이콘을 내리고 런처 아이콘 메뉴 안 하위 메뉴로 들어간다 — 같은 열기·동기화·끝내기 함수를 부른다. 런처가 없으면 지금처럼 자기 아이콘.

pub fn show_main(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    // 저장 대기 중인 닫기·끝내기가 이 요청을 뒤집지 않게 웹에 알린다(ui/tray.js)
    let _ = app.emit_to("main", "app-activate", ());
    suite_refresh(app);
}

/// 트레이 '동기화 지금' — 웹이 동기화를 돌린다(트레이 메뉴와 런처 하위 메뉴가 같이 부른다)
fn tray_sync(app: &tauri::AppHandle) {
    let _ = app.emit_to("main", "tray-sync", ());
}

/// 웹이 정해진 시간 안에 끝내기에 답했는지 센다(R0654 결함 찾기 노트 4): 보낸 번호와 웹이 답한 번호.
/// 웹이 아직 듣기 전이거나 스크립트가 죽어 있으면 답이 없어서, 끝내기가 말없이 사라지지 않고 창이 보인다.
struct QuitWait {
    sent: std::sync::atomic::AtomicU64,
    acked: std::sync::atomic::AtomicU64,
}

impl QuitWait {
    const fn new() -> Self {
        Self { sent: std::sync::atomic::AtomicU64::new(0), acked: std::sync::atomic::AtomicU64::new(0) }
    }
    /// 끝내기를 보낼 때 — 이 끝내기의 번호
    fn request(&self) -> u64 {
        self.sent.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1
    }
    /// 웹이 답할 때 — 지금까지 보낸 것을 모두 답한 것으로 친다. 답 없던 끝내기가 있었으면 true(웹이 듣기 전에 온 것을 이어받는 데 쓴다)
    fn ack(&self) -> bool {
        let sent = self.sent.load(std::sync::atomic::Ordering::SeqCst);
        self.acked.swap(sent, std::sync::atomic::Ordering::SeqCst) < sent
    }
    /// 시간 초과 — 이 번호까지를 끝난 것으로 접는다. 아직 답이 없었으면 true(= 창을 보인다).
    /// 접어 두므로 뒤늦게 귀를 단 웹의 `ack` 가 이것을 이어받아 예고 없이 앱을 끝내지 않는다(R0654 2회차 노트 1)
    fn give_up(&self, n: u64) -> bool {
        self.acked.fetch_max(n, std::sync::atomic::Ordering::SeqCst) < n
    }
}

static QUIT_WAIT: QuitWait = QuitWait::new();
/// 끝내기를 보낸 뒤 웹이 듣고 있다고 답하기를 기다리는 시간 — 지나면 창을 보인다(저장 안 된 글을 버리며 끝내지는 않는다)
const QUIT_REPLY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// 트레이 '끝내기' — 웹이 저장한 뒤 app_quit 을 부른다(트레이 메뉴와 런처 하위 메뉴가 같이 부른다).
/// 웹이 `tray_quit_ack` 로 답하지 않으면 정해진 시간 뒤 창을 보인다.
fn tray_quit(app: &tauri::AppHandle) {
    let n = QUIT_WAIT.request();
    let _ = app.emit_to("main", "tray-quit", ());
    let a = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(QUIT_REPLY_TIMEOUT);
        if QUIT_WAIT.give_up(n) {
            show_main(&a);
        }
    });
}

/// 웹이 끝내기를 들었다고(또는 귀를 단 직후 물어) 답한다. 답 없던 끝내기가 있었으면 true
#[tauri::command]
pub fn tray_quit_ack() -> bool {
    QUIT_WAIT.ack()
}

// ---------- 묶음 트레이(R0654, 약속 v1: ErgoLauncher docs/묶음-트레이.md) ----------
const SUITE_NAME: &str = "ErgoNote";

thread_local! {
    /// 메인 스레드에서만 만지는 `Handle` — `Send` 가 아니라서 `manage` 가 아니라 thread_local 에 둔다
    static SUITE: std::cell::RefCell<Option<suite_tray_client::Handle>> = const { std::cell::RefCell::new(None) };
    /// 웹이 보낸 마지막 툴팁 글(동기화 진행) — 런처 메뉴의 보이는 이름에 싣는다
    static SUITE_TIP: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// 런처 메뉴에 보일 이름: 기본 글이면 `ErgoNote`, 상태가 붙었으면 `ErgoNote — <상태>`(런처 안에서는 툴팁이 안 보인다).
fn suite_name(tip: &str) -> String {
    let status = tip.strip_prefix(SUITE_NAME).unwrap_or(tip).trim_matches(|c: char| c.is_whitespace() || c == '·');
    if status.is_empty() {
        SUITE_NAME.to_string()
    } else {
        format!("{SUITE_NAME} — {status}")
    }
}

fn suite_info(shown: bool, tip: &str) -> suite_tray_client::AppInfo {
    suite_tray_client::AppInfo { id: "note".into(), name: suite_name(tip), shown, extras: vec!["동기화 지금".into()] }
}

fn main_shown(app: &tauri::AppHandle) -> bool {
    app.get_webview_window("main").and_then(|w| w.is_visible().ok()).unwrap_or(false)
}

/// 창이 보이는지·툴팁 글이 바뀐 것을 런처 메뉴가 읽는 알림판에 알린다. 어느 스레드에서든 부를 수 있다.
fn suite_refresh(app: &tauri::AppHandle) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || suite_set_info(&a));
}

/// 메인 스레드 전용
pub fn suite_set_info(app: &tauri::AppHandle) {
    let info = suite_info(main_shown(app), &SUITE_TIP.with(|t| t.borrow().clone()));
    SUITE.with(|s| {
        if let Some(handle) = s.borrow().as_ref() {
            handle.set_info(&info);
        }
    });
}

/// 런처가 있고 없음에 따라 자기 트레이 아이콘을 어떻게 할지
#[derive(Debug, PartialEq, Eq)]
pub enum TrayAction {
    /// 아이콘이 없는데 런처도 없다 — 새로 만든다
    Create,
    /// 아이콘이 내려가 있는데 런처가 사라졌다 — 다시 올린다
    Show,
    /// 아이콘이 있는데 런처가 생겼다 — 내린다
    Hide,
    /// 할 일 없음(런처가 있어 아이콘을 아예 만들지 않은 채 그대로, 또는 이미 맞음)
    Nothing,
}

/// 켤 때는 `tray_exists = false` — 런처가 이미 있으면 아이콘을 만들지 않아 올렸다 내리는 깜박임이 없다(R0654 결함 찾기 노트 7)
pub fn tray_action(host_present: bool, tray_exists: bool) -> TrayAction {
    match (host_present, tray_exists) {
        (false, false) => TrayAction::Create,
        (false, true) => TrayAction::Show,
        (true, true) => TrayAction::Hide,
        (true, false) => TrayAction::Nothing,
    }
}

/// 런처가 트레이에 있으면(true) 자기 트레이 아이콘을 내리고, 없으면(false) 다시 올린다(아이콘이 아직 없으면 만든다).
fn tray_set_hidden_by_host(app: &tauri::AppHandle, host_present: bool) {
    let existing = app.tray_by_id("main");
    match tray_action(host_present, existing.is_some()) {
        TrayAction::Create => {
            if let Err(e) = setup_tray(app) {
                eprintln!("트레이 아이콘을 만들지 못했어요: {e}");
            }
        }
        TrayAction::Show => {
            if let Some(t) = existing {
                let _ = t.set_visible(true);
                // 런처가 트레이에 있는 동안 바뀐 대표색을 이제야 칠한다
                if let Some(icon) = tray_icon_now(app) {
                    let _ = t.set_icon(Some(icon));
                }
            }
        }
        TrayAction::Hide => {
            if let Some(t) = existing {
                let _ = t.set_visible(false);
            }
        }
        TrayAction::Nothing => {}
    }
}

/// 메인 스레드(setup)에서 한 번. 켤 때 런처가 있는지(`host_present`)를 돌려준다 — 못 열었으면 false(자기 트레이로 계속 돈다).
pub fn setup_suite_tray(app: &tauri::App) -> bool {
    use suite_tray_client::Event;
    let h = app.handle().clone();
    let on_event = {
        let h = h.clone();
        move |e: Event| match e {
            Event::Open => show_main(&h),
            Event::Quit => tray_quit(&h),
            Event::Extra(0) => tray_sync(&h),
            Event::Extra(_) => {}
            Event::HostChanged(present) => tray_set_hidden_by_host(&h, present),
        }
    };
    match suite_tray_client::start(&suite_info(main_shown(&h), SUITE_NAME), on_event) {
        Ok(handle) => {
            let present = handle.host_present();
            SUITE.with(|s| *s.borrow_mut() = Some(handle));
            present
        }
        Err(e) => {
            eprintln!("묶음 트레이를 켜지 못했어요(자기 트레이로 계속): {e}");
            false
        }
    }
}

/// 웹이 창을 숨기거나 보인 뒤 부른다(ui/tray.js) — 런처 메뉴의 보임·숨김 표시를 맞춘다
#[tauri::command]
pub fn suite_tray_refresh(app: tauri::AppHandle) {
    suite_refresh(&app);
}

/// 트레이 툴팁 글 — 웹이 보낸 글이 아직 없으면 앱 이름, 120자까지
fn tray_tooltip_text(tip: &str) -> String {
    if tip.is_empty() { SUITE_NAME.to_string() } else { tip.chars().take(120).collect() }
}

/// 트레이 툴팁(동기화 진행 표시)
#[tauri::command]
pub fn tray_tooltip(app: tauri::AppHandle, text: String) {
    if let Some(t) = app.tray_by_id("main") {
        let _ = t.set_tooltip(Some(tray_tooltip_text(&text)));
    }
    // 런처 안에서는 툴팁이 안 보이니 같은 글을 런처 메뉴의 이름에 싣는다(R0654)
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        SUITE_TIP.with(|t| *t.borrow_mut() = text);
        suite_set_info(&a);
    });
}

/// 런처가 트레이 주인인가(메인 스레드에서만)
fn suite_host_present() -> bool {
    SUITE.with(|s| s.borrow().as_ref().is_some_and(|h| h.host_present()))
}

/// 지금 색의 트레이 아이콘 — 기본색이면 앱 기본 아이콘 그대로
fn tray_icon_now(app: &tauri::AppHandle) -> Option<tauri::image::Image<'static>> {
    let acc = note_color::current_accent(&note_color::color_path().ok()?);
    note_color::tray_icon(&acc).or_else(|| app.default_window_icon().map(|i| i.clone().to_owned()))
}

/// 창 아이콘(과 노트가 트레이 주인일 때 트레이 아이콘)을 지금 색으로 칠한다 — 기본색이면 앱 기본 아이콘으로 되돌린다
pub fn apply_color_icons(app: &tauri::AppHandle) {
    let Ok(path) = note_color::color_path() else { return };
    let acc = note_color::current_accent(&path);
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let (Some(w), Some(icon)) = (a.get_webview_window("main"), note_color::window_icon(&acc).or_else(|| a.default_window_icon().cloned())) {
            let _ = w.set_icon(icon);
        }
        if !suite_host_present() {
            if let (Some(t), Some(icon)) = (a.tray_by_id("main"), note_color::tray_icon(&acc).or_else(|| a.default_window_icon().cloned())) {
                let _ = t.set_icon(Some(icon));
            }
        }
    });
}

/// 창이 초점을 받을 때 — 색 파일 수정 시각이 바뀌었으면(런처에서 고른 색 등) 다시 읽어 아이콘을 칠하고 웹에 알린다
pub fn app_color_on_focus(app: &tauri::AppHandle) {
    let Ok(path) = note_color::color_path() else { return };
    if !app.state::<note_color::ColorState>().changed(app_colors::modified_of(&path)) {
        return;
    }
    apply_color_icons(app);
    let _ = app.emit_to("main", "app-color", note_color::colors_at(&path));
}

pub fn setup_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    let open = MenuItem::with_id(app, "open", "열기", true, None::<&str>)?;
    let sync = MenuItem::with_id(app, "sync", "동기화 지금", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "끝내기", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &sync, &PredefinedMenuItem::separator(app)?, &quit])?;
    let mut b = TrayIconBuilder::with_id("main")
        .tooltip(SUITE_TIP.with(|t| tray_tooltip_text(&t.borrow())))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "open" => show_main(app),
            "sync" => tray_sync(app),
            "quit" => tray_quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = tray_icon_now(app) {
        b = b.icon(icon);
    }
    b.build(app)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suite_name_shows_sync_status_only_when_it_differs_from_default() {
        assert_eq!(suite_name("ErgoNote"), "ErgoNote");
        assert_eq!(suite_name(""), "ErgoNote");
        assert_eq!(suite_name("ErgoNote · 동기화 중 3/10"), "ErgoNote — 동기화 중 3/10");
        assert_eq!(suite_name("동기화 중"), "ErgoNote — 동기화 중");
    }

    #[test]
    fn tray_action_never_creates_icon_when_launcher_already_there() {
        // 켤 때(아이콘 아직 없음): 런처가 있으면 만들지 않고, 없으면 만든다
        assert_eq!(tray_action(true, false), TrayAction::Nothing);
        assert_eq!(tray_action(false, false), TrayAction::Create);
        // 도는 중: 런처가 사라지면 올리고 생기면 내린다
        assert_eq!(tray_action(false, true), TrayAction::Show);
        assert_eq!(tray_action(true, true), TrayAction::Hide);
    }

    #[test]
    fn quit_wait_flags_unanswered_quit_and_hands_it_to_a_late_listener() {
        let q = QuitWait::new();
        let _n = q.request();
        assert!(q.ack()); // 5초 안에 귀를 단 웹이 물으면 답 없던 끝내기가 있었다고 알려 이어받게 한다
        assert!(!q.ack()); // 이미 답함
        let n2 = q.request();
        assert!(q.give_up(n2)); // 답이 없으면 시간 초과가 창을 보이게 하고
        assert!(!q.give_up(n2)); // 같은 끝내기는 두 번 보이지 않는다
    }

    #[test]
    fn quit_wait_timed_out_quit_is_not_taken_over_by_a_late_listener() {
        let q = QuitWait::new();
        let n = q.request();
        assert!(q.give_up(n)); // 5초 지나 창이 보였다
        assert!(!q.ack()); // 뒤늦게 귀를 단 웹이 이어받아 앱을 끝내지 않는다
        let n2 = q.request(); // 보인 창에서 다시 끝내기 — 새 끝내기는 평소대로
        assert!(q.ack());
        assert!(!q.give_up(n2)); // 답했으니 창을 또 보이지 않는다
    }

    #[test]
    fn quit_wait_answered_quit_is_not_shown_on_timeout() {
        let q = QuitWait::new();
        let n = q.request();
        q.ack();
        assert!(!q.give_up(n));
    }

    #[test]
    fn tray_tooltip_text_defaults_to_app_name_and_caps_120() {
        assert_eq!(tray_tooltip_text(""), "ErgoNote");
        assert_eq!(tray_tooltip_text(&"가".repeat(200)).chars().count(), 120);
    }

    #[test]
    fn suite_info_matches_the_launcher_contract() {
        let i = suite_info(false, "ErgoNote");
        assert_eq!(suite_tray_client::encode_title(&i), "v1|note|ErgoNote|hidden|동기화 지금");
        let i = suite_info(true, "ErgoNote · 동기화 중 3/10");
        assert_eq!(suite_tray_client::encode_title(&i), "v1|note|ErgoNote — 동기화 중 3/10|shown|동기화 지금");
    }
}
