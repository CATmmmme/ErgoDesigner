//! 메모판 — 원본 ui/tabs/todo_notes.py(`Notes`: 저장·되돌리기 기준·복제·연결·영구 삭제·프로젝트)와 notes_canvas.py·notes_interact.py 의 규칙 부분.
//! 메모판은 두 곳(메모 페이지 / 달력의 메모 칸)에서 같은 명령을 쓴다. 글 입력·마우스 조작은 화면(web/js/tools/todo/memo.js)이 하고,
//! 자리 맞춤·크기·고르기·지도·연결 끝점·배율 같은 규칙은 [`crate::tools::todo::canvas`] 로 푼다. 마크다운 해석은 [`crate::tools::todo::markdown`].

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};

use super::{err, gb, gi, gobj, gos, gs, gstrs, js, objs, Env, R};
use crate::tools::todo::canvas::{self as C, Box4, View};
use crate::tools::todo::markdown;
use crate::tools::todo::notes::{self as N, BODY_MAX, GRID};
use crate::tools::todo::{is_true, s_of, truthy, Error, Obj};

pub fn call(env: &mut Env, name: &str, a: &Value) -> Option<R> {
    Some(match name {
        "memo_list" => memo_list(env, a),
        "memo_geo" => memo_geo(a),
        "memo_hit" => memo_hit(a),
        "memo_map" => memo_map(a),
        "memo_view" => memo_view(env, a),
        "memo_commit" => memo_commit(env, a),
        "memo_change" => memo_change(env, a),
        "memo_new" => memo_new(env, a),
        "memo_body" => memo_body(env, a),
        "memo_note_fix" => memo_note_fix(env, a),
        "memo_blocks" => Ok(memo_blocks(a)),
        "memo_toggle_check" => memo_toggle_check(env, a),
        "memo_collapse" => memo_collapse(env, a),
        "memo_link" => memo_link(env, a),
        "memo_duplicate" => memo_duplicate(env, a),
        "memo_purge" => memo_purge(env, a),
        "memo_put" => memo_put(env, a),
        "memo_project_change" => memo_project_change(env, a),
        "memo_project_check" => memo_project_check(env, a),
        "memo_select" => Ok(memo_select(a)),
        "memo_marquee" => Ok(memo_marquee(a)),
        _ => return None,
    })
}

/// 맨 앞으로(`z`) — 시각(ns)이되 같은 프로세스 안에서는 늘 커진다(원본 `time.time_ns()`)
fn z_ns(env: &Env) -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = env.now.and_utc().timestamp_nanos_opt().unwrap_or(1).max(1) as u64;
    let mut prev = LAST.load(Ordering::Relaxed);
    loop {
        let next = now.max(prev + 1);
        match LAST.compare_exchange(prev, next, Ordering::SeqCst, Ordering::Relaxed) {
            Ok(_) => return next,
            Err(p) => prev = p,
        }
    }
}

fn nsig(env: &Env) -> Value {
    super::sigs(env)["notes"].clone()
}

fn done(env: &Env, msg: impl Into<String>, mut r: Value) -> R {
    r["msg"] = js(msg);
    r["sig"] = nsig(env);
    Ok(r)
}

/// `z`(시각 ns, 1.8e18)는 화면(JS 숫자)이 담지 못해 화면과 주고받을 때는 글자로 바꾼다 — 파일에는 숫자 그대로
fn z_out(o: &Obj) -> Obj {
    let mut o = o.clone();
    if let Some(Value::Number(n)) = o.get("z") {
        let t = n.to_string();
        o.insert("z".into(), Value::String(t));
    }
    o
}

fn z_in(o: &Obj) -> Obj {
    let mut o = o.clone();
    if let Some(Value::String(t)) = o.get("z") {
        if let Ok(v @ Value::Number(_)) = serde_json::from_str::<Value>(t) {
            o.insert("z".into(), v);
        }
    }
    o
}

/// 메모 한 장 바뀜 기록 — 화면이 되돌리기 기록으로 쌓는다
fn change(before: Option<&Obj>, after: &Obj, fields: &[String]) -> Value {
    json!({"kind": "note", "id": s_of(after, "id"), "before": before.map(z_out), "after": z_out(after), "fields": fields})
}

fn changed(before: Option<&Obj>, after: &Obj, fields: &[String]) -> bool {
    before.is_some_and(|b| fields.iter().any(|f| b.get(f) != after.get(f)))
}

pub(super) fn project_active(project: Option<&str>, projects: &[Obj]) -> Option<String> {
    let p = project?;
    Some(if projects.iter().any(|x| s_of(x, "id") == p) { p.to_string() } else { String::new() })
}

/// 원본 `in_project`
pub(super) fn in_project(item: &Obj, active: &Option<String>, projects: &[Obj]) -> bool {
    match active {
        None => true,
        Some(a) => N::project_id(item, projects) == (!a.is_empty()).then(|| a.clone()),
    }
}

pub(super) fn project_arg(a: &Value) -> Option<String> {
    a.get("project").and_then(Value::as_str).map(str::to_string)
}

/// 원본 `Notes.project_label`
fn project_label(active: &Option<String>, projects: &[Obj]) -> String {
    match active {
        None => "전체".into(),
        Some(a) => projects.iter().find(|p| s_of(p, "id") == a).map(|p| s_of(p, "name").to_string()).unwrap_or_else(|| "미분류".into()),
    }
}

