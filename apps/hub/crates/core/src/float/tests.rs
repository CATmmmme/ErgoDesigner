//! 떠 있는 창 규칙 시험 — 원본 tests/test_drawbom_{float_window,v160,v070,v1140_clock,clock_v161,v180_float}.py 의 같은 입력·같은 기대값.
//! 못 옮긴 시험(프로세스·뮤텍스·감독·dpg 화면)은 docs/stage3/float.md 에 까닭과 함께 적었다.

use chrono::{NaiveDate, NaiveDateTime};
use serde_json::{json, Value};

use super::clockstyle as CS;
use super::*;
use crate::tools::todo::Obj;

fn dt(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, mo, d).unwrap().and_hms_opt(h, mi, s).unwrap()
}

fn obj(v: Value) -> Obj {
    v.as_object().cloned().unwrap()
}

fn tmp_settings() -> (tempfile::TempDir, std::path::PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("settings.json");
    (d, p)
}

// ---- geom (test_drawbom_float_window.py GeomTest·NamesTest)

#[test]
fn norm_geom_keeps_only_usable_values() {
    assert_eq!(Value::Object(geom::norm_geom(Some(&json!({"x": 10, "y": -5, "width": 800, "height": 600})))), json!({"x": 10, "y": -5, "width": 800, "height": 600}));
    assert!(geom::norm_geom(Some(&json!({"width": 100, "height": true, "x": 1}))).is_empty());
    assert!(geom::norm_geom(None).is_empty());
    let data = json!({"ui_window": {"todo#2": {"width": 900, "height": 700}}});
    assert_eq!(Value::Object(geom::geom_of(&data, "todo#2")), json!({"width": 900, "height": 700}));
    assert!(geom::geom_of(&json!({"ui_window": "틀림"}), "todo").is_empty());
    // 범위 밖·소수
    assert_eq!(Value::Object(geom::norm_geom(Some(&json!({"width": 319, "height": 240.9, "x": 100001, "y": 0})))), json!({"height": 240}));
}

#[test]
fn geom_to_save_scales_and_skips_minimized() {
    assert_eq!(Value::Object(geom::geom_to_save(100, 50, 1500, 1200, 1.5, false)), json!({"width": 1000, "height": 800, "x": 100, "y": 50}));
    assert!(geom::geom_to_save(-32000, -32000, 160, 28, 1.0, false).is_empty()); // 최소화 창
    assert!(geom::geom_to_save(1, 2, 800, 600, 1.0, true).is_empty());
}

#[test]
fn on_screen_title_bar_rule() {
    let rect = Some((0, 0, 1920, 1080));
    assert!(geom::on_screen(100, 100, 800, 600, rect));
    assert!(!geom::on_screen(3000, 100, 800, 600, rect)); // 뺀 오른쪽 모니터
    assert!(!geom::on_screen(100, -700, 800, 600, rect)); // 제목 줄이 화면 위로
    assert!(geom::on_screen(-700, 100, 800, 600, rect)); // 왼쪽이 조금 걸침
    assert!(geom::on_screen(5000, 5000, 10, 10, None));
}

#[test]
fn save_geom_writes_ui_window_and_skips_empty() {
    let (_d, p) = tmp_settings();
    geom::save_geom("todo#2", &obj(json!({"width": 800, "height": 600})), Some(&p)).unwrap();
    geom::save_geom("todo#2", &obj(json!({})), Some(&p)).unwrap(); // 빈 값은 저장 안 함
    geom::save_ontop("todo#2", true, Some(&p)).unwrap();
    let data = crate::settings::load(Some(&p));
    assert_eq!(data["ui_window"], json!({"todo#2": {"width": 800, "height": 600, "ontop": true}})); // 맨 위 고정은 자리·크기를 지우지 않는다
    assert!(geom::ontop_of(&data, "todo#2"));
    assert!(!geom::ontop_of(&data, "toolbox_window"));
}

#[test]
fn window_title_and_label() {
    assert_eq!(geom::window_title("할 일 관리 (2)", "ErgoHub"), "할 일 관리 (2) — ErgoHub");
    assert_eq!(geom::window_title("", "ErgoHub"), "ErgoHub");
    assert_eq!(geom::label_of("tab", 3), "float-tab-3");
    assert_eq!(geom::parse_label("float-tab-3"), Some(("tab", 3)));
    assert_eq!(geom::parse_label("main"), None);
}

// ---- screen (test_drawbom_v160.py WindowFitTest)

#[test]
fn fit_big_screen_unchanged() {
    let work = Some((0, 0, 1920, 1040));
    let got = screen::fit_window(1360, 860, 900, 600, work, None, screen::MARGIN);
    assert_eq!((got.w, got.h, got.min_w, got.min_h), (1360, 860, 900, 600));
    assert!(!got.shrunk);
    assert_eq!((got.x, got.y), (Some((1920 - 1360) / 2), Some((1040 - 860) / 2)));
    let kept = screen::fit_window(1360, 860, 900, 600, work, Some((100, 100)), screen::MARGIN);
    assert_eq!((kept.x, kept.y, kept.moved), (Some(100), Some(100), false)); // 기억한 자리 그대로
}

#[test]
fn fit_edge_too_big_and_off_monitor() {
    let work = Some((0, 0, 1366, 728));
    let got = screen::fit_window(3000, 2000, 900, 600, work, Some((5000, 5000)), screen::MARGIN);
    assert!(got.shrunk && got.moved);
    assert!(got.x.unwrap() + got.w <= 1366);
    assert!(got.y.unwrap() + got.h <= 728);
    // 뺀 모니터 자리는 버리고 가운데
    let m = screen::Monitors::from_env_text("0,0,1366,728").unwrap();
    let pl = screen::place_window(&m, 1360, 860, 900, 600, Some((4000, 3000)));
    assert_eq!((pl.x, pl.y), (Some((1366 - pl.w) / 2), Some((728 - pl.h) / 2)));
    // 둘째 모니터에 걸침
    let part = screen::fit_window(1000, 600, 900, 600, Some((1920, -4, 3840, 1028)), Some((3500, 900)), screen::MARGIN);
    assert!(part.x.unwrap() + part.w <= 3840);
    assert!(part.x.unwrap() >= 1920);
    assert_eq!(screen::fit_window(800, 600, 900, 600, None, None, screen::MARGIN).w, 800); // 모니터를 못 읽으면 그대로
}

#[test]
fn fit_golden_laptop_125_and_150() {
    let work = Some((0, 0, 1366, 728));
    for dpi in [1.25_f64, 1.5] {
        let (w, h, mw, mh) = ((1360.0 * dpi).round() as i64, (860.0 * dpi).round() as i64, (900.0 * dpi).round() as i64, (600.0 * dpi).round() as i64);
        let got = screen::fit_window(w, h, mw, mh, work, None, screen::MARGIN);
        assert!(got.w <= 1366 - 2 * screen::MARGIN);
        assert!(got.h <= 728 - 2 * screen::MARGIN);
        assert!(got.min_h <= got.h && got.min_w <= got.w);
        assert!(got.x.unwrap() >= 0 && got.x.unwrap() + got.w <= 1366);
        assert!(got.y.unwrap() >= 0 && got.y.unwrap() + got.h <= 728);
    }
    let g150 = screen::fit_window(2040, 1290, 1350, 900, work, None, screen::MARGIN);
    assert_eq!((g150.w, g150.h, g150.min_w, g150.min_h), (1350, 712, 1350, 712));
}

