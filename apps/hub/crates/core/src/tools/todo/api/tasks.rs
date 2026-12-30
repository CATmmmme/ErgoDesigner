//! 할 일 쓰기 명령 — 원본 ui/tabs/todo.py 의 `TodoTab`(save_tasks·move_task·nudge_task·set_due·shift_task·delete_task·restore_tasks·set_label·toggle_done·
//! finalize_pending·revert_pending_task·drop_on_card·drop_on_column)과 `TaskDialog`(form_task·save·set_check) 의 규칙 부분.
//! 모두 파일을 읽고 쓰며 `{msg, before, after, changed, state}`(api.rs `saved`) 를 돌려준다. 실패(쓰기 오류)는 Err 로 — 화면이 오류 상자를 띄운다.

use std::collections::HashMap;

use chrono::{Datelike, NaiveDate};
use serde_json::{json, Value};

use super::{cut, err, gb, gi, gobj, gos, gs, gstrs, iso, js, objs, saved, Env, TagFilter, R};
use crate::labeltags;
use crate::tools::todo::alarm;
use crate::tools::todo::board::*;
use crate::tools::todo::checks::*;
use crate::tools::todo::dates::*;
use crate::tools::todo::fsio::obj_eq;
use crate::tools::todo::link;
use crate::tools::todo::rng::Sys;
use crate::tools::todo::repeat::*;
use crate::tools::todo::schedule::task_link;
use crate::tools::todo::task::*;
use crate::tools::todo::uicalc::*;
use crate::tools::todo::{jnum, is_true, s_of, Obj};

pub fn call(env: &mut Env, name: &str, a: &Value) -> Option<R> {
    Some(match name {
        "task_get" => task_get(env, a),
        "save_tasks" => save_tasks_cmd(env, a),
        "put_tasks" => put_tasks(env, a),
        "move_task" => move_task_cmd(env, a),
        "drop_card" => drop_card(env, a),
        "drop_column" => drop_column(env, a),
        "nudge" => nudge(env, a),
        "set_due" => set_due(env, a),
        "shift_task" => shift_task(env, a),
        "delete_task" => delete_task(env, a),
        "restore_tasks" => restore_tasks(env, a),
        "set_label" => set_label(env, a),
        "toggle_done" => toggle_done(env, a),
        "complete_late" => complete_late(env, a),
        "finalize_pending" => finalize_pending(env, a),
        "revert_pending" => revert_pending_cmd(env, a),
        "drop_undated" => drop_undated(env, a),
        "dialog_open" => dialog_open(env, a),
        "dialog_hint" => dialog_hint(env, a),
        "save_form" => save_form(env, a),
        "check_toggle" => check_toggle(env, a),
        "note_checks" => note_checks_cmd(a),
        "add_check_line" => Ok(json!({"note": add_check_line(&gs(a, "note"), &gs(a, "text"))})),
        "date_parse" => date_parse(env, a),
        "board_apply" => board_apply(env, a),
        "put_board" => put_board(env, a),
        _ => return None,
    })
}

fn file_sig(env: &Env, tid: &str) -> Value {
    env.store.file_sig(tid).map(|(m, n)| js(format!("{m}:{n}"))).unwrap_or(Value::Null)
}

fn id_of(t: &Obj) -> String {
    s_of(t, "id").to_string()
}

fn task_get(env: &mut Env, a: &Value) -> R {
    let tid = gs(a, "tid");
    Ok(json!({"task": env.store.load_task(&tid), "sig": file_sig(env, &tid)}))
}

/// 저장하고 결과를 돌려준다 — 반복 할 일이 이번에 완료칸으로 들어갔으면 다음 회차를 만들어 같이 저장한다(`repeat_on_complete`, 이미 있으면 안 만듦).
/// 원본 TodoTab.save_tasks. 되돌리기 "전" 상태는 파일에서 읽은 것(원본은 화면이 들고 있던 사본).
pub fn save_tasks(env: &mut Env, tasks: Vec<Obj>, msg: &str) -> R {
    let board = env.board();
    let all = env.tasks(&board);
    let old: HashMap<String, Obj> = all.iter().map(|t| (id_of(t), t.clone())).collect();
    let mut tasks = tasks;
    let extra = repeat_on_complete(&mut tasks, &old, &board, &all, env.today, env.now, &mut env.rng);
    let mut ids: Vec<String> = vec![];
    let mut before = serde_json::Map::new();
    for t in tasks.iter().chain(extra.iter()) {
        let id = id_of(t);
        if !before.contains_key(&id) {
            before.insert(id.clone(), old.get(&id).cloned().map(Value::Object).unwrap_or(Value::Null));
            ids.push(id);
        }
    }
    let mut extra = extra;
    for t in tasks.iter_mut().chain(extra.iter_mut()) {
        env.store.save_task(t, env.now)?;
    }
    let mut msg = msg.to_string();
    if !extra.is_empty() {
        let list: Vec<String> = extra.iter().map(|x| format!("{}({})", s_of(x, "title"), Some(fmt_span(x)).filter(|s| !s.is_empty()).unwrap_or_else(|| "날짜 없음".into()))).collect();
        msg = format!("{}다음 반복 {}", if msg.is_empty() { String::new() } else { format!("{msg} · ") }, list.join(", "));
    }
    let now_all = env.tasks(&board);
    let mut after = serde_json::Map::new();
    let mut changed = false;
    for id in &ids {
        let cur = now_all.iter().find(|t| s_of(t, "id") == id);
        let b = before.get(id).and_then(Value::as_object);
        if !task_same(b, cur) {
            changed = true;
        }
        after.insert(id.clone(), cur.cloned().map(Value::Object).unwrap_or(Value::Null));
    }
    saved(msg, Value::Object(before), Value::Object(after), changed, env)
}