fn blocks_json(body: &str, folded: bool) -> Value {
    let mut blocks = markdown::parse(&body.replace('\r', ""));
    if folded {
        blocks.truncate(1);
    }
    let ink: Vec<bool> = blocks.iter().map(|(k, spans, _)| k == "rule" || k == "quote" || spans.iter().any(|(_, t)| !t.trim().is_empty())).collect();
    let (first, last) = (ink.iter().position(|x| *x), ink.iter().rposition(|x| *x));
    let (Some(f), Some(l)) = (first, last) else { return json!([]) };
    Value::Array(blocks[f..=l].iter().map(|(k, spans, n)| json!({"kind": k, "number": n, "spans": spans.iter().map(|(s, t)| json!([s, t])).collect::<Vec<_>>()})).collect())
}

fn note_json(n: &Obj) -> Value {
    let (x, y, w, h) = C::box_of(n);
    let collapsed = is_true(n, "collapsed");
    let body = s_of(n, "body");
    json!({
        "id": s_of(n, "id"), "x": x, "y": y, "w": w, "h": h, "h_full": N::geometry(n, false).map(|g| g[3]).unwrap_or(N::SIZE.1),
        "z": n.get("z").map(|z| z.as_str().map(str::to_string).unwrap_or_else(|| z.to_string())), "label": n.get("label"), "collapsed": collapsed, "deleted": is_true(n, "deleted"),
        "body": body, "links": n.get("links").cloned().unwrap_or(json!([])), "project": n.get("project"), "note": n.get("note"),
        "blocks": blocks_json(body, collapsed), "updated": n.get("updated"),
    })
}

fn links_json(items: &[(Obj, Box4)]) -> Value {
    Value::Array(C::visible_links(items).into_iter().map(|(s, t, a, b, both)| json!({"source": s, "target": t, "a": [a.0, a.1], "b": [b.0, b.1], "both": both})).collect())
}

/// 메모 목록 — 인자 `project`(없음=전체·""=미분류·id)·`deleted`·`query`·`prepare`(처음 읽기: 옛 제목 옮기기·빈 자리 채우기)
/// → `{items(맨 앞이 나중), matches, projects, active, label, links, warns, prepared, empty, sig}`
fn memo_list(env: &mut Env, a: &Value) -> R {
    let mut warns: Vec<String> = vec![];
    let mut prepared = true;
    if gb(a, "prepare") {
        if let Err(e) = env.notes.prepare(env.now) {
            prepared = false;
            warns.push(format!("메모 준비 실패 — 다음 폴링에서 다시 시도합니다: {e}"));
        }
    }
    let (all, w) = env.notes.load_all();
    warns.extend(w);
    let projects = env.notes.load_projects().unwrap_or_else(|e| {
        warns.push(e.to_string());
        vec![]
    });
    let active = project_active(project_arg(a).as_deref(), &projects);
    let deleted = gb(a, "deleted");
    let mut vis: Vec<Obj> = all.iter().filter(|n| is_true(n, "deleted") == deleted && in_project(n, &active, &projects)).cloned().collect();
    // z 는 시각(ns)이라 f64 로는 이웃 값이 같아진다 — 정수로 견준다(원본은 파이썬 정수)
    let zkey = |n: &Obj| -> i128 { n.get("z").and_then(|z| z.as_i64().map(i128::from).or_else(|| z.as_u64().map(i128::from)).or_else(|| z.as_f64().map(|f| f as i128))).unwrap_or(0) };
    vis.sort_by(|x, y| zkey(x).cmp(&zkey(y)).then(s_of(x, "id").cmp(s_of(y, "id"))));
    let q = gs(a, "query");
    let matches: Vec<String> = N::search(&vis, &q, deleted).iter().map(|n| s_of(n, "id").to_string()).collect();
    let boxed: Vec<(Obj, Box4)> = vis.iter().map(|n| (n.clone(), C::box_of(n))).collect();
    let plist: Vec<Value> = projects.iter().map(|p| json!({"id": s_of(p, "id"), "name": s_of(p, "name")})).collect();
    Ok(json!({
        "items": vis.iter().map(note_json).collect::<Vec<_>>(), "matches": matches, "links": links_json(&boxed),
        "projects": plist, "active": active, "label": project_label(&active, &projects),
        "warns": warns, "prepared": prepared,
        "empty": if deleted { "지운 메모가 없습니다." } else { "메모가 없습니다. 빈 곳을 두 번 누르면 새 메모가 생깁니다." },
        "sig": nsig(env),
    }))
}

fn pair(a: &Value, k: &str) -> (f64, f64) {
    let v = a.get(k).and_then(Value::as_array);
    (v.and_then(|v| v.first()).and_then(Value::as_f64).unwrap_or(0.0), v.and_then(|v| v.get(1)).and_then(Value::as_f64).unwrap_or(0.0))
}
fn num(a: &Value, k: &str) -> f64 {
    a.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}
fn view_of(a: &Value) -> View {
    C::view_state(a.get("view"))
}

fn box_val(g: Box4) -> Value {
    json!({"x": g.0, "y": g.1, "w": g.2, "h": g.3})
}

