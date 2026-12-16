//! 할 일 알람(0.6.0) — 순수 규칙(시계는 인자로). 원본 core/alarm.py. 화면·알림은 화면 쪽.
//!
//! 할 일 JSON 선택 키: `alarm`: `{"on": true, "date": "YYYY-MM-DD"|null, "time": "HH:MM"|null}` · `alarm_done`: `"YYYY-MM-DDTHH:MM"`(이 시각의 알람은
//! 이미 보였음) · `alarm_snooze`: `"YYYY-MM-DDTHH:MM:SS"`([10분 뒤 다시]) · `alarm_snooze_done`(이미 울린 다시 알림 시각).
//! 울릴 시각: 날짜(`date` → 없으면 시작일 → 없으면 마감일) + 시간(`time` → 없으면 오전 9시). 완료·지운 할 일은 울리지 않는다.

use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use serde_json::{json, Value};

use super::board::is_done;
use super::dates::{date_of, iso_date, parse_date, strict_date};
use super::store::Store;
use super::{is_true, jstr, s_of, Obj, Res};

pub const KEY: &str = "alarm";
pub const DONE_KEY: &str = "alarm_done";
pub const SNOOZE_KEY: &str = "alarm_snooze";
pub const SNOOZE_DONE_KEY: &str = "alarm_snooze_done";
pub const SNOOZE_MIN: i64 = 10;
/// 앱 시작보다 이만큼 더 전에 울렸어야 하면 "놓친 알람"
pub fn missed_grace() -> Duration {
    Duration::minutes(2)
}

fn all_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// `^([01]?\d|2[0-3]):([0-5]\d)$`
fn time_re(s: &str) -> Option<(u32, u32)> {
    let (h, m) = s.split_once(':')?;
    if m.len() != 2 || !all_digits(m) || !(b'0'..=b'5').contains(&m.as_bytes()[0]) || !all_digits(h) {
        return None;
    }
    let hv: u32 = h.parse().ok()?;
    let ok = match h.len() {
        1 => true,
        2 => h.starts_with(['0', '1']) || (h.starts_with('2') && hv <= 23),
        _ => false,
    };
    ok.then(|| (hv, m.parse().unwrap_or(0)))
}

/// "9:30"·"09:30"·"930"·"14시" → `Some("HH:MM")`, 빈 값 → `Ok(None)`, 틀리면 Err(글)
pub fn parse_time(text: &str) -> Result<Option<String>, String> {
    let mut s = text.trim().replace('시', ":").replace(['분', ' '], "");
    if s.is_empty() {
        return Ok(None);
    }
    if s.ends_with(':') {
        s += "00";
    }
    if (3..=4).contains(&s.len()) && all_digits(&s) {
        let k = s.len() - 2;
        s = format!("{}:{}", &s[..k], &s[k..]);
    }
    match time_re(&s) {
        Some((h, m)) => Ok(Some(format!("{h:02}:{m:02}"))),
        None => Err(format!("시간 형식이 틀렸습니다(예 09:30): {text}")),
    }
}

/// 알람 값 다듬기 — 꺼져 있거나 틀리면 None. `{"on":true,"date":…,"time":…}`
pub fn norm(v: Option<&Value>) -> Option<Obj> {
    let v = v?.as_object().filter(|o| is_true(o, "on"))?;
    let mut out = Obj::new();
    out.insert("on".into(), json!(true));
    out.insert("date".into(), if strict_date(v.get("date")).is_some() { v["date"].clone() } else { Value::Null });
    let tm = parse_time(&v.get("time").map(|t| t.as_str().map(str::to_string).unwrap_or_else(|| t.to_string())).filter(|_| !v["time"].is_null()).unwrap_or_default()).ok().flatten();
    out.insert("time".into(), tm.map(jstr).unwrap_or(Value::Null));
    Some(out)
}

/// 할 일의 울릴 시각(알람이 없거나 날짜를 정할 수 없으면 None)
pub fn alarm_at(task: &Obj) -> Option<NaiveDateTime> {
    let a = norm(task.get(KEY))?;
    let d = strict_date(a.get("date")).or_else(|| date_of(task, "start")).or_else(|| date_of(task, "due"))?;
    let tm = match a.get("time").and_then(Value::as_str) {
        Some(t) => {
            let (h, m) = t.split_once(':')?;
            NaiveTime::from_hms_opt(h.parse().ok()?, m.parse().ok()?, 0)?
        }
        None => NaiveTime::from_hms_opt(9, 0, 0)?,
    };
    Some(d.and_time(tm))
}

