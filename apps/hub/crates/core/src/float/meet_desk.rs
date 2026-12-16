//! 바탕화면 회의 창의 규칙(원본 ui/meeting_desk.py 의 `restore_on_start`·`should_close`·`DeskState`·`grip_pos`) — 화면 없이 시험할 수 있다.
//! 창이 바꾼 `desk` 하위 값만 저장해(L170-7) 앱이 따로 바꾼 값(내림·다른 자리)을 덮지 않는다. 저장 못 하면 닫지 않고 `RETRY_SEC` 뒤 다시 저장한다(1.8.0 검증 A1).

use std::collections::BTreeSet;

use chrono::NaiveDateTime;
use serde_json::Value;

use crate::tools::todo::schedule::ItemStore;
use crate::py::truthy;
use crate::tools::todo::Obj;

/// 창이 회의 파일을 다시 읽는 주기(초) — 원본 `POLL_SEC`
pub const POLL_SEC: f64 = 2.0;
/// 저장이 실패했을 때 다시 해 보는 간격(초) — 원본 `RETRY_SEC`
pub const RETRY_SEC: f64 = 3.0;
/// 크기 손잡이 `◢` 를 창 오른쪽 아래에서 안으로 들이는 px — 원본 `GRIP_INSET`
pub const GRIP_INSET: i64 = 6;

/// 회의 저장소의 `save_desk` — 시험이 실패를 흉내 낼 수 있게 갈랐다
pub trait DeskStore {
    fn save_desk(&self, mid: &str, changes: &Obj, now: NaiveDateTime) -> Result<Option<Obj>, String>;
}

impl DeskStore for ItemStore {
    fn save_desk(&self, mid: &str, changes: &Obj, now: NaiveDateTime) -> Result<Option<Obj>, String> {
        ItemStore::save_desk(self, mid, changes, now).map_err(|e| e.to_string())
    }
}

fn desk_on(m: &Obj) -> bool {
    m.get("desk").and_then(|d| d.get("on")) == Some(&Value::Bool(true))
}

/// 앱을 켤 때 바탕화면에 띄워 둔(`desk.on`) 지우지 않은 회의의 id — 이미 떠 있으면 뺀다. 원본 `restore_on_start`
pub fn restore_ids(meetings: &[Obj], is_open: &dyn Fn(&str) -> bool) -> Vec<String> {
    meetings
        .iter()
        .filter(|m| !m.get("deleted").is_some_and(truthy) && desk_on(m))
        .filter_map(|m| m.get("id").and_then(Value::as_str))
        .filter(|id| !is_open(id))
        .map(str::to_string)
        .collect()
}

/// 회의 파일 상태로 창을 닫을지 — 없음·지움·내림. 원본 `should_close`
pub fn should_close(m: Option<&Obj>) -> bool {
    m.is_none_or(|m| m.get("deleted").is_some_and(truthy) || !desk_on(m))
}

/// 창의 회의 값·저장 대기 — 원본 `DeskState`
pub struct DeskState {
    pub m: Obj,
    keys: BTreeSet<String>,
    due: Option<f64>,
}

impl DeskState {
    pub fn new(m: Obj) -> DeskState {
        DeskState { m, keys: BTreeSet::new(), due: None }
    }

    /// 아직 저장하지 않은 `desk` 하위 키
    pub fn keys(&self) -> &BTreeSet<String> {
        &self.keys
    }

    /// 값을 바꾸고 `now + delay`(초) 뒤 저장하도록 적어 둔다
    pub fn change(&mut self, values: &[(&str, Value)], delay: f64, now: f64) {
        let desk = self.m.entry("desk").or_insert_with(|| Value::Object(Obj::new()));
        if let Some(d) = desk.as_object_mut() {
            for (k, v) in values {
                d.insert((*k).to_string(), v.clone());
            }
        }
        self.keys.extend(values.iter().map(|(k, _)| (*k).to_string()));
        self.due = Some(now + delay);
    }

    /// 1.8.0 검증 A1 — 닫기 전: 바꾼 값이 남았으면 (재시도 시각이 됐으면) 저장해 보고, 다 저장됐으면 참
    pub fn close_ready(&mut self, store: &dyn DeskStore, now: f64, at: NaiveDateTime) -> bool {
        if self.keys.is_empty() {
            return true;
        }
        if self.due.is_none_or(|d| now >= d) {
            self.save(store, now, at);
        }
        self.keys.is_empty()
    }

    /// 바꾼 값만 저장한다 — 실패면 `RETRY_SEC` 뒤 다시(거짓). 저장되면 파일의 최신 회의로 바꾼다
    pub fn save(&mut self, store: &dyn DeskStore, now: f64, at: NaiveDateTime) -> bool {
        let keys = std::mem::take(&mut self.keys);
        self.due = None;
        if keys.is_empty() {
            return true;
        }
        let desk = self.m.get("desk").and_then(Value::as_object).cloned().unwrap_or_default();
        let changes: Obj = keys.iter().filter_map(|k| desk.get(k).map(|v| (k.clone(), v.clone()))).collect();
        let id = self.m.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        match store.save_desk(&id, &changes, at) {
            Err(e) => {
                eprintln!("[ErgoHub] 회의 창 자리를 저장하지 못했습니다: {e}");
                self.keys = keys;
                self.due = Some(now + RETRY_SEC);
                false
            }
            Ok(new) => {
                if let Some(n) = new {
                    self.m = n;
                }
                true
            }
        }
    }
}

/// 크기 손잡이 자리(왼쪽 위 기준 px) — 원본 `grip_pos`
pub fn grip_pos(vw: i64, vh: i64, gw: i64, gh: i64, inset: i64) -> (i64, i64) {
    ((vw - gw - inset).max(0), (vh - gh - inset).max(0))
}
