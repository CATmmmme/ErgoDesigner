//! 일정·회의·종류·회의 띠 — 원본 ui/tabs/todo_plan.py 의 `Plan`·`ScheduleDialog` 규칙 부분(저장·되돌리기 기준·거르기·보내기).
//! 회의 칸에 치는 동안의 편집본은 화면이 들고, 잠깐 뒤(0.8초) `meeting_save` 로 바뀐 필드만 보낸다(줄은 `merge_lines` 로 합친다).
//! 바탕화면 회의 창을 띄우는 일(`toggle_desk` 의 창 쪽)은 이 파일에 없다 — 화면이 `desk.on` 을 저장한 뒤 `float_meeting_open` 으로 부른다(core `float::meet_desk`, 앱 `float/meeting.rs`).

use std::collections::BTreeSet;

use serde_json::{json, Value};

use super::{err, gb, gdate, gi, gobj, gos, gs, gstrs, iso, js, saved, Env, TagFilter, R};
use crate::labeltags;
use crate::tools::todo::dates::*;
use crate::tools::todo::repeat::task_label;
use crate::tools::todo::schedule as S;
use crate::tools::todo::schedule::ItemKind;
use crate::tools::todo::task::NewOpts;
use crate::tools::todo::{is_true, s_of, Obj};

const SCHED_FIELDS: [&str; 8] = ["person", "title", "start", "end", "note", "kind", "label", "deleted"]; // 원본 core/schedule.py SCHED_FIELDS
const MEET_FIELDS: [&str; 7] = ["date", "title", "attendees", "lines", "label", "desk", "deleted"]; // 원본 MEET_FIELDS
const ALL: &str = "(모두)"; // 원본 todo_plan.ALL

pub fn call(env: &mut Env, name: &str, a: &Value) -> Option<R> {
    Some(match name {
        "schedule_list" => schedule_list(env, a),
        "sched_open" => sched_open(env, a),
        "sched_save" => sched_save(env, a),
        "plan_update" => plan_update(env, a),
        "plan_shift" => plan_shift(env, a),
        "plan_put" => plan_put(env, a),
        "kinds_list" => Ok(json!({"kinds": env.sched.load_kinds(), "meeting": S::KIND_MEETING})),
        "kind_add" => kind_add(env, a),
        "kind_edit" => kind_edit(env, a),
        "kind_delete" => kind_delete(env, a),
        "kinds_put" => kinds_put(env, a),
        "meeting_list" => meeting_list(env, a),
        "meeting_get" => meeting_get(env, a),
        "meeting_new" => meeting_new(env, a),
        "meeting_save" => meeting_save(env, a),
        "meeting_fields" => meeting_fields(env, a),
        "line_new" => line_new(env, a),
        "send_line" => send_line(env, a),
        "meeting_of_task" => meeting_of_task(env, a),
        "band" => band(env),
        "line_date" => line_date(env, a),
        _ => return None,
    })
}

fn store(env: &Env, kind: &str) -> ItemKind {
    let _ = env;
    if kind == "meeting" {
        ItemKind::Meet
    } else {
        ItemKind::Sched
    }
}

fn st<'a>(env: &'a Env, kind: &str) -> &'a S::ItemStore {
    if store(env, kind) == ItemKind::Meet {
        &env.meet
    } else {
        &env.sched
    }
}

fn fields_of(kind: &str) -> &'static [&'static str] {
    if kind == "meeting" {
        &MEET_FIELDS
    } else {
        &SCHED_FIELDS
    }
}

