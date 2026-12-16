//! 할 일 관리 안 "일정"·"회의" — 순수 규칙·저장(1.7.0). 원본 core/schedule.py. 바탕화면 회의 창(`--meeting` 별도 프로세스·`spawn`·`parse_args`)은 W8 이라 옮기지 않았다.
//!
//! - 일정(참고용 — 팀원 장기 휴가 등): 사람·제목·기간(시작~끝)·메모·종류(휴가·출장·교육… 종류별 색)·색상 라벨. 칸반·완료 체크·알람·[보고서]에는 넣지 않는다.
//! - 회의 주요사항: 회의 한 건 = 날짜·회의명·참석자·주요사항 여러 줄(결정·할 일·참고). [할 일로 보내기] = 할 일 하나를 만들고 서로 잇는다.
//!
//! 저장 자리(할 일과 같은 데이터 자리): `schedule/<id>.json` · `meetings/<id>.json` · `schedule_kinds.json`.
//! 저장 규칙(note-0020 — 한 항목 바꾸기가 다른 항목을 되돌리지 않게): **바꾼 필드만** 파일 잠금 안에서 최신 파일에 얹는다(`save_fields`).
//! 회의 줄(`lines`)은 줄 id 별로 합친다(`merge_lines`). 모르는 키는 그대로 둔다. 같은 내용이면 쓰지 않는다. 지우기는 표시만(`deleted: true`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use chrono::{NaiveDate, NaiveDateTime};
use serde_json::{json, Value};

use super::dates::{add_days, date_of, iso_date, iso_now, strict_date, strict_date_str};
use super::fsio::{self, jeq, obj_eq, read_json, without, write_json_if_changed, ReadJson};
use super::rng::Rng;
use super::{is_true, jstr, s_of, Error, Obj, Res};

pub const SCHEMA: i64 = 1;
pub const SCHED_DIR: &str = "schedule";
pub const MEET_DIR: &str = "meetings";
pub const KINDS_NAME: &str = "schedule_kinds.json";

/// 일정 종류 — "회의" 는 달력 표시 + 일정 종류로도 고른다. 지우거나 이름을 바꾸지 못한다.
pub const KIND_MEETING: &str = "meeting";
pub fn default_kinds() -> Vec<Obj> {
    [("vacation", "휴가", "#5DADE2"), ("trip", "출장", "#F0A04B"), ("edu", "교육", "#58C98A"), ("etc", "기타", "#A0A8B0")]
        .iter()
        .map(|(i, n, c)| kind_obj(i, n, c))
        .collect()
}
fn kind_obj(id: &str, name: &str, color: &str) -> Obj {
    json!({"id": id, "name": name, "color": color}).as_object().cloned().unwrap_or_default()
}
pub fn meeting_kind() -> Obj {
    kind_obj(KIND_MEETING, "회의", "#B07CC6")
}
pub const KIND_NAME_MAX: usize = 20;
pub const KIND_MAX: usize = 40;
pub const LINE_KINDS: [(&str, &str); 3] = [("decision", "결정"), ("todo", "할 일"), ("ref", "참고")];
pub const TASK_MEETING_KEY: &str = "meeting";
pub const TEXT_MAX: usize = 2000;
pub const NOTE_MAX: usize = 20000;
pub const LINES_MAX: usize = 200;
/// 이 일수보다 오래된 회의는 목록에서 "지난 회의" 로 접는다
pub const RECENT_DAYS: i64 = 30;
pub const BAND_MEETINGS: usize = 3;
pub const BAND_DAYS: i64 = 30;
pub const SORT_KEYS: [(&str, &str); 4] = [("start", "기간"), ("person", "사람"), ("kind", "종류"), ("title", "제목")];
pub const DESK_MIN: (i64, i64) = (200, 120);
pub const DESK_MAX: (i64, i64) = (1200, 1200);
pub const DESK_KEYS: [&str; 6] = ["on", "ontop", "x", "y", "w", "h"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Sched,
    Meet,
    Note,
}

// ════════════════════════════════════════════════════════════════════════
//  id·글
// ════════════════════════════════════════════════════════════════════════
pub fn new_id(kind: ItemKind, now: NaiveDateTime, rng: &mut dyn Rng, taken: &[String]) -> String {
    let pre = match kind {
        ItemKind::Sched => "s",
        ItemKind::Meet => "m",
        ItemKind::Note => "n",
    };
    loop {
        let i = format!("{pre}{}-{:06x}", now.format("%Y%m%d-%H%M%S"), rng.getrandbits(24));
        if !taken.contains(&i) {
            return i;
        }
    }
}

/// `^[A-Za-z0-9_\-]{1,64}$`
pub fn valid_id(s: &str) -> bool {
    (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
pub fn valid_id_v(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str).is_some_and(valid_id)
}

pub fn line_id(rng: &mut dyn Rng, taken: &BTreeSet<String>) -> String {
    loop {
        let i = format!("l{:06x}", rng.getrandbits(24));
        if !taken.contains(&i) {
            return i;
        }
    }
}

/// 파이썬 `str(v)`(None 은 빈 글)
pub fn py_str(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(true)) => "True".into(),
        Some(Value::Bool(false)) => "False".into(),
        Some(o) => o.to_string(),
    }
}
/// `str(v if v is not None else "")[:n]`
pub fn s_cut(v: Option<&Value>, n: usize) -> String {
    py_str(v).chars().take(n).collect()
}
fn date_v(v: Option<&Value>) -> Option<NaiveDate> {
    strict_date(v)
}
fn iso_v(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).and_then(strict_date_str).map(iso_date)
}

// ════════════════════════════════════════════════════════════════════════
//  종류
// ════════════════════════════════════════════════════════════════════════
fn is_color(s: &str) -> bool {
    let s = s.strip_suffix('\n').unwrap_or(s);
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}
pub fn norm_color(v: Option<&Value>, default: &str) -> String {
    v.and_then(Value::as_str).filter(|s| is_color(s)).map(|s| s.to_uppercase()).unwrap_or_else(|| default.to_string())
}
fn name_clean(v: Option<&Value>) -> String {
    let s = s_cut(v, KIND_NAME_MAX * 2);
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(KIND_NAME_MAX).collect()
}

