//! 탐색기 탭 자동화의 진짜 COM·셸 호출(Windows 전용) — 흐름은 `super::open_locked`, 여기는 [`super::TabDriver`] 의 동작 구현만.
//! 원본: drawbom/core/explorer.py 의 `_com_*`·`_shell_tabs_of`·`_uia_*`·`_restore_if_minimized`, 1.44.0 의 `_cabinet_frames`·`_active_tab`·
//! `_tab_window`·`_tab_path`·`_select_item`·`_bring_front`([`super::show::ShowDriver`], R0722).
//!
//! `ShowDriver` 쪽(1.44.0)은 리눅스에서 `x86_64-pc-windows-gnu` 로 컴파일만 확인했다 — 실제 탐색기 확인은 설계도 7절.

use std::ffi::c_void;
use std::io;
use std::process::Command;

use windows::core::{Interface, BSTR, HSTRING, PCWSTR};
use windows::core::{w, IUnknown};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, IDispatch, IServiceProvider, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern, TreeScope_Descendants, UIA_AutomationIdPropertyId,
    UIA_InvokePatternId,
};
use windows::Win32::UI::Shell::{Folder2, IShellBrowser, IShellFolderViewDual, IShellWindows, IWebBrowser2, ShellExecuteW, ShellWindows};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, IsIconic, IsWindowVisible, SendMessageTimeoutW, SetForegroundWindow, ShowWindow, SMTO_ABORTIFHUNG, SW_RESTORE, SW_SHOWNOACTIVATE,
    SW_SHOWNORMAL, WM_COMMAND,
};

use super::show::{ShowDriver, SVSI_SELECT};

fn hwnd_of(h: isize) -> HWND {
    HWND(h as *mut c_void)
}

/// 이 스레드에 STA 로 올린 COM. 만든 스레드에서 버린다(놓을 때 UI Automation 을 먼저 놓고 `CoUninitialize`).
pub struct ComDriver {
    uia: Option<IUIAutomation>,
}

impl ComDriver {
    /// `CoInitializeEx(STA)` — 이미 STA 면(S_FALSE) 그대로 쓴다. 실패하면 HRESULT.
    pub fn new() -> Result<ComDriver, u32> {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if hr.is_err() {
            return Err(hr.0 as u32);
        }
        Ok(ComDriver { uia: None })
    }

    /// 탭 줄의 '새 탭 추가' 버튼을 AutomationId "AddButton" 으로 찾는다 — 못 찾으면 None.
    fn find_add_button(&self, hwnd: isize) -> Option<IUIAutomationElement> {
        let uia = self.uia.as_ref()?;
        let el = unsafe { uia.ElementFromHandle(hwnd_of(hwnd)) }.ok()?;
        let cond = unsafe { uia.CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from("AddButton")) }.ok()?;
        unsafe { el.FindFirst(TreeScope_Descendants, &cond) }.ok()
    }
}

impl Drop for ComDriver {
    fn drop(&mut self) {
        self.uia = None;
        unsafe { CoUninitialize() };
    }
}

impl super::TabDriver for ComDriver {
    type Tab = IWebBrowser2;

    fn shell_tabs(&mut self, hwnd: Option<isize>) -> Vec<(isize, IWebBrowser2)> {
        let Ok(sw) = (unsafe { CoCreateInstance::<_, IShellWindows>(&ShellWindows, None::<&IUnknown>, CLSCTX_ALL) }) else { return vec![] };
        let count = unsafe { sw.Count() }.unwrap_or(0);
        let mut out = Vec::new();
        for i in 0..count {
            let Ok(disp) = (unsafe { sw.Item(&VARIANT::from(i)) }) else { continue };
            let Ok(wb) = disp.cast::<IWebBrowser2>() else { continue };
            let h = unsafe { wb.HWND() }.map(|p| p.0).unwrap_or(0);
            if hwnd.is_none() || Some(h) == hwnd {
                out.push((h, wb));
            }
        }
        out
    }

    fn launch_explorer(&mut self, path: &str) -> io::Result<()> {
        Command::new(super::explorer_exe()).arg(path).spawn().map(|_| ())
    }

    fn restore_if_minimized(&mut self, hwnd: isize) {
        let h = hwnd_of(hwnd);
        unsafe {
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            }
        }
    }

    fn start_uia(&mut self) -> Result<(), u32> {
        let uia = unsafe { CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None::<&IUnknown>, CLSCTX_ALL) }.map_err(|e| e.code().0 as u32)?;
        self.uia = Some(uia);
        Ok(())
    }

    fn add_button_exists(&mut self, hwnd: isize) -> bool {
        self.find_add_button(hwnd).is_some()
    }

    fn invoke_add_button(&mut self, hwnd: isize) -> bool {
        let Some(el) = self.find_add_button(hwnd) else { return false };
        let Ok(pat) = (unsafe { el.GetCurrentPattern(UIA_InvokePatternId) }) else { return false };
        let Ok(pat) = pat.cast::<IUIAutomationInvokePattern>() else { return false };
        unsafe { pat.Invoke() }.is_ok()
    }

    fn navigate(&mut self, tab: &IWebBrowser2, path: &str) -> Result<(), String> {
        let url = VARIANT::from(path);
        // 선택 인자도 빈 VARIANT 를 가리켜 넘긴다 — 탐색기는 다른 프로세스라 COM 중계가 널 포인터를 거절한다
        // (0x800706F4 RPC_X_NULL_REF_POINTER, 다른 PC 2026-11-27 "이동 실패"). 원본 파이썬은 IDispatch 로 불러 이 문제가 없었다.
        let empty = VARIANT::default();
        let e: *const VARIANT = &empty;
        unsafe { tab.Navigate2(&url, Some(e), Some(e), Some(e), Some(e)) }.map_err(|e| e.to_string())
    }
}

