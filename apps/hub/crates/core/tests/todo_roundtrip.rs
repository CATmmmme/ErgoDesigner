//! 할 일 관리 — 파이썬 원본과의 왕복. 원본(`drawbom.core.todo`·`schedule`·`todo_notes`)이 쓴 파일을 Rust 가 읽고 고쳐 쓴 뒤 원본이 다시 읽어 같은지,
//! Rust 가 새로 쓴 할 일·일정·회의·메모를 원본이 읽는지 본다. 파이썬 원본 폴더·실행 파일이 있어야 하므로 평소에는 건너뛴다(`#[ignore]`).
//!
//! 실행(`DRAWBOM_REF` = 파이썬 원본 폴더, `DRAWBOM_PYTHON` = 파이썬 실행 파일):
//!   cargo test -p drawbom-core --test todo_roundtrip -- --ignored
//! 값은 모두 지어낸 것이다.

use std::path::Path;
use std::process::Command;

use chrono::NaiveDate;
use drawbom_core::tools::todo::rng::Sys;
use drawbom_core::tools::todo::schedule::{ItemKind, ItemStore};
use drawbom_core::tools::todo::store::Store;
use drawbom_core::tools::todo::task::NewOpts;
use drawbom_core::tools::todo::Obj;
use serde_json::{json, Value};

mod python_common;

struct Env {
    refdir: String,
    py: String,
}

fn env() -> Env {
    let (refdir, py) = python_common::original();
    Env { refdir, py }
}

