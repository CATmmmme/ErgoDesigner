//! 보는 명령 — 칸반·달력·그날 목록·날짜 없음·휴지통·보드 설정·업무 보고서·날짜 고르기·달력 배치.
//! 모두 그때그때 파일을 읽어 그릴 모양을 만든다(원본 `_draw_*`·`_cal_draw`·`_cal_list`·`Undated.draw`·`fill_report` 의 계산 부분).
//! 색은 이름만 준다(`BTN_H`·`FG_MUTE`…) — 화면이 theme.css 변수로 바꾼다.

use chrono::{Datelike, NaiveDate};
use serde_json::{json, Value};

use super::{gb, gdate, gi, gos, gs, gstrs, gym, iso, js, Env, TagFilter, R};
use crate::labeltags;
use crate::tools::todo::bars::{day_counts, layout_week_bars};
use crate::tools::todo::board::*;
use crate::tools::todo::checks::*;
use crate::tools::todo::dates::*;
use crate::tools::todo::layout;
use crate::tools::todo::repeat::{repeat_previews, task_label};
use crate::tools::todo::schedule as S;
use crate::tools::todo::task::*;
use crate::tools::todo::uicalc::*;
use crate::tools::todo::{s_of, Obj};

pub fn call(env: &mut Env, name: &str, a: &Value) -> Option<R> {
    Some(match name {
        "kanban" => kanban(env, a),
        "calendar" => calendar(env, a),
        "day_list" => day_list(env, a),
        "day_order" => day_order(env, a),
        "undated" => undated(env, a),
        "trash" => trash(env),
        "board_view" => board_view(env),
        "report" => report(env, a),
        "month_grid" => month_grid_cmd(env, a),
        "view_step" => view_step_cmd(env, a),
        "help" => Ok(json!({"text": help_text(&gs(a, "page"))})),
        "layout_normalize" => Ok(layout::normalize(a.get("value"), a.get("legacy").and_then(Value::as_f64), a.get("day_ratio").and_then(Value::as_f64).unwrap_or(0.75))),
        "layout_dock" => Ok(layout::dock(a.get("tree").unwrap_or(&Value::Null), &gs(a, "source"), &gs(a, "target"), &gs(a, "edge"))),
        "layout_rects" => layout_rects(a),
        "layout_target" => Ok(layout::drop_target(a.get("rects").unwrap_or(&Value::Null), &gs(a, "source"), (f(a, "x"), f(a, "y")))),
        "layout_drag" => layout_drag(a),
        _ => return None,
    })
}

fn f(a: &Value, k: &str) -> f64 {
    a.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}

/// 사용 설명 — 원본 `PAGE_HINT`·`HELP_COMMON`(페이지별 [?] 도움말)
pub fn help_text(page: &str) -> String {
    let cal_extra = "\n일정·회의는 연한 색·빗금 막대(할 일 막대를 먼저 두고 빈 줄에) · 빈 날짜를 끌면 그 기간으로 새 일정 · 일정 막대를 끌면 기간 이동 · 더블클릭 = 편집(회의는 회의 페이지)\
        · Ctrl 을 누른 채 빈 날짜를 끌면 그 기간(시작~마감)으로 새 할 일\n[월][주] = 보기 바꾸기(주 = 한 주를 크게)";
    let page_hint = match page {
        "calendar" => format!("날짜를 누르면 오른쪽에 그날 할 일 · 막대를 끌면 날짜 이동 · 더블클릭 편집(빈 날짜는 새 할 일){cal_extra}"),
        "trash" => "삭제는 파일을 지우지 않고 표시만 합니다 — 되살릴 수 있고 영구 삭제는 없습니다.".into(),
        "board" => "칸은 왼쪽부터 순서대로 · 완료칸은 정확히 하나 · 할 일이 남은 칸은 지울 수 없습니다.".into(),
        "schedule" => "일정은 참고용입니다(팀원 휴가·출장·교육 등) — 칸반·완료 체크·알람·보고서에는 들어가지 않습니다.\n일정 더하기는 달력 빈 날짜 끌기·[새 일정]·일정 페이지. 필터로 사람·종류·기간·글자를 좁힙니다.".into(),
        "meeting" => "회의 한 건 = 날짜·회의명·참석자·주요사항 줄. 줄마다 종류(결정·할 일·참고).\n[할 일로 보내기] 는 그 줄로 새 할 일을 만듭니다(같은 줄을 다시 보내도 겹치지 않음).".into(),
        "memo" => "두 번 클릭 새 메모·편집 · Shift+카드 클릭 선택 더하기/빼기 · Shift+빈 곳 끌기 선택 · Ctrl+C/V 복사·붙여넣기 · 우클릭 연결하기 · 테두리·모서리 크기 · 빈 곳 끌기 이동 · 휠 확대·축소 · Ctrl+휠 위아래 이동 · Shift+휠 좌우 이동".into(),
        _ => "카드를 끌어 칸·순서를 바꿉니다 · 더블클릭 편집 · 우클릭 메뉴(칸 이동·위로/아래로·마감·삭제)".into(),
    };
    format!("{page_hint}\n휠 클릭(카드·막대·목록 줄): 색상 라벨 · 메뉴 띄우기: Ctrl+H\n시계 우클릭: 크기·위치·색, [시계 메뉴 보이기]로 단추 줄 표시")
}

