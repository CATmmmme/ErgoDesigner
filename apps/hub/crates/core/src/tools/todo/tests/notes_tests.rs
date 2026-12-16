//! test_drawbom_v1190_notes.py(NotesStoreTest) · v1200_canvas.py(CanvasRulesTest 중 규칙·저장) · v1370_notes.py(ProjectRulesTest 중 저장소) — 창 없는 규칙만. 캔버스 상호작용(끌기·확대·메뉴)은 화면 시험(tests/web/todo_check.mjs)으로 옮겼다.
use super::*;
use crate::tools::todo::notes::*;
use crate::tools::todo::notes::Store;
use crate::tools::todo::schedule::ItemKind;

fn now_n() -> NaiveDateTime {
    dt("2026-10-26T12:30:00")
}
fn st() -> (tempfile::TempDir, Store) {
    let t = tmp();
    let s = Store::new(t.path().join("todo"));
    (t, s)
}
fn mk(st: &Store, body: &str, extra: Value) -> Obj {
    let mut n = new_note("", body, now_n(), &mut rng(), &st.load_all().0.iter().map(|x| s(x, "id").to_string()).collect::<Vec<_>>(), None).unwrap();
    for (k, v) in geo_obj(geometry(&Obj::new(), true).unwrap()) {
        n.insert(k, v);
    }
    for (k, v) in extra.as_object().cloned().unwrap_or_default() {
        n.insert(k, v);
    }
    st.items.create(&Value::Object(n)).unwrap()
}
fn base(st: &Store) -> Obj {
    let mut n = new_note("제목", "내용", now_n(), &mut Fixed(vec![0x52e6b4], 0), &[], None).unwrap();
    n = st.items.create(&Value::Object(n)).unwrap();
    n
}

#[test]
fn golden_json_and_soft_delete_restore() {
    let (_t, st) = st();
    let n = base(&st);
    assert_eq!(
        Value::Object(n.clone()),
        json!({"schema": 1, "id": "n20261026-123000-52e6b4", "title": "제목", "body": "내용", "created": "2026-10-26T12:30:00.000000", "updated": "2026-10-26T12:30:00.000000", "deleted": false, "project": null})
    );
    let mut dl = n.clone();
    dl.insert("deleted".into(), json!(true));
    st.save_fields(&dl, &["deleted"], now_n()).unwrap();
    assert!(search(&st.load_all().0, "", false).is_empty());
    assert_eq!(search(&st.load_all().0, "", true).len(), 1);
    assert!(st.path(s(&n, "id")).unwrap().is_file()); // 지워도 파일은 남음
    st.save_fields(&n, &["deleted"], now_n()).unwrap();
    assert_eq!(s(&st.load(s(&n, "id")).unwrap(), "body"), "내용");
}

#[test]
fn stale_body_preserves_title_label_and_unknown() {
    let (_t, st) = st();
    let n = base(&st);
    let mut cur = n.clone();
    cur.insert("title".into(), json!("다른 창 제목"));
    cur.insert("label".into(), json!("red"));
    cur.insert("future".into(), json!({"keep": 1}));
    crate::tools::todo::fsio::write_json_if_changed(&st.path(s(&n, "id")).unwrap(), &Value::Object(cur)).unwrap();
    let mut mine = n.clone();
    mine.insert("body".into(), json!("내 내용"));
    let new = st.save_fields(&mine, &["body"], now_n()).unwrap();
    assert_eq!((&new["title"], &new["body"], &new["label"], &new["future"]), (&json!("다른 창 제목"), &json!("내 내용"), &json!("red"), &json!({"keep": 1})));
}

