//! 보드(칸) — 원본 core/todo.py 의 `DEFAULT_BOARD`·`normalize_board`·`board_*`·`column_*`.

use chrono::NaiveDateTime;
use serde_json::{json, Value};

use super::rng::Rng;
use super::{is_true, jstr, s_of, Obj};

pub const WEEK_STARTS: [&str; 2] = ["mon", "sun"];
pub const WEEK_START_LABEL: [(&str, &str); 2] = [("mon", "월요일"), ("sun", "일요일")];

pub fn default_board() -> Obj {
    json!({
        "schema": 1,
        "week_start": "mon",
        "columns": [
            {"id": "todo", "name": "할 일", "done": false},
            {"id": "doing", "name": "진행 중", "done": false},
            {"id": "hold", "name": "보류", "done": false},
            {"id": "done", "name": "완료", "done": true},
        ],
    })
    .as_object()
    .cloned()
    .unwrap_or_default()
}

pub fn columns(board: &Obj) -> Vec<&Obj> {
    board.get("columns").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_object).collect()).unwrap_or_default()
}

pub fn done_column_id(board: &Obj) -> Option<String> {
    let cols = columns(board);
    cols.iter().find(|c| is_true(c, "done")).or(cols.last()).map(|c| s_of(c, "id").to_string())
}

pub fn column_ids(board: &Obj) -> Vec<String> {
    columns(board).iter().map(|c| s_of(c, "id").to_string()).collect()
}

pub fn column_name(board: &Obj, cid: &str) -> String {
    columns(board)
        .iter()
        .find(|c| s_of(c, "id") == cid)
        .map(|c| c.get("name").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| cid.to_string()))
        .unwrap_or_else(|| cid.to_string())
}

/// 모르는 칸 id 는 첫 칸으로 본다(파일의 값은 바꾸지 않는다)
pub fn effective_column(task: &Obj, board: &Obj) -> String {
    let ids = column_ids(board);
    let cid = task.get("column").and_then(Value::as_str).unwrap_or("");
    if ids.iter().any(|i| i == cid) {
        return cid.to_string();
    }
    ids.first().cloned().unwrap_or_else(|| cid.to_string())
}

pub fn is_done(task: &Obj, board: &Obj) -> bool {
    Some(effective_column(task, board)) == done_column_id(board)
}

/// board.json 내용 → (보드, 경고들). 모르는 키는 보존한다. 깨졌거나 칸이 없으면 기본 보드 사본.
pub fn normalize_board(data: &Value) -> (Obj, Vec<String>) {
    let mut warns = vec![];
    let Some(d) = data.as_object() else {
        return (default_board(), vec!["board.json 형식이 달라 기본 보드로 봅니다".to_string()]);
    };
    let mut b = d.clone();
    let ws = match b.get("week_start") {
        None => "mon".to_string(),
        Some(v) => v.as_str().map(str::to_string).unwrap_or_default(),
    };
    let ws = if WEEK_STARTS.contains(&ws.as_str()) && b.get("week_start").is_none_or(Value::is_string) {
        ws
    } else {
        let shown = b.get("week_start").map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())).unwrap_or_default();
        warns.push(format!("week_start '{shown}' 를 몰라 월요일로 봅니다"));
        "mon".to_string()
    };
    b.insert("week_start".into(), jstr(ws));
    let mut cols: Vec<Obj> = vec![];
    let mut seen: Vec<String> = vec![];
    if let Some(raw) = b.get("columns").and_then(Value::as_array) {
        for c in raw {
            let Some(c) = c.as_object() else {
                warns.push("칸 항목이 객체가 아니어서 건너뜀".to_string());
                continue;
            };
            let cid = c.get("id").and_then(Value::as_str).unwrap_or("");
            if cid.is_empty() || seen.iter().any(|s| s == cid) {
                warns.push(format!("칸 id 가 비었거나 겹쳐 건너뜀: {}", py_repr(c.get("id"))));
                continue;
            }
            seen.push(cid.to_string());
            let mut cc = c.clone();
            let name = match c.get("name") {
                None | Some(Value::Null) => cid.to_string(),
                Some(Value::String(s)) => s.clone(),
                Some(v) => v.to_string(),
            };
            cc.insert("name".into(), jstr(name));
            cc.insert("done".into(), Value::Bool(is_true(c, "done")));
            cols.push(cc);
        }
    }
    if cols.is_empty() {
        warns.push("board.json 에 칸이 없어 기본 보드로 봅니다".to_string());
        return (default_board(), warns);
    }
    let ndone = cols.iter().filter(|c| is_true(c, "done")).count();
    if ndone != 1 {
        warns.push(format!(
            "완료칸(done: true)이 {ndone}개 — 정확히 하나여야 합니다. 마지막 칸 '{}' 를 완료칸으로 봅니다",
            s_of(cols.last().unwrap(), "name")
        ));
        let n = cols.len();
        for (i, c) in cols.iter_mut().enumerate() {
            c.insert("done".into(), Value::Bool(i == n - 1));
        }
    }
    b.insert("columns".into(), Value::Array(cols.into_iter().map(Value::Object).collect()));
    b.entry("schema").or_insert(json!(1));
    (b, warns)
}

/// 파이썬 `repr` 비슷하게(오류 글용)
pub fn py_repr(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "None".to_string(),
        Some(Value::String(s)) => format!("'{s}'"),
        Some(Value::Bool(true)) => "True".to_string(),
        Some(Value::Bool(false)) => "False".to_string(),
        Some(other) => other.to_string(),
    }
}

