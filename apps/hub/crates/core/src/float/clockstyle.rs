//! 시계 모양·표시 설정(원본 core/clockstyle.py, 1.6.0 — 사용자 결정 2026-10-02 할 일 관리 시계 ①~⑤). 화면 없는 부분.
//! 크기는 연속 배율(`SCALE_MIN`~`SCALE_MAX`, `SCALE_STEP` 단위). 옛 3단계 값("small"·"normal"·"large")은 `SCALE_OF` 로 옮긴다.
//! 모든 시계(할 일 탭 시계·바탕화면 시계 위젯)가 같이 쓰는 모양 = 설정 `clock` 섹션 `style`.

use chrono::{Datelike, NaiveDateTime, Timelike};
use serde_json::{json, Map, Value};

use crate::settings;
use crate::tools::todo::{alarm as AL, board::is_done, dates::strict_date, Obj};

pub const SECTION: &str = "clock";
pub const STYLE_KEY: &str = "style";
pub const SCALE_OF: [(&str, f64); 3] = [("small", 0.7), ("normal", 1.0), ("large", 1.5)];
/// [사용자 2026-10-02] 연속 크기 범위·한 번에 바뀌는 양
pub const SCALE_MIN: f64 = 0.5;
pub const SCALE_MAX: f64 = 3.0;
pub const SCALE_STEP: f64 = 0.1;
pub const FONTS: [&str; 3] = ["title", "normal", "mono"];
pub const FONT_LABEL: [(&str, &str); 3] = [("title", "제목 글꼴"), ("normal", "본문 글꼴"), ("mono", "고정폭 글꼴")];
pub const TICKS: [&str; 4] = ["12", "4", "60", "none"];
pub const TICK_LABEL: [(&str, &str); 4] = [("12", "눈금 12개"), ("4", "눈금 4개(3·6·9·12)"), ("60", "눈금 60개(분)"), ("none", "눈금 없음")];
pub const HANDS: [&str; 3] = ["thin", "normal", "thick"];
pub const HAND_LABEL: [(&str, &str); 3] = [("thin", "바늘 가늘게"), ("normal", "바늘 보통"), ("thick", "바늘 굵게")];
pub const HAND_K: [(&str, f64); 3] = [("thin", 0.6), ("normal", 1.0), ("thick", 1.6)];
pub const ROUND_MAX: i64 = 30;
/// 바탕 진하기의 아래 끝(`bg_alpha` 는 이보다 옅어지지 않는다)
pub const ALPHA_MIN: f64 = 0.2;
/// 표시 항목(켜고 끄는 것) — 원본 SHOW_KEYS 순서 그대로(바탕화면 시계 메뉴 번호가 이 순서)
pub const SHOW_KEYS: [(&str, &str); 6] = [
    ("seconds", "초 보이기"),
    ("date", "날짜 보이기"),
    ("weekday", "요일 보이기"),
    ("hour24", "24시간제"),
    ("ampm", "오전/오후 보이기"),
    ("show_next", "다음 할 일·알람 보이기"),
];
pub const WEEKDAY: [&str; 7] = ["월", "화", "수", "목", "금", "토", "일"];

/// 파이썬 `round()`(가장 가까운 짝수로 — 은행가 반올림). 원본이 `round(x / STEP)`·`round(.., 2)` 를 써서 같은 값이 나오게 한다
fn pyround(x: f64) -> f64 {
    x.round_ties_even()
}

fn num_of(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Number(n)) => n.as_f64().filter(|f| f.is_finite()),
        _ => None,
    }
}

fn scale_of(name: &str) -> Option<f64> {
    SCALE_OF.iter().find(|(k, _)| *k == name).map(|x| x.1)
}

/// 배율 다듬기 — 숫자면 범위 안 `SCALE_STEP` 단위로, 옛 단계 이름이면 그 배율, 아니면 `default` — 원본 `norm_scale`
pub fn norm_scale(v: Option<&Value>, default: f64) -> f64 {
    if let Some(Value::String(s)) = v {
        if let Some(x) = scale_of(s) {
            return x;
        }
    }
    let Some(f) = num_of(v) else { return default };
    let f = f.clamp(SCALE_MIN, SCALE_MAX);
    pyround(pyround(f / SCALE_STEP) * SCALE_STEP * 100.0) / 100.0
}

