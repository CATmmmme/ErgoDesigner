//! 화면 시험용 — 한 줄에 JSON 하나 `{"id": n, "name": 명령, "args": {…}}` 를 표준입력으로 받아 진짜 규칙(`api::call_at`)을 돌리고
//! `{"id": n, "ok": 값}` 또는 `{"id": n, "err": 글}` 한 줄을 표준출력으로 돌려준다. 시험(tests/web/todo_check.mjs)이 헤드리스 크롬의 `/__rpc` 를 이리 잇는다.
//! 지금 시각은 환경변수 `TODO_NOW`(`2026-11-18T09:30:00`)로 고정할 수 있다. 자료 자리는 `ERGOHUB_TODO_DIR`(시험이 임시 폴더를 준다).
//! 실행: cargo build -p drawbom-core --example todo_serve

use std::io::{BufRead, Write};

use chrono::{Local, NaiveDateTime};
use drawbom_core::tools::todo::api::call_at;
use serde_json::{json, Value};

fn main() {
    let fixed = std::env::var("TODO_NOW").ok().and_then(|s| NaiveDateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M:%S").ok());
    let out = std::io::stdout();
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Ok(req) = serde_json::from_str::<Value>(&line) else { continue };
        let id = req["id"].clone();
        let name = req["name"].as_str().unwrap_or("");
        let now = fixed.unwrap_or_else(|| Local::now().naive_local());
        let res = match call_at(name, req.get("args").unwrap_or(&Value::Null), now) {
            Ok(v) => json!({"id": id, "ok": v}),
            Err(e) => json!({"id": id, "err": e}),
        };
        let mut o = out.lock();
        let _ = writeln!(o, "{res}");
        let _ = o.flush();
    }
}