/// 저장된 종류 목록 → `[{"id","name","color"}…]`. 없으면 기본 목록. "회의" 는 늘 맨 끝(고정).
pub fn norm_kinds(v: Option<&Value>) -> Vec<Obj> {
    let raw = match v {
        Some(Value::Object(o)) => o.get("kinds"),
        other => other,
    };
    let raw_list = raw.and_then(Value::as_array);
    let mut out: Vec<Obj> = vec![];
    if let Some(list) = raw_list {
        let (mut ids, mut names) = (BTreeSet::new(), BTreeSet::new());
        for k in list {
            let Some(k) = k.as_object() else { continue };
            let name = name_clean(k.get("name"));
            if !valid_id_v(k.get("id")) || s_of(k, "id") == KIND_MEETING || ids.contains(s_of(k, "id")) || name.is_empty() || names.contains(&name) {
                continue;
            }
            ids.insert(s_of(k, "id").to_string());
            names.insert(name.clone());
            out.push(kind_obj(s_of(k, "id"), &name, &norm_color(k.get("color"), "#A0A8B0")));
            if out.len() >= KIND_MAX {
                break;
            }
        }
    } else {
        out = default_kinds();
    }
    let mut mk = meeting_kind();
    if let Some(list) = raw_list {
        for k in list.iter().filter_map(Value::as_object) {
            if s_of(k, "id") == KIND_MEETING {
                mk.insert("color".into(), jstr(norm_color(k.get("color"), "#B07CC6")));
            }
        }
    }
    out.push(mk);
    out
}

/// 종류 id → 종류(모르면 "기타" 모양 — 이름은 id 그대로)
pub fn kind_of(kinds: &[Obj], kid: &str) -> Obj {
    kinds.iter().find(|k| s_of(k, "id") == kid).cloned().unwrap_or_else(|| kind_obj(kid, if kid.is_empty() { "(종류 없음)" } else { kid }, "#A0A8B0"))
}

/// 새 종류 — `Ok((새 목록, 새 id))`, 이름이 비었거나 같은 이름이 있으면 `Err(이유)`
pub fn add_kind(kinds: &[Obj], name: &str, color: &str, rng: &mut dyn Rng) -> Result<(Vec<Obj>, String), String> {
    let name = name_clean(Some(&jstr(name)));
    if name.is_empty() {
        return Err("이름을 적으세요".into());
    }
    if kinds.iter().any(|k| s_of(k, "name") == name) {
        return Err("같은 이름이 있습니다".into());
    }
    if kinds.len() > KIND_MAX {
        return Err(format!("종류는 {KIND_MAX}개까지입니다"));
    }
    let taken: Vec<&str> = kinds.iter().map(|k| s_of(k, "id")).collect();
    let kid = loop {
        let kid = format!("k{:06x}", rng.getrandbits(24));
        if !taken.contains(&kid.as_str()) {
            break kid;
        }
    };
    let mut out: Vec<Obj> = kinds.iter().filter(|k| s_of(k, "id") != KIND_MEETING).cloned().collect();
    out.push(kind_obj(&kid, &name, &norm_color(Some(&jstr(color)), "#A0A8B0")));
    out.extend(kinds.iter().filter(|k| s_of(k, "id") == KIND_MEETING).cloned());
    Ok((out, kid))
}

/// 종류 이름·색 바꾸기. "회의" 는 색만.
pub fn edit_kind(kinds: &[Obj], kid: &str, name: Option<&str>, color: Option<&str>) -> Result<Vec<Obj>, String> {
    if !kinds.iter().any(|k| s_of(k, "id") == kid) {
        return Err("없는 종류입니다".into());
    }
    let mut out = vec![];
    for k in kinds {
        let mut k = k.clone();
        if s_of(&k, "id") == kid {
            if let Some(n) = name {
                if kid != KIND_MEETING {
                    let nm = name_clean(Some(&jstr(n)));
                    if nm.is_empty() {
                        return Err("이름을 적으세요".into());
                    }
                    if kinds.iter().any(|x| s_of(x, "name") == nm && s_of(x, "id") != kid) {
                        return Err("같은 이름이 있습니다".into());
                    }
                    k.insert("name".into(), jstr(nm));
                }
            }
            if let Some(c) = color {
                let cur = s_of(&k, "color").to_string();
                k.insert("color".into(), jstr(norm_color(Some(&jstr(c)), &cur)));
            }
        }
        out.push(k);
    }
    Ok(out)
}

/// 종류 지우기 — "회의"·쓰는 일정이 있는 종류는 못 지운다
pub fn delete_kind(kinds: &[Obj], kid: &str, schedules: &[Obj]) -> Result<Vec<Obj>, String> {
    if kid == KIND_MEETING {
        return Err("회의 종류는 지울 수 없습니다".into());
    }
    let n = schedules.iter().filter(|s| s.get("kind").and_then(Value::as_str) == Some(kid) && !is_true(s, "deleted")).count();
    if n > 0 {
        return Err(format!("이 종류를 쓰는 일정이 {n}건 있어 지울 수 없습니다"));
    }
    let out: Vec<Obj> = kinds.iter().filter(|k| s_of(k, "id") != kid).cloned().collect();
    if out.len() == kinds.len() {
        return Err("없는 종류입니다".into());
    }
    Ok(out)
}

// ════════════════════════════════════════════════════════════════════════
//  일정
// ════════════════════════════════════════════════════════════════════════
/// 파일 → 일정(모르는 키 보존). 틀리면 None.
pub fn norm_schedule(d: &Value, stem: Option<&str>) -> Option<Obj> {
    let d = d.as_object()?;
    if !valid_id_v(d.get("id")) || stem.is_some_and(|s| s != s_of(d, "id")) {
        return None;
    }
    let (s, e) = (date_v(d.get("start")), date_v(d.get("end")));
    if s.is_none() && e.is_none() {
        return None;
    }
    let (s, e) = (s.or(e)?, e.or(s)?);
    let (s, e) = if s > e { (e, s) } else { (s, e) };
    let mut out = d.clone();
    out.insert("schema".into(), json!(SCHEMA));
    out.insert("person".into(), jstr(s_cut(d.get("person"), 100)));
    out.insert("title".into(), jstr(s_cut(d.get("title"), 200)));
    out.insert("start".into(), jstr(iso_date(s)));
    out.insert("end".into(), jstr(iso_date(e)));
    out.insert("note".into(), jstr(s_cut(d.get("note"), NOTE_MAX)));
    out.insert("kind".into(), if valid_id_v(d.get("kind")) { d["kind"].clone() } else { jstr("etc") });
    out.insert("deleted".into(), Value::Bool(d.get("deleted") == Some(&Value::Bool(true))));
    if !out.get("label").and_then(Value::as_str).is_some_and(|l| !l.is_empty()) {
        out.remove("label");
    }
    Some(out)
}

