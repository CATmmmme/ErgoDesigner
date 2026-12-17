//! 공용 명령 팔레트(R0746 나3, 사용자 2026-12-10 "안 A 전부") — 각 앱 탭이 자기 명령 목록을 껍데기에 알리고(`window.__ergoCommands()` → `page_report("commands")`),
//! 껍데기 팔레트 탭(`web/tabs/palette.*`) 하나가 모든 명령과 탭 이동을 받는다. 앱마다 새 단축키를 짓지 않는다 — 열기는 Ctrl+K(`page_init.js`), 노트의 Ctrl+Shift+P 도 같은 팔레트로 온다.
//! 고르면 그 앱 탭을 앞에 내고 탭 안의 `window.__ergoRun(id)` 를 eval 한다(명령의 몸체는 앱 화면에 그대로 있고 껍데기는 이름표(id)만 안다). 목록은 탭이 열릴 때·바뀔 때 알린 것을 그대로 쓴다 — 아직 안 열린 탭은 명령이 없다(탭 이동만).
//! 찾기와 다른 점: 찾기 탭은 **내용**(노트·계산서·할 일)을 찾고 팔레트는 **하는 일**(명령·탭 이동)을 찾는다. 앞 탭으로 돌아가는 기억(`BEFORE`)은 찾기 탭과 같은 규칙이다.
use serde_json::{json, Value};
use std::{collections::HashMap, sync::Mutex};
use tauri::{AppHandle, Manager};

use crate::tabs::{self, Shell};

/// 탭 id(tabs.json) — 막대에는 단추가 없다(`hidden`)
pub const TAB: &str = "palette";
/// 앱 하나가 알릴 수 있는 명령 수·글자 수 상한 — 앱이 이상한 값을 보내도 탭이 느려지지 않게
const MAX_COMMANDS: usize = 400;
const MAX_TEXT: usize = 80;

/// 앱 탭 id → 알린 명령 목록(`[{id, title, key?}]`)
static LISTS: Mutex<Option<HashMap<String, Vec<Value>>>> = Mutex::new(None);
static BEFORE: Mutex<Option<String>> = Mutex::new(None);
/// 설정 탭의 문이 아직 목록을 못 알린(안 열렸던) 앱 탭에 보낸 명령 — 그 탭이 목록을 알릴 때(=불러온 뒤) 한 번 실행한다
static PENDING: Mutex<Option<String>> = Mutex::new(None);
/// 모든 앱 탭이 같은 이름으로 알리는 설정 명령 이름표 — 설정 탭의 '앱 설정 열기' 문이 쓴다(R0746 나2)
pub const DOOR: &str = "settings";

/// 팔레트를 열기 직전에 보던 탭을 적어 둔다(`tabs::open_or_show` 가 부른다)
pub fn remember_before(prev: Option<&str>) {
    if let Some(p) = prev.filter(|p| *p != TAB) {
        *BEFORE.lock().unwrap_or_else(|e| e.into_inner()) = Some(p.to_owned());
    }
}

fn text(v: &Value, key: &str) -> Option<String> {
    v[key].as_str().map(|s| s.trim()).filter(|s| !s.is_empty()).map(|s| s.chars().take(MAX_TEXT).collect())
}

/// 앱 탭이 명령 목록을 알렸다(`page_report("commands", [...])`) — 모양이 틀린 줄은 버린다. 알린 웹뷰 이름(`tab-<id>`)이 앱 탭이 아니면 무시한다.
pub fn on_commands(app: &AppHandle, label: &str, data: &Value) {
    let Some(tab) = store_commands(label, data) else { return };
    // 문을 눌렀을 때 아직 설정 명령을 못 알린 탭이면, 알리는 순간 설정을 연다(목록이 비어 오면 그대로 기다린다)
    let has_door = LISTS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&tab)).is_some_and(|l| has_id(l, DOOR));
    if take_pending(&tab, has_door) {
        if let Some(wv) = app.get_webview(label) {
            let _ = wv.eval(format!("window.__ergoRun && window.__ergoRun({})", json!(DOOR)));
        }
    }
}

fn has_id(list: &[Value], id: &str) -> bool {
    list.iter().any(|c| c["id"].as_str() == Some(id))
}

/// 세워 둔 문 명령이 이 탭 것이고 탭이 설정 명령을 알렸으면 꺼낸다(안 알렸으면 남겨 다음 알림을 기다린다 — 결함 찾기 13)
fn take_pending(tab: &str, has_door: bool) -> bool {
    let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    if has_door && p.as_deref() == Some(tab) {
        *p = None;
        true
    } else {
        false
    }
}

/// 다른 탭으로 옮겼으면 세워 둔 문 명령을 버린다(`tabs::open_or_show` 가 부른다)
pub fn drop_pending_unless(tab: &str) {
    let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    if p.as_deref().is_some_and(|t| t != tab) {
        *p = None;
    }
}

