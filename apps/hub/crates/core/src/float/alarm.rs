//! 할 일 알람 서비스의 규칙(원본 ui/alarm_ui.py `AlarmService` 의 `check`·`snooze`·`turn_off` 와 ui/desk_clock.py `alarm_text`) — 울릴 알람을 찾아 차지하고 창에 보일 줄을 만든다.
//! 알람 계산(`due`·`claim_items`·`snooze`·`turn_off`)은 `tools::todo::alarm`(W7)이 이미 옮겼다 — 여기는 그것을 부르는 서비스 틀이다.
//! 원본은 앱(`AlarmService`)과 바탕화면 시계 위젯(`alarm_tick`)이 둘 다 돌아 "런처가 꺼져 있을 때만 위젯이 울린다"(`widget_should_ring`)를 두었다 — 이 판은 프로세스가 하나라
//! 서비스가 하나(시계 창이 따로 울리지 않는다).

use chrono::NaiveDateTime;
use serde_json::{json, Value};

use super::breaks::{self, Item};
use crate::tools::todo::alarm as AL;
use crate::tools::todo::store::Store;
use crate::tools::todo::Obj;

/// 앱이 할 일을 보는 주기(초) — 원본 `alarm_ui.POLL_SEC`
pub const POLL_SEC: f64 = 20.0;
/// 쉬는 시간을 보는 주기(초) — 원본 `breaks_ui.POLL_SEC`
pub const BREAK_POLL_SEC: f64 = 15.0;

/// 창에 보일 한 줄 — 원본 `(할 일 id, 제목, 시각)`
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: String,
    pub title: String,
    pub at: NaiveDateTime,
}

impl Row {
    pub fn to_value(&self) -> Value {
        json!({"id": self.id, "title": self.title, "at": self.at.format("%Y-%m-%dT%H:%M:%S").to_string(), "text": self.at.format("%m/%d %H:%M").to_string()})
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Live,
    Missed,
}

/// 한 번 본 결과 — 원본 `_present(kind, items)` 에 넘기던 것. 놓친 것과 지금 것이 같이 있으면 창 하나로(놓친 것 먼저)
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub kind: Kind,
    pub rows: Vec<Row>,
}

pub struct Service {
    pub started: NaiveDateTime,
    first: bool,
}

fn rows_of(items: &[(Obj, NaiveDateTime)]) -> Vec<Row> {
    items.iter().map(|(t, at)| Row { id: t.get("id").and_then(Value::as_str).unwrap_or("").to_string(), title: t.get("title").and_then(Value::as_str).unwrap_or("").to_string(), at: *at }).collect()
}

impl Service {
    pub fn new(started: NaiveDateTime) -> Service {
        Service { started, first: true }
    }

    /// 울릴 알람을 찾아 차지하고(`alarm_done` 을 적는다) 보일 줄을 돌려준다 — 원본 `check`. 앱을 켜기 전에 이미 지난 알람은 처음 한 번만 "놓친 알람"
    pub fn check(&mut self, store: &Store, now: NaiveDateTime) -> Result<Option<Shown>, String> {
        let (board, _w) = store.load_board(false).map_err(|e| e.to_string())?;
        let (tasks, _w2) = store.load_tasks(Some(&board));
        let items = AL::due(&tasks, &board, now);
        let (missed, live) = if self.first { AL::split_missed(items, self.started) } else { (vec![], items) };
        self.first = false;
        // 1.6.0 — 차지한 것만 울린다(두 번 울리지 않게). 차지 실패·예외(잠금 시간 초과 등)면 울리지 않고, 울리는 내용은 차지한 최신 할 일·시각
        let missed_ids: Vec<String> = missed.iter().filter_map(|(t, _)| t.get("id").and_then(Value::as_str).map(str::to_string)).collect();
        let all: Vec<(Obj, NaiveDateTime)> = missed.into_iter().chain(live).collect();
        let got = AL::claim_items(store, &all, now);
        let (m, l): (Vec<_>, Vec<_>) = got.into_iter().partition(|(t, _)| t.get("id").and_then(Value::as_str).is_some_and(|i| missed_ids.iter().any(|x| x == i)));
        if !m.is_empty() {
            return Ok(Some(Shown { kind: Kind::Missed, rows: rows_of(&m.into_iter().chain(l).collect::<Vec<_>>()) }));
        }
        if !l.is_empty() {
            return Ok(Some(Shown { kind: Kind::Live, rows: rows_of(&l) }));
        }
        Ok(None)
    }
}

