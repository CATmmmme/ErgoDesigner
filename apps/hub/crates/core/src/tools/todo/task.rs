//! 할 일 — 원본 core/todo.py 의 할 일 부분: 상수·검증·칸 옮기기·완료 체크·순서값·새 할 일·'확인 대기'.

use chrono::{NaiveDate, NaiveDateTime};
use serde_json::{json, Value};

use super::board::{column_ids, column_name, done_column_id, effective_column};
use super::dates::{date_of, iso_date, iso_now, parse_stamp, strict_date};
use super::rng::{uuid4_hex, Rng};
use super::{is_true, jnum, jstr, num_of, s_of, Obj};

pub const SCHEMA: i64 = 1;
pub const PRIORITIES: [&str; 3] = ["high", "normal", "low"];
pub const PRIORITY_LABEL: [(&str, &str); 3] = [("high", "높음"), ("normal", "보통"), ("low", "낮음")];

pub fn priority_rank(p: Option<&str>) -> i64 {
    match p {
        Some("high") => 0,
        Some("normal") => 1,
        Some("low") => 2,
        _ => 1,
    }
}
pub const ORDER_STEP: f64 = 1000.0; // 재번호 간격
pub const ORDER_MIN_GAP: f64 = 1e-6; // 이웃 순서값 간격이 이보다 좁으면 그 칸만 재번호
pub const DONE_HIDE_DAYS: i64 = 14; // 완료칸에서 이 일수가 지난 카드는 기본으로 숨긴다
pub const REQUIRED_KEYS: [&str; 4] = ["id", "title", "column", "order"];
pub const PENDING_KEY: &str = "pending_confirm";
pub const DONE_PREV_KEY: &str = "done_prev";
pub const WORKNOTE_KEY: &str = "worknote";

/// 파일에서 읽은 객체 → (할 일 또는 None, 경고문). None 이면 건너뛸 파일. 모르는 키는 그대로 둔다(되쓸 때 보존).
pub fn check_task_dict(d: &Value, stem: &str) -> (Option<Obj>, String) {
    let Some(d) = d.as_object() else {
        return (None, "최상위가 객체가 아님".into());
    };
    for k in REQUIRED_KEYS {
        if !d.contains_key(k) {
            return (None, format!("필수키 없음: {k}"));
        }
    }
    let Some(id) = d["id"].as_str().filter(|s| !s.is_empty()) else {
        return (None, "id 가 문자열이 아님".into());
    };
    if id != stem {
        return (None, format!("id({id})와 파일명이 다름"));
    }
    if !d["title"].is_string() {
        return (None, "title 이 문자열이 아님".into());
    }
    if !d["column"].is_string() {
        return (None, "column 이 문자열이 아님".into());
    }
    match &d["order"] {
        Value::Number(n) if n.as_f64().is_some_and(f64::is_finite) => {}
        _ => return (None, "order 가 수치가 아님".into()),
    }
    for k in ["start", "due"] {
        if let Some(v) = d.get(k) {
            if !v.is_null() && strict_date(Some(v)).is_none() {
                return (None, format!("날짜 형식 오류: {k}={}", super::board::py_repr(Some(v))));
            }
        }
    }
    if let Some(v) = d.get("done_at") {
        if !v.is_null() && parse_stamp(Some(v)).is_none() {
            return (None, format!("날짜 형식 오류: done_at={}", super::board::py_repr(Some(v))));
        }
    }
    let mut t = d.clone();
    for (k, dv) in [
        ("schema", json!(1)),
        ("note", json!("")),
        ("priority", json!("normal")),
        ("start", Value::Null),
        ("due", Value::Null),
        ("created", json!("")),
        ("updated", json!("")),
        ("done_at", Value::Null),
        ("deleted", json!(false)),
    ] {
        t.entry(k).or_insert(dv);
    }
    let mut warn = String::new();
    if !t["priority"].as_str().is_some_and(|p| PRIORITIES.contains(&p)) {
        let shown = t["priority"].as_str().map(str::to_string).unwrap_or_else(|| t["priority"].to_string());
        warn = format!("priority '{shown}' 를 몰라 보통으로 봅니다");
        t.insert("priority".into(), jstr("normal"));
    }
    if !t["deleted"].is_boolean() {
        let b = super::truthy(&t["deleted"]);
        t.insert("deleted".into(), Value::Bool(b));
    }
    if !t["note"].is_string() {
        let n = if t["note"].is_null() { String::new() } else { t["note"].to_string() };
        t.insert("note".into(), jstr(n));
    }
    (Some(t), warn)
}