/// 한 단계 크게(1)·작게(-1) — 끝에서 멈춘다(돌아가지 않는다) — 원본 `scale_step`
pub fn scale_step(scale: f64, delta: i64) -> f64 {
    let cur = norm_scale(Some(&json!(scale)), 1.0);
    norm_scale(Some(&json!(cur + delta as f64 * SCALE_STEP)), 1.0)
}

/// 배율에 가장 가까운 옛 단계 이름(저장 호환·표시) — 원본 `size_name`(같은 거리면 이름순)
pub fn size_name(scale: f64) -> &'static str {
    let s = norm_scale(Some(&json!(scale)), 1.0);
    let mut best = SCALE_OF[0];
    for c in SCALE_OF {
        let (dc, db) = ((c.1 - s).abs(), (best.1 - s).abs());
        if dc < db || (dc == db && c.0 < best.0) {
            best = c;
        }
    }
    best.0
}

pub fn scale_label(scale: f64) -> String {
    format!("{}%", pyround(norm_scale(Some(&json!(scale)), 1.0) * 100.0) as i64)
}

/// 시계 모양 — 원본 STYLE_DEFAULT 와 같은 키 순서
#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    pub seconds: bool,
    pub date: bool,
    pub weekday: bool,
    pub hour24: bool,
    pub ampm: bool,
    pub font: String,
    pub bold: bool,
    pub ticks: String,
    pub hands: String,
    pub rounding: i64,
    pub bg_alpha: f64,
    pub show_next: bool,
}

impl Default for Style {
    fn default() -> Style {
        Style { seconds: true, date: true, weekday: true, hour24: false, ampm: true, font: "title".into(), bold: false, ticks: "12".into(), hands: "normal".into(), rounding: 8, bg_alpha: 1.0, show_next: false }
    }
}

impl Style {
    pub fn to_value(&self) -> Value {
        json!({"seconds": self.seconds, "date": self.date, "weekday": self.weekday, "hour24": self.hour24, "ampm": self.ampm, "font": self.font, "bold": self.bold,
            "ticks": self.ticks, "hands": self.hands, "rounding": self.rounding, "bg_alpha": self.bg_alpha, "show_next": self.show_next})
    }

    fn flag_mut(&mut self, k: &str) -> Option<&mut bool> {
        Some(match k {
            "seconds" => &mut self.seconds,
            "date" => &mut self.date,
            "weekday" => &mut self.weekday,
            "hour24" => &mut self.hour24,
            "ampm" => &mut self.ampm,
            "bold" => &mut self.bold,
            "show_next" => &mut self.show_next,
            _ => return None,
        })
    }
}

/// 저장된 값 → 모양(틀린 값은 기본값) — 원본 `norm_style`
pub fn norm_style(v: Option<&Value>) -> Style {
    let mut out = Style::default();
    let empty = Map::new();
    let v = v.and_then(Value::as_object).unwrap_or(&empty);
    for k in ["seconds", "date", "weekday", "hour24", "ampm", "bold", "show_next"] {
        if let Some(Value::Bool(b)) = v.get(k) {
            if let Some(f) = out.flag_mut(k) {
                *f = *b;
            }
        }
    }
    if let Some(f) = v.get("font").and_then(Value::as_str).filter(|f| FONTS.contains(f)) {
        out.font = f.to_string();
    }
    if let Some(t) = v.get("ticks").and_then(Value::as_str).filter(|t| TICKS.contains(t)) {
        out.ticks = t.to_string();
    }
    if let Some(h) = v.get("hands").and_then(Value::as_str).filter(|h| HANDS.contains(h)) {
        out.hands = h.to_string();
    }
    if let Some(r) = num_of(v.get("rounding")) {
        out.rounding = r.clamp(0.0, ROUND_MAX as f64) as i64;
    }
    if let Some(a) = num_of(v.get("bg_alpha")) {
        out.bg_alpha = pyround(a.clamp(ALPHA_MIN, 1.0) * 100.0) / 100.0;
    }
    out
}

/// 설정 파일에서 모양 읽기 — 원본 `load_style`
pub fn load_style(path: Option<&std::path::Path>) -> Style {
    let sec = settings::get_section(SECTION, path);
    norm_style(sec.get(STYLE_KEY))
}

