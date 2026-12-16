//! 메모 체크 줄(1.4.0)과 업무 보고서 도우미(1.6.1) — 원본 core/todo.py.
//! 체크 줄은 글자 그대로 `- [ ] 할 것` / `- [x] 한 것`(마크다운 작업 목록). 줄 맨 앞에 `[ ]`·`[x]` 만 써도 체크 줄로 보고, 저장할 때 `- ` 를 붙여 맞춘다.

use chrono::{NaiveDate, NaiveDateTime};

use super::board::is_done;
use super::dates::{iso_date, parse_stamp, weekday};
use super::task::is_pending;
use super::{is_true, s_of, Obj};

pub const CHECK_LINE: &str = "- [ ] ";
pub const REPORT_WEEKDAYS: &str = "월화수목금토일";
pub const REPORT_PENDING: &str = " (확인 대기)";
pub const REPORT_INDENT: &str = "   ";

/// `^(\s*)(?:[-*]\s+)?\[( |x|X)\](?:\s(.*)|$)` 에 맞는 줄 → (앞 공백, 체크 여부, 글자 끝공백 뺌)
pub fn check_match(line: &str) -> Option<(&str, bool, String)> {
    let body = line.trim_start();
    let indent = &line[..line.len() - body.len()];
    let mut rest = body;
    if rest.starts_with(['-', '*']) {
        let after = &rest[1..];
        let t = after.trim_start();
        if t.len() < after.len() {
            rest = t;
        }
    }
    let rest = rest.strip_prefix('[')?;
    let mut ch = rest.chars();
    let c = ch.next()?;
    if !matches!(c, ' ' | 'x' | 'X') {
        return None;
    }
    let rest = ch.as_str().strip_prefix(']')?;
    let text = if rest.is_empty() {
        String::new()
    } else {
        let mut it = rest.chars();
        let w = it.next()?;
        if !w.is_whitespace() {
            return None;
        }
        it.as_str().trim_end().to_string()
    };
    Some((indent, matches!(c, 'x' | 'X'), text))
}

/// 한 줄 → (체크 여부, 글자) 또는 None(체크 줄이 아님)
pub fn check_line_info(line: &str) -> Option<(bool, String)> {
    check_match(line).map(|(_, d, t)| (d, t))
}

/// 메모의 체크 줄 `[(줄 번호, 체크 여부, 글자)]` — 줄 번호는 `note.split("\n")` 기준
pub fn note_checks(note: &str) -> Vec<(usize, bool, String)> {
    note.split('\n').enumerate().filter_map(|(i, l)| check_line_info(l).map(|(d, t)| (i, d, t))).collect()
}

fn check_text(indent: &str, done: bool, text: &str) -> String {
    format!("{indent}- [{}]{}", if done { "x" } else { " " }, if text.is_empty() { " ".to_string() } else { format!(" {text}") })
}

/// 줄 맨 앞 `[ ]`·`[x]`(앞 `- ` 없음)를 `- [ ]`·`- [x]` 로 맞춘 메모. 다른 줄은 그대로.
pub fn norm_check_note(note: &str) -> String {
    let mut lines: Vec<String> = note.split('\n').map(str::to_string).collect();
    let mut changed = false;
    for l in lines.iter_mut() {
        let Some((indent, done, text)) = check_match(l) else { continue };
        let rest = &l[indent.len()..];
        if rest.starts_with("- [") || rest.starts_with("* [") {
            continue;
        }
        *l = check_text(indent, done, &text);
        changed = true;
    }
    if changed {
        lines.join("\n")
    } else {
        note.to_string()
    }
}

/// 메모 `line_no` 번째 줄의 체크를 바꾼(`done` 이 None 이면 뒤집은) 메모. 체크 줄이 아니면 그대로.
pub fn toggle_check(note: &str, line_no: i64, done: Option<bool>) -> String {
    let mut lines: Vec<String> = note.split('\n').map(str::to_string).collect();
    if line_no < 0 || line_no as usize >= lines.len() {
        return note.to_string();
    }
    let i = line_no as usize;
    let Some((indent, cur, text)) = check_match(&lines[i]) else { return note.to_string() };
    let new = done.unwrap_or(!cur);
    lines[i] = check_text(indent, new, &text);
    lines.join("\n")
}

