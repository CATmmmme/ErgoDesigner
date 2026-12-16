//! 화면 쪽 순수 계산 — 원본 ui/tabs/todo.py 머리의 순수 함수들(`visible_column`·`full_index`·`date_status`·`cal_tasks`·`day_tasks`·
//! `day_order_after_move`·`norm_day_orders`·`week_segments`·`bar_colors`·`marker_text`·`status_summary`·`task_same`), todo_undated.py(`undated_tasks`·`with_due`),
//! todo_calview.py(`norm_view`·`week_of`·`view_weeks`·`view_title`·`view_step`), todo_plan.py(`place_after`).
//! 화면(JS)은 이 결과를 그리기만 한다.

use std::collections::BTreeMap;

use chrono::{Datelike, NaiveDate};
use serde_json::{json, Value};

use super::bars::Bar;
use super::board::{column_name, done_column_id, effective_column, is_done};
use super::dates::{add_days, iso_date, month_grid, month_step, span_of, week_bounds};
use super::repeat::repeat_rule;
use super::task::{column_tasks, done_hidden, priority_rank, DONE_HIDE_DAYS};
use super::{is_true, jstr, s_of, Obj};

pub const WEEKDAY_MON: [&str; 7] = ["월", "화", "수", "목", "금", "토", "일"];
pub const VIEWS: [&str; 2] = ["month", "week"];
pub const VIEW_KEY: &str = "calendar_view";

/// 원본 `weekday_names` — 주 시작 요일 순 이름
pub fn weekday_names(week_start: &str) -> Vec<&'static str> {
    let mut v = WEEKDAY_MON.to_vec();
    if week_start == "sun" {
        v.rotate_right(1);
    }
    v
}

/// 칸의 보이는 카드(완료칸은 완료 14일 지난 것을 숨긴다 — 옛 `_visible_column`)
pub fn visible_column(tasks: &[Obj], board: &Obj, cid: &str, show_hidden_done: bool, today: NaiveDate) -> Vec<Obj> {
    let ts = column_tasks(tasks, board, cid);
    if Some(cid.to_string()) == done_column_id(board) && !show_hidden_done {
        return ts.into_iter().filter(|t| !done_hidden(t, today, DONE_HIDE_DAYS)).collect();
    }
    ts
}

/// 보이는 카드 기준 자리 → 칸 전체(숨긴 완료 카드 포함) 기준 자리 (옛 `_full_index` 그대로)
pub fn full_index(tasks: &[Obj], board: &Obj, cid: &str, vis_rest: &[String], idx: i64, moved: &str) -> usize {
    let full: Vec<String> = column_tasks(tasks, board, cid).iter().map(|t| s_of(t, "id").to_string()).filter(|i| i != moved).collect();
    if vis_rest.is_empty() {
        return full.len();
    }
    if idx <= 0 {
        return full.iter().position(|i| *i == vis_rest[0]).unwrap_or(0);
    }
    let prev = &vis_rest[(idx as usize).min(vis_rest.len()) - 1];
    full.iter().position(|i| i == prev).map(|p| p + 1).unwrap_or(full.len())
}

/// 카드 날짜 글자색: "done"(흐림) · "over"(기한 넘김) · "today" · "normal"
pub fn date_status(task: &Obj, today: NaiveDate, done_col: bool) -> &'static str {
    if done_col {
        return "done";
    }
    let du = super::dates::date_of(task, "due");
    match du {
        Some(d) if d < today => "over",
        Some(d) if d == today => "today",
        _ => "normal",
    }
}

/// 달력에 나올 할 일 — 삭제·날짜 없음 제외, 완료 숨기기면 완료칸 제외
pub fn cal_tasks(tasks: &[Obj], board: &Obj, hide_done: bool) -> Vec<Obj> {
    tasks.iter().filter(|t| !is_true(t, "deleted") && span_of(t).is_some() && !(hide_done && is_done(t, board))).cloned().collect()
}

