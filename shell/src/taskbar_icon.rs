//! 작업표시줄 고정 아이콘 새로 고침(R0737, 사용자 2026-12-09 "작업표시줄 아이콘도 신규 파란 컴퍼스 아이콘으로 변경해줘").
//!
//! 원인(윈도 11 가상 머신 재현): 작업표시줄에 고정한 바로 가기(`User Pinned\TaskBar\*.lnk`)는 아이콘 위치를 `,0`(= 대상 exe 의 첫 아이콘)으로만
//! 갖고, 작업표시줄이 그 그림을 따로 들고 있어서 exe 를 새 아이콘으로 덮어도 옛 그림이 남는다. 설치 파일이 부르는 `SHCNE_ASSOCCHANGED` 는 바탕 화면·시작 메뉴
//! 바로 가기만 새로 그리고 고정 항목은 못 바꾼다(창 아이콘·exe 자원은 이미 새 것이었다). 고정 바로 가기 파일을 다시 써 주면 바로 새로 그린다.
//! 자체 업데이트(zip 교체 스크립트, 허브 core `update.rs`)도 이 일을 하지 않으므로, 시작 때 exe 가 지난번과 달라졌으면 한 번 한다(설치 파일 `installer/ergo.nsi` 도 같은 일을 한다).
//!
//! 하는 일: ① 고정 바로 가기 중 대상이 이 exe 인 것의 아이콘 위치를 `<exe>,0` 으로 다시 쓴다. ② `SHCNE_ASSOCCHANGED`. 사용자 자료·바로 가기 대상은 건드리지 않는다.
//! 지난번 표지(exe 크기·수정 시각)는 `<상태 폴더>/taskbar-icon.stamp` — 성공했을 때만 쓴다.
#[cfg(any(windows, test))]
use std::{path::Path, time::UNIX_EPOCH};

#[cfg(any(windows, test))]
const STAMP_NAME: &str = "taskbar-icon.stamp";

#[cfg(any(windows, test))]
/// exe 가 바뀌었는지 보는 표지 — 크기와 수정 시각(초). 읽지 못하면 None(새로 고치지 않는다).
fn stamp_of(exe: &Path) -> Option<String> {
    let m = std::fs::metadata(exe).ok()?;
    let secs = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some(format!("{} {}", m.len(), secs))
}

#[cfg(any(windows, test))]
/// 지난번 표지와 지금 표지가 다르면(또는 지난번이 없으면) 새로 고쳐야 한다.
fn needs_refresh(previous: Option<&str>, now: &str) -> bool {
    previous.map(str::trim) != Some(now)
}

/// 고정 바로 가기 다시 쓰기. `$env:ERGO_EXE` 로 exe 경로를 받는다(한글·공백 경로가 명령줄 따옴표에 걸리지 않게).
#[cfg(any(windows, test))]
const SCRIPT: &str = r#"$exe = $env:ERGO_EXE
$dir = Join-Path $env:APPDATA 'Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar'
if (-not (Test-Path -LiteralPath $dir)) { exit 0 }
$sh = New-Object -ComObject WScript.Shell
Get-ChildItem -LiteralPath $dir -Filter *.lnk | ForEach-Object {
  $l = $sh.CreateShortcut($_.FullName)
  if ($l.TargetPath -ieq $exe) { $l.IconLocation = "$exe,0"; $l.Save() }
}"#;

/// 시작 때 한 번(`main.rs` 시작 스레드). 윈도가 아니면 아무것도 하지 않는다.
pub fn startup() {
    #[cfg(windows)]
    windows_run();
}

/// 창 없이 PowerShell 로 스크립트를 돌린다. 경로는 환경변수로 넘긴다(위 `SCRIPT` 와 같은 까닭).
#[cfg(windows)]
pub(crate) fn powershell(script: &str, env: &[(&str, &Path)]) -> std::io::Result<std::process::Output> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new(drawbom_core::update::powershell_exe())
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .envs(env.iter().copied())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
}

/// 탐색기가 바로 가기 아이콘을 다시 그리게 한다
#[cfg(windows)]
pub(crate) fn refresh_shell() {
    // SAFETY: 인자는 상수·널 포인터뿐이다(SHCNE_ASSOCCHANGED 는 항목 포인터를 쓰지 않는다).
    unsafe { windows_sys::Win32::UI::Shell::SHChangeNotify(windows_sys::Win32::UI::Shell::SHCNE_ASSOCCHANGED as i32, windows_sys::Win32::UI::Shell::SHCNF_FLUSH, std::ptr::null(), std::ptr::null()) };
}

#[cfg(windows)]
fn windows_run() {
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(now) = stamp_of(&exe) else { return };
    let stamp_path = crate::update::state_dir().join(STAMP_NAME);
    let previous = std::fs::read_to_string(&stamp_path).ok();
    if !needs_refresh(previous.as_deref(), &now) {
        return;
    }
    let ok = powershell(SCRIPT, &[("ERGO_EXE", &exe)]).is_ok_and(|o| o.status.success());
    refresh_shell();
    if ok {
        let _ = std::fs::create_dir_all(stamp_path.parent().unwrap_or(Path::new(".")));
        let _ = std::fs::write(&stamp_path, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_only_when_the_exe_stamp_changed() {
        assert!(needs_refresh(None, "10 20"));
        assert!(needs_refresh(Some("10 19"), "10 20"));
        assert!(!needs_refresh(Some("10 20"), "10 20"));
        assert!(!needs_refresh(Some("10 20\n"), "10 20"));
    }

    #[test]
    fn stamp_follows_size_and_mtime() {
        let p = std::env::temp_dir().join(format!("ergo-taskbar-stamp-{}", std::process::id()));
        std::fs::write(&p, b"abc").unwrap();
        let a = stamp_of(&p).unwrap();
        assert!(a.starts_with("3 "), "{a}");
        std::fs::write(&p, b"abcd").unwrap();
        assert_ne!(stamp_of(&p).unwrap(), a);
        let _ = std::fs::remove_file(&p);
        assert_eq!(stamp_of(&p), None);
    }

    /// 대상이 이 exe 인 고정 항목만 고친다(남의 고정 항목·다른 속성은 건드리지 않는다)
    #[test]
    fn script_touches_only_shortcuts_to_this_exe() {
        assert!(SCRIPT.contains("-ieq $exe"));
        assert!(SCRIPT.contains("User Pinned\\TaskBar"));
        assert!(SCRIPT.contains("$l.IconLocation = \"$exe,0\""));
        assert!(!SCRIPT.contains("TargetPath ="));
    }
}
