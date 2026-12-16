//! 편집 화면 1단계 시험(창·Tauri 런타임 없음): 모든 확정 편집이 Rust op·undo/redo·op 저널을 거치는지.
//! 기대값은 지시서(p1-edit)와 design-plan 1.3·2.2·8.6 에서 직접 정한다.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::{Path, PathBuf}};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-app-edit", name)
}

const SAMPLE: &str = r#"{
  "id": "d1",
  "meta": { "title": "보", "format_version": { "major": 1, "minor": 0 }, "units_system": "SI" },
  "sections": [
    { "id": "s1", "name": "본문", "kind": "flow",
      "regions": [ { "id": "r1", "type": "math", "calc": true, "source": "F := m * a\nsecond" } ],
      "children": [] }
  ]
}
"#;

/// 표준 꼴로 쓴 `a.odpad` 를 만들고 (Docs, 문서 id, 경로, 저널 경로) 를 돌려준다.
fn opened(name: &str) -> Result<(Docs, String, PathBuf, PathBuf), Box<dyn StdError>> {
    let d = dir(name)?;
    let (doc, _) = pad_file::from_str(SAMPLE)?;
    let path = d.join("a.odpad");
    pad_file::write(&path, &doc)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = id_of(&docs.open(&path)?)?;
    let jpath = PathBuf::from(format!("{}.journal", path.display()));
    Ok((docs, id, path, jpath))
}

fn id_of(v: &Value) -> Result<String, Box<dyn StdError>> {
    Ok(v["id"].as_str().ok_or("id 없음")?.to_owned())
}

fn text_of(docs: &Docs, id: &str) -> Result<String, Box<dyn StdError>> {
    Ok(pad_file::to_string(docs.document(id).ok_or("문서 없음")?)?)
}

fn recovered_text(jpath: &Path) -> Result<String, Box<dyn StdError>> {
    let rec = pad_file::Journal::recover(jpath)?.ok_or("저널 없음")?;
    assert!(rec.warnings.is_empty(), "{:?}", rec.warnings);
    Ok(pad_file::to_string(&rec.doc)?)
}

fn set(region: &str, source: &str) -> Value {
    json!({ "op": "set_source", "region": region, "source": source })
}

fn insert_after(after: Option<&str>) -> Value {
    json!({ "op": "insert_region", "after": after })
}

fn mv(region: &str, after: Option<&str>) -> Value {
    json!({ "op": "move_region", "region": region, "after": after })
}

fn delete(region: &str) -> Value {
    json!({ "op": "delete_region", "region": region })
}

fn order(u: &Value) -> Vec<String> {
    u["order"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect()).unwrap_or_default()
}

/// 영역 삽입·이동·식 수정·삭제를 섞은 20 op. 삽입한 id 는 갱신의 `focus` 로 받는다.
fn twenty_ops(docs: &mut Docs, id: &str, mut after_each: impl FnMut(&mut Docs) -> TestResult) -> TestResult {
    let ins = |docs: &mut Docs, after: Option<&str>| -> Result<String, Box<dyn StdError>> {
        let u = docs.apply(id, &insert_after(after))?;
        Ok(u["focus"].as_str().ok_or("삽입 id 없음")?.to_owned())
    };
    let a = ins(docs, Some("r1"))?;
    after_each(docs)?; // 1
    docs.apply(id, &set(&a, "a := 2 m"))?;
    after_each(docs)?; // 2
    let b = ins(docs, Some(&a))?;
    after_each(docs)?; // 3
    docs.apply(id, &set(&b, "b := a + 3 m"))?;
    after_each(docs)?; // 4
    let c = ins(docs, Some(&b))?;
    after_each(docs)?; // 5
    docs.apply(id, &set(&c, "b = mm"))?;
    after_each(docs)?; // 6
    docs.apply(id, &mv(&c, Some(&a)))?;
    after_each(docs)?; // 7
    docs.apply(id, &set(&b, "b := a * 2"))?;
    after_each(docs)?; // 8
    let d = ins(docs, Some("r1"))?;
    after_each(docs)?; // 9
    docs.apply(id, &set(&d, "d := 1"))?;
    after_each(docs)?; // 10
    docs.apply(id, &delete(&a))?;
    after_each(docs)?; // 11
    docs.apply(id, &set(&b, "b := d * 5"))?;
    after_each(docs)?; // 12
    let e = ins(docs, None)?;
    after_each(docs)?; // 13
    docs.apply(id, &set(&e, "e := b + d"))?;
    after_each(docs)?; // 14
    docs.apply(id, &mv(&e, Some(&c)))?;
    after_each(docs)?; // 15
    docs.apply(id, &delete(&d))?;
    after_each(docs)?; // 16
    docs.apply(id, &set("r1", "F := m * a"))?;
    after_each(docs)?; // 17
    let g = ins(docs, Some("r1"))?;
    after_each(docs)?; // 18
    docs.apply(id, &set(&g, "g := F"))?;
    after_each(docs)?; // 19
    docs.apply(id, &delete(&b))?;
    after_each(docs) // 20
}