#[test]
fn locked_undo_preserves_other_fields_and_skips_conflict() {
    let (_t, st) = st();
    let n = base(&st);
    let mut a = n.clone();
    a.insert("title".into(), json!("고침"));
    let after = st.save_fields(&a, &["title"], now_n()).unwrap();
    let mut b = after.clone();
    b.insert("body".into(), json!("외부 내용"));
    st.save_fields(&b, &["body"], now_n()).unwrap();
    assert!(st.put_fields(&n, Some(&after), &["title"], now_n(), 1).unwrap());
    assert!(!st.put_fields(&n, Some(&after), &["title"], now_n(), 2).unwrap()); // 두 번째는 상태가 달라 건너뜀
    let cur = st.load(s(&n, "id")).unwrap();
    assert_eq!((s(&cur, "title"), s(&cur, "body")), ("제목", "외부 내용"));
}

#[test]
fn no_change_does_not_rewrite() {
    let (_t, st) = st();
    let n = base(&st);
    let p = st.path(s(&n, "id")).unwrap();
    let before = (std::fs::read(&p).unwrap(), std::fs::metadata(&p).unwrap().modified().unwrap());
    st.save_fields(&n, &["title"], dt("2030-01-01T00:00:00")).unwrap();
    assert_eq!((std::fs::read(&p).unwrap(), std::fs::metadata(&p).unwrap().modified().unwrap()), before);
}

#[test]
fn edge_limits_empty_text_unicode_and_unknown_fields() {
    let long = json!({"id": "n1", "title": "가".repeat(201), "body": "📝".repeat(20001), "label": "", "extra": [1]});
    let norm = normalize(&long, None).unwrap();
    assert_eq!((s(&norm, "title").chars().count(), s(&norm, "body").chars().count()), (200, 20000));
    assert_eq!(norm["extra"], json!([1]));
    assert!(!norm.contains_key("label"));
    assert_eq!(s(&normalize(&json!({"id": "n1", "title": null, "body": null}), None).unwrap(), "body"), "");
}

#[test]
fn edge_invalid_ids_fields_and_duplicate() {
    let (_t, st) = st();
    let n = base(&st);
    for iid in [json!("../escape"), json!(""), json!("a/b"), json!("x\ny"), json!("x\n"), json!(null)] {
        assert!(normalize(&json!({"id": iid}), None).is_none());
        if let Some(i) = iid.as_str() {
            assert!(st.load(i).is_none());
            assert!(st.path(i).is_err());
        }
    }
    assert!(st.items.create(&Value::Object(n.clone())).is_err()); // 같은 id
    assert!(st.save_fields(&n, &["id"], now_n()).is_err());
}

#[test]
fn edge_broken_files_are_reported_without_rewrite() {
    let (_t, st) = st();
    let n = base(&st);
    let dir = st.path(s(&n, "id")).unwrap().parent().unwrap().to_path_buf();
    std::fs::write(dir.join("broken.json"), b"{broken").unwrap();
    let (items, warns) = st.load_all();
    assert_eq!((items.len(), warns.len()), (1, 1));
    assert_eq!(std::fs::read(dir.join("broken.json")).unwrap(), b"{broken");
    std::fs::write(dir.join("wrong.json"), serde_json::to_vec(&n).unwrap()).unwrap(); // 파일 이름과 id 가 다름
    assert_eq!(st.load_all().1.len(), 2);
}

#[test]
fn edge_open_empty_store_creates_no_directory() {
    let t = tmp();
    let st = Store::new(t.path().join("empty"));
    assert_eq!(st.load_all(), (vec![], vec![]));
    assert!(st.snapshot().is_empty());
    assert!(!t.path().join("empty").exists());
}

#[test]
fn note_id_collision_keeps_prefixes() {
    let taken = vec!["n20261026-123000-52e6b4".to_string()];
    let n = new_note("", "", now_n(), &mut Fixed(vec![0x52e6b4, 1], 0), &taken, None).unwrap();
    assert_eq!(s(&n, "id"), "n20261026-123000-000001");
    assert!(crate::tools::todo::schedule::new_id(ItemKind::Sched, now_n(), &mut rng(), &[]).starts_with('s'));
    assert!(crate::tools::todo::schedule::new_id(ItemKind::Meet, now_n(), &mut rng(), &[]).starts_with('m'));
}