/// 그 날짜의 할 일. 기본 정렬 위에 날짜별 수동 순서를 얹고 완료 숨김은 마지막에 적용.
pub fn day_tasks(tasks: &[Obj], board: &Obj, d: NaiveDate, hide_done: bool, manual_order: &[String]) -> Vec<Obj> {
    let mut out: Vec<Obj> = cal_tasks(tasks, board, false).into_iter().filter(|t| span_of(t).is_some_and(|(a, b)| a <= d && d <= b)).collect();
    out.sort_by(|a, b| {
        let k = |t: &Obj| (is_done(t, board), priority_rank(t.get("priority").and_then(Value::as_str)), span_of(t).map(|s| s.0), s_of(t, "title").to_string());
        k(a).cmp(&k(b))
    });
    let rank: BTreeMap<&str, usize> = manual_order.iter().enumerate().rev().map(|(i, t)| (t.as_str(), i)).collect();
    if !rank.is_empty() {
        out.sort_by_key(|t| match rank.get(s_of(t, "id")) {
            Some(r) => (0, *r),
            None => (1, 0),
        });
    }
    if hide_done {
        out.retain(|t| !is_done(t, board));
    }
    out
}

/// 보이는 줄만 옮기고 숨긴 완료 줄의 자리는 보존. `target` None 이면 보이는 끝.
pub fn day_order_after_move(full_ids: &[String], visible_ids: &[String], moved: &str, target: Option<&str>) -> Option<Vec<String>> {
    if Some(moved) == target || !visible_ids.iter().any(|v| v == moved) || target.is_some_and(|t| !visible_ids.iter().any(|v| v == t)) {
        return None;
    }
    let mut rest: Vec<String> = visible_ids.iter().filter(|v| *v != moved).cloned().collect();
    let at = target.and_then(|t| rest.iter().position(|v| v == t)).unwrap_or(rest.len());
    rest.insert(at, moved.to_string());
    if rest == visible_ids {
        return None;
    }
    let mut it = rest.into_iter();
    Some(full_ids.iter().map(|tid| if visible_ids.contains(tid) { it.next().unwrap_or_else(|| tid.clone()) } else { tid.clone() }).collect())
}

/// 옛 설정·손상된 설정과 호환되는 날짜별 순서 사본
pub fn norm_day_orders(value: Option<&Value>) -> Obj {
    let mut out = Obj::new();
    let Some(m) = value.and_then(Value::as_object) else { return out };
    for (day, ids) in m {
        if super::dates::strict_date_str(day).is_none() {
            continue;
        }
        let Some(a) = ids.as_array() else { continue };
        let mut seen: Vec<String> = vec![];
        for v in a {
            if let Some(s) = v.as_str().filter(|s| !s.is_empty()) {
                if !seen.iter().any(|x| x == s) {
                    seen.push(s.to_string());
                }
            }
        }
        out.insert(day.clone(), json!(seen));
    }
    out
}

/// 한 주의 막대 → (그릴 조각 `[(막대 번호, [(a, e)…])]`, 넘친 날 ×7, 그린 막대 수 ×7).
/// 옛 `_cal_draw` 규칙: 레인 L-1 보다 위는 통째, 마지막 레인은 넘친 날을 뺀 조각만, 그 밖은 안 그림(넘친 날에는 마지막 레인 자리에 "+N").
pub type Segments = Vec<(usize, Vec<(usize, usize)>)>;

pub fn week_segments(bars: &[Bar], lanes: usize) -> (Segments, [bool; 7], [usize; 7]) {
    let l = lanes;
    let mut over = [false; 7];
    for (i, o) in over.iter_mut().enumerate() {
        *o = bars.iter().any(|b| b.lane >= l && b.col0 <= i && i <= b.col1);
    }
    let mut drawn = [0usize; 7];
    let mut out = vec![];
    for (n, b) in bars.iter().enumerate() {
        let segs: Vec<(usize, usize)> = if b.lane + 1 < l {
            vec![(b.col0, b.col1)]
        } else if b.lane + 1 == l {
            let mut segs: Vec<(usize, usize)> = vec![];
            let mut run: Option<(usize, usize)> = None;
            for (k, &ov) in over.iter().enumerate().take(b.col1 + 1).skip(b.col0) {
                if !ov {
                    run = Some(match run {
                        Some((a, _)) => (a, k),
                        None => (k, k),
                    });
                } else if let Some(r) = run.take() {
                    segs.push(r);
                }
            }
            if let Some(r) = run {
                segs.push(r);
            }
            segs
        } else {
            vec![]
        };
        for (a, e) in &segs {
            for d in drawn.iter_mut().take(e + 1).skip(*a) {
                *d += 1;
            }
        }
        out.push((n, segs));
    }
    (out, over, drawn)
}

