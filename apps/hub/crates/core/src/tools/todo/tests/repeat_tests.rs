//! test_drawbom_v040_stage2.py RepeatPureTest · test_drawbom_v060.py AlarmTest · test_drawbom_v160.py AlarmOnceTest(핵심: 한 번만 차지).
use super::*;
use crate::tools::todo::alarm as AL;
use crate::tools::todo::repeat::*;

fn wk(v: Value) -> Obj {
    o(v)
}

#[test]
fn add_months_month_end() {
    assert_eq!(add_months(d("2026-01-31"), 1, None), Some(d("2026-02-28"))); // 없는 날 → 말일
    assert_eq!(add_months(d("2026-02-28"), 1, None), Some(d("2026-03-28")));
    assert_eq!(add_months(d("2026-02-28"), 1, Some(31)), Some(d("2026-03-31"))); // 매월 31일 규칙
    assert_eq!(add_months(d("2026-01-15"), 13, None), Some(d("2027-02-15")));
    assert_eq!(add_months(d("2028-01-31"), 1, None), Some(d("2028-02-29"))); // 윤년
    assert_eq!(add_months(d("2026-12-31"), 2, None), Some(d("2027-02-28")));
    let t = wk(json!({"due": "2026-01-31", "repeat": {"freq": "monthly", "every": 1, "by": "day", "day": 31}}));
    let got: Vec<Option<NaiveDate>> = (1..=3).map(|k| next_dates(&t, today(), k).1).collect();
    assert_eq!(got, vec![Some(d("2026-02-28")), Some(d("2026-03-31")), Some(d("2026-04-30"))]); // 날짜가 흐르지 않는다
}

#[test]
fn monthly_weekday() {
    assert_eq!(nth_weekday(2026, 9, 2, 0), Some(d("2026-09-14"))); // 둘째 월요일
    assert_eq!(nth_weekday(2026, 10, -1, 4), Some(d("2026-10-30"))); // 마지막 금요일
    assert_eq!(nth_weekday(2026, 11, 1, 6), Some(d("2026-11-01"))); // 첫째 일요일
    assert_eq!(weekday_ordinal(d("2026-09-14")), (2, 0));
    assert_eq!(weekday_ordinal(d("2026-09-29")), (-1, 1)); // 다섯째 주 → 마지막
    let t = wk(json!({"due": "2026-09-14", "start": "2026-09-11", "repeat": {"freq": "monthly", "every": 1, "by": "weekday", "week": 2, "weekday": 0}}));
    assert_eq!(repeat_text(repeat_rule(&t).as_ref()), "매월 둘째 월요일");
    let got: Vec<_> = (1..=3).map(|k| next_dates(&t, today(), k)).collect();
    assert_eq!(got.iter().map(|g| g.1).collect::<Vec<_>>(), vec![Some(d("2026-10-12")), Some(d("2026-11-09")), Some(d("2026-12-14"))]);
    assert_eq!(got[0].0, Some(d("2026-10-09"))); // 시작일은 같은 간격(3일 전)
    let t = wk(json!({"due": "2026-10-30", "repeat": {"freq": "monthly", "every": 2, "by": "weekday", "week": -1, "weekday": 4}}));
    assert_eq!(repeat_text(repeat_rule(&t).as_ref()), "2개월마다 마지막 금요일");
    assert_eq!(next_dates(&t, today(), 1).1, Some(d("2026-12-25")));
    // 화면 값 → 규칙(안 준 값은 마감일에서)
    assert_eq!(make_repeat("monthly", 1, "weekday", None, None, None, Some(d("2026-09-29"))).unwrap().to_value(), json!({"freq": "monthly", "every": 1, "by": "weekday", "week": -1, "weekday": 1}));
    assert_eq!(make_repeat("monthly", 1, "day", None, None, None, Some(d("2026-09-29"))).unwrap().to_value(), json!({"freq": "monthly", "every": 1, "by": "day", "day": 29}));
}

#[test]
fn late_completion_keeps_cycle() {
    let b = board();
    let t = wk(json!({"id": "a", "title": "주간", "column": "done", "order": 1.0, "due": "2026-09-07", "done_at": "2026-09-16T10:00:00", "repeat": {"freq": "weekly", "every": 1}}));
    let mut old = t.clone();
    old.insert("column".into(), json!("todo"));
    old.insert("done_at".into(), Value::Null);
    let mut changed = vec![t];
    let olds: HashMap<String, Obj> = [("a".to_string(), old.clone())].into();
    let extra = repeat_on_complete(&mut changed, &olds, &b, &[old], d("2026-09-16"), dt("2026-09-16T10:00:00"), &mut rng());
    assert_eq!(s(&extra[0], "due"), "2026-09-14"); // 원래 마감 + 1주(완료일 아님)
}

