//! test_drawbom_v170.py — 일정·회의 규칙·저장(ScheduleCoreTest·MeetingCoreTest·StepDayTest). 바탕화면 회의 창(`meeting_desk`·`spawn`·`parse_args`)은 W8 이라 옮기지 않았다.
use super::*;
use crate::tools::todo::schedule::*;

fn kinds() -> Vec<Obj> {
    norm_kinds(None)
}
fn day() -> NaiveDate {
    d("2026-10-06")
}
fn sched(sid: &str, person: &str, title: &str, a: &str, b: &str, kind: &str, extra: Value) -> Obj {
    let mut v = json!({"id": sid, "person": person, "title": title, "start": a, "end": b, "kind": kind, "note": ""});
    for (k, x) in extra.as_object().cloned().unwrap_or_default() {
        v[k] = x;
    }
    norm_schedule(&v, None).unwrap()
}
fn items() -> Vec<Obj> {
    vec![
        sched("s1", "홍길동", "여름 휴가", "2026-10-05", "2026-10-09", "vacation", json!({})),
        sched("s2", "김가짜", "외부 교육", "2026-10-12", "2026-10-12", "edu", json!({"note": "가짜 교육장"})),
        sched("s3", "홍길동", "출장", "2026-09-01", "2026-09-03", "trip", json!({})),
        sched("s4", "이지움", "지운 일정", "2026-10-06", "2026-10-06", "vacation", json!({"deleted": true})),
    ]
}
fn ids(v: &[Obj]) -> Vec<String> {
    v.iter().map(|x| s(x, "id").to_string()).collect()
}
fn disk(st: &ItemStore, id: &str) -> Value {
    serde_json::from_slice(&std::fs::read(st.path(id).unwrap()).unwrap()).unwrap()
}
fn meet(mid: &str, dd: &str, title: &str, lines: Value, extra: Value) -> Obj {
    let mut v = json!({"id": mid, "date": dd, "title": title, "lines": lines});
    for (k, x) in extra.as_object().cloned().unwrap_or_default() {
        v[k] = x;
    }
    norm_meeting(&v, None).unwrap()
}
fn st(kind: ItemKind) -> (tempfile::TempDir, ItemStore) {
    let t = tmp();
    let s = ItemStore::new(kind, t.path().join("todo"));
    (t, s)
}

#[test]
fn golden_filter_sort_and_text() {
    let it = items();
    let f = |person: &str, kind: Option<&str>, a: Option<NaiveDate>, b: Option<NaiveDate>, text: &str, del: bool| ids(&filter_schedules(&it, person, kind, a, b, text, del));
    assert_eq!(f("홍", None, None, None, "", false), vec!["s1", "s3"]);
    assert_eq!(f("", Some("edu"), None, None, "", false), vec!["s2"]);
    assert_eq!(f("", None, Some(d("2026-10-09")), Some(d("2026-10-12")), "", false), vec!["s1", "s2"]); // 기간과 겹치는 것
    assert_eq!(f("", None, None, None, "교육장", false), vec!["s2"]);
    assert_eq!(f("", None, None, None, "", true), vec!["s4"]);
    let k = kinds();
    assert_eq!(ids(&sort_schedules(&it[..3], "start", false, &k)), vec!["s3", "s1", "s2"]);
    assert_eq!(ids(&sort_schedules(&it[..3], "person", false, &k)), vec!["s2", "s3", "s1"]);
    assert_eq!(ids(&sort_schedules(&it[..3], "kind", false, &k)), vec!["s1", "s3", "s2"]);
    assert_eq!(span_text(&it[0]), "10/5–10/9");
    assert_eq!(span_text(&it[1]), "10/12");
    assert_eq!(sched_text(&it[0], &k), "홍길동 · 여름 휴가");
    assert_eq!(people(&it), vec!["김가짜", "홍길동"]); // 지운 일정의 사람은 뺌
    assert_eq!(ids(&on_day(&it, day())), vec!["s1"]);
}

