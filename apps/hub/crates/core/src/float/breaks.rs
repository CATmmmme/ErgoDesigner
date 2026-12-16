//! 쉬는 시간(원본 core/breaks.py, 0.7.0 — 사용자 요청 2026-09-29) — 시계가 보이는 "점심 · 남은 12분" 과 시작·끝 알림의 규칙. GUI 없음.
//! 설정 `clock.breaks`: `[{"id":"b1","name":"점심","start":"12:00","end":"13:00","days":[0,1,2,3,4],"on":true,"notify":true}]` — 요일 0 = 월 … 6 = 일(기본 월~금).

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime};
use serde_json::{json, Map, Value};

use crate::settings;

pub const SECTION: &str = "clock";
pub const KEY: &str = "breaks";
pub const DEFAULT_DAYS: [i64; 5] = [0, 1, 2, 3, 4];
pub const NAME_MAX: usize = 30;
pub const ITEMS_MAX: usize = 20;
pub const WEEKDAYS: &str = "월화수목금토일";
/// 항목 하나 — 키 순서를 지키는 JSON 객체(원본 dict)
pub type Item = Map<String, Value>;

fn pystr(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(x) => x.to_string(),
    }
}

/// `"HH:MM"` → 자정부터 분(0~1439). 틀리면 None. 원본 정규식 `^\s*(\d{1,2})\s*[:：.]\s*(\d{2})\s*$`
pub fn parse_hm(v: &str) -> Option<i64> {
    let s = v.trim();
    let sep = s.find([':', '：', '.'])?;
    let (h, rest) = (s[..sep].trim_end(), s[sep..].chars().skip(1).collect::<String>());
    let m = rest.trim_start();
    let ok = |t: &str, lo: usize, hi: usize| (lo..=hi).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit());
    if !ok(h, 1, 2) || !ok(m, 2, 2) {
        return None;
    }
    let (h, m): (i64, i64) = (h.parse().ok()?, m.parse().ok()?);
    ((0..=23).contains(&h) && (0..=59).contains(&m)).then_some(h * 60 + m)
}

pub fn fmt_hm(minutes: i64) -> String {
    let m = minutes.rem_euclid(1440);
    format!("{:02}:{:02}", m / 60, m % 60)
}

fn is_int(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64(),
        _ => None,
    }
}

fn chars_cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// 항목 다듬기(객체가 아니면 None) — 원본 `norm_item`
pub fn norm_item(v: &Value, i: usize) -> Option<Item> {
    let v = v.as_object()?;
    let id = {
        let t = pystr(v.get("id"));
        chars_cut(&if t.is_empty() { format!("b{}", i + 1) } else { t }, 20)
    };
    let mut out = Item::new();
    out.insert("id".into(), json!(id));
    out.insert("name".into(), json!(chars_cut(pystr(v.get("name")).trim(), NAME_MAX)));
    for k in ["start", "end"] {
        let raw = pystr(v.get(k));
        out.insert(k.into(), json!(match parse_hm(&raw) {
            Some(m) => fmt_hm(m),
            None => chars_cut(raw.trim(), 5),
        }));
    }
    let mut days: Vec<i64> = DEFAULT_DAYS.to_vec();
    if let Some(Value::Array(a)) = v.get("days") {
        let mut d: Vec<i64> = a.iter().filter_map(|x| is_int(x).filter(|d| (0..=6).contains(d))).collect();
        d.sort_unstable();
        d.dedup();
        days = d;
    }
    out.insert("days".into(), json!(days));
    for k in ["on", "notify"] {
        out.insert(k.into(), Value::Bool(match v.get(k) {
            Some(Value::Bool(b)) => *b,
            _ => true,
        }));
    }
    Some(out)
}

fn s_of<'a>(it: &'a Item, k: &str) -> &'a str {
    it.get(k).and_then(Value::as_str).unwrap_or("")
}

fn flag(it: &Item, k: &str) -> bool {
    it.get(k) == Some(&Value::Bool(true))
}

fn days_of(it: &Item) -> Vec<i64> {
    it.get("days").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default()
}

pub fn sort_key(it: &Item) -> (i64, String, String) {
    (parse_hm(s_of(it, "start")).unwrap_or(9999), s_of(it, "name").to_string(), s_of(it, "id").to_string())
}

