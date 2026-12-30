//! 화면 ↔ 규칙 다리 — 앱의 `todo_call {name, args}` 한 명령이 [`call`] 로 온다(crates/hub-plugin/src/tools/todo.rs). 화면(web/js/tools/todo*)은 받은 모양을 그리기만 하고
//! 날짜·정렬·완료·반복·순서·막대 배치 같은 규칙은 모두 여기서 위 모듈(`task`·`board`·`repeat`·`uicalc`·`bars`·`schedule`·`notes`…)을 불러 푼다.
//!
//! - 보는 명령(`kanban`·`calendar`·`day_list`·`undated`·`trash`·`board_view`·`report`·`schedule_list`·`meeting_list`·`band`·`notes_list`)은 **그때그때 파일을 읽어**
//!   만든다(화면이 할 일 사본을 들고 있다가 낡는 일이 없게 — 원본은 `reload()` 때 읽은 사본을 그렸다, 다른 점은 docs/tools/todo.md).
//! - 바꾸는 명령은 파일에 쓰고 `{msg, before, after, changed, state}` 를 돌려준다 — 화면이 되돌리기 기록을 쌓는다(`put_tasks` 같은 조건부 쓰기로 되돌린다).
//! - 오늘·지금은 인자로 받는다([`call_at`]) — 시험이 시각을 고정한다. [`call`] 은 시계를 쓴다.

use chrono::{Datelike, Local, NaiveDate, NaiveDateTime};
use serde_json::{json, Value};

use super::board::default_board;
use super::rng::Sys;
use super::schedule::{ItemKind, ItemStore};
use super::store::Store;
use super::task::is_overdue;
use super::uicalc::status_summary;
use super::{jstr, notes, s_of, Error, Obj, Res};

mod clock;
mod memo;
mod plan;
mod tasks;
mod views;

pub type R = Res<Value>;

/// 한 번의 명령이 쓰는 저장소 묶음 + 시각
pub struct Env {
    pub store: Store,
    pub sched: ItemStore,
    pub meet: ItemStore,
    pub notes: notes::Store,
    pub today: NaiveDate,
    pub now: NaiveDateTime,
    pub rng: Sys,
}

impl Env {
    pub fn at(now: NaiveDateTime) -> Env {
        let store = Store::open();
        let dir = store.data_dir.clone();
        Env { sched: ItemStore::new(ItemKind::Sched, &dir), meet: ItemStore::new(ItemKind::Meet, &dir), notes: notes::Store::new(&dir), store, today: now.date(), now, rng: Sys::new() }
    }
    /// 지금 보드(못 읽으면 기본 보드 — 그리기용)
    pub fn board(&self) -> Obj {
        self.store.load_board(false).map(|b| b.0).unwrap_or_else(|_| default_board())
    }
    pub fn tasks(&self, board: &Obj) -> Vec<Obj> {
        self.store.load_tasks(Some(board)).0
    }
}

// ---- 인자 읽기(느슨하게) ----
pub fn err<T>(m: impl Into<String>) -> Res<T> {
    Err(Error::Value(m.into()))
}
pub fn gs(a: &Value, k: &str) -> String {
    a.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}
pub fn gos(a: &Value, k: &str) -> Option<String> {
    a.get(k).and_then(Value::as_str).map(str::to_string)
}
pub fn gi(a: &Value, k: &str) -> Option<i64> {
    a.get(k).and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
}
pub fn gb(a: &Value, k: &str) -> bool {
    a.get(k).and_then(Value::as_bool).unwrap_or(false)
}
pub fn gobj(a: &Value, k: &str) -> Option<Obj> {
    a.get(k).and_then(Value::as_object).cloned()
}
pub fn gdate(a: &Value, k: &str) -> Option<NaiveDate> {
    a.get(k).and_then(Value::as_str).and_then(super::dates::strict_date_str)
}
pub fn gstrs(a: &Value, k: &str) -> Vec<String> {
    a.get(k).and_then(Value::as_array).map(|v| v.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default()
}
pub fn gym(a: &Value, k: &str, today: NaiveDate) -> (i32, u32) {
    let v = a.get(k).and_then(Value::as_array);
    let y = v.and_then(|v| v.first()).and_then(Value::as_i64).unwrap_or(today.year() as i64) as i32;
    let m = v.and_then(|v| v.get(1)).and_then(Value::as_i64).unwrap_or(today.month() as i64).clamp(1, 12) as u32;
    (y, m)
}
pub fn objs(v: Option<&Value>) -> Vec<Obj> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_object).cloned().collect()).unwrap_or_default()
}
/// 태그 필터 — 인자 `filter: {tags:[라벨 키…], untagged}`. 없거나 비면(태그도 없고 `untagged` 도 아님) 모두 보인다.
/// 할 일·일정·회의가 같은 `label` 칸을 쓰므로 한 필터가 셋에 함께 걸린다.
/// `late: true` = 날짜 지난 할 일만([`TagFilter::tasks`] — 일정·회의 목록은 태그만 본다).
pub struct TagFilter {
    tags: Option<(Vec<String>, bool)>,
    pub late: bool,
}
impl TagFilter {
    pub fn of(a: &Value) -> TagFilter {
        let Some(f) = a.get("filter").filter(|f| f.is_object()) else { return TagFilter { tags: None, late: false } };
        let tags: Vec<String> = gstrs(f, "tags").iter().filter_map(|k| crate::labeltags::norm_key(k)).collect();
        let untagged = gb(f, "untagged");
        TagFilter { tags: (!tags.is_empty() || untagged).then_some((tags, untagged)), late: gb(f, "late") }
    }
    pub fn is_on(&self) -> bool {
        self.tags.is_some()
    }
    pub fn keeps(&self, item: &Obj) -> bool {
        let Some((tags, untagged)) = &self.tags else { return true };
        match item.get("label").and_then(Value::as_str).and_then(crate::labeltags::norm_key) {
            Some(k) => tags.contains(&k),
            None => *untagged,
        }
    }
    pub fn apply(&self, mut items: Vec<Obj>) -> Vec<Obj> {
        items.retain(|t| self.keeps(t));
        items
    }
    /// 할 일 목록에 거는 필터 — 태그에 더해 `late` 면 날짜 지난 것만
    pub fn tasks(&self, items: Vec<Obj>, board: &Obj, today: NaiveDate) -> Vec<Obj> {
        let mut items = self.apply(items);
        if self.late {
            items.retain(|t| is_overdue(t, board, today));
        }
        items
    }
}
/// 파이썬 `s[:n]` (글자 수 기준)
pub fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
pub fn iso(d: NaiveDate) -> String {
    super::dates::iso_date(d)
}