/// 끄는 동안의 미리보기 — 인자 `items`(끌기 시작 때의 메모들: id·x·y·w·h·collapsed·links·deleted)·`op`("move"|"resize"|없음)·`ids`·`id`·`edge`·`dx`·`dy`(세계 좌표 차)
/// → `{previews: {id: 상자}(격자에 붙은 자리), shown: {id: 상자}(실제로 그릴 자리 — 옮기기는 포인터를 그대로 따름), links}`
fn geo(a: &Value) -> (Value, Value, Vec<(Obj, Box4)>) {
    let items = objs(a.get("items"));
    let ids: BTreeSet<String> = gstrs(a, "ids").into_iter().collect();
    let (dx, dy) = (num(a, "dx"), num(a, "dy"));
    let op = gs(a, "op");
    let (mut previews, mut shown) = (serde_json::Map::new(), serde_json::Map::new());
    let mut out: Vec<(Obj, Box4)> = vec![];
    for n in &items {
        let id = s_of(n, "id").to_string();
        let g = C::box_of(n);
        let mut at = g;
        if op == "move" && ids.contains(&id) {
            previews.insert(id.clone(), box_val(C::moved(g, dx, dy)));
            at = (g.0 + dx, g.1 + dy, g.2, g.3);
            shown.insert(id.clone(), box_val(at));
        } else if op == "resize" && id == gs(a, "id") {
            at = C::resized(g, &gs(a, "edge"), dx, dy);
            previews.insert(id.clone(), box_val(at));
            shown.insert(id.clone(), box_val(at));
        }
        out.push((n.clone(), at));
    }
    (Value::Object(previews), Value::Object(shown), out)
}

fn memo_geo(a: &Value) -> R {
    let (previews, shown, boxed) = geo(a);
    Ok(json!({"previews": previews, "shown": shown, "links": links_json(&boxed)}))
}

/// 포인터 자리의 판정 — 인자 `pos`(캔버스 안 화면 좌표)·`rect`(카드 화면 상자 x,y,w,h)·`scale`·`collapsed`·`mode`·`resize`·`hovered`·`link`
/// → `{resize, cursor}` (원본 `resize_at`·`cursor`)
fn memo_hit(a: &Value) -> R {
    let rect = (pair(a, "pos"), a.get("rect").and_then(Value::as_array).map(|r| r.iter().filter_map(Value::as_f64).collect::<Vec<_>>()).unwrap_or_default());
    let resize = if gb(a, "collapsed") || rect.1.len() < 4 { None } else { C::resize_at(rect.0, (rect.1[0], rect.1[1], rect.1[2], rect.1[3]), a.get("scale").and_then(Value::as_f64).unwrap_or(1.0)) };
    let resize = if gb(a, "shift") { None } else { resize };
    let held = gos(a, "resize");
    let resize = if gos(a, "mode").as_deref() == Some("resize") { held.or(resize.clone()) } else { resize };
    let cursor = C::cursor(gos(a, "mode").as_deref(), gb(a, "hovered"), resize.as_deref(), gb(a, "link"));
    Ok(json!({"resize": resize, "cursor": cursor}))
}

/// 고르기 — 인자 `selected`·`id`·`shift`
fn memo_select(a: &Value) -> Value {
    let cur: BTreeSet<String> = gstrs(a, "selected").into_iter().collect();
    json!(C::select(&cur, gos(a, "id").as_deref(), gb(a, "shift")))
}

/// 영역 고르기 — 인자 `items`(id·x·y·w·h·collapsed)·`start`·`end`(세계 좌표) → 겹친 카드 id 목록(원본 `notes_select.marquee`)
fn memo_marquee(a: &Value) -> Value {
    json!(C::marquee(&objs(a.get("items")), pair(a, "start"), pair(a, "end")))
}

/// 지도 — 인자 `view`·`size`·`items`(id·x·y·w·h·collapsed)·`selected`·`opened`(이번에 ▣ 로 펼침)·`fixed`(끄는 중이면 지도 상자 그대로)·`t`(끄는 중 변환)
/// → `{folded, rect, button, cards:[{id,a,b,sel}], port:[a,b], t}`. 원본 `_map_place`·`map_folded`·`minimap_rect`·`minimap_button_rect`·`notes_draw.minimap`
fn memo_map(a: &Value) -> R {
    let (view, size) = (view_of(a), pair(a, "size"));
    let items = objs(a.get("items"));
    let sel: BTreeSet<String> = gstrs(a, "selected").into_iter().collect();
    let scale = view.zoom;
    let screen = |g: Box4| ((g.0 - view.x) * scale, (g.1 - view.y) * scale, g.2 * scale, g.3 * scale);
    let cards: Vec<Box4> = items.iter().map(|n| screen(C::box_of(n))).collect();
    let (mw, mh) = (C::MINIMAP_SIZE.0.min(size.0 * 0.3), C::MINIMAP_SIZE.1.min(size.1 * 0.3));
    let place: Option<Box4> = [(size.0 - mw - 8.0, size.1 - mh - 8.0), (8.0, size.1 - mh - 8.0), (size.0 - mw - 8.0, 8.0), (8.0, 8.0)]
        .into_iter()
        .find(|(x, y)| !cards.iter().any(|c| *x < c.0 + c.2 && c.0 < x + mw && *y < c.1 + c.3 && c.1 < y + mh))
        .map(|(x, y)| (x, y, mw, mh));
    let folded = view.folded || (place.is_none() && !gb(a, "opened"));
    let rect: Box4 = if let Some(r) = a.get("fixed").and_then(Value::as_array).filter(|r| r.len() == 4) {
        (r[0].as_f64().unwrap_or(0.0), r[1].as_f64().unwrap_or(0.0), r[2].as_f64().unwrap_or(0.0), r[3].as_f64().unwrap_or(0.0))
    } else if folded {
        (size.0 - 32.0, size.1 - 32.0, 24.0, 24.0)
    } else {
        place.unwrap_or((size.0 - mw - 8.0, size.1 - mh - 8.0, mw, mh))
    };
    let button: Box4 = if folded { rect } else { (rect.0 + rect.2 - 20.0, rect.1, 20.0, 20.0) };
    let mut out = json!({"folded": folded, "rect": [rect.0, rect.1, rect.2, rect.3], "button": [button.0, button.1, button.2, button.3]});
    if folded {
        return Ok(out);
    }
    let boxes: Vec<Box4> = items.iter().map(C::box_of).collect();
    let t = match a.get("t").and_then(Value::as_array).filter(|t| t.len() == 5) {
        Some(t) if gb(a, "keep_t") => ((t[0].as_f64().unwrap_or(0.0), t[1].as_f64().unwrap_or(0.0)), t[2].as_f64().unwrap_or(1.0), (t[3].as_f64().unwrap_or(0.0), t[4].as_f64().unwrap_or(0.0))),
        _ => C::minimap(&boxes, &view, size, rect),
    };
    let cards_out: Vec<Value> = items
        .iter()
        .zip(&boxes)
        .map(|(n, g)| {
            let (p, q) = (C::map_point((g.0, g.1), t, false), C::map_point((g.0 + g.2, g.1 + g.3), t, false));
            json!({"id": s_of(n, "id"), "a": [p.0, p.1], "b": [q.0, q.1], "sel": sel.contains(s_of(n, "id"))})
        })
        .collect();
    let (va, vb) = (C::map_point((view.x, view.y), t, false), C::map_point((view.x + size.0 / scale, view.y + size.1 / scale), t, false));
    out["port"] = json!([[va.0.max(rect.0), va.1.max(rect.1)], [vb.0.min(rect.0 + rect.2), vb.1.min(rect.1 + rect.3)]]);
    out["cards"] = Value::Array(cards_out);
    out["t"] = json!([t.0 .0, t.0 .1, t.1, t.2 .0, t.2 .1]);
    Ok(out)
}