/// 모양 값을 얹어 저장(잠금 안 최신 파일) → 저장한 모양 — 원본 `save_style`. 모르는 키는 무시한다
pub fn save_style(values: &Value, path: Option<&std::path::Path>) -> Result<Style, settings::Error> {
    let mut out = Style::default();
    settings::modify(
        |data| {
            let Some(root) = data.as_object_mut() else { return };
            let sec = root.entry(SECTION).or_insert_with(|| json!({}));
            if !sec.is_object() {
                *sec = json!({});
            }
            let Some(sec) = sec.as_object_mut() else { return };
            let mut cur = norm_style(sec.get(STYLE_KEY)).to_value();
            if let (Some(c), Some(v)) = (cur.as_object_mut(), values.as_object()) {
                for (k, x) in v {
                    if c.contains_key(k) {
                        c.insert(k.clone(), x.clone());
                    }
                }
            }
            out = norm_style(Some(&cur));
            sec.insert(STYLE_KEY.into(), out.to_value());
        },
        path,
    )?;
    Ok(out)
}

/// 표시 항목 하나 켜고 끄기(사본) — 원본 `toggle`
pub fn toggle(style: &Style, key: &str) -> Style {
    let mut st = style.clone();
    if let Some(f) = st.flag_mut(key) {
        *f = !*f;
    }
    st
}

/// 디지털 시각 — 24시간제면 `14:05:09`, 아니면 `오후 2:05:09`(오전/오후를 끄면 `2:05:09`). 초를 끄면 뺀다 — 원본 `time_text`
pub fn time_text(now: NaiveDateTime, st: &Style) -> String {
    let mut s = if st.hour24 { format!("{:02}:{:02}", now.hour(), now.minute()) } else { format!("{}:{:02}", if now.hour().is_multiple_of(12) { 12 } else { now.hour() % 12 }, now.minute()) };
    if st.seconds {
        s += &format!(":{:02}", now.second());
    }
    if !st.hour24 && st.ampm {
        s = format!("{}{s}", if now.hour() < 12 { "오전 " } else { "오후 " });
    }
    s
}

/// 날짜 줄 — `2026년 10월 2일 금요일`(날짜·요일을 끄면 그만큼 뺀다, 둘 다 끄면 빈 글자) — 원본 `date_text`
pub fn date_text(now: NaiveDateTime, st: &Style) -> String {
    let mut parts = vec![];
    if st.date {
        parts.push(format!("{}년 {}월 {}일", now.year(), now.month(), now.day()));
    }
    if st.weekday {
        parts.push(format!("{}요일", WEEKDAY[now.weekday().num_days_from_monday() as usize]));
    }
    parts.join(" ")
}

/// 아날로그 옆 글자 두 줄 (날짜, 요일) — 끈 것은 빈 글자 — 원본 `analog_lines`
pub fn analog_lines(now: NaiveDateTime, st: &Style) -> (String, String) {
    (
        if st.date { now.format("%Y-%m-%d").to_string() } else { String::new() },
        if st.weekday { format!("{}요일", WEEKDAY[now.weekday().num_days_from_monday() as usize]) } else { String::new() },
    )
}

/// 아날로그 지름(글자 높이 배) — 원본 ui/clock.py `CLOCK_ANALOG_EM`
pub const CLOCK_ANALOG_EM: [(&str, f64); 3] = [("small", 2.0), ("normal", 2.9), ("large", 4.4)];

/// 바늘 끝 좌표 — 12시가 위(화면 y 는 아래로 커진다). 원본 ui/clock.py `clock_hands`
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hands {
    pub hour: (f64, f64),
    pub minute: (f64, f64),
    pub second: (f64, f64),
}

pub fn clock_hands(now: NaiveDateTime, cx: f64, cy: f64, r: f64) -> Hands {
    let sec = now.second() as f64;
    let mnt = now.minute() as f64 + sec / 60.0;
    let hr = (now.hour() % 12) as f64 + mnt / 60.0;
    let tip = |frac: f64, length: f64| {
        let a = frac * 2.0 * std::f64::consts::PI;
        (cx + a.sin() * r * length, cy - a.cos() * r * length)
    };
    Hands { hour: tip(hr / 12.0, 0.52), minute: tip(mnt / 60.0, 0.78), second: tip(sec / 60.0, 0.86) }
}

/// 디지털 시각 글자 크기(px) — 글꼴과 상관없이 배율만으로 정한다(옛 3단계 배율은 옛 크기: 작게 = 본문 크기, 보통 = 제목 크기, 크게 = 제목 1.6배). 원본 ui/clock.py `digital_px`
pub fn digital_px(scale: Option<&Value>, title_px: f64, normal_px: f64) -> f64 {
    let s = norm_scale(scale, 1.0);
    match SCALE_OF.iter().find(|(_, v)| (v - s).abs() < 1e-6).map(|x| x.0) {
        Some("small") => normal_px,
        Some("large") => title_px * 1.6,
        Some(_) => title_px,
        None => title_px * s,
    }
}