#[allow(clippy::too_many_arguments)] // 원본 `new_schedule` 인자 그대로
pub fn new_schedule(person: &str, title: &str, start: Option<&str>, end: Option<&str>, kind: &str, note: &str, now: NaiveDateTime, rng: &mut dyn Rng, taken: &[String]) -> Result<Obj, String> {
    let (s, e) = (start.and_then(strict_date_str), end.and_then(strict_date_str));
    let (Some(s), Some(e)) = (s.or(e), e.or(s)) else { return Err("기간을 적으세요".into()) };
    let (s, e) = if s > e { (e, s) } else { (s, e) };
    let v = json!({"id": new_id(ItemKind::Sched, now, rng, taken), "person": person, "title": title, "start": iso_date(s), "end": iso_date(e), "note": note, "kind": kind,
        "created": iso_now(now), "updated": iso_now(now), "deleted": false});
    norm_schedule(&v, None).ok_or_else(|| "항목 형식이 틀렸습니다".to_string())
}

/// 일정 → (시작, 끝)
pub fn span(s: &Obj) -> (Option<NaiveDate>, Option<NaiveDate>) {
    (date_of(s, "start"), date_of(s, "end"))
}

/// 한 줄 표시 — `사람 · 제목`(빈 것은 뺌, 둘 다 없으면 종류 이름)
pub fn sched_text(s: &Obj, kinds: &[Obj]) -> String {
    let parts: Vec<String> = [py_str(s.get("person")).trim().to_string(), py_str(s.get("title")).trim().to_string()].into_iter().filter(|p| !p.is_empty()).collect();
    if !parts.is_empty() {
        return parts.join(" · ");
    }
    s_of(&kind_of(kinds, s.get("kind").and_then(Value::as_str).unwrap_or("")), "name").to_string()
}

pub fn span_text(s: &Obj) -> String {
    use chrono::Datelike;
    let (Some(a), Some(b)) = span(s) else { return String::new() };
    if a == b {
        format!("{}/{}", a.month(), a.day())
    } else if a.year() == b.year() {
        format!("{}/{}–{}/{}", a.month(), a.day(), b.month(), b.day())
    } else {
        format!("{}–{}", iso_date(a), iso_date(b))
    }
}

/// 일정에 나온 사람 이름(가나다순, 빈 값 뺌)
pub fn people(schedules: &[Obj]) -> Vec<String> {
    let set: BTreeSet<String> = schedules.iter().filter(|s| !is_true(s, "deleted")).map(|s| py_str(s.get("person")).trim().to_string()).filter(|p| !p.is_empty()).collect();
    set.into_iter().collect()
}

/// 거르기 — 사람(부분 일치)·종류 id·기간(`start`~`end` 와 겹치는 것)·글(제목·메모·사람). `deleted` 참이면 지운 일정만.
pub fn filter_schedules(items: &[Obj], person: &str, kind: Option<&str>, start: Option<NaiveDate>, end: Option<NaiveDate>, text: &str, deleted: bool) -> Vec<Obj> {
    let person = person.trim().to_lowercase();
    let text = text.trim().to_lowercase();
    let mut out = vec![];
    for s in items {
        if is_true(s, "deleted") != deleted {
            continue;
        }
        if !person.is_empty() && !py_str(s.get("person")).to_lowercase().contains(&person) {
            continue;
        }
        if kind.is_some_and(|k| !k.is_empty() && s.get("kind").and_then(Value::as_str) != Some(k)) {
            continue;
        }
        let (s0, s1) = span(s);
        let Some(s0) = s0 else { continue };
        if start.is_some_and(|a| s1.is_some_and(|b| b < a)) || end.is_some_and(|b| s0 > b) {
            continue;
        }
        if !text.is_empty() {
            let hay = format!("{}\n{}\n{}", py_str(s.get("person")), py_str(s.get("title")), py_str(s.get("note"))).to_lowercase();
            if !text.split_whitespace().all(|w| hay.contains(w)) {
                continue;
            }
        }
        out.push(s.clone());
    }
    out
}

pub fn sort_schedules(items: &[Obj], key: &str, reverse: bool, kinds: &[Obj]) -> Vec<Obj> {
    let order: BTreeMap<&str, usize> = kinds.iter().enumerate().map(|(i, k)| (s_of(k, "id"), i)).collect();
    let min = NaiveDate::MIN;
    type K = (i64, String, NaiveDate, NaiveDate, String, String, String);
    let k = |s: &Obj| -> K {
        let (s0, s1) = span(s);
        let person = py_str(s.get("person"));
        let (flag, head) = match key {
            "person" => (person.trim().is_empty() as i64, person.clone()),
            "kind" => (*order.get(s.get("kind").and_then(Value::as_str).unwrap_or("")).unwrap_or(&order.len()) as i64, String::new()),
            "title" => (0, py_str(s.get("title"))),
            _ => (0, String::new()),
        };
        (flag, head, s0.unwrap_or(min), s1.unwrap_or(min), person, py_str(s.get("title")), s_of(s, "id").to_string())
    };
    let mut v: Vec<(K, Obj)> = items.iter().map(|s| (k(s), s.clone())).collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    if reverse {
        v.reverse();
    }
    v.into_iter().map(|x| x.1).collect()
}

/// 그 날짜에 걸친(지우지 않은) 일정 — 시작 순
pub fn on_day(items: &[Obj], d: NaiveDate) -> Vec<Obj> {
    let out: Vec<Obj> = items
        .iter()
        .filter(|s| {
            let (a, b) = span(s);
            !is_true(s, "deleted") && a.is_some_and(|a| a <= d) && b.is_some_and(|b| d <= b)
        })
        .cloned()
        .collect();
    sort_schedules(&out, "start", false, &norm_kinds(None))
}

/// 기간을 `days` 일 옮긴 새 일정(넘치면 None)
pub fn shift_schedule(s: &Obj, days: i64) -> Option<Obj> {
    let (a, b) = span(s);
    let (a, b) = (add_days(a?, days)?, add_days(b?, days)?);
    let mut o = s.clone();
    o.insert("start".into(), jstr(iso_date(a)));
    o.insert("end".into(), jstr(iso_date(b)));
    Some(o)
}

