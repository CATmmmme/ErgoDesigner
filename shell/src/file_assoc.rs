//! `.odboard` 파일 연결 등록(판 5단계 결함 찾기 1회차 4) — 앱 안 업데이트(zip 교체)로 올린 PC 에는 설치 파일(`installer/ergo.nsi`)이 안 돌아 `.odboard` 연결이 없다.
//! 설치 파일과 같은 범위(HKCU 만 — 관리자 권한 없음)에서 시작 때 연결이 비어 있으면 한 번 쓴다. 남이 걸어 둔 연결(다른 프로그램의 `.odboard`)은 가로채지 않는다 —
//! 설치 파일이 '이전 연결 백업' 과 함께 하는 일을 업데이트가 몰래 하지 않는다(그 경우는 설치 파일을 다시 돌려야 한다 — 한계).
//! 연결 이름·명령은 설치 파일과 같다: 클래스 `OdysseySuite.PadDocument`, 명령 `"<exe>" --open "%1"`. 클래스가 이미 있으면(설치 파일이 `.odpad` 에 걸어 둔 것) 건드리지 않는다.
//! 레지스트리는 `reg.exe` 로 읽고 쓴다(새 크레이트·windows-sys 기능을 더하지 않으려고) — 값 이름 줄은 지역화돼 있어 `REG_SZ` 뒤 글자만 읽는다.
#[cfg(any(windows, test))]
use std::path::Path;

#[cfg(any(windows, test))]
const CLASS: &str = "OdysseySuite.PadDocument";
#[cfg(any(windows, test))]
const EXT_KEY: &str = r"HKCU\Software\Classes\.odboard";

/// 레지스트리에 쓸 한 줄 — 키와 그 키의 기본값.
#[cfg(any(windows, test))]
#[derive(Debug, PartialEq, Eq)]
struct Write {
    key: String,
    value: String,
}

/// `reg query <키> /ve` 출력에서 기본값 글자를 뽑는다. 값이 없으면(키 없음·`(값 설정 안 됨)`) None.
#[cfg(any(windows, test))]
fn parse_default(output: &str) -> Option<String> {
    for line in output.lines() {
        if let Some(i) = line.find("REG_SZ") {
            let v = line[i + "REG_SZ".len()..].trim();
            return if v.is_empty() { None } else { Some(v.to_owned()) };
        }
    }
    None
}

/// 지금 상태에서 써야 할 것. `ext_default` = `.odboard` 기본값, `class_command` = 클래스의 `shell\open\command` 기본값.
#[cfg(any(windows, test))]
fn plan(ext_default: Option<&str>, class_command: Option<&str>, exe: &Path) -> Vec<Write> {
    match ext_default {
        Some(_) => Vec::new(), // 이미 우리 것이거나 남의 것 — 어느 쪽이든 건드리지 않는다
        None => {
            let mut out = Vec::new();
            if class_command.is_none() {
                let exe = exe.display();
                let class = format!(r"HKCU\Software\Classes\{CLASS}");
                out.push(Write { key: class.clone(), value: "ErgoPad 문서".into() });
                out.push(Write { key: format!(r"{class}\DefaultIcon"), value: format!("\"{exe}\",0") });
                out.push(Write { key: format!(r"{class}\shell"), value: "open".into() });
                out.push(Write { key: format!(r"{class}\shell\open"), value: "Open with ErgoDesigner".into() });
                out.push(Write { key: format!(r"{class}\shell\open\command"), value: format!("\"{exe}\" --open \"%1\"") });
            }
            out.push(Write { key: EXT_KEY.into(), value: CLASS.into() });
            out
        }
    }
}

/// 시작 때 한 번(`main.rs` 시작 스레드). 윈도가 아니면 아무것도 하지 않는다. 실패는 조용히 넘어간다(다음 시작에 다시 본다).
pub fn startup() {
    #[cfg(windows)]
    windows_run();
}

#[cfg(windows)]
fn windows_run() {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let Ok(exe) = std::env::current_exe() else { return };
    let reg = |args: &[&str]| std::process::Command::new("reg.exe").args(args).creation_flags(CREATE_NO_WINDOW).output();
    let query = |key: &str| reg(&["query", key, "/ve"]).ok().filter(|o| o.status.success()).and_then(|o| parse_default(&String::from_utf8_lossy(&o.stdout)));
    let class_command = query(&format!(r"HKCU\Software\Classes\{CLASS}\shell\open\command"));
    let writes = plan(query(EXT_KEY).as_deref(), class_command.as_deref(), &exe);
    if writes.is_empty() {
        return;
    }
    for w in &writes {
        if !reg(&["add", &w.key, "/ve", "/d", &w.value, "/f"]).is_ok_and(|o| o.status.success()) {
            return;
        }
    }
    // SAFETY: 인자는 상수·널 포인터뿐이다(SHCNE_ASSOCCHANGED 는 항목 포인터를 쓰지 않는다).
    unsafe { windows_sys::Win32::UI::Shell::SHChangeNotify(windows_sys::Win32::UI::Shell::SHCNE_ASSOCCHANGED as i32, windows_sys::Win32::UI::Shell::SHCNF_FLUSH, std::ptr::null(), std::ptr::null()) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_default_value_in_any_language() {
        assert_eq!(parse_default("\nHKEY_CURRENT_USER\\Software\\Classes\\.odboard\n    (기본값)    REG_SZ    OdysseySuite.PadDocument\n\n").as_deref(), Some("OdysseySuite.PadDocument"));
        assert_eq!(parse_default("    (Default)    REG_SZ    \"C:\\Program Files\\x y\\ergo.exe\" --open \"%1\"\n").as_deref(), Some("\"C:\\Program Files\\x y\\ergo.exe\" --open \"%1\""));
        assert_eq!(parse_default("    (값 설정 안 됨)    REG_SZ\n"), None);
        assert_eq!(parse_default(""), None);
    }

    #[test]
    fn writes_only_when_the_extension_has_no_owner() {
        let exe = Path::new(r"C:\ErgoDesigner\designer\ergo-designer.exe");
        assert!(plan(Some(CLASS), Some("x"), exe).is_empty(), "이미 우리 것");
        assert!(plan(Some("Other.Program"), None, exe).is_empty(), "남의 연결은 가로채지 않는다");
        let only_ext = plan(None, Some("\"x\" --open \"%1\""), exe);
        assert_eq!(only_ext, vec![Write { key: EXT_KEY.into(), value: CLASS.into() }], "클래스가 있으면 확장자만");
        let all = plan(None, None, exe);
        assert_eq!(all.len(), 6);
        assert!(all.iter().any(|w| w.key.ends_with(r"shell\open\command") && w.value == r#""C:\ErgoDesigner\designer\ergo-designer.exe" --open "%1""#));
        assert_eq!(all.last().map(|w| w.key.as_str()), Some(EXT_KEY), "확장자는 클래스를 쓴 뒤 마지막에");
    }
}
