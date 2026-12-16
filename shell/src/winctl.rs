//! 창 단추·끌기(R0714 2차) — 틀 없는 창(`decorations: false`)이라 막대(`bar.html`)가 제목 줄이다. 막대 웹뷰만 이 명령들을 부른다(capabilities/bar.json).
//! 끌기·두 번 누르기 최대화는 허브 `src-tauri/src/windrag.rs`(R0664)와 같다: Tauri `start_dragging`(tao `handle_os_dragging`)은 쓰지 않는다 — tao 는 자기 `dragging` 표시가
//! 이미 참이면 요청을 영영 무시하고 그 표시는 윈도가 `WM_EXITSIZEMOVE` 를 보낼 때만 거짓이 된다(tao 0.37.3 `window.rs` 485·`event_loop.rs` 977). 여기는 남는 표시 없이
//! 그때그때 커서 자리를 읽어 `WM_NCLBUTTONDOWN(HTCAPTION)` 만 보낸다. 전체화면 중에는 끌기·최대화를 하지 않는다.
//! 창 단추 최소화·닫기는 같은 막대가 부른다 — 닫기는 `Window::close` 라 `CloseRequested`(트레이로 숨기기·종료 흐름, `tray.rs`)를 그대로 탄다.
use tauri::Window;

/// 전체화면이면 끌기·최대화를 무시한다(모르면 무시하지 않는다)
fn blocked(window: &Window) -> bool {
    window.is_fullscreen().unwrap_or(false)
}

/// 화면 좌표 → `WM_NCLBUTTONDOWN` 의 lparam(`MAKELPARAM`: 아래 16비트 x · 위 16비트 y, 각각 부호 있는 16비트 — 음수 좌표는 주 모니터 왼쪽·위의 보조 모니터).
/// 16비트를 넘는 좌표는 윈도 `POINTS` 처럼 잘린다.
#[cfg(any(windows, test))]
fn pack_screen_point(x: i32, y: i32) -> isize {
    ((u32::from(y as i16 as u16) << 16) | u32::from(x as i16 as u16)) as isize
}

/// 지금 커서 자리에서 창 이동 고리를 시작한다 — 막대가 왼쪽 단추를 누른 그 순간(`mousedown`)에 부른다. 명령은 화면 스레드에서 돈다(`ReleaseCapture` 가 그 스레드 몫).
#[cfg(windows)]
fn start(window: &Window) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{HWND, POINT};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, PostMessageW, HTCAPTION, WM_NCLBUTTONDOWN};

    let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as HWND;
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: `at` 는 이 함수 안의 유효한 POINT, hwnd 는 이 창의 것. 보내는 lparam 은 좌표 값이지 포인터가 아니다.
    unsafe {
        if GetCursorPos(&mut at) == 0 {
            return Err("커서 자리를 읽지 못했습니다".to_string());
        }
        ReleaseCapture();
        if PostMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, pack_screen_point(at.x, at.y)) == 0 {
            return Err("창 끌기를 시작하지 못했습니다".to_string());
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn start(window: &Window) -> Result<(), String> {
    window.start_dragging().map_err(|e| e.to_string())
}

/// 창 끌기 시작(막대의 빈 곳을 눌렀을 때)
#[tauri::command]
pub fn win_drag(window: Window) -> Result<(), String> {
    if blocked(&window) {
        return Ok(());
    }
    start(&window)
}

/// 두 번 누르기·최대화 단추 — 최대화 ↔ 이전 크기. Tauri `internal_toggle_maximize`(tauri-2.12.5 `window/plugin.rs`)와 같은 규칙: 크기를 바꿀 수 있는 창만, 최대화할 수 있을 때만
#[tauri::command]
pub fn win_toggle_max(window: Window) -> Result<(), String> {
    if blocked(&window) || !window.is_resizable().map_err(|e| e.to_string())? {
        return Ok(());
    }
    if crate::tabs::zoomed(&window) {
        // tao 의 최대화 표시가 꺼진 채 창만 최대화였으면 `unmaximize` 는 표시가 그대로라 아무 일도 안 한다 — 윈도에 직접 복원을 청한다.
        // 풀리는 자리·크기는 윈도의 되돌림 자리를 따른다(`state::restore` 가 최대화로 되살릴 때 기억한 보통 자리·크기로 걸어 둔다).
        if window.is_maximized().map_err(|e| e.to_string())? {
            window.unmaximize().map_err(|e| e.to_string())?;
        } else {
            restore_zoomed(&window);
        }
        Ok(())
    } else if window.is_maximizable().map_err(|e| e.to_string())? {
        window.maximize().map_err(|e| e.to_string())
    } else {
        Ok(())
    }
}

#[cfg(windows)]
fn restore_zoomed(window: &Window) {
    if let Ok(h) = window.hwnd() {
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::ShowWindow(h.0 as _, windows_sys::Win32::UI::WindowsAndMessaging::SW_RESTORE) };
    }
}

#[cfg(not(windows))]
fn restore_zoomed(_: &Window) {}

#[tauri::command]
pub fn win_minimize(window: Window) -> Result<(), String> {
    window.minimize().map_err(|e| e.to_string())
}

/// 닫기 단추 — `CloseRequested` 를 낸다(트레이로 숨길지 끝낼지는 `tray::on_close_requested` 가 정한다)
#[tauri::command]
pub fn win_close(window: Window) -> Result<(), String> {
    window.close().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_positive_negative_and_edges() {
        assert_eq!(pack_screen_point(100, 200), (200 << 16) | 100);
        assert_eq!(pack_screen_point(0, 0), 0);
        // 주 모니터 왼쪽·위에 붙은 보조 모니터 — 음수는 16비트 보수로 들어가고 윈도가 부호 있는 16비트로 읽는다
        let lp = pack_screen_point(-1920, -300);
        assert_eq!((lp & 0xFFFF) as u16 as i16, -1920);
        assert_eq!(((lp >> 16) & 0xFFFF) as u16 as i16, -300);
        assert_eq!(pack_screen_point(-1, -1), 0xFFFF_FFFF);
        assert_eq!(pack_screen_point(-1, 0), 0xFFFF);
        assert_eq!(pack_screen_point(0, -1), 0xFFFF_0000);
        assert_eq!(pack_screen_point(32767, -32768), 0x8000_7FFF);
    }
}