/// 저장 전 검사 — 문제 문장들(비면 저장 가능)
pub fn board_problems(board: &Value) -> Vec<String> {
    let mut out = vec![];
    let Some(cols) = board.get("columns").and_then(Value::as_array).filter(|c| !c.is_empty()) else {
        return vec!["칸이 하나 이상 있어야 합니다".to_string()];
    };
    let ids: Vec<Option<&str>> = cols.iter().map(|c| c.get("id").and_then(Value::as_str)).collect();
    let mut uniq: Vec<Option<&str>> = ids.clone();
    uniq.sort();
    uniq.dedup();
    if uniq.len() != ids.len() || !ids.iter().all(|i| i.is_some_and(|s| !s.is_empty())) {
        out.push("칸 id 가 비었거나 겹칩니다".to_string());
    }
    if cols.iter().any(|c| c.get("name").map(|n| n.as_str().map(str::to_string).unwrap_or_else(|| n.to_string())).unwrap_or_default().trim().is_empty()) {
        out.push("칸 이름이 비었습니다".to_string());
    }
    let nd = cols.iter().filter(|c| c.get("done").is_some_and(super::truthy)).count();
    if nd != 1 {
        out.push(format!("완료칸은 정확히 하나여야 합니다 (지금 {nd}개)"));
    }
    if !board.get("week_start").and_then(Value::as_str).is_some_and(|w| WEEK_STARTS.contains(&w)) {
        out.push("주 시작 요일은 mon / sun 중 하나여야 합니다".to_string());
    }
    out
}

pub fn new_column_id(board: &Obj, now: NaiveDateTime, rng: &mut dyn Rng) -> String {
    let ids = column_ids(board);
    loop {
        let cid = format!("c{}-{:04x}", now.format("%Y%m%d%H%M%S"), rng.getrandbits(16));
        if !ids.contains(&cid) {
            return cid;
        }
    }
}

fn cols_mut(b: &mut Obj) -> &mut Vec<Value> {
    if !b.get("columns").is_some_and(Value::is_array) {
        b.insert("columns".into(), json!([]));
    }
    b.get_mut("columns").and_then(Value::as_array_mut).unwrap()
}

/// 칸 더하기 — (새 보드, 경고). 완료칸 앞에 넣는다(완료칸은 보통 맨 끝).
pub fn board_add_column(board: &Obj, name: &str, now: NaiveDateTime, rng: &mut dyn Rng) -> (Obj, String) {
    let name = name.trim();
    if name.is_empty() {
        return (board.clone(), "칸 이름을 입력하세요".to_string());
    }
    let mut b = board.clone();
    let cid = new_column_id(&b, now, rng);
    let cols = cols_mut(&mut b);
    let mut di = cols.iter().position(|c| c.get("done").is_some_and(super::truthy)).unwrap_or(cols.len());
    if di + 1 != cols.len() {
        di = cols.len();
    }
    cols.insert(di, json!({"id": cid, "name": name, "done": false}));
    (b, String::new())
}

pub fn board_rename_column(board: &Obj, cid: &str, name: &str) -> (Obj, String) {
    let name = name.trim();
    if name.is_empty() {
        return (board.clone(), "칸 이름을 입력하세요".to_string());
    }
    let mut b = board.clone();
    for c in cols_mut(&mut b) {
        if c.get("id").and_then(Value::as_str) == Some(cid) {
            c["name"] = jstr(name);
            return (b, String::new());
        }
    }
    (board.clone(), "그 칸을 찾을 수 없습니다".to_string())
}

pub fn board_move_column(board: &Obj, cid: &str, delta: i64) -> (Obj, String) {
    let mut b = board.clone();
    let cols = cols_mut(&mut b);
    let Some(i) = cols.iter().position(|c| c.get("id").and_then(Value::as_str) == Some(cid)) else {
        return (board.clone(), "그 칸을 찾을 수 없습니다".to_string());
    };
    let j = i as i64 + delta;
    if j < 0 || j as usize >= cols.len() {
        return (board.clone(), String::new());
    }
    cols.swap(i, j as usize);
    (b, String::new())
}

pub fn board_set_done(board: &Obj, cid: &str) -> (Obj, String) {
    if !column_ids(board).iter().any(|i| i == cid) {
        return (board.clone(), "그 칸을 찾을 수 없습니다".to_string());
    }
    let mut b = board.clone();
    for c in cols_mut(&mut b) {
        let is = c.get("id").and_then(Value::as_str) == Some(cid);
        c["done"] = Value::Bool(is);
    }
    (b, String::new())
}

/// 삭제 안 된 할 일이 남아 있으면 거부(몇 건인지 알려준다)
pub fn board_delete_column(board: &Obj, cid: &str, tasks: &[Obj]) -> (Obj, String) {
    if !column_ids(board).iter().any(|i| i == cid) {
        return (board.clone(), "그 칸을 찾을 수 없습니다".to_string());
    }
    if columns(board).len() <= 1 {
        return (board.clone(), "칸이 하나뿐이라 지울 수 없습니다".to_string());
    }
    let n = tasks.iter().filter(|t| !is_true(t, "deleted") && effective_column(t, board) == cid).count();
    if n > 0 {
        return (board.clone(), format!("'{}' 칸에 할 일이 {n}건 남아 있어 지울 수 없습니다. 먼저 다른 칸으로 옮기세요.", column_name(board, cid)));
    }
    if Some(cid.to_string()) == done_column_id(board) {
        return (board.clone(), "완료칸은 지울 수 없습니다. 다른 칸을 완료칸으로 지정한 뒤 지우세요.".to_string());
    }
    let mut b = board.clone();
    cols_mut(&mut b).retain(|c| c.get("id").and_then(Value::as_str) != Some(cid));
    (b, String::new())
}

pub fn count_live_in_column(tasks: &[Obj], board: &Obj, cid: &str) -> usize {
    tasks.iter().filter(|t| !is_true(t, "deleted") && effective_column(t, board) == cid).count()
}
