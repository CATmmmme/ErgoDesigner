//! test_drawbom_tab_todo.py PureTest · test_drawbom_v1170_calview.py PureTest — 화면 쪽 순수 계산(`uicalc`). 시계 글자·`day_cols_fold`(열 폭 접기)는 화면(JS/CSS) 몫이라 옮기지 않았다.
use super::*;
use crate::tools::todo::bars::Bar;
use crate::tools::todo::uicalc::*;

#[test]
fn month_step_and_names() {
    assert_eq!(month_step((2026, 12), 1), (2027, 1));
    assert_eq!(month_step((2026, 1), -1), (2025, 12));
    assert_eq!(month_step((2026, 9), 0), (2026, 9));
    assert_eq!(weekday_names("sun")[0], "일");
    assert_eq!(weekday_names("mon")[0], "월");
}

#[test]
fn visible_and_full_index_cases() {
    let b = board();
    let ts = vec![
        o(json!({"id": "a", "title": "a", "column": "done", "order": 1.0, "done_at": "2026-08-01T00:00:00"})),
        o(json!({"id": "b", "title": "b", "column": "done", "order": 2.0, "done_at": "2026-09-10T00:00:00"})),
        o(json!({"id": "c", "title": "c", "column": "done", "order": 3.0, "done_at": "2026-08-02T00:00:00"})),
        o(json!({"id": "d", "title": "d", "column": "done", "order": 4.0, "done_at": "2026-09-11T00:00:00"})),
    ];
    let vis: Vec<&str> = visible_column(&ts, &b, "done", false, today()).iter().map(|t| s(t, "id").to_string()).collect::<Vec<_>>().iter().map(|x| if x == "b" { "b" } else { "d" }).collect();
    assert_eq!(vis, vec!["b", "d"]);
    assert_eq!(visible_column(&ts, &b, "done", true, today()).len(), 4);
    // 보이는 [b, d] 에서 d 를 맨 앞(0)으로 → 전체 기준으로는 b 자리(1)
    assert_eq!(full_index(&ts, &b, "done", &["b".to_string()], 0, "d"), 1);
    assert_eq!(full_index(&ts, &b, "done", &["b".to_string()], 1, "d"), 2);
    assert_eq!(full_index(&ts, &b, "done", &[], 0, "d"), 3);
}

fn bar(id: &str, c0: usize, c1: usize, lane: usize) -> Bar {
    Bar { task_id: id.into(), col0: c0, col1: c1, lane, cont_left: false, cont_right: false }
}

#[test]
fn week_segments_overflow() {
    let mut bars: Vec<Bar> = (0..4).map(|i| bar(&format!("x{i}"), 0, 2, i)).collect();
    bars.push(bar("y", 4, 5, 0));
    let (segs, over, drawn) = week_segments(&bars, 2);
    assert_eq!(over, [true, true, true, false, false, false, false]);
    assert_eq!(&drawn[..3], &[1, 1, 1]); // 레인 0 만(레인 1 자리는 +N)
    assert_eq!(&drawn[4..6], &[1, 1]);
    assert_eq!(segs.iter().map(|(_, s)| s.len()).sum::<usize>(), 2);
    let (segs, over, _) = week_segments(&bars, 5);
    assert_eq!(over, [false; 7]);
    assert_eq!(segs.iter().map(|(_, s)| s.len()).sum::<usize>(), 5);
}

#[test]
fn bar_colors_and_status() {
    let b = board();
    let bc = |t: Value, sel: Option<&str>| bar_colors(&o(t), &b, today(), sel);
    assert_eq!(bc(json!({"id": "a", "due": "2026-09-10", "column": "todo"}), None), ("BTN_H", "BAD", "BAD"));
    assert_eq!(bc(json!({"id": "a", "due": "2026-09-11", "column": "todo"}), None).2, "WARN");
    assert_eq!(bc(json!({"id": "a", "due": "2026-09-10", "column": "done"}), None), ("BTN", "FG_MUTE", "LINE"));
    assert_eq!(bc(json!({"id": "a", "column": "todo"}), Some("a")).2, "ACCENT");
    assert_eq!(date_status(&o(json!({"due": "2026-09-10"})), today(), false), "over");
    assert_eq!(date_status(&o(json!({"due": "2026-09-10"})), today(), true), "done");
    let ts = vec![o(json!({"column": "todo"})), o(json!({"column": "done"})), o(json!({"column": "todo", "deleted": true}))];
    assert_eq!(status_summary(&ts, &b, 1, "메시지"), "할 일 2건 (완료 1), 휴지통 1, 경고 1. 메시지");
}

