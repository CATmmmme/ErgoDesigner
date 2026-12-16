//! test_drawbom_todo.py — 날짜 해석·달력·순서·저장·보드·검증.
use super::*;
use std::path::Path;
use crate::tools::todo::bars::{day_counts, layout_week_bars};

#[test]
fn default_dir_env_and_user_path() {
    let t = tmp();
    let tp = t.path().join("t");
    {
        let _g = EnvGuard::new(&[(ENV_DATA, Some(tp.to_str().unwrap())), ("ERGOHUB_USER_DIR", None)]);
        assert_eq!(default_data_dir(), tp);
        assert_eq!(Store::open().data_dir, tp);
    }
    let u = t.path().join("u");
    let _g = EnvGuard::new(&[(ENV_DATA, None), ("ERGOHUB_USER_DIR", Some(u.to_str().unwrap()))]);
    assert_eq!(default_data_dir(), u.join("data").join("todo"));
    assert!(!u.join("data").join("todo").exists()); // 폴더는 안 만듦
}

#[test]
fn local_state_defaults() {
    assert_eq!(local_state(&json!({})), ("kanban".to_string(), false));
    assert_eq!(local_state(&json!({"page": "calendar", "hide_done": true, "clock": "analog"})), ("calendar".to_string(), true));
    assert_eq!(local_state(&json!({"page": "help", "hide_done": "yes"})), ("kanban".to_string(), false));
}

#[test]
fn parse_date_good() {
    let good = [("2026-09-12", "2026-09-12"), ("2026-9-2", "2026-09-02"), ("2026.9.12", "2026-09-12"), ("2026.09.12.", "2026-09-12"), ("2026/9/12", "2026-09-12"), ("9/15", "2026-09-15"), ("9-15", "2026-09-15"),
        ("12/31", "2026-12-31"), ("오늘", "2026-09-11"), ("내일", "2026-09-12"), ("모레", "2026-09-13"), ("+0", "2026-09-11"), ("+3", "2026-09-14"), ("+30", "2026-10-11"), (" 내일 ", "2026-09-12")];
    let bad: Vec<&str> = good.iter().filter(|(k, v)| parse_date(k, today()) != (Some(d(v)), String::new())).map(|(k, _)| *k).collect();
    assert!(bad.is_empty(), "{bad:?}");
    assert_eq!(parse_date("", today()), (None, String::new()));
}

#[test]
fn parse_date_weird() {
    let weird = ["2026-02-30", "13/1", "abc", "+-3", "0/5", "2026-13-01", "2026-9.1", "9/31", "+", "++3", "내일모레", "2026-09-12T10:00", "-3", "1.5", "９/１５", "+9999999", "2026-00-10", "3/0", "12", "2026-9-12.", "@", "12345"];
    for w in weird {
        let (dd, warn) = parse_date(w, today());
        assert!(dd.is_none(), "{w}");
        assert!(!warn.is_empty(), "{w}");
    }
    assert_eq!(parse_date("오늘 ", today()).0, Some(today()));
}

/// Codex 결함 90-hub-07 — 한글이 낀 입력에서 `&s[..4]` 가 글자 경계 밖을 잘라 패닉하던 것. 예외 없이 (None, 경고)여야 한다.
#[test]
fn parse_date_non_ascii_never_panics() {
    for w in ["ab가cdefgh", "가나다라마바사", "2026-9가12", "2026-가9-12", "20가6-09-12", "9/가5", "a나2026-09-12", "2026-09-1가", "２０２６-09-12", "+가", "😀😀😀😀😀"] {
        let r = std::panic::catch_unwind(|| parse_date(w, today()));
        let (dd, warn) = r.unwrap_or_else(|_| panic!("패닉: {w}"));
        assert!(dd.is_none(), "{w}");
        assert!(!warn.is_empty(), "{w}");
    }
}