/// 보기 위치 계산 — 인자 `op`: `wheel`(pos·delta)·`pan`(shift·delta)·`home`(items·size)·`center`(x·y·size)·`next`(items·match·size)·`minimap`(pos·t·size)·`new_center`(size)·`normalize`
/// → `{view}`(설정에 쓰는 값). 원본 `wheel`·`home`·`center`·`next_match`·`minimap_pan`·`new_geometry`
fn memo_view(env: &mut Env, a: &Value) -> R {
    let _ = env;
    let view = view_of(a);
    let size = pair(a, "size");
    let items = objs(a.get("items"));
    let boxes: Vec<Box4> = items.iter().map(C::box_of).collect();
    let v = match gs(a, "op").as_str() {
        "wheel" => match C::wheel_zoom(&view, pair(a, "pos"), num(a, "delta")) {
            Some(v) => v,
            None => return Ok(json!({"view": C::view_value(&view), "same": true})),
        },
        "pan" => C::wheel_pan(&view, gb(a, "shift"), num(a, "delta")),
        "home" => C::home(&view, &boxes, size),
        "center" => C::center(&view, num(a, "x"), num(a, "y"), size),
        "next" => {
            let ids: Vec<String> = gstrs(a, "ids");
            if ids.is_empty() {
                return Ok(json!({"view": C::view_value(&view), "match": null}));
            }
            let cur = gos(a, "match");
            let at = cur.as_ref().and_then(|c| ids.iter().position(|i| i == c));
            let id = ids[at.map_or(0, |p| (p + 1) % ids.len())].clone();
            let g = items.iter().find(|n| s_of(n, "id") == id).map(C::box_of).unwrap_or((0.0, 0.0, 0.0, 0.0));
            let v = C::center(&view, g.0 + g.2 / 2.0, g.1 + g.3 / 2.0, size);
            return Ok(json!({"view": C::view_value(&v), "match": id}));
        }
        "minimap" => {
            let t = a.get("t").and_then(Value::as_array).filter(|t| t.len() == 5).map(|t| {
                let f = |i: usize| t[i].as_f64().unwrap_or(0.0);
                ((f(0), f(1)), f(2), (f(3), f(4)))
            });
            let Some(t) = t else { return err("지도 변환이 없습니다") };
            let p = C::map_point(pair(a, "pos"), t, true);
            C::center(&view, p.0, p.1, size)
        }
        "new_center" => {
            let (x, y) = C::new_center(&view, size);
            return Ok(json!({"x": x, "y": y}));
        }
        "normalize" => view,
        other => return err(format!("알 수 없는 보기 동작: {other}")),
    };
    Ok(json!({"view": C::view_value(&v)}))
}

// ---- 저장 ----

/// 원본 `Notes._save` — 바뀐 필드만 최신 파일에 얹어 쓴다. 바뀐 게 있으면 맨 앞으로(`z`)
fn save_note(env: &mut Env, item: &Obj, fields: &[String], base: Option<&Obj>) -> Result<Obj, Error> {
    let mut item = item.clone();
    let mut saved: Vec<String> = fields.to_vec();
    if let Some(b) = base {
        if !fields.iter().any(|f| f == "z") && fields.iter().any(|f| item.get(f) != b.get(f)) {
            item.insert("z".into(), json!(z_ns(env)));
            saved.push("z".into());
        }
    }
    let fs: Vec<&str> = saved.iter().map(String::as_str).collect();
    env.notes.save_fields(&item, &fs, env.now)
}

fn missing_msg(e: &Error) -> Option<String> {
    match e {
        Error::Io(io) if io.kind() == std::io::ErrorKind::NotFound => Some("영구 삭제된 메모라 입력을 저장하지 않았습니다".into()),
        _ => None,
    }
}

