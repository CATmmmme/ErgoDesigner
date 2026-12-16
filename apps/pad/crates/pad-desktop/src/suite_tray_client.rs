//! Ergo 묶음 트레이 — 앱 쪽 본보기 파일 (약속 v1, 원본 설명: OdysseyLauncher `docs/묶음-트레이.md`).
//!
//! 이 파일 하나를 각 앱 저장소(노트·패드·허브·뷰어)에 **그대로 복사**해 쓴다. 의존은 std 와 windows-sys 0.61.2 뿐이다
//! (`Win32_Foundation`·`Win32_Graphics_Gdi`·`Win32_System_LibraryLoader`·`Win32_UI_WindowsAndMessaging` 기능을 켠다). 윈도 밖에서는 아무것도 안 하는 대용품이 된다.
//! Tauri(tao)·eframe(winit) 어느 쪽이든 **메인 스레드**에서 [`start`] 를 부르면 된다 — 숨은 창을 만들면 그 루프가 이 창의 메시지도 돌려 준다.
//!
//! 앱이 할 일: 런처(주인)가 트레이에 있으면(`HostChanged(true)`·`host_present()`) 자기 트레이 아이콘을 내리고, 없으면(`HostChanged(false)`) 다시 올린다.
//! 창 제목에 앱 상태를 싣는다 — 창을 보이거나 숨길 때마다 `set_info`. 이벤트 `Open`(창 보이고 앞으로)·`Quit`(앱 자기 끝내기 흐름)·`Extra(n)`(추가 메뉴 n 번째)를 받아 한다.
//! 콜백은 메시지 루프 안에서 불린다 — 오래 걸리는 일은 하지 말고 앱의 기존 흐름(창 보이기·끝내기)에 넘긴다. 콜백 안에서 `Handle` 을 버리지 않는다.
//!
//! 약속(제목 꼴)이 `OdysseyLauncher` 의 `src/suite_tray/proto.rs` 에도 같은 것이 한 벌 있다. 약속을 바꾸면 두 곳을 같이 고친다.
#![allow(dead_code)]

pub const MAX_ID_CHARS: usize = 32;
pub const MAX_NAME_CHARS: usize = 60;
pub const MAX_MENU_CHARS: usize = 30;
pub const MAX_EXTRAS: usize = 8;

/// 앱이 알리는 것 — 창 제목(알림판)에 실린다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppInfo {
    /// `note`·`pad`·`viewer`·`hub` (ASCII 영문·숫자·`-`·`_`).
    pub id: String,
    /// 런처 메뉴에 보일 이름.
    pub name: String,
    /// 지금 창이 보이는가.
    pub shown: bool,
    /// 추가 메뉴(0~8개, 번호는 0 부터). `Event::Extra(n)` 의 n.
    pub extras: Vec<String>,
}

/// 앱이 받는 일.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// 창을 보이고 앞으로 가져온다.
    Open,
    /// 앱 자기 끝내기 흐름(저장 질문 포함)을 탄다.
    Quit,
    /// 추가 메뉴 n 번째(0 부터).
    Extra(u8),
    /// 런처(주인)가 생기거나(true) 사라졌다(false). 켠 뒤 처음 확인에서 이미 있었으면 곧 `true` 가 온다.
    HostChanged(bool),
}

fn clean(s: &str, max: usize) -> String {
    s.chars().map(|c| if c == '|' || c.is_control() { ' ' } else { c }).take(max).collect()
}

fn normalized(info: &AppInfo) -> AppInfo {
    let id: String = info.id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(MAX_ID_CHARS).collect();
    let id = if id.is_empty() { "app".to_string() } else { id };
    let name = clean(&info.name, MAX_NAME_CHARS);
    let name = if name.trim().is_empty() { id.clone() } else { name };
    let extras = info
        .extras
        .iter()
        .take(MAX_EXTRAS)
        .map(|e| {
            let e = clean(e, MAX_MENU_CHARS);
            if e.trim().is_empty() {
                "?".to_string()
            } else {
                e
            }
        })
        .collect();
    AppInfo { id, name, shown: info.shown, extras }
}

