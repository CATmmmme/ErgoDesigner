//! 패드 폴더 설정(4d 앞단, 사용자 2026-12-05 "디자이너 설정에 칸 하나") — 노트의 `ergo://pad/` 링크(만들기·열기)가 설치본에서도 동작하게 하는 기준 폴더를 설정 탭에서 정한다.
//! - 저장: 껍데기 설정 파일(`<자리>/settings.json`, `src/update.rs` 의 `read_settings`·`save_settings` — 업데이트 확인 폴더와 같은 파일·같은 자리)의 `pad_folder` 한 칸(경로 글자, 지우면 null).
//!   새 파일·새 자리를 만들지 않는다. 옛 파일에 이 칸이 없으면 '정하지 않음'이다. 파일이 있는데 읽지 못하면 저장을 거절한다(다른 칸을 지우지 않게, `update::save_settings`).
//! - 반영: 정하거나 지우면 `links::PadFolder` 의 저장값이 곧바로 바뀐다(다시 켜지 않아도 패드 [링크 복사]·`ergo://pad/` 열기가 따른다). 저장과 메모리 반영은 같은 자물쇠 안에서 한다.
//!   이미 떠 있는 패드 탭은 바뀐 것을 스스로 알 수 없어 껍데기가 `window.__ergoLinkRecheck()`(패드 `app.js`)를 불러 [링크 복사] 단추를 다시 켜고 끈다.
//!   시험 인자 `--pad-folder` 가 있으면 그것이 저장값보다 앞선다(`PadFolder::get`).
//! - 검사: 받는 폴더는 `PadFolder::check`(전체 경로·`canonicalize` 로 있는 폴더, 받은 경로는 깎지 않는다) — 없는 폴더는 거절하고 설정은 그대로 둔다.
//!   사용자가 정한 폴더에 닿는 호출(검사·있는지 보기)은 네트워크 폴더가 끊기면 안 돌아올 수 있어 모두 `links::within`(상한 뒤 "패드 폴더에 닿지 못했어요")으로 감싸고 비동기 명령에서만 부른다.
//! - 웹 쪽 명령은 셋뿐이고 설정 탭만 받는다(`capabilities/tab-settings.json`): `pad_folder_state`·`pad_folder_pick`(폴더 대화 상자 → 검사 → 저장)·`pad_folder_clear`.
//!   웹이 경로 글자를 직접 보내는 명령은 없다 — 폴더는 대화 상자로만 정해진다(시험은 `PadFolder::set_pick_hook` 으로 대화 상자의 답을 대신한다).
//! - 시험 실행(`--bench`·`--smoke-update`·`--state-probe`)은 `ERGODESIGNER_STATE_DIR` 이 시험 폴더로 돌려져 있을 때만 설정 파일을 읽고 쓴다 — 아니면 진짜 사용자 설정 파일을 건드리지 않고 메모리로만 돈다.
use crate::{
    links::{self, PadFolder},
    update,
};
use serde_json::{json, Value};
use std::{path::PathBuf, sync::Mutex};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

/// 설정 파일의 칸 이름
const KEY: &str = "pad_folder";
/// 한 볼트가 있는 동안은 패드 폴더가 볼트 안 `패드/` 로 정해진다(R0739) — 고르기·지우기를 거절하는 말
const VAULT_HOLDS: &str = "한 볼트를 쓰는 동안 패드 폴더는 볼트 안 '패드' 폴더로 정해져요 — 위 한 볼트를 지우면 직접 정할 수 있어요";
/// 저장(파일)과 메모리 반영을 한 덩어리로 — 두 명령이 겹쳐도 파일과 메모리가 서로 다른 값으로 끝나지 않는다
static COMMIT: Mutex<()> = Mutex::new(());

/// 설정 파일을 읽고 써도 되는가 — 시험 실행이 진짜 사용자 설정 파일을 건드리지 않게(시험 상태 폴더로 돌린 경우만 허용)
pub(crate) fn file_ok() -> bool {
    !crate::theme_share::is_test_run() || std::env::var_os(update::ENV_STATE_DIR).is_some_and(|v| !v.is_empty())
}

/// 시작 때 저장값을 읽는다(없거나 빈 글자·글자 아님이면 정하지 않음). 폴더가 아직 있는지는 여기서 보지 않는다 — 화면이 '찾을 수 없어요'로 알린다.
pub fn load_saved() -> Option<PathBuf> {
    file_ok().then(update::read_settings).and_then(|s| saved_of(&s))
}

pub(crate) fn saved_of(settings: &serde_json::Map<String, Value>) -> Option<PathBuf> {
    settings.get(KEY).and_then(Value::as_str).filter(|s| !s.is_empty()).map(PathBuf::from)
}

fn text(p: &Option<PathBuf>) -> Value {
    json!(p.as_ref().map(|p| p.to_string_lossy().into_owned()))
}

/// 화면이 그리는 상태 — `saved`(설정에 적힌 폴더)·`forced`(시험 인자가 정한 폴더)·`effective`(지금 쓰는 폴더)·`exists`(지금 쓰는 폴더가 실제로 있는가)·`unreachable`(있는지 보다가 상한을 넘겼는가)
pub async fn state_json(app: &AppHandle) -> Value {
    let pf = app.state::<PadFolder>();
    let effective = pf.get();
    let looked = match effective.clone() {
        Some(p) => links::within_async(move || Ok(p.is_dir())).await,
        None => Ok(false),
    };
    json!({ "saved": text(&pf.saved()), "forced": text(&pf.forced()), "vault": text(&pf.vault_default()), "effective": text(&effective), "exists": looked.as_ref().is_ok_and(|e| *e), "unreachable": looked.is_err() })
}