#[test]
fn monitors_pick_the_monitor_under_the_point_or_the_nearest() {
    // 모니터 둘(왼쪽 1920×1040, 오른쪽 1366×728)을 가짜로 — 점이 든 쪽, 둘 밖이면 가장 가까운 쪽
    let m = screen::Monitors { areas: vec![(0, 0, 1920, 1040), (1920, 0, 3286, 728)], cursor: Some((100, 100)) };
    assert_eq!(m.work_area(None), Some((0, 0, 1920, 1040)));
    assert_eq!(m.work_area(Some((2500, 300))), Some((1920, 0, 3286, 728)));
    assert_eq!(m.work_area(Some((9000, 300))), Some((1920, 0, 3286, 728)));
    assert_eq!(m.work_area(Some((-500, 900))), Some((0, 0, 1920, 1040)));
    assert_eq!(screen::Monitors::default().work_area(None), None);
    // 기억한 자리가 둘째 모니터 안이면 그 모니터에 맞춘다
    let pl = screen::place_window(&m, 1000, 600, 600, 400, Some((2000, 100)));
    assert_eq!(pl.work, Some((1920, 0, 3286, 728)));
    assert_eq!((pl.x, pl.y), (Some(2000), Some(100)));
    assert!(screen::Monitors::from_env_text("0,0,100").is_none());
    assert!(screen::Monitors::from_env_text("0,0,0,10").is_none());
}

#[test]
fn inside_requires_a_visible_title_bar() {
    let rects = [(0, 0, 1920, 1040)];
    assert!(screen::inside(Some((100, 100)), (800, 600), &rects));
    assert!(!screen::inside(Some((4000, 3000)), (800, 600), &rects));
    assert!(!screen::inside(None, (800, 600), &rects));
    assert!(!screen::inside(Some((100, 100)), (800, 600), &[]));
}

// ---- tracker (test_drawbom_float_window.py TrackerTest)

#[derive(Default)]
struct Fake {
    opened: Vec<String>,
    spawn_ok: bool,
    log: Vec<String>,
}

impl tracker::Driver for Fake {
    fn is_open(&self, iid: &str) -> bool {
        self.opened.iter().any(|x| x == iid)
    }
    fn spawn(&mut self, iid: &str) -> bool {
        self.log.push(format!("spawn {iid}"));
        if self.spawn_ok {
            self.opened.push(iid.to_string());
        }
        self.spawn_ok
    }
    fn bring(&mut self, iid: &str) -> bool {
        self.log.push(format!("bring {iid}"));
        true
    }
}

#[test]
fn tracker_open_then_close_restores() {
    let mut d = Fake { spawn_ok: true, ..Default::default() };
    let mut t = tracker::Tracker::default();
    assert_eq!(t.open("todo#2", &mut d), tracker::Opened::Opened);
    assert!(t.is_floating("todo#2"));
    assert_eq!(d.log, vec!["spawn todo#2"]);
    d.opened.clear(); // 새 창이 닫힘
    assert!(t.closed("todo#2")); // 화면이 본문을 새로 만든다 — 자료 다시 읽기
    assert!(!t.is_floating("todo#2"));
    assert!(!t.closed("todo#2"));
}

#[test]
fn tracker_spawn_failed_is_not_recorded() {
    let mut d = Fake::default();
    let mut t = tracker::Tracker::default();
    assert_eq!(t.open("todo", &mut d), tracker::Opened::Failed);
    assert!(!t.is_floating("todo"));
}

#[test]
fn tracker_second_open_brings_front() {
    let mut d = Fake { spawn_ok: true, ..Default::default() };
    let mut t = tracker::Tracker::default();
    t.open("todo", &mut d);
    d.log.clear();
    assert_eq!(t.open("todo", &mut d), tracker::Opened::Front); // 두 번 띄우지 않는다
    assert_eq!(d.log, vec!["bring todo"]);
    assert!(t.front("todo", &mut d));
    assert!(!t.front("shortcuts", &mut d));
}

#[test]
fn tracker_already_open_elsewhere_and_forget() {
    let mut d = Fake { spawn_ok: true, opened: vec!["todo".into()], ..Default::default() };
    let mut t = tracker::Tracker::default();
    assert_eq!(t.open("todo", &mut d), tracker::Opened::Front);
    assert!(!d.log.iter().any(|l| l.starts_with("spawn")));
    assert_eq!(t.ids(), vec!["todo".to_string()]);
    t.forget("todo"); // 본 창에서 탭을 닫음 — 되돌리지 않는다
    assert!(!t.closed("todo"));
}

// ---- clockstyle (test_drawbom_v160.py ClockStylePureTest)

#[test]
fn clock_default_text_matches_old_clock() {
    let st = CS::Style::default();
    let now = dt(2026, 10, 2, 9, 5, 7);
    assert_eq!(CS::time_text(now, &st), "오전 9:05:07");
    assert_eq!(CS::date_text(now, &st), "2026년 10월 2일 금요일");
    assert_eq!(CS::time_text(dt(2026, 10, 2, 0, 0, 0), &st), "오전 12:00:00");
    assert_eq!(CS::time_text(dt(2026, 10, 2, 23, 59, 59), &st), "오후 11:59:59");
    assert_eq!(CS::norm_scale(Some(&json!("large")), 1.0), 1.5);
    assert_eq!(CS::size_name(1.0), "normal");
}

#[test]
fn clock_scale_bounds_and_bad_style() {
    assert_eq!(CS::norm_scale(Some(&json!(99)), 1.0), CS::SCALE_MAX);
    assert_eq!(CS::norm_scale(Some(&json!(-1)), 1.0), CS::SCALE_MIN);
    assert_eq!(CS::norm_scale(Some(&json!(true)), 1.0), 1.0);
    assert_eq!(CS::norm_scale(Some(&json!(1.234)), 1.0), 1.2);
    assert_eq!(CS::scale_step(CS::SCALE_MAX, 1), CS::SCALE_MAX); // 끝에서 멈춤(돌아가지 않음)
    assert_eq!(CS::scale_step(1.0, -1), 0.9);
    assert_eq!(CS::scale_label(1.5), "150%");
    let st = CS::norm_style(Some(&json!({"seconds": "아니", "font": "궁서", "rounding": 99, "bg_alpha": 0, "ticks": "7"})));
    assert_eq!((st.seconds, st.font.as_str(), st.rounding, st.bg_alpha, st.ticks.as_str()), (true, "title", CS::ROUND_MAX, 0.2, "12"));
    let now = dt(2026, 10, 2, 10, 0, 0);
    let off = CS::norm_style(Some(&json!({"date": false, "weekday": false})));
    assert_eq!(CS::date_text(now, &off), "");
    assert!(CS::tick_marks("none").is_empty());
    assert_eq!(CS::tick_marks("60").len(), 60);
    assert_eq!(CS::tick_marks("12")[3], (3, 12, true));
}

#[test]
fn clock_golden_options_and_next_line() {
    let now = dt(2026, 10, 2, 14, 5, 9);
    let s = |v: Value| CS::norm_style(Some(&v));
    assert_eq!(CS::time_text(now, &s(json!({"hour24": true}))), "14:05:09");
    assert_eq!(CS::time_text(now, &s(json!({"seconds": false, "ampm": false}))), "2:05");
    assert_eq!(CS::date_text(now, &s(json!({"weekday": false}))), "2026년 10월 2일");
    assert_eq!(CS::analog_lines(now, &CS::Style::default()), ("2026-10-02".to_string(), "금요일".to_string()));
    let board = crate::tools::todo::board::default_board();
    let t1 = obj(json!({"id": "a", "title": "회의", "alarm": {"on": true, "date": "2026-10-02", "time": "15:00"}}));
    let t2 = obj(json!({"id": "b", "title": "보고", "due": "2026-10-03"}));
    assert_eq!(CS::next_line(&[t1.clone(), t2.clone()], &board, now), "알람 15:00 회의");
    assert_eq!(CS::next_line(&[t2], &board, now), "다음 할 일 10/03 보고");
    assert_eq!(CS::next_line(&[], &board, now), "");
}