/// 필드를 바꿔 저장(바꾼 필드만) → `{msg, kind, id, before, after, fields, changed, item, state}`. 원본 `Plan._save`
fn save_item(env: &mut Env, kind: &str, item: &Obj, fields: &[String], base: Option<&Obj>, create: bool, label: &str) -> R {
    let now = env.now;
    let (new, before, fields): (Obj, Option<Obj>, Vec<String>) = if create {
        let new = st(env, kind).create(&Value::Object(item.clone()))?;
        let mut b = new.clone();
        b.insert("deleted".into(), Value::Bool(true));
        (new, Some(b), vec!["deleted".into()])
    } else {
        let fs: Vec<&str> = fields.iter().map(String::as_str).collect();
        let new = st(env, kind).save_fields(item, &fs, base, now)?;
        (new, base.cloned(), fields.to_vec())
    };
    let mut after = new.clone();
    if kind == "meeting" && !create && before.is_some() {
        if fields.iter().any(|f| f == "lines") {
            after.insert("lines".into(), Value::Array(S::norm_lines(item.get("lines")).into_iter().map(Value::Object).collect()));
        }
        if fields.iter().any(|f| f == "desk") {
            let mut d = S::norm_desk(before.as_ref().and_then(|b| b.get("desk")));
            if let Some(o) = item.get("desk").and_then(Value::as_object) {
                for (k, v) in o {
                    d.insert(k.clone(), v.clone());
                }
            }
            after.insert("desk".into(), Value::Object(S::norm_desk(Some(&Value::Object(d)))));
        }
    }
    let changed = before.as_ref().is_some_and(|b| fields.iter().any(|f| b.get(f) != after.get(f)));
    let id = s_of(&new, "id").to_string();
    let mut r = saved(label.to_string(), Value::Null, Value::Null, false, env)?;
    r["plan"] = json!({"kind": kind, "id": id, "before": before, "after": after, "fields": fields, "changed": changed, "label": label});
    r["item"] = Value::Object(new);
    Ok(r)
}

// ════════════════════════════════════════════════════════════════════════
//  일정
// ════════════════════════════════════════════════════════════════════════
fn kind_id_by_name(kinds: &[Obj], name: &str) -> Option<String> {
    kinds.iter().find(|k| s_of(k, "name") == name).map(|k| s_of(k, "id").to_string())
}

/// 일정 표에 보이는 줄 — 거르기(`person`·`kind`·`from`·`to`·`text`·`deleted`·태그 `filter`)와 정렬(`sort`·`reverse`). 화면 표(`schedule_list`)가 쓴다.
pub(super) fn visible_schedules(env: &Env, all: &[Obj], kinds: &[Obj], a: &Value) -> Vec<Obj> {
    let person = gs(a, "person");
    let kind = gs(a, "kind");
    let kid = if kind.is_empty() || kind == ALL { None } else { kind_id_by_name(kinds, &kind) };
    let (from, _) = parse_date(&gs(a, "from"), env.today);
    let (to, _) = parse_date(&gs(a, "to"), env.today);
    let items = S::filter_schedules(all, if person == ALL { "" } else { &person }, kid.as_deref(), from, to, &gs(a, "text"), gb(a, "deleted"));
    let items = TagFilter::of(a).apply(items);
    let sort = Some(gs(a, "sort")).filter(|s| !s.is_empty()).unwrap_or_else(|| "start".into());
    S::sort_schedules(&items, &sort, gb(a, "reverse"), kinds)
}

/// 일정 표 — 인자: `person`·`kind`(이름)·`from`·`to`·`text`·`sort`(키)·`reverse`·`deleted`
fn schedule_list(env: &mut Env, a: &Value) -> R {
    let (all, _) = env.sched.load_all();
    let kinds = env.sched.load_kinds();
    let person = gs(a, "person");
    let kind = gs(a, "kind");
    let deleted = gb(a, "deleted");
    let items = visible_schedules(env, &all, &kinds, a);
    let rows: Vec<Value> = items
        .iter()
        .map(|s| {
            let k = S::kind_of(&kinds, s.get("kind").and_then(Value::as_str).unwrap_or(""));
            json!({"id": s_of(s, "id"), "person": s_of(s, "person"), "title": s_of(s, "title"), "span": S::span_text(s), "kind": s_of(&k, "name"), "color": k["color"],
                "note": s_of(s, "note").split('\n').next().unwrap_or(""), "label": s.get("label"), "deleted": deleted})
        })
        .collect();
    let filters_on = [person != ALL && !person.is_empty(), !kind.is_empty() && kind != ALL, !gs(a, "from").is_empty(), !gs(a, "to").is_empty()].iter().filter(|x| **x).count();
    let empty = if deleted {
        "지운 일정이 없습니다."
    } else if filters_on > 0 || !gs(a, "text").is_empty() || TagFilter::of(a).is_on() {
        "조건에 맞는 일정이 없습니다."
    } else {
        "일정이 없습니다. [+ 새 일정]으로 추가하세요."
    };
    Ok(json!({"rows": rows, "count": rows.len(), "people": S::people(&all), "kinds": kinds.iter().map(|k| s_of(k, "name")).collect::<Vec<_>>(),
        "sorts": S::SORT_KEYS.iter().map(|(k, n)| json!({"key": k, "name": n})).collect::<Vec<_>>(), "filters_on": filters_on, "empty": empty}))
}