/// 메모 끝에 새 체크 줄(`- [ ] `)을 더한 메모
pub fn add_check_line(note: &str, text: &str) -> String {
    let line = format!("{CHECK_LINE}{text}");
    if note.is_empty() {
        line
    } else if note.ends_with('\n') {
        format!("{note}{line}")
    } else {
        format!("{note}\n{line}")
    }
}

/// 보기용 메모 — 체크 줄을 `☐ 글`·`☑ 글` 로(카드 말풍선). 다른 줄은 그대로.
pub fn note_view_text(note: &str) -> String {
    note.split('\n')
        .map(|l| match check_match(l) {
            Some((indent, done, text)) => format!("{indent}{} {text}", if done { "☑" } else { "☐" }),
            None => l.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `done_at` → 로컬 시각 또는 None(시간대가 붙은 값은 이 PC 시간대로)
pub fn done_local(task: &Obj) -> Option<NaiveDateTime> {
    parse_stamp(task.get("done_at"))
}

/// `day` 에 완료한 할 일 — 완료 시각 순(같으면 제목·id 순)
pub fn completed_on(tasks: &[Obj], board: &Obj, day: NaiveDate) -> Vec<Obj> {
    let mut out: Vec<(NaiveDateTime, String, String, Obj)> = vec![];
    for t in tasks {
        if is_true(t, "deleted") || !is_done(t, board) {
            continue;
        }
        if let Some(st) = done_local(t) {
            if st.date() == day {
                out.push((st, s_of(t, "title").to_string(), s_of(t, "id").to_string(), t.clone()));
            }
        }
    }
    out.sort_by(|a, b| (a.0, &a.1, &a.2).cmp(&(b.0, &b.1, &b.2)));
    out.into_iter().map(|x| x.3).collect()
}

pub fn report_day_text(day: NaiveDate) -> String {
    format!("{}({})", iso_date(day), REPORT_WEEKDAYS.chars().nth(weekday(day) as usize).unwrap_or(' '))
}

/// 할 일 하나 → 글. 첫 줄 `번호. 제목 (HH:MM)`, 메모는 줄마다 들여 쓰고 체크 줄은 ☐/☑. 메모 끝 빈 줄은 뺀다.
pub fn report_item_text(task: &Obj, num: Option<usize>) -> String {
    let st = done_local(task);
    let title = s_of(task, "title").trim();
    let head = format!(
        "{}{}{}{}",
        num.map(|n| format!("{n}. ")).unwrap_or_default(),
        if title.is_empty() { "(제목 없음)" } else { title },
        st.map(|s| format!(" ({})", s.format("%H:%M"))).unwrap_or_default(),
        if is_pending(task) { REPORT_PENDING } else { "" }
    );
    let note = note_view_text(&s_of(task, "note").replace("\r\n", "\n")).trim_end().to_string();
    if note.is_empty() {
        return head;
    }
    let mut lines = vec![head];
    lines.extend(note.split('\n').map(|l| if l.trim().is_empty() { String::new() } else { format!("{REPORT_INDENT}{l}") }));
    lines.join("\n")
}

/// 그날 완료 목록 전체 글(머리 + 항목, 항목 사이 빈 줄 없이 번호로 구분)
pub fn report_text(tasks: &[Obj], board: &Obj, day: NaiveDate) -> String {
    let items = completed_on(tasks, board, day);
    if items.is_empty() {
        return format!("{} 완료한 일 없음", report_day_text(day));
    }
    let body = items.iter().enumerate().map(|(i, t)| report_item_text(t, Some(i + 1))).collect::<Vec<_>>().join("\n");
    format!("{} 완료한 일 {}건\n\n{body}", report_day_text(day), items.len())
}