#[test]
fn dates_swapped_single_and_overflow() {
    let (n, mut r) = (dt("2026-10-06T00:00:00"), rng());
    let s = new_schedule("가", "", Some("2026-10-09"), Some("2026-10-05"), "etc", "", n, &mut r, &[]).unwrap();
    assert_eq!((self::s(&s, "start"), self::s(&s, "end")), ("2026-10-05", "2026-10-09")); // 거꾸로 적으면 뒤집음
    let s = new_schedule("가", "", Some("2026-10-09"), None, "etc", "", n, &mut r, &[]).unwrap();
    assert_eq!((self::s(&s, "start"), self::s(&s, "end")), ("2026-10-09", "2026-10-09")); // 끝 비우면 하루
    assert!(new_schedule("가", "", None, None, "etc", "", n, &mut r, &[]).is_err());
    let far = sched("x", "가", "", "9999-12-30", "9999-12-31", "vacation", json!({}));
    assert!(shift_schedule(&far, 1).is_none()); // 날짜 끝을 넘으면 None
    assert_eq!(self::s(&shift_schedule(&far, -1).unwrap(), "end"), "9999-12-30");
    assert!(norm_schedule(&json!({"id": "../x", "start": "2026-10-01"}), None).is_none()); // 경로 문자 id 거부
}

#[test]
fn golden_kinds() {
    let k = kinds();
    assert_eq!(k.iter().map(|x| self::s(x, "name")).collect::<Vec<_>>(), vec!["휴가", "출장", "교육", "기타", "회의"]);
    let mut r = rng();
    let (new, kid) = add_kind(&k, " 외근 ", "#123abc", &mut r).unwrap();
    assert_eq!(Value::Object(new[new.len() - 2].clone()), json!({"id": kid, "name": "외근", "color": "#123ABC"}));
    assert_eq!(s(&new[new.len() - 1], "id"), KIND_MEETING); // 회의는 늘 끝
    assert_eq!(add_kind(&new, "외근", "#000000", &mut r).unwrap_err(), "같은 이름이 있습니다");
    let ed = edit_kind(&new, KIND_MEETING, Some("바꿈"), Some("#010203")).unwrap();
    assert_eq!(Value::Object(kind_of(&ed, KIND_MEETING)), json!({"id": KIND_MEETING, "name": "회의", "color": "#010203"}));
    let used = [sched("a", "x", "", "2026-10-01", "2026-10-01", "vacation", json!({}))];
    assert!(delete_kind(&new, "vacation", &used).is_err());
    assert!(delete_kind(&new, KIND_MEETING, &[]).is_err());
    assert!(!delete_kind(&new, &kid, &[]).unwrap().iter().any(|x| s(x, "id") == kid));
    assert_eq!(s(norm_kinds(Some(&json!({"kinds": [{"id": KIND_MEETING, "color": "#ABCDEF"}]}))).last().unwrap(), "color"), "#ABCDEF");
}

#[test]
fn golden_cal_items() {
    let it = items();
    let m = norm_meeting(&json!({"id": "m1", "date": "2026-10-07", "title": "주간 회의"}), None).unwrap();
    let got = cal_items(&it, &[m], &kinds(), Some(d("2026-09-28")), Some(d("2026-11-08")));
    let tup: Vec<(String, String, String)> = got.iter().map(|g| (s(g, "id").into(), s(g, "start").into(), s(g, "due").into())).collect();
    assert_eq!(
        tup,
        vec![("sched:s1".into(), "2026-10-05".into(), "2026-10-09".into()), ("sched:s2".into(), "2026-10-12".into(), "2026-10-12".into()), ("meet:m1".into(), "2026-10-07".into(), "2026-10-07".into())]
    ); // 범위 밖·지운 것 뺌
    assert_eq!(got[2]["cal"], json!(["meeting", "m1"]));
    assert_eq!(got[2]["color"], json!("#B07CC6"));
    let week: Vec<NaiveDate> = (0..7).map(|i| d("2026-10-05") + Duration::days(i)).collect();
    assert_eq!(crate::tools::todo::bars::layout_week_bars(&got, &week).len(), 2); // 할 일 막대 배치 함수 그대로 씀
}