/// 일정 편집 창 처음 값 — 인자 `sid`(없으면 새)·`defaults`{start,end,person,label}
fn sched_open(env: &mut Env, a: &Value) -> R {
    let kinds = env.sched.load_kinds();
    let (item, is_new) = match gos(a, "sid").filter(|s| !s.is_empty()) {
        Some(sid) => match env.sched.load(&sid) {
            Some(s) => (s, false),
            None => return Ok(json!({"missing": true})),
        },
        None => {
            let d = a.get("defaults").cloned().unwrap_or(Value::Null);
            let start = gdate(&d, "start").unwrap_or(env.today);
            let end = gdate(&d, "end").unwrap_or(start);
            (json!({"person": gs(&d, "person"), "start": iso(start), "end": iso(end), "kind": kinds.first().map(|k| s_of(k, "id")).unwrap_or(""), "label": gs(&d, "label")}).as_object().cloned().unwrap_or_default(), true)
        }
    };
    let k = S::kind_of(&kinds, if s_of(&item, "kind").is_empty() { kinds.first().map(|k| s_of(k, "id")).unwrap_or("") } else { s_of(&item, "kind") });
    let fields = json!({"person": s_of(&item, "person"), "title": s_of(&item, "title"), "start": s_of(&item, "start"), "end": s_of(&item, "end"), "kind": s_of(&k, "name"), "note": s_of(&item, "note"), "label": task_label(&item).unwrap_or_default()});
    Ok(json!({"is_new": is_new, "id": item.get("id"), "fields": fields, "kinds": kinds.iter().map(|k| s_of(k, "name")).collect::<Vec<_>>(), "item": item,
        "week_start": env.board().get("week_start").cloned().unwrap_or(js("mon")), "today": iso(env.today)}))
}

/// 화면 값 → 일정 값 또는 오류글 — 원본 `ScheduleDialog.form`
fn sched_form(env: &Env, f: &Value, kinds: &[Obj]) -> Result<Obj, String> {
    let (s_txt, e_txt) = (gs(f, "start"), gs(f, "end"));
    let (a, wa) = parse_date(&s_txt, env.today);
    let (b, wb) = parse_date(&e_txt, env.today);
    if a.is_none() && b.is_none() {
        return Err(if !wa.is_empty() { wa } else if !wb.is_empty() { wb } else { "기간(시작)을 적으세요".into() });
    }
    if (!s_txt.trim().is_empty() && a.is_none()) || (!e_txt.trim().is_empty() && b.is_none()) {
        return Err(if !wa.is_empty() { wa } else { wb });
    }
    let kid = kind_id_by_name(kinds, &gs(f, "kind")).or_else(|| kinds.first().map(|k| s_of(k, "id").to_string())).unwrap_or_default();
    let (mut a, mut b) = (a.or(b).unwrap_or(env.today), b.or(a).unwrap_or(env.today));
    if a > b {
        std::mem::swap(&mut a, &mut b);
    }
    Ok(json!({"person": gs(f, "person").trim(), "title": gs(f, "title").trim(), "start": iso(a), "end": iso(b), "kind": kid, "note": gs(f, "note"), "label": labeltags::norm_key(&gs(f, "label")).unwrap_or_default()}).as_object().cloned().unwrap_or_default())
}