/// 편집 저장 전 검사 — 경고(=거부 사유)들
pub fn validate_task(t: &Obj, board: Option<&Obj>) -> Vec<String> {
    let mut out = vec![];
    if t.get("title").map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())).filter(|_| !t["title"].is_null()).unwrap_or_default().trim().is_empty() {
        out.push("제목을 입력하세요".to_string());
    }
    for (k, lab) in [("start", "시작일"), ("due", "마감일")] {
        if let Some(v) = t.get(k) {
            if !v.is_null() && strict_date(Some(v)).is_none() {
                out.push(format!("{lab} 형식이 틀렸습니다: {}", super::board::py_repr(Some(v))));
            }
        }
    }
    if let (Some(st), Some(du)) = (date_of(t, "start"), date_of(t, "due")) {
        if st > du {
            out.push(format!("시작일({})이 마감일({})보다 늦습니다", iso_date(st), iso_date(du)));
        }
    }
    if !t.get("priority").and_then(Value::as_str).is_some_and(|p| PRIORITIES.contains(&p)) {
        out.push("우선순위는 높음/보통/낮음 중 하나여야 합니다".to_string());
    }
    if let Some(b) = board {
        let ids = column_ids(b);
        let col = t.get("column").and_then(Value::as_str);
        if !col.is_some_and(|c| ids.iter().any(|i| i == c)) {
            let first = ids.first().cloned().unwrap_or_else(|| "?".into());
            out.push(format!("모르는 칸 '{}' — 첫 칸 '{}' 로 봅니다", col.unwrap_or("None"), column_name(b, &first)));
        }
    }
    out
}

pub fn is_pending(task: &Obj) -> bool {
    task.get(PENDING_KEY).is_some_and(Value::is_object)
}

/// 칸을 바꾼 **사본**. 완료칸으로 들어가면 `done_at` 을 채우고, 빼면 None.
pub fn move_to_column(task: &Obj, column_id: &str, board: &Obj, now: NaiveDateTime, rng: &mut dyn Rng) -> Obj {
    let mut t = task.clone();
    let done = done_column_id(board);
    let was_done = Some(effective_column(task, board)) == done;
    t.insert("column".into(), jstr(column_id));
    if Some(column_id.to_string()) == done {
        if !(was_done && t.get("done_at").is_some_and(super::truthy)) {
            t.insert("done_at".into(), jstr(iso_now(now)));
            t.insert("completion_id".into(), jstr(uuid4_hex(rng)));
        }
    } else {
        t.insert("done_at".into(), Value::Null);
        t.remove("completion_id");
        t.remove(PENDING_KEY); // 완료칸에서 빼면 '확인 대기'도 없앤다(0.5.0)
    }
    t
}

/// 완료 체크칸(1.0.0) — `done` 이면 완료칸으로(전 칸을 `done_prev` 에 적음), 아니면 완료 전 칸으로 옮긴 **사본**. 이미 그 상태면 None.
pub fn check_done(task: &Obj, board: &Obj, now: NaiveDateTime, done: bool, rng: &mut dyn Rng) -> Option<Obj> {
    let dc = done_column_id(board)?;
    let cur = effective_column(task, board);
    if done {
        if cur == dc {
            return None;
        }
        let mut t = move_to_column(task, &dc, board, now, rng);
        t.insert(DONE_PREV_KEY.into(), jstr(cur));
        return Some(t);
    }
    if cur != dc {
        return None;
    }
    let ids = column_ids(board);
    let ok = |p: &Option<String>| p.as_ref().is_some_and(|p| ids.contains(p) && *p != dc);
    let mut prev = task.get(DONE_PREV_KEY).and_then(Value::as_str).map(str::to_string);
    if !ok(&prev) {
        prev = if is_pending(task) { task[PENDING_KEY].get("prev").and_then(Value::as_str).map(str::to_string) } else { None };
    }
    if !ok(&prev) {
        prev = ids.iter().find(|c| **c != dc).or(ids.first()).cloned();
    }
    let mut t = move_to_column(task, prev.as_deref()?, board, now, rng);
    t.remove(DONE_PREV_KEY);
    Some(t)
}