#[test]
fn month_grid_shapes() {
    for ws in WEEK_STARTS {
        for m in 1..=12u32 {
            let g = month_grid(2026, m, ws);
            let days: Vec<NaiveDate> = g.iter().flatten().copied().collect();
            let first = d(&format!("2026-{m:02}-01"));
            let last = if m == 12 { d("2027-01-01") } else { d(&format!("2026-{:02}-01", m + 1)) } - Duration::days(1);
            assert!((5..=6).contains(&g.len()) && g.iter().all(|w| w.len() == 7), "{ws} {m}");
            assert!(days.windows(2).all(|w| (w[1] - w[0]).num_days() == 1));
            assert!(days.contains(&first) && days.contains(&last));
            assert_eq!(weekday(days[0]), if ws == "mon" { 0 } else { 6 });
        }
    }
}

#[test]
fn month_grid_edges() {
    // 2024 윤년 2월·연말(12월 → 다음 해 1월 칸 포함)·일요일 시작에서 1일이 일요일인 달
    let g = month_grid(2024, 2, "mon");
    assert!(g.iter().flatten().any(|x| *x == d("2024-02-29")));
    let g = month_grid(2026, 12, "mon");
    assert_eq!(*g.last().unwrap().last().unwrap(), d("2027-01-03"));
    let g = month_grid(2026, 2, "sun"); // 2026-02-01 은 일요일 → 첫 줄이 그 주 일요일부터 4주(28일)가 아니라 5줄 아님: 정확히 4줄이 아닌 5줄
    assert_eq!(g[0][0], d("2026-02-01"));
    assert_eq!(g.len(), 5);
    assert_eq!(*g.last().unwrap().last().unwrap(), d("2026-03-07"));
}

#[test]
fn week_bounds_cases() {
    assert_eq!(week_bounds(d("2026-09-11"), "mon"), (d("2026-09-07"), d("2026-09-13")));
    assert_eq!(week_bounds(d("2026-09-11"), "sun"), (d("2026-09-06"), d("2026-09-12")));
    assert_eq!(week_bounds(d("2026-09-13"), "sun"), (d("2026-09-13"), d("2026-09-19")));
    // 토·일·연말
    assert_eq!(week_bounds(d("2026-09-12"), "mon"), (d("2026-09-07"), d("2026-09-13")));
    assert_eq!(week_bounds(d("2026-12-31"), "mon"), (d("2026-12-28"), d("2027-01-03")));
}

#[test]
fn layout_week_bars_cases() {
    let week: Vec<NaiveDate> = (0..7).map(|i| d("2026-09-07") + Duration::days(i)).collect();
    let tk = vec![
        o(json!({"id": "long", "start": "2026-09-01", "due": "2026-09-09", "priority": "normal"})),
        o(json!({"id": "a", "start": "2026-09-08", "due": "2026-09-10", "priority": "normal"})),
        o(json!({"id": "b", "start": null, "due": "2026-09-09", "priority": "high"})),
        o(json!({"id": "c", "start": "2026-09-10", "due": "2026-09-20", "priority": "low"})),
        o(json!({"id": "d", "start": "2026-09-11", "due": null, "priority": "normal"})),
        o(json!({"id": "out", "start": "2026-09-14", "due": "2026-09-15", "priority": "normal"})),
        o(json!({"id": "rev", "start": "2026-09-12", "due": "2026-09-11", "priority": "normal"})),
        o(json!({"id": "del", "due": "2026-09-09", "deleted": true})),
        o(json!({"id": "nod"})),
    ];
    let bars = layout_week_bars(&tk, &week);
    let by: HashMap<&str, &_> = bars.iter().map(|b| (b.task_id.as_str(), b)).collect();
    for x in &bars {
        for y in &bars {
            if !std::ptr::eq(x, y) && x.lane == y.lane {
                assert!(x.col1 < y.col0 || y.col1 < x.col0, "{} {}", x.task_id, y.task_id);
            }
        }
    }
    assert!(by["long"].cont_left && !by["long"].cont_right && by["long"].col0 == 0);
    assert!(by["c"].cont_right && !by["c"].cont_left && by["c"].col1 == 6);
    for k in ["out", "del", "nod"] {
        assert!(!by.contains_key(k), "{k}");
    }
    assert_eq!((by["rev"].col0, by["rev"].col1), (4, 5));
    assert_eq!(layout_week_bars(&tk, &week), bars);
    let mut rev = tk.clone();
    rev.reverse();
    let (mut a, mut b) = (layout_week_bars(&rev, &week), bars.clone());
    a.sort_by(|x, y| x.task_id.cmp(&y.task_id));
    b.sort_by(|x, y| x.task_id.cmp(&y.task_id));
    assert_eq!(a, b);
    assert_eq!((by["long"].lane, by["a"].lane, by["b"].lane, by["c"].lane), (0, 1, 2, 0));
    assert_eq!(day_counts(&bars)[2], 3);
}

