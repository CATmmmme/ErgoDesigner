//! 앱 사이 링크의 허브 쪽 문(R0726 연동 2단계, ErgoDesigner `docs/연동.md` §2·§3). 껍데기(ErgoDesigner)의 명령 `ergo_task_new`·`ergo_peek` 가 부르는 **Rust 공개 함수**다 —
//! `#[tauri::command]` 가 아니라서 허브 권한 묶음(`hub:default`)에 올라가지 않고, 노트·패드 탭은 `plugin:hub|…` 를 여전히 부르지 못한다(껍데기의 좁은 문 하나만 이 함수에 닿는다).
//! 규칙은 모두 core(`tools::todo::link`·`search`) — 여기는 자료 준비 여부 확인과 시계만 붙인다.

use drawbom_core::tools::todo::link as core_link;
use drawbom_core::tools::todo::store::Store;
use serde_json::Value;

fn ready() -> Result<Store, String> {
    match crate::startup_error() {
        Some(why) => Err(format!("허브 자료를 준비하지 못했습니다: {why}")),
        None => Ok(Store::open()),
    }
}

/// 보드 첫 칸 맨 위에 할 일을 만든다(저장까지). `links` 는 `(링크, 이름표)` — 링크 글자는 호출한 쪽(껍데기)이 이미 검사했다. 새 할 일 id 를 돌려준다.
/// 파일을 읽고 쓰므로(잠금 대기 포함) 창 스레드에서 부르지 않는다.
pub fn task_new(title: &str, note: &str, links: &[(String, String)]) -> Result<String, String> {
    core_link::task_new_now(&ready()?, title, note, links).map_err(|e| e.to_string())
}

/// 허브 항목 하나의 지금 상태(노트 링크 카드용). 종류는 `task|memo|meeting|schedule`. 없는 항목은 `found:false`.
pub fn peek(kind: &str, id: &str) -> Result<Value, String> {
    core_link::peek(&ready()?, kind, id)
}

/// 노트가 옮겨지거나 이름이 바뀌었을 때 메모판의 노트 카드를 따라가게 한다(껍데기 `ergo_note_moved`). `moves` 는 `(옛 경로, 새 경로, 새 링크 줄)`. 고친 카드 수.
pub fn notes_moved(vault: &str, moves: &[(String, String, String)]) -> Result<usize, String> {
    core_link::notes_moved(&ready()?, vault, moves).map_err(|e| e.to_string())
}

/// 한 곳에서 찾기(R0726 3단계, ErgoDesigner `ergo_search`)의 허브 몫 — 할 일·메모·회의·일정(지운 것 제외)의 제목·본문에서 `query` 의 낱말이 모두 든 것. `limit` 은 호출한 쪽이 정한 상한(core 가 200 으로 다시 자른다).
/// 파일을 읽으므로(수백 개 수준) 창 스레드에서 부르지 않는다. 결과 한 줄 `{kind, id, title, snippet, when, done?}` — 링크 글자는 껍데기가 만든다.
pub fn search(query: &str, limit: usize) -> Result<Vec<Value>, String> {
    Ok(drawbom_core::tools::todo::search::search(&ready()?, query, limit))
}

pub use drawbom_core::tools::todo::search::Cand as Item;

/// 뜻으로 찾기(ErgoDesigner `embed.rs`, R0740)의 글감 — 지우지 않은 할 일·메모·회의·일정 모두(`search` 와 같은 범위, 도면 색인 제외). 파일을 읽으므로 창 스레드에서 부르지 않는다.
pub fn items() -> Result<Vec<Item>, String> {
    Ok(drawbom_core::tools::todo::search::items(&ready()?))
}