#[test]
fn save_only_changed_fields() {
    // note-0020 — 제목만 바꿔 저장해도 다른 창이 그 사이 바꾼 메모·라벨·모르는 키는 그대로.
    let (_t, store) = st(ItemKind::Sched);
    let s0 = store.create(&Value::Object(sched("s1", "홍길동", "휴가", "2026-10-05", "2026-10-09", "vacation", json!({"note": "처음", "extra_key": {"keep": 1}})))).unwrap();
    let mut other = s0.clone();
    other.insert("note".into(), json!("다른 창이 고친 메모"));
    other.insert("label".into(), json!("red"));
    store.save_fields(&other, &["note", "label"], None, now()).unwrap();
    let mut mine = s0.clone();
    mine.insert("title".into(), json!("여름 휴가"));
    store.save_fields(&mine, &["title"], None, now()).unwrap();
    let dk = disk(&store, "s1");
    assert_eq!((&dk["title"], &dk["note"], &dk["label"], &dk["extra_key"]), (&json!("여름 휴가"), &json!("다른 창이 고친 메모"), &json!("red"), &json!({"keep": 1})));
    assert_eq!((&dk["person"], &dk["start"], &dk["end"], &dk["kind"]), (&json!("홍길동"), &json!("2026-10-05"), &json!("2026-10-09"), &json!("vacation")));
}

#[test]
fn put_fields_skips_changed_elsewhere() {
    let (_t, store) = st(ItemKind::Sched);
    let s0 = store.create(&Value::Object(sched("s1", "가", "제목", "2026-10-05", "2026-10-05", "vacation", json!({})))).unwrap();
    let mut a = s0.clone();
    a.insert("title".into(), json!("새 제목"));
    let after = store.save_fields(&a, &["title"], None, now()).unwrap();
    let mut b = after.clone();
    b.insert("title".into(), json!("다른 창"));
    store.save_fields(&b, &["title"], None, now()).unwrap();
    assert!(!store.put_fields(&s0, Some(&after), &["title"]).unwrap()); // 되돌리기 건너뜀
    assert_eq!(disk(&store, "s1")["title"], json!("다른 창"));
    assert!(store.load_all().1.is_empty());
    std::fs::write(store.path("bad").unwrap(), "{깨짐").unwrap();
    let (it, warns) = store.load_all();
    assert_eq!((ids(&it), warns.len()), (vec!["s1".to_string()], 1)); // 깨진 파일은 건너뛰고 알림
}

#[test]
fn files_live_in_todo_data_dir() {
    // 할 일과 같은 데이터 자리 — 할 일 읽기에 섞이지 않는다.
    let (_t, store) = st(ItemKind::Sched);
    store.create(&Value::Object(sched("s1", "가", "", "2026-10-05", "2026-10-05", "vacation", json!({})))).unwrap();
    store.update_kinds(|_| Ok(kinds())).unwrap().unwrap();
    assert!(store.data_dir.join("schedule").join("s1.json").is_file());
    assert!(store.data_dir.join("schedule_kinds.json").is_file());
    let (tasks, warns) = Store::new(&store.data_dir).load_tasks(None);
    assert!(tasks.is_empty() && warns.is_empty());
}

#[test]
fn golden_merge_lines() {
    let a = json!({"id": "la", "kind": "decision", "text": "가"});
    let b = json!({"id": "lb", "kind": "ref", "text": "나"});
    let base = json!([a, b]);
    let disk_ = json!([a, {"id": "lb", "kind": "ref", "text": "나(다른 창)"}, {"id": "lc", "kind": "ref", "text": "다른 창이 더함"}]);
    let mine = json!([{"id": "la", "kind": "decision", "text": "가(내가 고침)"}, {"id": "ld", "kind": "todo", "text": "내가 더함"}]); // b 는 내가 지움
    let out = merge_lines(Some(&disk_), Some(&base), Some(&mine));
    let got: Vec<(String, String)> = out.iter().map(|x| (s(x, "id").into(), s(x, "text").into())).collect();
    assert_eq!(got, vec![("la".into(), "가(내가 고침)".into()), ("ld".into(), "내가 더함".into()), ("lc".into(), "다른 창이 더함".into())]);
}

