//! 반복·색상 라벨(0.4.0) — 원본 core/todo.py. 할 일 JSON 선택 키: `repeat`(`{"freq":"daily"|"weekly"|"monthly","every":N,…}`)·`repeat_next`·`label`.
//! 다음 회차 기준 = **원래 마감일**(늦게 완료해도 주기가 밀리지 않는다). 시작일이 있으면 마감과의 간격(일수)을 그대로 두고 함께 민다.
//! 날짜가 하나도 없으면 완료한 날 기준 마감.

use chrono::{Datelike, NaiveDate, NaiveDateTime};
use serde_json::{json, Value};

use super::board::{column_ids, is_done};
use super::dates::{add_days, date_of, iso_date, iso_date_v, last_day, span_of, strict_date, weekday, ymd};
use super::rng::Rng;
use super::task::{is_pending, move_to_column, new_task, NewOpts, PENDING_KEY};
use super::{is_true, jstr, s_of, Obj};
use crate::labeltags;

pub const REPEAT_FREQS: [&str; 3] = ["daily", "weekly", "monthly"];
pub const REPEAT_LABEL: [(&str, &str); 4] = [("", "없음"), ("daily", "매일"), ("weekly", "매주"), ("monthly", "매월")];
pub const REPEAT_EVERY_MAX: i64 = 999;
pub const WEEK_ORDINALS: [i64; 5] = [1, 2, 3, 4, -1];
pub const WEEKDAY_KO: [&str; 7] = ["월", "화", "수", "목", "금", "토", "일"];
pub const PREVIEW_MAX: usize = 200; // 달력 미리보기 회차 상한(한 번 그리기)

pub fn week_ordinal_label(k: i64) -> &'static str {
    match k {
        1 => "첫째",
        2 => "둘째",
        3 => "셋째",
        4 => "넷째",
        _ => "마지막",
    }
}

/// 정리한 반복 규칙. 매월이면 `by` 가 늘 채워진다.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub freq: String,
    pub every: i64,
    /// 매월: "day" | "weekday"
    pub by: String,
    pub day: i64,
    pub week: i64,
    pub weekday: i64,
}

impl Rule {
    pub fn monthly(&self) -> bool {
        self.freq == "monthly"
    }
    /// 저장 모양(원본 dict 와 같은 키)
    pub fn to_value(&self) -> Value {
        let mut m = json!({"freq": self.freq, "every": self.every});
        if self.monthly() {
            m["by"] = jstr(self.by.clone());
            if self.by == "weekday" {
                m["week"] = json!(self.week);
                m["weekday"] = json!(self.weekday);
            } else {
                m["day"] = json!(self.day);
            }
        }
        m
    }
}

fn int_in(v: Option<&Value>, lo: i64, hi: i64) -> Option<i64> {
    let f = match v? {
        Value::Number(n) => n.as_f64().filter(|f| f.is_finite())?,
        _ => return None,
    };
    let i = f as i64;
    (lo..=hi).contains(&i).then_some(i)
}

fn anchor(task: &Obj) -> Option<NaiveDate> {
    date_of(task, "due").or_else(|| date_of(task, "start"))
}

/// 날짜 `d` 가 그 달의 몇째 무슨 요일인가(1~4, 5째 주는 -1=마지막, 요일 0~6)
pub fn weekday_ordinal(d: NaiveDate) -> (i64, i64) {
    let n = (d.day() as i64 - 1) / 7 + 1;
    (if n <= 4 { n } else { -1 }, weekday(d))
}

