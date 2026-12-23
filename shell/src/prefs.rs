//! 설정 탭 [화면·창](R0746 가5): 테마·'X 누르면 트레이로'·노트와 패드 탭 보이기(패드 팩 결과 설명 줄은 나2 2단계에서 앱별 설정 한 틀 `app_settings.rs` 로 갔다 — 패드 탭이 자기 localStorage 에 쓴다). 값의 자리는 그대로다 — 테마는 공유 색 파일의 네 줄(`theme_share`가 맞춤),
//! 트레이는 허브 설정 `ui.tray_close`(허브 [창·알림]과 같은 칸 — 데이터 이름을 바꾸지 않는다). 탭 보이기는 이 PC 의 `shell-state.json`(`state.rs` 의 `tabs_off`). 새 저장소를 만들지 않고 있는 곳을 읽고 쓰는 문만 낸다(설정 탭만 받는다).
use crate::{colors, open_key, state::Persist, tabs, theme_share, tray};
use ergo_common::app_colors::{self as ac, Theme};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

/// 지금 테마: 색 파일의 껍데기 줄(`launcher.theme`) — 네 줄은 `theme_share` 가 같게 맞춘다. 색 파일을 못 찾으면 어둡게.
fn theme_now() -> Theme {
    ac::default_path().map_or(Theme::Dark, |p| ac::read_file_from(&p).theme_of(colors::APP))
}

fn name(t: Theme) -> &'static str {
    theme_share::look_name(t)
}

static PREFS: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn state_json(app: &AppHandle) -> Value {
    let off = app.state::<Persist>().tabs_off();
    let on = |id: &str| !off.iter().any(|o| o == id);
    json!({
        "tab_note": on("note"),
        "tab_pad": on("pad"),
        "theme": name(theme_now()),
        "tray_close": tray::tray_close_on(app),
        // 트레이 아이콘이 올라가 있지 않으면 X 는 바로 끝낸다 — 설정 줄에 그 사실을 덧붙이려고
        "tray_icon": tray::icon_up(),
        // 조합키로 바로 열기·윈도 시작 때 켜기(R0758, src/open_key.rs) — 윈도만
        "open_key": app.state::<Persist>().open_key(),
        "open_key_error": open_key::error(app),
        "open_key_ok": cfg!(windows),
        "autostart": open_key::autostart(),
        "autostart_ok": cfg!(windows),
    })
}

/// 값을 돌려준다(`theme`: "dark"|"light", `tray_close`: bool, `tray_icon`: 아이콘이 떠 있나, `open_key`·`open_key_error`·`open_key_ok`·`autostart`·`autostart_ok`, `tab_note`·`tab_pad`: 그 탭이 켜져 있나)
#[tauri::command(async)] // 디스크(색 파일)를 읽는다 — 주 스레드를 쓰지 않는다
pub fn prefs_state(app: AppHandle) -> Value {
    state_json(&app)
}

/// 값 하나를 바꾼다 — `theme`("dark"|"light", 모든 탭·껍데기가 곧바로 같은 테마)·`tray_close`(bool, 바로 적용)·`tab_note`·`tab_pad`(bool, 막대에 바로 적용)·`open_key`(문자열, "" = 지우기)·`autostart`(bool). 다른 키는 거절.
#[tauri::command(async)]
pub fn prefs_set(app: AppHandle, key: String, value: Value) -> Result<Value, String> {
    let _one = PREFS.lock().unwrap_or_else(|e| e.into_inner()); // 값 쓰기는 한 번에 하나 — 색 파일 읽기·공유·확인이 뒤섞이지 않게(결함 찾기 2회차 2)
    match (key.as_str(), &value) {
        ("theme", Value::String(s)) if s == "dark" || s == "light" => theme_share::share_or_revert(&app, Theme::from_value(s))?,
        ("tray_close", Value::Bool(on)) => {
            let st = app.try_state::<ergo_hub_plugin::AppState>().ok_or("허브 설정을 아직 못 읽었어요")?;
            st.save_ui(&[("tray_close", json!(on))])?;
            ergo_hub_plugin::settings_changed(&app); // 허브 [창·알림]이 열려 있으면 같은 값을 다시 읽는다
        }
        (key, Value::Bool(on)) if key.starts_with("tab_") => {
            let persist = app.state::<Persist>();
            persist.set_tab_off(&key["tab_".len()..], !on)?;
            tabs::bar_off(&app, &persist.tabs_off());
        }
        ("open_key", Value::String(s)) => open_key::set(&app, s)?,
        ("autostart", Value::Bool(on)) => open_key::set_autostart(*on)?,
        _ => return Err(format!("바꿀 수 없는 값입니다: {key}")),
    }
    Ok(state_json(&app))
}