#[test]
fn clock_style_save_load_keeps_other_keys_and_ignores_unknown() {
    let (_d, p) = tmp_settings();
    crate::settings::update_section("clock", &json!({"desktop": {"on": true}, "extra": 1}), Some(&p)).unwrap();
    let st = CS::save_style(&json!({"ticks": "60", "unknown": 5, "seconds": false}), Some(&p)).unwrap();
    assert_eq!((st.ticks.as_str(), st.seconds), ("60", false));
    let sec = crate::settings::get_section("clock", Some(&p));
    assert_eq!(sec["extra"], 1);
    assert_eq!(sec["desktop"]["on"], true);
    assert!(sec["style"].get("unknown").is_none());
    assert_eq!(CS::load_style(Some(&p)), st);
    assert_ne!(CS::toggle(&st, "show_next").show_next, st.show_next);
}

// ---- breaks (test_drawbom_v070.py BreaksTest)

#[test]
fn breaks_rules() {
    let items = breaks::norm_list(Some(&json!([
        {"name": "점심", "start": "12:00", "end": "13:00"},
        {"name": "오후", "start": "9:5", "end": "10:00"},
        {"name": "겹침", "start": "12:30", "end": "12:45", "days": [0]},
        {"name": "거꾸로", "start": "15:00", "end": "14:00"}
    ])));
    let names: Vec<&str> = items.iter().map(|i| i["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["점심", "겹침", "거꾸로", "오후"]); // 시작 순(틀린 시각은 뒤)
    assert_eq!(items[0]["days"], json!([0, 1, 2, 3, 4]));
    let probs = breaks::problems(&items);
    assert!(probs.iter().any(|p| p.contains("HH:MM")));
    assert!(probs.iter().any(|p| p.contains("늦거나 같습니다")));
    assert!(probs.iter().any(|p| p.contains("겹칩니다")));
    let st = breaks::status(&items, dt(2026, 9, 28, 12, 10, 0)); // 월요일
    assert_eq!((st.active.as_ref().unwrap()["name"].as_str().unwrap(), st.left), ("점심", 50));
    assert!(st.text.contains("남은 50분"));
    let st = breaks::status(&items, dt(2026, 9, 28, 11, 0, 0));
    assert_eq!((st.next.as_ref().unwrap()["name"].as_str().unwrap(), st.until), ("점심", 60));
    assert!(st.text.contains("다음 점심까지 1시간"));
    assert_eq!(breaks::status(&items, dt(2026, 9, 27, 12, 10, 0)).text, ""); // 일요일 — 없음
    let evs = breaks::events(&items, dt(2026, 9, 28, 11, 59, 0), dt(2026, 9, 28, 13, 1, 0));
    let pairs: Vec<(breaks::Kind, String)> = evs.iter().map(|(k, i, _)| (*k, i["name"].as_str().unwrap().to_string())).collect();
    assert_eq!(&pairs[..2], &[(breaks::Kind::Start, "점심".to_string()), (breaks::Kind::Start, "겹침".to_string())]);
    assert!(pairs.contains(&(breaks::Kind::End, "점심".to_string())));
}

#[test]
fn breaks_save_load_and_notice_flow() {
    let (_d, p) = tmp_settings();
    let all = json!([0, 1, 2, 3, 4, 5, 6]);
    breaks::save(&json!([{"name": "점심", "start": "12:00", "end": "13:00", "days": all}, {"name": "조용", "start": "15:00", "end": "15:10", "days": all, "notify": false}]), Some(&p)).unwrap();
    let items = breaks::load(Some(&p));
    assert_eq!(items.iter().map(|i| i["name"].as_str().unwrap()).collect::<Vec<_>>(), ["점심", "조용"]);
    assert!(crate::settings::get_section("clock", Some(&p)).get("breaks").is_some());
    // BreakService.check 와 같은 흐름: 켠 알림만 제목을 만든다
    let mut shown = vec![];
    for (since, now) in [(dt(2026, 9, 29, 11, 59, 0), dt(2026, 9, 29, 12, 1, 0)), (dt(2026, 9, 29, 12, 1, 0), dt(2026, 9, 29, 15, 20, 0))] {
        for (k, it, _t) in breaks::events(&items, since, now) {
            if it["notify"] == json!(true) {
                shown.push(breaks::notice_text(k, &it).0);
            }
        }
    }
    assert_eq!(shown, ["쉬는 시간 — 점심", "쉬는 시간 끝 — 점심"]);
}

#[test]
fn breaks_helpers() {
    assert_eq!(breaks::parse_hm("12:00"), Some(720));
    assert_eq!(breaks::parse_hm(" 9 : 05 "), Some(545));
    assert_eq!(breaks::parse_hm("24:00"), None);
    assert_eq!(breaks::parse_hm("9:5"), None);
    assert_eq!(breaks::fmt_hm(1500), "01:00");
    assert_eq!(breaks::fmt_span(90), "1시간 30분");
    assert_eq!(breaks::fmt_span(120), "2시간");
    let a = breaks::new_item(&[], "12:00", "13:00", "");
    let b = breaks::new_item(std::slice::from_ref(&a), "12:00", "13:00", "");
    assert_eq!((a["id"].as_str(), b["id"].as_str()), (Some("b1"), Some("b2")));
    assert_eq!(breaks::label(&obj(json!({"name": "", "start": "12:00", "end": "13:00"}))), "쉬는 시간 12:00~13:00");
}

// ---- desk (test_drawbom_v160.py DeskWidgetTest · test_drawbom_v1140_clock.py)

#[test]
fn desk_old_state_and_menu_ids() {
    let st = desk::norm_state(Some(&json!({"on": true, "size": "large"})));
    assert_eq!((st.scale, st.ontop), (1.5, true)); // 옛 단계 → 배율, 맨 위 기본 켬(옛 동작)
    assert_eq!(desk::apply_menu(&st, 11).state.scale, 0.7);
    let items = desk::menu_items(&st, &CS::Style::default());
    assert!(items.contains(&desk::MenuItem::Item { id: 13, text: "크기: 크게".into(), checked: true }));
    assert!(!desk::apply_menu(&st, desk::MENU_CLOSE).state.on);
    assert!(items.contains(&desk::MenuItem::Item { id: desk::MENU_CLOSE, text: "위젯 닫기".into(), checked: false }));
}

#[test]
fn desk_scale_menu_bounds_and_signals() {
    let st = desk::norm_state(Some(&json!({"scale": CS::SCALE_MAX})));
    assert_eq!(desk::apply_menu(&st, desk::MENU_BIGGER).state.scale, CS::SCALE_MAX);
    assert_eq!(desk::apply_menu(&st, desk::MENU_SCALE100).state.scale, 1.0);
    assert!(!desk::apply_menu(&st, desk::MENU_TOP).state.ontop);
    assert_eq!(desk::apply_menu(&st, desk::MENU_SHOW0).show, Some("seconds"));
    assert_eq!(desk::apply_menu(&st, desk::MENU_SETTINGS).action, Some("settings"));
    assert_eq!(desk::apply_menu(&st, desk::MENU_LAUNCHER).action, Some("launcher"));
    assert!(desk::apply_menu(&st, desk::MENU_HIDE).state.menu_hidden);
    assert_eq!(desk::apply_menu(&st, 23).state.opacity, 0.7);
    assert_eq!(desk::apply_menu(&st, 2).state.mode, "analog");
}

fn pos_choice(label: &str) -> i64 {
    desk::MENU_POS0 + desk::pos_items().iter().position(|x| x.1 == label).unwrap() as i64
}

#[test]
fn desk_position_menu_moves_and_keeps_lock() {
    let base = desk::norm_state(Some(&json!({"on": true, "locked": true, "x": 5, "y": 6})));
    let new = desk::apply_menu(&base, pos_choice("앱 안 떠 있는 창"));
    assert_eq!((new.move_to, new.state.on, new.state.locked), (Some("float"), false, true));
    assert_eq!((new.state.x, new.state.y), (5, 6));
    let unlocked = desk::norm_state(Some(&json!({"on": true, "x": 120, "y": 80, "scale": 1.4})));
    assert_eq!(desk::apply_menu(&unlocked, pos_choice("탭 안 왼쪽 위")).move_to, Some("tl"));
    assert_eq!(desk::apply_menu(&unlocked, pos_choice("바탕화면 시계(창 밖)")).move_to, None);
    assert_eq!(desk::pos_items().len(), 6); // 끌어 놓은 자리(free)는 탭에서만
}

#[test]
fn desk_lock_toggle_changes_only_locked_and_records_position() {
    let st = desk::norm_state(Some(&json!({"on": true, "x": 10, "y": 20, "opacity": 0.7, "ontop": false})));
    let lock_item = |s: &desk::DeskState| desk::menu_items(s, &CS::Style::default()).into_iter().find(|i| matches!(i, desk::MenuItem::Item { id, .. } if *id == desk::MENU_LOCK)).unwrap();
    assert_eq!(lock_item(&st), desk::MenuItem::Item { id: desk::MENU_LOCK, text: desk::LOCK_LABEL.into(), checked: false });
    let on = desk::apply_menu(&st, desk::MENU_LOCK).state;
    assert_eq!(desk::state_delta(&on, &st), json!({"locked": true})); // 한 항목만 바뀜
    assert!(!desk::can_drag(&on));
    let off = desk::apply_menu(&on, desk::MENU_LOCK).state;
    assert!(!off.locked && desk::can_drag(&off));
    // 위치 고정을 켤 때 지금 자리를 같이 남긴다
    let l = desk::norm_state(Some(&json!({"x": 1, "y": 2, "locked": true})));
    let at = desk::lock_position(&l, Some((400, 300)));
    assert_eq!((at.x, at.y), (400, 300));
    assert_eq!(desk::lock_position(&l, None).x, 1);
    assert_eq!(desk::lock_position(&desk::norm_state(Some(&json!({"x": 1, "y": 2}))), Some((9, 9))).x, 1);
}

#[test]
fn desk_old_settings_without_lock_mean_unlocked_and_save_reload_keeps() {
    let (_d, p) = tmp_settings();
    crate::settings::update_section("clock", &json!({"desktop": {"on": true, "x": 33, "y": 44, "mode": "analog"}}), Some(&p)).unwrap();
    let st = desk::load_state(Some(&p));
    assert!(!st.locked);
    assert_eq!((st.x, st.y, st.mode.as_str()), (33, 44, "analog"));
    assert!(!desk::norm_state(Some(&json!({"locked": "yes"}))).locked); // 잘못된 값 = 꺼짐
    assert!(!desk::norm_state(None).locked);
    // 잠그고 저장 → 다시 읽어도 같다
    let st = desk::save_state(&json!({"on": true, "x": 640, "y": 360, "scale": 1.2, "mode": "analog"}), Some(&p)).unwrap();
    let new = desk::lock_position(&desk::apply_menu(&st, desk::MENU_LOCK).state, Some((700, 380)));
    desk::save_state(&desk::state_delta(&new, &st), Some(&p)).unwrap();
    let again = desk::load_state(Some(&p));
    assert_eq!((again.locked, again.x, again.y, again.scale, again.mode.as_str(), again.on), (true, 700, 380, 1.2, "analog", true));
    assert_eq!(crate::settings::get_section("clock", Some(&p))["desktop"]["locked"], true);
}

#[test]
fn desk_state_key_order_and_clamps() {
    let st = desk::norm_state(Some(&json!({"opacity": 0.1, "x": 99999, "y": -30000, "mode": "x", "size": "huge"})));
    assert_eq!((st.opacity, st.x, st.y, st.mode.as_str(), st.size.as_str()), (0.3, 40, 40, "digital", "normal"));
    let keys: Vec<String> = desk::DeskState::default().to_value().as_object().unwrap().keys().cloned().collect();
    assert_eq!(keys, ["on", "x", "y", "mode", "size", "opacity", "keep", "menu_hidden", "scale", "ontop", "locked"]);
}

#[test]
fn clock_pos_state_normalizes() {
    let got = desk::clock_pos_state(Some(&json!({"clock_pos": "float", "clock_xy": [2, -1], "clock_float": {"x": 5.9, "bg": "clear"}})));
    assert_eq!(got, json!({"pos": "float", "xy": [1.0, 0.0], "float": {"x": 5, "y": 90, "bg": "clear"}}));
    assert_eq!(desk::clock_pos_state(None), json!({"pos": "tr", "xy": [1.0, 0.0], "float": {"x": 60, "y": 90, "bg": "solid"}}));
    assert_eq!(desk::clock_pos_state(Some(&json!({"clock_pos": "없음"})))["pos"], "tr");
}

// ---- control (test_drawbom_v180_float.py MemberTest.app_side · ReviewA2 · ListTest)

#[test]
fn control_app_side_off_survives_restart_and_relaunch_clears() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("float_bundle.json");
    assert_eq!(control::app_start(&p), "start");
    control::stop_all(&p).unwrap();
    assert_eq!(control::app_start(&p), "off"); // 앱을 다시 켜도 꺼 둠
    let c = control::read_control(&p).unwrap();
    assert!(c.off && c.gen == 1);
    let c = control::relaunch(&p).unwrap();
    assert!(!c.off && c.restarts.is_empty() && c.alert.is_empty());
    assert_eq!(control::app_start(&p), "start");
}

#[test]
fn control_stop_for_update_resumes_only_when_not_user_off() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("float_bundle.json");
    assert!(control::stop_for_update(&p).unwrap());
    assert_eq!(control::app_start(&p), "start"); // resume 이면 풀고 띄운다
    let c = control::read_control(&p).unwrap();
    assert!(!c.off && !c.resume);
    control::stop_all(&p).unwrap(); // 사용자가 꺼 둠
    assert!(!control::stop_for_update(&p).unwrap()); // 그대로
    assert_eq!(control::app_start(&p), "off");
}