/// 알림판 글: `v1|<id>|<이름>|<shown|hidden>[|<추가 메뉴>…]`.
pub fn encode_title(info: &AppInfo) -> String {
    let i = normalized(info);
    let mut t = format!("v1|{}|{}|{}", i.id, i.name, if i.shown { "shown" } else { "hidden" });
    for e in &i.extras {
        t.push('|');
        t.push_str(e);
    }
    t
}

/// 알림판 글 읽기(시험·진단용). 틀린 글은 `None`.
pub fn parse_title(title: &str) -> Option<AppInfo> {
    let mut parts = title.split('|');
    if parts.next()? != "v1" {
        return None;
    }
    let id = parts.next()?;
    let name = parts.next()?;
    let shown = match parts.next()? {
        "shown" => true,
        "hidden" => false,
        _ => return None,
    };
    if id.is_empty() || id.chars().count() > MAX_ID_CHARS || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return None;
    }
    Some(normalized(&AppInfo { id: id.to_string(), name: name.to_string(), shown, extras: parts.map(str::to_string).collect() }))
}

fn command_to_event(wparam: usize) -> Option<Event> {
    match wparam {
        0 => Some(Event::Open),
        1 => Some(Event::Quit),
        n if n < 2 + MAX_EXTRAS => Some(Event::Extra((n - 2) as u8)),
        _ => None,
    }
}

#[cfg(windows)]
mod imp {
    use super::{command_to_event, encode_title, AppInfo, Event};
    use std::cell::Cell;
    use std::rc::Rc;
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{GetLastError, HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowW, GetWindowLongPtrW, IsHungAppWindow, KillTimer, PostMessageW, RegisterClassW, RegisterWindowMessageW, SetTimer, SetWindowLongPtrW,
        SetWindowTextW, CREATESTRUCTW, GWLP_USERDATA, WM_APP, WM_CLOSE, WM_NCCREATE, WM_TIMER, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
    };

    const HOST_CLASS: &str = "ErgoSuiteTrayHost";
    const APP_CLASS: &str = "ErgoSuiteTrayApp";
    const COMMAND_MESSAGE: &str = "ErgoSuiteTray.Command";
    const POLL_MS: u32 = 2000;
    const TIMER_ID: usize = 1;
    const WM_CHECK: u32 = WM_APP + 1;
    const ERROR_CLASS_ALREADY_EXISTS: u32 = 1410;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn host_present() -> bool {
        // SAFETY: 끝이 0 인 UTF-16 클래스 이름, 창 제목은 null. `IsHungAppWindow` 는 메시지를 보내지 않아 멈추지 않는다.
        unsafe {
            let host = FindWindowW(wide(HOST_CLASS).as_ptr(), null());
            // 멈춘 런처(응답 없음)는 없는 것으로 친다 — 메뉴를 못 여니 앱이 자기 아이콘을 올려야 숨은 창을 다시 연다.
            !host.is_null() && IsHungAppWindow(host) == 0
        }
    }

    struct State {
        on_event: Box<dyn Fn(Event)>,
        command_message: u32,
        host_seen: Cell<bool>,
    }

    impl State {
        fn emit(&self, e: Event) {
            // 콜백이 패닉해도 창 프로시저(extern "system")를 넘어가 앱이 죽지 않게 한다.
            let _ = catch_unwind(AssertUnwindSafe(|| (self.on_event)(e)));
        }

        fn check(&self) {
            let now = host_present();
            if self.host_seen.replace(now) != now {
                self.emit(Event::HostChanged(now));
            }
        }
    }

    /// 앱 숨은 창 하나. 버리면 창이 없어진다. 만든 스레드(메인 스레드)에서만 쓴다.
    pub struct Handle {
        hwnd: HWND,
        state: *const State,
    }