fn fail(e: Error, what: &str) -> Value {
    json!({"ok": false, "error": missing_msg(&e).unwrap_or_else(|| format!("{what}: {e}"))})
}

/// 원본 `change_many` 한 장 — 값 몇 개를 바꾸고 기록
fn change_one(env: &mut Env, id: &str, values: &Obj, out: &mut Vec<Value>) -> Result<bool, Value> {
    let Some(base) = env.notes.load(id) else { return Ok(false) };
    let mut item = base.clone();
    for (k, v) in values {
        if v == "__front__" {
            item.insert(k.clone(), json!(z_ns(env)));
        } else if k == "label" && !v.as_str().is_some_and(|s| !s.is_empty()) {
            item.remove("label");
        } else if v.is_null() && k == "project" {
            item.remove("project");
        } else {
            item.insert(k.clone(), v.clone());
        }
    }
    let fields: Vec<String> = values.keys().cloned().collect();
    match save_note(env, &item, &fields, Some(&base)) {
        Ok(after) => {
            if changed(Some(&base), &after, &fields) {
                out.push(change(Some(&base), &after, &fields));
            }
            Ok(true)
        }
        Err(e) => Err(fail(e, "메모 저장 실패 — 입력을 유지합니다")),
    }
}

/// 값 바꾸기 묶음 — 인자 `changes`: `{id: {필드: 값}}`(맨 앞으로 = `"z": "__front__"`, 라벨 지움 = `"label": ""`)·`msg`
/// → `{changes:[기록], msg, sig}`
fn memo_change(env: &mut Env, a: &Value) -> R {
    let changes = gobj(a, "changes").unwrap_or_default();
    let mut out = vec![];
    for (id, v) in &changes {
        let values = v.as_object().cloned().unwrap_or_default();
        if let Err(e) = change_one(env, id, &values, &mut out) {
            return Ok(e);
        }
    }
    done(env, gos(a, "msg").unwrap_or_default(), json!({"ok": true, "changes": out}))
}

/// 끌기를 놓았을 때 — 인자는 `memo_geo` 와 같다. 옮긴 자리(`x`,`y`)나 바뀐 크기 필드만 저장(원본 `drag_to` release)
fn memo_commit(env: &mut Env, a: &Value) -> R {
    let (previews, _, _) = geo(a);
    let edge = gs(a, "edge");
    let fields: Vec<&str> = if gs(a, "op") == "resize" {
        let mut f = vec![];
        f.extend(if edge.contains('w') { vec!["x", "w"] } else if edge.contains('e') { vec!["w"] } else { vec![] });
        f.extend(if edge.contains('n') { vec!["y", "h"] } else if edge.contains('s') { vec!["h"] } else { vec![] });
        f
    } else {
        vec!["x", "y"]
    };
    let mut out = vec![];
    for (id, g) in previews.as_object().cloned().unwrap_or_default() {
        let mut values = Obj::new();
        for f in &fields {
            if let Some(v) = g.get(*f) {
                values.insert((*f).into(), v.clone());
            }
        }
        if let Err(e) = change_one(env, &id, &values, &mut out) {
            return Ok(e);
        }
    }
    done(env, "", json!({"ok": true, "changes": out}))
}

/// 새 메모 — 인자 `x`·`y`(세계 좌표, 격자에 맞춤)·또는 `view`+`size`(보이는 가운데)·`body`·`project`(지금 프로젝트)·`note`(노트 카드면 `{path, vault, print}`)
/// → `{id, changes:[만듦], warn?}`. 원본 `Notes.new_note`
fn memo_new(env: &mut Env, a: &Value) -> R {
    let projects = env.notes.load_projects().unwrap_or_default();
    let active = project_active(project_arg(a).as_deref(), &projects).filter(|p| !p.is_empty());
    let (all, _) = env.notes.load_all();
    let taken: Vec<String> = all.iter().map(|n| s_of(n, "id").to_string()).collect();
    let body = gs(a, "body");
    let long = body.chars().count() > BODY_MAX;
    let body: String = body.chars().take(BODY_MAX).collect();
    let Some(mut item) = N::new_note("", &body, env.now, &mut env.rng, &taken, active.as_deref()) else { return err("메모를 만들지 못했습니다") };
    let (x, y) = if a.get("x").is_some() {
        (N::snap(num(a, "x"), None, GRID).unwrap_or(0.0), N::snap(num(a, "y"), None, GRID).unwrap_or(0.0))
    } else {
        C::new_center(&view_of(a), pair(a, "size"))
    };
    let note = a.get("note").and_then(N::note_ref);
    let (w, h) = if note.is_some() { N::NOTE_SIZE } else { N::SIZE };
    for (k, v) in N::geo_obj(N::geometry(&json!({"x": x, "y": y, "w": w, "h": h}).as_object().cloned().unwrap_or_default(), true).unwrap_or([0.0, 0.0, w, h])) {
        item.insert(k, v);
    }
    let msg = if note.is_some() { "노트를 불러왔습니다" } else { "새 메모" };
    if let Some(n) = note {
        item.insert("note".into(), n);
    }
    item.insert("z".into(), json!(z_ns(env)));
    let new = match env.notes.items.create(&Value::Object(item)) {
        Ok(n) => n,
        Err(e) => return Ok(fail(e, "메모 저장 실패 — 입력을 유지합니다")),
    };
    let mut before = new.clone();
    before.insert("deleted".into(), json!(true));
    let mut r = json!({"ok": true, "id": s_of(&new, "id"), "item": note_json(&new), "changes": [change(Some(&before), &new, &["deleted".to_string()])]});
    if long {
        r["warn"] = js(format!("붙여 넣은 글이 길어 앞 {BODY_MAX}자만 넣었습니다"));
    }
    done(env, msg, r)
}

