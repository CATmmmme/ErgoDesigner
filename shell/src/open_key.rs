//! 조합키로 디자이너 바로 열기(R0758) — 윈도 전역 단축키(`RegisterHotKey`)와 '윈도를 켤 때 트레이에 함께 켜 두기'(HKCU Run 값).
//! 값의 꼴은 `Ctrl`·`Alt`·`Shift`(이 순서) + `KeyboardEvent.code` 를 `+` 로 이은 글. 값은 이 PC 의 `shell-state.json`(`state.rs` 의 `open_key`)에만 둔다.
//! 윈도 밖과 시험 실행(--bench·--smoke-update·--state-probe)은 아무 키도 등록하지 않는다.
use crate::state::Persist;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

/// `MOD_ALT`·`MOD_CONTROL`·`MOD_SHIFT` 와 같은 값(windows-sys 없이도 검사하려고 여기 둔다)
const ALT: u32 = 1;
const CTRL: u32 = 2;
const SHIFT: u32 = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Chord {
    pub mods: u32,
    pub vk: u32,
}

/// `KeyboardEvent.code` → 윈도 가상 키 — 받는 키만
fn vk(code: &str) -> Option<u32> {
    let one = |rest: &str| match rest.as_bytes() {
        [c] => Some(*c),
        _ => None,
    };
    if let Some(c) = code.strip_prefix("Key").and_then(one) {
        return c.is_ascii_uppercase().then_some(u32::from(c));
    }
    if let Some(c) = code.strip_prefix("Digit").and_then(one) {
        return c.is_ascii_digit().then_some(u32::from(c));
    }
    if let Some(c) = code.strip_prefix("Numpad").and_then(one) {
        return c.is_ascii_digit().then(|| 0x60 + u32::from(c - b'0'));
    }
    if let Some(n) = code.strip_prefix('F').and_then(|r| r.parse::<u32>().ok().filter(|n| (1..=12).contains(n) && n.to_string() == r)) {
        return Some(0x70 + n - 1);
    }
    Some(match code {
        "Space" => 0x20,
        "PageUp" => 0x21,
        "PageDown" => 0x22,
        "End" => 0x23,
        "Home" => 0x24,
        "ArrowLeft" => 0x25,
        "ArrowUp" => 0x26,
        "ArrowRight" => 0x27,
        "ArrowDown" => 0x28,
        "Insert" => 0x2D,
        "Semicolon" => 0xBA,
        "Equal" => 0xBB,
        "Comma" => 0xBC,
        "Minus" => 0xBD,
        "Period" => 0xBE,
        "Slash" => 0xBF,
        "Backquote" => 0xC0,
        "BracketLeft" => 0xDB,
        "Backslash" => 0xDC,
        "BracketRight" => 0xDD,
        "Quote" => 0xDE,
        _ => return None,
    })
}

/// 받는 조합키인지 본다 — 아니면 사용자에게 보일 까닭
pub fn check(value: &str) -> Result<Chord, String> {
    let no = |why: &str| Err(why.to_owned());
    if matches!(value, "Alt+F4" | "Alt+Space" | "Ctrl+Shift+Escape" | "Ctrl+Escape" | "Alt+Escape" | "Alt+Tab" | "Ctrl+Alt+Delete") {
        return no("윈도가 쓰는 조합키라 정할 수 없어요");
    }
    let mut parts: Vec<&str> = value.split('+').collect();
    let code = parts.pop().unwrap_or_default();
    let mut mods = 0;
    let mut rest = parts.as_slice();
    for (name, bit) in [("Ctrl", CTRL), ("Alt", ALT), ("Shift", SHIFT)] {
        if rest.first() == Some(&name) {
            mods |= bit;
            rest = &rest[1..];
        }
    }
    if !rest.is_empty() {
        return no("조합키 꼴이 아니에요");
    }
    let Some(vk) = vk(code) else { return no("조합키에 쓸 수 없는 키예요") };
    if mods == 0 {
        return no("Ctrl 이나 Alt 를 같이 눌러 주세요");
    }
    if mods == SHIFT {
        return no("Shift 만으로는 정할 수 없어요 — Ctrl 이나 Alt 를 같이 눌러 주세요");
    }
    if mods & SHIFT != 0 && code.starts_with("Numpad") {
        return no("Shift 를 누르면 윈도가 숫자판 키를 다른 키로 바꿔 받지 못해요"); // NumLock 이 켜져 있어도 Shift+숫자판은 방향키·End 따위로 온다
    }
    if mods == CTRL && code.strip_prefix("Key").is_some_and(|k| "ACVXZYSFPNOWT".contains(k)) {
        return no("흔히 쓰는 편집 단축키라 정할 수 없어요");
    }
    if taken().any(|t| t == value) {
        return no("디자이너 안에서 이미 쓰는 조합키예요");
    }
    Ok(Chord { mods, vk })
}