fn save_tasks_cmd(env: &mut Env, a: &Value) -> R {
    save_tasks(env, objs(a.get("tasks")), &gs(a, "msg"))
}

/// 되돌리기·다시 하기 — 항목 `{id, want, expect}`(want null = 휴지통). 지금 파일이 expect 와 다르면 건너뜀. 원본 `_write_tasks`.
fn put_tasks(env: &mut Env, a: &Value) -> R {
    let mut items: Vec<(String, Option<Obj>, Option<Obj>)> = vec![];
    for it in a.get("items").and_then(Value::as_array).into_iter().flatten() {
        items.push((gs(it, "id"), gobj(it, "want"), gobj(it, "expect")));
    }
    let (n, skipped) = env.store.put_tasks(&items, env.now)?;
    let msg = format!("{}: 할 일 {n}건{}", gs(a, "verb"), if skipped > 0 { format!(" · 다른 곳에서 바뀐 {skipped}건은 건너뜀") } else { String::new() });
    saved(msg, Value::Null, Value::Null, false, env)
}

/// 칸 `cid` 의 `index` 자리(옮기는 카드를 뺀 칸 전체 순서 기준)로 — 원본 move_task
fn move_inner(env: &mut Env, tid: &str, cid: &str, index: i64) -> R {
    let board = env.board();
    let all = env.tasks(&board);
    let Some(t) = all.iter().find(|x| s_of(x, "id") == tid).cloned() else { return Ok(Value::Bool(false)) };
    if !column_ids(&board).iter().any(|c| c == cid) {
        return Ok(Value::Bool(false));
    }
    let t2 = if effective_column(&t, &board) == cid { t.clone() } else { move_to_column(&t, cid, &board, env.now, &mut env.rng) };
    let col: Vec<Obj> = column_tasks(&all, &board, cid).into_iter().filter(|x| s_of(x, "id") != tid).collect();
    let mut plan_in = col.clone();
    plan_in.push(t2.clone());
    let mut orders: Vec<(String, f64)> = plan_move(&plan_in, tid, index);
    let mut t2 = t2;
    if let Some(p) = orders.iter().position(|(i, _)| i == tid) {
        t2.insert("order".into(), jnum(orders.remove(p).1));
    }
    let mut changed = vec![t2];
    for x in &col {
        if let Some((_, v)) = orders.iter().find(|(i, _)| *i == s_of(x, "id")) {
            let mut y = x.clone();
            y.insert("order".into(), jnum(*v));
            changed.push(y);
        }
    }
    save_tasks(env, changed, &format!("옮김: {} → {}", s_of(&t, "title"), column_name(&board, cid)))
}

fn move_task_cmd(env: &mut Env, a: &Value) -> R {
    move_inner(env, &gs(a, "tid"), &gs(a, "cid"), gi(a, "index").unwrap_or(0))
}

/// 화면에 보이는 카드 — 숨긴 완료(`show_hidden_done`)와 태그 필터(`filter`)를 칸반 그림과 똑같이 뺀다
fn visible_ids(env: &Env, board: &Obj, all: &[Obj], cid: &str, a: &Value) -> Vec<String> {
    TagFilter::of(a).tasks(visible_column(all, board, cid, gb(a, "show_hidden_done"), env.today), board, env.today).iter().map(id_of).collect()
}