#[test]
fn control_corrupt_file_moved_aside_and_no_change_no_write() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("float_bundle.json");
    std::fs::write(&p, "{깨짐").unwrap();
    assert!(control::read_control(&p).is_none()); // 깨짐 = 모름
    let c = control::stop_all(&p).unwrap();
    assert!(c.off);
    assert!(d.path().join("float_bundle.json.bad").exists());
    let before = std::fs::metadata(&p).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(30));
    control::update_control(&p, |_| false).unwrap();
    assert_eq!(std::fs::metadata(&p).unwrap().modified().unwrap(), before); // 바꿀 것 없음 — 쓰지 않는다
}

#[test]
fn control_norm_keeps_known_keys_and_caps_restarts() {
    let many: Vec<Value> = (0..25).map(|i| json!({"m": i as f64, "t": 1.0})).collect();
    let c = control::norm_control(Some(&json!({"gen": 3, "off": true, "restarts": many, "alert": "경고", "host_req": 12.5, "resume": true})));
    assert_eq!((c.gen, c.off, c.restarts.len(), c.alert.as_str(), c.host_req, c.resume), (3, true, 20, "경고", Some(12.5), true));
    assert_eq!(c.restarts[0]["m"], 5.0); // 뒤 20개
    assert_eq!(control::norm_restart(&json!(7)), Some(json!({"m": null, "t": 7.0}))); // 옛 모양(숫자 하나 = 벽시계)
    assert_eq!(control::norm_restart(&json!("x")), None);
    assert_eq!(control::norm_control(Some(&json!({"gen": -1}))).gen, 0);
    assert_eq!(control::split_key("meeting:abc"), ("meeting", "abc"));
    assert_eq!(control::split_key("clock"), ("clock", ""));
}