#[test]
fn rules_and_compat() {
    assert!(repeat_rule(&wk(json!({}))).is_none());
    assert!(repeat_rule(&wk(json!({"repeat": "weekly"}))).is_none());
    assert!(repeat_rule(&wk(json!({"repeat": {"freq": "yearly"}}))).is_none());
    assert_eq!(repeat_rule(&wk(json!({"repeat": {"freq": "weekly"}}))).unwrap().to_value(), json!({"freq": "weekly", "every": 1}));
    assert_eq!(repeat_rule(&wk(json!({"repeat": {"freq": "daily", "every": 0}}))).unwrap().every, 1);
    let r = Rule { freq: "monthly".into(), every: 2, by: "day".into(), day: 5, week: 1, weekday: 0 };
    assert_eq!(repeat_text(Some(&r)), "2개월마다 5일");
    // 옛 모양 {freq, every} 매월 → by="day"·원래 마감일의 날짜
    assert_eq!(repeat_rule(&wk(json!({"due": "2026-09-17", "repeat": {"freq": "monthly", "every": 1}}))).unwrap().to_value(), json!({"freq": "monthly", "every": 1, "by": "day", "day": 17}));
    assert!(make_repeat("", 3, "day", None, None, None, None).is_none());
    assert!(task_label(&wk(json!({"label": "금색"}))).is_none());
    // 옛 데이터(키 없음)·새 키가 든 데이터 모두 경고 없이 읽힌다
    let old = json!({"id": "t1", "title": "옛", "column": "todo", "order": 1.0});
    let (t, w) = check_task_dict(&old, "t1");
    assert_eq!(w, "");
    assert!(repeat_rule(&t.unwrap()).is_none());
    let mut new = old.clone();
    new["repeat"] = json!({"freq": "monthly", "every": 1});
    new["repeat_next"] = json!("t2");
    new["label"] = json!("blue");
    let (t, w) = check_task_dict(&new, "t1");
    assert_eq!(w, "");
    assert_eq!(t.unwrap()["label"], json!("blue"));
}

#[test]
fn next_occurrence_and_dup() {
    let b = board();
    let (today_, now_) = (d("2026-09-30"), dt("2026-09-30T09:00:00"));
    let t = wk(json!({"id": "a", "title": "월말 보고", "note": "메모", "priority": "high", "column": "done", "order": 1.0, "start": "2026-09-28", "due": "2026-09-30", "done_at": "2026-09-30T09:00:00",
        "repeat": {"freq": "monthly", "every": 1}, "label": "green"}));
    let nt = next_occurrence(&t, &b, std::slice::from_ref(&t), today_, now_, &mut rng()).unwrap();
    assert_eq!((s(&nt, "start"), s(&nt, "due")), ("2026-10-28", "2026-10-30")); // 매월 30일(옛 모양 → 마감일 날짜)
    assert_eq!(s(&nt, "column"), "todo"); // 할 일 기본 칸
    for k in ["title", "note", "priority", "label"] {
        assert_eq!(nt[k], t[k], "{k}");
    }
    assert_eq!(nt["repeat"], json!({"freq": "monthly", "every": 1, "by": "day", "day": 30})); // 정리한 모양으로
    assert!(nt["done_at"].is_null());
    // 완료로 들어간 순간에만, 한 번만
    let mut old = t.clone();
    old.insert("column".into(), json!("todo"));
    old.insert("done_at".into(), Value::Null);
    let mut changed = vec![t.clone()];
    let olds: HashMap<String, Obj> = [("a".to_string(), old.clone())].into();
    let extra = repeat_on_complete(&mut changed, &olds, &b, &[old], today_, now_, &mut rng());
    assert_eq!(extra.len(), 1);
    assert_eq!(changed[0]["repeat_next"], extra[0]["id"]);
    let pool = vec![changed[0].clone(), extra[0].clone()];
    let mut c2 = changed[0].clone();
    c2.insert("column".into(), json!("todo"));
    let olds2: HashMap<String, Obj> = [("a".to_string(), c2)].into();
    assert!(repeat_on_complete(&mut [changed[0].clone()], &olds2, &b, &pool, today_, now_, &mut rng()).is_empty()); // 이미 다음 회차 있음
    // 원래 완료였으면(완료칸 안 순서 바꿈) 안 만든다
    let olds3: HashMap<String, Obj> = [("a".to_string(), t.clone())].into();
    assert!(repeat_on_complete(&mut [t.clone()], &olds3, &b, std::slice::from_ref(&t), today_, now_, &mut rng()).is_empty());
    // 날짜 없는 반복 — 완료한 날 기준 마감
    let nd = next_occurrence(&wk(json!({"id": "b", "title": "b", "column": "done", "order": 1, "repeat": {"freq": "daily", "every": 3}})), &b, &[], today_, now_, &mut rng()).unwrap();
    assert!(nd["start"].is_null());
    assert_eq!(s(&nd, "due"), "2026-10-03");
}