/// `moved` 카드를 `target` 카드 앞에 놓는다(target 의 칸으로) — 원본 drop_on_card
fn drop_card(env: &mut Env, a: &Value) -> R {
    let (moved, target) = (gs(a, "moved"), gs(a, "target"));
    let board = env.board();
    let all = env.tasks(&board);
    let (Some(_), Some(tt)) = (all.iter().find(|t| s_of(t, "id") == moved), all.iter().find(|t| s_of(t, "id") == target)) else { return Ok(Value::Bool(false)) };
    if moved == target {
        return Ok(Value::Bool(false));
    }
    let cid = effective_column(tt, &board);
    let vis = visible_ids(env, &board, &all, &cid, a);
    let rest: Vec<String> = vis.iter().filter(|x| **x != moved).cloned().collect();
    let idx = rest.iter().position(|x| *x == target).unwrap_or(rest.len());
    if vis.iter().position(|x| *x == moved) == Some(idx) {
        return Ok(Value::Bool(false)); // 제자리
    }
    let fi = full_index(&all, &board, &cid, &rest, idx as i64, &moved) as i64;
    move_inner(env, &moved, &cid, fi)
}

/// `moved` 카드를 칸 `cid` 의 맨 끝(보이는 카드 기준)에 — 원본 drop_on_column
fn drop_column(env: &mut Env, a: &Value) -> R {
    let (moved, cid) = (gs(a, "moved"), gs(a, "cid"));
    let board = env.board();
    let all = env.tasks(&board);
    if !all.iter().any(|t| s_of(t, "id") == moved) || !column_ids(&board).contains(&cid) {
        return Ok(Value::Bool(false));
    }
    let vis = visible_ids(env, &board, &all, &cid, a);
    let rest: Vec<String> = vis.iter().filter(|x| **x != moved).cloned().collect();
    if vis.iter().position(|x| *x == moved) == Some(rest.len()) {
        return Ok(Value::Bool(false));
    }
    let fi = full_index(&all, &board, &cid, &rest, rest.len() as i64, &moved) as i64;
    move_inner(env, &moved, &cid, fi)
}

/// 위로·아래로 — 원본 nudge_task
fn nudge(env: &mut Env, a: &Value) -> R {
    let (tid, delta) = (gs(a, "tid"), gi(a, "delta").unwrap_or(0));
    let board = env.board();
    let all = env.tasks(&board);
    let Some(t) = all.iter().find(|t| s_of(t, "id") == tid) else { return Ok(Value::Bool(false)) };
    let cid = effective_column(t, &board);
    let vis = visible_ids(env, &board, &all, &cid, a);
    let Some(p) = vis.iter().position(|x| *x == tid) else { return Ok(Value::Bool(false)) };
    let i = p as i64 + delta;
    if i < 0 || i >= vis.len() as i64 {
        return Ok(Value::Bool(false));
    }
    let rest: Vec<String> = vis.iter().filter(|x| **x != tid).cloned().collect();
    let fi = full_index(&all, &board, &cid, &rest, i, &tid) as i64;
    move_inner(env, &tid, &cid, fi)
}

fn find(env: &Env, tid: &str) -> Option<(Obj, Obj, Vec<Obj>)> {
    let board = env.board();
    let all = env.tasks(&board);
    let t = all.iter().find(|t| s_of(t, "id") == tid)?.clone();
    Some((t, board, all))
}

fn set_due(env: &mut Env, a: &Value) -> R {
    let tid = gs(a, "tid");
    let Some((t, _, _)) = find(env, &tid) else { return Ok(Value::Bool(false)) };
    let Some(d) = add_days(env.today, gi(a, "days").unwrap_or(0)) else { return Ok(Value::Bool(false)) };
    let mut t2 = t.clone();
    t2.insert("due".into(), js(iso(d)));
    if date_of(&t2, "start").is_some_and(|s| s > d) {
        t2.insert("start".into(), Value::Null);
    }
    save_tasks(env, vec![t2], &format!("마감 {}: {}", fmt_md(d), s_of(&t, "title")))
}

fn shift_task(env: &mut Env, a: &Value) -> R {
    let tid = gs(a, "tid");
    let days = gi(a, "days").unwrap_or(0);
    let Some((t, _, _)) = find(env, &tid) else { return Ok(Value::Bool(false)) };
    if days == 0 {
        return Ok(Value::Bool(false));
    }
    save_tasks(env, vec![shift_dates(&t, days)], &format!("날짜 {:+}일: {}", days, s_of(&t, "title")))
}

fn delete_task(env: &mut Env, a: &Value) -> R {
    let tid = gs(a, "tid");
    let Some((t, _, _)) = find(env, &tid) else { return Ok(Value::Bool(false)) };
    let mut t2 = t.clone();
    t2.insert("deleted".into(), Value::Bool(true));
    save_tasks(env, vec![t2], &format!("휴지통으로: {} (휴지통에서 되살릴 수 있음)", s_of(&t, "title")))
}