// ════════════════════════════════════════════════════════════════════════
//  회의
// ════════════════════════════════════════════════════════════════════════
pub fn line_kind_ok(k: Option<&Value>) -> bool {
    k.and_then(Value::as_str).is_some_and(|k| LINE_KINDS.iter().any(|(x, _)| *x == k))
}

pub fn norm_line(v: &Value, taken: &BTreeSet<String>, rng: &mut dyn Rng) -> Option<Obj> {
    let v = v.as_object()?;
    let mut out = v.clone();
    let lid = v.get("id").and_then(Value::as_str).filter(|l| valid_id(l) && !taken.contains(*l)).map(str::to_string).unwrap_or_else(|| line_id(rng, taken));
    out.insert("id".into(), jstr(lid));
    out.insert("kind".into(), if line_kind_ok(v.get("kind")) { v["kind"].clone() } else { jstr("ref") });
    out.insert("text".into(), jstr(s_cut(v.get("text"), TEXT_MAX)));
    out.insert("owner".into(), jstr(s_cut(v.get("owner"), 100)));
    let due = if v.get("due").is_some_and(super::truthy) { iso_v(v.get("due")).map(jstr).unwrap_or(Value::Null) } else { Value::Null };
    out.insert("due".into(), due);
    out.insert("task".into(), if valid_id_v(v.get("task")) { v["task"].clone() } else { Value::Null });
    Some(out)
}

pub fn norm_lines(v: Option<&Value>) -> Vec<Obj> {
    let mut rng = super::rng::Sys::new();
    let (mut out, mut taken) = (vec![], BTreeSet::new());
    for x in v.and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]) {
        if let Some(ln) = norm_line(x, &taken, &mut rng) {
            taken.insert(s_of(&ln, "id").to_string());
            out.push(ln);
            if out.len() >= LINES_MAX {
                break;
            }
        }
    }
    out
}

fn lines_v(l: &[Obj]) -> Value {
    Value::Array(l.iter().cloned().map(Value::Object).collect())
}

fn desk_num(v: &Obj, k: &str, d: i64, lo: i64, hi: i64) -> i64 {
    let x = match v.get(k) {
        None => d,
        Some(Value::Number(n)) => n.as_f64().map(|f| f as i64).unwrap_or(d),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(d),
        Some(Value::Bool(b)) => *b as i64,
        Some(_) => d,
    };
    x.clamp(lo, hi)
}

pub fn norm_desk(v: Option<&Value>) -> Obj {
    let empty = Obj::new();
    let v = v.and_then(Value::as_object).unwrap_or(&empty);
    json!({"on": v.get("on") == Some(&Value::Bool(true)), "ontop": v.get("ontop") == Some(&Value::Bool(true)),
        "x": desk_num(v, "x", 120, -10000, 10000), "y": desk_num(v, "y", 120, -10000, 10000),
        "w": desk_num(v, "w", 320, DESK_MIN.0, DESK_MAX.0), "h": desk_num(v, "h", 260, DESK_MIN.1, DESK_MAX.1)})
    .as_object()
    .cloned()
    .unwrap_or_default()
}

pub fn norm_meeting(d: &Value, stem: Option<&str>) -> Option<Obj> {
    let d = d.as_object()?;
    if !valid_id_v(d.get("id")) || stem.is_some_and(|s| s != s_of(d, "id")) {
        return None;
    }
    let dd = date_v(d.get("date"))?;
    let mut out = d.clone();
    out.insert("schema".into(), json!(SCHEMA));
    out.insert("date".into(), jstr(iso_date(dd)));
    out.insert("title".into(), jstr(s_cut(d.get("title"), 200)));
    out.insert("attendees".into(), jstr(s_cut(d.get("attendees"), 500)));
    out.insert("lines".into(), lines_v(&norm_lines(d.get("lines"))));
    out.insert("desk".into(), Value::Object(norm_desk(d.get("desk"))));
    out.insert("deleted".into(), Value::Bool(d.get("deleted") == Some(&Value::Bool(true))));
    if !out.get("label").and_then(Value::as_str).is_some_and(|l| !l.is_empty()) {
        out.remove("label");
    }
    Some(out)
}

pub fn new_meeting(day: &str, title: &str, attendees: &str, now: NaiveDateTime, rng: &mut dyn Rng, taken: &[String]) -> Result<Obj, String> {
    let dd = strict_date_str(day).ok_or("날짜를 적으세요")?;
    let v = json!({"id": new_id(ItemKind::Meet, now, rng, taken), "date": iso_date(dd), "title": title, "attendees": attendees, "lines": [],
        "created": iso_now(now), "updated": iso_now(now), "deleted": false});
    norm_meeting(&v, None).ok_or_else(|| "항목 형식이 틀렸습니다".to_string())
}

pub fn meeting_title(m: &Obj) -> String {
    let t = py_str(m.get("title")).trim().to_string();
    if t.is_empty() {
        "(이름 없는 회의)".into()
    } else {
        t
    }
}

pub fn meeting_text(m: &Obj) -> String {
    use chrono::Datelike;
    let d = date_of(m, "date");
    format!("{} {}", d.map(|d| format!("{}/{}", d.month(), d.day())).unwrap_or_default(), meeting_title(m))
}

fn m_lines(m: &Obj) -> Vec<Obj> {
    m.get("lines").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_object).cloned().collect()).unwrap_or_default()
}

/// 회의명·주요사항 글·담당자·참석자에서 찾기(띄어 쓴 낱말이 모두 들어 있어야). 날짜 늦은 것 먼저.
pub fn search_meetings(meetings: &[Obj], query: &str, deleted: bool) -> Vec<Obj> {
    let q = query.to_lowercase();
    let words: Vec<&str> = q.split_whitespace().collect();
    let mut out = vec![];
    for m in meetings {
        if is_true(m, "deleted") != deleted {
            continue;
        }
        if !words.is_empty() {
            let mut parts = vec![py_str(m.get("title")), py_str(m.get("attendees"))];
            parts.extend(m_lines(m).iter().map(|ln| format!("{} {}", py_str(ln.get("text")), py_str(ln.get("owner")))));
            let hay = parts.join("\n").to_lowercase();
            if !words.iter().all(|w| hay.contains(w)) {
                continue;
            }
        }
        out.push(m.clone());
    }
    sort_meetings(&out)
}