#[test]
fn span_and_shift() {
    let t0 = o(json!({"id": "s", "start": "2026-09-29", "due": "2026-10-02", "column": "todo"}));
    let t1 = shift_dates(&t0, 3);
    assert_eq!((s(&t1, "start"), s(&t1, "due")), ("2026-10-02", "2026-10-05"));
    assert_eq!(s(&t0, "start"), "2026-09-29");
    assert_eq!(Value::Object(shift_dates(&o(json!({"due": "2026-01-01", "start": null})), -1)), json!({"due": "2025-12-31", "start": null}));
    assert_eq!(fmt_span(&o(json!({"start": "2026-09-01", "due": "2026-09-03"}))), "9/1–9/3");
    assert_eq!(fmt_span(&o(json!({"start": "2026-09-01"}))), "9/1~");
    assert_eq!(fmt_span(&o(json!({}))), "");
    // 월말·윤년
    let t = shift_dates(&o(json!({"start": "2024-02-28", "due": "2024-02-29"})), 1);
    assert_eq!((s(&t, "start"), s(&t, "due")), ("2024-02-29", "2024-03-01"));
}

#[test]
fn insert_between_60_times() {
    let t = tmp();
    let st = Store::new(t.path().join("order"));
    let b = board();
    let mut r = rng();
    let mut a = new_task("A", now(), &b, &[], &opts(), &mut r);
    a.insert("order".into(), json!(1000.0));
    let mut bb = new_task("B", now(), &b, std::slice::from_ref(&a), &opts(), &mut r);
    bb.insert("order".into(), json!(2000.0));
    for x in [&mut a, &mut bb] {
        st.save_task(x, now()).unwrap();
    }
    let mut tasks = vec![a, bb];
    let mut seq: Vec<String> = vec!["A".into(), "B".into()];
    let (mut renum_seen, mut single_ok) = (false, true);
    for i in 0..60 {
        let mut x = new_task(&format!("X{i}"), now(), &b, &tasks, &opts(), &mut r);
        x.insert("order".into(), json!(99999.0));
        st.save_task(&mut x, now()).unwrap();
        tasks.push(x.clone());
        let col = column_tasks(&tasks, &b, "todo");
        type Sig = (Option<(u128, u64)>, Option<Vec<u8>>);
        let before: HashMap<String, Sig> = tasks.iter().map(|t| (s(t, "id").to_string(), (st.file_sig(s(t, "id")), st.read_raw(s(t, "id"))))).collect();
        let orders = plan_move(&col, s(&x, "id"), 1);
        if orders.len() > 1 {
            renum_seen = true;
        }
        std::thread::sleep(std::time::Duration::from_millis(3));
        st.apply_orders(&mut tasks, &orders, now()).unwrap();
        let changed: Vec<String> = tasks.iter().filter(|t| (st.file_sig(s(t, "id")), st.read_raw(s(t, "id"))) != before[s(t, "id")]).map(|t| s(t, "id").to_string()).collect();
        if orders.len() == 1 && changed != vec![s(&x, "id").to_string()] {
            single_ok = false;
        }
        seq.insert(1, format!("X{i}"));
    }
    let got: Vec<String> = column_tasks(&tasks, &b, "todo").iter().map(|t| s(t, "title").to_string()).collect();
    assert!(renum_seen);
    assert_eq!(got, seq);
    assert!(single_ok);
    for t in &tasks {
        assert_eq!(st.load_task(s(t, "id")).unwrap()["order"].as_f64(), t["order"].as_f64());
    }
}

