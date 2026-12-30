//! 앱별 설정 한 틀(R0746 나2 2단계, 사용자 2026-12-10 "안 A 전부 — 설정 하나, 바로 저장만") — 노트·패드·허브의 설정 값을 껍데기 설정 탭 하나에서 보고 바꾼다.
//!
//! 값의 자리는 그대로다(localStorage 칸·볼트 영역·허브 설정 열쇠 — 이름도 R0743 영역 규칙도 안 바꾼다). 껍데기는 값을 **쓰지 않는다**: 쓰는 일은 늘 그 앱 탭이 자기 코드로 한다
//! (노트·패드는 자기 localStorage 에 쓰면 `settings_init.js` 가 볼트·대기 목록 규칙대로 옮긴다 — 첫 옮기기·보류(hold)·바뀐 칸만 쓰기가 그대로 지켜진다). 그래서 껍데기가 하는 일은 중계 셋이다.
//!
//! - 앱 탭이 `window.__ergoSettings()` 를 만들어 두면 껍데기가 `page_report("settings", {ready, why?, notice?, rows:[…]})` 로 받는다(`page_init.js` — 열린 뒤·`__ergoSettingsChanged()` 를 부를 때·다시 보일 때).
//!   `ready` 가 아니면(볼트 안 열림·화면 준비 전·읽는 중) 줄이 없다 — 설정 탭은 값을 보이지도 보내지도 않는다. 줄에는 `disabled`(+`why`)로 칸만 끄는 것(보류 등)도 있다.
//! - 설정 탭이 `app_setting_set(탭, 줄 id, 값)` 을 부르면 [`route`] 가 (1) 그 앱이 준비됐다고 알린 적 있고 (2) 알린 줄이고 (3) 안 꺼진 줄이고 (4) 값 모양이 줄 종류에 맞을 때만 그 탭의 `window.__ergoSetSetting(id, 값)` 을 eval 한다.
//!   앱 쪽 `__ergoSetSetting` 도 자기 준비 전이면 아무것도 쓰지 않는다(껍데기 기억이 낡았을 때를 위한 두 번째 문). 값은 사용자가 칸을 바꾼 때만 가고, 그리는 일은 값을 보내지 않는다 — 기본값으로 덮어쓰는 길이 없다.
//! - 앱이 안 열려 있으면 `app_settings_open(탭)` 이 보이지 않게 만들어 둔다(`tabs::preload`) — 그 탭이 준비되면 줄을 알린다. 열린 앱 탭은 바뀐 값을 곧바로 받는다(앱이 쓴 자리라 이미 안다).
//!
//! 앱 안에서 설정 단추·명령을 누르면(`page_report("settings_open")`) 설정 탭을 그 앱 갈래로 연다 — 앱 안 설정 창은 디자이너 안에서는 이 문만 남는다(단독판은 옛 창 그대로).
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

// 줄 걸러내기·값 검사는 `settings_rows.rs`
use crate::settings_rows::{clean_state, Reported};
use crate::tabs::{self, Shell};

/// 설정을 알릴 수 있는 앱 탭
pub const APPS: [&str; 3] = ["note", "pad", "hub"];

/// 앱 탭 id → 마지막으로 알린 상태(`{ready, why, notice, rows}`) — 알린 적 없으면 없음
static STATE: Reported = Reported::new();

fn app_of(label: &str) -> Option<&str> {
    label.strip_prefix("tab-").filter(|t| APPS.contains(t))
}

/// 앱 탭이 설정을 알렸다(`page_report("settings", …)`) — 알린 웹뷰가 앱 탭이 아니면 무시한다. 설정 탭이 열려 있으면 다시 읽게 알린다.
pub fn on_settings(app: &AppHandle, label: &str, data: &Value) {
    let Some(tab) = app_of(label) else { return };
    let st = clean_state(data);
    STATE.put(tab, st);
    if let Some(wv) = app.get_webview(&tabs::tab_label("settings")) {
        let _ = wv.eval(format!("window.__ergoAppSettingsChanged && window.__ergoAppSettingsChanged({})", json!(tab)));
    }
}