/// 목록 다듬기 — 같은 id 는 `_` 를 붙여 가르고, 시작 시각 순, 20개까지 — 원본 `norm_list`
pub fn norm_list(v: Option<&Value>) -> Vec<Item> {
    let mut items: Vec<Item> = vec![];
    let mut seen: Vec<String> = vec![];
    for (i, x) in v.and_then(Value::as_array).into_iter().flatten().enumerate() {
        let Some(mut n) = norm_item(x, i) else { continue };
        let mut id = s_of(&n, "id").to_string();
        while seen.contains(&id) {
            id.push('_');
        }
        n.insert("id".into(), json!(id));
        seen.push(id);
        items.push(n);
    }
    items.sort_by_key(sort_key);
    items.truncate(ITEMS_MAX);
    items
}

/// 새 항목(아직 목록에 넣지 않음) — 원본 `new_item`
pub fn new_item(items: &[Item], start: &str, end: &str, name: &str) -> Item {
    let ids: Vec<&str> = items.iter().map(|i| s_of(i, "id")).collect();
    let mut k = 1;
    while ids.contains(&format!("b{k}").as_str()) {
        k += 1;
    }
    let v = json!({"id": format!("b{k}"), "name": name, "start": start, "end": end, "days": DEFAULT_DAYS, "on": true, "notify": true});
    v.as_object().cloned().unwrap_or_default()
}

pub fn valid(it: &Item) -> bool {
    matches!((parse_hm(s_of(it, "start")), parse_hm(s_of(it, "end"))), (Some(s), Some(e)) if s < e)
}

/// "점심 12:00~13:00"(이름이 없으면 "쉬는 시간") — 원본 `label`
pub fn label(it: &Item) -> String {
    let name = if s_of(it, "name").is_empty() { "쉬는 시간" } else { s_of(it, "name") };
    format!("{name} {}~{}", s_of(it, "start"), s_of(it, "end"))
}

fn nm(it: &Item) -> String {
    if s_of(it, "name").is_empty() { s_of(it, "id").to_string() } else { s_of(it, "name").to_string() }
}

/// 경고 문구 — 시각 형식·시작 ≥ 끝·같은 요일 겹침(켠 것끼리) — 원본 `problems`
pub fn problems(items: &[Item]) -> Vec<String> {
    let mut out = vec![];
    for it in items {
        let (s, e) = (parse_hm(s_of(it, "start")), parse_hm(s_of(it, "end")));
        match (s, e) {
            (Some(s), Some(e)) if s >= e => out.push(format!("'{}' 시작({})이 끝({})보다 늦거나 같습니다", nm(it), s_of(it, "start"), s_of(it, "end"))),
            (Some(_), Some(_)) => {}
            _ => out.push(format!("'{}' 시각은 HH:MM 으로(예 12:00)", nm(it))),
        }
        if days_of(it).is_empty() {
            out.push(format!("'{}' 요일을 하나 이상 고르세요", nm(it)));
        }
    }
    let on: Vec<&Item> = items.iter().filter(|it| flag(it, "on") && valid(it)).collect();
    for (i, a) in on.iter().enumerate() {
        for b in &on[i + 1..] {
            let (da, db) = (days_of(a), days_of(b));
            let mut days: Vec<i64> = da.into_iter().filter(|d| db.contains(d)).collect();
            if days.is_empty() {
                continue;
            }
            days.sort_unstable();
            let (as_, ae, bs, be) = (parse_hm(s_of(a, "start")).unwrap_or(0), parse_hm(s_of(a, "end")).unwrap_or(0), parse_hm(s_of(b, "start")).unwrap_or(0), parse_hm(s_of(b, "end")).unwrap_or(0));
            if as_ < be && bs < ae {
                let names: Vec<String> = days.iter().map(|d| WEEKDAYS.chars().nth(*d as usize).map(String::from).unwrap_or_default()).collect();
                out.push(format!("'{}' 와 '{}' 가 겹칩니다({})", nm(a), nm(b), names.join("·")));
            }
        }
    }
    out
}