/// 일정 저장 — 인자 `sid`(없으면 새)·`form`·`opened`(연 때 칸 값 — 바꾼 칸만 저장, 원본 L170-1)
fn sched_save(env: &mut Env, a: &Value) -> R {
    let kinds = env.sched.load_kinds();
    let f = a.get("form").cloned().unwrap_or(Value::Null);
    let v = match sched_form(env, &f, &kinds) {
        Ok(v) => v,
        Err(e) => return Ok(json!({"ok": false, "error": e})),
    };
    if s_of(&v, "person").is_empty() && s_of(&v, "title").is_empty() {
        return Ok(json!({"ok": false, "error": "사람이나 제목 중 하나는 적으세요"}));
    }
    let Some(sid) = gos(a, "sid").filter(|s| !s.is_empty()) else {
        let (all, _) = env.sched.load_all();
        let taken: Vec<String> = all.iter().map(|s| s_of(s, "id").to_string()).collect();
        let mut s = match S::new_schedule(s_of(&v, "person"), s_of(&v, "title"), Some(s_of(&v, "start")), Some(s_of(&v, "end")), s_of(&v, "kind"), s_of(&v, "note"), env.now, &mut env.rng, &taken) {
            Ok(s) => s,
            Err(e) => return Ok(json!({"ok": false, "error": e})),
        };
        if !s_of(&v, "label").is_empty() {
            s.insert("label".into(), v["label"].clone());
        }
        let mut r = save_item(env, "schedule", &s, &[], None, true, "새 일정")?;
        let new = r["item"].as_object().cloned().unwrap_or_default();
        r["msg"] = js(format!("일정을 더했습니다 — {} ({})", S::sched_text(&new, &kinds), S::span_text(&new)));
        r["ok"] = json!(true);
        return Ok(r);
    };
    if env.sched.load(&sid).is_none() { return Ok(json!({"ok": false, "error": "일정을 찾지 못했습니다(다른 곳에서 지웠을 수 있음)"})); }
    let opened = gobj(a, "opened").unwrap_or_default();
    // 태그 칸이 없는 입력(다른 화면·옛 화면)이면 저장된 태그를 건드리지 않는다
    let changed: Obj = v.iter().filter(|(k, x)| opened.get(*k) != Some(*x) && (*k != "label" || f.get("label").is_some())).map(|(k, x)| (k.clone(), x.clone())).collect();
    if changed.is_empty() {
        return Ok(json!({"ok": true, "unchanged": true}));
    }
    let mut r = update_item(env, "schedule", &sid, &changed, "일정 고침")?;
    r["ok"] = json!(true);
    Ok(r)
}

/// 필드 바꾸기 — 원본 `update_schedule`·`set_meeting_fields`(`label` 빈 값 = 지움)
fn update_item(env: &mut Env, kind: &str, id: &str, values: &Obj, label: &str) -> R {
    let Some(base) = st(env, kind).load(id) else { return err("항목을 찾지 못했습니다") };
    let mut item = base.clone();
    for (k, v) in values {
        if k == "label" && !v.as_str().is_some_and(|s| !s.is_empty()) {
            item.remove("label");
        } else {
            item.insert(k.clone(), v.clone());
        }
    }
    let fields: Vec<String> = fields_of(kind).iter().filter(|k| base.get(**k) != item.get(**k)).map(|k| k.to_string()).collect();
    if fields.is_empty() {
        return Ok(json!({"unchanged": true, "item": base}));
    }
    save_item(env, kind, &item, &fields, Some(&base), false, label)
}

/// 일정·회의 필드 바꾸기 — 인자 `kind`·`id`·`values`·`label`(되돌리기 이름)·`msg`(상태줄)
fn plan_update(env: &mut Env, a: &Value) -> R {
    let (kind, id) = (gs(a, "kind"), gs(a, "id"));
    let values = gobj(a, "values").unwrap_or_default();
    let label = Some(gs(a, "label")).filter(|s| !s.is_empty()).unwrap_or_else(|| if kind == "meeting" { "회의 고침".into() } else { "일정 고침".into() });
    let mut r = update_item(env, &kind, &id, &values, &label)?;
    if let Some(m) = gos(a, "msg") {
        r["msg"] = js(m.clone());
        if let Some(s) = r.get_mut("state") {
            s["status"] = js(format!("{}. {m}", s["status"].as_str().unwrap_or("")));
        }
    }
    Ok(r)
}