#[test]
fn control_desired_keys_from_saved_state() {
    use crate::tools::todo::schedule::{ItemKind, ItemStore};
    let d = tempfile::tempdir().unwrap();
    let (_sd, sp) = tmp_settings();
    let st = ItemStore::new(ItemKind::Meet, d.path());
    let dir = d.path().join(crate::tools::todo::schedule::MEET_DIR);
    std::fs::create_dir_all(&dir).unwrap();
    let mk = |id: &str, title: &str, on: bool, deleted: bool| {
        let m = json!({"id": id, "date": "2026-10-06", "title": title, "desk": {"on": on}, "deleted": deleted});
        std::fs::write(dir.join(format!("{id}.json")), serde_json::to_string(&m).unwrap()).unwrap();
    };
    mk("m1", "주간", true, false);
    mk("m2", "지운 회의", true, true);
    mk("m3", "안 띄운 회의", false, false);
    let _ = st;
    crate::settings::update_section("clock", &json!({"desktop": {"on": true}}), Some(&sp)).unwrap();
    assert_eq!(control::desired_keys(Some(d.path()), Some(&sp)), ["meeting:m1", "clock"]);
    crate::settings::update_section("clock", &json!({"desktop": {"on": false}}), Some(&sp)).unwrap();
    assert_eq!(control::desired_keys(Some(d.path()), Some(&sp)), ["meeting:m1"]);
}

// ---- alarm (원본 ui/alarm_ui.py AlarmService — 서비스 틀)

fn alarm_store(at: &str) -> (tempfile::TempDir, crate::tools::todo::store::Store, String) {
    use crate::tools::todo::{board::default_board, rng::Sys, store::Store, task::{new_task, NewOpts}};
    let d = tempfile::tempdir().unwrap();
    let store = Store::new(d.path().join("todo"));
    let n = dt(2026, 9, 29, 8, 0, 0);
    let mut t = new_task("회의", n, &default_board(), &[], &NewOpts::default(), &mut Sys::new());
    t.insert("alarm".into(), json!({"on": true, "date": "2026-09-29", "time": at}));
    store.save_task(&mut t.clone(), n).unwrap();
    let id = t["id"].as_str().unwrap().to_string();
    (d, store, id)
}

#[test]
fn alarm_service_rings_once_then_snooze_and_turn_off() {
    let (_d, store, id) = alarm_store("09:30");
    let mut svc = alarm::Service::new(dt(2026, 9, 29, 8, 0, 0));
    assert!(svc.check(&store, dt(2026, 9, 29, 9, 0, 0)).unwrap().is_none()); // 아직
    let shown = svc.check(&store, dt(2026, 9, 29, 9, 30, 5)).unwrap().unwrap();
    assert_eq!((shown.kind, shown.rows.len(), shown.rows[0].title.as_str()), (alarm::Kind::Live, 1, "회의"));
    assert!(svc.check(&store, dt(2026, 9, 29, 9, 30, 25)).unwrap().is_none()); // 차지했으니 다시 울리지 않음
    assert!(alarm::snooze(&store, &id, dt(2026, 9, 29, 9, 31, 0)).unwrap());
    assert!(svc.check(&store, dt(2026, 9, 29, 9, 45, 0)).unwrap().is_some()); // 10분 뒤 다시
    assert!(alarm::turn_off(&store, &id, dt(2026, 9, 29, 9, 46, 0)).unwrap());
    assert!(svc.check(&store, dt(2026, 9, 29, 10, 30, 0)).unwrap().is_none());
    assert!(!alarm::snooze(&store, "없는id", dt(2026, 9, 29, 9, 31, 0)).unwrap());
    assert_eq!(alarm::window_title(alarm::Kind::Missed), "놓친 알람");
}

#[test]
fn alarm_service_first_check_reports_missed() {
    let (_d, store, _id) = alarm_store("09:30");
    let mut svc = alarm::Service::new(dt(2026, 9, 29, 10, 0, 0)); // 앱을 켠 시각이 알람보다 뒤
    let shown = svc.check(&store, dt(2026, 9, 29, 10, 0, 5)).unwrap().unwrap();
    assert_eq!(shown.kind, alarm::Kind::Missed);
    assert_eq!(shown.rows[0].to_value()["text"], "09/29 09:30");
}

// ---- 쉬는 시간 알림 서비스(test_drawbom_v070.py test_save_load_and_service)

#[test]
fn break_service_notifies_start_and_end_but_not_silenced() {
    let items = breaks::norm_list(Some(&json!([
        {"name": "점심", "start": "12:00", "end": "13:00", "days": [0, 1, 2, 3, 4, 5, 6]},
        {"name": "조용", "start": "15:00", "end": "15:10", "days": [0, 1, 2, 3, 4, 5, 6], "notify": false}
    ])));
    let mut svc = alarm::BreakService::new(dt(2026, 9, 29, 11, 59, 0));
    let a = svc.check(&items, dt(2026, 9, 29, 12, 1, 0));
    let b = svc.check(&items, dt(2026, 9, 29, 15, 20, 0)); // 끝·조용(알림 끔)
    let titles: Vec<&str> = a.iter().chain(b.iter()).map(|n| n.title.as_str()).collect();
    assert_eq!(titles, ["쉬는 시간 — 점심", "쉬는 시간 끝 — 점심"]);
    assert_eq!((a[0].kind, a[0].name.as_str(), a[0].hm.as_str()), (breaks::Kind::Start, "점심", "12:00"));
    assert_eq!(a[0].text, "점심 시작(12:00~13:00)");
    assert!(svc.check(&items, dt(2026, 9, 29, 15, 21, 0)).is_empty()); // 이미 본 구간은 다시 알리지 않는다
}

#[test]
fn ring_beeps_once_with_asterisk() {
    struct Fake(Vec<u32>);
    impl alarm::Beeper for Fake {
        fn beep(&mut self, kind: u32) {
            self.0.push(kind);
        }
    }
    let mut f = Fake(vec![]);
    alarm::ring(&mut f);
    assert_eq!(f.0, [0x40]); // desk_clock.py MessageBeep(0x40)
}

// ---- 시계 바늘·글자 크기(test_drawbom_v040_stage2.py ClockPureTest.test_text_and_hands · test_drawbom_clock_v161.py FontSizePureTest)

#[test]
fn clock_hands_directions() {
    let h = CS::clock_hands(dt(2026, 9, 29, 3, 0, 0), 50.0, 50.0, 40.0);
    assert!((h.hour.1 - 50.0).abs() < 1e-5 && h.hour.0 > 50.0); // 3시 — 시침이 오른쪽
    assert!((h.minute.0 - 50.0).abs() < 1e-5 && h.minute.1 < 50.0); // 0분 — 분침이 위
    let h = CS::clock_hands(dt(2026, 9, 29, 12, 0, 30), 50.0, 50.0, 40.0);
    assert!(h.second.1 > 50.0 && (h.second.0 - 50.0).abs() < 1e-5); // 30초 — 초침이 아래
}

