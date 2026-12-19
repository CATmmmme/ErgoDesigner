// ErgoPad 설치형(단독판): 패드 화면(`../pad-app/web/`)을 그대로 띄우고, 화면이 부르는 Rust 일은 플러그인 crate(`ergo-pad-plugin`, crates/pad-plugin)에 있다 —
// 문서·편집·저장·인쇄·팩·내 선정기·앱 대표색 명령과 dialog 플러그인 등록(`ergo_pad_plugin::register`). ErgoDesigner 의 패드 탭도 같은 플러그인을 싣는다(R0714).
// 여기 남는 것은 하나뿐인 일들이다: 단일 실행·트레이·묶음 트레이·창 닫기 가로채기 쪽 명령·창에 끌어 놓기·`.odpad` 열기 요청.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// 런처 저장소 본보기 파일(런처 7280831)을 그대로 복사한 것이라 고치지 않는다(약속 v1). 린트 허용 없이 통과한다.
mod suite_tray_client;

use ergo_pad_plugin::brand;
use pad_app::Shared;
use std::path::Path;
use tauri::{AppHandle, Emitter, Manager};

// ---------- 트레이(사용자 2026-11-11 "패드도 노트처럼 트레이로", 본보기 ErgoNote src-tauri/src/main.rs) ----------
// 창 닫기(X·Alt+F4)는 웹(app.js onCloseRequested)이 창을 숨기기만 한다. 트레이: 왼쪽 클릭·메뉴 '열기' = 창 보이기,
// 메뉴 '끝내기' = 웹에 "tray-quit" → 웹이 저장 질문까지 마친 뒤 창을 없애 앱이 끝난다.

/// 숨은·최소화된 창을 보이고 앞으로 가져온다.
fn bring_main_front(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// 사용자가 창을 부른 길(트레이·런처 메뉴 열기·두 번째 실행): 창을 앞으로 가져오고, 저장·숨기기를 기다리는 웹이 그 요청을 뒤집지 않게 "app-activate" 도 보낸다.
fn show_main(app: &AppHandle) {
    bring_main_front(app);
    let _ = app.emit_to("main", "app-activate", ());
    sync_suite_tray(app);
}

/// 웹이 끝내기 중 사용자에게 보일 질문·오류가 생겼을 때 부른다(R0654 결함 7). 끝내기를 뒤집는 "app-activate" 는 보내지 않는다.
#[tauri::command]
fn reveal_main(app: AppHandle) {
    bring_main_front(&app);
    sync_suite_tray(&app);
}

/// 끝내기: 웹이 저장 질문까지 마친 뒤 창을 없애 앱이 끝난다. 자기 트레이 메뉴와 묶음 트레이(런처 메뉴)가 같이 쓴다.
fn quit_main(app: &AppHandle) {
    let _ = app.emit_to("main", "tray-quit", ());
}

/// 자기 트레이 아이콘(id "main")을 만든다. 런처가 이미 있으면 켤 때 만들지 않고(깜박임 없음), 런처가 사라졌을 때 set_own_tray_visible 이 만든다.
fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    let open = MenuItem::with_id(app, "open", "열기", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "끝내기", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &PredefinedMenuItem::separator(app)?, &quit])?;
    let mut b = TrayIconBuilder::with_id("main")
        .tooltip("ErgoPad")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "open" => show_main(app),
            "quit" => quit_main(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = brand::tray_icon(app) {
        b = b.icon(icon); // 대표색을 바꿨으면 그 색으로 합친 아이콘(R0660), 아니면 원래 아이콘
    }
    b.build(app)?;
    Ok(())
}

// ---------- 묶음 트레이(R0654, 약속 v1: ErgoLauncher docs/묶음-트레이.md, 본보기 파일 suite_tray_client.rs 는 그대로 복사) ----------
// 런처가 트레이에 있으면 위 자기 트레이 아이콘("main")을 내리고 런처 아이콘 메뉴 안의 'ErgoPad' 하위 메뉴로 들어간다. 없으면 지금처럼 자기 아이콘이다.
// 열기 = show_main, 끝내기 = quit_main(자기 트레이 메뉴와 같은 함수). 닫기·저장 흐름은 그대로다.

thread_local! {
    // Handle 은 Send 가 아니라 manage 에 못 넣는다 — 메인 스레드에서만 만들고 쓴다.
    static SUITE_TRAY: std::cell::RefCell<Option<suite_tray_client::Handle>> = const { std::cell::RefCell::new(None) };
}