pub fn sort_meetings(meetings: &[Obj]) -> Vec<Obj> {
    let mut v = meetings.to_vec();
    v.sort_by(|a, b| {
        let k = |m: &Obj| (py_str(m.get("date")), py_str(m.get("created")), s_of(m, "id").to_string());
        k(b).cmp(&k(a))
    });
    v
}

/// (최근, 지난) — 날짜가 오늘 - `days` 보다 이른 회의는 '지난 회의'. 둘 다 날짜 늦은 것 먼저.
pub fn fold_meetings(meetings: &[Obj], today: NaiveDate, days: i64) -> (Vec<Obj>, Vec<Obj>) {
    let cut = add_days(today, -days).map(iso_date).unwrap_or_default();
    let ms = sort_meetings(meetings);
    let (a, b): (Vec<Obj>, Vec<Obj>) = ms.into_iter().partition(|m| py_str(m.get("date")) >= cut);
    (a, b)
}

fn band_ok(ln: &Obj) -> bool {
    matches!(s_of(ln, "kind"), "decision" | "ref") && !s_of(ln, "text").trim().is_empty()
}

/// 할 일 탭 위 띠 — 오늘부터 `days` 일 안의 가장 최근 회의 `n` 건(지운 회의 뺌)의 결정·참고 줄. `[(회의, 줄)]`
pub fn band_lines(meetings: &[Obj], today: NaiveDate, n: usize, days: i64) -> Vec<(Obj, Obj)> {
    let cut = add_days(today, -days).map(iso_date).unwrap_or_default();
    let ms: Vec<Obj> = sort_meetings(meetings).into_iter().filter(|m| !is_true(m, "deleted") && py_str(m.get("date")) >= cut && m_lines(m).iter().any(band_ok)).take(n).collect();
    ms.iter().flat_map(|m| m_lines(m).into_iter().filter(band_ok).map(|ln| (m.clone(), ln)).collect::<Vec<_>>()).collect()
}

/// 바탕화면에 띄운 회의 글 — 종류별(결정·할 일·참고)로 묶는다
pub fn desk_text(m: &Obj) -> String {
    let mut out = vec![format!("{} · {}", py_str(m.get("date")), meeting_title(m))];
    if !py_str(m.get("attendees")).trim().is_empty() {
        out.push(format!("참석: {}", py_str(m.get("attendees")).trim()));
    }
    for (k, name) in LINE_KINDS {
        let ls: Vec<Obj> = m_lines(m).into_iter().filter(|ln| s_of(ln, "kind") == k && !s_of(ln, "text").trim().is_empty()).collect();
        if ls.is_empty() {
            continue;
        }
        out.push(String::new());
        out.push(format!("[{name}]"));
        for ln in ls {
            let extra: Vec<String> = [py_str(ln.get("owner")), py_str(ln.get("due"))].into_iter().filter(|x| !x.is_empty()).collect();
            out.push(format!("- {}{}", s_of(&ln, "text").trim(), if extra.is_empty() { String::new() } else { format!(" ({})", extra.join(" · ")) }));
        }
    }
    out.join("\n")
}

fn ln_get_eq(a: &Obj, k: &str, v: &Value) -> bool {
    a.get(k).is_some_and(|x| jeq(x, v))
}

/// 회의 줄을 줄 id 별로 합친다 — `base`(이 창이 읽었던 것)에서 `mine` 으로 바뀐 것만 `disk`(최신)에 얹는다. 다른 창이 더한 줄은 그대로 둔다.
pub fn merge_lines(disk: Option<&Value>, base: Option<&Value>, mine: Option<&Value>) -> Vec<Obj> {
    let (disk, base, mine) = (norm_lines(disk), norm_lines(base), norm_lines(mine));
    let b: BTreeMap<&str, &Obj> = base.iter().map(|l| (s_of(l, "id"), l)).collect();
    let d: BTreeMap<&str, &Obj> = disk.iter().map(|l| (s_of(l, "id"), l)).collect();
    let m_ids: BTreeSet<&str> = mine.iter().map(|l| s_of(l, "id")).collect();
    let mut out = vec![];
    for ln in &mine {
        let id = s_of(ln, "id");
        match b.get(id) {
            None => out.push(ln.clone()), // 새 줄
            Some(bl) if !obj_eq(ln, bl) => {
                let mut cur = (*d.get(id).unwrap_or(bl)).clone();
                for (k, v) in ln {
                    if bl.get(k).is_none_or(|x| !jeq(x, v)) {
                        cur.insert(k.clone(), v.clone());
                    }
                }
                out.push(cur);
            }
            Some(_) => {
                if let Some(dl) = d.get(id) {
                    out.push((*dl).clone()); // 그대로 — 최신 값
                } // base 에 있고 그대로인데 disk 에 없으면 = 다른 창이 지움 → 빼둔다
            }
        }
    }
    for ln in &disk {
        let id = s_of(ln, "id");
        if !m_ids.contains(id) && !b.contains_key(id) {
            out.push(ln.clone()); // 다른 창이 더한 줄
        }
    }
    out
}

/// `desk` 하위 값 합치기 — `base` 에서 `mine` 으로 바뀐 하위 값만 `disk`(최신)에 얹는다
pub fn merge_desk(disk: Option<&Value>, base: Option<&Value>, mine: Option<&Value>) -> Obj {
    let (disk, base) = (norm_desk(disk), norm_desk(base));
    let mut m2 = base.clone();
    if let Some(mo) = mine.and_then(Value::as_object) {
        for (k, v) in mo {
            if DESK_KEYS.contains(&k.as_str()) {
                m2.insert(k.clone(), v.clone());
            }
        }
    }
    let mine = norm_desk(Some(&Value::Object(m2)));
    let mut out = disk;
    for k in DESK_KEYS {
        if !jeq(&mine[k], &base[k]) {
            out.insert(k.into(), mine[k].clone());
        }
    }
    out
}

pub fn desk_undo_ok(disk: Option<&Value>, expect: Option<&Value>, want: Option<&Value>) -> bool {
    let (disk, expect, want) = (norm_desk(disk), norm_desk(expect), norm_desk(want));
    DESK_KEYS.iter().all(|k| jeq(&expect[*k], &want[*k]) || jeq(&disk[*k], &expect[*k]))
}