#[test]
fn merge_keeps_other_field_of_same_line() {
    let a = json!({"id": "la", "kind": "todo", "text": "도면", "owner": ""});
    let mut other = a.clone();
    other["owner"] = json!("다른 창");
    let mut mine = a.clone();
    mine["text"] = json!("도면 정리");
    let out = merge_lines(Some(&json!([other])), Some(&json!([a])), Some(&json!([mine])));
    assert_eq!((s(&out[0], "text"), s(&out[0], "owner")), ("도면 정리", "다른 창"));
}

#[test]
fn save_lines_with_base_keeps_other_window_lines() {
    let (_t, store) = st(ItemKind::Meet);
    let m = store.create(&Value::Object(meet("m1", "2026-10-06", "주간", json!([{"id": "la", "kind": "ref", "text": "가"}]), json!({})))).unwrap();
    let mut other = m.clone();
    let mut ls = m["lines"].as_array().unwrap().clone();
    ls.push(json!({"id": "lz", "kind": "decision", "text": "다른 창 결정"}));
    other.insert("lines".into(), Value::Array(ls));
    store.save_fields(&other, &["lines"], Some(&m), now()).unwrap();
    let mut mine = m.clone();
    mine.insert("title".into(), json!("주간 회의"));
    let mut l0 = m["lines"][0].clone();
    l0["text"] = json!("가 고침");
    mine.insert("lines".into(), json!([l0]));
    store.save_fields(&mine, &["title", "lines"], Some(&m), now()).unwrap();
    let dk = disk(&store, "m1");
    assert_eq!(dk["title"], json!("주간 회의"));
    let got: Vec<(String, String)> = dk["lines"].as_array().unwrap().iter().map(|x| (x["id"].as_str().unwrap().into(), x["text"].as_str().unwrap().into())).collect();
    assert_eq!(got, vec![("la".into(), "가 고침".into()), ("lz".into(), "다른 창 결정".into())]);
}

fn ms() -> Vec<Obj> {
    vec![
        meet(
            "m1",
            "2026-10-06",
            "주간 회의",
            json!([{"id": "l1", "kind": "decision", "text": "도면 양식 통일"}, {"id": "l2", "kind": "todo", "text": "BOM 정리", "owner": "김가짜", "due": "2026-10-09"}, {"id": "l3", "kind": "ref", "text": "다음 달 감사"}]),
            json!({"attendees": "홍길동, 김가짜"}),
        ),
        meet("m2", "2026-08-01", "옛 회의", json!([{"id": "l1", "kind": "decision", "text": "옛 결정"}]), json!({})),
        meet("m3", "2026-10-01", "지운 회의", json!([{"id": "l1", "kind": "ref", "text": "x"}]), json!({"deleted": true})),
    ]
}