#[test]
fn regression_twenty_ops_undo_all_redo_all_bytes_equal() -> TestResult {
    let (mut docs, id, _, _) = opened("twenty")?;
    let mut snaps = vec![text_of(&docs, &id)?];
    let mut seen = Vec::new();
    twenty_ops(&mut docs, &id, |d| {
        seen.push(text_of(d, &id)?);
        Ok(())
    })?;
    assert_eq!(seen.len(), 20);
    snaps.extend(seen);
    for step in (0..20).rev() {
        let u = docs.undo(&id)?;
        assert_eq!(text_of(&docs, &id)?, snaps[step], "undo → {step}번째 상태");
        assert_eq!(u["can_undo"], step > 0);
        assert_eq!(u["can_redo"], true);
    }
    for (step, snap) in snaps.iter().enumerate().skip(1) {
        let u = docs.redo(&id)?;
        assert_eq!(&text_of(&docs, &id)?, snap, "redo → {step}번째 상태");
        assert_eq!(u["can_redo"], step < 20);
    }
    // 비어 있을 때 undo/redo 는 오류가 아니라 변화 없음.
    let u = docs.redo(&id)?;
    assert_eq!(u["can_redo"], false);
    assert_eq!(text_of(&docs, &id)?, snaps[20]);
    Ok(())
}

#[test]
fn regression_journal_recovers_to_memory_doc_after_every_op_and_undo() -> TestResult {
    let (mut docs, id, _, jpath) = opened("journal-each")?;
    assert!(!jpath.exists(), "편집 전에는 저널이 없다");
    twenty_ops(&mut docs, &id, |d| {
        assert_eq!(recovered_text(&jpath)?, text_of(d, &id)?, "op 뒤 저널 복구 == 메모리");
        Ok(())
    })?;
    for _ in 0..20 {
        docs.undo(&id)?;
        assert_eq!(recovered_text(&jpath)?, text_of(&docs, &id)?, "undo 뒤 저널 복구 == 메모리");
    }
    for _ in 0..20 {
        docs.redo(&id)?;
        assert_eq!(recovered_text(&jpath)?, text_of(&docs, &id)?, "redo 뒤 저널 복구 == 메모리");
    }
    Ok(())
}

#[test]
fn regression_crash_after_undo_recovers_through_open_prompt() -> TestResult {
    let (mut docs, id, path, jpath) = opened("crash")?;
    let original = text_of(&docs, &id)?;
    twenty_ops(&mut docs, &id, |_| Ok(()))?;
    for _ in 0..3 {
        docs.undo(&id)?;
    }
    let expected = text_of(&docs, &id)?;
    drop(docs); // 강제 종료: 닫기 없이 사라진다.

    let mut docs = Docs::default();
    let q = docs.open(&path)?;
    let q = q.get("recover").ok_or("복구 질문이 와야 한다")?;
    assert_eq!(q["journal"], jpath.to_string_lossy().as_ref());
    assert_eq!(q["applied"], 23, "op 20 + undo 3 = 저널 23줄");
    assert_eq!(fs::read_to_string(&path)?, original, "질문만 하고 파일은 건드리지 않는다");

    let s = docs.recover(q["journal"].as_str().ok_or("journal")?)?;
    let rid = id_of(&s)?;
    assert_eq!(text_of(&docs, &rid)?, expected, "복구한 문서 == 강제 종료 직전 메모리");
    assert_eq!(s["dirty"], true, "복구한 문서는 저장 안 함");
    assert!(s["warnings"].to_string().contains("복구"), "{}", s["warnings"]);
    assert_eq!(s["path"], path.to_string_lossy().as_ref());
    // 복구 뒤에도 편집·저널이 이어진다. 저장하면 파일이 복구본이고 저널은 없다.
    docs.apply(&rid, &set("r1", "복구 뒤 편집"))?;
    assert_eq!(recovered_text(&jpath)?, text_of(&docs, &rid)?);
    docs.save(&rid)?;
    assert!(!jpath.exists());
    assert_eq!(pad_file::to_string(&pad_file::read(&path)?.0)?, text_of(&docs, &rid)?);
    Ok(())
}