/// 일정 기간 옮기기(막대 끌기) — 원본 `shift_schedule`
fn plan_shift(env: &mut Env, a: &Value) -> R {
    let sid = gs(a, "id");
    let Some(s) = env.sched.load(&sid) else { return Ok(Value::Bool(false)) };
    let Some(n) = S::shift_schedule(&s, gi(a, "days").unwrap_or(0)) else { return Ok(Value::Bool(false)) };
    let values = json!({"start": n["start"], "end": n["end"]}).as_object().cloned().unwrap_or_default();
    update_item(env, "schedule", &sid, &values, "일정 고침")
}

/// 되돌리기·다시 하기 — 원본 `Plan._put`. 인자 `kind`·`want`·`expect`·`fields`·`verb`
fn plan_put(env: &mut Env, a: &Value) -> R {
    let kind = gs(a, "kind");
    let (want, expect) = (gobj(a, "want").unwrap_or_default(), gobj(a, "expect"));
    let fields = gstrs(a, "fields");
    let fs: Vec<&str> = fields.iter().map(String::as_str).collect();
    let ok = st(env, &kind).put_fields(&want, expect.as_ref(), &fs)?;
    let verb = gs(a, "verb");
    let msg = if ok { format!("{verb}: {}", if kind == "meeting" { "회의" } else { "일정" }) } else { format!("{verb}: 다른 곳에서 바뀐 항목이라 건너뜀") };
    saved(msg, Value::Null, Value::Null, false, env)
}

// ════════════════════════════════════════════════════════════════════════
//  종류
// ════════════════════════════════════════════════════════════════════════
/// 종류 바꾸기 → `{kinds, why, plan(되돌리기 기록)}`. `f` 는 최신 목록에 적용(원본 `_kinds_update`)
fn kinds_update(env: &mut Env, label: &str, f: impl FnOnce(Vec<Obj>) -> Result<Vec<Obj>, String>) -> R {
    match env.sched.update_kinds(f)? {
        Err(why) => Ok(json!({"ok": false, "why": why, "kinds": env.sched.load_kinds()})),
        Ok((new, old)) => {
            let o: std::collections::BTreeMap<String, Obj> = old.iter().map(|k| (s_of(k, "id").to_string(), k.clone())).collect();
            let n: std::collections::BTreeMap<String, Obj> = new.iter().map(|k| (s_of(k, "id").to_string(), k.clone())).collect();
            let mut ids: Vec<String> = old.iter().map(|k| s_of(k, "id").to_string()).collect();
            ids.extend(new.iter().map(|k| s_of(k, "id").to_string()).filter(|i| !o.contains_key(i)));
            let changes: Vec<Value> = ids.iter().filter(|i| o.get(*i) != n.get(*i)).map(|i| json!([i, n.get(i), o.get(i)])).collect();
            let mut r = saved(label.to_string(), Value::Null, Value::Null, false, env)?;
            r["ok"] = json!(true);
            r["kinds"] = json!(new);
            r["changes"] = Value::Array(changes);
            Ok(r)
        }
    }
}

fn kind_add(env: &mut Env, a: &Value) -> R {
    let (name, color) = (gs(a, "name"), Some(gs(a, "color")).filter(|c| !c.is_empty()).unwrap_or_else(|| "#A0A8B0".into()));
    let mut new_id = String::new();
    let mut rng = crate::tools::todo::rng::Sys::new();
    let mut r = kinds_update(env, "종류 더하기", |cur| {
        let (list, id) = S::add_kind(&cur, &name, &color, &mut rng)?;
        new_id = id;
        Ok(list)
    })?;
    r["new_id"] = js(new_id);
    Ok(r)
}