/// 디자이너 안에서 쓰는 조합키(값 꼴) — 표는 `open_key_taken.txt`, 앱 코드와 견주는 것은 `test/hotkey_check.mjs`
fn taken() -> impl Iterator<Item = &'static str> {
    include_str!("open_key_taken.txt").lines().filter(|l| !l.starts_with('#')).flat_map(str::split_whitespace)
}

/// 전역 단축키를 걸고 푸는 곳(시험은 가짜를 끼운다)
trait Keys: Send + Sync {
    fn add(&self, id: i32, chord: Chord) -> Result<(), String>;
    fn remove(&self, id: i32);
}

/// 윈도 밖·시험 실행
struct Off;

impl Keys for Off {
    fn add(&self, _: i32, _: Chord) -> Result<(), String> {
        Err("이 실행에서는 조합키를 등록하지 않아요".into())
    }
    fn remove(&self, _: i32) {}
}

#[derive(Default)]
struct Slot {
    /// 지금 듣는 것(등록 번호, 조합키)
    cur: Option<(i32, Chord)>,
    /// 저장된 값이 등록되지 못한 까닭
    error: String,
}

impl Slot {
    /// `next` 로 바꾼다 — 새것을 다른 번호로 먼저 걸고, 저장까지 된 뒤에 앞의 것을 푼다(어디서 실패해도 앞 조합키가 계속 듣는다)
    fn change(&mut self, keys: &dyn Keys, next: Option<Chord>, save: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        let same = next.is_some() && self.cur.map(|c| c.1) == next; // 같은 조합을 두 번 걸면 윈도가 '이미 씀'으로 거절한다
        let new = match next {
            Some(chord) if !same => {
                let id = self.cur.map_or(1, |(id, _)| 3 - id);
                keys.add(id, chord)?;
                Some((id, chord))
            }
            _ => None,
        };
        if let Err(e) = save() {
            if let Some((id, _)) = new {
                keys.remove(id);
            }
            return Err(e);
        }
        if !same {
            if let Some((id, _)) = std::mem::replace(&mut self.cur, new) {
                keys.remove(id);
            }
        }
        self.error.clear();
        Ok(())
    }

    /// 켤 때: 저장된 값을 건다. 실패해도 값은 두고 까닭만 남긴다
    fn start(&mut self, keys: &dyn Keys, saved: &str) {
        if saved.is_empty() {
            return;
        }
        match check(saved).and_then(|chord| keys.add(1, chord).map(|()| chord)) {
            Ok(chord) => self.cur = Some((1, chord)),
            Err(e) => self.error = e,
        }
    }
}

pub struct OpenKey {
    keys: Box<dyn Keys>,
    slot: Mutex<Slot>,
}