/// 노트 카드가 가리키는 자리 고치기 — 인자 `id`·`note`·`body`(새 링크 줄)·`from`(화면이 알던 경로, 다르면 고치지 않음). 노트가 옮겨졌거나 글 지문이 달라졌을 때 화면이 부른다. 사용자가 한 일이 아니라 되돌리기·맨 앞으로에 넣지 않는다.
fn memo_note_fix(env: &mut Env, a: &Value) -> R {
    let id = gs(a, "id");
    let (Some(mut item), Some(note)) = (env.notes.load(&id), a.get("note").and_then(N::note_ref)) else { return done(env, "", json!({"ok": false, "error": "노트 카드를 찾지 못했습니다"})) };
    if item.get("note").is_none() {
        return done(env, "", json!({"ok": false, "error": "노트 카드가 아닙니다"}));
    }
    // `from` = 화면이 알던 경로. 그새 노트 탭이 옮겨 파일의 경로가 바뀌었으면(`link::notes_moved`) 옛 경로로 덮지 않는다
    if gos(a, "from").is_some_and(|from| item["note"]["path"].as_str() != Some(from.as_str())) {
        return done(env, "", json!({"ok": false, "error": "노트가 그새 옮겨졌습니다"}));
    }
    item.insert("note".into(), note);
    let mut fields = vec!["note"];
    if let Some(b) = gos(a, "body").filter(|b| !b.is_empty()) {
        item.insert("body".into(), js(b));
        fields.push("body");
    }
    match env.notes.save_fields(&item, &fields, env.now) {
        Ok(after) => done(env, "", json!({"ok": true, "item": note_json(&after)})),
        Err(e) => Ok(fail(e, "노트 카드를 고치지 못했습니다")),
    }
}

/// 글 여러 개를 카드 줄로 푼다 — 인자 `texts`: `{id: 글}` → `{id: blocks}`(노트 카드 미리보기. 메모와 같은 마크다운 풀이를 쓴다)
fn memo_blocks(a: &Value) -> Value {
    Value::Object(gobj(a, "texts").unwrap_or_default().iter().map(|(k, v)| (k.clone(), blocks_json(v.as_str().unwrap_or(""), false))).collect())
}

/// 글 저장 — 인자 `id`·`body`(되돌리기 "전"은 파일의 지금 글 — 원본은 앞 저장 때의 판 `Notes.base`)
/// → `{ok, body(자른 글), limited?, changes, item}`. 원본 `edit_body`(글자 수 제한)·`flush`
fn memo_body(env: &mut Env, a: &Value) -> R {
    let id = gs(a, "id");
    let Some(base) = env.notes.load(&id) else { return Ok(json!({"ok": false, "error": "영구 삭제된 메모라 입력을 저장하지 않았습니다"})) };
    if is_true(&base, "deleted") {
        return Ok(json!({"ok": false, "error": "지운 메모라 입력을 저장하지 않았습니다. [되살리기] 후 다시 적으세요."}));
    }
    let value = gs(a, "body");
    let keep = BODY_MAX.max(s_of(&base, "body").chars().count());
    let limited: String = value.chars().take(keep).collect();
    let mut r = json!({"ok": true, "body": limited});
    if limited != value {
        r["limited"] = js(format!("메모 내용은 {}자까지 적을 수 있습니다", limited.chars().count()));
    }
    if limited == s_of(&base, "body") {
        r["changes"] = json!([]);
        r["item"] = env.notes.load(&id).map(|n| note_json(&n)).unwrap_or(Value::Null);
        return done(env, "", r);
    }
    let mut item = base.clone();
    item.insert("body".into(), js(limited));
    match save_note(env, &item, &["body".to_string()], Some(&base)) {
        Ok(after) => {
            r["changes"] = if changed(Some(&base), &after, &["body".to_string()]) { json!([change(Some(&base), &after, &["body".to_string()])]) } else { json!([]) };
            r["item"] = note_json(&after);
            done(env, "", r)
        }
        Err(e) => Ok(fail(e, "메모 저장 실패 — 입력을 유지합니다")),
    }
}

/// 체크 줄 누르기 — 인자 `id`·`line`·`body`(그릴 때의 글). 그 사이 글이 바뀐 줄이면 건너뜀(원본 `toggle_check`)
fn memo_toggle_check(env: &mut Env, a: &Value) -> R {
    let (id, line) = (gs(a, "id"), gi(a, "line").unwrap_or(-1));
    let expected: Vec<String> = gs(a, "body").split('\n').map(str::to_string).collect();
    mutate(env, &id, |cur| {
        let lines: Vec<&str> = s_of(cur, "body").split('\n').collect();
        let l = usize::try_from(line).ok()?;
        if is_true(cur, "deleted") || l >= lines.len() || l >= expected.len() || lines[l] != expected[l] {
            return None;
        }
        Some(json!({"body": markdown::toggle_check(s_of(cur, "body"), l)}).as_object().cloned().unwrap_or_default())
    })
}