#[test]
fn previews() {
    let b = board();
    let t = wk(json!({"id": "w", "title": "주간 회의", "column": "todo", "order": 1.0, "due": "2026-09-07", "repeat": {"freq": "weekly", "every": 1}}));
    let pv = repeat_previews(std::slice::from_ref(&t), &b, d("2026-08-31"), d("2026-10-04"), PREVIEW_MAX);
    assert_eq!(pv.iter().map(|p| s(p, "due")).collect::<Vec<_>>(), vec!["2026-09-14", "2026-09-21", "2026-09-28"]);
    assert!(pv.iter().all(|p| p["preview"] == json!(true) && s(p, "id").starts_with("~w~")));
    // 다음 회차가 이미 있으면 원본은 미리보기를 안 만든다(다음 회차가 이어 만든다)
    let mut t2 = t.clone();
    t2.insert("repeat_next".into(), json!("x"));
    let mut x = t.clone();
    x.insert("id".into(), json!("x"));
    x.insert("due".into(), json!("2026-09-14"));
    let pv = repeat_previews(&[t2, x], &b, d("2026-08-31"), d("2026-10-04"), PREVIEW_MAX);
    assert_eq!(pv.iter().map(|p| s(p, "due")).collect::<Vec<_>>(), vec!["2026-09-21", "2026-09-28"]);
}

// ---- 알람 ----
fn at(due: Option<&str>, start: Option<&str>, alarm: Value) -> Obj {
    let mut t = new_task("가짜 알람 할 일", dt("2026-09-29T00:00:00"), &board(), &[], &NewOpts { due: due.map(Into::into), start: start.map(Into::into), ..opts() }, &mut rng());
    if !alarm.is_null() {
        t.insert("alarm".into(), alarm);
    }
    t
}
fn n0() -> NaiveDateTime {
    dt("2026-09-29T10:00:00")
}

#[test]
fn alarm_rules() {
    assert_eq!(AL::parse_time("9:05"), Ok(Some("09:05".into())));
    assert_eq!(AL::parse_time("1430"), Ok(Some("14:30".into())));
    assert_eq!(AL::parse_time("14시"), Ok(Some("14:00".into())));
    assert_eq!(AL::parse_time(""), Ok(None));
    assert!(AL::parse_time("25:00").is_err());
    let t = at(Some("2026-10-03"), Some("2026-10-01"), json!({"on": true}));
    assert_eq!(AL::alarm_at(&t), Some(dt("2026-10-01T09:00:00"))); // 시작일 오전 9시
    let t2 = at(Some("2026-10-03"), None, json!({"on": true, "time": "14:30"}));
    assert_eq!(AL::alarm_at(&t2), Some(dt("2026-10-03T14:30:00"))); // 시작일 없으면 마감일
    let t3 = at(Some("2026-10-03"), None, json!({"on": true, "date": "2026-09-30", "time": "08:00"}));
    assert_eq!(AL::alarm_at(&t3), Some(dt("2026-09-30T08:00:00")));
    assert!(AL::alarm_at(&at(None, None, json!({"on": true}))).is_none()); // 날짜 없음
    assert!(AL::alarm_at(&at(Some("2026-10-03"), None, json!({"on": false}))).is_none());
    let (_, w) = AL::set_alarm(&at(None, None, Value::Null), true, "", "", d("2026-09-29"));
    assert!(w.contains("날짜가 없어"), "{w}");
    let (_, w) = AL::set_alarm(&at(None, None, Value::Null), true, "", "99:99", d("2026-09-29"));
    assert!(w.contains("형식"), "{w}");
    let (t6, w) = AL::set_alarm(&at(Some("2026-10-03"), None, Value::Null), true, "10/2", "7:30", d("2026-09-29"));
    assert_eq!((w.as_str(), &t6["alarm"]), ("", &json!({"on": true, "date": "2026-10-02", "time": "07:30"})));
    assert!(!AL::set_alarm(&t6, false, "", "", d("2026-09-29")).0.contains_key("alarm"));
    assert_eq!(AL::describe(&t6), "알람 10/02 07:30");
}