#[test]
fn regression_discard_removes_journal_and_opens_saved_file() -> TestResult {
    let (mut docs, id, path, jpath) = opened("discard")?;
    let original = text_of(&docs, &id)?;
    docs.apply(&id, &set("r1", "버릴 편집"))?;
    drop(docs);

    let mut docs = Docs::default();
    let q = docs.open(&path)?;
    let journal = q["recover"]["journal"].as_str().ok_or("복구 질문")?.to_owned();
    let s = docs.discard(&journal)?;
    assert!(!jpath.exists());
    assert_eq!(text_of(&docs, &id_of(&s)?)?, original, "버림 뒤에는 저장본으로 열린다");
    assert_eq!(s["dirty"], false);
    Ok(())
}

#[test]
fn edge_journal_equal_to_saved_file_is_dropped_silently() -> TestResult {
    let (mut docs, id, path, jpath) = opened("silent")?;
    docs.apply(&id, &set("r1", "x"))?;
    docs.undo(&id)?; // 저장본과 같아졌지만 저널에는 두 줄이 있다.
    assert!(jpath.exists());
    drop(docs);
    let mut docs = Docs::default();
    let s = docs.open(&path)?;
    assert!(s.get("recover").is_none(), "저장본과 같은 저널은 묻지 않는다: {s}");
    assert!(!jpath.exists());
    Ok(())
}

#[test]
fn regression_save_clears_journal_and_next_edit_restarts_on_new_base() -> TestResult {
    let (mut docs, id, path, jpath) = opened("save")?;
    docs.apply(&id, &set("r1", "첫째"))?;
    assert!(jpath.exists());
    let s = docs.save(&id)?;
    assert!(!jpath.exists(), "저장 뒤 저널 없음");
    assert_eq!(s["dirty"], false);
    assert_eq!(fs::read_to_string(&path)?, text_of(&docs, &id)?);
    docs.apply(&id, &set("r1", "둘째"))?;
    assert_eq!(recovered_text(&jpath)?, text_of(&docs, &id)?);
    let rec = pad_file::Journal::recover(&jpath)?.ok_or("저널")?;
    assert_eq!(rec.applied, 1, "새 바탕에서 한 줄만");
    // 저장 뒤에도 undo 스택은 이어진다: 저장 전 편집까지 되돌려도 저널이 따라간다.
    docs.undo(&id)?;
    docs.undo(&id)?;
    assert_eq!(recovered_text(&jpath)?, text_of(&docs, &id)?);
    Ok(())
}

#[test]
fn regression_dirty_follows_saved_state_through_undo_redo() -> TestResult {
    let (mut docs, id, _, _) = opened("dirty")?;
    assert_eq!(docs.apply(&id, &set("r1", "1"))?["dirty"], true);
    assert_eq!(docs.undo(&id)?["dirty"], false, "저장본으로 돌아가면 깨끗하다");
    assert_eq!(docs.redo(&id)?["dirty"], true);
    docs.save(&id)?;
    assert_eq!(docs.undo(&id)?["dirty"], true, "저장 뒤 undo 는 저장 안 함");
    assert_eq!(docs.redo(&id)?["dirty"], false);
    docs.undo(&id)?;
    // 저장된 상태가 redo 쪽에 있을 때 새 op 를 하면 그 상태로는 돌아갈 수 없다.
    assert_eq!(docs.apply(&id, &set("r1", "2"))?["dirty"], true);
    assert_eq!(docs.undo(&id)?["dirty"], true, "저장 상태는 사라졌다");
    Ok(())
}

#[test]
fn edge_journal_start_failure_keeps_document_and_reports() -> TestResult {
    let d = dir("start-fail")?;
    let blocker = d.join("data");
    fs::write(&blocker, "폴더가 아니라 파일")?; // data/journals 를 만들 수 없다.
    let mut docs = Docs::default();
    docs.set_data_dir(blocker);
    let id = id_of(&docs.new_doc()?)?;
    let before = text_of(&docs, &id)?;
    let e = docs.apply(&id, &insert_after(None)).err().ok_or("저널 없이 편집이 됨")?;
    assert!(e.contains("journals"), "{e}");
    assert_eq!(text_of(&docs, &id)?, before, "문서는 그대로");
    let u = docs.undo(&id)?;
    assert_eq!(u["can_undo"], false);

    // 앱 데이터 폴더를 모르는 상태도 같다.
    let mut docs = Docs::default();
    let id = id_of(&docs.new_doc()?)?;
    let e = docs.apply(&id, &insert_after(None)).err().ok_or("저널 없이 편집이 됨")?;
    assert!(e.contains("앱 데이터 폴더"), "{e}");
    Ok(())
}