/// 켤 때 한 번: `live`(시험 실행이 아님)면 저장된 조합키를 건다. 상태는 늘 앱에 올린다(설정 명령이 읽는다).
pub fn start(app: &AppHandle, live: bool) {
    #[cfg(windows)]
    let keys: Box<dyn Keys> = match live.then(|| win::Thread::spawn(app.clone())).flatten() {
        Some(t) => Box::new(t),
        None => Box::new(Off),
    };
    #[cfg(not(windows))]
    let keys: Box<dyn Keys> = Box::new(Off);
    let mut slot = Slot::default();
    if live && cfg!(windows) {
        slot.start(&*keys, &app.state::<Persist>().open_key());
    }
    app.manage(OpenKey { keys, slot: Mutex::new(slot) });
}

/// 조합키를 바꾸고 저장한다(`""` = 지우기). 받지 않는 값·등록 실패·저장 실패면 그대로 두고 까닭을 낸다.
pub fn set(app: &AppHandle, value: &str) -> Result<(), String> {
    let next = if value.is_empty() { None } else { Some(check(value)?) };
    let st = app.state::<OpenKey>();
    let persist = app.state::<Persist>();
    let mut slot = st.slot.lock().unwrap_or_else(|e| e.into_inner());
    slot.change(&*st.keys, next, || persist.set_open_key(value))
}

pub fn error(app: &AppHandle) -> String {
    app.state::<OpenKey>().slot.lock().unwrap_or_else(|e| e.into_inner()).error.clone()
}

/// 윈도를 켤 때 지금 이 exe 를 함께 켜나(Run 값이 다른 자리를 가리키면 꺼짐 — 체크하면 지금 자리로 다시 쓴다)
pub fn autostart() -> bool {
    #[cfg(windows)]
    return win::autostart();
    #[cfg(not(windows))]
    false
}

/// Run 값을 쓰거나(지금 exe, `--tray`) 그 값만 지운다
pub fn set_autostart(on: bool) -> Result<(), String> {
    #[cfg(windows)]
    return win::set_autostart(on);
    #[cfg(not(windows))]
    {
        let _ = on;
        Err("이 OS 에서는 지원하지 않아요".into())
    }
}

#[cfg(any(windows, test))]
fn run_command(exe: &std::path::Path) -> String {
    format!("\"{}\" --tray", exe.display())
}

#[cfg(any(windows, test))]
fn points_at(run_value: &str, exe: &std::path::Path) -> bool {
    run_value.to_lowercase() == run_command(exe).to_lowercase() // 윈도 경로는 대소문자를 가리지 않는다
}