fn restore_tasks(env: &mut Env, a: &Value) -> R {
    let board = env.board();
    let all = env.tasks(&board);
    let mut changed: Vec<Obj> = vec![];
    for tid in gstrs(a, "tids") {
        if let Some(t) = all.iter().find(|t| s_of(t, "id") == tid) {
            let mut t2 = t.clone();
            t2.insert("deleted".into(), Value::Bool(false));
            let mut pool = all.clone();
            pool.extend(changed.iter().cloned());
            t2.insert("order".into(), jnum(top_order(&pool, &board, &effective_column(t, &board))));
            changed.push(t2);
        }
    }
    if changed.is_empty() {
        return Ok(json!({"warn": "되살릴 할 일을 고르세요"}));
    }
    let msg = if changed.len() > 1 { format!("되살림 {}건", changed.len()) } else { format!("되살림: {}", s_of(&changed[0], "title")) };
    save_tasks(env, changed, &msg)
}

fn set_label(env: &mut Env, a: &Value) -> R {
    let tid = gs(a, "tid");
    let label = gos(a, "label").filter(|l| !l.is_empty());
    let Some((t, _, _)) = find(env, &tid) else { return Ok(Value::Bool(false)) };
    let mut t2 = t.clone();
    let name = match label.as_deref().filter(|l| labeltags::is_label(l)) {
        Some(l) => {
            t2.insert("label".into(), js(l));
            labeltags::display(l, Some("todo"), &labeltags::load())
        }
        None => {
            t2.remove("label");
            "없음".to_string()
        }
    };
    save_tasks(env, vec![t2], &format!("색상 라벨: {} → {name}", s_of(&t, "title")))
}

/// 완료 체크칸 — 누르면 완료칸으로(반복은 다음 회차), 다시 누르면 완료 전 칸으로. 원본 toggle_done
fn toggle_done(env: &mut Env, a: &Value) -> R {
    let tid = gs(a, "tid");
    let Some((t, board, _)) = find(env, &tid) else { return Ok(Value::Bool(false)) };
    let done = a.get("done").and_then(Value::as_bool).unwrap_or_else(|| !is_done(&t, &board));
    let Some(t2) = check_done(&t, &board, env.now, done, &mut env.rng) else { return Ok(Value::Bool(false)) };
    let msg = if done { format!("완료: {}", s_of(&t, "title")) } else { format!("완료 취소: {} → {}", s_of(&t, "title"), column_name(&board, &effective_column(&t2, &board))) };
    save_tasks(env, vec![t2], &format!("{msg} (Ctrl+Z 되돌리기)"))
}

/// 날짜 지난 할 일 한꺼번에 완료 — 화면이 보여 준 `ids` 가운데 지금도 지난 것만. 한 번에 저장하므로 되돌리기 기록도 하나고, 이미 완료였던 것은 기록에 안 들어간다
fn complete_late(env: &mut Env, a: &Value) -> R {
    let ids = gstrs(a, "ids");
    let board = env.board();
    let late: Vec<Obj> = env.tasks(&board).into_iter().filter(|t| ids.iter().any(|i| i == s_of(t, "id")) && is_overdue(t, &board, env.today)).collect();
    let done: Vec<Obj> = late.iter().filter_map(|t| check_done(t, &board, env.now, true, &mut env.rng)).collect();
    if done.is_empty() {
        return Ok(Value::Bool(false));
    }
    let msg = format!("지난 할 일 {}건 완료 (Ctrl+Z 되돌리기)", done.len());
    save_tasks(env, done, &msg)
}

fn finalize_pending(env: &mut Env, a: &Value) -> R {
    let tid = gs(a, "tid");
    let Some((t, board, all)) = find(env, &tid) else { return Ok(Value::Bool(false)) };
    let (t2, nt) = finalize_complete(&t, &board, &all, env.today, env.now, &mut env.rng);
    let mut v = vec![t2];
    v.extend(nt);
    save_tasks(env, v, &format!("최종 완료: {}", s_of(&t, "title")))
}

fn revert_pending_cmd(env: &mut Env, a: &Value) -> R {
    let tid = gs(a, "tid");
    let Some((t, board, _)) = find(env, &tid) else { return Ok(Value::Bool(false)) };
    let t2 = revert_pending(&t, &board, env.now, &mut env.rng);
    let to = column_name(&board, &effective_column(&t2, &board));
    save_tasks(env, vec![t2], &format!("확인 대기 풀기: {} → {to}", s_of(&t, "title")))
}