// 저널 파일 전체를 다른 핸들로 잠가(Windows 의 필수 잠금) 덧붙이기를 실패시킨다. 유닉스의 잠금은 권고라 흉내 낼 수 없다.
// 저널은 실패하면 놓이고 다음 편집이 새로 시작하므로(원자 교체), 실패 하나마다 새 문서·새 잠금으로 시험한다.
#[cfg(windows)]
fn lock_journal(jpath: &Path) -> Result<fs::File, Box<dyn StdError>> {
    let lock = fs::OpenOptions::new().read(true).write(true).open(jpath)?;
    lock.lock()?;
    Ok(lock)
}

#[cfg(windows)]
#[test]
fn regression_journal_append_failure_reverts_apply_and_reports() -> TestResult {
    for (n, op) in [set("r1", "둘"), insert_after(Some("r1")), delete("r1"), mv("r1", None)].into_iter().enumerate() {
        let (mut docs, id, _, jpath) = opened(&format!("append-fail-{n}"))?;
        docs.apply(&id, &set("r1", "하나"))?;
        let before = text_of(&docs, &id)?;
        let lock = lock_journal(&jpath)?;
        let e = docs.apply(&id, &op).err().ok_or("잠긴 저널에 덧붙임이 성공함")?;
        assert!(e.contains("저널에 쓰지 못해"), "{e}");
        assert_eq!(text_of(&docs, &id)?, before, "문서는 그대로: {op}");
        drop(lock);
        // 실패한 편집은 undo·redo 어디에도 남지 않고, 다음 편집은 현재 문서를 바탕으로 저널을 새로 시작한다.
        let u = docs.apply(&id, &set("r1", "셋"))?;
        assert_eq!(u["can_redo"], false);
        assert_eq!(recovered_text(&jpath)?, text_of(&docs, &id)?);
        let u = docs.undo(&id)?;
        assert_eq!(text_of(&docs, &id)?, before, "undo 는 '셋' 만 거둔다");
        assert_eq!(u["can_undo"], true, "'하나' 는 아직 undo 스택에 있다");
    }
    Ok(())
}

// 덧붙이기 실패로 놓은 저널의 낡은 파일은 저장·닫기 때 지운다(남기면 이미 버린 편집을 다음에 복구하자고 한다).
#[cfg(windows)]
#[test]
fn regression_stale_journal_after_append_failure_is_removed_on_save_and_close() -> TestResult {
    for save_first in [true, false] {
        let (mut docs, id, _, jpath) = opened(&format!("append-fail-stale-{save_first}"))?;
        docs.apply(&id, &set("r1", "하나"))?;
        let lock = lock_journal(&jpath)?;
        assert!(docs.apply(&id, &set("r1", "둘")).is_err());
        drop(lock);
        assert!(jpath.exists(), "실패 직후 낡은 저널 파일이 남아 있다");
        if save_first {
            docs.save(&id)?;
        } else {
            docs.close(&id)?;
        }
        assert!(!jpath.exists(), "저장 {save_first}: 낡은 저널이 지워진다");
    }
    Ok(())
}

#[cfg(windows)]
#[test]
fn regression_journal_append_failure_reverts_undo_and_redo() -> TestResult {
    let (mut docs, id, _, jpath) = opened("append-fail-undo")?;
    docs.apply(&id, &set("r1", "하나"))?;
    docs.apply(&id, &set("r1", "둘"))?;
    let both = text_of(&docs, &id)?;
    let lock = lock_journal(&jpath)?;
    let e = docs.undo(&id).err().ok_or("잠긴 저널에 undo 가 성공함")?;
    assert!(e.contains("저널에 쓰지 못해"), "{e}");
    assert_eq!(text_of(&docs, &id)?, both, "undo 는 취소된다");
    drop(lock);
    let u = docs.undo(&id)?;
    assert_eq!(u["can_redo"], true, "취소된 undo 가 스택을 어지럽히지 않아 정상 undo 가 된다");
    let one = text_of(&docs, &id)?;
    let lock = lock_journal(&jpath)?;
    let e = docs.redo(&id).err().ok_or("잠긴 저널에 redo 가 성공함")?;
    assert!(e.contains("저널에 쓰지 못해"), "{e}");
    assert_eq!(text_of(&docs, &id)?, one, "redo 도 취소된다");
    drop(lock);
    docs.redo(&id)?;
    assert_eq!(text_of(&docs, &id)?, both);
    assert_eq!(recovered_text(&jpath)?, both);
    Ok(())
}