/// 설정 탭이 처음 만들어지는 동안 기다리는 '갈래로 가기' — 탭이 아직 `settings.js` 를 불러오기 전에 보낸 eval 은 사라지므로(결함 찾기 1회차 2), 준비 신호(`settings_ready`)가 올 때 한 번 더 보낸다
pub struct Go(Mutex<Option<String>>);

impl Go {
    pub const fn new() -> Self {
        Go(Mutex::new(None))
    }
    pub fn put(&self, tab: &str) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(tab.to_owned());
    }
    /// 기다리던 갈래를 꺼낸다(한 번만)
    pub fn take(&self) -> Option<String> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

static GO: Go = Go::new();

fn go_script(tab: &str) -> String {
    format!("window.__ergoSettingsGo && window.__ergoSettingsGo({})", json!(tab))
}

/// 설정을 열라고 한 웹뷰가 가리키는 갈래: 앱 탭은 자기 갈래, 막대(새 판 알림의 [보기])는 보낸 `{cat}` 중 새 판을 보이는 두 갈래만
fn cat_of<'a>(label: &'a str, data: &'a Value) -> Option<&'a str> {
    if label == tabs::BAR {
        return data["cat"].as_str().filter(|c| ["update", "cad"].contains(c));
    }
    app_of(label)
}

/// 앱 안이나 막대에서 설정을 열라고 했다(`page_report("settings_open")`) — 설정 탭을 그 갈래로. 탭 만들기는 비동기로 넘긴다(add_child 교착, 윈도).
/// 설정 탭이 아직 없었으면 갈래를 기억해 두었다가 그 탭의 준비 신호([`on_settings_ready`])에 다시 보낸다.
pub fn on_open(app: &AppHandle, label: &str, data: &Value) {
    let Some(tab) = cat_of(label, data).map(str::to_owned) else { return };
    let app = app.clone();
    if app.get_webview(&tabs::tab_label("settings")).is_none() {
        GO.put(&tab);
    }
    tauri::async_runtime::spawn(async move {
        if tabs::open_or_show(&app, "settings").is_ok() {
            if let Some(wv) = app.get_webview(&tabs::tab_label("settings")) {
                let _ = wv.eval(go_script(&tab));
            }
        }
    });
}

/// 설정 탭이 준비됐다(`page_report("settings_ready")`) — 기다리던 갈래가 있으면 그리로 보낸다
pub fn on_settings_ready(app: &AppHandle) {
    if let Some(tab) = GO.take() {
        if let Some(wv) = app.get_webview(&tabs::tab_label("settings")) {
            let _ = wv.eval(go_script(&tab));
        }
    }
}

/// 앱 탭 화면이 (다시) 불려 왔다 — 그 앱이 마지막으로 알린 상태는 옛 화면의 것이라 비우고(다시 알릴 때까지 값을 안 보낸다) 앱에 다시 알리게 한다(결함 찾기 1회차 8)
pub fn on_reloaded(app: &AppHandle, id: &str) {
    if !APPS.contains(&id) {
        return;
    }
    STATE.forget(id);
    if let Some(wv) = app.get_webview(&tabs::tab_label(id)) {
        let _ = wv.eval("window.__ergoSettingsChanged && window.__ergoSettingsChanged()");
    }
    if let Some(wv) = app.get_webview(&tabs::tab_label("settings")) {
        let _ = wv.eval(format!("window.__ergoAppSettingsChanged && window.__ergoAppSettingsChanged({})", json!(id)));
    }
}

/// 설정 탭이 읽는다: 앱마다 `{id, title, open, state}` — `state` 는 앱이 알린 것(없으면 null), `open` 은 그 탭이 만들어져 있나
#[tauri::command]
pub fn app_settings_state(app: AppHandle) -> Value {
    let shell = app.state::<Shell>();
    let apps: Vec<Value> = shell
        .tabs
        .iter()
        .filter(|t| APPS.contains(&t.id.as_str()))
        .map(|t| json!({ "id": t.id, "title": t.title, "open": app.get_webview(&tabs::tab_label(&t.id)).is_some(), "state": STATE.get(&t.id) }))
        .collect();
    json!({ "apps": apps })
}