#[test]
fn digital_font_k_golden_and_same_size_across_fonts() {
    let px = [("title", 26.0), ("normal", 20.0), ("bold", 20.0), ("mono", 19.0)];
    let size = |role: &str, scale: f64| match CS::digital_font_k(role, Some(&json!(scale)), &px) {
        Some(0.0) => 20.0,
        k => (px.iter().find(|x| x.0 == role).unwrap().1 * k.unwrap_or(1.0)).round(),
    };
    for scale in [0.5, 0.8, 1.0, 1.3, 1.5, 2.2, 3.0] {
        let sizes: Vec<f64> = ["title", "normal", "bold", "mono"].iter().map(|r| size(r, scale)).collect();
        let (mx, mn) = (sizes.iter().cloned().fold(f64::MIN, f64::max), sizes.iter().cloned().fold(f64::MAX, f64::min));
        assert!(mx - mn <= 1.0, "{scale} {sizes:?}"); // 글꼴을 바꿔도 크기 그대로
    }
    assert_eq!(CS::digital_font_k("title", Some(&json!(0.7)), &px), Some(0.0)); // 작게 = 기본(본문) 글꼴
    assert_eq!(CS::digital_font_k("title", Some(&json!(1.0)), &px), None); // 보통 = 제목 그대로
    assert_eq!(CS::digital_font_k("title", Some(&json!(1.5)), &px), Some(1.6)); // 크게 = 제목 1.6배
    assert_eq!(CS::digital_px(Some(&json!(1.3)), 26.0, 20.0).round(), 34.0);
    assert_eq!(CS::digital_px(Some(&json!("x")), 26.0, 20.0), 26.0); // 모르는 값 = 100%
}

#[test]
fn analog_px_steps_and_continuous() {
    assert_eq!(CS::analog_px(1.0, 20.0), 58); // 보통 2.9em
    assert_eq!(CS::analog_px(0.7, 20.0), 40); // 작게 2.0em
    assert_eq!(CS::analog_px(1.5, 20.0), 88); // 크게 4.4em
    assert_eq!(CS::analog_px(2.0, 20.0), 116); // 연속 배율 = 보통 × 배율
    assert_eq!(CS::analog_px(0.5, 10.0), 28); // 바닥 28px
}

#[test]
fn desk_tick_value_digital_and_analog() {
    let st = desk::DeskState::default();
    let style = CS::Style::default();
    let v = desk::tick_value(&st, &style, dt(2026, 9, 29, 7, 5, 3));
    assert_eq!((v["time"].as_str(), v["date"].as_str()), (Some("오전 7:05:03"), Some("2026년 9월 29일 화요일"))); // 원본 시험 같은 입력·기대값
    assert_eq!((v["a_date"].as_str(), v["a_day"].as_str()), (Some("2026-09-29"), Some("화요일")));
    assert_eq!(v["diam"], 58);
    assert_eq!(v["time_px"].as_f64(), Some(34.0));
    assert_eq!(v["ticks"].as_array().map(Vec::len), Some(12));
    assert_eq!(v["scale_label"], "100%");
}

// ---- 회의 바탕 창(test_drawbom_v170.py test_golden_desk_restore_and_args · L170-7 · test_drawbom_v180_float.py ReviewA1)

mod meet {
    use std::cell::RefCell;

    use super::*;
    use crate::float::meet_desk as MD;
    use crate::tools::todo::schedule::{ItemKind, ItemStore, MEET_DIR};

