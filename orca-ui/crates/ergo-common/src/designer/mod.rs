//! 통합 앱(ErgoDesigner)이 켜져 있으면 단독판 노트·패드·허브가 켜지지 않고 통합 앱의 그 탭으로 넘기는 길 (R0714, 사용자 2026-11-30).
//!
//! 새 표지를 만들지 않고 통합 앱이 이미 쓰는 `tauri-plugin-single-instance` 2.5.5(식별자 `app.ergo.designer`, `semver` 기능 없음)의 길을 바깥 프로세스가 그대로 따라간다.
//! 소스(`tauri-plugin-single-instance-2.5.5/src/platform_impl/`)에서 읽은 약속:
//! - **윈도**: 이름 붙은 뮤텍스 `<식별자>-sim`(세션 로컬) 이 있으면 켜져 있다. 인자는 창 클래스 `<식별자>-sic`·창 이름 `<식별자>-siw` 인 보이지 않는 창에
//!   `WM_COPYDATA`(`dwData` = 1543, 데이터 = 현재 폴더와 인자를 NUL 로 이어 붙인 UTF-8, 끝에 NUL 없음)로 보낸다 — 받는 쪽 콜백이 `(argv, cwd)` 를 받는다.
//! - **리눅스**: 세션 D-Bus 의 이름 `<식별자>.SingleInstance` 가 있으면 켜져 있다. 인자는 경로 `/<식별자의 . 을 / 로, - 를 _ 로>/SingleInstance`
//!   인터페이스 `org.SingleInstance.DBus` 의 메서드 `ExecuteCallback(as argv, s cwd)` 로 보낸다. D-Bus 는 std 만으로 직접 말한다(`dbus.rs`).
//! - 그 밖(맥·안드로이드): 아무것도 안 한다 — [`running`] 은 늘 거짓이라 단독판이 그대로 켜진다.
//!
//! 통합 앱이 할 일은 없다 — 이미 single-instance 를 쓰고 있어서 [`running`] 이 참이 된다. 콜백이 `--tab <id>`(id ∈ `note`·`pad`·`hub`)를 알아보고 그 탭을 앞으로 띄우기만 하면 된다
//! (콜백 인자는 `[<단독판 exe 경로>, "--tab", "<id>"]`).
//!
//! 확인(2026-11-30): 지어낸 상대(examples/fake_peer)로 리눅스·윈도(가상 머신)에서, 진짜 ErgoDesigner(tauri-plugin-single-instance 2.5.5)로 리눅스(Xvfb)·윈도(가상 머신)에서 `running`·`forward`·`defer_to_running` 이 맞았다.
//!
//! 규칙: 통합 앱이 켜진 PC 에서 단독판은 켜지지 않는다. 환경 변수 `ERGO_ALLOW_STANDALONE`(아무 값)이 있으면 막지 않는다 — 두 앱을 나란히 재는 시험용.
#[cfg(target_os = "linux")]
mod dbus;
#[cfg(windows)]
mod win;

/// 통합 앱의 식별자(`tauri.conf.json` `identifier`) — single-instance 가 이름을 만드는 밑.
pub const IDENTIFIER: &str = "app.ergo.designer";

/// 알림 글(넘기기에 실패했을 때).
pub const RUNNING_MSG: &str = "ErgoDesigner 가 켜져 있습니다";

/// 통합 앱이 켜져 있는가.
pub fn running() -> bool {
    running_as(IDENTIFIER)
}

/// 통합 앱에 `--tab <tab>` 을 넘겨 그 탭을 앞으로 띄우게 한다. 받아 갔으면 참(받는 쪽 콜백이 끝난 뒤 돌아온다 — 시간 한도 10초).
pub fn forward(tab: &str) -> bool {
    forward_to(IDENTIFIER, tab)
}

/// 단독판 시작 맨 앞(자기 single-instance 보다 먼저)에서 부른다. 통합 앱이 켜져 있으면 탭을 넘기고(실패하면 알림 한 번) 참을 돌려준다 — 부른 쪽은 조용히 끝낸다.
/// 꺼져 있거나 `ERGO_ALLOW_STANDALONE` 이 있으면 거짓 — 평소대로 켠다.
pub fn defer_to_running(tab: &str) -> bool {
    if std::env::var_os("ERGO_ALLOW_STANDALONE").is_some() || !running() {
        return false;
    }
    if !forward(tab) {
        notify_running();
    }
    true
}

/// [`running`] 과 같되 식별자를 준다(시험용 — 지어낸 상대는 다른 식별자를 쓴다).
pub fn running_as(identifier: &str) -> bool {
    imp::running(identifier)
}

/// [`forward`] 와 같되 식별자를 준다(시험용).
pub fn forward_to(identifier: &str, tab: &str) -> bool {
    if tab.is_empty() || tab.contains('\0') {
        return false;
    }
    let exe = std::env::args_os().next().map(|a| a.to_string_lossy().into_owned()).unwrap_or_default();
    let cwd = std::env::current_dir().unwrap_or_default().to_string_lossy().into_owned();
    imp::forward(identifier, &[exe, "--tab".into(), tab.into()], &cwd)
}

/// 짧은 알림 — 윈도는 메시지 상자, 리눅스는 `notify-send`(없으면 표준 오류 한 줄).
pub fn notify_running() {
    imp::notify(RUNNING_MSG);
}

#[cfg(target_os = "linux")]
use dbus as imp;
#[cfg(windows)]
use win as imp;

#[cfg(not(any(target_os = "linux", windows)))]
mod imp {
    pub fn running(_identifier: &str) -> bool {
        false
    }
    pub fn forward(_identifier: &str, _argv: &[String], _cwd: &str) -> bool {
        false
    }
    pub fn notify(msg: &str) {
        eprintln!("{msg}");
    }
}