fn label_info(t: &Obj, scope: &str) -> (Value, Value) {
    match task_label(t) {
        Some(l) => {
            let tags = labeltags::load();
            (js(l.clone()), js(labeltags::display(&l, Some(scope), &tags)))
        }
        None => (Value::Null, Value::Null),
    }
}

// ════════════════════════════════════════════════════════════════════════
//  칸반
// ════════════════════════════════════════════════════════════════════════
fn card(t: &Obj, done_col: bool, today: NaiveDate) -> Value {
    let note = note_view_text(t.get("note").and_then(Value::as_str).unwrap_or("").trim());
    let note_tip: String = note.chars().take(400).collect();
    let (lab, lab_name) = label_info(t, "todo");
    let pri = s_of(t, "priority");
    let pending = is_pending(t);
    json!({
        "id": s_of(t, "id"), "title": s_of(t, "title"), "rep": marker_text(t), "label": lab, "label_name": lab_name,
        "note_tip": note_tip, "note_more": note.chars().count() > 400,
        "span": fmt_span(t), "status": date_status(t, today, done_col),
        "priority": pri, "pri_label": PRIORITY_LABEL.iter().find(|(k, _)| *k == pri).map(|(_, v)| *v),
        "high": pri == "high" && !done_col, "pending": pending, "pending_tip": if pending { super::tasks::pending_tip(t) } else { String::new() },
        "done": done_col, "link": S::task_link(t).is_some(),
    })
}

/// 칸반 — 칸마다 보이는 카드·전체 수·숨긴 수. 인자 `show_hidden_done`·`filter`(태그 — 카드·건수 모두 거른 것만)
fn kanban(env: &mut Env, a: &Value) -> R {
    let board = env.board();
    let all = TagFilter::of(a).tasks(env.tasks(&board), &board, env.today);
    let show = gb(a, "show_hidden_done");
    let done_id = done_column_id(&board);
    let mut cols = vec![];
    for c in columns(&board) {
        let cid = s_of(c, "id").to_string();
        let col_all = column_tasks(&all, &board, &cid);
        let vis = visible_column(&all, &board, &cid, show, env.today);
        let done_col = done_id.as_deref() == Some(cid.as_str());
        let hidden = if !done_col {
            0
        } else if show {
            col_all.iter().filter(|t| done_hidden(t, env.today, DONE_HIDE_DAYS)).count()
        } else {
            col_all.len() - vis.len()
        };
        cols.push(json!({"id": cid, "name": s_of(c, "name"), "count": col_all.len(), "done": done_col,
            "cards": vis.iter().map(|t| card(t, done_col, env.today)).collect::<Vec<_>>(), "hidden": hidden}));
    }
    Ok(json!({"columns": cols, "done_days": DONE_HIDE_DAYS, "order": columns(&board).iter().flat_map(|c| visible_column(&all, &board, s_of(c, "id"), show, env.today).into_iter().map(|t| s_of(&t, "id").to_string())).collect::<Vec<_>>()}))
}

// ════════════════════════════════════════════════════════════════════════
//  달력
// ════════════════════════════════════════════════════════════════════════
fn day_color_name(d: NaiveDate, month_view: bool, month: u32) -> &'static str {
    // 원본 `_cal_draw.day_color` — 다른 달 흐리게(월 보기만), 일요일 BAD, 토요일 SAT
    if month_view && d.month() != month {
        "FG_MUTE"
    } else if weekday(d) == 6 {
        "BAD"
    } else if weekday(d) == 5 {
        "SAT"
    } else {
        "FG"
    }
}