/// 시계를 쓰는 입구
pub fn call(name: &str, args: &Value) -> Result<Value, String> {
    call_at(name, args, Local::now().naive_local())
}

/// 지금을 정해 부른다(시험·화면 시험). 오류는 사용자에게 보일 글.
pub fn call_at(name: &str, args: &Value, now: NaiveDateTime) -> Result<Value, String> {
    let mut env = Env::at(now);
    dispatch(&mut env, name, args).map_err(|e| e.to_string())
}

fn dispatch(env: &mut Env, name: &str, a: &Value) -> R {
    match name {
        "state" => state(env, a),
        "poll" => poll(env, a),
        _ => {
            if let Some(r) = tasks::call(env, name, a) {
                return r;
            }
            if let Some(r) = views::call(env, name, a) {
                return r;
            }
            if let Some(r) = plan::call(env, name, a) {
                return r;
            }
            if let Some(r) = memo::call(env, name, a) {
                return r;
            }
            if let Some(r) = clock::call(env, name, a) {
                return r;
            }
            err(format!("알 수 없는 명령: {name}"))
        }
    }
}

/// FNV-1a 64 — 폴링 비교용 짧은 서명
fn h64(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// 밖에서 바뀐 파일을 알아내는 서명 셋(할 일·보드 / 일정·회의·종류 / 메모·프로젝트)
fn sigs(env: &Env) -> Value {
    json!({
        "tasks": h64(&format!("{:?}", env.store.snapshot())),
        "plan": h64(&format!("{:?}{:?}", env.sched.snapshot(), env.meet.snapshot())),
        "notes": h64(&format!("{:?}", env.notes.snapshot())),
    })
}

/// 읽기 — 보드·경고·상태줄·서명. 화면의 `reload()`(원본 TodoTab.reload) 몫.
/// 인자: `msg`(상태줄 끝에 붙일 글), `board_from_disk`(전에 보드 파일을 읽었나 — 못 읽을 때 "이전"/"기본" 문구).
fn state(env: &mut Env, a: &Value) -> R {
    let msg = gs(a, "msg");
    let (board, mut warnings, board_error) = match env.store.load_board(true) {
        Ok((b, w)) => (Some(b), w, None),
        Err(e) => {
            let kind = match &e {
                Error::Io(io) => io.kind().to_string(),
                other => other.to_string(),
            };
            (None, vec![format!("board.json 을 못 읽어 {} 보드로 봅니다 ({kind})", if gb(a, "board_from_disk") { "이전" } else { "기본" })], Some(kind))
        }
    };
    let shown = board.clone().unwrap_or_else(default_board);
    let (tasks, tw) = env.store.load_tasks(Some(&shown));
    warnings.extend(tw);
    let mut late: Vec<Obj> = TagFilter::of(a).apply(tasks.clone());
    late.retain(|t| is_overdue(t, &shown, env.today));
    let mut sg = sigs(env);
    if board_error.is_some() {
        sg["tasks"] = Value::Null; // 파일이 그대로여도 다음 폴링마다 다시 읽는다
    }
    Ok(json!({
        "today": iso(env.today), "now": super::dates::iso_now(env.now),
        "board": board, "board_ok": board_error.is_none(), "board_error": board_error,
        "late": late.iter().map(|t| s_of(t, "id")).collect::<Vec<_>>(),
        "warnings": warnings, "warn": !warnings.is_empty(),
        "status": status_summary(&tasks, &shown, warnings.len(), &msg),
        "sig": sg, "data_dir": env.store.data_dir.to_string_lossy(),
    }))
}

/// 서명 비교 — 바뀐 갈래 `{tasks, plan, notes}` 와 새 서명
fn poll(env: &mut Env, a: &Value) -> R {
    let now = sigs(env);
    let old = a.get("sig").cloned().unwrap_or(Value::Null);
    let diff = |k: &str| old.get(k) != now.get(k);
    Ok(json!({"tasks": diff("tasks"), "plan": diff("plan"), "notes": diff("notes"), "today": iso(env.today), "sig": now}))
}

/// 저장 결과 모양 — 화면이 되돌리기 기록과 다시 그리기에 쓴다
pub(crate) fn saved(msg: String, before: Value, after: Value, changed: bool, env: &mut Env) -> R {
    let st = state(env, &json!({"msg": msg}))?;
    Ok(json!({"msg": msg, "before": before, "after": after, "changed": changed, "state": st}))
}

pub(crate) fn js(s: impl Into<String>) -> Value {
    jstr(s)
}