#[test]
fn golden_search_all_words_casefold() {
    let a = o(json!({"id": "n_a", "title": "", "body": "# BOM 검토\n\n한글 Alpha", "created": "1"}));
    let mut b = a.clone();
    b.insert("id".into(), json!("n_b"));
    b.insert("created".into(), json!("2"));
    let mut c = b.clone();
    c.insert("id".into(), json!("n_c"));
    c.insert("deleted".into(), json!(true));
    let ids = |v: Vec<Obj>| v.iter().map(|n| s(n, "id").to_string()).collect::<Vec<_>>();
    assert_eq!(ids(search(&[a.clone(), b.clone(), c], "bom 한글 ALPHA", false)), vec!["n_a", "n_b"]);
    assert!(search(&[a, b], "없음", false).is_empty());
}

#[test]
fn spatial_search_order() {
    let mk = |id: &str, x: i64, y: i64| o(json!({"id": id, "body": "", "x": x, "y": y}));
    let (a, c, b) = (mk("na", 0, 0), mk("nc", 240, 0), mk("nb", 0, 176));
    let got: Vec<String> = search(&[c, b, a], "", false).iter().map(|n| s(n, "id").to_string()).collect();
    assert_eq!(got, vec!["na", "nc", "nb"]); // 위→아래·왼→오른
}

#[test]
fn undo_touches_time() {
    let (_t, st) = st();
    let n = base(&st);
    let mut a = n.clone();
    a.insert("title".into(), json!("고침"));
    let after = st.save_fields(&a, &["title"], now_n() + Duration::microseconds(1)).unwrap();
    assert_eq!(s(&after, "updated"), "2026-10-26T12:30:00.000001");
    assert!(st.put_fields(&n, Some(&after), &["title"], dt("2030-01-01T00:00:00"), 5).unwrap());
    assert_eq!(s(&st.load(s(&n, "id")).unwrap(), "updated"), "2030-01-01T00:00:00.000000");
}

#[test]
fn purge_only_deleted_note_json_preserves_other_files() {
    let (t, st) = st();
    let n = base(&st);
    let p = st.path(s(&n, "id")).unwrap();
    let legacy = t.path().join("floatmemo");
    std::fs::create_dir_all(&legacy).unwrap();
    std::fs::write(legacy.join("old.json"), b"old memo").unwrap();
    let others = [p.with_extension("json.bak"), p.parent().unwrap().join("broken.json"), t.path().join("other.json")];
    for x in &others {
        std::fs::write(x, b"keep").unwrap();
    }
    assert!(!st.purge(s(&n, "id"), None, now_n()).unwrap()); // 안 지운 메모는 못 지움
    let mut dl = n.clone();
    dl.insert("deleted".into(), json!(true));
    let deleted = st.save_fields(&dl, &["deleted"], now_n()).unwrap();
    assert!(st.purge(s(&n, "id"), None, now_n()).unwrap());
    assert!(!p.exists());
    assert!(!st.put_fields(&n, Some(&deleted), &["deleted"], now_n(), 1).unwrap());
    assert!(st.save_fields(&n, &["body"], now_n()).is_err()); // 영구 삭제된 메모
    for bad in ["../floatmemo/old", "x/../../other", "x\n"] {
        assert!(st.purge(bad, None, now_n()).is_err());
    }
    assert!(!st.purge("broken", None, now_n()).unwrap());
    for x in &others {
        assert_eq!(std::fs::read(x).unwrap(), b"keep");
    }
    assert_eq!(std::fs::read(legacy.join("old.json")).unwrap(), b"old memo");
}

#[test]
fn purge_checks_expected_and_cleans_links() {
    let (_t, st) = st();
    let a = mk(&st, "a", json!({"deleted": true, "project": "p1"}));
    let b = mk(&st, "b", json!({"links": [s(&a, "id")]}));
    let mut ex = a.clone();
    ex.insert("project".into(), json!("remote")); // 확인창 뒤에 다른 창이 옮김
    assert!(!st.purge(s(&a, "id"), Some(&ex), now_n()).unwrap());
    assert!(st.purge(s(&a, "id"), Some(&a), now_n()).unwrap());
    assert_eq!(st.load(s(&b, "id")).unwrap()["links"], json!([])); // 영구 삭제한 카드 연결 제거
    let c = mk(&st, "c", json!({"deleted": true}));
    let d2 = mk(&st, "d", json!({"links": [s(&c, "id")]}));
    assert_eq!(st.load(s(&d2, "id")).unwrap()["links"], json!([s(&c, "id")])); // 되살릴 수 있는 삭제는 연결을 그대로
}