fn kind_edit(env: &mut Env, a: &Value) -> R {
    let (kid, name, color) = (gs(a, "kid"), gos(a, "name"), gos(a, "color"));
    kinds_update(env, "종류 고침", |cur| S::edit_kind(&cur, &kid, name.as_deref(), color.as_deref()))
}

fn kind_delete(env: &mut Env, a: &Value) -> R {
    let kid = gs(a, "kid");
    let sched = env.sched.load_all().0; // 쓰는지는 잠금 안에서 최신 일정으로(원본 L170-5) — 여기서 읽는 것이 최신
    kinds_update(env, "종류 지우기", |cur| S::delete_kind(&cur, &kid, &sched))
}

/// 종류 되돌리기 — 원본 `_put_kinds`. 인자 `changes`[[id, want, expect]…]
fn kinds_put(env: &mut Env, a: &Value) -> R {
    let changes: Vec<(String, Option<Obj>, Option<Obj>)> = a
        .get("changes")
        .and_then(Value::as_array)
        .map(|v| v.iter().filter_map(|c| Some((c.get(0)?.as_str()?.to_string(), c.get(1).and_then(Value::as_object).cloned(), c.get(2).and_then(Value::as_object).cloned()))).collect())
        .unwrap_or_default();
    let sched = env.sched.load_all().0;
    kinds_update(env, "종류 되돌림", |cur| S::apply_kind_changes(&cur, &changes, &sched))
}

// ════════════════════════════════════════════════════════════════════════
//  회의
// ════════════════════════════════════════════════════════════════════════
/// 회의 목록 — 인자 `query`·`deleted`·`filter`(태그)
fn meeting_list(env: &mut Env, a: &Value) -> R {
    let (all, _) = env.meet.load_all();
    let q = gs(a, "query");
    let filter = TagFilter::of(a);
    let found = filter.apply(S::search_meetings(&all, &q, gb(a, "deleted")));
    let (mut recent, mut old) = S::fold_meetings(&found, env.today, S::RECENT_DAYS);
    if !q.trim().is_empty() {
        recent = found.clone();
        old = vec![];
    }
    let row = |m: &Obj| json!({"id": s_of(m, "id"), "text": S::meeting_text(m), "label": m.get("label"), "deleted": is_true(m, "deleted")});
    Ok(json!({"recent": recent.iter().map(row).collect::<Vec<_>>(), "old": old.iter().map(row).collect::<Vec<_>>(), "found": found.len(), "old_days": S::RECENT_DAYS,
        "empty": if filter.is_on() { "조건에 맞는 회의가 없습니다" } else if q.trim().is_empty() { "회의가 없습니다. [+ 새 회의]로 만드세요." } else { "찾은 회의가 없습니다" }}))
}

fn meeting_get(env: &mut Env, a: &Value) -> R {
    let mid = gs(a, "mid");
    let Some(m) = env.meet.load(&mid) else { return Ok(json!({"missing": true})) };
    let tasks = env.tasks(&env.board());
    // 줄마다 이어진 할 일이 살아 있는지(할 일 보기 / 할 일로 보내기 단추)
    let linked: Vec<Value> = m.get("lines").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).map(|ln| {
        let ok = ln.get("task").and_then(Value::as_str).is_some_and(|t| tasks.iter().any(|x| s_of(x, "id") == t && !is_true(x, "deleted")));
        json!(ok)
    }).collect();
    Ok(json!({"meeting": m, "linked": linked, "line_kinds": S::LINE_KINDS.iter().map(|(k, n)| json!({"key": k, "name": n})).collect::<Vec<_>>()}))
}