pub fn key_of(at: NaiveDateTime) -> String {
    at.format("%Y-%m-%dT%H:%M").to_string()
}

fn parse_dt(v: Option<&Value>) -> Option<NaiveDateTime> {
    let s = v?.as_str()?;
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M")).ok()
}

/// 지금 울릴 알람 `[(할 일, 울릴 시각)]` — 울릴 시각 순. [10분 뒤 다시] 는 그 시각이 되면 다시.
pub fn due(tasks: &[Obj], board: &Obj, now: NaiveDateTime) -> Vec<(Obj, NaiveDateTime)> {
    let mut out = vec![];
    for t in tasks {
        if is_true(t, "deleted") || is_done(t, board) {
            continue;
        }
        let Some(at) = alarm_at(t) else { continue };
        let mut sn = parse_dt(t.get(SNOOZE_KEY));
        if sn.is_some() && t.get(SNOOZE_KEY) == t.get(SNOOZE_DONE_KEY) {
            sn = None; // 이미 울린 다시 알림(오래된 화면이 되살린 값)
        }
        if let Some(sn) = sn {
            if sn <= now {
                out.push((t.clone(), sn));
            }
            continue;
        }
        if at <= now && t.get(DONE_KEY).and_then(Value::as_str) != Some(key_of(at).as_str()) {
            out.push((t.clone(), at));
        }
    }
    out.sort_by_key(|x| x.1);
    out
}

/// (놓친 것, 지금 울릴 것) — 앱 시작(`started`)보다 `missed_grace` 더 전에 울렸어야 한 것은 놓친 알람
pub type Due = Vec<(Obj, NaiveDateTime)>;

pub fn split_missed(items: Due, started: NaiveDateTime) -> (Due, Due) {
    items.into_iter().partition(|x| x.1 < started - missed_grace())
}

/// 보였음 — 사본. 같은 시각 알람은 다시 울리지 않는다(다음 회차·날짜를 바꾸면 새로)
pub fn mark_shown(task: &Obj, at: NaiveDateTime) -> Obj {
    let mut t = task.clone();
    let base = alarm_at(task);
    t.insert(DONE_KEY.into(), jstr(key_of(base.unwrap_or(at))));
    if let Some(sn) = t.remove(SNOOZE_KEY) {
        t.insert(SNOOZE_DONE_KEY.into(), sn);
    }
    t
}

pub fn snooze(task: &Obj, now: NaiveDateTime, minutes: i64) -> Obj {
    let mut t = task.clone();
    let at = (now + Duration::minutes(minutes)).with_nanosecond(0).unwrap_or(now);
    t.insert(SNOOZE_KEY.into(), jstr(at.format("%Y-%m-%dT%H:%M:%S").to_string()));
    t.remove(SNOOZE_DONE_KEY);
    if let Some(base) = alarm_at(task) {
        t.insert(DONE_KEY.into(), jstr(key_of(base)));
    }
    t
}

/// [끄기] — 이번 알람만 끈다(알람 설정은 남겨 반복 다음 회차에 다시). 사본
pub fn turn_off(task: &Obj, now: NaiveDateTime) -> Obj {
    mark_shown(task, alarm_at(task).unwrap_or(now))
}