fn python(e: &Env, user: &Path, data: &Path, code: &str) -> String {
    let out = Command::new(&e.py)
        .current_dir(&e.refdir)
        .env("DRAWBOM_USER_DIR", user)
        .env("DRAWBOM_TODO_DIR", data)
        .env("PYTHONIOENCODING", "utf-8")
        .args(["-c", code])
        .output()
        .expect("파이썬 실행");
    assert!(out.status.success(), "파이썬 실패: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// 원본이 읽은 모든 자료(할 일·보드·일정·회의·메모·종류·프로젝트)를 JSON 으로
const DUMP: &str = r#"
import json
from drawbom.core import todo as T, schedule as S, todo_notes as N
st = T.Store(); b, _w = st.load_board()
tasks, warns = st.load_tasks(b)
ss = S.Store(); nn = N.Store()
out = {"board": b, "tasks": sorted(tasks, key=lambda t: t["id"]), "warns": warns,
       "sched": sorted(ss.load_all(S.SCHED)[0], key=lambda t: t["id"]), "meet": sorted(ss.load_all(S.MEET)[0], key=lambda t: t["id"]),
       "kinds": ss.load_kinds() if hasattr(ss, "load_kinds") else None,
       "notes": sorted(nn.load_all(N.KIND)[0], key=lambda t: t["id"])}
print(json.dumps(out, ensure_ascii=False, sort_keys=True))
"#;

fn dump(e: &Env, user: &Path, data: &Path) -> Value {
    serde_json::from_str(&python(e, user, data, DUMP)).expect("덤프 읽기")
}

#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON)이 있을 때만"]
fn rust_reads_python_files_and_python_reads_rust_files() {
    let e = env();
    let root = tempfile::tempdir().unwrap();
    let (user, data) = (root.path().join("user"), root.path().join("todo"));
    std::env::set_var("ERGOHUB_USER_DIR", &user);
    std::env::set_var("ERGOHUB_TODO_DIR", &data);

    // 1) 원본이 지어낸 자료를 만든다(모르는 키·한글·반복·알람·라벨·회의 줄·메모 포함)
    python(
        &e,
        &user,
        &data,
        r##"
import random
from datetime import date, datetime
from drawbom.core import todo as T, schedule as S, todo_notes as N
st = T.Store(); b, _w = st.load_board()
now = datetime(2026, 9, 11, 10, 0)
t1 = T.new_task("가짜 도면 확인", date(2026, 9, 11), now=now, board=b, tasks=[], due="2026-09-14", start="2026-09-12", priority="high", note="- [ ] 첫째\n- [x] 둘째")
t1["repeat"] = {"freq": "weekly", "every": 1}
t1["label"] = "red"
t1["alarm"] = {"on": True, "time": "09:30"}
t1["future_key"] = {"keep": [1, 2.5, "한글"]}
t1["links"] = [{"id": "l0a1b2c3d", "uri": "ergo://note/설계/축.md#하중", "title": "축 노트", "added": "2026-09-11T09:00:00"}]  # R0726 2단계: 앱 사이 링크 붙임(새 키) — 옛 판이 보존해야 한다
st.save_task(t1, now)
t2 = T.new_task("가짜 완료 건", date(2026, 9, 11), now=now, board=b, tasks=[t1], column="done")
st.save_task(t2, now)
ss = S.Store()
ss.create(S.SCHED, S.new_schedule("가짜사람", "가짜 휴가", date(2026, 10, 5), date(2026, 10, 9), "vacation", "메모", now=now))
m = S.new_meeting(date(2026, 10, 6), "가짜 주간 회의", "가짜A, 가짜B", now=now)
m["lines"] = [{"id": "la", "kind": "decision", "text": "결정 하나"}, {"id": "lb", "kind": "todo", "text": "할 일 줄", "owner": "가짜A", "due": "2026-10-09"}]
ss.create(S.MEET, m)
nn = N.Store()
nn.create(N.KIND, N.new_note("", "# 가짜 메모\n\n본문", now, random.Random(3)))
"##,
    );
    let before = dump(&e, &user, &data);
    assert_eq!(before["warns"], json!([]));
    assert_eq!(before["tasks"].as_array().unwrap().len(), 2);

    // 2) Rust 가 읽는다 — 원본 모양 그대로 읽히고, 모르는 키가 남는다
    let st = Store::new(&data);
    let (board, w) = st.load_board(false).unwrap();
    assert!(w.is_empty());
    assert_eq!(Value::Object(board.clone()), before["board"]);
    let (tasks, warns) = st.load_tasks(Some(&board));
    assert!(warns.is_empty());
    assert_eq!(tasks.len(), 2);
    let mine = tasks.iter().find(|t| t["title"] == "가짜 도면 확인").unwrap();
    assert_eq!(mine["future_key"], json!({"keep": [1, 2.5, "한글"]}));
    assert_eq!(mine["links"][0]["uri"], json!("ergo://note/설계/축.md#하중"));
    assert_eq!(mine["alarm"], json!({"on": true, "time": "09:30"}));
    let sched = ItemStore::new(ItemKind::Sched, &data).load_all();
    let meet = ItemStore::new(ItemKind::Meet, &data).load_all();
    let notes = ItemStore::new(ItemKind::Note, &data).load_all();
    assert_eq!((sched.0.len(), meet.0.len(), notes.0.len()), (1, 1, 1));
    assert_eq!(meet.0[0]["lines"][1]["owner"], json!("가짜A"));

    // 3) Rust 가 한 필드만 고쳐 쓴다 — 원본이 읽으면 그 필드만 달라지고 나머지(모르는 키 포함)는 그대로
    let now = NaiveDate::from_ymd_opt(2026, 9, 11).unwrap().and_hms_opt(11, 0, 0).unwrap();
    let mut edit: Obj = mine.clone();
    edit.insert("title".into(), json!("가짜 도면 확인(고침)"));
    st.save_task(&mut edit, now).unwrap();
    let mut s1: Obj = sched.0[0].clone();
    s1.insert("note".into(), json!("고친 메모"));
    ItemStore::new(ItemKind::Sched, &data).save_fields(&s1, &["note"], None, now).unwrap();
    let after = dump(&e, &user, &data);
    let find = |v: &Value, k: &str, t: &str| v[k].as_array().unwrap().iter().find(|x| x["title"] == t).cloned().unwrap();
    let a_task = find(&after, "tasks", "가짜 도면 확인(고침)");
    assert_eq!(a_task["future_key"], json!({"keep": [1, 2.5, "한글"]}));
    assert_eq!(a_task["links"], mine["links"], "붙임(links)은 Rust 가 고쳐 쓴 뒤에도 원본이 읽는다");
    assert_eq!(a_task["repeat"], json!({"freq": "weekly", "every": 1}));
    assert_eq!(after["sched"][0]["note"], json!("고친 메모"));
    assert_eq!(after["sched"][0]["title"], before["sched"][0]["title"]);
    assert_eq!(after["meet"], before["meet"]);
    assert_eq!(after["notes"], before["notes"]);
    assert_eq!(after["tasks"].as_array().unwrap().iter().filter(|t| t["title"] == "가짜 완료 건").count(), 1);

    // 4) Rust 가 새로 만든 할 일·회의를 원본이 읽는다(경고 없이)
    let mut r = Sys::new();
    let mut nt = st.new_task("가짜 새 할 일", now, &NewOpts { due: Some("2026-09-20".into()), ..NewOpts::default() }, &mut r);
    st.save_task(&mut nt, now).unwrap();
    let again = dump(&e, &user, &data);
    assert_eq!(again["warns"], json!([]));
    assert_eq!(again["tasks"].as_array().unwrap().len(), 3);
    assert_eq!(find(&again, "tasks", "가짜 새 할 일")["due"], json!("2026-09-20"));

    // 5) Rust 가 만든 붙임 할 일(`link::task_new`)을 원본이 경고 없이 읽고, 원본이 고쳐 저장해도 붙임이 남는다(옛 판 보존 — R0726 2단계)
    let linked = drawbom_core::tools::todo::link::task_new(&st, "가짜 붙임 할 일", "메모", &[("ergo://pad/축/a.odpad#r3".to_string(), "d = 42 mm".to_string())], now, &mut r).unwrap();
    let seen = dump(&e, &user, &data);
    assert_eq!(seen["warns"], json!([]));
    assert_eq!(find(&seen, "tasks", "가짜 붙임 할 일")["links"][0]["uri"], json!("ergo://pad/축/a.odpad#r3"));
    python(
        &e,
        &user,
        &data,
        &format!(
            r##"
from datetime import datetime
from drawbom.core import todo as T
st = T.Store(); b, _w = st.load_board(); tasks, _ = st.load_tasks(b)
t = [x for x in tasks if x["id"] == "{linked}"][0]
t["title"] = "가짜 붙임 할 일(원본이 고침)"
st.save_task(t, datetime(2026, 9, 11, 12, 0))
"##
        ),
    );
    let (back, warns) = st.load_tasks(Some(&board));
    assert!(warns.is_empty(), "{warns:?}");
    let back = back.into_iter().find(|t| t["id"] == linked.as_str()).unwrap();
    assert_eq!(back["title"], json!("가짜 붙임 할 일(원본이 고침)"));
    assert_eq!(back["links"][0]["title"], json!("d = 42 mm"), "원본이 저장해도 붙임이 남는다");
}
