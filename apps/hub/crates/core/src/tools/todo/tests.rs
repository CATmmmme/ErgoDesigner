//! 시험 — 원본 tests/test_drawbom_todo.py(+ report·undo·notes 시험)의 기대값을 옮겼다. 날짜는 모두 고정, 자료는 지어낸 것, 폴더는 임시 폴더.
//! 원본에서 옮기지 않은 시험은 docs/tools/todo.md 의 '옮기지 못한 시험' 에 까닭과 함께 적었다.

use std::collections::HashMap;

use chrono::{Duration, NaiveDate, NaiveDateTime};
use serde_json::{json, Value};

use super::board::*;
use super::dates::*;
use super::fsio::dumps;
use super::rng::{Fixed, Sys};
use super::store::*;
use super::task::*;
use super::*;
use crate::testutil::EnvGuard;

mod core_tests;
mod notes_tests;
mod repeat_tests;
mod report_tests;
mod sched_tests;
mod ui_tests;
mod undo_tests;

pub fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}
pub fn today() -> NaiveDate {
    d("2026-09-11")
}
pub fn dt(s: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").unwrap()
}
pub fn now() -> NaiveDateTime {
    dt("2026-09-11T10:00:00")
}
pub fn o(v: Value) -> Obj {
    v.as_object().cloned().unwrap()
}
pub fn board() -> Obj {
    default_board()
}
pub fn rng() -> Sys {
    Sys::new()
}
pub fn opts() -> NewOpts {
    NewOpts::default()
}
pub fn tmp() -> tempfile::TempDir {
    tempfile::Builder::new().prefix("drawbom_todo_").tempdir().unwrap()
}
pub fn task(title: &str, board: &Obj, tasks: &[Obj]) -> Obj {
    new_task(title, now(), board, tasks, &opts(), &mut rng())
}
pub fn s<'a>(o: &'a Obj, k: &str) -> &'a str {
    o.get(k).and_then(Value::as_str).unwrap_or("")
}