/// 날짜가 지난 할 일 — 마감이 오늘보다 앞이고 아직 완료 전
pub fn is_overdue(task: &Obj, board: &Obj, today: NaiveDate) -> bool {
    date_of(task, "due").is_some_and(|d| d < today) && !super::board::is_done(task, board)
}

/// 완료 후 `days` 일이 지난 카드인가(완료칸에서 기본으로 숨긴다)
pub fn done_hidden(task: &Obj, today: NaiveDate, days: i64) -> bool {
    parse_stamp(task.get("done_at")).is_some_and(|s| (today - s.date()).num_days() > days)
}

pub fn order_of(t: &Obj) -> f64 {
    num_of(t, "order", 0.0)
}

pub fn sort_by_order(tasks: &[Obj]) -> Vec<Obj> {
    let mut v = tasks.to_vec();
    v.sort_by(|a, b| order_of(a).partial_cmp(&order_of(b)).unwrap_or(std::cmp::Ordering::Equal).then_with(|| s_of(a, "id").cmp(s_of(b, "id"))));
    v
}

pub fn column_tasks(tasks: &[Obj], board: &Obj, cid: &str) -> Vec<Obj> {
    let v: Vec<Obj> = tasks.iter().filter(|t| !is_true(t, "deleted") && effective_column(t, board) == cid).cloned().collect();
    sort_by_order(&v)
}

// ---- 순서값 ----
/// 두 이웃 순서값 사이의 값. None 은 "그쪽 이웃 없음". 간격이 `ORDER_MIN_GAP` 보다 좁으면 None(→ 그 칸만 재번호).
pub fn order_between(prev: Option<f64>, nxt: Option<f64>) -> Option<f64> {
    match (prev, nxt) {
        (None, None) => Some(ORDER_STEP),
        (None, Some(n)) => Some(n - ORDER_STEP),
        (Some(p), None) => Some(p + ORDER_STEP),
        (Some(p), Some(n)) => {
            if n - p < ORDER_MIN_GAP {
                return None;
            }
            let mid = (p + n) / 2.0;
            if p < mid && mid < n {
                Some(mid)
            } else {
                None
            }
        }
    }
}

/// 지금 순서 그대로 1000 간격으로 다시 매긴 `{id: order}`
#[cfg(test)]
pub fn renumber(col: &[Obj]) -> Vec<(String, f64)> {
    sort_by_order(col).iter().enumerate().map(|(i, t)| (s_of(t, "id").to_string(), ORDER_STEP * (i as f64 + 1.0))).collect()
}

/// 칸 안 `index` 자리(옮기는 카드를 뺀 목록 기준)에 넣을 때 바꿀 순서값 `[(id, order)]`. 보통은 옮긴 카드 하나, 간격이 모자라면 그 칸 전체 중 값이 실제로 바뀌는 카드들.
pub fn plan_move(col_tasks: &[Obj], moved_id: &str, index: i64) -> Vec<(String, f64)> {
    let rest: Vec<Obj> = sort_by_order(col_tasks).into_iter().filter(|t| s_of(t, "id") != moved_id).collect();
    let index = index.clamp(0, rest.len() as i64) as usize;
    let prev = (index > 0).then(|| order_of(&rest[index - 1]));
    let nxt = (index < rest.len()).then(|| order_of(&rest[index]));
    if let Some(val) = order_between(prev, nxt) {
        return vec![(moved_id.to_string(), val)];
    }
    let mut seq: Vec<String> = rest.iter().map(|t| s_of(t, "id").to_string()).collect();
    seq.insert(index, moved_id.to_string());
    let mut out = vec![];
    for (i, tid) in seq.iter().enumerate() {
        let v = ORDER_STEP * (i as f64 + 1.0);
        let cur = col_tasks.iter().find(|t| s_of(t, "id") == tid).map(order_of);
        if tid == moved_id || cur != Some(v) {
            out.push((tid.clone(), v));
        }
    }
    out
}