#[test]
fn order_between_and_renumber_cases() {
    assert_eq!(order_between(None, None), Some(1000.0));
    assert_eq!(order_between(None, Some(500.0)), Some(-500.0));
    assert_eq!(order_between(Some(1.0), None), Some(1001.0));
    assert_eq!(order_between(Some(1.0), Some(1.0 + 1e-7)), None);
    assert_eq!(order_between(Some(1.0), Some(2.0)), Some(1.5));
    assert_eq!(renumber(&[o(json!({"id": "q", "order": 5.0})), o(json!({"id": "p", "order": 1.0}))]), vec![("p".to_string(), 1000.0), ("q".to_string(), 2000.0)]);
}

#[test]
fn missing_folder() {
    let t = tmp();
    let st = Store::new(t.path().join("nope").join("deeper"));
    let (b, w) = st.load_board(false).unwrap();
    let (ts, tw) = st.load_tasks(Some(&b));
    assert_eq!(b, default_board());
    assert!(ts.is_empty() && w.is_empty() && tw.is_empty());
    assert!(!st.data_dir.exists());
    assert!(st.snapshot().is_empty());
}

#[test]
fn broken_and_roundtrip() {
    let t = tmp();
    let b = board();
    let d3 = t.path().join("broken");
    std::fs::create_dir_all(d3.join("tasks")).unwrap();
    std::fs::write(d3.join("board.json"), "{ 깨짐").unwrap();
    let st = Store::new(&d3);
    let (b3, w3) = st.load_board(false).unwrap();
    assert_eq!(b3, default_board());
    assert!(!w3.is_empty());
    let (b4, w4) = normalize_board(&json!({"columns": [{"id": "a", "name": "A", "done": true}, {"id": "b", "name": "B", "done": true}, {"id": "c", "name": "C"}], "x_future": 1}));
    assert!(!w4.is_empty());
    assert_eq!(done_column_id(&b4).as_deref(), Some("c"));
    assert_eq!(b4["columns"].as_array().unwrap().iter().filter(|c| c["done"] == json!(true)).count(), 1);
    assert_eq!(b4["x_future"], json!(1));
    let mut good = new_task("정상", now(), &b, &[], &opts(), &mut rng());
    good.insert("x_future_field".into(), json!({"keep": [1, 2]}));
    st.save_task(&mut good, now()).unwrap();
    let files: Vec<(&str, Vec<u8>)> = vec![
        ("t-bad-json.json", b"{ \"id\": <<<<<<< HEAD".to_vec()),
        ("t-no-title.json", json!({"id": "t-no-title", "column": "todo", "order": 1}).to_string().into_bytes()),
        ("t-bad-date.json", json!({"id": "t-bad-date", "title": "x", "column": "todo", "order": 1, "due": "2026-02-30"}).to_string().into_bytes()),
        ("t-bad-date2.json", json!({"id": "t-bad-date2", "title": "x", "column": "todo", "order": 1, "start": "9/12"}).to_string().into_bytes()),
        ("t-wrong-id.json", json!({"id": "other", "title": "x", "column": "todo", "order": 1}).to_string().into_bytes()),
        ("t-bad-order.json", json!({"id": "t-bad-order", "title": "x", "column": "todo", "order": "1"}).to_string().into_bytes()),
        ("t-list.json", b"[1, 2]".to_vec()),
        ("t-nonutf8.json", b"\xff\xfe\x00garbage".to_vec()),
    ];
    for (nm, body) in &files {
        std::fs::write(d3.join("tasks").join(nm), body).unwrap();
    }
    let (ts3, tw3) = st.load_tasks(Some(&b3));
    assert_eq!(ts3.iter().map(|t| s(t, "id")).collect::<Vec<_>>(), vec![s(&good, "id")]);
    for (nm, _) in &files {
        assert!(tw3.iter().any(|w| w.starts_with(nm)), "{nm}: {tw3:?}");
    }
    for (nm, body) in &files {
        assert_eq!(&std::fs::read(d3.join("tasks").join(nm)).unwrap(), body);
    }
    let mut back = ts3[0].clone();
    assert_eq!(back["x_future_field"], json!({"keep": [1, 2]}));
    back.insert("title".into(), json!("정상 (고침)"));
    let wrote = st.save_task(&mut back, dt("2026-09-12T08:00:00")).unwrap();
    let again: Value = serde_json::from_slice(&std::fs::read(st.task_path(s(&good, "id"))).unwrap()).unwrap();
    assert!(wrote);
    assert_eq!(again["x_future_field"], json!({"keep": [1, 2]}));
    assert_eq!(again["updated"], json!("2026-09-12T08:00:00"));
    assert_eq!(again["created"], good["created"]);
    let pth = st.task_path(s(&good, "id"));
    let (sig0, raw0) = (std::fs::metadata(&pth).unwrap().modified().unwrap(), std::fs::read(&pth).unwrap());
    std::thread::sleep(std::time::Duration::from_millis(20));
    let mut same = again.as_object().unwrap().clone();
    assert!(!st.save_task(&mut same, dt("2027-01-01T00:00:00")).unwrap());
    assert_eq!(std::fs::metadata(&pth).unwrap().modified().unwrap(), sig0);
    assert_eq!(std::fs::read(&pth).unwrap(), raw0);
    assert_eq!(same["updated"], json!("2026-09-12T08:00:00"));
    let text = String::from_utf8(raw0.clone()).unwrap();
    assert_eq!(text, dumps(&serde_json::from_str(&text).unwrap()));
    assert!(text.contains("정상"));
    let snap = st.snapshot();
    for _ in 0..3 {
        st.load_board(false).unwrap();
        st.load_tasks(Some(&b3));
    }
    assert_eq!(st.snapshot(), snap);
    // 소프트 삭제 / 되살리기
    let mut dl = back.clone();
    dl.insert("deleted".into(), json!(true));
    st.save_task(&mut dl, now()).unwrap();
    let (ts4, _) = st.load_tasks(Some(&b3));
    assert!(pth.exists() && ts4[0]["deleted"] == json!(true));
    let mut rs = ts4[0].clone();
    rs.insert("deleted".into(), json!(false));
    st.save_task(&mut rs, now()).unwrap();
    assert_eq!(st.load_task(s(&good, "id")).unwrap()["deleted"], json!(false));
    let tmps: Vec<_> = walk(t.path()).into_iter().filter(|f| f.ends_with(".tmp")).collect();
    assert!(tmps.is_empty(), "{tmps:?}");
}