    /// 숨은 창과 2초 타이머를 만든다. **메인 스레드**에서 부른다. 켠 때의 주인 유무는 `Handle::host_present()` 로 읽고, 그 뒤 바뀔 때만 `HostChanged` 가 온다.
    pub fn start(info: &AppInfo, on_event: impl Fn(Event) + 'static) -> Result<Handle, String> {
        // `host_seen` 은 지금 상태로 시작한다 — 앱이 켠 직후 `host_present()` 로 읽은 답과 같아야, 첫 확인 전에 런처가 사라져도 `HostChanged(false)` 가 간다.
        let state = Rc::into_raw(Rc::new(State { on_event: Box::new(on_event), command_message: register(COMMAND_MESSAGE), host_seen: Cell::new(host_present()) }));
        // SAFETY: 클래스·제목은 끝이 0 인 UTF-16. `state` 는 `WM_NCCREATE` 에서 창에 붙고 `Handle` 이 해제한다.
        unsafe {
            let hinst = GetModuleHandleW(null());
            let class = wide(APP_CLASS);
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(wnd_proc);
            wc.hInstance = hinst;
            wc.lpszClassName = class.as_ptr();
            if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                let e = GetLastError();
                drop(Rc::from_raw(state));
                return Err(format!("창 클래스를 등록하지 못했습니다 (오류 {e})"));
            }
            let title = wide(&encode_title(info));
            let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), title.as_ptr(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), hinst, state as *const _);
            if hwnd.is_null() {
                let e = GetLastError();
                drop(Rc::from_raw(state));
                return Err(format!("숨은 창을 만들지 못했습니다 (오류 {e})"));
            }
            SetTimer(hwnd, TIMER_ID, POLL_MS, None);
            PostMessageW(hwnd, WM_CHECK, 0, 0);
            Ok(Handle { hwnd, state })
        }
    }

    fn register(name: &str) -> u32 {
        // SAFETY: 끝이 0 인 UTF-16 문자열.
        unsafe { RegisterWindowMessageW(wide(name).as_ptr()) }
    }

    impl Handle {
        /// 알림판(창 제목)을 바꾼다 — 창을 보이거나 숨길 때·열린 파일이 바뀔 때 부른다.
        pub fn set_info(&self, info: &AppInfo) {
            // SAFETY: 끝이 0 인 UTF-16 제목. 이 창은 이 스레드 것이다.
            unsafe {
                SetWindowTextW(self.hwnd, wide(&encode_title(info)).as_ptr());
            }
        }

        /// 런처(주인) 창이 지금 있는가 — 켠 직후 아이콘을 올릴지 정할 때 쓴다.
        pub fn host_present(&self) -> bool {
            host_present()
        }

        /// 숨은 창 핸들(진단용).
        pub fn window(&self) -> isize {
            self.hwnd as isize
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: 만든 스레드에서 타이머·창을 없앤 뒤 상자를 돌려받는다(이후 `wnd_proc` 는 불리지 않는다).
            unsafe {
                KillTimer(self.hwnd, TIMER_ID);
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                DestroyWindow(self.hwnd);
                drop(Rc::from_raw(self.state));
            }
        }
    }

    unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        // SAFETY: 윈도가 이 창의 메시지로만 부른다. `GWLP_USERDATA` 는 `start` 가 붙인 `State` 이고 `Handle` 을 버릴 때 0 으로 돌린 뒤에야 해제한다.
        unsafe {
            if msg == WM_NCCREATE {
                let cs = lp as *const CREATESTRUCTW;
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*cs).lpCreateParams as isize);
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            let st = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const State;
            if st.is_null() {
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            // 콜백이 `Handle` 을 버려도(창을 없애고 몫을 돌려받아도) 이 호출이 끝날 때까지 `State` 가 살아 있게 한 몫을 더 쥔다.
            Rc::increment_strong_count(st);
            let st = Rc::from_raw(st);
            if msg == st.command_message {
                if let Some(e) = command_to_event(wp) {
                    st.emit(e); // 모르는 번호는 무시.
                }
                return 0;
            }
            match msg {
                WM_TIMER if wp == TIMER_ID => {
                    st.check();
                    0
                }
                WM_CHECK => {
                    st.check();
                    0
                }
                WM_CLOSE => 0, // 밖에서 닫으라고 해도 이 숨은 창은 앱이 끝날 때까지 남는다.
                _ => DefWindowProcW(hwnd, msg, wp, lp),
            }
        }
    }
}

