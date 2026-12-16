//! 웹뷰(막대·탭)가 `page_report` 로 보낸 보고를 모아 두는 곳. 시험(--bench)이 기다리며 읽는다.
use serde_json::Value;
use std::{
    sync::{Condvar, Mutex},
    time::{Duration, Instant},
};

pub struct Rep {
    pub t: Instant,
    pub from: String,
    pub kind: String,
    pub data: Value,
}

#[derive(Default)]
pub struct Store {
    v: Mutex<Vec<Rep>>,
    cv: Condvar,
}

impl Store {
    pub fn push(&self, from: &str, kind: &str, data: Value) {
        self.v.lock().unwrap().push(Rep { t: Instant::now(), from: from.into(), kind: kind.into(), data });
        self.cv.notify_all();
    }

    /// `from`·`kind` 이 맞고 `after` 이후에 온 첫 보고(시각, 내용)를 `timeout` 안에 기다린다.
    pub fn find_after(&self, from: &str, kind: &str, after: Instant, timeout: Duration) -> Option<(Instant, Value)> {
        self.find_since(from, kind, Some(after), timeout)
    }

    /// `find_after` 와 같되 `after` 가 `None` 이면 시각 제한 없이(지금까지 온 것 전부) 찾는다.
    pub fn find_since(&self, from: &str, kind: &str, after: Option<Instant>, timeout: Duration) -> Option<(Instant, Value)> {
        let end = Instant::now() + timeout;
        let mut g = self.v.lock().unwrap();
        loop {
            if let Some(r) = g.iter().find(|r| r.from == from && r.kind == kind && after.is_none_or(|a| r.t >= a)) {
                return Some((r.t, r.data.clone()));
            }
            let now = Instant::now();
            if now >= end {
                return None;
            }
            g = self.cv.wait_timeout(g, end - now).unwrap().0;
        }
    }
}
