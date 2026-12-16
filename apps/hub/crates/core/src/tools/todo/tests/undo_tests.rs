//! test_drawbom_undo.py TodoUndoTest 의 규칙 부분 — 되돌리기는 화면(JS)이 기록을 갖고, 파일 쓰기는 `Store::put_tasks`·`ItemStore::put_fields` 가 "지금 파일 == 내가 쓴 모양" 일 때만 한다. 키 묶음·창 초점·기록 한도(HistoryTest·KeyTest)는 JS 쪽(`web/js/tools/todo/undo.js`)과 그 화면 시험에 있다.
use super::*;
use crate::tools::todo::uicalc::task_same;

fn st() -> (tempfile::TempDir, Store) {
    let t = tmp();
    let s = Store::new(t.path().join("todo"));
    (t, s)
}
fn put(st: &Store, t: &Obj) -> Obj {
    let mut x = t.clone();
    st.save_task(&mut x, now()).unwrap();
    st.load_task(s(&x, "id")).unwrap()
}

#[test]
fn golden_add_label_delete_and_back() {
    let (_t, st) = st();
    let b = board();
    let t0 = task("가짜 하나", &b, &[]);
    let id = s(&t0, "id").to_string();
    let added = put(&st, &t0); // 추가
    let mut lab = added.clone();
    lab.insert("label".into(), json!("red"));
    let labeled = put(&st, &lab);
    let mut del = labeled.clone();
    del.insert("deleted".into(), json!(true));
    let deleted = put(&st, &del);
    // 삭제 되돌리기 → 되살림
    assert_eq!(st.put_tasks(&[(id.clone(), Some(labeled.clone()), Some(deleted.clone()))], now()).unwrap(), (1, 0));
    assert!(!is_true(&st.load_task(&id).unwrap(), "deleted"));
    // 라벨 되돌리기
    let cur = st.load_task(&id).unwrap();
    assert_eq!(st.put_tasks(&[(id.clone(), Some(added.clone()), Some(cur))], now()).unwrap().0, 1);
    assert!(!st.load_task(&id).unwrap().contains_key("label"));
    // 추가 되돌리기(want 없음) → 휴지통으로(파일은 지우지 않음)
    let cur = st.load_task(&id).unwrap();
    assert_eq!(st.put_tasks(&[(id.clone(), None, Some(cur.clone()))], now()).unwrap().0, 1);
    assert!(is_true(&st.load_task(&id).unwrap(), "deleted"));
    assert!(st.tasks_dir.join(format!("{id}.json")).is_file());
    // 다시 하기 = 추가한 모양으로
    let cur = st.load_task(&id).unwrap();
    assert_eq!(st.put_tasks(&[(id.clone(), Some(added), Some(cur))], now()).unwrap().0, 1);
    assert!(!is_true(&st.load_task(&id).unwrap(), "deleted"));
}

#[test]
fn edge_external_change_skipped() {
    let (_t, st) = st();
    let t0 = task("가짜 둘", &board(), &[]);
    let id = s(&t0, "id").to_string();
    let mine = put(&st, &t0);
    let mut ext = mine.clone();
    ext.insert("title".into(), json!("밖에서 고침")); // 다른 창이 고침
    put(&st, &ext);
    // 추가를 되돌리려 해도(= 지우기) 파일이 달라졌으니 건너뜀
    assert_eq!(st.put_tasks(&[(id.clone(), None, Some(mine))], now()).unwrap(), (0, 1));
    let cur = st.load_task(&id).unwrap();
    assert_eq!((s(&cur, "title"), is_true(&cur, "deleted")), ("밖에서 고침", false));
}

#[test]
fn task_same_ignores_stamps() {
    let t = task("가", &board(), &[]);
    let mut u = t.clone();
    u.insert("updated".into(), json!("2030-01-01T00:00:00"));
    assert!(task_same(Some(&t), Some(&u))); // 저장 때 바뀌는 시각은 무시
    u.insert("title".into(), json!("나"));
    assert!(!task_same(Some(&t), Some(&u)));
    assert!(task_same(None, None) && !task_same(Some(&t), None));
}

#[test]
fn regression_board_column_and_done_check() {
    // 칸 추가 되돌리기(보드 put)는 api 층에서 `board_put` 으로 — 규칙은 칸 이름 검사와 완료 체크 되돌림.
    let b = board();
    let t0 = task("가짜 셋", &b, &[]);
    let done = move_to_column(&t0, "done", &b, now(), &mut rng());
    assert_eq!(effective_column(&done, &b), "done");
    let back = move_to_column(&done, s(&t0, "column"), &b, now(), &mut rng());
    assert_ne!(effective_column(&back, &b), "done");
    assert!(back["done_at"].is_null());
}
