//! 도구별 명령(W2~W7) — 도구 하나가 파일 하나(`tools/<키>.rs`)를 가진다. 명령 이름은 **`<도구 키>_<동사>`**(예: `shortcuts_list`, `drawing_index_search`).
//! `route` 가 이름 머리(`<키>_`)로 그 도구의 처리기에 보낸다(플러그인 `plugin:hub|<명령>` 이 모두 여기로 온다 — 떠 있는 창 `float_*` 는 `float` 모듈, R0748) — 아래 줄은 틀이 미리 일곱 다 적어 두었으므로 도구를 옮길 때 **이 파일은 고치지 않는다**.
//! 이름 머리가 겹치지 않게 도구 키 사이에 접두 관계가 없다(drawing_path·drawing_index·bom_check·bom_compare 는 서로 다른 머리).

mod shortcuts; // W2 바로가기
mod drawing_path; // W3 도면 복사
mod drawing_index; // W4 도면 검색
mod bom_compare; // W5 BOM 비교
mod bom_check; // W6 BOM 검사
mod dwg_edit; // W6 도면 수정
mod todo; // W7 할 일 관리

use tauri::ipc::Invoke;

/// 모든 `invoke` 가 지나는 곳 — 도구 명령이면 그 도구 처리기로, 아니면 틀·공통 처리기(`cmd::handler`)로.
pub fn route(inv: Invoke) -> bool {
    let name = inv.message.command().to_string();
    if name.starts_with("shortcuts_") {
        return shortcuts::handler()(inv);
    }
    if name.starts_with("drawing_path_") {
        return drawing_path::handler()(inv);
    }
    if name.starts_with("drawing_index_") {
        return drawing_index::handler()(inv);
    }
    if name.starts_with("bom_compare_") {
        return bom_compare::handler()(inv);
    }
    if name.starts_with("bom_check_") {
        return bom_check::handler()(inv);
    }
    if name.starts_with("dwg_edit_") {
        return dwg_edit::handler()(inv);
    }
    if name.starts_with("todo_") {
        return todo::handler()(inv);
    }
    if name.starts_with("todosync_") {
        return crate::sync::handler()(inv); // 할 일 동기화(R0688)
    }
    if name.starts_with("float_") {
        return float_route(inv);
    }
    if name.starts_with("conf_") {
        return crate::conf::handler()(inv);
    }
    if name.starts_with("update_") {
        return crate::conf::handler()(inv);
    }
    if name.starts_with("feedback_") {
        return crate::conf::handler()(inv);
    }
    crate::cmd::handler()(inv)
}

/// 떠 있는 창 명령(R0748) — 데스크톱에서 호스트가 떠 있는 창을 켰고 허브 자료가 준비됐을 때만 처리기로 보낸다. 아니면 이유를 적어 거절한다(안 올린 상태를 `State` 로 꺼내면 명령이 죽는다).
#[cfg(desktop)]
fn float_route(inv: Invoke) -> bool {
    use tauri::Manager;
    if inv.message.webview().try_state::<crate::float::FloatState>().is_some() {
        return crate::float::handler()(inv);
    }
    inv.resolver.reject(serde_json::Value::String(FLOAT_OFF_MSG.to_string()));
    true
}

/// 안드로이드는 앱당 창이 하나라 떠 있는 창이 없다 — 화면이 오류 글을 상태 줄에 보인다
#[cfg(mobile)]
fn float_route(inv: Invoke) -> bool {
    inv.resolver.reject(serde_json::Value::String(FLOAT_OFF_MSG.to_string()));
    true
}

#[cfg(desktop)]
const FLOAT_OFF_MSG: &str = "이 앱에서는 떠 있는 창을 쓸 수 없습니다(허브 자료를 열지 못했거나 떠 있는 창을 켜지 않은 앱)";
#[cfg(mobile)]
const FLOAT_OFF_MSG: &str = "안드로이드에서는 떠 있는 창을 쓸 수 없습니다";