/// 되돌리기 — 회의 줄 중 `expect` → `want` 로 달라지는 줄·필드만 본다. 파일에서 그 줄·필드가 `expect` 그대로여야 한다.
pub fn lines_undo_ok(disk: Option<&Value>, expect: Option<&Value>, want: Option<&Value>) -> bool {
    let (disk, expect, want) = (norm_lines(disk), norm_lines(expect), norm_lines(want));
    let d: BTreeMap<&str, &Obj> = disk.iter().map(|l| (s_of(l, "id"), l)).collect();
    let e: BTreeMap<&str, &Obj> = expect.iter().map(|l| (s_of(l, "id"), l)).collect();
    let w: BTreeMap<&str, &Obj> = want.iter().map(|l| (s_of(l, "id"), l)).collect();
    for (lid, ln) in &e {
        match w.get(lid) {
            None => {
                // 되돌리면 지울 줄(내가 더한 줄)
                if d.get(lid).is_some_and(|x| !obj_eq(x, ln)) {
                    return false;
                }
            }
            Some(wl) => {
                if !obj_eq(ln, wl) {
                    // 내가 고친 줄 — 고친 필드만
                    let Some(dl) = d.get(lid) else { return false };
                    if ln.iter().any(|(k, v)| !wl.get(k).is_some_and(|x| jeq(x, v)) && !ln_get_eq(dl, k, v)) {
                        return false;
                    }
                }
            }
        }
    }
    !w.keys().any(|lid| !e.contains_key(lid) && d.contains_key(lid)) // 다시 넣을 줄(내가 지운 줄)이 이미 있으면 건너뜀
}

/// 종류 되돌리기 — `changes` = `[(id, want 또는 None, expect 또는 None)]`. 최신 `kinds` 의 그 종류가 `expect` 와 같을 때만 `want` 로.
pub fn apply_kind_changes(kinds: &[Obj], changes: &[(String, Option<Obj>, Option<Obj>)], schedules: &[Obj]) -> Result<Vec<Obj>, String> {
    let cur: BTreeMap<&str, &Obj> = kinds.iter().map(|k| (s_of(k, "id"), k)).collect();
    for (kid, _w, expect) in changes {
        let c = cur.get(kid.as_str()).copied();
        let same = match (c, expect) {
            (None, None) => true,
            (Some(a), Some(b)) => obj_eq(a, b),
            _ => false,
        };
        if !same {
            return Err("다른 곳에서 바뀌어 건너뜀".into());
        }
    }
    let mut out: Vec<Obj> = kinds.to_vec();
    for (kid, want, _e) in changes {
        match want {
            None => {
                if schedules.iter().any(|s| s.get("kind").and_then(Value::as_str) == Some(kid) && !is_true(s, "deleted")) {
                    return Err("이 종류를 쓰는 일정이 있어 건너뜀".into());
                }
                out.retain(|k| s_of(k, "id") != kid);
            }
            Some(w) if cur.contains_key(kid.as_str()) => {
                for k in out.iter_mut() {
                    if s_of(k, "id") == kid {
                        *k = w.clone();
                    }
                }
            }
            Some(w) => {
                if out.iter().any(|k| s_of(k, "name") == s_of(w, "name")) {
                    return Err("같은 이름이 있어 건너뜀".into());
                }
                let mut next: Vec<Obj> = out.iter().filter(|k| s_of(k, "id") != KIND_MEETING).cloned().collect();
                next.push(w.clone());
                next.extend(out.iter().filter(|k| s_of(k, "id") == KIND_MEETING).cloned());
                out = next;
            }
        }
    }
    Ok(out)
}

/// 회의 할 일 줄 → 새 할 일 값(제목·마감·메모)
pub fn task_fields(m: &Obj, ln: &Obj) -> (String, Option<NaiveDate>, String) {
    let mut note = format!("회의: {} ({})", meeting_title(m), py_str(m.get("date")));
    if !py_str(ln.get("owner")).trim().is_empty() {
        note += &format!("\n담당: {}", py_str(ln.get("owner")).trim());
    }
    let t = py_str(ln.get("text")).trim().to_string();
    (if t.is_empty() { "(회의 할 일)".into() } else { t }, date_of(ln, "due"), note)
}

/// 할 일 → (회의 id, 줄 id) 또는 None
pub fn task_link(task: &Obj) -> Option<(String, Option<String>)> {
    let v = task.get(TASK_MEETING_KEY)?.as_object()?;
    if !valid_id_v(v.get("meeting")) {
        return None;
    }
    Some((s_of(v, "meeting").to_string(), valid_id_v(v.get("line")).then(|| s_of(v, "line").to_string())))
}

// ════════════════════════════════════════════════════════════════════════
//  달력
// ════════════════════════════════════════════════════════════════════════
pub const CAL_SCHED: &str = "sched:";
pub const CAL_MEET: &str = "meet:";

/// 달력 막대용 가짜 할 일 — `layout_week_bars` 가 받는 모양(`{id, start, due, title}`) + `cal`(`["schedule"|"meeting", id]`)·`color`·`label`.
/// 지운 것·보이는 범위 밖은 뺀다.
pub fn cal_items(schedules: &[Obj], meetings: &[Obj], kinds: &[Obj], first: Option<NaiveDate>, last: Option<NaiveDate>) -> Vec<Obj> {
    let mut out = vec![];
    for s in schedules {
        if is_true(s, "deleted") {
            continue;
        }
        let (a, b) = span(s);
        let Some(a) = a else { continue };
        if first.is_some_and(|f| b.is_some_and(|b| b < f)) || last.is_some_and(|l| a > l) {
            continue;
        }
        let k = kind_of(kinds, s.get("kind").and_then(Value::as_str).unwrap_or(""));
        let mut it = json!({"id": format!("{CAL_SCHED}{}", s_of(s, "id")), "title": sched_text(s, kinds), "start": s["start"], "due": s["end"], "cal": ["schedule", s_of(s, "id")], "color": k["color"], "priority": "normal"});
        if s.get("label").is_some_and(super::truthy) {
            it["label"] = s["label"].clone();
        }
        out.push(it.as_object().cloned().unwrap_or_default());
    }
    let mk = kind_of(kinds, KIND_MEETING);
    for m in meetings {
        if is_true(m, "deleted") {
            continue;
        }
        let Some(d) = date_of(m, "date") else { continue };
        if first.is_some_and(|f| d < f) || last.is_some_and(|l| d > l) {
            continue;
        }
        let mut it = json!({"id": format!("{CAL_MEET}{}", s_of(m, "id")), "title": meeting_title(m), "start": m["date"], "due": m["date"], "cal": ["meeting", s_of(m, "id")], "color": mk["color"], "priority": "normal"});
        if m.get("label").is_some_and(super::truthy) {
            it["label"] = m["label"].clone();
        }
        out.push(it.as_object().cloned().unwrap_or_default());
    }
    out
}