/// 문(설정)이 아닌 일반 명령이 어떻게 처리될지 — 순수(시험용)
#[derive(Debug, PartialEq)]
enum Route {
    /// 알린 명령 — 탭을 앞에 내고 실행
    Run,
    /// 설정 문인데 이 탭이 아직 설정 명령을 못 알렸다 — 탭만 옮기고 알릴 때까지 기다린다(결함 찾기 5)
    Wait,
    Refuse,
}

fn route(tab: &str, id: &str, known: bool) -> Route {
    if known {
        Route::Run
    } else if id == DOOR && ["note", "pad", "hub"].contains(&tab) {
        Route::Wait
    } else {
        Route::Refuse
    }
}

/// 목록을 거르고 저장한다(순수) — 앱 탭이면 그 탭 id
fn store_commands(label: &str, data: &Value) -> Option<String> {
    let tab = label.strip_prefix("tab-").filter(|t| ["note", "pad", "hub"].contains(t))?;
    let list: Vec<Value> = data.as_array().map(|a| a.iter().filter_map(clean).take(MAX_COMMANDS).collect()).unwrap_or_default();
    LISTS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(tab.to_owned(), list);
    Some(tab.to_owned())
}

fn clean(c: &Value) -> Option<Value> {
    let id = text(c, "id")?;
    let title = text(c, "title")?;
    Some(json!({ "id": id, "title": title, "key": text(c, "key") }))
}

/// 팔레트 탭이 읽는다: 갈 수 있는 탭(찾기·팔레트·꺼 둔 탭 제외)과 앱이 알린 명령
#[tauri::command]
pub fn palette_state(app: AppHandle) -> Value {
    let lists = LISTS.lock().unwrap_or_else(|e| e.into_inner());
    listing(&app.state::<Shell>().tabs, &app.state::<crate::state::Persist>().tabs_off(), lists.as_ref())
}

/// 팔레트에 보일 것(순수) — 꺼 둔 탭(`off`)은 탭 이동도, 그 탭이 알린 명령도 뺀다
fn listing(all: &[tabs::Tab], off: &[String], lists: Option<&HashMap<String, Vec<Value>>>) -> Value {
    let on = || all.iter().filter(|t| !off.contains(&t.id));
    let tabs: Vec<Value> = on().filter(|t| !tabs::is_panel(&t.id)).map(|t| json!({ "id": t.id, "title": t.title })).collect();
    let mut commands = vec![];
    for t in on().filter(|t| ["note", "pad", "hub"].contains(&t.id.as_str())) {
        for c in lists.and_then(|m| m.get(&t.id)).into_iter().flatten() {
            commands.push(json!({ "app": t.id, "app_title": t.title, "id": c["id"], "title": c["title"], "key": c["key"] }));
        }
    }
    json!({ "tabs": tabs, "commands": commands })
}

/// 고른 줄을 한다. `id` 가 없으면 그 탭으로 가기(찾기·팔레트가 아닌 탭만), 있으면 그 앱 탭을 앞에 내고 탭의 `__ergoRun(id)` 를 부른다.
/// 알린 적 없는 명령은 거절(팔레트가 아무 글자나 앱 화면에 eval 하지 않게).
#[tauri::command]
pub async fn palette_run(app: AppHandle, tab: String, id: Option<String>) -> Result<(), String> {
    let Some(id) = id else {
        if tabs::is_panel(&tab) || !app.state::<Shell>().tabs.iter().any(|t| t.id == tab) {
            return Err("갈 수 없는 탭이에요".into());
        }
        return tabs::open_or_show(&app, &tab);
    };
    let known = LISTS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&tab)).is_some_and(|l| has_id(l, &id));
    match route(&tab, &id, known) {
        Route::Wait => {
            // 목록이 아직 없거나 비어 있다(안 열린 탭·준비 전) — 탭을 앞에 내고 명령을 알리는 때 실행한다. 앱이 준비되면 다시 알린다(`__ergoCommandsChanged`).
            *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(tab.clone());
            return tabs::open_or_show(&app, &tab);
        }
        Route::Refuse => return Err("그 명령은 이 탭이 알린 적이 없어요".into()),
        Route::Run => {}
    }
    tabs::open_or_show(&app, &tab)?;
    let wv = app.get_webview(&tabs::tab_label(&tab)).ok_or("탭이 없어요")?;
    let _ = wv.set_focus(); // 팔레트 웹뷰가 키보드 초점을 쥐고 있다
    wv.eval(format!("window.__ergoRun && window.__ergoRun({})", json!(id))).map_err(|e| e.to_string())
}

/// 팔레트를 닫고 이전 탭으로(기억이 없거나 탭이 없어졌으면 첫 탭)
pub fn back(app: &AppHandle) -> Result<(), String> {
    let shell = app.state::<Shell>();
    if shell.active().as_deref() != Some(TAB) {
        return Ok(());
    }
    let to = BEFORE.lock().unwrap_or_else(|e| e.into_inner()).take().filter(|t| t != TAB && shell.tabs.iter().any(|x| x.id == *t)).or_else(|| shell.home_tab(&app.state::<crate::state::Persist>().tabs_off())).ok_or("돌아갈 탭이 없어요")?;
    tabs::open_or_show(app, &to)
}