/// 할 일의 반복 규칙 또는 None(없음·형식이 틀림 — 경고 없이 반복 없음으로 본다)
pub fn repeat_rule(task: &Obj) -> Option<Rule> {
    let r = task.get("repeat")?.as_object()?;
    let freq = r.get("freq")?.as_str().filter(|f| REPEAT_FREQS.contains(f))?.to_string();
    let n = match r.get("every") {
        None => 1.0,
        Some(Value::Number(n)) => n.as_f64().filter(|f| f.is_finite()).unwrap_or(1.0),
        Some(_) => 1.0,
    };
    let every = (n as i64).clamp(1, REPEAT_EVERY_MAX);
    let mut out = Rule { freq: freq.clone(), every, by: "day".into(), day: 1, week: 1, weekday: 0 };
    if freq != "monthly" {
        return Some(out);
    }
    let anc = anchor(task);
    if r.get("by").and_then(Value::as_str) == Some("weekday") {
        let mut wk = r.get("week").and_then(Value::as_i64).filter(|w| WEEK_ORDINALS.contains(w));
        let mut wd = int_in(r.get("weekday"), 0, 6);
        if wk.is_none() || wd.is_none() {
            let Some(a) = anc else {
                return Some(Rule { by: "day".into(), day: 1, ..out });
            };
            let (wk2, wd2) = weekday_ordinal(a);
            wk = wk.or(Some(wk2));
            wd = wd.or(Some(wd2));
        }
        out.by = "weekday".into();
        out.week = wk.unwrap();
        out.weekday = wd.unwrap();
    } else {
        out.by = "day".into();
        out.day = int_in(r.get("day"), 1, 31).unwrap_or_else(|| anc.map(|a| a.day() as i64).unwrap_or(1));
    }
    Some(out)
}

/// 화면 값 → 저장할 `repeat` 값(없음이면 None). 매월은 `by` 에 따라 day 또는 week·weekday 를 채운다(안 준 값은 `anchor` 날짜에서).
pub fn make_repeat(freq: &str, every: i64, by: &str, day: Option<i64>, week: Option<i64>, wd: Option<i64>, anc: Option<NaiveDate>) -> Option<Rule> {
    if !REPEAT_FREQS.contains(&freq) {
        return None;
    }
    let mut out = Rule { freq: freq.into(), every: every.clamp(1, REPEAT_EVERY_MAX), by: "day".into(), day: 1, week: 1, weekday: 0 };
    if freq != "monthly" {
        return Some(out);
    }
    if by == "weekday" {
        let (wk0, wd0) = anc.map(weekday_ordinal).unwrap_or((1, 0));
        out.by = "weekday".into();
        out.week = week.filter(|w| WEEK_ORDINALS.contains(w)).unwrap_or(wk0);
        out.weekday = wd.filter(|w| (0..=6).contains(w)).unwrap_or(wd0);
    } else {
        out.day = day.filter(|d| (1..=31).contains(d)).unwrap_or_else(|| anc.map(|a| a.day() as i64).unwrap_or(1));
    }
    Some(out)
}

/// 색상 라벨 이름 또는 None(없음·모르는 색)
pub fn task_label(task: &Obj) -> Option<String> {
    task.get("label").and_then(Value::as_str).filter(|v| labeltags::is_label(v)).map(str::to_string)
}

/// "매일"·"3일마다"·"매주"·"2주마다"·"매월 15일"·"2개월마다 둘째 월요일"
pub fn repeat_text(rule: Option<&Rule>) -> String {
    let Some(r) = rule else { return String::new() };
    let n = r.every;
    if !r.monthly() {
        if n == 1 {
            return REPEAT_LABEL.iter().find(|(k, _)| *k == r.freq).map(|(_, v)| v.to_string()).unwrap_or_default();
        }
        return if r.freq == "daily" { format!("{n}일마다") } else { format!("{n}주마다") };
    }
    let head = if n == 1 { "매월".to_string() } else { format!("{n}개월마다") };
    if r.by == "weekday" {
        format!("{head} {} {}요일", week_ordinal_label(r.week), WEEKDAY_KO[r.weekday.clamp(0, 6) as usize])
    } else {
        format!("{head} {}일", r.day)
    }
}

fn month_plus(y: i32, m: u32, n: i64) -> (i32, u32) {
    let t = m as i64 - 1 + n;
    (y + t.div_euclid(12) as i32, t.rem_euclid(12) as u32 + 1)
}

/// y년 m월의 `day` 일 — 그 달에 없으면 말일(31일 → 2월 28/29일)
pub fn month_day(y: i32, m: u32, day: i64) -> Option<NaiveDate> {
    ymd(y, m, (day.max(1) as u32).min(last_day(y, m)))
}