#[test]
fn edge_grid_minimum() {
    let sn = |x: f64| snap(x, None, GRID).unwrap();
    assert_eq!([-20.0, -13.0, -12.0, -4.0, -3.0, 0.0, 4.0, 11.0, 12.0, 15.0, 20.0, 28.0].map(sn), [-16.0, -16.0, -16.0, 0.0, 0.0, 0.0, 0.0, 16.0, 16.0, 16.0, 16.0, 32.0]);
    assert_eq!(geometry(&o(json!({"x": 9, "y": -9, "w": 3, "h": 1})), true).unwrap(), [16.0, -16.0, 96.0, 64.0]);
    assert!(snap(f64::NAN, None, GRID).is_err() && snap(f64::INFINITY, None, GRID).is_err());
    assert_eq!(geo_obj([16.0, -16.0, 96.0, 64.0])["x"], json!(16)); // 정수로 쓴다
}

#[test]
fn migration_once_and_field_preservation() {
    let (_t, st) = st();
    let n = mk(&st, "본문", json!({"title": "한글 제목", "label": "red", "future": {"keep": 1}}));
    st.prepare(now_n()).unwrap();
    let once = st.load(s(&n, "id")).unwrap();
    assert_eq!((s(&once, "title"), s(&once, "body")), ("", "# 한글 제목\n\n본문"));
    let p = st.path(s(&n, "id")).unwrap();
    let before = (std::fs::read(&p).unwrap(), std::fs::metadata(&p).unwrap().modified().unwrap());
    st.prepare(now_n()).unwrap();
    assert_eq!((std::fs::read(&p).unwrap(), std::fs::metadata(&p).unwrap().modified().unwrap()), before); // 두 번째는 안 씀
    assert_eq!((&once["label"], &once["future"]), (&json!("red"), &json!({"keep": 1})));
}

#[test]
fn migration_existing_heading_and_full_body() {
    let (_t, st) = st();
    let n = mk(&st, "# 이미 제목\n\n본문", json!({"title": "이미 제목"}));
    st.prepare(now_n()).unwrap();
    assert_eq!(s(&st.load(s(&n, "id")).unwrap(), "body"), s(&n, "body")); // 제목이 이미 있으면 안 겹침
    let n2 = mk(&st, &"가".repeat(BODY_MAX), json!({"title": "제".repeat(TITLE_MAX)}));
    st.prepare(now_n()).unwrap();
    let cur = st.load(s(&n2, "id")).unwrap();
    assert_eq!(s(&cur, "body"), format!("# {}\n\n{}", s(&n2, "title"), s(&n2, "body"))); // 마지막 글자 안 잘림
    let mut c2 = cur.clone();
    c2.insert("x".into(), json!(80));
    st.save_fields(&c2, &["x"], now_n()).unwrap();
    assert_eq!(s(&st.load(s(&n2, "id")).unwrap(), "body"), s(&cur, "body"));
}

#[test]
fn legacy_placement_never_overlaps_existing() {
    let (_t, st) = st();
    let ex = mk(&st, "내용", json!({"x": -8, "y": -8, "w": 496, "h": 368}));
    for i in 0..13 {
        let n = new_note("", &i.to_string(), now_n(), &mut rng(), &st.load_all().0.iter().map(|x| s(x, "id").to_string()).collect::<Vec<_>>(), None).unwrap();
        st.items.create(&Value::Object(n)).unwrap();
    }
    st.prepare(now_n()).unwrap();
    let (items, _) = st.load_all();
    for (i, a) in items.iter().enumerate() {
        let ga = geometry(a, true).unwrap();
        assert!(ga.iter().all(|v| v % 8.0 == 0.0));
        for b in &items[i + 1..] {
            let gb = geometry(b, true).unwrap();
            assert!(!(ga[0] < gb[0] + gb[2] && gb[0] < ga[0] + ga[2] && ga[1] < gb[1] + gb[3] && gb[1] < ga[1] + ga[3]));
        }
    }
    assert_eq!(geometry(&st.load(s(&ex, "id")).unwrap(), true).unwrap(), geometry(&ex, true).unwrap());
}