/// 이미 떠 있는 패드 탭에 패드 폴더가 바뀌었음을 알린다 — 패드 화면은 [링크 복사] 가능 여부를 처음 한 번만 확인하므로 다시 확인하게 한다(탭이 아직 없으면 만들어질 때 스스로 확인한다)
fn notify_pad_tab(app: &AppHandle) {
    if let Some(wv) = app.get_webview(&crate::tabs::tab_label("pad")) {
        let _ = wv.eval("window.__ergoLinkRecheck && window.__ergoLinkRecheck()");
    }
}

/// 확인된 폴더를 설정 파일에 적고(시험이 진짜 파일을 건드리면 안 되는 때는 건너뜀) 메모리에 반영한다. 파일 쓰기가 실패하면 메모리도 그대로다.
fn commit(app: &AppHandle, folder: Option<PathBuf>) -> Result<(), String> {
    let _one = COMMIT.lock().unwrap_or_else(|e| e.into_inner());
    if file_ok() {
        update::save_settings(&[(KEY, json!(folder.as_ref().map(|f| f.to_string_lossy().into_owned())))])?;
    }
    app.state::<PadFolder>().set_saved(folder);
    crate::sync::pad_folder_changed(app); // 디자이너 동기화의 계산서 영역·노트의 건너뛸 자리(R0739 4d)
    Ok(())
}

/// 폴더를 확인하고 설정에 적은 뒤 곧바로 반영한다. 거절이면 아무것도 바꾸지 않는다.
async fn apply(app: &AppHandle, path: PathBuf) -> Result<(), String> {
    let folder = links::within_async(move || PadFolder::check(&path)).await?;
    commit(app, Some(folder))
}

pub fn clear(app: &AppHandle) -> Result<(), String> {
    commit(app, None)?;
    notify_pad_tab(app);
    Ok(())
}

#[tauri::command]
pub async fn pad_folder_state(app: AppHandle) -> Value {
    state_json(&app).await
}

/// [고르기] — 폴더 대화 상자(취소하면 `picked: false`, 아무것도 안 바뀐다)에서 고른 폴더를 확인·저장한다. 거절 글은 그대로 오류로 돌려준다.
#[tauri::command]
pub async fn pad_folder_pick(app: AppHandle) -> Result<Value, String> {
    let pf = app.state::<PadFolder>();
    if pf.vault_default().is_some() && !pf.probing() {
        return Err(VAULT_HOLDS.into());
    }
    let answer = if pf.probing() {
        None // 권한 표 시험(`--bench`)이 부르는 중 — 대화 상자도 변경도 없다
    } else if let Some(a) = pf.take_pick_hook() {
        a
    } else {
        let saved = pf.saved();
        let start = links::within_async(move || Ok(saved.filter(|p| p.is_dir()))).await.ok().flatten(); // 끊긴 폴더면 시작 자리 없이 연다
        let h = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let mut d = h.dialog().file().set_title("패드 폴더 고르기");
            if let Some(s) = start {
                d = d.set_directory(s);
            }
            if let Some(w) = h.get_window(crate::tabs::MAIN) {
                d = d.set_parent(&w);
            }
            d.blocking_pick_folder().and_then(|f| f.into_path().ok())
        })
        .await
        .map_err(|e| format!("폴더 대화 상자를 열지 못했어요: {e}"))?
    };
    let picked = answer.is_some();
    if let Some(p) = answer {
        apply(&app, p).await?;
        notify_pad_tab(&app);
    }
    let mut v = state_json(&app).await;
    v["picked"] = json!(picked);
    Ok(v)
}

#[tauri::command]
pub async fn pad_folder_clear(app: AppHandle) -> Result<Value, String> {
    if app.state::<PadFolder>().vault_default().is_some() && !app.state::<PadFolder>().probing() {
        return Err(VAULT_HOLDS.into());
    }
    if !app.state::<PadFolder>().probing() {
        clear(&app)?;
    }
    Ok(state_json(&app).await)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Map;

    fn obj(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    /// 설정 파일에서 읽는 값: 없음·null·빈 글자·글자 아님은 '정하지 않음', 글자는 있는 그대로(깎지 않는다)
    #[test]
    fn saved_value_is_read_from_the_settings_map() {
        assert_eq!(saved_of(&obj(json!({}))), None);
        assert_eq!(saved_of(&obj(json!({ "pad_folder": null }))), None);
        assert_eq!(saved_of(&obj(json!({ "pad_folder": "" }))), None);
        assert_eq!(saved_of(&obj(json!({ "pad_folder": 5 }))), None);
        assert_eq!(saved_of(&obj(json!({ "pad_folder": "/a/패드", "update_dir": "/u" }))), Some(PathBuf::from("/a/패드")));
        assert_eq!(saved_of(&obj(json!({ "pad_folder": " /a/ 패드 " }))), Some(PathBuf::from(" /a/ 패드 ")), "이름 안 공백도 이름이다");
    }
}