/// 탐색기 창 안의 활성 탭 창 — 최근에 쓴 탭이 맨 위다. 없으면 0.
fn child_of_class(parent: HWND, after: Option<HWND>, class: PCWSTR) -> Option<HWND> {
    unsafe { FindWindowExW(Some(parent), after, class, PCWSTR::null()) }.ok()
}

impl ShowDriver for ComDriver {
    fn cabinet_frames(&mut self) -> Vec<isize> {
        let mut out = Vec::new();
        let mut prev: Option<HWND> = None;
        // z-순서 위에서 아래로 — 최상위 창은 부모가 없다(`FindWindowExW(None, 이전, 클래스, None)`)
        for _ in 0..512 {
            let Ok(h) = (unsafe { FindWindowExW(None, prev, w!("CabinetWClass"), PCWSTR::null()) }) else { break };
            if unsafe { IsWindowVisible(h) }.as_bool() {
                out.push(h.0 as isize);
            }
            prev = Some(h);
        }
        out
    }

    fn tab_window(&mut self, tab: &IWebBrowser2) -> isize {
        // IWebBrowser2 → IServiceProvider::QueryService(SID_SShellBrowser = IID_IShellBrowser) → IOleWindow::GetWindow = 그 탭의 창
        let Ok(sp) = tab.cast::<IServiceProvider>() else { return 0 };
        let Ok(sb) = (unsafe { sp.QueryService::<IShellBrowser>(&IShellBrowser::IID) }) else { return 0 };
        unsafe { sb.GetWindow() }.map(|h| h.0 as isize).unwrap_or(0)
    }

    fn tab_path(&mut self, tab: &IWebBrowser2) -> String {
        (|| -> Option<String> {
            let view = unsafe { tab.Document() }.ok()?.cast::<IShellFolderViewDual>().ok()?;
            let me = unsafe { view.Folder() }.ok()?.cast::<Folder2>().ok()?;
            let item = unsafe { me.Self_() }.ok()?;
            unsafe { item.Path() }.ok().map(|b| b.to_string())
        })()
        .unwrap_or_default()
    }

    fn busy(&mut self, tab: &IWebBrowser2) -> bool {
        unsafe { tab.Busy() }.map(|b| b.as_bool()).unwrap_or(false)
    }

    fn active_tab(&mut self, frame: isize) -> isize {
        child_of_class(hwnd_of(frame), None, w!("ShellTabWindowClass")).map(|h| h.0 as isize).unwrap_or(0)
    }

    fn send_tab_command(&mut self, frame: isize, n: usize) {
        // 0xA221 n = Ctrl+n 과 같은 비공개 명령(키 입력이 아님), 멈춘 창은 SMTO_ABORTIFHUNG·1초
        unsafe {
            SendMessageTimeoutW(hwnd_of(frame), WM_COMMAND, WPARAM(0xA221), LPARAM(n as isize), SMTO_ABORTIFHUNG, 1000, None);
        }
    }

    fn bring_front(&mut self, frame: isize) {
        let h = hwnd_of(frame);
        unsafe {
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            let _ = SetForegroundWindow(h);
        }
    }

    fn select_item(&mut self, tab: &IWebBrowser2, name: &str) -> Result<bool, String> {
        let view = unsafe { tab.Document() }.and_then(|d| d.cast::<IShellFolderViewDual>()).map_err(|e| e.to_string())?;
        let folder = unsafe { view.Folder() }.map_err(|e| e.to_string())?;
        // ParseName 이 못 찾으면 널을 돌려준다(윈도 셸) — 오류로 오면 같은 뜻으로 본다
        let Ok(item) = (unsafe { folder.ParseName(&BSTR::from(name)) }) else { return Ok(false) };
        let item = VARIANT::from(item.cast::<IDispatch>().map_err(|e| e.to_string())?);
        unsafe { view.SelectItem(&item, SVSI_SELECT) }.map_err(|e| e.to_string())?;
        Ok(true)
    }
}

/// `os.startfile(path)` — 기본 연결 프로그램(폴더면 탐색기 창)으로 연다. ShellExecute 가 32 이하를 돌려주면 그 값이 오류 번호다.
pub fn shell_open(path: &str) -> io::Result<()> {
    let file = HSTRING::from(path);
    let r = unsafe { ShellExecuteW(None, w!("open"), &file, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    let code = r.0 as isize;
    if code > 32 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(code as i32))
    }
}