/// [10분 뒤 다시] — 원본 `AlarmService.snooze`. 할 일이 없어졌으면 false
pub fn snooze(store: &Store, tid: &str, now: NaiveDateTime) -> Result<bool, String> {
    let Some(t) = store.load_task(tid) else { return Ok(false) };
    let mut t = AL::snooze(&t, now, AL::SNOOZE_MIN);
    store.save_task(&mut t, now).map(|_| true).map_err(|e| format!("알람 다시 알림 저장 실패 — {e}"))
}

/// [끄기] — 이번 알람만(반복 다음 회차는 다시) — 원본 `AlarmService.turn_off`
pub fn turn_off(store: &Store, tid: &str, now: NaiveDateTime) -> Result<bool, String> {
    let Some(t) = store.load_task(tid) else { return Ok(false) };
    let mut t = AL::turn_off(&t, now);
    store.save_task(&mut t, now).map(|_| true).map_err(|e| format!("알람 끄기 저장 실패 — {e}"))
}

/// 알람 소리 — 원본 ui/desk_clock.py `ctypes.windll.user32.MessageBeep(0x40)`(MB_ICONASTERISK). 그 밖 소리는 원본에 없다
pub const BEEP_ASTERISK: u32 = 0x40;

/// 소리 내는 쪽(윈도 `MessageBeep` — src-tauri 가 `cfg(windows)` 로 채운다). 시험은 가짜로 어떤 값을 냈는지만 본다
pub trait Beeper {
    fn beep(&mut self, kind: u32);
}

/// 알람 창을 띄울 때 한 번 소리를 낸다
pub fn ring(b: &mut dyn Beeper) {
    b.beep(BEEP_ASTERISK);
}

/// 알림 창 제목 — 원본 `AlarmWindow`
pub fn window_title(kind: Kind) -> &'static str {
    match kind {
        Kind::Missed => "놓친 알람",
        Kind::Live => "할 일 알람",
    }
}

/// 놓친 알람 안내 글(원본 `AlarmWindow`)
pub const MISSED_NOTE: &str = "앱이 꺼져 있던 사이 지난 알람이 있습니다(지금 울리는 것도 함께).";

/// 쉬는 시간 알림 한 건 — 원본 `BreakService.shown` 의 `(종류, 이름, "HH:MM")` 과 창에 보일 `(제목, 글)`
#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub kind: breaks::Kind,
    pub name: String,
    pub hm: String,
    pub title: String,
    pub text: String,
}

/// 쉬는 시간 시작·끝 알림 서비스의 규칙(원본 ui/breaks_ui.py `BreakService.check`) — 앱을 켜기 전에 지난 것은 알리지 않는다(`last` = 켠 시각)
pub struct BreakService {
    pub last: NaiveDateTime,
}

impl BreakService {
    pub fn new(now: NaiveDateTime) -> BreakService {
        BreakService { last: now }
    }

    /// 지난 시작·끝 중 `notify` 를 켠 것 — `notify` 가 꺼진 항목은 건너뛴다. 이름이 비면 "쉬는 시간"
    pub fn check(&mut self, items: &[Item], now: NaiveDateTime) -> Vec<Notice> {
        let evs = breaks::events(items, self.last, now);
        self.last = now;
        let mut out = vec![];
        for (kind, it, at) in evs {
            if !it.get("notify").and_then(Value::as_bool).unwrap_or(true) {
                continue;
            }
            let name = match it.get("name").and_then(Value::as_str) {
                Some(n) if !n.is_empty() => n.to_string(),
                _ => "쉬는 시간".to_string(),
            };
            let (title, text) = breaks::notice_text(kind, &it);
            out.push(Notice { kind, name, hm: at.format("%H:%M").to_string(), title, text });
        }
        out
    }
}