/// 새 회의 — 인자 `day`·`title`·`label`(태그 — 태그 하나만 보는 필터에서 만들 때)
fn meeting_new(env: &mut Env, a: &Value) -> R {
    let (all, _) = env.meet.load_all();
    let taken: Vec<String> = all.iter().map(|m| s_of(m, "id").to_string()).collect();
    let day = Some(gs(a, "day")).filter(|d| !d.is_empty()).unwrap_or_else(|| iso(env.today));
    let mut m = match S::new_meeting(&day, &gs(a, "title"), "", env.now, &mut env.rng, &taken) {
        Ok(m) => m,
        Err(e) => return Ok(json!({"ok": false, "error": e})),
    };
    if let Some(l) = labeltags::norm_key(&gs(a, "label")) {
        m.insert("label".into(), js(l));
    }
    let mut r = save_item(env, "meeting", &m, &[], None, true, "새 회의")?;
    r["ok"] = json!(true);
    Ok(r)
}

/// 회의 칸 저장 — 인자 `mid`·`edit`(화면 편집본)·`base`(읽은 판)·`fields`. 줄은 줄별로 합친다
fn meeting_save(env: &mut Env, a: &Value) -> R {
    let (edit, base) = (gobj(a, "edit").unwrap_or_default(), gobj(a, "base"));
    let fields = gstrs(a, "fields");
    if fields.iter().any(|f| !MEET_FIELDS.contains(&f.as_str())) {
        return err("회의 필드가 틀렸습니다");
    }
    // 날짜 칸은 해석해 넣는다(원본 `edit_field`) — 틀리면 알린다
    let mut edit = edit;
    if fields.iter().any(|f| f == "date") {
        let (d, warn) = parse_date(s_of(&edit, "date"), env.today);
        match d {
            Some(d) => {
                edit.insert("date".into(), js(iso(d)));
            }
            None => return Ok(json!({"ok": false, "error": if warn.is_empty() { "날짜를 적으세요".to_string() } else { warn }})),
        }
    }
    let mut r = save_item(env, "meeting", &edit, &fields, base.as_ref(), false, "회의 고침")?;
    r["ok"] = json!(true);
    Ok(r)
}

fn meeting_fields(env: &mut Env, a: &Value) -> R {
    let (mid, values) = (gs(a, "mid"), gobj(a, "values").unwrap_or_default());
    let mut r = update_item(env, "meeting", &mid, &values, "회의 고침")?;
    if let Some(m) = gos(a, "msg") {
        r["msg"] = js(m);
    }
    Ok(r)
}

/// 주요사항 줄 하나 — 줄 id 를 새로 짓는다(원본 `add_line`)
fn line_new(env: &mut Env, a: &Value) -> R {
    let kind = Some(gs(a, "kind")).filter(|k| !k.is_empty()).unwrap_or_else(|| "ref".into());
    let taken: BTreeSet<String> = gstrs(a, "taken").into_iter().collect();
    let id = S::line_id(&mut env.rng, &taken);
    let ln = S::norm_line(&json!({"id": id, "kind": kind, "text": gs(a, "text")}), &taken, &mut env.rng).unwrap_or_default();
    Ok(json!({"line": ln}))
}

/// 줄 기한 글 해석 — 원본 `edit_line` 의 due 칸
fn line_date(env: &mut Env, a: &Value) -> R {
    let text = gs(a, "text");
    if text.trim().is_empty() {
        return Ok(json!({"iso": null, "warn": ""}));
    }
    let (d, warn) = parse_date(&text, env.today);
    Ok(json!({"iso": d.map(iso), "warn": warn}))
}