/// 달력 날짜에 "날짜 없음" 줄을 놓음 = 그날 마감 — 파일의 최신 할 일에 마감만 얹는다(원본 Undated.drop_on_date, 1.8.0 D1)
fn drop_undated(env: &mut Env, a: &Value) -> R {
    let tid = gs(a, "tid");
    let Some(d) = super::gdate(a, "date") else { return Ok(Value::Bool(false)) };
    match env.store.load_task(&tid).filter(|t| !is_true(t, "deleted")) {
        Some(latest) => save_tasks(env, vec![with_due(&latest, d)], &format!("마감 {}: {} (날짜 없음에서)", fmt_md(d), s_of(&latest, "title"))),
        None => Ok(json!({"warn": "그 할 일은 다른 곳에서 지워졌거나 읽을 수 없습니다 — 마감을 넣지 않았습니다"})),
    }
}

// ════════════════════════════════════════════════════════════════════════
//  편집 창(TaskDialog)
// ════════════════════════════════════════════════════════════════════════
const MONTHLY_BY: [(&str, &str); 2] = [("day", "매월 N일"), ("weekday", "매월 N번째 요일")];

/// 편집 창 처음 값 — 원본 TaskDialog._fill. `task` 있으면 편집(파일 서명 `sig` 와 함께), 없으면 새 할 일(`defaults`)
fn dialog_open(env: &mut Env, a: &Value) -> R {
    let board = env.board();
    let tid = gos(a, "tid").filter(|t| !t.is_empty());
    let (base, sig, is_new) = match &tid {
        Some(tid) => {
            let Some(t) = env.store.load_task(tid) else { return Ok(json!({"missing": true})) };
            (t, file_sig(env, tid), false)
        }
        None => (gobj(a, "defaults").unwrap_or_default(), Value::Null, true),
    };
    let fields = fill_fields(env, &base, &board);
    let linked = !is_new && task_link(&base).is_some();
    let meeting_id = if linked { task_link(&base).map(|(m, _)| m) } else { None };
    let cols: Vec<Value> = columns(&board).iter().map(|c| json!({"id": c["id"], "name": c["name"]})).collect();
    Ok(json!({
        "is_new": is_new, "task": base, "sig": sig, "fields": fields, "linked": linked, "meeting_id": meeting_id, "columns": cols,
        "priorities": PRIORITY_LABEL.iter().map(|(k, v)| json!({"key": k, "label": v})).collect::<Vec<_>>(),
        "week_start": board.get("week_start").cloned().unwrap_or(js("mon")),
        "repeat_labels": REPEAT_LABEL.iter().map(|(k, v)| json!({"key": k, "label": v})).collect::<Vec<_>>(),
        "monthly_by": MONTHLY_BY.iter().map(|(k, v)| json!({"key": k, "label": v})).collect::<Vec<_>>(),
        "week_ordinals": WEEK_ORDINALS.iter().map(|k| json!({"key": k, "label": week_ordinal_label(*k)})).collect::<Vec<_>>(),
        "weekday_names": WEEKDAY_KO,
        "today": iso(env.today),
    }))
}

fn fill_fields(env: &Env, t: &Obj, board: &Obj) -> Value {
    let cid = if t.get("column").is_some_and(crate::tools::todo::truthy) { effective_column(t, board) } else { column_ids(board).first().cloned().unwrap_or_default() };
    let rule = repeat_rule(t);
    let anchor = strict_date(t.get("due")).or_else(|| strict_date(t.get("start"))).unwrap_or(env.today);
    let (wk0, wd0) = weekday_ordinal(anchor);
    let m = match &rule {
        Some(r) if r.monthly() => (r.by.clone(), r.day, r.week, r.weekday),
        _ => ("day".to_string(), anchor.day0() as i64 + 1, wk0, wd0),
    };
    let a = alarm::norm(t.get(alarm::KEY));
    let pri = t.get("priority").and_then(Value::as_str).filter(|p| PRIORITIES.contains(p)).unwrap_or("normal");
    json!({
        "title": s_of(t, "title"), "note": s_of(t, "note"), "cid": cid, "priority": pri,
        "start": s_of(t, "start"), "due": s_of(t, "due"),
        "rep_freq": rule.as_ref().map(|r| r.freq.clone()).unwrap_or_default(), "rep_every": rule.as_ref().map(|r| r.every).unwrap_or(1),
        "rep_by": m.0, "rep_day": m.1, "rep_week": m.2, "rep_weekday": m.3,
        "label": task_label(t).unwrap_or_default(),
        "alarm_on": a.is_some(),
        "alarm_date": a.as_ref().map(|x| s_of(x, "date").to_string()).unwrap_or_default(),
        "alarm_time": a.as_ref().map(|x| s_of(x, "time").to_string()).unwrap_or_default(),
    })
}

/// 화면 값 → 반복 규칙(없음이면 None) — 원본 `_form_rule`
fn form_rule(f: &Value, anchor: Option<NaiveDate>) -> Option<Rule> {
    let freq = gs(f, "rep_freq");
    if freq.is_empty() {
        return None;
    }
    make_repeat(&freq, gi(f, "rep_every").unwrap_or(1), &gs(f, "rep_by"), gi(f, "rep_day"), gi(f, "rep_week"), gi(f, "rep_weekday"), anchor)
}

