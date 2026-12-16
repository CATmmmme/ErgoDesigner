//! 실행 — 버튼 누르기(`launch`)·"폴더 위치 열기"(`reveal`). 원본: core/shortcuts.py 634~770줄(옛 launch 그대로).
//!
//! 실제로 띄우는 일은 [`Launcher`] 가 한다 — 원본이 `startfile`·`popen`·`browser` 함수를 인자로 받아 시험에서 가짜로 바꾸던 것을
//! 한 묶음으로 만들었다(W1 `explorer::Opener` 방식). 실물은 [`SystemLauncher`](윈도 = `cfg(windows)` ShellExecuteW·CreateProcess), 시험은 가짜.

use std::io;
use std::path::Path;

use serde_json::Value;

use super::pathfn::{self, Flavor};
use super::{io_name, is_url, py_str, truthy, EXECUTABLE_EXT};

/// 따옴표를 존중하며 인수를 나눈다(옛 `_split_args`) — `"`·`'` 둘 다 따옴표, 공백으로 나눈다.
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut q: Option<char> = None;
    for ch in s.chars() {
        if let Some(open) = q {
            if ch == open {
                q = None;
            } else {
                buf.push(ch);
            }
        } else if ch == '"' || ch == '\'' {
            q = Some(ch);
        } else if ch.is_whitespace() {
            if !buf.is_empty() {
                out.push(std::mem::take(&mut buf));
            }
        } else {
            buf.push(ch);
        }
    }
    if !buf.is_empty() {
        out.push(buf);
    }
    out
}

/// 띄우는 쪽 — 시험은 가짜로 바꾼다. 실패는 `io::Error`(원본의 `OSError`).
pub trait Launcher {
    /// 연결 프로그램·탐색기로 열기(`os.startfile(path, cwd=)`).
    fn startfile(&mut self, path: &str, cwd: Option<&str>) -> io::Result<()>;
    /// 프로그램을 인수와 함께 띄우기(`Popen([...], cwd=)`).
    fn popen_args(&mut self, args: &[String], cwd: Option<&str>) -> io::Result<()>;
    /// 한 줄을 셸로(`Popen(line, shell=True, cwd=)` — 윈도는 `cmd.exe /c "줄"`).
    fn popen_shell(&mut self, line: &str, cwd: Option<&str>) -> io::Result<()>;
    /// 웹 브라우저로 열기(`webbrowser.open`).
    fn browser(&mut self, url: &str) -> io::Result<()>;
    /// 탐색기에서 그 파일을 고른 채 열기(`explorer /select,"경로"` — 윈도만).
    fn explorer_select(&mut self, path: &str) -> io::Result<()>;
    /// 윈도인가(`sys.platform == "win32"`) — `reveal` 이 길을 가른다.
    fn is_windows(&self) -> bool;
}

/// 파이썬 `"%s: %s" % (type(e).__name__, e)`.
fn py_err(e: &io::Error) -> String {
    format!("{}: {}", io_name(e), e)
}

/// 탐색기/연결 프로그램으로 열기. cwd 를 넘긴다(옛 `_open_native`).
pub fn open_native(path: &str, cwd: Option<&str>, l: &mut dyn Launcher) -> io::Result<()> {
    l.startfile(path, cwd)
}

fn s(v: &Value, key: &str) -> String {
    v.get(key).filter(|x| truthy(x)).map(py_str).unwrap_or_default().trim().to_string()
}

