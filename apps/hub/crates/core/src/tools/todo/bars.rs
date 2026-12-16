//! 캘린더 막대 — 원본 core/todo.py 의 `layout_week_bars`·`day_counts`.

use chrono::NaiveDate;

use super::dates::span_of;
use super::task::priority_rank;
use super::{is_true, s_of, Obj};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bar {
    pub task_id: String,
    pub col0: usize,
    pub col1: usize,
    pub lane: usize,
    pub cont_left: bool,
    pub cont_right: bool,
}

/// 그 주(7일)에 걸친 할 일 → 막대. 주 경계로 자르고(`cont_*` = 앞/뒤 주로 이어짐) 탐욕적 구간 배치로 겹치지 않는 가장 낮은 레인에 넣는다.
/// 정렬: 시작 이른 것 → 긴 것 → 우선순위 → id.
pub fn layout_week_bars(tasks: &[Obj], week_dates: &[NaiveDate]) -> Vec<Bar> {
    let (w0, w6) = (week_dates[0], week_dates[week_dates.len() - 1]);
    let mut items: Vec<(Bar, (NaiveDate, i64, i64, String))> = vec![];
    for t in tasks {
        if is_true(t, "deleted") {
            continue;
        }
        let Some(sp) = span_of(t) else { continue };
        if sp.1 < w0 || sp.0 > w6 {
            continue;
        }
        let (a, b) = (sp.0.max(w0), sp.1.min(w6));
        items.push((
            Bar { task_id: s_of(t, "id").to_string(), col0: (a - w0).num_days() as usize, col1: (b - w0).num_days() as usize, lane: 0, cont_left: sp.0 < w0, cont_right: sp.1 > w6 },
            (sp.0, -(sp.1 - sp.0).num_days(), priority_rank(t.get("priority").and_then(|v| v.as_str())), s_of(t, "id").to_string()),
        ));
    }
    items.sort_by(|a, b| a.1.cmp(&b.1));
    let mut lane_end: Vec<usize> = vec![];
    let mut out = vec![];
    for (mut it, _) in items {
        match lane_end.iter().position(|e| *e < it.col0) {
            Some(i) => {
                it.lane = i;
                lane_end[i] = it.col1;
            }
            None => {
                it.lane = lane_end.len();
                lane_end.push(it.col1);
            }
        }
        out.push(it);
    }
    out
}

/// 막대 → 날짜 칸(0..6)별 걸친 막대 수
pub fn day_counts(bars: &[Bar]) -> [usize; 7] {
    let mut n = [0usize; 7];
    for b in bars {
        for c in n.iter_mut().take(b.col1.min(6) + 1).skip(b.col0) {
            *c += 1;
        }
    }
    n
}