#[test]
fn golden_search_fold_band_desk() {
    let ms = ms();
    assert_eq!(ids(&search_meetings(&ms, "", false)), vec!["m1", "m2"]);
    assert_eq!(ids(&search_meetings(&ms, "홍길동", false)), vec!["m1"]); // 참석자
    assert_eq!(ids(&search_meetings(&ms, "옛 결정", false)), vec!["m2"]); // 내용
    assert_eq!(ids(&search_meetings(&ms, "김가짜 bom", false)), vec!["m1"]); // 담당·대소문자
    let (recent, old) = fold_meetings(&search_meetings(&ms, "", false), day(), RECENT_DAYS);
    assert_eq!((ids(&recent), ids(&old)), (vec!["m1".to_string()], vec!["m2".to_string()]));
    let band: Vec<(String, String)> = band_lines(&ms, day(), BAND_MEETINGS, BAND_DAYS).iter().map(|(m, l)| (s(m, "id").into(), s(l, "id").into())).collect();
    assert_eq!(band, vec![("m1".into(), "l1".into()), ("m1".into(), "l3".into())]);
    assert_eq!(
        desk_text(&ms[0]),
        "2026-10-06 · 주간 회의\n참석: 홍길동, 김가짜\n\n[결정]\n- 도면 양식 통일\n\n[할 일]\n- BOM 정리 (김가짜 · 2026-10-09)\n\n[참고]\n- 다음 달 감사"
    );
    let l1 = ms[0]["lines"][1].as_object().unwrap().clone();
    let (title, due, note) = task_fields(&ms[0], &l1);
    assert_eq!((title.as_str(), due), ("BOM 정리", Some(d("2026-10-09"))));
    assert!(note.contains("회의: 주간 회의 (2026-10-06)"));
}

#[test]
fn band_limits_and_empty() {
    let ms: Vec<Obj> = (1..=5).map(|i| meet(&format!("m{i}"), &format!("2026-10-0{i}"), &format!("회의{i}"), json!([{"id": "l", "kind": "ref", "text": format!("참고{i}")}]), json!({}))).collect();
    let b = band_lines(&ms, day(), BAND_MEETINGS, BAND_DAYS);
    assert_eq!(b.iter().map(|(m, _)| s(m, "id")).collect::<Vec<_>>(), vec!["m5", "m4", "m3"]); // 최근 3건
    assert!(band_lines(&[meet("m", "2026-10-06", "빈", json!([{"id": "l", "kind": "todo", "text": "x"}]), json!({}))], day(), 3, 30).is_empty()); // 할 일 줄만이면 없음
    assert!(band_lines(&ms, d("2027-01-01"), 3, 30).is_empty()); // 30일 지난 회의는 뺌
    assert!(norm_meeting(&json!({"id": "m", "date": "날짜 아님"}), None).is_none());
    assert!(task_link(&o(json!({"meeting": "../x"}))).is_none());
    assert_eq!(task_link(&o(json!({"meeting": {"meeting": "m1", "line": "l1"}}))), Some(("m1".to_string(), Some("l1".to_string()))));
}

#[test]
fn step_day_bounds() {
    assert!(add_days(d("9999-12-31"), 1).is_none());
    assert!(add_days(d("0001-01-01"), -1).is_none());
    assert_eq!(add_days(d("9999-12-31"), -1), Some(d("9999-12-30")));
    assert_eq!(add_days(day(), 1), Some(d("2026-10-07")));
}

#[test]
fn undo_kind_changes_only_that_kind() {
    // v170 ReviewSchedFixTest L170-5 의 규칙 부분 — 최신 목록의 그 종류가 `expect` 와 같을 때만 되돌린다.
    let k = kinds();
    let mut r = rng();
    let (new, kid) = add_kind(&k, "외근", "#123ABC", &mut r).unwrap();
    let mine = new.iter().find(|x| s(x, "id") == kid).cloned();
    // 되돌리기 = 그 종류를 지움(want None, expect = 내가 만든 모양)
    let out = apply_kind_changes(&new, &[(kid.clone(), None, mine.clone())], &[]).unwrap();
    assert!(!out.iter().any(|x| s(x, "id") == kid));
    // 다른 창이 색을 바꿨으면 건너뜀
    let other = edit_kind(&new, &kid, None, Some("#000001")).unwrap();
    assert!(apply_kind_changes(&other, &[(kid.clone(), None, mine.clone())], &[]).is_err());
    // 쓰는 일정이 생겼으면 지우지 않음
    let used = [sched("z", "x", "", "2026-10-01", "2026-10-01", &kid, json!({}))];
    assert!(apply_kind_changes(&new, &[(kid, None, mine)], &used).is_err());
}