fn plan_state(env: &Env) -> (Vec<Obj>, Vec<Obj>, Vec<Obj>) {
    (env.sched.load_all().0, env.meet.load_all().0, env.sched.load_kinds())
}

fn bar_json(b: &crate::tools::todo::bars::Bar, segs: &[(usize, usize)], t: &Obj, board: &Obj, today: NaiveDate, selected: Option<&str>, plan_sel: Option<(&str, &str)>) -> Value {
    let cal = t.get("cal").cloned();
    let segs_v: Vec<Value> = segs
        .iter()
        .map(|(a, e)| json!({"a": a, "e": e, "lo": if *a == b.col0 { b.cont_left } else { true }, "ro": if *e == b.col1 { b.cont_right } else { true }}))
        .collect();
    let (lab, _) = label_info(t, "todo");
    if let Some(cal) = cal {
        let sel = plan_sel.is_some_and(|(k, i)| cal[0] == k && cal[1] == i);
        return json!({"id": s_of(t, "id"), "kind": "plan", "cal": cal, "title": s_of(t, "title"), "color": t.get("color"), "label": t.get("label"), "segs": segs_v, "lane": b.lane, "sel": sel});
    }
    let preview = t.get("preview").is_some_and(crate::tools::todo::truthy);
    let (fill, fg, edge) = if preview { ("BTN", "FG_MUTE", "LINE") } else { bar_colors(t, board, today, selected) };
    json!({"id": s_of(t, "id"), "kind": "task", "title": s_of(t, "title"), "rep": marker_text(t), "label": lab, "high": s_of(t, "priority") == "high",
        "preview": preview, "fill": fill, "fg": fg, "edge": edge, "segs": segs_v, "lane": b.lane})
}

/// 달력 그림 — 인자: `view`(month|week)·`month`([년,월])·`sel`(고른 날)·`hide_done`·`lanes`(칸 높이로 잰 막대 줄 수 — 0 이면 "N건" 만)·`selected`·`plan_sel`([kind,id])·`filter`(태그)
fn calendar(env: &mut Env, a: &Value) -> R {
    let board = env.board();
    let all = env.tasks(&board);
    let ws = board.get("week_start").and_then(Value::as_str).unwrap_or("mon").to_string();
    let view = if gs(a, "view") == "week" { "week" } else { "month" };
    let month = gym(a, "month", env.today);
    let sel = gdate(a, "sel");
    let hide_done = gb(a, "hide_done");
    let lanes = gi(a, "lanes").unwrap_or(0).max(0) as usize;
    let selected = gos(a, "selected");
    let plan_sel = a.get("plan_sel").and_then(Value::as_array).and_then(|v| Some((v.first()?.as_str()?.to_string(), v.get(1)?.as_str()?.to_string())));
    let weeks = view_weeks(view, month, sel, &ws);
    let (first, last) = (weeks[0][0], weeks[weeks.len() - 1][6]);
    let mut vis = cal_tasks(&all, &board, hide_done);
    vis.extend(repeat_previews(&all, &board, first, last, crate::tools::todo::repeat::PREVIEW_MAX));
    let filter = TagFilter::of(a);
    let vis = filter.tasks(vis, &board, env.today);
    let (schedules, meetings, kinds) = plan_state(env);
    let (schedules, meetings) = (filter.apply(schedules), filter.apply(meetings));
    let plan_items = if filter.late { vec![] } else { S::cal_items(&schedules, &meetings, &kinds, Some(first), Some(last)) };
    let mut by_id: std::collections::HashMap<String, Obj> = std::collections::HashMap::new();
    for t in vis.iter().chain(plan_items.iter()) {
        by_id.insert(s_of(t, "id").to_string(), t.clone());
    }
    let tiny = lanes < 1;
    let mut rows = vec![];
    for week in &weeks {
        let mut bars = layout_week_bars(&vis, week);
        bars.extend(place_after(&bars, &layout_week_bars(&plan_items, week)));
        let counts = day_counts(&bars);
        let mut out_bars = vec![];
        let (mut over, mut drawn) = ([false; 7], [0usize; 7]);
        if !tiny {
            let (segs_all, ov, dr) = week_segments(&bars, lanes);
            over = ov;
            drawn = dr;
            for (n, segs) in &segs_all {
                let b = &bars[*n];
                if let Some(t) = by_id.get(&b.task_id) {
                    out_bars.push(bar_json(b, segs, t, &board, env.today, selected.as_deref(), plan_sel.as_ref().map(|(k, i)| (k.as_str(), i.as_str()))));
                }
            }
        }
        let days: Vec<Value> = week
            .iter()
            .enumerate()
            .map(|(i, d)| {
                json!({"date": iso(*d), "num": if d.day() == 1 { format!("{}/{}", d.month(), d.day()) } else { d.day().to_string() },
                    "color": day_color_name(*d, view == "month", month.1), "other": view == "month" && d.month() != month.1,
                    "today": *d == env.today, "sel": Some(*d) == sel, "count": counts[i], "more": if tiny { 0 } else { counts[i].saturating_sub(drawn[i]) }, "over": over[i]})
            })
            .collect();
        rows.push(json!({"days": days, "bars": out_bars}));
    }
    let names: Vec<Value> = weekday_names(&ws).iter().enumerate().map(|(i, n)| json!({"name": n, "color": match weekday(weeks[0][i]) { 6 => "BAD", 5 => "SAT", _ => "FG_MUTE" }})).collect();
    Ok(json!({"view": view, "title": view_title(view, month, sel, &ws), "month": [month.0, month.1], "sel": sel.map(iso), "weeks": rows, "head": names, "tiny": tiny, "lanes": lanes,
        "week_start": ws, "today": iso(env.today), "first": iso(first), "last": iso(last)}))
}

