//! 할 일 관리(W7) — 규칙·자료. 원본: core/todo.py · schedule.py · todo_notes.py · alarm.py · canvas_links.py (+ 화면 쪽 순수 계산 ui/tabs/todo*.py).
//! 이 도구의 화면 쪽 명령은 `crates/hub-plugin/src/tools/todo.rs`(→ [`api::call`]), 화면은 `web/js/tools/todo.js`·`web/css/tools/todo.css`.
//!
//! 할 일·보드·일정·회의·메모는 모두 `serde_json::Map`(키 순서 보존)으로 다룬다 — 원본이 `dict` 로 다루고 모르는 키를 그대로 되쓰는 것과 같다.
//! 날짜를 다루는 함수는 `today`·`now` 를 **인자로 받는다**(시험이 날짜를 고정한다).

pub mod alarm;
pub mod api;
pub mod bars;
pub mod board;
pub mod canvas;
pub mod canvas_links;
pub mod checks;
pub mod dates;
pub mod fsio;
pub mod labels;
pub mod layout;
pub mod link;
pub mod markdown;
pub mod notes;
pub mod repeat;
pub mod rng;
pub mod schedule;
pub mod search;
pub mod store;
pub mod task;
pub mod uicalc;

#[cfg(test)]
mod tests;

pub use labels::label_usage;
pub use serde_json::{Map, Value};

use crate::py::truthy;

/// 할 일·보드·일정·회의·메모 하나 — 키 순서를 지키는 JSON 객체.
pub type Obj = Map<String, Value>;

/// 저장·읽기 오류. 원본의 OSError(`Io`·`Lock`)·ValueError(`Value`).
#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    /// 잠금 시간 초과·새 형식 설정 등 `settings::Error` 의 글
    Lock(String),
    /// 입력·형식 오류(저장하지 않음)
    Value(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::Lock(m) | Error::Value(m) => f.write_str(m),
        }
    }
}
impl std::error::Error for Error {}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}
impl From<crate::settings::Error> for Error {
    fn from(e: crate::settings::Error) -> Self {
        match e {
            crate::settings::Error::Io(e) => Error::Io(e),
            other => Error::Lock(other.to_string()),
        }
    }
}

pub type Res<T> = Result<T, Error>;

/// 객체 도우미 — 파이썬 `dict.get` 처럼 느슨하게 읽는다.
pub fn s_of<'a>(o: &'a Obj, k: &str) -> &'a str {
    o.get(k).and_then(Value::as_str).unwrap_or("")
}
pub fn is_true(o: &Obj, k: &str) -> bool {
    o.get(k).map(truthy).unwrap_or(false)
}
pub fn num_of(o: &Obj, k: &str, default: f64) -> f64 {
    o.get(k).and_then(Value::as_f64).unwrap_or(default)
}
pub fn jstr(s: impl Into<String>) -> Value {
    Value::String(s.into())
}
pub fn jnum(f: f64) -> Value {
    serde_json::Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null)
}