/// Esc — 팔레트 탭 전용
#[tauri::command]
pub async fn palette_back(app: AppHandle) -> Result<(), String> {
    back(&app)
}

/// 어느 웹뷰에서든 팔레트 단축키가 눌렸다(`page_report("palette")`) — 열고, 이미 열려 있으면 입력칸으로 초점을 보낸다. 탭 만들기는 비동기로 넘긴다(add_child 교착, 윈도).
pub fn on_hotkey(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if app.state::<Shell>().active().as_deref() == Some(TAB) {
            if let Some(wv) = app.get_webview(&tabs::tab_label(TAB)) {
                let _ = wv.set_focus();
                let _ = wv.eval("window.__paletteFocus && window.__paletteFocus()");
            }
        } else {
            let _ = tabs::open_or_show(&app, TAB);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 앱이 보낸 목록은 모양이 맞는 줄만 남고, 앱 탭이 아닌 웹뷰·글자 상한을 넘는 줄은 걸러진다
    #[test]
    fn commands_are_cleaned_and_only_app_tabs_may_report() {
        store_commands("tab-settings", &json!([{ "id": "x", "title": "나쁨" }]));
        assert!(LISTS.lock().unwrap().as_ref().is_none_or(|m| !m.contains_key("settings")));
        let long = "가".repeat(200);
        store_commands("tab-pad", &json!([{ "id": "new", "title": "새 문서", "key": "Ctrl+N" }, { "id": "", "title": "빈 id" }, { "title": "id 없음" }, { "id": "l", "title": long }, "문자열"]));
        let l = LISTS.lock().unwrap();
        let pad = &l.as_ref().unwrap()["pad"];
        assert_eq!(pad.len(), 2);
        assert_eq!(pad[0], json!({ "id": "new", "title": "새 문서", "key": "Ctrl+N" }));
        assert_eq!(pad[1]["title"].as_str().unwrap().chars().count(), MAX_TEXT);
    }

    /// 꺼 둔 탭은 이동 줄도, 그 탭이 열렸을 때 알린 명령도 안 보인다. 다른 탭은 그대로이고 다시 켜면 돌아온다
    #[test]
    fn golden_off_tabs_and_their_commands_are_not_listed() {
        let conf: Value = serde_json::from_str(include_str!("../tabs.json")).unwrap();
        let all: Vec<tabs::Tab> = serde_json::from_value(conf["tabs"].clone()).unwrap();
        let lists: HashMap<String, Vec<Value>> = ["note", "pad", "hub"].map(|t| (t.to_owned(), vec![json!({ "id": "new", "title": "새로" })])).into();
        let seen = |off: &[&str]| {
            let v = listing(&all, &off.iter().map(|s| s.to_string()).collect::<Vec<_>>(), Some(&lists));
            let ids = |list: &str, key: &str| v[list].as_array().unwrap().iter().map(|x| x[key].as_str().unwrap().to_owned()).collect::<Vec<_>>().join(" ");
            (ids("tabs", "id"), ids("commands", "app"))
        };
        let want = |tabs: &str, apps: &str| (tabs.to_owned(), apps.to_owned());
        assert_eq!(seen(&[]), want("note pad hub settings", "note pad hub"));
        assert_eq!(seen(&["pad"]), want("note hub settings", "note hub"));
        assert_eq!(seen(&["note", "pad"]), want("hub settings", "hub"));
    }

    /// 결함 찾기 5·13: 설정 문은 목록이 비었어도 탭을 옮기고 기다린다, 알린 적 없는 다른 명령은 거절, 기다리던 명령은 설정 명령이 올 때만 꺼내고 다른 탭으로 가면 버린다
    #[test]
    fn the_settings_door_waits_for_the_tab_and_drops_when_you_leave() {
        assert_eq!(route("note", DOOR, false), Route::Wait);
        assert_eq!(route("note", DOOR, true), Route::Run);
        assert_eq!(route("note", "new", false), Route::Refuse);
        assert_eq!(route("search", DOOR, false), Route::Refuse);
        *PENDING.lock().unwrap() = Some("note".into());
        assert!(!take_pending("note", false), "설정 명령이 안 왔으면 남긴다");
        assert!(!take_pending("pad", true), "다른 탭 목록으로는 안 꺼낸다");
        assert!(take_pending("note", true));
        assert!(!take_pending("note", true), "한 번만");
        *PENDING.lock().unwrap() = Some("note".into());
        drop_pending_unless("note");
        assert!(PENDING.lock().unwrap().is_some());
        drop_pending_unless("hub");
        assert!(PENDING.lock().unwrap().is_none());
    }
}
