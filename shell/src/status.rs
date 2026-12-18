//! 막대 오른쪽의 상태 점(R0746 가10, 사용자 2026-12-10 "상태 점 하나") — 볼트 이름·대기 중 볼트를 한 곳에 모은다.
//! 값은 이미 껍데기가 아는 것을 그대로 모을 뿐이다: 볼트는 `vault::state_json`.
//! 막대(`web/bar.js`)만 `shell_status` 를 받고(capabilities/bar.json), 값이 바뀌는 자리(볼트 정하기)가 `changed` 로 막대에 밀어 주며 막대는 창이 다시 보일 때도 한 번 읽는다.
//! 점을 누르면 설정 탭이 열린다(`shell_switch_tab`, 새 명령 없음). 판단(점 색·글)은 웹 쪽 몫이라 여기는 값만 준다.
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

use crate::{tabs, vault, vault_settings};

fn folder_name(path: &Value) -> Value {
    match path.as_str().filter(|s| !s.is_empty()) {
        Some(p) => json!(std::path::Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.to_string())),
        None => Value::Null,
    }
}

/// 막대가 그리는 상태. `vault`: `name`(설정에 적힌 볼트, 없으면 지금 쓰는 볼트)·`saved_name`(설정에 적힌 볼트 — 지우면 null)·`active_name`(지금 쓰는 볼트)·`pending`(둘이 달라 다음에 켤 때 적용)·`missing`(적힌 폴더가 없음).
/// `held`: 이번 실행에서 설정을 건드리지 않고 연 영역 탭(`note`·`pad`, 보류 — 볼트의 설정 파일이 아직 안 내려왔거나 깨짐, R0743). `held_arrived`: 그중 파일이 그 뒤 내려와 다시 시작하면 적용되는 것. 둘 다 비어 있으면 정상.
pub fn state_json(app: &AppHandle) -> Value {
    let v = vault::state_json(app);
    let saved = folder_name(&v["saved"]);
    let active = folder_name(&v["active"]);
    let name = if saved.is_null() { active.clone() } else { saved.clone() };
    let held = app.state::<vault::Vault>().active_dir().map(|d| vault_settings::held_areas(&d)).unwrap_or_default();
    let (arrived, held): (Vec<_>, Vec<_>) = held.into_iter().partition(|(_, arrived)| *arrived);
    let (arrived, held): (Vec<&str>, Vec<&str>) = (arrived.into_iter().map(|a| a.0).collect(), held.into_iter().map(|a| a.0).collect());
    json!({
        "held": held,
        "held_arrived": arrived,
        "vault": { "name": name, "saved_name": saved, "active_name": active, "pending": v["pending"], "missing": v["missing"] },
    })
}

/// 막대의 상태 점이 읽는다(막대 웹뷰만)
#[tauri::command(async)]
pub fn shell_status(app: AppHandle) -> Value {
    state_json(&app)
}

/// 볼트 상태가 바뀌었음을 막대에 알린다(막대가 아직 없으면 만들어질 때 스스로 읽는다)
pub fn changed(app: &AppHandle) {
    if let Some(bar) = app.get_webview(tabs::BAR) {
        let _ = bar.eval("window.__barStatusChanged && window.__barStatusChanged()");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_name_is_the_last_part_or_null() {
        assert_eq!(folder_name(&json!("/home/a/볼트")), json!("볼트"));
        assert_eq!(folder_name(&json!("C:\\Users\\a\\Documents\\볼트")), json!(if cfg!(windows) { "볼트" } else { "C:\\Users\\a\\Documents\\볼트" }));
        assert_eq!(folder_name(&json!("")), Value::Null);
        assert_eq!(folder_name(&Value::Null), Value::Null);
    }
}