pub fn top_order(tasks: &[Obj], board: &Obj, cid: &str) -> f64 {
    let ct = column_tasks(tasks, board, cid);
    order_between(None, ct.first().map(order_of)).unwrap_or(ORDER_STEP)
}

pub fn new_task_id(now: NaiveDateTime, rng: &mut dyn Rng, taken: &[String]) -> String {
    loop {
        let tid = format!("t{}-{:06x}", now.format("%Y%m%d-%H%M%S"), rng.getrandbits(24));
        if !taken.contains(&tid) {
            return tid;
        }
    }
}

/// `new_task` 의 선택 값
#[derive(Default, Clone)]
pub struct NewOpts {
    pub column: Option<String>,
    pub start: Option<String>,
    pub due: Option<String>,
    pub priority: Option<String>,
    pub note: String,
}

/// 새 할 일(저장은 하지 않는다). 칸 맨 위에 놓는다.
pub fn new_task(title: &str, now: NaiveDateTime, board: &Obj, tasks: &[Obj], o: &NewOpts, rng: &mut dyn Rng) -> Obj {
    let column = o.column.clone().unwrap_or_else(|| column_ids(board).first().cloned().unwrap_or_default());
    let taken: Vec<String> = tasks.iter().map(|t| s_of(t, "id").to_string()).collect();
    let tid = new_task_id(now, rng, &taken);
    let pr = o.priority.clone().filter(|p| PRIORITIES.contains(&p.as_str())).unwrap_or_else(|| "normal".into());
    let is_done_col = Some(column.clone()) == done_column_id(board);
    let mut t = Obj::new();
    t.insert("schema".into(), json!(SCHEMA));
    t.insert("id".into(), jstr(tid));
    t.insert("title".into(), jstr(title.trim()));
    t.insert("note".into(), jstr(o.note.clone()));
    t.insert("column".into(), jstr(column.clone()));
    t.insert("order".into(), jnum(top_order(tasks, board, &column)));
    t.insert("priority".into(), jstr(pr));
    t.insert("start".into(), o.start.clone().map(jstr).unwrap_or(Value::Null));
    t.insert("due".into(), o.due.clone().map(jstr).unwrap_or(Value::Null));
    t.insert("created".into(), jstr(iso_now(now)));
    t.insert("updated".into(), jstr(iso_now(now)));
    t.insert("done_at".into(), if is_done_col { jstr(iso_now(now)) } else { Value::Null });
    t.insert("deleted".into(), Value::Bool(false));
    if is_done_col {
        t.insert("completion_id".into(), jstr(uuid4_hex(rng)));
    }
    t
}

// ---- 이전 판 자동화 '확인 대기'(0.5.0~1.17.2) ----
#[cfg(test)]
pub fn set_pending(task: &Obj, on: bool, now: NaiveDateTime, note: &str, by: &str) -> Obj {
    let mut t = task.clone();
    if on {
        let cur = t.get(PENDING_KEY).and_then(Value::as_object).cloned().unwrap_or_default();
        let since = cur.get("since").filter(|v| super::truthy(v)).cloned().unwrap_or_else(|| jstr(iso_now(now)));
        let by_v = cur.get("by").filter(|v| super::truthy(v)).cloned().unwrap_or_else(|| jstr(by));
        let note_v = if !note.is_empty() { note.to_string() } else { s_of(&cur, "note").to_string() };
        t.insert(PENDING_KEY.into(), json!({"since": since, "by": by_v, "prev": cur.get("prev").cloned().unwrap_or(Value::Null), "note": note_v}));
    } else {
        t.remove(PENDING_KEY);
    }
    t
}

/// '확인 대기' 카드를 완료 전 칸(없으면 첫 칸)으로 되돌린 **사본**(표시도 없앤다)
pub fn revert_pending(task: &Obj, board: &Obj, now: NaiveDateTime, rng: &mut dyn Rng) -> Obj {
    let prev = if is_pending(task) { task[PENDING_KEY].get("prev").and_then(Value::as_str).map(str::to_string) } else { None };
    let ids = column_ids(board);
    let dc = done_column_id(board);
    let cid = match prev {
        Some(p) if ids.contains(&p) && Some(p.clone()) != dc => p,
        _ => ids.first().cloned().unwrap_or_default(),
    };
    move_to_column(task, &cid, board, now, rng)
}