fn suite_info(shown: bool) -> suite_tray_client::AppInfo {
    suite_tray_client::AppInfo { id: "pad".into(), name: "ErgoPad".into(), shown, extras: Vec::new() }
}

/// 런처 메뉴가 읽는 알림판(보임/숨김)을 창의 실제 상태로 맞춘다. 어느 스레드에서 불러도 된다(메인 스레드로 넘긴다).
/// 숨기기는 웹(app.js)이 하므로 웹이 숨긴 뒤·되보인 뒤 `tray_sync` 명령으로 부르고, Rust 가 보이는 길(show_main)은 직접 부른다.
fn sync_suite_tray(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let shown = handle.get_webview_window("main").and_then(|w| w.is_visible().ok()).unwrap_or(false);
        SUITE_TRAY.with(|h| {
            if let Some(h) = h.borrow().as_ref() {
                h.set_info(&suite_info(shown));
            }
        });
    });
}

#[tauri::command]
fn tray_sync(app: AppHandle) {
    sync_suite_tray(&app);
}

/// 런처가 있으면(visible=false) 자기 트레이 아이콘을 내리고, 없으면(true) 올린다. 아이콘이 아직 없으면(켤 때 런처가 있어 안 만들었다) 새로 만든다.
fn set_own_tray_visible(app: &AppHandle, visible: bool) {
    if let Some(t) = app.tray_by_id("main") {
        if visible {
            brand::refresh_tray(app); // 런처가 주인인 동안 색이 바뀌었을 수 있다(R0660 W3) — 보이기 전에 지금 색으로
        }
        let _ = t.set_visible(visible);
    } else if visible && let Err(e) = setup_tray(app) {
        eprintln!("트레이 아이콘을 만들지 못했습니다: {e}");
    }
}

/// 메인 스레드(setup)에서 한 번. 숨은 알림 창과 2초 확인 타이머를 만든다. 돌려주는 값: 켠 때 런처가 이미 있는가(시작 실패 = false, 자기 아이콘을 쓴다).
fn setup_suite_tray(app: &AppHandle) -> bool {
    let handle = app.clone();
    let started = suite_tray_client::start(&suite_info(true), move |e| match e {
        suite_tray_client::Event::Open => show_main(&handle),
        suite_tray_client::Event::Quit => quit_main(&handle),
        suite_tray_client::Event::Extra(_) => {} // 추가 메뉴 없음
        suite_tray_client::Event::HostChanged(present) => set_own_tray_visible(&handle, !present),
    });
    match started {
        Ok(h) => {
            // 켠 때 이미 있던 런처는 HostChanged 로 오지 않는다 — host_present() 로 읽는다.
            let present = h.host_present();
            SUITE_TRAY.with(|slot| *slot.borrow_mut() = Some(h));
            present
        }
        Err(e) => {
            eprintln!("묶음 트레이를 시작하지 못했습니다(자기 트레이 아이콘만 씁니다): {e}");
            false
        }
    }
}

/// 두 번째 실행의 인자를 열린 창으로 넘긴다: 열기 결과를 대기열에 쌓고 "새 결과 있음"만 알린 뒤 창을 앞으로.
/// 알림을 놓쳐도(웹이 구독 전) 대기열에 남아 웹이 준비되면 가져간다.
fn second_instance(app: &AppHandle, args: Vec<String>, cwd: String) {
    show_main(app);
    if app.state::<Shared>().lock().is_ok_and(|mut docs| docs.queue_args(&args, Path::new(&cwd))) {
        let _ = app.emit("doc-pending", ());
    }
}