// ════════════════════════════════════════════════════════════════════════
//  저장소
// ════════════════════════════════════════════════════════════════════════
/// `update_kinds` 결과 — (바뀐 뒤, 바뀌기 전) 종류 목록 또는 거절 까닭
pub type KindsChange = Result<(Vec<Obj>, Vec<Obj>), String>;

/// 일정·회의·메모 파일 저장소. `data_dir` 기본 = 할 일 데이터 자리(시험은 임시 폴더).
#[derive(Debug, Clone)]
pub struct ItemStore {
    pub kind: ItemKind,
    pub data_dir: PathBuf,
}

fn read_val(p: &std::path::Path) -> Option<Value> {
    match read_json(p) {
        Ok(ReadJson::Ok(v)) => Some(v),
        _ => None,
    }
}

impl ItemStore {
    pub fn new(kind: ItemKind, data_dir: impl Into<PathBuf>) -> ItemStore {
        ItemStore { kind, data_dir: data_dir.into() }
    }
    pub fn dir(&self) -> PathBuf {
        self.data_dir.join(match self.kind {
            ItemKind::Sched => SCHED_DIR,
            ItemKind::Meet => MEET_DIR,
            ItemKind::Note => super::notes::DATA_REL,
        })
    }
    pub fn kinds_path(&self) -> PathBuf {
        self.data_dir.join(KINDS_NAME)
    }
    /// 항목 파일 경로. 메모는 id 가 틀리면 오류(원본 `ValueError`)
    pub fn path(&self, iid: &str) -> Res<PathBuf> {
        if self.kind == ItemKind::Note && !valid_id(iid) {
            return Err(Error::Value("메모 id가 틀렸습니다".into()));
        }
        Ok(self.dir().join(format!("{iid}.json")))
    }
    pub fn stamp(&self, now: NaiveDateTime) -> String {
        match self.kind {
            ItemKind::Note => now.format("%Y-%m-%dT%H:%M:%S%.6f").to_string(),
            _ => iso_now(now),
        }
    }
    pub fn norm(&self, d: &Value, stem: Option<&str>) -> Option<Obj> {
        match self.kind {
            ItemKind::Sched => norm_schedule(d, stem),
            ItemKind::Meet => norm_meeting(d, stem),
            ItemKind::Note => super::notes::normalize(d, stem),
        }
    }

    /// (목록, 경고들) — 깨진 파일은 건너뛰고 알린다(고쳐 쓰지 않는다)
    pub fn load_all(&self) -> (Vec<Obj>, Vec<String>) {
        let (mut out, mut warns) = (vec![], vec![]);
        let dir = self.dir();
        let Ok(rd) = std::fs::read_dir(&dir) else { return (out, warns) };
        let mut names: Vec<String> = rd.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        let base = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        for nm in names {
            if !nm.ends_with(".json") {
                continue;
            }
            let it = read_val(&dir.join(&nm)).filter(super::truthy).and_then(|d| self.norm(&d, Some(&nm[..nm.len() - 5])));
            match it {
                Some(it) => out.push(it),
                None => warns.push(format!("{base}/{nm}: 읽을 수 없음 — 건너뜀")),
            }
        }
        (out, warns)
    }

    pub fn load(&self, iid: &str) -> Option<Obj> {
        if !valid_id(iid) {
            return None;
        }
        let d = read_val(&self.path(iid).ok()?)?;
        self.norm(&d, Some(iid))
    }

    /// 새 항목 쓰기(같은 id 파일이 있으면 오류). 쓴 항목.
    pub fn create(&self, item: &Value) -> Res<Obj> {
        let it = self.norm(item, None).ok_or_else(|| Error::Value("항목 형식이 틀렸습니다".into()))?;
        let p = self.path(s_of(&it, "id"))?;
        let _l = fsio::lock(&p)?;
        if p.exists() {
            return Err(Error::Value("같은 id 가 있습니다".into()));
        }
        write_json_if_changed(&p, &Value::Object(it.clone()))?;
        Ok(it)
    }

    /// `item` 의 `fields` 만 최신 파일에 얹어 쓴다(잠금 안). 회의 `lines` 는 `base`(읽었던 판)가 있으면 줄별로 합친다. 파일이 없으면 `item` 전체로 만든다.
    pub fn save_fields(&self, item: &Obj, fields: &[&str], base: Option<&Obj>, now: NaiveDateTime) -> Res<Obj> {
        let id = s_of(item, "id");
        let p = self.path(id)?;
        let _l = fsio::lock(&p)?;
        if self.kind == ItemKind::Note {
            if !fields.iter().all(|f| super::notes::FIELDS.contains(f)) {
                return Err(Error::Value("메모 필드가 틀렸습니다".into()));
            }
            if !p.is_file() {
                return Err(Error::Io(std::io::Error::new(std::io::ErrorKind::NotFound, "영구 삭제된 메모입니다")));
            }
        }
        let d = read_val(&p).filter(super::truthy);
        let mut cur = d.as_ref().and_then(|d| self.norm(d, Some(id)));
        match cur.as_mut() {
            None => cur = Some(item.clone()),
            Some(c) => {
                for f in fields {
                    if *f == "lines" && base.is_some() {
                        let m = merge_lines(c.get("lines"), base.and_then(|b| b.get("lines")), item.get("lines"));
                        c.insert("lines".into(), lines_v(&m));
                    } else if *f == "desk" && base.is_some() && item.get("desk").is_some_and(Value::is_object) {
                        let m = merge_desk(c.get("desk"), base.and_then(|b| b.get("desk")), item.get("desk"));
                        c.insert("desk".into(), Value::Object(m));
                    } else if let Some(v) = item.get(*f) {
                        c.insert((*f).into(), v.clone());
                    } else {
                        c.remove(*f);
                    }
                }
            }
        }
        let cur = cur.unwrap_or_default();
        let mut new = self.norm(&Value::Object(cur), Some(id)).ok_or_else(|| Error::Value("항목 형식이 틀렸습니다".into()))?;
        let old = d.as_ref().and_then(|d| self.norm(d, Some(id)));
        match &old {
            Some(o) if obj_eq(&without(o, "updated"), &without(&new, "updated")) => {
                let u = o.get("updated").or(new.get("updated")).cloned().unwrap_or(Value::Null);
                new.insert("updated".into(), u);
            }
            _ => {
                new.insert("updated".into(), jstr(self.stamp(now)));
            }
        }
        write_json_if_changed(&p, &Value::Object(new.clone()))?;
        Ok(new)
    }

