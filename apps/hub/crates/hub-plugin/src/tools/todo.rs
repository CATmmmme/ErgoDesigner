//! 할 일 관리(W7) 의 화면 명령 — 규칙은 `drawbom_core::tools::todo`, 화면은 `web/js/tools/todo.js`·`web/js/tools/todo/`.
//! 화면이 보내는 명령은 `todo_call` 하나이고 `{ name, args }` 를 [`drawbom_core::tools::todo::api::call`] 로 넘긴다(명령 이름 목록은 그쪽 `dispatch`).
//! 파일을 읽고 쓰므로(잠금 대기 포함) 창 스레드를 막지 않게 `async` 로 둔다.

use serde_json::Value;

/// 화면 → 규칙 한 번 호출. 오류는 사용자에게 보일 글(화면이 상태 줄·대화 상자로 보인다)
#[tauri::command(async)]
fn todo_call(name: String, args: Option<Value>) -> Result<Value, String> {
    drawbom_core::tools::todo::api::call(&name, &args.unwrap_or(Value::Null))
}

pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![todo_call]
}