fn main() {
    // ErgoDesigner(통합 앱)가 켜져 있으면 단독판은 켜지 않고 그 패드 탭으로 넘긴다 — 자기 단일 인스턴스보다 먼저(R0714, 사용자 2026-11-30)
    if ergo_common::designer::defer_to_running("pad") {
        return;
    }
    let mut builder = tauri::Builder::default();
    // index.html 은 W3-A1 소유. C2 머리띠 등록 스크립트·밝게 시작 글은 네이티브 초기화에 동봉한다(모든 창 — 인쇄 창 포함).
    for script in ergo_pad_plugin::init_scripts() {
        builder = builder.append_invoke_initialization_script(script);
    }
    let builder = builder
        // 단일 인스턴스는 다른 플러그인보다 먼저 등록한다(플러그인 문서).
        .plugin(tauri_plugin_single_instance::init(second_instance))
        // 창에 파일을 끌어 놓으면 `.odpad`·`.mdproj` 를 열기 대기열에 쌓는다(두 번째 실행과 같은 Rust 쪽 길). 웹의 HTML5 끌어 놓기는 쓰지 않는다.
        .on_window_event(|window, event| {
            // 창이 초점을 받을 때 대표색 파일이 바뀌었으면 다시 읽는다(런처·다른 창이 고쳤을 수 있다, R0660).
            if let tauri::WindowEvent::Focused(true) = event
                && window.label() == "main"
            {
                brand::on_focus(window.app_handle());
            }
            if let tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = event
                && window.label() == "main"
            {
                // 팩(.odpack 파일·그것이 든 폴더)이 놓이면 한 번에 넣는다 — 한꺼번에 여러 개를 놓아도 확인은 한 번.
                if ergo_pad_plugin::import_dropped_packs(window, paths) {
                    return;
                }
                if let Ok(mut docs) = window.state::<Shared>().lock()
                    && docs.queue_dropped(paths)
                {
                    drop(docs);
                    let _ = window.emit("doc-pending", ());
                }
            }
        });
    let run = ergo_pad_plugin::register(builder, ergo_pad_plugin::Options { browser_args: Some(ergo_pad_plugin::WEBVIEW_ARGS), ..ergo_pad_plugin::Options::new("", std::env::args().collect()) })
        .invoke_handler(tauri::generate_handler![tray_sync, reveal_main])
        .setup(|app| {
            // 런처가 이미 있으면 자기 아이콘을 만들지 않는다(올렸다 내리면 깜박인다).
            let launcher_present = setup_suite_tray(app.handle());
            if !launcher_present {
                setup_tray(app.handle())?;
            }
            Ok(())
        })
        .build(tauri::generate_context!());
    match run {
        // 셀렉터는 프로세스 안 wasm 이라 앱 종료 때 끌 것이 없다.
        Ok(app) => app.run(|_, _| {}),
        Err(e) => {
            eprintln!("ErgoPad를 시작하지 못했습니다: {e}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_hidden_own_tray_is_repainted_when_it_comes_back() {
        // W3: 런처가 트레이 주인인 동안 색이 바뀌면 숨겨 둔 자기 트레이 아이콘이 옛 색이다 — 다시 보일 때(set_own_tray_visible) 지금 색으로 칠한다.
        let main = include_str!("main.rs");
        let body = &main[main.find("fn set_own_tray_visible").unwrap()..];
        let body = &body[..body.find("\n}\n").unwrap()];
        let repaint = body.find("brand::refresh_tray").expect("다시 보일 때 트레이를 다시 칠하지 않는다");
        let show = body.find("set_visible(visible)").unwrap();
        assert!(repaint < show, "보이기 전에 칠한다");
    }

    /// 플러그인이 계산하는 자료 폴더 이름(`IDENTIFIER`)은 옛 단독판 앱 식별자와 같아야 한다 — 다르면 사용자 자료 폴더가 바뀐다.
    #[test]
    fn plugin_identifier_is_the_app_identifier() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["identifier"], ergo_pad_plugin::IDENTIFIER);
    }

    /// 단독판 화면 CSP 와 플러그인이 내는 `CSP` 는 같은 글 — ErgoDesigner 가 패드 화면 응답에 쓰는 글이 단독판과 어긋나지 않게.
    #[test]
    fn plugin_csp_is_the_standalone_csp() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["app"]["security"]["csp"], ergo_pad_plugin::CSP);
    }

    /// 단독판 창은 WebView2 에 WebRTC 의 비프록시 UDP 를 막는 인자를 준다(교재 틀 안 스크립트가 STUN 으로 바깥에 패킷을 못 보내게) — 인쇄 창도 같은 인자를 써야 하므로 플러그인 상수와 같은 글이어야 한다.
    #[test]
    fn standalone_window_blocks_webrtc_udp() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["app"]["windows"][0]["additionalBrowserArgs"], ergo_pad_plugin::WEBVIEW_ARGS);
        for flag in ["--webrtc-ip-handling-policy=disable_non_proxied_udp", "--force-webrtc-ip-handling-policy=disable_non_proxied_udp"] {
            assert!(ergo_pad_plugin::WEBVIEW_ARGS.split(' ').any(|a| a == flag), "{flag}");
        }
        assert!(ergo_pad_plugin::WEBVIEW_ARGS.contains("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection"), "wry 기본 인자를 덮어쓰므로 다시 적는다");
    }
}