pub fn walk(dir: &Path) -> Vec<String> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            if e.path().is_dir() {
                out.extend(walk(&e.path()));
            } else {
                out.push(e.path().to_string_lossy().into_owned());
            }
        }
    }
    out
}

#[test]
fn inverted_span() {
    let t = tmp();
    let b = board();
    let st = Store::new(t.path().join("inverted"));
    let mut inv = new_task("시작>마감", now(), &b, &[], &opts(), &mut rng());
    inv.insert("start".into(), json!("2026-10-05"));
    inv.insert("due".into(), json!("2026-10-01"));
    std::fs::create_dir_all(&st.tasks_dir).unwrap();
    std::fs::write(st.task_path(s(&inv, "id")), dumps(&Value::Object(inv.clone()))).unwrap();
    let raw = st.read_raw(s(&inv, "id"));
    let (ts, tw) = st.load_tasks(Some(&b));
    assert_eq!(ts.iter().map(|t| s(t, "id")).collect::<Vec<_>>(), vec![s(&inv, "id")]);
    assert_eq!(tw.len(), 1);
    assert!(tw[0].starts_with(&format!("{}.json", s(&inv, "id"))) && tw[0].contains("뒤집어"));
    assert_eq!(span_of(&ts[0]), Some((d("2026-10-01"), d("2026-10-05"))));
    assert_eq!(st.read_raw(s(&inv, "id")), raw);
}