/// 반복·알람 안내 글 — 원본 `_rep_changed`·`_alarm_changed`
fn dialog_hint(_env: &mut Env, a: &Value) -> R {
    let f = a.get("form").cloned().unwrap_or(Value::Null);
    let rule = form_rule(&f, None);
    let rep = rule.as_ref().map(|r| format!("({} · 완료하면 원래 마감일 기준으로 다음 회차를 만듭니다)", repeat_text(Some(r)))).unwrap_or_default();
    Ok(json!({"rep_hint": rep, "alarm_hint": if gb(&f, "alarm_on") { "(시간을 비우면 오전 9시)" } else { "" }}))
}

/// 입력 → (할 일 또는 오류글, 칸 id) — 원본 form_task
fn form_task(env: &Env, base: &Obj, f: &Value, board: &Obj) -> Result<(Obj, String), String> {
    let mut t = base.clone();
    t.insert("title".into(), js(gs(f, "title").trim()));
    t.insert("note".into(), js(norm_check_note(&gs(f, "note"))));
    let ids = column_ids(board);
    let cid = Some(gs(f, "cid")).filter(|c| ids.contains(c)).or_else(|| ids.first().cloned()).unwrap_or_default();
    t.insert("priority".into(), js(Some(gs(f, "priority")).filter(|p| PRIORITIES.contains(&p.as_str())).unwrap_or_else(|| "normal".into())));
    let mut errs = vec![];
    for (key, lab) in [("start", "시작일"), ("due", "마감일")] {
        let (d, warn) = parse_date(&gs(f, key), env.today);
        if !warn.is_empty() {
            errs.push(format!("{lab} — {warn}"));
        }
        t.insert(key.into(), iso_date_v(d));
    }
    if !errs.is_empty() {
        return Err(errs.join("\n"));
    }
    let anchor = strict_date(t.get("due")).or_else(|| strict_date(t.get("start"))).unwrap_or(env.today);
    match form_rule(f, Some(anchor)) {
        Some(r) => {
            t.insert("repeat".into(), r.to_value());
        }
        None => {
            t.remove("repeat");
        }
    }
    // 앱 사이 링크 붙임(R0726 연동 2단계): 폼에 `links` 가 있으면 그 목록이 정한다(빈 목록 = 모두 뗌). 없으면 편집창을 연 때의 값을 그대로 둔다 — 폼 없는 호출이 붙임을 지우지 않게.
    if let Some(list) = f.get(link::KEY) {
        let known: Vec<String> = base.get(link::KEY).and_then(Value::as_array).into_iter().flatten().filter_map(|l| l.get("id").and_then(Value::as_str)).map(str::to_string).collect();
        let list = link::clean_list(list, env.now, &mut Sys::new(), &known).map_err(|e| e.to_string())?;
        if list.is_empty() {
            // 붙임이 있던 할 일은 키를 지우지 않고 빈 목록으로 둔다 — 키가 없어지면 동기화 합치기가 줄 단위가 아니라 통째 충돌로 본다(다른 기기가 그사이 붙인 줄도 살리려면 `[]`)
            if t.contains_key(link::KEY) {
                t.insert(link::KEY.into(), Value::Array(vec![]));
            }
        } else {
            t.insert(link::KEY.into(), Value::Array(list));
        }
    }
    let lab = gs(f, "label");
    if labeltags::is_label(&lab) {
        t.insert("label".into(), js(lab));
    } else {
        t.remove("label");
    }
    let (t, warn) = alarm::set_alarm(&t, gb(f, "alarm_on"), &gs(f, "alarm_date"), &gs(f, "alarm_time"), env.today);
    if !warn.is_empty() && (alarm::norm(t.get(alarm::KEY)).is_none() || warn.contains("형식")) {
        return Err(format!("알람 — {warn}"));
    }
    Ok((t, cid))
}

