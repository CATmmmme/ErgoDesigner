//! 날짜 — 원본 core/todo.py 의 `strict_date`·`parse_date`·`week_bounds`·`month_grid`·`span_of`·`shift_dates` 등.
//! 날짜 범위는 파이썬 `date` 와 같게 0001-01-01 ~ 9999-12-31 로 본다.

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, TimeZone};
use serde_json::Value;

use super::{jstr, Obj};

pub const PLUS_DAYS_MAX: i64 = 36500;

/// 범위 안의 날짜만(연 1~9999)
pub fn ymd(y: i32, m: u32, d: u32) -> Option<NaiveDate> {
    if !(1..=9999).contains(&y) {
        return None;
    }
    NaiveDate::from_ymd_opt(y, m, d)
}

/// 날짜 + 일수 — 범위를 넘으면 None(원본 `OverflowError`)
pub fn add_days(d: NaiveDate, days: i64) -> Option<NaiveDate> {
    let r = d.checked_add_signed(Duration::try_days(days)?)?;
    if (1..=9999).contains(&r.year()) {
        Some(r)
    } else {
        None
    }
}

/// 저장 포맷의 `"YYYY-MM-DD"` 만 받는다(파이썬 `^…$` 처럼 끝 줄바꿈 하나는 허용). 아니면 None.
pub fn strict_date_str(s: &str) -> Option<NaiveDate> {
    let s = s.strip_suffix('\n').unwrap_or(s);
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    if !b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit()) {
        return None;
    }
    ymd(s[0..4].parse().ok()?, s[5..7].parse().ok()?, s[8..10].parse().ok()?)
}

pub fn strict_date(v: Option<&Value>) -> Option<NaiveDate> {
    v.and_then(Value::as_str).and_then(strict_date_str)
}

/// 할 일의 키(`start`·`due` 등)를 날짜로
pub fn date_of(o: &Obj, k: &str) -> Option<NaiveDate> {
    strict_date(o.get(k))
}

pub fn iso_date(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

pub fn iso_date_v(d: Option<NaiveDate>) -> Value {
    d.map(|d| jstr(iso_date(d))).unwrap_or(Value::Null)
}

pub fn iso_now(now: NaiveDateTime) -> String {
    now.format("%Y-%m-%dT%H:%M:%S").to_string()
}

/// `created`/`updated`/`done_at` 시각 문자열 → 시각 또는 None(원본 `datetime.fromisoformat`). 시간대가 붙은 값은 이 PC 시각으로 바꾼다.
pub fn parse_stamp(v: Option<&Value>) -> Option<NaiveDateTime> {
    let s = v?.as_str()?;
    if s.is_empty() {
        return None;
    }
    parse_iso(s)
}

pub fn parse_iso(s: &str) -> Option<NaiveDateTime> {
    for f in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M"] {
        if let Ok(t) = NaiveDateTime::parse_from_str(s, f) {
            return Some(t);
        }
    }
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return d.and_hms_opt(0, 0, 0);
    }
    let z = s.replace(' ', "T");
    if let Ok(t) = chrono::DateTime::parse_from_rfc3339(&z) {
        return Some(chrono::Local.from_utc_datetime(&t.naive_utc()).naive_local());
    }
    None
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// 사람이 친 날짜 → `(날짜 또는 None, 경고문)`. 예외 없음.
/// 받는 형식: `YYYY-MM-DD` · `YYYY.M.D` · `YYYY/M/D` · `M/D` · `M-D`(올해) · `오늘` · `내일` · `모레` · `+N`(N일 뒤) · 빈칸(=None, 경고 없음).
pub fn parse_date(text: &str, today: NaiveDate) -> (Option<NaiveDate>, String) {
    let s = text.trim();
    if s.is_empty() {
        return (None, String::new());
    }
    let bad = format!("날짜 형식을 알 수 없습니다: '{s}' (예: 2026-09-12 · 9/12 · 내일 · +3)");
    let rel = match s {
        "오늘" => Some(0),
        "내일" => Some(1),
        "모레" => Some(2),
        _ => None,
    };
    if let Some(n) = rel {
        return match add_days(today, n) {
            Some(d) => (Some(d), String::new()),
            None => (None, bad),
        };
    }
    if let Some(rest) = s.strip_prefix('+') {
        if digits(rest) && rest.len() <= 6 {
            let n: i64 = rest.parse().unwrap_or(0);
            if n > PLUS_DAYS_MAX {
                return (None, format!("'+N' 은 {PLUS_DAYS_MAX} 일까지만 받습니다: '{s}'"));
            }
            return match add_days(today, n) {
                Some(d) => (Some(d), String::new()),
                None => (None, bad),
            };
        }
    }
    // ([0-9]{4})([-./])([0-9]{1,2})\2([0-9]{1,2})\.?
    if s.len() >= 8 && s.get(..4).is_some_and(digits) {
        let sep = s.as_bytes()[4] as char;
        if matches!(sep, '-' | '.' | '/') {
            let rest = &s[5..];
            for ml in [2usize, 1] {
                if rest.len() <= ml || !rest.is_char_boundary(ml) || !digits(&rest[..ml]) || rest.as_bytes()[ml] as char != sep {
                    continue;
                }
                let tail = &rest[ml + 1..];
                for dl in [2usize, 1] {
                    if tail.len() < dl || !tail.is_char_boundary(dl) || !digits(&tail[..dl]) {
                        continue;
                    }
                    let after = &tail[dl..];
                    if after.is_empty() || after == "." {
                        if sep != '.' && s.ends_with('.') {
                            return (None, bad);
                        }
                        let (y, m, d): (i32, u32, u32) = (s[..4].parse().unwrap_or(0), rest[..ml].parse().unwrap_or(0), tail[..dl].parse().unwrap_or(0));
                        return match ymd(y, m, d) {
                            Some(d) => (Some(d), String::new()),
                            None => (None, format!("없는 날짜입니다: '{s}'")),
                        };
                    }
                }
            }
        }
    }
    // ([0-9]{1,2})[/-]([0-9]{1,2})
    if let Some(i) = s.find(['/', '-']) {
        let (a, b) = (&s[..i], &s[i + 1..]);
        if (1..=2).contains(&a.len()) && (1..=2).contains(&b.len()) && digits(a) && digits(b) {
            return match ymd(today.year(), a.parse().unwrap_or(0), b.parse().unwrap_or(0)) {
                Some(d) => (Some(d), String::new()),
                None => (None, format!("없는 날짜입니다: '{s}'")),
            };
        }
    }
    (None, bad)
}