/// y년 m월의 `week` 번째(1~4, -1 = 마지막) `wd`(0=월) 날짜
pub fn nth_weekday(y: i32, m: u32, week: i64, wd: i64) -> Option<NaiveDate> {
    if week == -1 {
        let d = ymd(y, m, last_day(y, m))?;
        return add_days(d, -((weekday(d) - wd).rem_euclid(7)));
    }
    let d = ymd(y, m, 1)?;
    add_days(d, (wd - weekday(d)).rem_euclid(7) + 7 * (week - 1))
}

/// `d` 에서 `n` 달 뒤의 `day`(기본 `d.day`) 일 — 그 달에 없는 날은 말일(1/31 → 2/28)
#[cfg(test)]
pub fn add_months(d: NaiveDate, n: i64, day: Option<i64>) -> Option<NaiveDate> {
    let (y, m) = month_plus(d.year(), d.month(), n);
    month_day(y, m, day.unwrap_or(d.day() as i64))
}

/// 기준 날짜 `d` 를 규칙대로 `k` 회차 뒤로(매월은 규칙의 날짜·요일로 맞춘다). 범위를 넘으면 None.
pub fn repeat_shift(d: NaiveDate, rule: &Rule, k: i64) -> Option<NaiveDate> {
    let n = rule.every * k;
    match rule.freq.as_str() {
        "daily" => add_days(d, n),
        "weekly" => add_days(d, 7 * n),
        _ => {
            let (y, m) = month_plus(d.year(), d.month(), n);
            if rule.by == "weekday" {
                nth_weekday(y, m, rule.week, rule.weekday)
            } else {
                month_day(y, m, rule.day)
            }
        }
    }
}

/// 다음(`k` 번째) 회차의 (시작, 마감) — 원래 마감일 기준, 시작일은 마감과의 간격을 그대로. 마감이 없으면 시작일 기준, 둘 다 없으면 완료한 날(`today`) 기준 마감.
pub fn next_dates(task: &Obj, today: NaiveDate, k: i64) -> (Option<NaiveDate>, Option<NaiveDate>) {
    let Some(rule) = repeat_rule(task) else { return (None, None) };
    let (st, du) = (date_of(task, "start"), date_of(task, "due"));
    if let Some(du) = du {
        let nd = repeat_shift(du, &rule, k);
        let ns = match (st, nd) {
            (Some(st), Some(nd)) => add_days(nd, -(du - st).num_days()),
            _ => None,
        };
        return (ns, nd);
    }
    if let Some(st) = st {
        return (repeat_shift(st, &rule, k), None);
    }
    (None, repeat_shift(today, &rule, k))
}

/// 반복 할 일의 다음 회차 새 할 일(저장 안 함) — 없으면 None. 이미 다음 회차가 있으면(`repeat_next` 의 id 가 `tasks` 에 있음 — 휴지통 포함) None.
pub fn next_occurrence(task: &Obj, board: &Obj, tasks: &[Obj], today: NaiveDate, now: NaiveDateTime, rng: &mut dyn Rng) -> Option<Obj> {
    let rule = repeat_rule(task)?;
    if let Some(nxt) = task.get("repeat_next").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        if tasks.iter().any(|t| s_of(t, "id") == nxt) {
            return None;
        }
    }
    let (st, du) = next_dates(task, today, 1);
    let first = column_ids(board).first().cloned().unwrap_or_default();
    let opts = NewOpts {
        column: Some(first),
        start: st.map(iso_date),
        due: du.map(iso_date),
        priority: Some(task.get("priority").and_then(Value::as_str).unwrap_or("normal").to_string()),
        note: task.get("note").filter(|v| super::truthy(v)).and_then(Value::as_str).unwrap_or("").to_string(),
    };
    let mut nt = new_task(s_of(task, "title"), now, board, tasks, &opts, rng);
    nt.insert("repeat".into(), rule.to_value());
    if let Some(lab) = task_label(task) {
        nt.insert("label".into(), jstr(lab));
    }
    // 알람(0.6.0 — core.alarm): 다음 회차도 울린다(정한 날짜는 같은 간격만큼)
    if let Some(al) = task.get("alarm").and_then(Value::as_object).filter(|a| is_true(a, "on")) {
        let mut a = al.clone();
        let (ad, old_ref) = (strict_date(al.get("date")), date_of(task, "start").or_else(|| date_of(task, "due")));
        let new_ref = st.or(du);
        if let (Some(ad), Some(old_ref), Some(new_ref)) = (ad, old_ref, new_ref) {
            if let Some(d) = add_days(ad, (new_ref - old_ref).num_days()) {
                a.insert("date".into(), jstr(iso_date(d)));
            }
        }
        nt.insert("alarm".into(), Value::Object(a));
    }
    Some(nt)
}