#[test]
fn regression_unnamed_doc_journal_survives_crash_and_is_offered_at_startup() -> TestResult {
    let d = dir("unnamed")?;
    let data = d.join("data");
    let mut docs = Docs::default();
    docs.set_data_dir(data.clone());
    let s = docs.new_doc()?;
    let id = id_of(&s)?;
    assert_eq!(s["dirty"], false, "빈 새 문서는 깨끗하다");
    let u = docs.apply(&id, &insert_after(None))?;
    let rid = u["focus"].as_str().ok_or("삽입 id")?.to_owned();
    docs.apply(&id, &set(&rid, "x := 1"))?;
    let expected = text_of(&docs, &id)?;
    assert_eq!(fs::read_dir(data.join("journals"))?.count(), 1);
    drop(docs);

    let mut docs = Docs::default();
    docs.set_data_dir(data.clone());
    let items = docs.take_pending(&["pad.exe".into()], &d);
    assert_eq!(items.len(), 1, "{items:?}");
    let q = &items[0]["recover"];
    assert!(q["path"].is_null(), "경로 없는 문서의 저널");
    assert_eq!(q["applied"], 2);
    assert!(docs.take_pending(&["pad.exe".into()], &d).is_empty(), "한 번만 묻는다");
    let s = docs.recover(q["journal"].as_str().ok_or("journal")?)?;
    let rid = id_of(&s)?;
    assert_eq!(text_of(&docs, &rid)?, expected);
    assert!(s["path"].is_null());
    let e = docs.save(&rid).err().ok_or("경로 없는 문서가 저장됨")?;
    assert!(e.contains("다른 이름"), "{e}");
    let target = d.join("복구본.odpad");
    docs.save_as(&rid, &target)?;
    assert_eq!(fs::read_dir(data.join("journals"))?.count(), 0, "저장하면 앱 데이터 저널이 사라진다");
    assert_eq!(fs::read_to_string(&target)?, expected);

    // 빈 새 문서에 편집 없이 닫은 흔적은 묻지 않는다.
    let mut docs = Docs::default();
    docs.set_data_dir(data.clone());
    let id = id_of(&docs.new_doc()?)?;
    docs.apply(&id, &insert_after(None))?;
    docs.undo(&id)?;
    drop(docs);
    let mut docs = Docs::default();
    docs.set_data_dir(data);
    assert!(docs.take_pending(&["pad.exe".into()], &d).is_empty());
    Ok(())
}

#[test]
fn regression_close_clears_journal_and_forgets_document() -> TestResult {
    let (mut docs, id, _, jpath) = opened("close")?;
    docs.apply(&id, &set("r1", "x"))?;
    assert!(jpath.exists());
    docs.close(&id)?;
    assert!(!jpath.exists());
    assert!(docs.document(&id).is_none());
    assert!(docs.close(&id).is_err(), "두 번 닫으면 오류");
    assert!(docs.apply(&id, &set("r1", "y")).is_err());
    Ok(())
}

#[test]
fn edge_open_same_path_returns_the_open_document() -> TestResult {
    let (mut docs, id, path, _) = opened("same-path")?;
    docs.apply(&id, &set("r1", "x"))?; // 저널이 열려 있어도 같은 문서로 돌아온다.
    let again = docs.open(&path)?;
    assert_eq!(id_of(&again)?, id);
    assert!(again["warnings"].to_string().contains("이미 열려"));
    Ok(())
}