/// ◀▶ 한 번 — 새 `month`·`sel`(원본 `_V.view_step`)
fn view_step_cmd(env: &mut Env, a: &Value) -> R {
    let view = gs(a, "view");
    let (m, s) = view_step(&view, gym(a, "month", env.today), gdate(a, "sel"), gi(a, "n").unwrap_or(0));
    Ok(json!({"month": [m.0, m.1], "sel": s.map(iso)}))
}

/// 날짜 목록 + 그날 일정·회의 — 인자 `date`·`view`·`hide_done`·`orders`(설정 `calendar_day_order`)·`filter`(태그).
/// 지난 것만 보는 중(`filter.late`)이면 고른 날과 상관없이 지난 것 전부를 오래된 것부터 — 다른 달 것도 보고 나서 [모두 완료] 를 누르게
fn day_list(env: &mut Env, a: &Value) -> R {
    let board = env.board();
    let all = env.tasks(&board);
    let Some(d) = gdate(a, "date") else { return Ok(json!({"date": null, "rows": [], "plan": [], "label": "", "sub": ""})) };
    let orders = norm_day_orders(a.get("orders"));
    let manual: Vec<String> = orders.get(&iso(d)).and_then(Value::as_array).map(|v| v.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
    let filter = TagFilter::of(a);
    let items = if filter.late {
        let mut late = filter.tasks(cal_tasks(&all, &board, false), &board, env.today);
        late.sort_by_key(|t| (date_of(t, "due"), priority_rank(t.get("priority").and_then(Value::as_str))));
        late
    } else {
        filter.apply(day_tasks(&all, &board, d, gb(a, "hide_done"), &manual))
    };
    let mut rows = vec![];
    for t in &items {
        let du = date_of(t, "due");
        let status = if is_done(t, &board) {
            "dim"
        } else if du.is_some_and(|x| x < env.today) {
            "over"
        } else if du == Some(env.today) {
            "today"
        } else {
            ""
        };
        let (lab, _) = label_info(t, "todo");
        rows.push(json!({"id": s_of(t, "id"), "title": format!("{}{}{}", if s_of(t, "priority") == "high" { "! " } else { "" }, s_of(t, "title"), { let m = marker_text(t); if m.is_empty() { String::new() } else { format!(" {m}") } }),
            "col": col_label(t, &board), "span": fmt_span(t), "status": status, "label": lab, "done": is_done(t, &board)}));
    }
    if filter.late {
        return Ok(json!({"date": iso(d), "late": true, "label": "날짜 지난 것", "sub": if rows.is_empty() { "날짜 지난 할 일이 없습니다".to_string() } else { format!("{}건 · 오래된 것부터", rows.len()) }, "rows": rows, "plan": []}));
    }
    let (schedules, meetings, kinds) = plan_state(env);
    let (schedules, meetings) = (filter.apply(schedules), filter.apply(meetings));
    let mut plan = vec![];
    for s in S::on_day(&schedules, d) {
        let k = S::kind_of(&kinds, s.get("kind").and_then(Value::as_str).unwrap_or(""));
        let text = format!("{} {} ({})", s_of(&k, "name"), S::sched_text(&s, &kinds), S::span_text(&s));
        plan.push(json!({"kind": "schedule", "id": s_of(&s, "id"), "text": text, "color": k["color"], "label": s.get("label")}));
    }
    let mk = S::kind_of(&kinds, S::KIND_MEETING);
    let ds = iso(d);
    let todays: Vec<Obj> = meetings.iter().filter(|m| !crate::tools::todo::is_true(m, "deleted") && s_of(m, "date") == ds).cloned().collect();
    for m in S::sort_meetings(&todays) {
        plan.push(json!({"kind": "meeting", "id": s_of(&m, "id"), "text": format!("회의 {}", S::meeting_title(&m)), "color": mk["color"], "label": m.get("label")}));
    }
    Ok(json!({"date": ds, "label": format!("{}월 {}일 ({})", d.month(), d.day(), WEEKDAY_MON[weekday(d) as usize]),
        "sub": if items.is_empty() { "이 날짜에 할 일이 없습니다".to_string() } else { format!("{}건 · 기간이 이 날짜에 걸친 할 일", items.len()) }, "rows": rows, "plan": plan}))
}

/// 날짜 목록 순서 끌기 — 저장할 순서(`planned`, 안 바뀌면 null). 화면은 `calendar_day_order` 에 그날 것만 얹어 저장한다
fn day_order(env: &mut Env, a: &Value) -> R {
    let board = env.board();
    let all = env.tasks(&board);
    let Some(d) = gdate(a, "date") else { return Ok(json!({"planned": null})) };
    if !all.iter().any(|t| s_of(t, "id") == gs(a, "moved")) {
        return Ok(json!({"planned": null}));
    }
    let orders = norm_day_orders(a.get("orders"));
    let manual: Vec<String> = orders.get(&iso(d)).and_then(Value::as_array).map(|v| v.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
    let full: Vec<String> = day_tasks(&all, &board, d, false, &manual).iter().map(|t| s_of(t, "id").to_string()).collect();
    let visible: Vec<String> = TagFilter::of(a).apply(day_tasks(&all, &board, d, gb(a, "hide_done"), &manual)).iter().map(|t| s_of(t, "id").to_string()).collect();
    let target = gos(a, "target").filter(|t| !t.is_empty());
    let planned = day_order_after_move(&full, &visible, &gs(a, "moved"), target.as_deref());
    Ok(json!({"planned": planned, "msg": format!("{}월 {}일 목록 순서를 저장했습니다", d.month(), d.day())}))
}

/// 날짜 없음 목록
fn undated(env: &mut Env, a: &Value) -> R {
    let board = env.board();
    let all = env.tasks(&board);
    let items = TagFilter::of(a).tasks(undated_tasks(&all, &board, gb(a, "hide_done")), &board, env.today);
    let rows: Vec<Value> = items
        .iter()
        .map(|t| {
            let rep = marker_text(t);
            json!({"id": s_of(t, "id"), "title": format!("{}{}{}", if s_of(t, "priority") == "high" { "! " } else { "" }, s_of(t, "title"), if rep.is_empty() { String::new() } else { format!(" {rep}") }),
                "full": s_of(t, "title"), "label": task_label(t), "done": is_done(t, &board)})
        })
        .collect();
    Ok(json!({"count": rows.len(), "rows": rows}))
}

// ════════════════════════════════════════════════════════════════════════
//  휴지통·보드
// ════════════════════════════════════════════════════════════════════════
fn trash(env: &mut Env) -> R {
    let board = env.board();
    let all = env.tasks(&board);
    let mut dead: Vec<&Obj> = all.iter().filter(|t| crate::tools::todo::is_true(t, "deleted")).collect();
    dead.sort_by(|a, b| s_of(b, "updated").cmp(s_of(a, "updated")));
    let rows: Vec<Value> = dead
        .iter()
        .map(|t| {
            let m = marker_text(t);
            json!({"id": s_of(t, "id"), "title": format!("{}{}", s_of(t, "title"), if m.is_empty() { String::new() } else { format!(" {m}") }), "col": col_label(t, &board),
                "due": s_of(t, "due"), "updated": s_of(t, "updated").replace('T', " "), "label": task_label(t)})
        })
        .collect();
    Ok(json!({"rows": rows}))
}

fn board_view(env: &mut Env) -> R {
    let board = env.board();
    let all = env.tasks(&board);
    let cols: Vec<Value> = columns(&board)
        .iter()
        .enumerate()
        .map(|(i, c)| json!({"id": s_of(c, "id"), "n": i + 1, "name": s_of(c, "name"), "done": c.get("done").is_some_and(crate::tools::todo::truthy), "count": count_live_in_column(&all, &board, s_of(c, "id"))}))
        .collect();
    Ok(json!({"columns": cols, "week_start": board.get("week_start").cloned().unwrap_or(js("mon")),
        "week_options": WEEK_START_LABEL.iter().map(|(k, v)| json!({"key": k, "label": v})).collect::<Vec<_>>(),
        "path": format!("데이터 폴더: {}\n보드 설정은 board.json, 할 일은 tasks/<id>.json 한 파일씩", env.store.data_dir.to_string_lossy())}))
}

// ════════════════════════════════════════════════════════════════════════
//  업무 보고서
// ════════════════════════════════════════════════════════════════════════
/// 그날 완료 목록 — 인자 `day`(날짜 글자)·`step`(±1 날)·`text`(입력 글 — 해석). 못 옮기면 `msg` 만
fn report(env: &mut Env, a: &Value) -> R {
    let board = env.board();
    let all = env.tasks(&board);
    let mut day = gdate(a, "day").unwrap_or(env.today);
    if let Some(step) = gi(a, "step") {
        match add_days(day, step) {
            Some(d) => day = d,
            None => return Ok(json!({"msg": format!("더 {} 날짜는 없습니다 ({})", if step < 0 { "이른" } else { "늦은" }, iso(day))})),
        }
    }
    if let Some(text) = gos(a, "text") {
        let (d, warn) = parse_date(&text, env.today);
        match d {
            Some(d) => day = d,
            None => return Ok(json!({"msg": if warn.is_empty() { "날짜를 적으세요 (예: 2026-10-02 · 10/2 · 오늘)".to_string() } else { warn }})),
        }
    }
    let items = completed_on(&all, &board, day);
    let rows: Vec<Value> = items
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let full = report_item_text(t, Some(i + 1));
            let (head, _) = full.split_once('\n').unwrap_or((full.as_str(), ""));
            let body = report_item_text(t, None);
            let body = body.split_once('\n').map(|(_, b)| b.to_string()).unwrap_or_default();
            json!({"head": head, "body": body, "copy": report_item_text(t, None), "title": s_of(t, "title")})
        })
        .collect();
    Ok(json!({"day": iso(day), "head": format!("{} 완료 {}건", report_day_text(day), items.len()), "rows": rows, "text": report_text(&all, &board, day),
        "empty": "이 날 완료한 할 일이 없습니다(완료칸·완료 시각 기준, 휴지통 제외)."}))
}