/// 항목 실행. `(성공, 문구)`. 예외를 던지지 않는다.
pub fn launch(item: &Value, l: &mut dyn Launcher, flavor: Flavor) -> (bool, String) {
    if item.get("pending").is_some_and(truthy) {
        let note = item.get("note").filter(|n| truthy(n)).map(py_str);
        return (false, note.unwrap_or_else(|| "아직 만들지 않은 도구입니다.".into()));
    }
    let kind = item.get("kind").and_then(Value::as_str).unwrap_or("folder");
    let target = s(item, "target");
    let args = s(item, "args");
    let mut workdir: Option<String> = Some(s(item, "workdir")).filter(|w| !w.is_empty());
    if target.is_empty() {
        return (false, "실행할 대상이 비어 있습니다.".into());
    }
    if workdir.as_deref().is_some_and(|w| !Path::new(w).is_dir()) {
        workdir = None;
    }
    let cwd = getcwd();
    let res: io::Result<(bool, String)> = (|| {
        if kind == "url" {
            let url = if is_url(&target) { target.clone() } else { format!("https://{target}") };
            l.browser(&url)?;
            return Ok((true, "웹주소를 열었습니다".into()));
        }
        if kind == "cmd" {
            let mut home = workdir.clone();
            if home.is_none() {
                let parts = split_args(&target);
                if let Some(first) = parts.first().filter(|f| Path::new(f.as_str()).is_file()) {
                    home = Some(pathfn::dirname(&pathfn::abspath(first, &cwd, flavor), flavor)).filter(|h| !h.is_empty());
                }
            }
            let line = if args.is_empty() { target.clone() } else { format!("{target} {args}") };
            l.popen_shell(&line, home.as_deref())?;
            return Ok((true, "명령을 실행했습니다".into()));
        }
        if !Path::new(&target).exists() {
            let mut hint = "";
            let drive = {
                let b = target.as_bytes();
                b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
            };
            if target.starts_with("\\\\") || drive {
                hint = "\n네트워크 드라이브라면 탐색기에서 그 경로가 실제로 열리는지 먼저 확인해 보십시오.";
            }
            return Ok((false, format!("경로를 찾을 수 없습니다.\n{target}{hint}")));
        }
        if kind == "folder" {
            let folder = if Path::new(&target).is_dir() { target.clone() } else { pathfn::dirname(&target, flavor) };
            open_native(&folder, Some(&folder), l)?;
            return Ok((true, "폴더를 열었습니다".into()));
        }
        let home = workdir.clone().or_else(|| Some(pathfn::dirname(&pathfn::abspath(&target, &cwd, flavor), flavor)).filter(|h| !h.is_empty()));
        let ext = pathfn::splitext(&target, flavor).1.to_lowercase();
        if !args.is_empty() {
            let mut argv = vec![target.clone()];
            argv.extend(split_args(&args));
            l.popen_args(&argv, home.as_deref())?;
        } else if EXECUTABLE_EXT.contains(&ext.as_str()) {
            l.popen_args(std::slice::from_ref(&target), home.as_deref())?;
        } else {
            open_native(&target, home.as_deref(), l)?;
        }
        Ok((true, "실행했습니다".into()))
    })();
    res.unwrap_or_else(|e| (false, py_err(&e)))
}

fn getcwd() -> String {
    pathfn::getcwd()
}

/// "폴더 위치 열기" 로 보일 경로(탐색기에서 선택할 것). url·빈 대상은 `None`, cmd 는 첫 낱말이 있는 파일일 때만.
pub fn reveal_path(item: &Value, flavor: Flavor) -> Option<String> {
    let kind = item.get("kind").and_then(Value::as_str).unwrap_or("folder");
    let target = s(item, "target");
    if target.is_empty() || kind == "url" {
        return None;
    }
    if kind == "cmd" {
        let parts = split_args(&target);
        let first = parts.first().filter(|f| Path::new(f.as_str()).is_file())?;
        return Some(pathfn::abspath(first, &getcwd(), flavor));
    }
    Some(pathfn::normpath(&target, flavor))
}

/// 대상이 있는 폴더를 탐색기로 열고 대상을 고른다(`explorer /select,`). 예외를 던지지 않는다.
pub fn reveal(item: &Value, l: &mut dyn Launcher, flavor: Flavor) -> (bool, String) {
    let Some(p) = reveal_path(item, flavor) else { return (false, "폴더 위치가 없는 버튼입니다(웹주소·명령).".into()) };
    if !Path::new(&p).exists() {
        let parent = pathfn::dirname(p.trim_end_matches(['\\', '/']), flavor);
        if !parent.is_empty() && Path::new(&parent).is_dir() {
            return match open_native(&parent, Some(&parent), l) {
                Ok(()) => (true, "대상이 없어 상위 폴더를 열었습니다".into()),
                Err(e) => (false, py_err(&e)),
            };
        }
        return (false, format!("경로를 찾을 수 없습니다.\n{p}"));
    }
    let res = if l.is_windows() { l.explorer_select(&p) } else { open_native(&pathfn::dirname(&p, flavor), None, l) };
    match res {
        Ok(()) => (true, "폴더 위치를 열었습니다".into()),
        Err(e) => (false, py_err(&e)),
    }
}