#[test]
fn bom_tolerated_and_not_rewritten() {
    let t = tmp();
    let bom: &[u8] = b"\xef\xbb\xbf";
    let st = Store::new(t.path().join("bom"));
    std::fs::create_dir_all(&st.tasks_dir).unwrap();
    let my_board = o(json!({"schema": 1, "week_start": "sun", "columns": [{"id": "a", "name": "받은 일", "done": false}, {"id": "b", "name": "검토", "done": false}, {"id": "z", "name": "끝", "done": true}]}));
    std::fs::write(&st.board_path, [bom, Value::Object(my_board.clone()).to_string().as_bytes()].concat()).unwrap();
    let bt = new_task("BOM 붙은 할 일", now(), &my_board, &[], &NewOpts { due: Some("2026-09-12".into()), ..opts() }, &mut rng());
    std::fs::write(st.task_path(s(&bt, "id")), [bom, dumps(&Value::Object(bt.clone())).as_bytes()].concat()).unwrap();
    let (bb, bw) = st.load_board(false).unwrap();
    assert!(bw.is_empty());
    assert_eq!(column_ids(&bb), vec!["a", "b", "z"]);
    assert_eq!(bb["week_start"], json!("sun"));
    let (bts, btw) = st.load_tasks(Some(&bb));
    assert!(btw.is_empty());
    assert_eq!(bts.iter().map(|x| s(x, "title")).collect::<Vec<_>>(), vec!["BOM 붙은 할 일"]);
    let tpath = st.task_path(s(&bt, "id"));
    let sig_t = (std::fs::read(&tpath).unwrap(), std::fs::metadata(&tpath).unwrap().modified().unwrap());
    let sig_b = (std::fs::read(&st.board_path).unwrap(), std::fs::metadata(&st.board_path).unwrap().modified().unwrap());
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert!(!st.save_board(&bb).unwrap());
    assert!(!st.save_task(&mut bts[0].clone(), now()).unwrap());
    assert_eq!((std::fs::read(&st.board_path).unwrap(), std::fs::metadata(&st.board_path).unwrap().modified().unwrap()), sig_b);
    assert_eq!((std::fs::read(&tpath).unwrap(), std::fs::metadata(&tpath).unwrap().modified().unwrap()), sig_t);
    let mut ch = bts[0].clone();
    ch.insert("title".into(), json!("BOM 붙은 할 일 (고침)"));
    assert!(st.save_task(&mut ch, now()).unwrap());
    let raw = std::fs::read(&tpath).unwrap();
    assert!(!raw.starts_with(bom));
    let txt = String::from_utf8(raw).unwrap();
    assert_eq!(txt, dumps(&serde_json::from_str(&txt).unwrap()));
}

#[test]
fn done_at_and_hide() {
    let b = board();
    let rs = task("가짜", &b, &[]);
    let mut r = rng();
    let mv = move_to_column(&rs, "done", &b, dt("2026-09-12T09:30:00"), &mut r);
    let mv2 = move_to_column(&mv, "done", &b, dt("2026-09-20T09:30:00"), &mut r);
    let mv3 = move_to_column(&mv, "doing", &b, dt("2026-09-21T09:30:00"), &mut r);
    assert_eq!(s(&mv, "done_at"), "2026-09-12T09:30:00");
    assert_eq!(s(&mv2, "done_at"), "2026-09-12T09:30:00");
    assert_eq!(mv3["done_at"], Value::Null);
    assert_eq!(mv["completion_id"], mv2["completion_id"]);
    assert!(!mv3.contains_key("completion_id"));
    assert!(rs.get("done_at").is_none_or(Value::is_null));
    assert!(!done_hidden(&mv, d("2026-09-26"), DONE_HIDE_DAYS));
    assert!(done_hidden(&mv, d("2026-09-27"), DONE_HIDE_DAYS));
    let nb = new_task("완료칸에 바로", now(), &b, &[], &NewOpts { column: Some("done".into()), ..opts() }, &mut r);
    assert_eq!(s(&nb, "done_at"), "2026-09-11T10:00:00");
    assert!(!s(&nb, "completion_id").is_empty());
    assert!(is_overdue(&o(json!({"due": "2026-09-10", "column": "todo"})), &b, today()));
    assert!(!is_overdue(&o(json!({"due": "2026-09-10", "column": "done"})), &b, today()));
}