pub fn fmt_md(d: NaiveDate) -> String {
    format!("{}/{}", d.month(), d.day())
}

/// 카드·목록에 쓰는 짧은 날짜: `M/D` 또는 `M/D–M/D`. 없으면 빈 글자.
pub fn fmt_span(task: &Obj) -> String {
    let (st, du) = (date_of(task, "start"), date_of(task, "due"));
    match (st, du) {
        (Some(s), Some(d)) => {
            if s == d {
                fmt_md(d)
            } else {
                format!("{}–{}", fmt_md(s), fmt_md(d))
            }
        }
        (None, Some(d)) => fmt_md(d),
        (Some(s), None) => format!("{}~", fmt_md(s)),
        _ => String::new(),
    }
}

/// 요일 번호(월=0 … 일=6)
pub fn weekday(d: NaiveDate) -> i64 {
    d.weekday().num_days_from_monday() as i64
}

/// `d` 가 속한 주의 (시작일, 끝일)
pub fn week_bounds(d: NaiveDate, week_start: &str) -> (NaiveDate, NaiveDate) {
    let back = if week_start == "sun" { (weekday(d) + 1) % 7 } else { weekday(d) };
    let s = add_days(d, -back).unwrap_or(d);
    (s, add_days(s, 6).unwrap_or(s))
}

/// 그 달을 덮는 주(7일짜리)의 목록. **5주 또는 6주**(4주로 딱 떨어지는 달은 다음 주를 한 줄 더 붙인다).
pub fn month_grid(year: i32, month: u32, week_start: &str) -> Vec<Vec<NaiveDate>> {
    let first = ymd(year, month, 1).unwrap_or_else(|| NaiveDate::from_ymd_opt(2000, 1, 1).unwrap());
    let nxt = if month == 12 { ymd(year + 1, 1, 1) } else { ymd(year, month + 1, 1) };
    let last = nxt.and_then(|n| add_days(n, -1)).unwrap_or(first);
    let (s, _) = week_bounds(first, week_start);
    let (_, e) = week_bounds(last, week_start);
    let n = (((e - s).num_days() + 1) / 7).max(5);
    (0..n).map(|w| (0..7).filter_map(|i| add_days(s, 7 * w + i)).collect()).collect()
}

/// `(시작, 끝)` — 둘 다 있으면 그대로(거꾸로면 바로잡아), 하나만 있으면 그 하루, 둘 다 없으면 None
pub fn span_of(task: &Obj) -> Option<(NaiveDate, NaiveDate)> {
    let (st, du) = (date_of(task, "start"), date_of(task, "due"));
    match (st, du) {
        (Some(s), Some(d)) => Some(if s <= d { (s, d) } else { (d, s) }),
        (None, Some(d)) => Some((d, d)),
        (Some(s), None) => Some((s, s)),
        _ => None,
    }
}

/// 시작·마감을 같은 일수만큼 옮긴 **사본**(기간 유지). 한쪽만 있으면 그쪽만.
pub fn shift_dates(task: &Obj, days: i64) -> Obj {
    let mut t = task.clone();
    for k in ["start", "due"] {
        if let Some(d) = date_of(&t, k) {
            if let Some(n) = add_days(d, days) {
                t.insert(k.to_string(), jstr(iso_date(n)));
            }
        }
    }
    t
}

/// 달 이동 — (연, 월)에서 n 달
pub fn month_step(ym: (i32, i32), n: i32) -> (i32, i32) {
    let (mut y, mut m) = (ym.0, ym.1 + n);
    y += (m - 1).div_euclid(12);
    m = (m - 1).rem_euclid(12) + 1;
    (y, m)
}

pub fn last_day(y: i32, m: u32) -> u32 {
    let nxt = if m == 12 { NaiveDate::from_ymd_opt(y + 1, 1, 1) } else { NaiveDate::from_ymd_opt(y, m + 1, 1) };
    nxt.and_then(|d| d.pred_opt()).map(|d| d.day()).unwrap_or(28)
}