    /// 되돌리기 — 파일의 `fields` 가 `expect` 와 같을 때만 `want` 값으로(다른 곳에서 바뀌었으면 건너뜀). 썼나.
    /// `expect` None = 지금 없는 항목이어야 한다(그러면 `want` 전체를 만든다). 회의 `lines`·`desk` 는 **이 창이 바꾼 줄·하위 값만** 본다.
    pub fn put_fields(&self, want: &Obj, expect: Option<&Obj>, fields: &[&str]) -> Res<bool> {
        let id = s_of(want, "id");
        let p = self.path(id)?;
        let _l = fsio::lock(&p)?;
        let d = read_val(&p).filter(super::truthy);
        let cur = d.as_ref().and_then(|d| self.norm(d, Some(id)));
        let Some(expect) = expect else {
            if cur.is_some() {
                return Ok(false);
            }
            let n = self.norm(&Value::Object(want.clone()), None).ok_or_else(|| Error::Value("항목 형식이 틀렸습니다".into()))?;
            write_json_if_changed(&p, &Value::Object(n))?;
            return Ok(true);
        };
        let Some(mut cur) = cur else { return Ok(false) };
        let meet = self.kind == ItemKind::Meet;
        for f in fields {
            let ok = if meet && *f == "lines" {
                lines_undo_ok(cur.get("lines"), expect.get("lines"), want.get("lines"))
            } else if meet && *f == "desk" {
                desk_undo_ok(cur.get("desk"), expect.get("desk"), want.get("desk"))
            } else {
                match (cur.get(*f), expect.get(*f)) {
                    (None, None) => true,
                    (Some(a), Some(b)) => jeq(a, b),
                    _ => false,
                }
            };
            if !ok {
                return Ok(false);
            }
        }
        for f in fields {
            if meet && *f == "lines" {
                let m = merge_lines(cur.get("lines"), expect.get("lines"), want.get("lines"));
                cur.insert("lines".into(), lines_v(&m));
            } else if meet && *f == "desk" {
                let m = merge_desk(cur.get("desk"), expect.get("desk"), want.get("desk"));
                cur.insert("desk".into(), Value::Object(m));
            } else if let Some(v) = want.get(*f) {
                cur.insert((*f).into(), v.clone());
            } else {
                cur.remove(*f);
            }
        }
        let n = self.norm(&Value::Object(cur), Some(id)).ok_or_else(|| Error::Value("항목 형식이 틀렸습니다".into()))?;
        write_json_if_changed(&p, &Value::Object(n))?;
        Ok(true)
    }

    // ---- 종류 ----
    pub fn load_kinds(&self) -> Vec<Obj> {
        let d = read_val(&self.kinds_path()).filter(super::truthy);
        norm_kinds(d.as_ref())
    }

    /// 종류 바꾸기 — 잠금 안에서 **최신** 종류 목록에 `f(최신) -> Result<새 목록, 이유>` 를 적용해 쓴다. `Ok((새 목록, 적용 전 목록))`, 거절이면 `Err(이유)`.
    pub fn update_kinds(&self, f: impl FnOnce(Vec<Obj>) -> Result<Vec<Obj>, String>) -> Res<KindsChange> {
        let p = self.kinds_path();
        let _l = fsio::lock(&p)?;
        let d = read_val(&p).filter(super::truthy);
        let old = norm_kinds(d.as_ref());
        let new = match f(old.clone()) {
            Ok(n) => n,
            Err(why) => return Ok(Err(why)),
        };
        let mut keep = d.as_ref().and_then(Value::as_object).cloned().unwrap_or_default();
        keep.insert("schema".into(), json!(SCHEMA));
        let nk = norm_kinds(Some(&lines_v(&new)));
        keep.insert("kinds".into(), lines_v(&nk));
        write_json_if_changed(&p, &Value::Object(keep))?;
        Ok(Ok((nk, old)))
    }

    /// 폴링 비교용 `{이름: (mtime_ns, size)}`
    pub fn snapshot(&self) -> BTreeMap<String, (u128, u64)> {
        let mut out = BTreeMap::new();
        let dir = self.dir();
        if let Ok(rd) = std::fs::read_dir(&dir) {
            let tag = match self.kind {
                ItemKind::Sched => "schedule",
                ItemKind::Meet => "meeting",
                ItemKind::Note => "note",
            };
            for e in rd.filter_map(Result::ok) {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.ends_with(".json") {
                    if let Some(s) = fsio::mtime_size(&e.path()) {
                        out.insert(format!("{tag}/{n}"), s);
                    }
                }
            }
        }
        if self.kind != ItemKind::Note {
            if let Some(s) = fsio::mtime_size(&self.kinds_path()) {
                out.insert(KINDS_NAME.into(), s);
            }
        }
        out
    }

    /// 바탕화면 회의 창 — `desk` 의 바꾼 하위 값만 잠금 안에서 최신 파일에 얹는다(W8 의 회의 창이 쓴다). 새 회의, 파일이 없으면 None.
    pub fn save_desk(&self, mid: &str, changes: &Obj, now: NaiveDateTime) -> Res<Option<Obj>> {
        let p = self.path(mid)?;
        let _l = fsio::lock(&p)?;
        let d = read_val(&p).filter(super::truthy);
        let Some(cur) = d.as_ref().and_then(|d| self.norm(d, Some(mid))) else { return Ok(None) };
        let mut desk = cur.get("desk").and_then(Value::as_object).cloned().unwrap_or_default();
        for (k, v) in changes {
            if DESK_KEYS.contains(&k.as_str()) {
                desk.insert(k.clone(), v.clone());
            }
        }
        let desk = norm_desk(Some(&Value::Object(desk)));
        if cur.get("desk").and_then(Value::as_object).is_some_and(|c| obj_eq(c, &desk)) {
            return Ok(Some(cur));
        }
        let mut new = cur.clone();
        new.insert("desk".into(), Value::Object(desk));
        new.insert("updated".into(), jstr(iso_now(now)));
        write_json_if_changed(&p, &Value::Object(new.clone()))?;
        Ok(Some(new))
    }
}