/// 저장 — 원본 TaskDialog.save. 인자: `tid`(없으면 새 할 일)·`base`(편집창이 들고 있는 할 일)·`form`·`sig`(창을 연 때 파일 서명)·`choice`("overwrite"|"reload")
fn save_form(env: &mut Env, a: &Value) -> R {
    let board = env.board();
    let base = gobj(a, "base").unwrap_or_default();
    let f = a.get("form").cloned().unwrap_or(Value::Null);
    let (t, cid) = match form_task(env, &base, &f, &board) {
        Ok(v) => v,
        Err(e) => return Ok(json!({"ok": false, "error": e})),
    };
    let mut probe = t.clone();
    probe.insert("column".into(), js(cid.clone()));
    let probs = validate_task(&probe, Some(&board));
    if !probs.is_empty() {
        return Ok(json!({"ok": false, "error": probs.join("\n")}));
    }
    let tid = gos(a, "tid").filter(|t| !t.is_empty());
    let Some(tid) = tid else {
        let all = env.tasks(&board);
        let opts = NewOpts { column: Some(cid), start: gos(&Value::Object(t.clone()), "start"), due: gos(&Value::Object(t.clone()), "due"), priority: Some(s_of(&t, "priority").to_string()), note: s_of(&t, "note").to_string() };
        let mut nt = new_task(s_of(&t, "title"), env.now, &board, &all, &opts, &mut env.rng);
        for k in ["repeat", "label", "alarm", link::KEY] {
            if t.get(k).is_some_and(crate::tools::todo::truthy) {
                nt.insert(k.into(), t[k].clone());
            }
        }
        let title = s_of(&nt, "title").to_string();
        let new_id = id_of(&nt);
        let mut r = save_tasks(env, vec![nt], &format!("새 할 일: {title}"))?;
        r["ok"] = json!(true);
        r["saved_id"] = js(new_id);
        return Ok(r);
    };
    let mut t = t;
    let sig_now = file_sig(env, &tid);
    if a.get("sig").unwrap_or(&Value::Null) != &sig_now {
        match gs(a, "choice").as_str() {
            "" => return Ok(json!({"ok": false, "conflict": true, "error": "이 편집창을 연 뒤에 이 할 일이 다른 곳에서 바뀌었습니다. 아래에서 고르세요."})),
            "reload" => {
                let Some(cur) = env.store.load_task(&tid) else { return Ok(json!({"ok": false, "error": "파일을 읽을 수 없습니다 (지워졌거나 깨짐)"})) };
                let fields = fill_fields(env, &cur, &board);
                return Ok(json!({"ok": false, "reloaded": true, "task": cur, "sig": file_sig(env, &tid), "fields": fields, "error": "바뀐 내용을 다시 불러왔습니다. 확인하고 다시 저장하세요."}));
            }
            _ => {
                if let Some(cur) = env.store.load_task(&tid) {
                    // 덮어쓰기 — 내가 안 건드린 키는 최신본 유지
                    let mut merged = cur;
                    for k in ["title", "note", "priority", "start", "due"] {
                        merged.insert(k.into(), t.get(k).cloned().unwrap_or(Value::Null));
                    }
                    // 붙임: 내 목록 + 편집창을 연 뒤 다른 곳에서 새로 붙은 줄(내가 뗀 줄은 되살리지 않는다)
                    let mine: Vec<Value> = t.get(link::KEY).and_then(Value::as_array).cloned().unwrap_or_default();
                    let joined = link::merge_overwrite(&merged, &base, &mine);
                    if joined.is_empty() {
                        if merged.contains_key(link::KEY) {
                            merged.insert(link::KEY.into(), Value::Array(vec![]));
                        }
                    } else {
                        merged.insert(link::KEY.into(), Value::Array(joined));
                    }
                    for k in ["repeat", "label", "alarm", "alarm_done", "alarm_snooze"] {
                        match t.get(k) {
                            Some(v) => {
                                merged.insert(k.into(), v.clone());
                            }
                            None => {
                                merged.remove(k);
                            }
                        }
                    }
                    t = merged;
                }
            }
        }
    }
    if effective_column(&t, &board) != cid {
        t = move_to_column(&t, &cid, &board, env.now, &mut env.rng);
        let others: Vec<Obj> = env.tasks(&board).into_iter().filter(|x| s_of(x, "id") != tid).collect();
        t.insert("order".into(), jnum(top_order(&others, &board, &cid)));
    }
    let title = s_of(&t, "title").to_string();
    let mut r = save_tasks(env, vec![t], &format!("저장: {title}"))?;
    r["ok"] = json!(true);
    Ok(r)
}

fn note_checks_cmd(a: &Value) -> R {
    let c: Vec<Value> = note_checks(&gs(a, "note")).into_iter().map(|(n, d, t)| json!([n, d, t])).collect();
    Ok(json!({"checks": c}))
}