fn spans(items: &[Item], day: NaiveDate) -> Vec<(NaiveDateTime, NaiveDateTime, Item)> {
    let mut out = vec![];
    let wd = day.weekday().num_days_from_monday() as i64;
    for it in items {
        if !flag(it, "on") || !valid(it) || !days_of(it).contains(&wd) {
            continue;
        }
        let base = day.and_hms_opt(0, 0, 0).unwrap_or_default();
        out.push((base + Duration::minutes(parse_hm(s_of(it, "start")).unwrap_or(0)), base + Duration::minutes(parse_hm(s_of(it, "end")).unwrap_or(0)), it.clone()));
    }
    out.sort_by_key(|x| x.0);
    out
}

pub fn fmt_span(minutes: i64) -> String {
    if minutes < 60 {
        format!("{minutes}분")
    } else if minutes % 60 != 0 {
        format!("{}시간 {}분", minutes / 60, minutes % 60)
    } else {
        format!("{}시간", minutes / 60)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    pub active: Option<Item>,
    /// 남은 분(올림)
    pub left: i64,
    pub next: Option<Item>,
    /// 다음까지 분(올림)
    pub until: i64,
    /// 시계 한 줄
    pub text: String,
}

fn ceil_min(d: Duration) -> i64 {
    (d.num_seconds() + 59) / 60
}

fn disp(it: &Item) -> String {
    if s_of(it, "name").is_empty() { "쉬는 시간".into() } else { s_of(it, "name").to_string() }
}

/// 지금 쉬는 중이면 `active`·`left`, 아니면 오늘 다음 쉬는 시간 `next`·`until` — 원본 `status`
pub fn status(items: &[Item], now: NaiveDateTime) -> Status {
    let mut out = Status::default();
    for (s, e, it) in spans(items, now.date()) {
        if s <= now && now < e {
            let left = ceil_min(e - now);
            out.text = format!("{} · 남은 {left}분", disp(&it));
            out.active = Some(it);
            out.left = left;
            return out;
        }
    }
    for (s, _e, it) in spans(items, now.date()) {
        if s > now {
            let until = ceil_min(s - now);
            out.text = format!("다음 {}까지 {}", disp(&it), fmt_span(until));
            out.next = Some(it);
            out.until = until;
            return out;
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Start,
    End,
}

/// (since, now] 사이에 지난 시작·끝 `[(종류, 항목, 시각)]` — 알림용(`notify` 를 끈 항목도 돌려준다) — 원본 `events`
pub fn events(items: &[Item], since: NaiveDateTime, now: NaiveDateTime) -> Vec<(Kind, Item, NaiveDateTime)> {
    let mut out = vec![];
    if now <= since {
        return out;
    }
    let mut day = since.date();
    while day <= now.date() {
        for (s, e, it) in spans(items, day) {
            for (kind, t) in [(Kind::Start, s), (Kind::End, e)] {
                if since < t && t <= now {
                    out.push((kind, it.clone(), t));
                }
            }
        }
        day += Duration::days(1);
        if out.len() > 100 {
            break;
        }
    }
    out.sort_by_key(|x| x.2);
    out
}

/// 설정 `clock.breaks` 읽기 — 원본 `load`
pub fn load(path: Option<&std::path::Path>) -> Vec<Item> {
    norm_list(settings::get_section(SECTION, path).get(KEY))
}

/// 잠금 안에서 최신 설정에 `clock.breaks` 만 바꿔 저장(다른 시계 값은 그대로) — 원본 `save`
pub fn save(items: &Value, path: Option<&std::path::Path>) -> Result<Vec<Item>, settings::Error> {
    let v = norm_list(Some(items));
    let val = Value::Array(v.iter().cloned().map(Value::Object).collect());
    settings::modify(
        |data| {
            let Some(root) = data.as_object_mut() else { return };
            let sec = root.entry(SECTION).or_insert_with(|| json!({}));
            if let Some(sec) = sec.as_object_mut() {
                sec.insert(KEY.into(), val.clone());
            }
        },
        path,
    )?;
    Ok(v)
}

/// 시작·끝 알림 한 건의 제목·글 — 원본 `BreakService.check`(ui/breaks_ui.py)
pub fn notice_text(kind: Kind, it: &Item) -> (String, String) {
    let name = disp(it);
    match kind {
        Kind::Start => (format!("쉬는 시간 — {name}"), format!("{name} 시작({}~{})", s_of(it, "start"), s_of(it, "end"))),
        Kind::End => (format!("쉬는 시간 끝 — {name}"), format!("{name} 끝({}) — 다시 일할 시간입니다", s_of(it, "end"))),
    }
}