#[cfg(windows)]
#[allow(unused_imports)]
pub use imp::{start, Handle};

/// 윈도 밖: 아무것도 하지 않는 대용품(앱을 리눅스에서 개발·시험할 때 같은 코드가 빌드되게).
#[cfg(not(windows))]
pub struct Handle(std::marker::PhantomData<*const ()>); // 윈도 쪽처럼 `Send`·`Sync` 가 아니게 — 리눅스에서만 빌드되는 코드를 막는다.

#[cfg(not(windows))]
impl Handle {
    pub fn set_info(&self, _info: &AppInfo) {}
    pub fn host_present(&self) -> bool {
        false
    }
    pub fn window(&self) -> isize {
        0
    }
}

#[cfg(not(windows))]
pub fn start(_info: &AppInfo, _on_event: impl Fn(Event) + 'static) -> Result<Handle, String> {
    Ok(Handle(std::marker::PhantomData))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(id: &str, name: &str, shown: bool, extras: &[&str]) -> AppInfo {
        AppInfo { id: id.into(), name: name.into(), shown, extras: extras.iter().map(|s| s.to_string()).collect() }
    }

    /// `docs/묶음-트레이.md` '시험 값' 표 — `src/suite_tray/proto.rs` 의 시험과 같은 값.
    #[test]
    fn encode_matches_the_documented_values() {
        let long_menu = "나".repeat(40);
        let nine: Vec<String> = (1..=9).map(|n| format!("m{n}")).collect();
        let nine_ref: Vec<&str> = nine.iter().map(String::as_str).collect();
        let cases: Vec<(AppInfo, String)> = vec![
            (info("note", "ErgoNote", false, &["동기화 지금"]), "v1|note|ErgoNote|hidden|동기화 지금".into()),
            (info("viewer", "ErgoViewer — a.dwg", true, &[]), "v1|viewer|ErgoViewer — a.dwg|shown".into()),
            (info("pad", &"가".repeat(70), true, &[]), format!("v1|pad|{}|shown", "가".repeat(60))),
            (info("hub", "허브|둘\n셋\r넷", false, &[]), "v1|hub|허브 둘 셋 넷|hidden".into()),
            (info("pad", "패드", true, &["a|b", &long_menu]), format!("v1|pad|패드|shown|a b|{}", "나".repeat(30))),
            (info("hub", "허브", true, &["하나"]), "v1|hub|허브|shown|하나".into()),
            (info("hub", "허브", true, &["1", "2", "3", "4", "5", "6", "7", "8"]), "v1|hub|허브|shown|1|2|3|4|5|6|7|8".into()),
            (info("hub", "허브", true, &nine_ref), "v1|hub|허브|shown|m1|m2|m3|m4|m5|m6|m7|m8".into()),
            (info("hub", "", true, &[""]), "v1|hub|hub|shown|?".into()),
            (info("한글", "x", true, &[]), "v1|app|x|shown".into()),
        ];
        for (i, want) in cases {
            assert_eq!(encode_title(&i), want, "{i:?}");
            assert_eq!(parse_title(&want), Some(normalized(&i)), "{want}");
        }
    }

    #[test]
    fn parse_rejects_broken_titles() {
        for t in ["", "garbage", "v1", "v1|note", "v1|note|이름", "v1|note|이름|open", "v2|note|이름|shown", "v1||이름|shown", "v1|한글|이름|shown", " v1|note|이름|shown"] {
            assert_eq!(parse_title(t), None, "{t:?}");
        }
    }

    #[test]
    fn command_numbers() {
        assert_eq!(command_to_event(0), Some(Event::Open));
        assert_eq!(command_to_event(1), Some(Event::Quit));
        assert_eq!(command_to_event(2), Some(Event::Extra(0)));
        assert_eq!(command_to_event(9), Some(Event::Extra(7)));
        assert_eq!(command_to_event(10), None);
        assert_eq!(command_to_event(usize::MAX), None);
    }
}