/// 편집 창 값 → (사본, 경고). 켜면 `{"on","date","time"}`, 끄면 알람 키를 뺀다.
pub fn set_alarm(task: &Obj, on: bool, date_text: &str, time_text: &str, today: NaiveDate) -> (Obj, String) {
    let mut t = task.clone();
    if !on {
        for k in [KEY, DONE_KEY, SNOOZE_KEY, SNOOZE_DONE_KEY] {
            t.remove(k);
        }
        return (t, String::new());
    }
    let mut d: Option<String> = None;
    if !date_text.trim().is_empty() {
        let (dd, w) = parse_date(date_text, today);
        match dd {
            Some(dd) if w.is_empty() => d = Some(iso_date(dd)),
            _ => return (task.clone(), if w.is_empty() { "알람 날짜 형식이 틀렸습니다".to_string() } else { w }),
        }
    }
    let tm = match parse_time(time_text) {
        Ok(v) => v,
        Err(e) => return (task.clone(), e),
    };
    let new = json!({"on": true, "date": d, "time": tm});
    if norm(t.get(KEY)).map(Value::Object) != Some(new.clone()) {
        t.remove(DONE_KEY);
        t.remove(SNOOZE_KEY);
    }
    t.insert(KEY.into(), new);
    if alarm_at(&t).is_none() {
        return (t, "날짜가 없어 울리지 않습니다 — 알람 날짜나 시작일·마감일을 정하세요".to_string());
    }
    (t, String::new())
}

pub fn describe(task: &Obj) -> String {
    if norm(task.get(KEY)).is_none() {
        return String::new();
    }
    match alarm_at(task) {
        Some(at) => format!("알람 {}", at.format("%m/%d %H:%M")),
        None => "알람(날짜 없음)".to_string(),
    }
}

// ════════════════════════════════════════════════════════════════════════
//  두 번 울리지 않게(1.6.0) — 울리기 전에 "차지"한다: 할 일 파일 잠금 안에서 최신 파일을 다시 읽어 아직 울리지 않았으면 `alarm_done` 을 적고 참.
//  먼저 차지한 쪽만 울린다. 차지 실패·예외면 울리지 않는다.
// ════════════════════════════════════════════════════════════════════════

/// 알람 하나를 차지 — 차지했으면 (`alarm_done` 을 적은 최신 할 일, 그 울릴 시각), 이미 누가 울렸으면 None. 잠금·쓰기 실패는 Err(울리지 않는다).
pub fn claim_due(store: &Store, task: &Obj, now: NaiveDateTime) -> Res<Option<(Obj, NaiveDateTime)>> {
    let tid = s_of(task, "id");
    if tid.is_empty() {
        return Ok(None);
    }
    let _l = super::fsio::lock(&store.task_path(tid))?;
    let Some(cur) = store.load_task(tid) else { return Ok(None) };
    let (board, _w) = store.load_board(false)?;
    let still: Vec<_> = due(std::slice::from_ref(&cur), &board, now).into_iter().filter(|x| s_of(&x.0, "id") == tid).collect();
    let Some(first) = still.first() else { return Ok(None) };
    let mut new = mark_shown(&cur, first.1);
    store.save_task(&mut new, now)?;
    Ok(Some((new, first.1)))
}

/// `[(할 일, 시각)]` 을 하나씩 차지해 차지한 것만 `[(최신 할 일, 최신 시각)]` 로 — 실패·예외는 뺀다(울리지 않음)
pub fn claim_items(store: &Store, items: &[(Obj, NaiveDateTime)], now: NaiveDateTime) -> Vec<(Obj, NaiveDateTime)> {
    items.iter().filter_map(|(t, _)| claim_due(store, t, now).ok().flatten()).collect()
}

/// 일반 저장 직전 — 디스크의 차지 표식을 오래된 화면 값이 지우지 않게 합친 사본. `alarm_done` 은 디스크 값이 지금 저장할 할 일의 울릴 시각과
/// 같을 때만(알람 시각을 바꿨으면 새 알람), `alarm_snooze_done` 은 지금 저장할 다시 알림 시각과 같을 때만 지킨다.
pub fn keep_marks(new: &Obj, disk: Option<&Obj>) -> Obj {
    let Some(disk) = disk else { return new.clone() };
    let mut t = new.clone();
    if let (Some(at), Some(dd)) = (alarm_at(&t), disk.get(DONE_KEY)) {
        if dd.as_str() == Some(key_of(at).as_str()) && t.get(DONE_KEY) != Some(dd) {
            t.insert(DONE_KEY.into(), dd.clone());
        }
    }
    if let Some(sd) = disk.get(SNOOZE_DONE_KEY) {
        if t.get(SNOOZE_KEY) == Some(sd) && t.get(SNOOZE_DONE_KEY) != Some(sd) {
            t.insert(SNOOZE_DONE_KEY.into(), sd.clone());
        }
    }
    t
}