// ════════════════════════════════════════════════════════════════════════
//  날짜 고르기·달력 배치
// ════════════════════════════════════════════════════════════════════════
/// 편집 창 안 작은 달력 — 인자 `ym`([년,월])·`step`
fn month_grid_cmd_inner(env: &Env, ym: (i32, u32), step: i64) -> Value {
    let board = env.board();
    let ws = board.get("week_start").and_then(Value::as_str).unwrap_or("mon").to_string();
    let (y, m) = month_step((ym.0, ym.1 as i32), step as i32);
    let weeks: Vec<Value> = month_grid(y, m as u32, &ws).iter().map(|w| json!(w.iter().map(|d| json!({"date": iso(*d), "day": d.day(), "other": d.month() != m as u32})).collect::<Vec<_>>())).collect();
    json!({"ym": [y, m], "title": format!("{y}년 {m}월"), "weeks": weeks, "head": weekday_names(&ws), "today": iso(env.today)})
}

fn month_grid_cmd(env: &mut Env, a: &Value) -> R {
    Ok(month_grid_cmd_inner(env, gym(a, "ym", env.today), gi(a, "step").unwrap_or(0)))
}

/// 인자: `tree`·`collapsed`·`hidden`(없으면 모두 보임)·`w`·`h`·`header`·`gap`
fn layout_rects(a: &Value) -> R {
    let tree = a.get("tree").cloned().unwrap_or(Value::Null);
    let closed = gstrs(a, "collapsed");
    let hidden = gstrs(a, "hidden");
    Ok(layout::rects_value(&tree, &closed, &hidden, f(a, "w"), f(a, "h"), f(a, "header"), f(a, "gap")))
}

/// 경계 막대 끌기 — 새 비율. 인자 `start_a`·`delta`·`avail`
fn layout_drag(a: &Value) -> R {
    let r = layout::drag_ratio(f(a, "start_a"), f(a, "delta"), f(a, "avail"), 80, 80, 0.1, 0.9);
    Ok(json!({"ratio": r}))
}