/// 글꼴 `role` 을 몇 배로 쓸지 — `None` = 그 글꼴 그대로, `Some(0.0)` = 기본 글꼴(옛 '작게' 제목). `role_px` = 역할별 기준 px. 원본 ui/clock.py `digital_font_k`
pub fn digital_font_k(role: &str, scale: Option<&Value>, role_px: &[(&str, f64)]) -> Option<f64> {
    let s = norm_scale(scale, 1.0);
    if role == "title" && (s - scale_of("small").unwrap_or(0.7)).abs() < 1e-6 {
        return Some(0.0);
    }
    let px = |r: &str| role_px.iter().find(|x| x.0 == r).map(|x| x.1);
    let base = px(role).or_else(|| px("title")).unwrap_or(1.0);
    let k = (digital_px(scale, px("title").unwrap_or(base), px("normal").unwrap_or(base)) / base * 1000.0).round() / 1000.0;
    if (k - 1.0).abs() < 1e-3 {
        None
    } else {
        Some(k)
    }
}

/// 아날로그 시계 지름(px) — 배율 × 글자 높이 `em`(옛 3단계 배율이면 그 단계 지름 그대로). 원본 ui/clock.py `Clock.size`
pub fn analog_px(scale: f64, em: f64) -> i64 {
    let s = norm_scale(Some(&json!(scale)), 1.0);
    let em_k = match SCALE_OF.iter().find(|(_, v)| (v - s).abs() < 1e-6) {
        Some((k, _)) => CLOCK_ANALOG_EM.iter().find(|x| x.0 == *k).map_or(2.9, |x| x.1),
        None => 2.9 * s,
    };
    ((em * em_k) as i64).max(28)
}

/// 눈금 `[(번호, 전체 수, 굵은 눈금인가)]` — 60 이면 5분마다 굵게 — 원본 `tick_marks`
pub fn tick_marks(kind: &str) -> Vec<(u32, u32, bool)> {
    match kind {
        "none" => vec![],
        "4" => (0..4).map(|i| (i, 4, true)).collect(),
        "60" => (0..60).map(|i| (i, 60, i % 5 == 0)).collect(),
        _ => (0..12).map(|i| (i, 12, i % 3 == 0)).collect(),
    }
}

/// 알림 연동 한 줄 — 가장 가까운 알람 시각과 오늘·이후 첫 할 일. 없으면 빈 글자. 예: `알람 14:00 회의 준비`(오늘이면 시각만, 다른 날이면 `10/03 09:00`) — 원본 `next_line`
pub fn next_line(tasks: &[Obj], board: &Obj, now: NaiveDateTime) -> String {
    let flag = |t: &Obj, k: &str| t.get(k).is_some_and(crate::py::truthy);
    let title = |t: &Obj| t.get("title").and_then(Value::as_str).unwrap_or("").to_string();
    let floor = now.with_second(0).and_then(|n| n.with_nanosecond(0)).unwrap_or(now);
    let mut best: Option<(NaiveDateTime, String)> = None;
    for t in tasks {
        if flag(t, "deleted") || is_done(t, board) {
            continue;
        }
        let Some(at) = AL::alarm_at(t) else { continue };
        if at < floor || t.get(AL::DONE_KEY).and_then(Value::as_str) == Some(AL::key_of(at).as_str()) {
            continue;
        }
        if best.as_ref().is_none_or(|b| at < b.0) {
            best = Some((at, title(t)));
        }
    }
    if let Some((at, ti)) = best {
        let when = if at.date() == now.date() { at.format("%H:%M").to_string() } else { at.format("%m/%d %H:%M").to_string() };
        return format!("알람 {when} {ti}");
    }
    let mut due: Vec<(chrono::NaiveDate, String)> = vec![];
    for t in tasks {
        if flag(t, "deleted") || is_done(t, board) {
            continue;
        }
        if let Some(d) = strict_date(t.get("due")).filter(|d| *d >= now.date()) {
            due.push((d, title(t)));
        }
    }
    match due.into_iter().min() {
        Some((d, ti)) => format!("다음 할 일 {} {ti}", if d == now.date() { "오늘".to_string() } else { d.format("%m/%d").to_string() }),
        None => String::new(),
    }
}