#[test]
fn stale_move_resize_keep_body_label_and_other_geometry() {
    let (_t, st) = st();
    let n = mk(&st, "내용", json!({"label": "red"}));
    let mut out = n.clone();
    out.insert("body".into(), json!("외부 내용"));
    out.insert("label".into(), json!("blue"));
    out.insert("w".into(), json!(400));
    st.save_fields(&out, &["body", "label", "w"], now_n()).unwrap();
    let mut mv = n.clone();
    mv.insert("x".into(), json!(80));
    mv.insert("y".into(), json!(-24));
    let moved = st.save_fields(&mv, &["x", "y"], now_n()).unwrap();
    assert_eq!((s(&moved, "body"), s(&moved, "label"), &moved["w"]), ("외부 내용", "blue", &json!(400)));
}

#[test]
fn projects_catalog() {
    let (_t, st) = st();
    let mut fx = Fixed(vec![0x1111_1111_1111_1111], 0);
    let pid = st.change_project(Some("  설계  "), None, false, &mut fx).unwrap().unwrap();
    assert!(pid.starts_with('p') && pid.len() == 33);
    assert_eq!(st.projects_path, st.items.data_dir.join("notes_projects.json"));
    assert_eq!(serde_json::from_slice::<Value>(&std::fs::read(&st.projects_path).unwrap()).unwrap(), json!({"schema": 1, "projects": [{"id": pid, "name": "설계"}]}));
    assert_eq!(st.load_all(), (vec![], vec![])); // 메모 읽기에 안 섞임
    let before = std::fs::metadata(&st.projects_path).unwrap().modified().unwrap();
    st.change_project(Some("설계"), Some(&pid), false, &mut rng()).unwrap(); // 같은 이름 — 다시 안 씀
    assert_eq!(std::fs::metadata(&st.projects_path).unwrap().modified().unwrap(), before);
    for name in ["", "  ", "전체", "미분류", "설계", &"가".repeat(201)] {
        assert!(st.change_project(Some(name), None, false, &mut rng()).is_err(), "{name:?}");
    }
    let second = st.change_project(Some("검토"), None, false, &mut rng()).unwrap().unwrap();
    st.change_project(Some("설계 수정"), Some(&pid), false, &mut rng()).unwrap();
    assert_eq!(st.load_projects().unwrap(), vec![o(json!({"id": pid, "name": "설계 수정"})), o(json!({"id": second, "name": "검토"}))]);
    st.change_project(None, Some(&pid), true, &mut rng()).unwrap();
    assert!(st.change_project(Some("되살리기"), Some(&pid), false, &mut rng()).is_err()); // 이미 지워짐
    std::fs::write(&st.projects_path, b"{broken").unwrap();
    assert!(st.change_project(Some("다른 이름"), Some(&second), false, &mut rng()).is_err());
    assert_eq!(std::fs::read(&st.projects_path).unwrap(), b"{broken"); // 깨진 목록은 덮지 않음
    assert!(st.load_projects().is_err());
}

#[test]
fn project_of_note_unknown_is_unclassified() {
    let projects = [o(json!({"id": "p1", "name": "설계"}))];
    assert_eq!(project_id(&o(json!({"project": "p1"})), &projects), Some("p1".to_string()));
    assert_eq!(project_id(&o(json!({"project": "other_pc_project"})), &projects), None);
    assert_eq!(project_id(&o(json!({})), &projects), None);
    assert!(project_name_error("설계", &projects, Some("p1")).is_none()); // 자기 이름은 허용
}