/// 달력 막대 (바탕, 글자, 테두리) 이름 — 옛 `_bar_colors` 그대로(이름은 화면 토큰에 대응: `btn-h`·`btn`, `fg`·`mute`·`bad`, `line-hi`·`line`·`warn`·`accent`)
pub fn bar_colors(task: &Obj, board: &Obj, today: NaiveDate, selected: Option<&str>) -> (&'static str, &'static str, &'static str) {
    let du = super::dates::date_of(task, "due");
    let (mut fill, mut fg, mut edge) = ("BTN_H", "FG", "LINE_HI");
    if is_done(task, board) {
        (fill, fg, edge) = ("BTN", "FG_MUTE", "LINE");
    } else if du.is_some_and(|d| d < today) {
        (fg, edge) = ("BAD", "BAD");
    } else if du == Some(today) {
        edge = "WARN";
    }
    if selected == Some(s_of(task, "id")) {
        edge = "ACCENT";
    }
    (fill, fg, edge)
}

/// 표기 끝 반복 표시(↻)
pub fn marker_text(task: &Obj) -> &'static str {
    if repeat_rule(task).is_some() {
        "↻"
    } else {
        ""
    }
}

/// 상태줄 문구 (옛 `_set_status` — 새로고침 시각은 뺐다)
pub fn status_summary(tasks: &[Obj], board: &Obj, warnings: usize, msg: &str) -> String {
    let live: Vec<&Obj> = tasks.iter().filter(|t| !is_true(t, "deleted")).collect();
    let done = live.iter().filter(|t| is_done(t, board)).count();
    let mut parts = vec![format!("할 일 {}건 (완료 {})", live.len(), done), format!("휴지통 {}", tasks.len() - live.len())];
    if warnings > 0 {
        parts.push(format!("경고 {warnings}"));
    }
    parts.join(", ") + &if msg.is_empty() { String::new() } else { format!(". {msg}") }
}

/// 되돌리기 비교에서 빼는 키 — 저장 시각·파일 자리·알람 차지 표식(다른 창이 쓴다)
pub const UNDO_IGNORE: [&str; 4] = ["updated", "_path", "alarm_done", "alarm_snooze_done"];

/// 되돌리기용 할 일 비교 — 없음(None)과 휴지통(deleted)은 같게, `UNDO_IGNORE` 키는 빼고
pub fn task_same(a: Option<&Obj>, b: Option<&Obj>) -> bool {
    let gone = |t: Option<&Obj>| t.is_none_or(|t| is_true(t, "deleted"));
    if gone(a) && gone(b) && (a.is_none() || b.is_none()) {
        return true;
    }
    let (Some(a), Some(b)) = (a, b) else { return false };
    let strip = |t: &Obj| -> Obj { t.iter().filter(|(k, _)| !UNDO_IGNORE.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect() };
    super::fsio::obj_eq(&strip(a), &strip(b))
}

// ---- todo_undated.py ----
/// 달력에 안 나오는 할 일(지우지 않았고 시작·마감이 둘 다 없음). 정렬 [사용자 2026-10-06]: 안 끝난 것 먼저 → 우선순위 높은 것 → 만든 순 → 제목.
pub fn undated_tasks(tasks: &[Obj], board: &Obj, hide_done: bool) -> Vec<Obj> {
    let mut out: Vec<Obj> = tasks.iter().filter(|t| !is_true(t, "deleted") && span_of(t).is_none() && !(hide_done && is_done(t, board))).cloned().collect();
    out.sort_by_cached_key(|t| (is_done(t, board), priority_rank(t.get("priority").and_then(Value::as_str)), super::schedule::py_str(t.get("created")), super::schedule::py_str(t.get("title"))));
    out
}

/// `task` 에 마감 `d` 를 넣은 사본 — 시작이 그보다 늦으면 시작을 지운다(탭 `set_due` 와 같은 규칙)
pub fn with_due(task: &Obj, d: NaiveDate) -> Obj {
    let mut t = task.clone();
    t.insert("due".into(), jstr(iso_date(d)));
    if super::dates::date_of(&t, "start").is_some_and(|s| s > d) {
        t.insert("start".into(), Value::Null);
    }
    t
}

// ---- todo_calview.py ----
/// 설정 값 → 보기 이름. 이상한 값은 "month"
pub fn norm_view(v: Option<&Value>) -> &'static str {
    match v.and_then(Value::as_str) {
        Some("week") => "week",
        _ => "month",
    }
}