#[test]
fn board_edit() {
    let b = board();
    let rs = task("가짜", &b, &[]);
    let mut r = rng();
    let mut doing = rs.clone();
    doing.insert("column".into(), json!("doing"));
    let (b5, err) = board_delete_column(&b, "doing", std::slice::from_ref(&doing));
    assert_eq!(b5, b);
    assert!(err.contains("1건"));
    doing.insert("deleted".into(), json!(true));
    let (b6, err6) = board_delete_column(&b, "doing", &[doing]);
    assert!(err6.is_empty());
    assert!(!column_ids(&b6).contains(&"doing".to_string()));
    let (b7, err7) = board_delete_column(&b, "done", &[]);
    assert!(!err7.is_empty());
    assert_eq!(b7, b);
    let (b8, _) = board_add_column(&b, "검토", now(), &mut r);
    let names: Vec<&str> = columns(&b8).iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert_eq!(names, vec!["할 일", "진행 중", "보류", "검토", "완료"]);
    assert!(board_problems(&Value::Object(b8.clone())).is_empty());
    let t = tmp();
    let st = Store::new(t.path().join("b"));
    st.save_board(&b8).unwrap();
    assert!(!st.save_board(&b8).unwrap());
    assert_eq!(st.load_board(false).unwrap(), (b8.clone(), vec![]));
    let mut bad = b8.clone();
    let cols: Vec<Value> = bad["columns"].as_array().unwrap().iter().cloned().map(|mut c| {
        c["done"] = json!(false);
        c
    }).collect();
    bad.insert("columns".into(), Value::Array(cols));
    assert!(matches!(st.save_board(&bad), Err(Error::Value(_))));
    assert_eq!(st.load_board(false).unwrap().0, b8);
    assert_eq!(column_ids(&board_move_column(&b, "hold", -1).0), vec!["todo", "hold", "doing", "done"]);
    assert_eq!(done_column_id(&board_set_done(&b, "hold").0).as_deref(), Some("hold"));
    assert_eq!(column_name(&board_rename_column(&b, "todo", "받은 일").0, "todo"), "받은 일");
    assert_eq!(board_rename_column(&b, "todo", "  ").1, "칸 이름을 입력하세요");
}

#[test]
fn validate_and_ids() {
    let b = board();
    let v = validate_task(&o(json!({"title": "  ", "start": "2026-09-12", "due": "2026-09-10", "priority": "normal", "column": "zzz"})), Some(&b));
    assert_eq!(v.len(), 3);
    assert!(validate_task(&o(json!({"title": "a", "start": "2026-09-10", "due": "2026-09-10", "priority": "high", "column": "todo"})), Some(&b)).is_empty());
    // 원본은 500개를 무작위로 뽑아 겹침이 없음을 본다(24비트라 우연히 겹칠 수 있다) — 여기서는 이미 쓴 id 를 넘겨 겹침 회피까지 본다.
    let mut r = rng();
    let mut ids: Vec<String> = vec![];
    for _ in 0..500 {
        let i = new_task_id(now(), &mut r, &ids);
        ids.push(i);
    }
    let set: std::collections::BTreeSet<&String> = ids.iter().collect();
    assert_eq!(set.len(), 500);
    assert!(ids.iter().all(|i| i.len() == 23 && i.starts_with("t20260911-100000-")));
}