#[test]
fn day_manual_order_keeps_hidden_done_position() {
    let b = board();
    let ts = vec![
        o(json!({"id": "a", "title": "A", "column": "todo", "priority": "normal", "due": "2026-09-11"})),
        o(json!({"id": "h", "title": "H", "column": "done", "priority": "normal", "due": "2026-09-11"})),
        o(json!({"id": "b", "title": "B", "column": "todo", "priority": "normal", "due": "2026-09-11"})),
    ];
    let v = |x: &[&str]| x.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let idv = |l: Vec<Obj>| l.iter().map(|t| s(t, "id").to_string()).collect::<Vec<_>>();
    let full = idv(day_tasks(&ts, &b, today(), false, &[]));
    assert_eq!(full, v(&["a", "b", "h"]));
    assert_eq!(day_order_after_move(&full, &v(&["a", "b"]), "b", Some("a")), Some(v(&["b", "a", "h"])));
    assert_eq!(day_order_after_move(&v(&["a", "h", "b"]), &v(&["a", "b"]), "a", None), Some(v(&["b", "h", "a"])));
    assert_eq!(day_order_after_move(&full, &v(&["a", "b"]), "a", Some("a")), None);
    assert_eq!(idv(day_tasks(&ts, &b, today(), true, &v(&["b", "h", "a"]))), v(&["b", "a"]));
    assert_eq!(idv(day_tasks(&ts, &b, today(), false, &v(&["b", "h", "a"]))), v(&["b", "h", "a"]));
    assert_eq!(Value::Object(norm_day_orders(Some(&json!({"2026-09-11": ["b", "b", "a"], "bad": ["x"]})))), json!({"2026-09-11": ["b", "a"]}));
}

#[test]
fn norm_view_bad_values() {
    for v in ["month", "week"] {
        assert_eq!(norm_view(Some(&json!(v))), v);
    }
    for bad in [json!(null), json!(""), json!("year"), json!("Week"), json!("day"), json!(3), json!(["week"]), json!({"v": 1})] {
        assert_eq!(norm_view(Some(&bad)), "month", "{bad}");
    }
}

#[test]
fn titles_step_and_week() {
    let day_ = d("2026-10-20");
    assert_eq!(view_title("month", (2026, 10), Some(day_), "mon"), "2026년 10월");
    assert_eq!(view_title("week", (2026, 10), Some(day_), "mon"), "2026년 10월 19일 – 10월 25일");
    assert_eq!(view_title("week", (2026, 10), Some(d("2026-10-28")), "mon"), "2026년 10월 26일 – 11월 1일");
    assert_eq!(view_title("week", (2026, 12), Some(d("2026-12-30")), "mon"), "2026년 12월 28일 – 2027년 1월 3일");
    assert_eq!(view_title("week", (2026, 10), Some(day_), "sun"), "2026년 10월 18일 – 10월 24일"); // 일요일 시작 주
    assert_eq!(week_of(d("2026-10-25"), "mon")[0], d("2026-10-19")); // 일요일 = 그 주 끝
    assert_eq!(week_of(d("2026-10-25"), "sun")[0], d("2026-10-25")); // 일요일 시작이면 첫날
    assert_eq!(view_step("month", (2026, 10), Some(day_), 1), ((2026, 11), Some(day_)));
    assert_eq!(view_step("week", (2026, 10), Some(day_), 2), ((2026, 11), Some(d("2026-11-03"))));
    assert_eq!(view_step("week", (2026, 10), Some(day_), -1), ((2026, 10), Some(d("2026-10-13"))));
}

#[test]
fn undated_and_place_after() {
    let b = board();
    let ts = vec![
        o(json!({"id": "u1", "title": "나", "column": "todo", "priority": "normal", "created": "2026-09-02T00:00:00"})),
        o(json!({"id": "u2", "title": "가", "column": "done", "priority": "high", "created": "2026-09-01T00:00:00"})),
        o(json!({"id": "u3", "title": "다", "column": "todo", "priority": "high", "created": "2026-09-03T00:00:00"})),
        o(json!({"id": "d1", "title": "날짜 있음", "column": "todo", "due": "2026-09-11"})),
        o(json!({"id": "x", "title": "지움", "column": "todo", "deleted": true})),
    ];
    let ids = |l: Vec<Obj>| l.iter().map(|t| s(t, "id").to_string()).collect::<Vec<_>>();
    assert_eq!(ids(undated_tasks(&ts, &b, false)), vec!["u3", "u1", "u2"]); // 안 끝난 것 먼저 → 우선순위 → 만든 순
    assert_eq!(ids(undated_tasks(&ts, &b, true)), vec!["u3", "u1"]);
    let t = with_due(&o(json!({"start": "2026-09-20"})), today());
    assert_eq!((s(&t, "due"), t["start"].is_null()), ("2026-09-11", true)); // 시작이 마감보다 늦으면 지움
    let placed = place_after(&[bar("t", 0, 2, 0)], &[bar("p", 1, 3, 0), bar("q", 5, 6, 0)]);
    assert_eq!((placed[0].lane, placed[1].lane), (1, 0)); // 할 일 막대가 쓴 칸을 피해 가장 낮은 줄
}