/// 원본 `Notes.mutate` — 잠금 안 최신 카드에서 계산한 필드만 쓴다
fn mutate(env: &mut Env, id: &str, update: impl FnOnce(&Obj) -> Option<Obj>) -> R {
    let Some(base) = env.notes.load(id) else { return done(env, "", json!({"ok": true, "changes": []})) };
    let Some(values) = update(&base) else { return done(env, "", json!({"ok": true, "changes": []})) };
    let mut item = base.clone();
    for (k, v) in &values {
        item.insert(k.clone(), v.clone());
    }
    let fields: Vec<String> = values.keys().cloned().collect();
    match save_note(env, &item, &fields, Some(&base)) {
        Ok(after) => {
            let ch = if changed(Some(&base), &after, &fields) { vec![change(Some(&base), &after, &fields)] } else { vec![] };
            done(env, "", json!({"ok": true, "changes": ch, "item": note_json(&after)}))
        }
        Err(e) => Ok(fail(e, "메모를 바꾸지 못했습니다")),
    }
}

/// 접기/펼치기 — 인자 `ids`. 하나라도 펼쳐져 있으면 모두 접고, 모두 접혀 있으면 모두 편다
fn memo_collapse(env: &mut Env, a: &Value) -> R {
    let ids = gstrs(a, "ids");
    let collapse = ids.iter().filter_map(|i| env.notes.load(i)).any(|n| !is_true(&n, "collapsed"));
    let mut all = vec![];
    for id in &ids {
        let r = mutate(env, id, |_| Some(json!({"collapsed": collapse}).as_object().cloned().unwrap_or_default()))?;
        if let Some(c) = r.get("changes").and_then(Value::as_array) {
            all.extend(c.iter().cloned());
        }
    }
    done(env, "", json!({"ok": true, "changes": all}))
}

fn link_one(env: &mut Env, source: &str, target: &str, remove: bool) -> R {
    if source == target || env.notes.load(target).is_none() {
        return done(env, "", json!({"ok": true, "changes": []}));
    }
    let dest = env.notes.load(target);
    mutate(env, source, |cur| {
        if is_true(cur, "deleted") || dest.as_ref().is_none_or(|d| is_true(d, "deleted")) {
            return None;
        }
        let mut links: BTreeSet<String> = cur.get("links").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
        if remove {
            links.remove(target);
        } else {
            links.insert(target.to_string());
        }
        let new: Vec<Value> = links.iter().map(|l| js(l.clone())).collect();
        (Value::Array(new.clone()) != cur.get("links").cloned().unwrap_or(json!([]))).then(|| json!({"links": new}).as_object().cloned().unwrap_or_default())
    })
}

/// 연결 더하기·지우기 — 인자 `source`·`target`·`remove`·`both`(지울 때 양쪽)
fn memo_link(env: &mut Env, a: &Value) -> R {
    let (s, t, rm) = (gs(a, "source"), gs(a, "target"), gb(a, "remove"));
    let mut all = vec![];
    for (x, y) in if gb(a, "both") { vec![(s.clone(), t.clone()), (t, s)] } else { vec![(s, t)] } {
        let r = link_one(env, &x, &y, rm)?;
        all.extend(r["changes"].as_array().cloned().unwrap_or_default());
    }
    done(env, if rm { "연결 지움" } else { "연결함" }, json!({"ok": true, "changes": all}))
}

/// 복제·붙여넣기 — 인자 `items`(복사해 둔 메모들: body·schema·w·h·label·collapsed·x·y·id·links)·`x`·`y`(붙일 자리의 왼쪽 위)·`project`
/// → `{ids(만든 것), changes}`. 원본 `Notes.duplicate`
fn memo_duplicate(env: &mut Env, a: &Value) -> R {
    let items = objs(a.get("items"));
    if items.is_empty() {
        return done(env, "", json!({"ok": true, "ids": [], "changes": []}));
    }
    let f = |n: &Obj, k: &str| n.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let left = items.iter().map(|n| f(n, "x")).fold(f64::INFINITY, f64::min);
    let top = items.iter().map(|n| f(n, "y")).fold(f64::INFINITY, f64::min);
    let (px, py) = (num(a, "x"), num(a, "y"));
    let mut made: Vec<(String, String)> = vec![];
    let mut changes = vec![];
    for n in &items {
        let mut args = json!({"body": s_of(n, "body"), "x": px + f(n, "x") - left, "y": py + f(n, "y") - top, "project": a.get("project")});
        let r = memo_new(env, &args.take())?;
        if r.get("ok") != Some(&json!(true)) {
            return Ok(r);
        }
        let id = gs(&r, "id");
        changes.extend(r["changes"].as_array().cloned().unwrap_or_default());
        // 크기·라벨·접힘·schema 는 만든 뒤 얹는다(원본은 처음 값으로 넣음 — 저장 결과는 같다)
        let mut values = Obj::new();
        for k in ["schema", "w", "h", "label", "collapsed", "note"] {
            if let Some(v) = n.get(k) {
                values.insert(k.into(), v.clone());
            }
        }
        if let Some(mut cur) = env.notes.load(&id) {
            for (k, v) in &values {
                cur.insert(k.clone(), v.clone());
            }
            let fs: Vec<&str> = values.keys().map(String::as_str).collect();
            if !fs.is_empty() {
                let after = env.notes.save_fields(&cur, &fs, env.now)?;
                // 만든 기록의 after 를 최신으로 바꾼다
                if let Some(c) = changes.last_mut() {
                    c["after"] = Value::Object(after);
                }
            }
        }
        made.push((s_of(n, "id").to_string(), id));
    }
    for n in &items {
        let Some((_, new)) = made.iter().find(|(o, _)| o == s_of(n, "id")) else { continue };
        for target in n.get("links").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if let Some((_, nt)) = made.iter().find(|(o, _)| o == target) {
                let r = link_one(env, new, nt, false)?;
                changes.extend(r["changes"].as_array().cloned().unwrap_or_default());
            }
        }
    }
    done(env, "", json!({"ok": true, "ids": made.iter().map(|(_, n)| n.clone()).collect::<Vec<_>>(), "changes": changes}))
}