/// 저장할 할 일들(`changed`) 중 **이번에 완료칸으로 들어간** 반복 할 일마다 다음 회차를 만든다. 원본에는 `repeat_next` 를 적는다(제자리 수정).
/// 새로 만든 할 일 목록을 돌려준다(저장은 호출한 쪽).
pub fn repeat_on_complete(changed: &mut [Obj], old_by_id: &std::collections::HashMap<String, Obj>, board: &Obj, tasks: &[Obj], today: NaiveDate, now: NaiveDateTime, rng: &mut dyn Rng) -> Vec<Obj> {
    let mut out: Vec<Obj> = vec![];
    let pool: Vec<Obj> = tasks.to_vec();
    for t in changed.iter_mut() {
        if is_true(t, "deleted") || !is_done(t, board) {
            continue;
        }
        if let Some(old) = old_by_id.get(s_of(t, "id")) {
            if is_done(old, board) && !is_true(old, "deleted") {
                continue; // 원래 완료였다(완료칸 안에서 순서만 바꿈 등)
            }
        }
        if repeat_rule(t).is_none() {
            continue;
        }
        let mut all = pool.clone();
        all.extend(out.iter().cloned());
        let Some(nt) = next_occurrence(t, board, &all, today, now, rng) else { continue };
        t.insert("repeat_next".into(), nt["id"].clone());
        out.push(nt);
    }
    out
}

/// 달력 미리보기 — `first`~`last` 날짜 범위에 걸치는 앞으로의 회차(가짜 할 일, 파일 없음). `"preview": true`·id `"~<원본>~<k>"`.
pub fn repeat_previews(tasks: &[Obj], board: &Obj, first: NaiveDate, last: NaiveDate, limit: usize) -> Vec<Obj> {
    let ids: Vec<&str> = tasks.iter().map(|t| s_of(t, "id")).collect();
    let mut out: Vec<Obj> = vec![];
    for t in tasks {
        if is_true(t, "deleted") || repeat_rule(t).is_none() {
            continue;
        }
        if t.get("repeat_next").and_then(Value::as_str).is_some_and(|n| ids.contains(&n)) {
            continue;
        }
        let Some(span) = span_of(t) else { continue };
        let mut k = 1;
        while out.len() < limit {
            let (st, du) = next_dates(t, span.1, k);
            let mut s2 = t.clone();
            s2.insert("id".into(), jstr(format!("~{}~{k}", s_of(t, "id"))));
            s2.insert("start".into(), iso_date_v(st));
            s2.insert("due".into(), iso_date_v(du));
            s2.insert("preview".into(), Value::Bool(true));
            s2.insert("done_at".into(), Value::Null);
            s2.insert("column".into(), jstr(column_ids(board).first().cloned().unwrap_or_default()));
            let Some(sp) = span_of(&s2) else { break };
            if sp.0 > last {
                break;
            }
            if sp.1 >= first {
                out.push(s2);
            }
            k += 1;
            if k > 3700 {
                break; // 매일 반복 10년치 — 안전 상한
            }
        }
    }
    out
}

/// 최종 완료 — (완료칸·표시 없앤 사본, 다음 회차 새 할 일 또는 None). 저장은 호출한 쪽.
pub fn finalize_complete(task: &Obj, board: &Obj, tasks: &[Obj], today: NaiveDate, now: NaiveDateTime, rng: &mut dyn Rng) -> (Obj, Option<Obj>) {
    let mut t = task.clone();
    if !is_done(&t, board) {
        let dc = super::board::done_column_id(board).unwrap_or_default();
        t = move_to_column(&t, &dc, board, now, rng);
    }
    t.remove(PENDING_KEY);
    let nt = next_occurrence(&t, board, tasks, today, now, rng);
    if let Some(n) = &nt {
        t.insert("repeat_next".into(), n["id"].clone());
    }
    (t, nt)
}

pub fn pending(task: &Obj) -> bool {
    is_pending(task)
}