/// 그 앱 탭을 (안 열려 있으면 보이지 않게 만들어) 두고, 열려 있으면 줄을 다시 알리게 한다. async — `preload` 의 `add_child` 는 동기 명령 안에서 부르면 윈도에서 교착한다.
#[tauri::command]
pub async fn app_settings_open(app: AppHandle, tab: String) -> Result<(), String> {
    if !APPS.contains(&tab.as_str()) || !app.state::<Shell>().tabs.iter().any(|t| t.id == tab) {
        return Err(format!("설정을 알리는 앱 탭이 아니에요: {tab}"));
    }
    if let Some(wv) = app.get_webview(&tabs::tab_label(&tab)) {
        let _ = wv.eval("window.__ergoSettingsChanged && window.__ergoSettingsChanged()");
        return Ok(());
    }
    // 꺼 둔 탭은 설정 탭을 보고 있을 때만 만든다 — 시작 때 숨은 채 되살아난 설정 탭은 마지막에 본 갈래(노트·패드)를 스스로 묻는다
    if app.state::<crate::state::Persist>().tabs_off().contains(&tab) && app.state::<Shell>().active().as_deref() != Some("settings") {
        return Ok(());
    }
    tabs::preload(&app, &tab)
}

/// 값 하나를 바꾼다 — 껍데기는 쓰지 않고 [`Reported::check`](값 검사 `route`)를 통과한 값만 그 앱 탭의 `__ergoSetSetting(id, 값)` 으로 넘긴다(쓰는 일은 앱이 한다).
#[tauri::command]
pub fn app_setting_set(app: AppHandle, tab: String, id: String, value: Value) -> Result<(), String> {
    if !APPS.contains(&tab.as_str()) {
        return Err(format!("설정을 알리는 앱 탭이 아니에요: {tab}"));
    }
    let checked = STATE.check(&tab, &id, &value)?;
    let wv = app.get_webview(&tabs::tab_label(&tab)).ok_or("그 앱 탭이 열려 있지 않아요")?;
    wv.eval(format!("window.__ergoSetSetting && window.__ergoSetSetting({}, {})", json!(id), checked)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 결함 찾기 1회차 2: 설정 탭이 만들어지는 동안 온 '갈래로 가기'는 준비 신호까지 기다렸다가 한 번만 나간다
    #[test]
    fn a_go_asked_before_the_settings_tab_loads_waits_for_its_ready_signal_once() {
        let go = Go::new();
        assert_eq!(go.take(), None, "기다리는 것이 없으면 아무것도 안 보낸다");
        go.put("pad");
        go.put("hub"); // 뒤의 부름이 앞의 것을 대신한다
        assert_eq!(go.take().as_deref(), Some("hub"));
        assert_eq!(go.take(), None, "한 번만");
        assert!(go_script("hu\"b").contains("\"hu\\\"b\""), "탭 이름은 JSON 으로 묶여 스크립트에 들어간다");
    }

    /// 앱 탭 이름표만 설정을 알릴 수 있다(앱 탭이 아닌 웹뷰는 못 알린다)
    #[test]
    fn only_app_tabs_can_report_settings() {
        assert_eq!(app_of("tab-note"), Some("note"));
        assert_eq!(app_of("tab-search"), None, "앱 탭이 아닌 웹뷰는 설정을 못 알린다");
        assert_eq!(app_of("settings"), None);
    }

    /// golden_·edge_: 막대의 새 판 알림 [보기]는 새 판 갈래 둘만 연다. 앱 탭은 무엇을 보내든 자기 갈래다
    #[test]
    fn golden_the_bar_opens_only_the_two_update_categories() {
        assert_eq!(cat_of(tabs::BAR, &json!({ "cat": "update" })), Some("update"));
        assert_eq!(cat_of(tabs::BAR, &json!({ "cat": "cad" })), Some("cad"));
        assert_eq!(cat_of(tabs::BAR, &json!({ "cat": "note" })), None);
        assert_eq!(cat_of(tabs::BAR, &Value::Null), None);
        assert_eq!(cat_of("tab-hub", &json!({ "cat": "cad" })), Some("hub"));
    }
}