#[test]
fn regression_results_show_values_errors_and_only_changed_regions() -> TestResult {
    let (mut docs, id, _, _) = opened("results")?;
    let a = docs.apply(&id, &insert_after(Some("r1")))?["focus"].as_str().ok_or("id")?.to_owned();
    let u = docs.apply(&id, &set(&a, "a := 2 m"))?;
    let b = docs.apply(&id, &insert_after(Some(&a)))?["focus"].as_str().ok_or("id")?.to_owned();
    docs.apply(&id, &set(&b, "b := a + 3 m"))?;
    let c = docs.apply(&id, &insert_after(Some(&b)))?["focus"].as_str().ok_or("id")?.to_owned();
    let u2 = docs.apply(&id, &set(&c, "b = mm"))?;
    assert_eq!(u2["results"][&c]["text"], "5000 mm", "SI 5 m 를 mm 로 표시: {u2}");
    assert_eq!(u["changed"].as_array().map(Vec::len), Some(1), "바뀐 영역만");
    assert_eq!(u["changed"][0]["source"], "a := 2 m");

    // a 를 바꾸면 하류 b·c 의 결과가 바뀐다. 무관한 r1 은 없다.
    let u = docs.apply(&id, &set(&a, "a := 4 m"))?;
    let keys: Vec<&String> = u["results"].as_object().ok_or("results")?.keys().collect();
    assert!(keys.contains(&&a) && keys.contains(&&b) && keys.contains(&&c), "{keys:?}");
    assert!(!keys.iter().any(|k| k.as_str() == "r1"), "{keys:?}");
    assert_eq!(u["results"][&c]["text"], "7000 mm");

    // 정의가 없는 이름은 빨간 글 오류와 원인 영역.
    let u = docs.apply(&id, &delete(&a))?;
    let err = &u["results"][&b];
    assert!(err["error"].as_str().is_some_and(|m| !m.is_empty()), "{u}");
    assert!(u["results"][&c]["error"].is_string(), "하류도 오류");
    assert_eq!(u["results"][&c]["origin"], b.as_str(), "원인 영역은 가장 처음 오류가 난 영역: {u}");
    let full = docs.undo(&id)?;
    assert_eq!(full["results"][&c]["text"], "7000 mm", "undo 하면 값이 돌아온다");
    Ok(())
}

#[test]
fn edge_bad_edits_are_errors_and_leave_document_alone() -> TestResult {
    let (mut docs, id, _, jpath) = opened("bad-edits")?;
    let before = text_of(&docs, &id)?;
    for op in [
        json!({ "op": "set_source", "region": "없음", "source": "x" }),
        json!({ "op": "set_source", "region": "r1" }),
        json!({ "op": "delete_region", "region": "없음" }),
        json!({ "op": "move_region", "region": "r1", "to_section": "없는구역" }),
        json!({ "op": "move_region", "region": "r1", "after": "없음" }),
        json!({ "op": "insert_region", "after": "없음" }),
        json!({ "op": "insert_region", "section": "없는구역" }),
        json!({ "op": "insert_region", "after": 3 }),
        json!({ "op": "뭐지" }),
        json!({}),
    ] {
        assert!(docs.apply(&id, &op).is_err(), "{op}");
    }
    assert_eq!(text_of(&docs, &id)?, before);
    assert!(docs.apply("d999", &set("r1", "x")).is_err());
    assert!(docs.undo("d999").is_err());
    assert!(!docs.undo(&id)?["can_undo"].as_bool().unwrap_or(true));
    // 실패한 op 는 저널에 한 줄도 남기지 않는다.
    if jpath.exists() {
        assert_eq!(pad_file::Journal::recover(&jpath)?.ok_or("저널")?.applied, 0);
    }
    Ok(())
}

#[test]
fn edge_multiline_source_and_ids_survive_edits() -> TestResult {
    let (mut docs, id, path, _) = opened("multiline")?;
    let s = docs.open(&path)?;
    assert_eq!(s["regions"][0]["source"], "F := m * a\nsecond", "화면은 source 전체를 받는다");
    // 새 영역 id 는 r<번호> 중 가장 큰 번호 + 1, 손으로 지은 id 와 겹치지 않는다.
    let u = docs.apply(&id, &insert_after(Some("r1")))?;
    assert_eq!(u["focus"], "r2");
    docs.apply(&id, &json!({ "op": "move_region", "region": "r2", "after": null }))?;
    let u = docs.apply(&id, &insert_after(None))?;
    assert_eq!(u["focus"], "r3");
    assert_eq!(order(&u), ["r3", "r2", "r1"]);
    Ok(())
}

#[test]
fn edge_document_without_section_cannot_take_new_region() -> TestResult {
    let d = dir("no-section")?;
    let p = d.join("empty.odpad");
    let (mut doc, _) = pad_file::from_str(SAMPLE)?;
    doc.sections.clear();
    pad_file::write(&p, &doc)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = id_of(&docs.open(&p)?)?;
    let e = docs.apply(&id, &insert_after(None)).err().ok_or("구역 없이 삽입됨")?;
    assert!(e.contains("구역"), "{e}");
    Ok(())
}