/// `d` 가 든 주 7일(보드 주 시작 요일 기준)
pub fn week_of(d: NaiveDate, week_start: &str) -> Vec<NaiveDate> {
    let (s, _) = week_bounds(d, week_start);
    (0..7).filter_map(|i| add_days(s, i)).collect()
}

/// 그릴 주 목록 — 월 = 그 달 격자(5~6주), 주 = `cal_sel` 의 한 주
pub fn view_weeks(view: &str, cal_month: (i32, u32), cal_sel: Option<NaiveDate>, week_start: &str) -> Vec<Vec<NaiveDate>> {
    match (view, cal_sel) {
        ("month", _) | (_, None) => month_grid(cal_month.0, cal_month.1, week_start),
        (_, Some(d)) => vec![week_of(d, week_start)],
    }
}

/// 머리 글자 — 월 "2026년 10월", 주 "2026년 10월 19일 – 10월 25일"
pub fn view_title(view: &str, cal_month: (i32, u32), cal_sel: Option<NaiveDate>, week_start: &str) -> String {
    let Some(d) = cal_sel.filter(|_| view != "month") else { return format!("{}년 {}월", cal_month.0, cal_month.1) };
    let wk = week_of(d, week_start);
    let (s, e) = (wk[0], wk[6]);
    let end = format!("{}{}월 {}일", if e.year() != s.year() { format!("{}년 ", e.year()) } else { String::new() }, e.month(), e.day()); // 해 바뀜 [사용자 2026-10-20]
    format!("{}년 {}월 {}일 – {}", s.year(), s.month(), s.day(), end)
}

/// ◀▶ 한 번 — (새 cal_month, 새 cal_sel). 월 = 달만, 주 = 고른 날 7일(달도 고른 날에 맞춘다)
pub fn view_step(view: &str, cal_month: (i32, u32), cal_sel: Option<NaiveDate>, n: i64) -> ((i32, u32), Option<NaiveDate>) {
    let Some(sel) = cal_sel.filter(|_| view != "month") else {
        let (y, m) = month_step((cal_month.0, cal_month.1 as i32), n as i32);
        return ((y, m as u32), cal_sel);
    };
    let d = add_days(sel, 7 * n).unwrap_or(sel);
    ((d.year(), d.month()), Some(d))
}

// ---- todo_plan.py ----
/// 달력 한 주 — 할 일 막대(줄 정해짐)를 먼저 두고 일정·회의 막대를 그 날짜 칸이 비어 있는 가장 낮은 줄에 놓는다. 줄을 정한 일정 막대들.
pub fn place_after(task_bars: &[Bar], plan_bars: &[Bar]) -> Vec<Bar> {
    let mut used: BTreeMap<usize, std::collections::BTreeSet<usize>> = BTreeMap::new();
    for b in task_bars {
        used.entry(b.lane).or_default().extend(b.col0..=b.col1);
    }
    let mut out = vec![];
    for b in plan_bars {
        let cols: std::collections::BTreeSet<usize> = (b.col0..=b.col1).collect();
        let mut lane = 0;
        while used.get(&lane).is_some_and(|u| u.intersection(&cols).next().is_some()) {
            lane += 1;
        }
        used.entry(lane).or_default().extend(cols);
        out.push(Bar { lane, ..b.clone() });
    }
    out
}

/// 카드·목록 칸 이름 도우미 — 화면이 칸 이름을 바로 쓰게
pub fn col_label(task: &Obj, board: &Obj) -> String {
    column_name(board, &effective_column(task, board))
}