    fn store_with(items: &[(&str, bool, bool, Value)]) -> (tempfile::TempDir, ItemStore) {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join(MEET_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        for (id, on, deleted, extra) in items {
            let mut m = json!({"id": id, "date": "2026-10-06", "title": "회의", "desk": {"on": on}, "deleted": deleted});
            for (k, v) in extra.as_object().cloned().unwrap_or_default() {
                m["desk"][k] = v;
            }
            std::fs::write(dir.join(format!("{id}.json")), serde_json::to_string(&m).unwrap()).unwrap();
        }
        let st = ItemStore::new(ItemKind::Meet, d.path());
        (d, st)
    }

    fn desk_of(st: &ItemStore, id: &str) -> Obj {
        st.load(id).unwrap().get("desk").and_then(Value::as_object).cloned().unwrap()
    }

    const T: f64 = 1000.0;

    #[test]
    fn restore_ids_and_should_close() {
        let (_d, st) = store_with(&[("m1", true, false, json!({})), ("m2", false, false, json!({})), ("m3", true, true, json!({}))]);
        let all = st.load_all().0;
        assert_eq!(MD::restore_ids(&all, &|_| false), ["m1"]); // 띄움만 — 안 띄움·지움은 뺀다
        assert!(MD::restore_ids(&all, &|_| true).is_empty()); // 이미 떠 있으면 다시 띄우지 않는다
        assert!(MD::should_close(None));
        assert!(MD::should_close(st.load("m2").as_ref())); // 내림
        assert!(MD::should_close(st.load("m3").as_ref())); // 지움
        assert!(!MD::should_close(st.load("m1").as_ref()));
    }

    #[test]
    fn desk_move_after_app_hide_keeps_off() {
        // L170-7 — 앱이 내린(on=false) 뒤에 창이 자리를 옮겨도 내림을 덮지 않는다
        let (_d, st) = store_with(&[("m1", true, false, json!({}))]);
        let mut ds = MD::DeskState::new(st.load("m1").unwrap()); // 창의 캐시(on=true)
        st.save_desk("m1", &obj(json!({"on": false})), dt(2026, 10, 6, 9, 0, 0)).unwrap(); // 앱에서 내림
        ds.change(&[("x", json!(300)), ("y", json!(200))], 0.0, T);
        assert!(ds.save(&st, T, dt(2026, 10, 6, 9, 0, 1)));
        let d = desk_of(&st, "m1");
        assert_eq!((d["on"].as_bool(), d["x"].as_i64(), d["y"].as_i64()), (Some(false), Some(300), Some(200)));
        assert!(MD::should_close(Some(&ds.m)));
    }

    #[test]
    fn app_toggle_keeps_window_position() {
        let (_d, st) = store_with(&[("m1", false, false, json!({"x": 10, "w": 400}))]);
        let mut ds = MD::DeskState::new(st.load("m1").unwrap());
        ds.change(&[("x", json!(777)), ("w", json!(500)), ("ontop", json!(true))], 0.0, T);
        assert!(ds.save(&st, T, dt(2026, 10, 6, 9, 0, 0)));
        st.save_desk("m1", &obj(json!({"on": true})), dt(2026, 10, 6, 9, 0, 1)).unwrap(); // 앱이 켬
        let d = desk_of(&st, "m1");
        assert_eq!((d["on"].as_bool(), d["x"].as_i64(), d["w"].as_i64(), d["ontop"].as_bool()), (Some(true), Some(777), Some(500), Some(true)));
        assert!(st.save_desk("없음", &obj(json!({"on": true})), dt(2026, 10, 6, 9, 0, 2)).unwrap().is_none());
    }

    #[test]
    fn close_button_saves_off_only() {
        let (_d, st) = store_with(&[("m1", true, false, json!({"x": 50, "h": 300}))]);
        let mut ds = MD::DeskState::new(st.load("m1").unwrap());
        st.save_desk("m1", &obj(json!({"h": 333})), dt(2026, 10, 6, 9, 0, 0)).unwrap(); // 다른 쪽이 크기를 바꿈
        ds.change(&[("on", json!(false))], 0.0, T);
        assert!(ds.save(&st, T, dt(2026, 10, 6, 9, 0, 1)));
        let d = desk_of(&st, "m1");
        assert_eq!((d["on"].as_bool(), d["x"].as_i64(), d["h"].as_i64()), (Some(false), Some(50), Some(333)));
        assert!(ds.keys().is_empty());
    }

    struct Flaky {
        fail: RefCell<bool>,
        got: RefCell<Vec<Obj>>,
        back: Obj,
    }
    impl MD::DeskStore for Flaky {
        fn save_desk(&self, _mid: &str, changes: &Obj, _now: NaiveDateTime) -> Result<Option<Obj>, String> {
            if *self.fail.borrow() {
                return Err("잠김".into());
            }
            self.got.borrow_mut().push(changes.clone());
            Ok(Some(self.back.clone()))
        }
    }

    #[test]
    fn close_ready_retries_until_saved() {
        let m = obj(json!({"id": "m1", "desk": {"on": true, "x": 1, "y": 2}}));
        let store = Flaky { fail: RefCell::new(true), got: RefCell::new(vec![]), back: obj(json!({"id": "m1", "desk": {"on": false, "x": 1, "y": 2}})) };
        let mut ds = MD::DeskState::new(m);
        ds.change(&[("on", json!(false))], 0.0, T);
        let at = dt(2026, 10, 6, 9, 0, 0);
        assert!(!ds.close_ready(&store, T + 1.0, at)); // 저장 실패 — 닫지 않는다
        assert_eq!(ds.keys().iter().collect::<Vec<_>>(), ["on"]);
        assert!(!ds.close_ready(&store, T + 2.0, at)); // 재시도 시각(RETRY_SEC=3) 전이라 건드리지 않는다
        *store.fail.borrow_mut() = false;
        assert!(ds.close_ready(&store, T + 100.0, at)); // 시각이 지나 저장 성공
        assert_eq!(store.got.borrow().as_slice(), [obj(json!({"on": false}))]); // 바꾼 값만
    }

    #[test]
    fn grip_pos_inside_and_clamped() {
        assert_eq!(MD::grip_pos(320, 260, 20, 18, MD::GRIP_INSET), (294, 236));
        assert_eq!(MD::grip_pos(10, 10, 20, 18, MD::GRIP_INSET), (0, 0));
    }
}

// ---- 탭 안 시계(R0707) — 원본 test_drawbom_v060_ui.py `test_positions`·test_drawbom_v160.py `test_regression_old_size_api_and_saved_size`(fit)·test_drawbom_v1360.py(고정)

#[test]
fn tab_clock_overlay_and_frac_roundtrip() {
    let xy = desk::overlay_xy([0.5, 0.25], [800.0, 600.0], [100.0, 40.0], 4.0);
    assert_eq!(xy, [350, 142]); // 4 + (800-100-8)*0.5 · 4 + (600-40-8)*0.25
    assert_eq!(desk::frac_of([xy[0] as f64, xy[1] as f64], [800.0, 600.0], [100.0, 40.0], 4.0), [0.5, 0.25]);
    assert_eq!(desk::overlay_xy([1.0, 1.0], [800.0, 600.0], [100.0, 40.0], 4.0), [696, 556]); // 오른쪽 아래 모서리 = 본문 안
    assert_eq!(desk::overlay_xy([1.0, 1.0], [50.0, 20.0], [100.0, 40.0], 4.0), [4, 4]); // 시계가 본문보다 크면 가장자리 간격만
    assert_eq!(desk::frac_of([-50.0, 9999.0], [800.0, 600.0], [100.0, 40.0], 4.0), [0.0, 1.0]); // 밖으로 끌어도 0~1
}

#[test]
fn tab_clock_fit_steps_by_old_sizes() {
    assert_eq!(desk::fit_scale(1.5, 1.5, true, false), Some(1.0)); // 좁으면 한 단계 작게(저장은 그대로)
    assert_eq!(desk::fit_scale(1.0, 1.5, true, false), Some(0.7));
    assert_eq!(desk::fit_scale(0.7, 1.5, true, false), None); // 맨 아래에서는 더 못 줄인다
    assert_eq!(desk::fit_scale(0.7, 1.5, false, true), Some(1.0)); // 넉넉하면 저장 쪽으로 한 단계
    assert_eq!(desk::fit_scale(1.0, 1.5, false, true), Some(1.5));
    assert_eq!(desk::fit_scale(1.5, 1.5, false, true), None);
    assert_eq!(desk::fit_scale(1.0, 1.2, false, true), Some(1.2)); // 저장 값을 넘지 않는다
    assert_eq!(desk::fit_scale(1.0, 1.0, true, true), Some(0.7)); // 좁음이 먼저
}

#[test]
fn tab_clock_state_defaults_and_legacy() {
    let d = desk::tab_clock_state(None);
    assert_eq!(d, json!({"pos": "tr", "xy": [1.0, 0.0], "float": {"x": 60, "y": 90, "bg": "solid"}, "mode": "digital", "size": "normal", "scale": 1.0, "scale_label": "100%", "locked": false, "controls_hidden": true}));
    // 옛 3단계 이름만 있으면 그 배율, 연속 배율이 있으면 그것
    assert_eq!(desk::tab_clock_state(Some(&json!({"clock_size": "large"})))["scale"], 1.5);
    assert_eq!(desk::tab_clock_state(Some(&json!({"clock_size": "large", "clock_scale": 1.4})))["scale"], 1.4);
    assert_eq!(desk::tab_clock_state(Some(&json!({"clock_scale": "x"})))["scale"], 1.0);
    assert_eq!(desk::tab_clock_state(Some(&json!({"clock": "analog", "clock_size": "huge"})))["mode"], "analog");
    // 단추 줄: 옛 판이 자동 저장한 '보임'(moved 없음)은 숨김, 고른 값(moved)은 지킨다
    assert_eq!(desk::tab_clock_state(Some(&json!({"clock_controls_hidden": false})))["controls_hidden"], true);
    assert_eq!(desk::tab_clock_state(Some(&json!({"clock_controls_hidden": false, "clock_controls_moved": true})))["controls_hidden"], false);
    assert_eq!(desk::tab_clock_state(Some(&json!({"clock_controls_moved": true})))["controls_hidden"], true);
    // 위치 고정은 참(true)일 때만
    assert_eq!(desk::tab_clock_state(Some(&json!({"clock_locked": true})))["locked"], true);
    assert_eq!(desk::tab_clock_state(Some(&json!({"clock_locked": 1})))["locked"], false);
    // 떠 있는 창 자리 x·y 는 정수만(bool 은 기본값 — 원본 `isinstance(x, int)` 가 bool 도 거르는 쪽과 같게)
    assert_eq!(desk::tab_clock_state(Some(&json!({"clock_float": {"x": true, "y": 7}})))["float"], json!({"x": 60, "y": 7, "bg": "solid"}));
}

/// 탭 시계가 바탕화면으로 내보낼 때(`float_clock_set_on` 이 저장하는 `{on, mode, size}`)는 저장돼 있던 배율·위치 같은 다른 키를 그대로 둔다 — 원본 desk_clock.py:100
#[test]
fn desk_save_on_mode_size_keeps_scale_and_other_keys() {
    let (_d, p) = tmp_settings();
    desk::save_state(&json!({"scale": 1.2, "x": 640, "y": 360, "opacity": 0.7}), Some(&p)).unwrap();
    let st = desk::save_state(&json!({"on": true, "mode": "analog", "size": "large"}), Some(&p)).unwrap();
    assert_eq!((st.on, st.mode.as_str(), st.size.as_str()), (true, "analog", "large"));
    assert_eq!((st.scale, st.x, st.y, st.opacity), (1.2, 640, 360, 0.7));
    let st = desk::save_state(&json!({"on": false, "mode": "엉뚱", "size": "huge"}), Some(&p)).unwrap(); // 잘못된 값은 norm_state 가 걸러 낸다
    assert_eq!((st.on, st.mode.as_str(), st.size.as_str()), (false, "digital", "normal"));
}

#[test]
fn tab_clock_set_pos_corners_and_xy() {
    assert_eq!(desk::tab_set_pos("bl", [0.3, 0.3], None), Some(("bl", [0.0, 1.0])));
    assert_eq!(desk::tab_set_pos("free", [0.3, 0.6], None), Some(("free", [0.3, 0.6])));
    assert_eq!(desk::tab_set_pos("free", [1.0, 0.0], Some([0.3, 9.0])), Some(("free", [0.3, 1.0])));
    assert_eq!(desk::tab_set_pos("float", [0.3, 0.6], None), Some(("float", [0.3, 0.6])));
    assert_eq!(desk::tab_set_pos("desktop", [0.3, 0.6], None), Some(("desktop", [0.3, 0.6])));
    assert_eq!(desk::tab_set_pos("없음", [0.3, 0.6], None), None);
}

#[test]
fn tab_clock_menu_items() {
    let m = desk::tab_menu("analog", 1.0, "tl", true, true, "solid", &CS::Style::default());
    let ids = |v: &Value| -> Vec<String> { v.as_array().unwrap().iter().filter_map(|x| x.get("id").and_then(Value::as_str).map(str::to_string)).collect() };
    let menu = &m["menu"];
    assert_eq!(ids(menu), ["mode_digital", "mode_analog", "lock", "bigger", "smaller", "scale_100", "settings", "controls"]);
    assert_eq!(menu[1], json!({"id": "mode_analog", "text": "아날로그", "checked": true}));
    assert_eq!(menu[2]["sub"], "위치 (지금: 탭 안 왼쪽 위)");
    assert_eq!(ids(&menu[2]["items"]), ["pos_tr", "pos_tl", "pos_br", "pos_bl", "pos_float", "pos_desktop"]); // 끌어 놓은 자리는 그 자리일 때만
    assert_eq!(menu[3], json!({"id": "lock", "text": "위치 고정", "checked": true}));
    assert_eq!(menu.as_array().unwrap().last().unwrap()["text"], "시계 메뉴 보이기"); // 숨겨 둔 상태
    // 바탕화면 시계 자리에서는 [위치 고정] 이 없다(바탕화면 시계 자기 메뉴 몫) · 끌어 놓은 자리는 그 자리일 때 항목이 생긴다
    let d = desk::tab_menu("digital", 1.5, "desktop", false, false, "solid", &CS::Style::default());
    assert!(!ids(&d["menu"]).contains(&"lock".to_string()));
    let fr = desk::tab_menu("digital", 1.0, "free", false, false, "solid", &CS::Style::default());
    assert!(ids(&fr["menu"][2]["items"]).contains(&"pos_free".to_string()));
    // 크기 단계 체크는 배율이 그 단계일 때만 · 하위 메뉴 이름과 항목 수
    let sizes = &d["menu"].as_array().unwrap().iter().find(|x| x["sub"] == "크기 단계").unwrap()["items"];
    assert_eq!(sizes.as_array().unwrap().iter().map(|x| x["checked"].as_bool().unwrap()).collect::<Vec<_>>(), [false, false, true]);
    let subs: Vec<&str> = d["menu"].as_array().unwrap().iter().filter_map(|x| x["sub"].as_str()).collect();
    assert_eq!(subs, ["위치 (지금: 바탕화면 시계(창 밖))", "크기 단계", "표시 항목", "모양"]);
    // [위치] 단추 메뉴 — 자리 일곱(끌어 놓은 자리 포함), 떠 있는 창일 때만 반투명 바탕
    assert_eq!(ids(&m["pos_menu"]), ["pos_tr", "pos_tl", "pos_br", "pos_bl", "pos_free", "pos_float", "pos_desktop"]);
    let fl = desk::tab_menu("digital", 1.0, "float", false, true, "clear", &CS::Style::default());
    assert_eq!(fl["pos_menu"].as_array().unwrap().last().unwrap(), &json!({"id": "float_bg", "text": "반투명 바탕", "checked": true}));
}

#[test]
fn tab_clock_view_follows_mode_and_scale() {
    let now = dt(2026, 11, 26, 14, 5, 9);
    let v = desk::tab_view("analog", 1.5, &CS::Style::default(), now);
    assert_eq!((v["state"]["mode"].as_str(), v["state"]["scale"].as_f64(), v["state"]["size"].as_str()), (Some("analog"), Some(1.5), Some("large")));
    assert_eq!(v["scale_label"], "150%");
    assert_eq!(desk::tab_view("엉뚱", 9.0, &CS::Style::default(), now)["state"]["scale"], 3.0); // 모르는 모양은 디지털·배율은 범위 안으로
    assert_eq!(desk::tab_view("엉뚱", 9.0, &CS::Style::default(), now)["state"]["mode"], "digital");
}

#[test]
fn tab_clock_rules_through_todo_call() {
    use crate::tools::todo::api::call_at;
    let now = dt(2026, 11, 26, 9, 30, 0);
    let c = |name: &str, args: Value| call_at(name, &args, now).unwrap();
    assert_eq!(c("clock_scale", json!({"cur": 1.0, "delta": 1})), json!({"scale": 1.1, "size": "normal", "label": "110%"}));
    assert_eq!(c("clock_scale", json!({"cur": 3.0, "delta": 1}))["scale"], 3.0); // 끝에서 멈춤
    assert_eq!(c("clock_scale", json!({"cur": 1.3}))["scale"], 1.0); // 값이 없으면 100%
    assert_eq!(c("clock_scale", json!({"cur": 1.3, "size": "large"}))["scale"], 1.5);
    assert_eq!(c("clock_place", json!({"frac": [0.5, 0.25], "box": [800, 600], "clock": [100, 40]})), json!([350, 142]));
    assert_eq!(c("clock_frac", json!({"px": [350, 142], "box": [800, 600], "clock": [100, 40]})), json!([0.5, 0.25]));
    assert_eq!(c("clock_fit", json!({"shown": 1.5, "saved": 1.5, "too_wide": true, "roomy": false})), json!({"scale": 1.0}));
    assert_eq!(c("clock_fit", json!({"shown": 1.5, "saved": 1.5, "too_wide": false, "roomy": false})), json!({"scale": null}));
    assert_eq!(c("clock_set_pos", json!({"pos": "br", "cur_xy": [0.2, 0.2]})), json!({"pos": "br", "xy": [1.0, 1.0], "label": "탭 안 오른쪽 아래"}));
    assert!(call_at("clock_set_pos", &json!({"pos": "없음"}), now).unwrap_err().contains("알 수 없는 시계 자리"));
    assert!(call_at("clock_place", &json!({"frac": [0.5, 0.25]}), now).is_err()); // 모자란 인자는 오류
    assert_eq!(c("clock_state", json!({"set": {"clock_pos": "bl", "clock_xy": [0.0, 1.0]}}))["pos"], "bl");
}