/// 체크 줄 `line_no` 를 `done` 으로 — 메모 글자를 바꾸고, 있는 할 일이면 메모만 바로 저장(원본 TaskDialog.set_check)
fn check_toggle(env: &mut Env, a: &Value) -> R {
    let note = norm_check_note(&toggle_check(&gs(a, "note"), gi(a, "line_no").unwrap_or(0), Some(gb(a, "done"))));
    let tid = gos(a, "tid").filter(|t| !t.is_empty());
    let checks: Vec<Value> = note_checks(&note).into_iter().map(|(n, d, t)| json!([n, d, t])).collect();
    let Some(tid) = tid else { return Ok(json!({"note": note, "checks": checks, "saved": Value::Null})) };
    let Some(cur) = env.store.load_task(&tid) else { return Ok(json!({"note": note, "checks": checks, "saved": false, "error": "파일을 읽을 수 없어 체크를 저장하지 못했습니다 (지워졌거나 깨짐)"})) };
    let mut t = cur;
    t.insert("note".into(), js(note.clone()));
    let title = s_of(&t, "title").to_string();
    let mut r = save_tasks(env, vec![t], &format!("체크 {}: {title}", if gb(a, "done") { "함" } else { "풂" }))?;
    r["note"] = js(note);
    r["checks"] = Value::Array(checks);
    r["saved"] = json!(true);
    r["sig"] = file_sig(env, &tid);
    Ok(r)
}

fn date_parse(env: &mut Env, a: &Value) -> R {
    let (d, warn) = parse_date(&gs(a, "text"), env.today);
    Ok(json!({"iso": d.map(iso), "warn": warn}))
}

// ════════════════════════════════════════════════════════════════════════
//  보드 설정
// ════════════════════════════════════════════════════════════════════════
/// 칸 추가·이름·순서·완료칸·삭제·주 시작 요일 — 원본 `_board_apply`. 인자 `op`: add|rename|move|done|delete|week
fn board_apply(env: &mut Env, a: &Value) -> R {
    let (board, _) = match env.store.load_board(true) {
        Ok(v) => v,
        Err(_) => return Ok(json!({"ok": false, "error": "저장하지 못했습니다: board.json 을 읽지 못했습니다"})),
    };
    let cid = gs(a, "cid");
    let (b, e, msg) = match gs(a, "op").as_str() {
        "add" => {
            let (b, e) = board_add_column(&board, &gs(a, "name"), env.now, &mut env.rng);
            (b, e, "칸을 추가했습니다")
        }
        "rename" => {
            let (b, e) = board_rename_column(&board, &cid, &gs(a, "name"));
            (b, e, "이름을 바꿨습니다")
        }
        "move" => {
            let (b, e) = board_move_column(&board, &cid, gi(a, "delta").unwrap_or(0));
            (b, e, "순서를 바꿨습니다")
        }
        "done" => {
            let (b, e) = board_set_done(&board, &cid);
            (b, e, "완료칸을 바꿨습니다 (완료 시각은 칸을 옮길 때부터 기록)")
        }
        "delete" => {
            let all = env.tasks(&board);
            let (b, e) = board_delete_column(&board, &cid, &all);
            (b, e, "칸을 지웠습니다")
        }
        "week" => {
            let mut b = board.clone();
            b.insert("week_start".into(), js(if gs(a, "week") == "sun" { "sun" } else { "mon" }));
            (b, String::new(), "주 시작 요일을 바꿨습니다")
        }
        other => return err(format!("모르는 보드 명령: {other}")),
    };
    if !e.is_empty() {
        return Ok(json!({"ok": false, "error": e}));
    }
    if let Err(e) = env.store.save_board(&b) {
        return Ok(json!({"ok": false, "error": format!("저장하지 못했습니다: {e}")}));
    }
    let mut r = saved(msg.to_string(), json!(board), json!(b), !obj_eq(&board, &b), env)?;
    r["ok"] = json!(true);
    Ok(r)
}

/// 보드 되돌리기·다시 하기 — 지금 보드가 `expect` 와 다르면 하지 않는다(원본 `_record_board.put`)
fn put_board(env: &mut Env, a: &Value) -> R {
    let verb = gs(a, "verb");
    let (want, expect) = (gobj(a, "want").unwrap_or_default(), gobj(a, "expect").unwrap_or_default());
    let cur = env.board();
    if !obj_eq(&cur, &expect) {
        return Ok(json!({"skipped": true, "msg": format!("보드가 다른 곳에서 바뀌어 {verb} 하지 않았습니다")}));
    }
    env.store.save_board(&want)?;
    saved(format!("보드 {verb}"), Value::Null, Value::Null, false, env)
}

pub(crate) fn pending_tip(t: &Obj) -> String {
    let pc = t.get(PENDING_KEY).and_then(Value::as_object).cloned().unwrap_or_default();
    let since = cut(s_of(&pc, "since"), 16).replace('T', " ");
    let note = s_of(&pc, "note").trim().to_string();
    format!("이전 판의 자동화 확인 대기{}{}\n우클릭: 최종 완료 · 확인 대기 풀기", if since.is_empty() { String::new() } else { format!(" — {since}부터") }, if note.is_empty() { String::new() } else { format!("\n{note}") })
}