/// 영구 삭제 — 인자 `ids`·`expected`(확인창을 열 때의 `{id: {deleted, project}}`). 되돌릴 수 없다
fn memo_purge(env: &mut Env, a: &Value) -> R {
    let ids = gstrs(a, "ids");
    let expected = gobj(a, "expected").unwrap_or_default();
    let (mut count, mut skipped) = (0, 0);
    let mut stop: Option<String> = None;
    for id in &ids {
        match env.notes.purge(id, expected.get(id).and_then(Value::as_object), env.now) {
            Ok(true) => count += 1,
            Ok(false) => skipped += 1,
            Err(e) => {
                stop = Some(e.to_string());
                break;
            }
        }
    }
    let msg = match stop {
        Some(e) => format!("{count}개 영구 삭제, {skipped}개 건너뜀 후 중단: {e}"),
        None => format!("{count}개 영구 삭제했습니다. 되돌릴 수 없습니다 ({skipped}개 건너뜀)"),
    };
    done(env, msg, json!({"ok": true, "count": count, "skipped": skipped}))
}

/// 되돌리기·다시 하기 — 인자 `puts`: `[{want, expect, fields}]`·`verb`. 다른 곳에서 바뀐 메모는 건너뛴다
fn memo_put(env: &mut Env, a: &Value) -> R {
    let mut last = true;
    for p in objs(a.get("puts")) {
        let (Some(want), expect) = (p.get("want").and_then(Value::as_object).map(z_in), p.get("expect").and_then(Value::as_object).map(z_in)) else { continue };
        let fields = gstrs(&Value::Object(p.clone()), "fields");
        let fs: Vec<&str> = fields.iter().map(String::as_str).collect();
        let z = z_ns(env);
        match env.notes.put_fields(&want, expect.as_ref(), &fs, env.now, z) {
            Ok(ok) => last = ok,
            Err(e) => return done(env, format!("메모를 되돌리지 못했습니다: {e}"), json!({"ok": false})),
        }
    }
    done(env, if last { "메모를 되돌렸습니다" } else { "다른 곳에서 바뀐 메모라 건너뜀" }, json!({"ok": true}))
}

/// 프로젝트 만들기·이름 바꾸기·지우기 — 인자 `name`·`iid`·`delete` → `{id}` (원본 `change_project`)
fn memo_project_change(env: &mut Env, a: &Value) -> R {
    let (name, iid) = (gos(a, "name"), gos(a, "iid"));
    match env.notes.change_project(name.as_deref(), iid.as_deref(), gb(a, "delete"), &mut env.rng) {
        Ok(id) => done(env, "", json!({"ok": true, "id": id})),
        Err(e) => Ok(json!({"ok": false, "error": format!("프로젝트를 바꾸지 못했습니다: {e}")})),
    }
}

/// 프로젝트 이름 검사 — 인자 `name`·`iid` → `{error}`. 지우기 확인 글에 쓸 메모 수(`count`)도 준다
fn memo_project_check(env: &mut Env, a: &Value) -> R {
    let projects = env.notes.load_projects().unwrap_or_default();
    let iid = gos(a, "iid");
    let (all, _) = env.notes.load_all();
    let count = iid.as_ref().map_or(0, |i| all.iter().filter(|n| n.get("project").and_then(Value::as_str) == Some(i)).count());
    let name = gs(a, "name");
    Ok(json!({"error": N::project_name_error(&name, &projects, iid.as_deref()), "count": count,
        "name": iid.as_ref().and_then(|i| projects.iter().find(|p| s_of(p, "id") == i)).map(|p| s_of(p, "name")),
        "truthy": truthy(&json!(count))}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z_is_strictly_increasing_even_with_a_fixed_clock() {
        let env = Env::at(chrono::NaiveDate::from_ymd_opt(2026, 11, 22).unwrap().and_hms_opt(9, 0, 0).unwrap());
        let (a, b, c) = (z_ns(&env), z_ns(&env), z_ns(&env));
        assert!(a < b && b < c);
    }

    #[test]
    fn blocks_trim_blank_edges_and_fold_keeps_first_block_only() {
        let b = blocks_json("\n\n# 제목\n본문\n\n", false);
        assert_eq!(b.as_array().map(Vec::len), Some(2)); // 제목·본문(앞뒤 빈 줄은 뺌)
        let f = blocks_json("# 제목\n본문", true);
        assert_eq!(f.as_array().map(Vec::len), Some(1));
        assert_eq!(blocks_json("\n\n", false), json!([]));
        assert_eq!(blocks_json("\n본문", true), json!([])); // 접힌 카드는 첫 줄이 비면 비어 보인다(원본 그대로)
    }

    #[test]
    fn project_arg_semantics() {
        let ps = vec![json!({"id": "p1", "name": "하나"}).as_object().cloned().unwrap()];
        assert_eq!(project_active(None, &ps), None);
        assert_eq!(project_active(Some("p1"), &ps), Some("p1".to_string()));
        assert_eq!(project_active(Some("zz"), &ps), Some(String::new())); // 없는 프로젝트 = 미분류
        let n = json!({"id": "a", "project": "p1"}).as_object().cloned().unwrap();
        assert!(in_project(&n, &Some("p1".into()), &ps));
        assert!(!in_project(&n, &Some(String::new()), &ps));
        assert!(in_project(&n, &None, &ps));
    }
}