/// 회의의 할 일 줄 → 할 일 하나 + 서로 잇기 — 원본 `send_line`. 인자 `mid`·`lid`
fn send_line(env: &mut Env, a: &Value) -> R {
    let (mid, lid) = (gs(a, "mid"), gs(a, "lid"));
    let Some(m) = env.meet.load(&mid) else { return Ok(json!({"ok": false, "error": "회의를 찾지 못했습니다"})) };
    let lines: Vec<Obj> = m.get("lines").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).cloned().collect();
    let Some(ln) = lines.iter().find(|x| s_of(x, "id") == lid) else { return Ok(json!({"ok": false, "error": "줄을 찾지 못했습니다"})) };
    let board = env.board();
    let tasks = env.tasks(&board);
    if let Some(t) = ln.get("task").and_then(Value::as_str).filter(|t| tasks.iter().any(|x| s_of(x, "id") == *t && !is_true(x, "deleted"))) {
        return Ok(json!({"ok": true, "already": true, "task": t, "msg": "이미 할 일로 보냈습니다 — [할 일 보기]"}));
    }
    let existing = tasks.iter().find(|x| !is_true(x, "deleted") && S::task_link(x) == Some((mid.clone(), Some(lid.clone())))).cloned();
    let made = existing.is_none();
    let mut tasks_before = serde_json::Map::new();
    let task = match existing {
        Some(t) => t,
        None => {
            let (title, due, note) = S::task_fields(&m, ln);
            let opts = NewOpts { column: None, start: None, due: due.map(iso), priority: None, note };
            let mut t = env.store.new_task(&title, env.now, &opts, &mut env.rng);
            t.insert(S::TASK_MEETING_KEY.into(), json!({"meeting": mid, "line": lid}));
            env.store.save_task(&mut t, env.now)?;
            tasks_before.insert(s_of(&t, "id").to_string(), Value::Null);
            t
        }
    };
    let tid = s_of(&task, "id").to_string();
    let mut item = m.clone();
    let new_lines: Vec<Value> = lines
        .iter()
        .map(|x| {
            let mut y = x.clone();
            if s_of(&y, "id") == lid {
                y.insert("task".into(), js(tid.clone()));
            }
            Value::Object(y)
        })
        .collect();
    item.insert("lines".into(), Value::Array(new_lines));
    let msg = if made { format!("회의에서 할 일로 보냈습니다 — {}", s_of(&task, "title")) } else { format!("회의에 연결했습니다(이미 만든 할 일) — {}", s_of(&task, "title")) };
    let mut r = save_item(env, "meeting", &item, &["lines".to_string()], Some(&m), false, "할 일로 보내기")?;
    r["ok"] = json!(true);
    r["task"] = js(tid.clone());
    r["made"] = json!(made);
    r["msg"] = js(msg);
    // 되돌리기 한 묶음: 새 할 일(휴지통으로) + 회의 줄 연결 — 화면이 묶는다
    r["task_before"] = Value::Object(tasks_before);
    r["task_after"] = json!({tid.clone(): env.store.load_task(&tid)});
    Ok(r)
}

/// 할 일 → 이어진 회의 — 있으면 회의 id
fn meeting_of_task(env: &mut Env, a: &Value) -> R {
    let tid = gs(a, "tid");
    let Some(t) = env.store.load_task(&tid) else { return Ok(json!({"mid": null})) };
    let Some((mid, _)) = S::task_link(&t) else { return Ok(json!({"mid": null})) };
    if env.meet.load(&mid).is_none() {
        return Ok(json!({"mid": null, "warn": "이어진 회의를 찾지 못했습니다"}));
    }
    Ok(json!({"mid": mid}))
}

/// 할 일 탭 위 띠 — 최근 회의 결정·참고 줄
fn band(env: &mut Env) -> R {
    let (all, _) = env.meet.load_all();
    let rows = S::band_lines(&all, env.today, S::BAND_MEETINGS, S::BAND_DAYS);
    let nd = rows.iter().filter(|(_, ln)| s_of(ln, "kind") == "decision").count();
    let nm: BTreeSet<&str> = rows.iter().map(|(m, _)| s_of(m, "id")).collect();
    let kind_name = |k: &str| S::LINE_KINDS.iter().find(|(x, _)| *x == k).map(|(_, n)| *n).unwrap_or("참고");
    let out: Vec<Value> = rows.iter().map(|(m, ln)| json!({"mid": s_of(m, "id"), "text": format!("[{}] {} — {}", kind_name(s_of(ln, "kind")), s_of(ln, "text").trim(), S::meeting_text(m).trim())})).collect();
    Ok(json!({"rows": out, "head": if rows.is_empty() { String::new() } else { format!("회의 참고 — 결정 {nd} · 참고 {} (최근 회의 {}건)", rows.len() - nd, nm.len()) }}))
}
