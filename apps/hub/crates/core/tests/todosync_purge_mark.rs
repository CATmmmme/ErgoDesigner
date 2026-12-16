//! 메모 영구 삭제(`memo_purge`, 앱이 실제로 파일을 지우는 유일한 길)가 동기화 상태 폴더에 '앱이 지웠다' 표시를 남기는지 — 연결한 기기에서만.
//! 환경변수(`ERGOHUB_TODO_DIR`·`LOCALAPPDATA`)를 바꾸므로 이 파일의 시험은 하나(`flow`)뿐이다. 값은 모두 지어낸 것.

use chrono::NaiveDate;
use drawbom_core::todosync::{app_env, Config};
use drawbom_core::tools::todo::api::call_at;
use serde_json::{json, Value};

fn c(name: &str, args: Value) -> Value {
    let now = NaiveDate::from_ymd_opt(2026, 11, 24).unwrap().and_hms_opt(9, 0, 0).unwrap();
    call_at(name, &args, now).unwrap_or_else(|e| panic!("{name} 실패: {e}"))
}

fn new_trashed_memo(body: &str) -> String {
    let id = c("memo_new", json!({"x": 0, "y": 0, "body": body}))["id"].as_str().map(str::to_string).unwrap_or_else(|| c("memo_list", json!({}))["items"].as_array().unwrap().iter().find(|n| n["body"] == body).unwrap()["id"].as_str().unwrap().to_string());
    c("memo_change", json!({"changes": {id.clone(): {"deleted": true}}}));
    id
}

fn purge(id: &str) {
    let r = c("memo_purge", json!({"ids": [id], "expected": {id: {"deleted": true, "project": null}}}));
    assert_eq!(r["count"], 1, "{r}");
}

#[test]
fn flow() {
    let td = tempfile::tempdir().unwrap();
    std::env::set_var("ERGOHUB_TODO_DIR", td.path().join("todo"));
    std::env::set_var("LOCALAPPDATA", td.path().join("local"));
    let state = td.path().join("local").join("ErgoHub").join("todo_sync");
    assert_eq!(app_env().state_dir, state, "앱의 동기화 상태 폴더");

    // 연결하지 않은 기기 — 영구 삭제해도 아무것도 쌓이지 않고 상태 폴더도 만들지 않는다
    let a = new_trashed_memo("연결 전 메모");
    purge(&a);
    assert!(!state.exists(), "연결하지 않은 기기에는 아무것도 쌓이지 않는다");

    // 연결한 기기 — 영구 삭제한 메모의 경로가 표시로 남는다(휴지통에 넣기만 한 것은 아니다)
    app_env().save_config(&Config { url: "https://a.b".into(), auto: true, name: "n".into(), ..Config::default() }).unwrap();
    let b = new_trashed_memo("연결 뒤 메모 B");
    let kept = new_trashed_memo("휴지통에만 둘 메모");
    purge(&b);
    let marks = app_env().load_purged();
    assert_eq!(marks.iter().cloned().collect::<Vec<_>>(), vec![format!("todo_notes/{b}.json")]);
    assert!(!marks.iter().any(|m| m.contains(&kept)));

    // 영구 삭제가 건너뛴 것(지운 메모가 아님)은 표시하지 않는다
    let live = c("memo_new", json!({"x": 0, "y": 0, "body": "살아 있는 메모"}));
    let live_id = live["id"].as_str().unwrap_or_default().to_string();
    let r = c("memo_purge", json!({"ids": [live_id], "expected": {}}));
    assert_eq!(r["count"], 0, "{r}");
    assert_eq!(app_env().load_purged().len(), 1);
}