#[test]
fn alarm_due_snooze_missed_done() {
    let b = normalize_board(&Value::Object(default_board())).0;
    let a = at(Some("2026-09-29"), None, json!({"on": true, "time": "10:00"}));
    let bb = at(Some("2026-09-28"), None, json!({"on": true}));
    let c = at(Some("2026-09-29"), None, json!({"on": true, "time": "11:00"}));
    let dd = move_to_column(&at(Some("2026-09-29"), None, json!({"on": true})), "done", &b, n0(), &mut rng());
    let mut e = at(Some("2026-09-29"), None, json!({"on": true}));
    e.insert("deleted".into(), json!(true));
    let items = AL::due(&[a.clone(), bb.clone(), c, dd, e], &b, n0());
    assert_eq!(items.iter().map(|(t, _)| s(t, "id").to_string()).collect::<Vec<_>>(), vec![s(&bb, "id"), s(&a, "id")]); // 시각 순, 완료·지운 것 없음
    let (missed, live) = AL::split_missed(items, dt("2026-09-29T09:59:00")); // 앱 시작 9:59 — 어제 것은 놓침
    assert_eq!((missed.iter().map(|(t, _)| s(t, "id")).collect::<Vec<_>>(), live.iter().map(|(t, _)| s(t, "id")).collect::<Vec<_>>()), (vec![s(&bb, "id")], vec![s(&a, "id")]));
    let a2 = AL::mark_shown(&a, dt("2026-09-29T10:00:00"));
    assert!(AL::due(std::slice::from_ref(&a2), &b, n0()).is_empty());
    let a3 = AL::snooze(&a2, n0(), AL::SNOOZE_MIN);
    assert!(AL::due(std::slice::from_ref(&a3), &b, n0() + Duration::minutes(9)).is_empty());
    assert_eq!(AL::due(std::slice::from_ref(&a3), &b, n0() + Duration::minutes(10)).len(), 1);
    let a4 = AL::turn_off(&a3, n0());
    assert!(AL::due(std::slice::from_ref(&a4), &b, n0() + Duration::hours(1)).is_empty());
}

#[test]
fn alarm_repeat_next_occurrence_keeps_alarm() {
    let b = normalize_board(&Value::Object(default_board())).0;
    let mut t = at(Some("2026-09-29"), None, json!({"on": true, "date": "2026-09-28", "time": "09:30"}));
    t.insert("alarm_done".into(), json!("2026-09-28T09:30"));
    t.insert("repeat".into(), make_repeat("weekly", 1, "day", None, None, None, None).unwrap().to_value());
    let nt = next_occurrence(&t, &b, std::slice::from_ref(&t), d("2026-09-29"), n0(), &mut rng()).unwrap();
    assert_eq!(s(&nt, "due"), "2026-10-06");
    assert_eq!(nt["alarm"], json!({"on": true, "date": "2026-10-05", "time": "09:30"})); // 같은 간격만큼
    assert!(!nt.contains_key("alarm_done"));
}

#[test]
fn alarm_claim_once() {
    let t0 = tmp();
    let store = Store::new(t0.path().join("todo"));
    let mut t = new_task("회의", n0(), &board(), &[], &opts(), &mut rng());
    t.insert("alarm".into(), json!({"on": true, "date": "2026-09-29", "time": "09:30"}));
    store.save_task(&mut t.clone(), n0()).unwrap();
    let first = AL::claim_due(&store, &t, n0()).unwrap();
    assert!(first.is_some());
    assert!(AL::claim_due(&store, &t, n0()).unwrap().is_none()); // 두 번째 차지는 실패 — 한 번만
    // 이어서 다른 쪽이 같은 알람을 항목째 차지하려 해도 울리지 않는다
    assert!(AL::claim_items(&store, &[(t, dt("2026-09-29T09:30:00"))], n0()).is_empty());
}

#[test]
fn alarm_keep_marks_on_stale_save() {
    // 오래된 화면 저장이 알람 차지 표식을 지우지 않는다(1.6.0)
    let t0 = tmp();
    let store = Store::new(t0.path().join("todo"));
    let mut t = new_task("회의", n0(), &board(), &[], &opts(), &mut rng());
    t.insert("alarm".into(), json!({"on": true, "date": "2026-09-29", "time": "09:30"}));
    store.save_task(&mut t.clone(), n0()).unwrap();
    AL::claim_due(&store, &t, n0()).unwrap().unwrap();
    let mut stale = t.clone();
    stale.insert("title".into(), json!("회의 (고침)"));
    store.save_task(&mut stale, n0() + Duration::minutes(1)).unwrap();
    let cur = store.load_task(s(&t, "id")).unwrap();
    assert_eq!(s(&cur, "alarm_done"), "2026-09-29T09:30");
    assert_eq!(s(&cur, "title"), "회의 (고침)");
}
