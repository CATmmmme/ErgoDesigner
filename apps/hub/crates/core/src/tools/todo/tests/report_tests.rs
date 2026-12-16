//! test_drawbom_todo_report.py — 업무 보고서 도우미(화면 없는 함수 쪽). 창(`ReportWindowTest`)은 화면 시험(tests/web/todo_check.mjs)이 맡는다.
use super::*;
use crate::tools::todo::checks::*;

fn rt(tid: &str, title: &str, done_at: Option<&str>, column: &str, note: &str) -> Obj {
    o(json!({"id": tid, "title": title, "column": column, "done_at": done_at, "note": note, "deleted": false}))
}
fn day() -> NaiveDate {
    d("2026-10-02")
}
fn titles(v: &[Obj]) -> Vec<String> {
    v.iter().map(|t| s(t, "title").to_string()).collect()
}

#[test]
fn golden_report_text() {
    let ts = vec![
        rt("b", "가짜 보고서 정리", Some("2026-10-02T16:40:00"), "done", "- [x] 표 고침\n- [ ] 그림 넣기\n\n다음 주 회의 때 공유"),
        rt("a", "가짜 도면 확인", Some("2026-10-02T09:05:00"), "done", ""),
        rt("c", "가짜 진행", None, "doing", ""),
    ];
    assert_eq!(
        report_text(&ts, &board(), day()),
        "2026-10-02(금) 완료한 일 2건\n\n1. 가짜 도면 확인 (09:05)\n2. 가짜 보고서 정리 (16:40)\n   ☑ 표 고침\n   ☐ 그림 넣기\n\n   다음 주 회의 때 공유"
    );
    assert_eq!(report_item_text(&ts[1], None), "가짜 도면 확인 (09:05)");
}

#[test]
fn midnight_boundary() {
    let ts = vec![
        rt("a", "자정 전", Some("2026-10-01T23:59:59"), "done", ""),
        rt("b", "자정", Some("2026-10-02T00:00:00"), "done", ""),
        rt("c", "자정 직전", Some("2026-10-02T23:59:59"), "done", ""),
        rt("d", "다음 날", Some("2026-10-03T00:00:01"), "done", ""),
    ];
    assert_eq!(titles(&completed_on(&ts, &board(), day())), vec!["자정", "자정 직전"]);
    assert_eq!(titles(&completed_on(&ts, &board(), d("2026-10-01"))), vec!["자정 전"]);
}

#[test]
fn timezone_stamp_uses_local_date() {
    let stamp = "2026-10-02T12:00:00+00:00";
    let local = parse_iso(stamp).unwrap().date();
    assert_eq!(completed_on(&[rt("a", "시간대", Some(stamp), "done", "")], &board(), local).len(), 1);
}

#[test]
fn uncompleted_and_trash_excluded() {
    let b = board();
    let t = rt("a", "완료 취소함", Some("2026-10-02T10:00:00"), "done", "");
    let undone = move_to_column(&t, "doing", &b, dt("2026-10-02T11:00:00"), &mut rng());
    assert!(undone["done_at"].is_null());
    let mut trash = rt("b", "휴지통", Some("2026-10-02T10:00:00"), "done", "");
    trash.insert("deleted".into(), json!(true));
    let ts = vec![undone, trash, rt("c", "칸만 남은 옛 기록", Some("2026-10-02T10:00:00"), "todo", ""), rt("d", "남음", Some("2026-10-02T10:30:00"), "done", "")];
    assert_eq!(titles(&completed_on(&ts, &b, day())), vec!["남음"]);
}

#[test]
fn no_note_empty_day_and_long_note() {
    assert_eq!(report_text(&[], &board(), day()), "2026-10-02(금) 완료한 일 없음");
    assert_eq!(report_item_text(&rt("a", "", Some("2026-10-02T08:00:00"), "done", "  \n\n"), None), "(제목 없음) (08:00)");
    let long: Vec<String> = (0..60).map(|i| format!("가짜 줄 {i} {}", "가".repeat(200))).collect();
    let txt = report_item_text(&rt("a", "긴 메모", Some("2026-10-02T08:00:00"), "done", &long.join("\n")), None);
    assert_eq!(txt.split('\n').count(), 61);
    assert!(txt.ends_with(&format!("가짜 줄 59 {}", "가".repeat(200))));
}

#[test]
fn pending_marked_and_crlf() {
    let t = rt("a", "확인 대기", Some("2026-10-02T08:00:00"), "done", "줄1\r\n[x] 체크");
    let t = set_pending(&t, true, dt("2026-10-02T08:00:00"), "", "");
    assert_eq!(report_item_text(&t, Some(1)), "1. 확인 대기 (08:00) (확인 대기)\n   줄1\n   ☑ 체크");
}

#[test]
fn same_time_order_stable() {
    let ts = vec![rt("2", "나", Some("2026-10-02T09:00:00"), "done", ""), rt("1", "가", Some("2026-10-02T09:00:00"), "done", "")];
    assert_eq!(titles(&completed_on(&ts, &board(), day())), vec!["가", "나"]);
}
