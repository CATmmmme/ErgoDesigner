//! 링크 [고르기](R0746 나6, 사용자 2026-12-10 "안 A 전부") — 허브 할 일 붙임 줄의 [고르기]를 누르면 찾기 탭이 '고르기 모드'로 열리고(안내 한 줄), 결과 하나를 누르면 그 링크가 허브 탭의 `__ergoPicked(uri, title)` 로 돌아간다(docs/연동.md §3 2차, §18).
//! 찾기 탭의 결과 줄·찾는 길은 그대로다 — 결과를 누르면 평소처럼 `ergo_open` 이 불리는데, 고르기 모드(`PICK`)에서 찾기 탭이 부른 것이면 **여는 대신 이 모듈이 건네고** 불러 온 탭을 앞에 낸다(`links::ergo_open`).
//! 고르기는 한 번뿐이다: 고르면·Esc 로 돌아가면·다른 탭으로 가면(`tabs::open_or_show`) 끝난다. 어느 탭이 불렀는지는 웹뷰 이름으로 안다(`tab-hub`).
use serde_json::json;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, Webview};

use crate::{links, tabs};

/// 고르기를 부른 앱 탭 id(없으면 평소 찾기)
static PICK: Mutex<Option<String>> = Mutex::new(None);
/// 건네는 이름표(제목) 글자 수 상한 — 허브 core `todo::link` 와 같다
const TITLE_MAX: usize = 200;

pub fn active() -> bool {
    PICK.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// 고르기를 끝낸다(다른 탭으로 갔을 때)
pub fn clear() {
    *PICK.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// 찾기 탭에 지금 고르기 모드인지 알린다(열 때마다·준비 신호 때) — 안내 한 줄을 켜고 끈다
pub fn paint(app: &AppHandle) {
    if let Some(wv) = app.get_webview(&tabs::tab_label(crate::search::TAB)) {
        let _ = wv.eval(format!("window.__searchPick && window.__searchPick({})", active()));
    }
}

/// 이름표를 정리한다: 줄바꿈·제어·속임 문자는 공백으로, 앞뒤 공백 없이, 상한까지. 비면 None
fn clean_title(title: Option<&str>) -> Option<String> {
    let t: String = title?.chars().map(|c| if c.is_control() || links::is_format_char(c) { ' ' } else { c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    let t: String = t.chars().take(TITLE_MAX).collect();
    (!t.is_empty()).then_some(t)
}

/// 허브 탭이 붙임 줄에서 [고르기]를 눌렀다 — 찾기 탭을 고르기 모드로 연다. 허브 탭만(capabilities/tab-hub.json).
#[tauri::command]
pub async fn ergo_pick_start(app: AppHandle, webview: Webview) -> Result<(), String> {
    let tab = webview.label().strip_prefix("tab-").filter(|t| *t == "hub").ok_or("이 탭은 고르기를 부를 수 없어요")?.to_owned();
    *PICK.lock().unwrap_or_else(|e| e.into_inner()) = Some(tab);
    tabs::open_or_show(&app, crate::search::TAB)
}

/// 고르기 모드에서 찾기 탭이 결과를 눌렀다 — 링크 모양을 검사해(`links::parse`) 불러 온 탭을 앞에 내고 `__ergoPicked(uri, title)` 로 건넨다. 고르기 모드가 아니면 false(평소처럼 연다).
pub fn deliver(app: &AppHandle, uri: &str, title: Option<&str>) -> Result<bool, String> {
    let Some(tab) = PICK.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return Ok(false) };
    links::parse(uri)?; // 나쁜 링크는 고르기를 끝내지 않고 거절(찾기 탭이 오류를 알린다)
    tabs::open_or_show(app, &tab)?; // 앞으로 나오며 고르기 모드가 풀린다
    let wv = app.get_webview(&tabs::tab_label(&tab)).ok_or("탭이 없어요")?;
    let _ = wv.set_focus();
    wv.eval(format!("window.__ergoPicked && window.__ergoPicked({}, {})", json!(uri), json!(clean_title(title)))).map_err(|e| e.to_string())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_one_clean_line() {
        assert_eq!(clean_title(Some("  변수\n 이름\t표 ")).as_deref(), Some("변수 이름 표"));
        assert_eq!(clean_title(Some("\u{202e}속임\u{200b}")).as_deref(), Some("속임"));
        assert_eq!(clean_title(Some("   ")), None);
        assert_eq!(clean_title(None), None);
        assert_eq!(clean_title(Some(&"가".repeat(500))).unwrap().chars().count(), TITLE_MAX);
    }

    #[test]
    fn pick_mode_is_one_shot_state() {
        clear();
        assert!(!active());
        *PICK.lock().unwrap() = Some("hub".into());
        assert!(active());
        clear();
        assert!(!active());
    }

    /// 고르기 시작은 허브 탭 권한 파일에만 있고 처리기·COMMANDS 에 등록돼 있다(인자 없이 불러도 몸체가 도는 명령이라 `--bench` 의 ACL 표에는 넣지 않았다)
    #[test]
    fn pick_start_is_registered_and_hub_only() {
        let root = env!("CARGO_MANIFEST_DIR");
        let main = std::fs::read_to_string(format!("{root}/src/main.rs")).unwrap();
        let build = std::fs::read_to_string(format!("{root}/build.rs")).unwrap();
        assert!(main.contains("pick::ergo_pick_start,") && build.contains("\"ergo_pick_start\""));
        for e in std::fs::read_dir(format!("{root}/capabilities")).unwrap() {
            let p = e.unwrap().path();
            let t = std::fs::read_to_string(&p).unwrap();
            let has = t.contains("\"allow-ergo-pick-start\"");
            assert_eq!(has, p.file_name().is_some_and(|n| n == "tab-hub.json"), "{} — 고르기 시작 권한은 허브 탭만", p.display());
        }
    }
}