#[cfg(windows)]
mod win {
    use super::{points_at, run_command, Chord, Keys};
    use std::sync::mpsc;
    use tauri::AppHandle;
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_FILE_NOT_FOUND, ERROR_HOTKEY_ALREADY_REGISTERED, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_APP, WM_HOTKEY, WM_USER};

    enum Req {
        Add(i32, Chord, mpsc::Sender<Result<(), String>>),
        Remove(i32),
    }

    /// 단축키는 건 스레드의 메시지 줄로 온다 — 걸고 푸는 일도 모두 그 스레드가 한다
    pub struct Thread {
        tid: u32,
        tx: mpsc::Sender<Req>,
    }

    impl Thread {
        pub fn spawn(app: AppHandle) -> Option<Thread> {
            let (tx, rx) = mpsc::channel();
            let (ready_tx, ready_rx) = mpsc::channel();
            std::thread::Builder::new().name("open-key".into()).spawn(move || run(&app, &rx, &ready_tx)).ok()?;
            Some(Thread { tid: ready_rx.recv().ok()?, tx })
        }

        fn send(&self, req: Req) -> bool {
            // SAFETY: 포인터를 넘기지 않는다. tid 는 메시지 줄을 만든 뒤 알려 준 그 스레드.
            self.tx.send(req).is_ok() && unsafe { PostThreadMessageW(self.tid, WM_APP, 0, 0) } != 0
        }
    }

    impl Keys for Thread {
        fn add(&self, id: i32, chord: Chord) -> Result<(), String> {
            let (tx, rx) = mpsc::channel();
            let lost = || "조합키를 등록하지 못했어요".to_owned();
            if !self.send(Req::Add(id, chord, tx)) {
                return Err(lost());
            }
            rx.recv().map_err(|_| lost())?
        }

        fn remove(&self, id: i32) {
            self.send(Req::Remove(id));
        }
    }

    fn run(app: &AppHandle, rx: &mpsc::Receiver<Req>, ready: &mpsc::Sender<u32>) {
        // SAFETY: `msg` 는 이 스레드의 유효한 구조체, 창 핸들 없이(null) 이 스레드의 메시지만 다룬다.
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            PeekMessageW(&mut msg, std::ptr::null_mut(), WM_USER, WM_USER, PM_NOREMOVE); // 메시지 줄을 만든 뒤에 알려야 PostThreadMessageW 가 닿는다
            let _ = ready.send(GetCurrentThreadId());
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                if msg.message == WM_HOTKEY {
                    // 앞으로 나올 권리는 스레드가 아니라 프로세스에 있다. 창은 raise_main 이 주 스레드에서 올린다
                    crate::tabs::raise_main(app);
                } else if msg.message == WM_APP {
                    while let Ok(req) = rx.try_recv() {
                        match req {
                            Req::Add(id, chord, reply) => {
                                let done = if RegisterHotKey(std::ptr::null_mut(), id, chord.mods | MOD_NOREPEAT, chord.vk) != 0 {
                                    Ok(())
                                } else {
                                    Err(match GetLastError() {
                                        ERROR_HOTKEY_ALREADY_REGISTERED => "다른 프로그램이 이미 쓰는 조합키예요".to_owned(),
                                        e => format!("조합키를 등록하지 못했어요(윈도 오류 {e})"),
                                    })
                                };
                                let _ = reply.send(done);
                            }
                            Req::Remove(id) => {
                                UnregisterHotKey(std::ptr::null_mut(), id);
                            }
                        }
                    }
                }
            }
        }
    }

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN_NAME: &str = "ErgoDesigner";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    pub fn autostart() -> bool {
        let (key, name) = (wide(RUN_KEY), wide(RUN_NAME));
        let Ok(exe) = std::env::current_exe() else { return false };
        let read = |data: *mut std::ffi::c_void, bytes: &mut u32| {
            // SAFETY: 널로 끝나는 글 둘. data 는 널이거나 `*bytes` 바이트를 담는 버퍼다.
            unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), data, bytes) == ERROR_SUCCESS }
        };
        let mut bytes = 0;
        if !read(std::ptr::null_mut(), &mut bytes) {
            return false;
        }
        let mut data = vec![0u16; (bytes as usize).div_ceil(2)];
        read(data.as_mut_ptr().cast(), &mut bytes) && points_at(String::from_utf16_lossy(&data).trim_end_matches('\0'), &exe)
    }

    pub fn set_autostart(on: bool) -> Result<(), String> {
        let (key, name) = (wide(RUN_KEY), wide(RUN_NAME));
        let code = if on {
            let exe = std::env::current_exe().map_err(|e| format!("실행 파일 자리를 알 수 없어요: {e}"))?;
            let data = wide(&run_command(&exe));
            // SAFETY: 널로 끝나는 글 셋, 마지막 인자는 data 의 바이트 수(널 포함).
            unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, data.as_ptr().cast(), (data.len() * 2) as u32) }
        } else {
            // SAFETY: 널로 끝나는 글 둘.
            match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) } {
                ERROR_FILE_NOT_FOUND => ERROR_SUCCESS,
                code => code,
            }
        };
        if code == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!("시작 프로그램 설정을 바꾸지 못했어요(윈도 오류 {code})"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn accepts_the_codes_of_the_contract() {
        let want = |v: &str, mods, vk| assert_eq!(check(v), Ok(Chord { mods, vk }), "{v}");
        want("Ctrl+Alt+KeyQ", CTRL | ALT, 0x51);
        want("Ctrl+Shift+F9", CTRL | SHIFT, 0x78);
        want("Alt+Digit1", ALT, 0x31);
        want("Ctrl+Alt+Numpad9", CTRL | ALT, 0x69);
        want("Ctrl+Alt+Shift+F12", CTRL | ALT | SHIFT, 0x7B);
        want("Ctrl+Alt+Space", CTRL | ALT, 0x20);
        for code in ["Backquote", "Minus", "Equal", "BracketLeft", "BracketRight", "Backslash", "Semicolon", "Quote", "Comma", "Period", "Slash", "Insert", "Home", "End", "PageUp", "PageDown", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "F1", "KeyA", "KeyZ", "Numpad0"] {
            assert!(vk(code).is_some(), "{code}");
        }
    }

    #[test]
    fn rejects_bad_shapes_and_taken_chords_with_a_reason() {
        for v in [
            "", "KeyD", "F9", "Shift+KeyD", "Alt+Ctrl+KeyD", "Ctrl+Ctrl+KeyD", "Meta+KeyD", "Ctrl+Meta+KeyD", "Ctrl+", "Ctrl+D", "Ctrl+F13", "Ctrl+F0", "Ctrl+F01", "Ctrl+Keyd", "Ctrl+KeyDD", "Ctrl+Tab", "Ctrl+Delete",
            "Alt+F4", "Alt+Space", "Ctrl+Shift+Escape", "Ctrl+KeyA", "Ctrl+KeyC", "Ctrl+KeyV", "Ctrl+KeyX", "Ctrl+KeyZ", "Ctrl+KeyY", "Ctrl+KeyS", "Ctrl+KeyF", "Ctrl+KeyP", "Ctrl+KeyN", "Ctrl+KeyO", "Ctrl+KeyW", "Ctrl+KeyT",
            "Alt+Shift+Numpad9", "Ctrl+Shift+Numpad1",
            // 디자이너 안: 찾기·팔레트 · 패드 · 노트
            "Ctrl+Shift+Period", "Ctrl+KeyK", "Ctrl+Alt+KeyP", "Ctrl+Alt+KeyB", "Ctrl+Alt+KeyE", "Ctrl+Alt+KeyD", "Ctrl+Alt+KeyY", "Ctrl+Alt+KeyJ", "Ctrl+Alt+KeyK", "Ctrl+Alt+KeyM",
            "Ctrl+Alt+Digit0", "Ctrl+Alt+Digit9", "Alt+ArrowLeft", "Alt+ArrowRight", "Ctrl+KeyD", "Ctrl+Shift+ArrowUp", "Ctrl+Shift+ArrowDown",
        ] {
            let why = check(v).expect_err(v);
            assert!(why.chars().any(|c| ('가'..='힣').contains(&c)), "{v}: {why}");
        }
    }

    /// 찾기 단축키를 바꾸면 거절 목록도 같이 바꾼다
    #[test]
    fn the_search_chord_of_page_init_is_rejected() {
        assert!(include_str!("page_init.js").contains("const SEARCH_CHORD = \"ctrl+shift+.\";"));
        assert!(check("Ctrl+Shift+Period").is_err());
    }

    /// 표의 줄이 값 꼴에서 벗어나면 영영 걸리지 않는다
    #[test]
    fn every_entry_of_the_taken_table_has_the_value_shape() {
        assert!(taken().count() > 100);
        for t in taken() {
            let (mods, code) = t.rsplit_once('+').expect(t);
            assert!(["Ctrl", "Alt", "Ctrl+Alt", "Ctrl+Shift", "Alt+Shift", "Ctrl+Alt+Shift"].contains(&mods) && vk(code).is_some(), "{t}");
            assert!(check(t).is_err(), "{t}");
        }
    }

    /// 걸린 것을 (번호, 조합)으로 적는 가짜. `taken` 은 다른 프로그램이 잡은 것
    #[derive(Default)]
    struct Fake {
        on: Arc<Mutex<Vec<(i32, Chord)>>>,
        taken: Option<Chord>,
    }

    impl Keys for Fake {
        fn add(&self, id: i32, chord: Chord) -> Result<(), String> {
            let mut on = self.on.lock().unwrap();
            if self.taken == Some(chord) || on.iter().any(|o| o.0 == id || o.1 == chord) {
                return Err("이미 씀".into());
            }
            on.push((id, chord));
            Ok(())
        }
        fn remove(&self, id: i32) {
            self.on.lock().unwrap().retain(|o| o.0 != id);
        }
    }

    fn listening(f: &Fake) -> Vec<Chord> {
        f.on.lock().unwrap().iter().map(|o| o.1).collect()
    }

    #[test]
    fn the_old_chord_keeps_listening_when_a_change_fails() {
        let (a, b, c) = (check("Ctrl+Alt+KeyQ").unwrap(), check("Ctrl+Alt+KeyW").unwrap(), check("Ctrl+Alt+KeyR").unwrap());
        let keys = Fake { taken: Some(c), ..Fake::default() };
        let mut slot = Slot::default();
        slot.change(&keys, Some(a), || Ok(())).unwrap();
        assert!(slot.change(&keys, Some(c), || panic!("등록이 안 됐는데 저장했다")).is_err());
        assert_eq!(listening(&keys), [a]);
        assert_eq!(slot.change(&keys, Some(b), || Err("디스크".into())), Err("디스크".into()));
        assert_eq!(listening(&keys), [a]);
        slot.change(&keys, Some(a), || Ok(())).unwrap(); // 같은 값을 다시
        assert_eq!(listening(&keys), [a]);
        slot.change(&keys, Some(b), || Ok(())).unwrap();
        slot.change(&keys, Some(a), || Ok(())).unwrap();
        assert_eq!(listening(&keys), [a]);
        assert!(slot.change(&keys, None, || Err("디스크".into())).is_err());
        assert_eq!(listening(&keys), [a]);
        slot.change(&keys, None, || Ok(())).unwrap();
        assert!(listening(&keys).is_empty());
    }

    #[test]
    fn a_failed_registration_at_start_keeps_the_reason_until_a_change_works() {
        let (a, b) = (check("Ctrl+Alt+KeyQ").unwrap(), check("Ctrl+Alt+KeyW").unwrap());
        let keys = Fake { taken: Some(a), ..Fake::default() };
        let mut slot = Slot::default();
        slot.start(&keys, "Ctrl+Alt+KeyQ");
        assert_eq!(slot.error, "이미 씀");
        assert!(listening(&keys).is_empty());
        assert!(slot.change(&keys, Some(a), || Ok(())).is_err());
        assert_eq!(slot.error, "이미 씀");
        slot.change(&keys, Some(b), || Ok(())).unwrap();
        assert_eq!((slot.error.as_str(), listening(&keys)), ("", vec![b]));
    }

    #[test]
    fn the_run_value_quotes_the_exe_and_asks_for_the_tray() {
        let exe = std::path::Path::new(r"C:\Program Files\Ergo\designer\ergo-designer.exe");
        assert_eq!(run_command(exe), r#""C:\Program Files\Ergo\designer\ergo-designer.exe" --tray"#);
        assert!(points_at(r#""c:\program files\ergo\designer\ERGO-DESIGNER.EXE" --tray"#, exe));
        for other in [r#""C:\other\ergo-designer.exe" --tray"#, r#""C:\Program Files\Ergo\designer\ergo-designer.exe""#, ""] {
            assert!(!points_at(other, exe), "{other}");
        }
    }
}