// ════════════════════════════════════════════════════════════════════════
//  실물 — 윈도는 ShellExecuteW·CreateProcess, 그 밖(개발 PC)은 xdg-open
// ════════════════════════════════════════════════════════════════════════
/// 이 PC 에서 실제로 띄우는 [`Launcher`].
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemLauncher;

#[cfg(windows)]
mod sys {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    /// `os.startfile(path, cwd=)` — ShellExecuteW("open", 파일, 작업 폴더). 32 이하면 그 값이 오류 번호.
    pub fn shell_execute(path: &str, cwd: Option<&str>) -> io::Result<()> {
        let file = HSTRING::from(path);
        let dir = cwd.map(HSTRING::from);
        let dir_p = dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr()));
        let r = unsafe { ShellExecuteW(None, w!("open"), &file, PCWSTR::null(), dir_p, SW_SHOWNORMAL) };
        let code = r.0 as isize;
        if code > 32 {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(code as i32))
        }
    }

    impl Launcher for SystemLauncher {
        fn startfile(&mut self, path: &str, cwd: Option<&str>) -> io::Result<()> {
            shell_execute(path, cwd)
        }
        fn popen_args(&mut self, args: &[String], cwd: Option<&str>) -> io::Result<()> {
            let mut c = Command::new(&args[0]);
            c.args(&args[1..]);
            if let Some(d) = cwd {
                c.current_dir(d);
            }
            c.spawn().map(|_| ())
        }
        fn popen_shell(&mut self, line: &str, cwd: Option<&str>) -> io::Result<()> {
            // 파이썬 `Popen(line, shell=True)` = `%COMSPEC% /c "줄"` — 따옴표를 Rust 가 다시 다듬지 않게 그대로 넘긴다
            let comspec = std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into());
            let mut c = Command::new(comspec);
            c.raw_arg(format!("/c \"{line}\""));
            if let Some(d) = cwd {
                c.current_dir(d);
            }
            c.spawn().map(|_| ())
        }
        fn browser(&mut self, url: &str) -> io::Result<()> {
            shell_execute(url, None) // 파이썬 `webbrowser.open` 은 윈도에서 `os.startfile`
        }
        fn explorer_select(&mut self, path: &str) -> io::Result<()> {
            Command::new("explorer.exe").raw_arg(format!("/select,\"{path}\"")).spawn().map(|_| ())
        }
        fn is_windows(&self) -> bool {
            true
        }
    }
}

#[cfg(not(windows))]
mod sys {
    use super::*;
    use std::process::Command;

    fn xdg(path: &str, cwd: Option<&str>) -> io::Result<()> {
        let mut c = Command::new("xdg-open");
        c.arg(path);
        if let Some(d) = cwd {
            c.current_dir(d);
        }
        c.spawn().map(|_| ())
    }

    impl Launcher for SystemLauncher {
        fn startfile(&mut self, path: &str, cwd: Option<&str>) -> io::Result<()> {
            xdg(path, cwd)
        }
        fn popen_args(&mut self, args: &[String], cwd: Option<&str>) -> io::Result<()> {
            let mut c = Command::new(&args[0]);
            c.args(&args[1..]);
            if let Some(d) = cwd {
                c.current_dir(d);
            }
            c.spawn().map(|_| ())
        }
        fn popen_shell(&mut self, line: &str, cwd: Option<&str>) -> io::Result<()> {
            let mut c = Command::new("sh");
            c.arg("-c").arg(line);
            if let Some(d) = cwd {
                c.current_dir(d);
            }
            c.spawn().map(|_| ())
        }
        fn browser(&mut self, url: &str) -> io::Result<()> {
            xdg(url, None)
        }
        fn explorer_select(&mut self, _path: &str) -> io::Result<()> {
            Err(io::Error::other("탐색기에서 고르기는 윈도 전용입니다"))
        }
        fn is_windows(&self) -> bool {
            false
        }
    }
}
