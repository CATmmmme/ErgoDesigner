//! 윈도: tauri-plugin-single-instance 2.5.5 의 이름 붙은 뮤텍스·보이지 않는 창에 `WM_COPYDATA` 를 보낸다(약속은 `mod.rs`). 직접 FFI — 새 crate 없음.
use std::ffi::c_void;
use std::time::Duration;

type Handle = *mut c_void;

/// 받는 쪽 콜백이 끝나길 기다리는 한도(플러그인 `FORWARD_TIMEOUT_MS`).
const FORWARD_TIMEOUT_MS: u32 = 10_000;
/// 플러그인 `WMCOPYDATA_SINGLE_INSTANCE_DATA_NUL` — 현재 폴더와 인자를 NUL 로 나눈 꼴.
const COPYDATA_NUL: usize = 1543;
const WM_COPYDATA: u32 = 0x004A;
const SYNCHRONIZE: u32 = 0x0010_0000;
const ERROR_ACCESS_DENIED: u32 = 5;
const MB_ICONINFORMATION: u32 = 0x40;

#[repr(C)]
struct CopyData {
    dw_data: usize,
    cb_data: u32,
    lp_data: *const c_void,
}

#[link(name = "kernel32")]
extern "system" {
    fn OpenMutexW(access: u32, inherit: i32, name: *const u16) -> Handle;
    fn CloseHandle(h: Handle) -> i32;
    fn GetLastError() -> u32;
}

#[link(name = "user32")]
extern "system" {
    fn FindWindowW(class: *const u16, window: *const u16) -> Handle;
    fn SendMessageTimeoutW(h: Handle, msg: u32, wparam: usize, lparam: isize, flags: u32, timeout: u32, result: *mut usize) -> isize;
    fn GetWindowThreadProcessId(h: Handle, pid: *mut u32) -> u32;
    fn AllowSetForegroundWindow(pid: u32) -> i32;
    fn MessageBoxW(h: Handle, text: *const u16, caption: *const u16, kind: u32) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn running(identifier: &str) -> bool {
    let name = wide(&format!("{identifier}-sim"));
    unsafe {
        let h = OpenMutexW(SYNCHRONIZE, 0, name.as_ptr());
        if h.is_null() {
            // 통합 앱이 관리자 권한으로 떠 있으면 열기가 거절된다 — 있다는 뜻이다.
            return GetLastError() == ERROR_ACCESS_DENIED;
        }
        CloseHandle(h);
        true
    }
}

pub fn forward(identifier: &str, argv: &[String], cwd: &str) -> bool {
    let class = wide(&format!("{identifier}-sic"));
    let window = wide(&format!("{identifier}-siw"));
    unsafe {
        // 뮤텍스는 있는데 창이 아직 없을 수 있다(막 켜지는 중) — 플러그인처럼 1초까지 기다린다.
        let mut hwnd = std::ptr::null_mut();
        for _ in 0..40 {
            hwnd = FindWindowW(class.as_ptr(), window.as_ptr());
            if !hwnd.is_null() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        if hwnd.is_null() {
            return false;
        }
        // 앞으로 띄우는 권리를 첫 프로세스에 넘긴다(플러그인 두 번째 실행과 같다).
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != 0 {
            AllowSetForegroundWindow(pid);
        }
        let mut data = cwd.to_string();
        for a in argv {
            data.push('\0');
            data.push_str(a);
        }
        let cds = CopyData { dw_data: COPYDATA_NUL, cb_data: data.len() as u32, lp_data: data.as_ptr().cast() };
        SendMessageTimeoutW(hwnd, WM_COPYDATA, 0, &cds as *const CopyData as isize, 0, FORWARD_TIMEOUT_MS, std::ptr::null_mut()) != 0
    }
}

pub fn notify(msg: &str) {
    let (text, caption) = (wide(msg), wide("Ergo"));
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), MB_ICONINFORMATION);
    }
}
