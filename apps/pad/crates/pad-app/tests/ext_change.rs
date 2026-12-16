//! 저장 때 바깥 변경 묻기(사용자 2026-11-13): 열 때·저장 때와 다른 파일은 말없이 덮지 않고 `changed_on_disk` 로 거절한다.
use pad_app::Docs;
use serde_json::Value;
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-app-extchange", name)
}

/// 새 문서를 `a.odpad` 로 저장해 두고 다시 열어 (앱, 열린 id, 경로)를 돌려준다(저장된 내용이 곧 '열 때' 내용).
fn opened(name: &str) -> Result<(Docs, String, PathBuf), Box<dyn StdError>> {
    let d = dir(name)?;
    let a = d.join("a.odpad");
    let mut maker = Docs::default();
    let made = maker.new_doc()?;
    let mid = made["id"].as_str().ok_or("id 없음")?.to_owned();
    maker.save_as(&mid, &a)?;
    let mut docs = Docs::default();
    let id = docs.open(&a)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id, a))
}

/// 다른 프로그램이 같은 파일을 다른 내용으로 쓴다(JSON 에 키 하나를 더한다).
fn outside_write(a: &PathBuf) -> Result<String, Box<dyn StdError>> {
    let text = fs::read_to_string(a)?.replace("\"units_system\"", "\"x_outside\": 1, \"units_system\"");
    fs::write(a, &text)?;
    Ok(text)
}

fn code(e: &str) -> bool {
    e.starts_with(pad_app::CHANGED_ON_DISK)
}

#[test]
fn regression_save_refuses_to_overwrite_outside_change() -> TestResult {
    let (mut docs, id, a) = opened("refuse")?;
    let outside = outside_write(&a)?;
    let e = docs.save(&id).err().ok_or("바깥 변경을 말없이 덮어썼다")?;
    assert!(code(&e), "{e}");
    assert_eq!(fs::read_to_string(&a)?, outside, "거절하면 파일은 그대로");
    Ok(())
}

#[test]
fn regression_force_overwrites_then_next_save_is_quiet() -> TestResult {
    let (mut docs, id, a) = opened("force")?;
    let outside = outside_write(&a)?;
    let s: Value = docs.save_force(&id)?;
    assert_eq!(s["dirty"], false);
    assert_ne!(fs::read_to_string(&a)?, outside, "덮어쓰기를 골랐으면 쓴다");
    docs.save(&id)?;
    docs.save(&id)?; // 저장 뒤 지문이 갱신돼 연속 저장은 묻지 않는다
    Ok(())
}

#[test]
fn edge_no_outside_change_saves_and_same_content_rewrite_is_not_a_change() -> TestResult {
    let (mut docs, id, a) = opened("quiet")?;
    docs.save(&id)?;
    let same = fs::read(&a)?;
    fs::write(&a, same)?; // 시각만 바뀌고 내용이 같으면 바깥 변경이 아니다
    docs.save(&id)?;
    Ok(())
}

#[test]
fn edge_deleted_file_is_recreated_without_asking() -> TestResult {
    let (mut docs, id, a) = opened("deleted")?;
    fs::remove_file(&a)?;
    docs.save(&id)?;
    assert!(a.exists());
    Ok(())
}

#[test]
fn regression_save_as_same_path_asks_and_new_path_is_the_new_baseline() -> TestResult {
    let (mut docs, id, a) = opened("save-as")?;
    outside_write(&a)?;
    let e = docs.save_as(&id, &a).err().ok_or("같은 경로 다른 이름 저장이 바깥 변경을 덮었다")?;
    assert!(code(&e), "{e}");
    let b = a.with_file_name("b.odpad");
    docs.save_as(&id, &b)?; // 다른 경로는 OS 저장 대화상자가 이미 덮어쓰기를 확인한다
    docs.save(&id)?; // 새 경로 기준 지문
    fs::write(&b, fs::read_to_string(&b)?.replace("\"units_system\"", "\"y\": 2, \"units_system\""))?;
    assert!(docs.save(&id).err().is_some_and(|e| code(&e)), "새 경로의 바깥 변경도 잡는다");
    Ok(())
}

#[test]
fn regression_unreadable_existing_file_is_not_treated_as_deleted() -> TestResult {
    let (mut docs, id, a) = opened("unreadable")?;
    fs::remove_file(&a)?;
    fs::create_dir(&a)?; // 있는데 파일로 읽히지 않는다(NotFound 가 아닌 읽기 오류)
    let e = docs.save(&id).err().ok_or("읽지 못한 기존 파일 위에 저장됐다")?;
    assert!(e.contains("확인할 수 없습니다"), "읽기 오류를 그대로 알려야 한다: {e}");
    assert!(a.is_dir(), "아무것도 건드리지 않는다");
    Ok(())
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

/// 저널을 남기고 끝난 앱을 흉내 낸다: 파일을 만들고 편집 하나를 한 뒤 버린다. 파일 경로와 복구 질문의 저널 경로를 돌려준다.
fn crashed(name: &str) -> Result<(PathBuf, String), Box<dyn StdError>> {
    let d = dir(name)?;
    let a = d.join("a.odpad");
    let (doc, _) = pad_file::from_str(SAMPLE)?;
    pad_file::write(&a, &doc)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&a)?["id"].as_str().ok_or("id")?.to_owned();
    docs.apply(&id, &serde_json::json!({ "op": "set_source", "region": "r1", "source": "x := 1 m" }))?;
    drop(docs);
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let q = docs.open(&a)?;
    Ok((a, q["recover"]["journal"].as_str().ok_or("복구 질문")?.to_owned()))
}

#[test]
fn regression_recovered_doc_asks_when_file_changed_before_recovery() -> TestResult {
    let (a, journal) = crashed("recover-changed")?;
    let (other, _) = pad_file::from_str(&SAMPLE.replace("second", "third"))?; // 앱이 꺼진 동안 바깥이 바꾼 저장본
    pad_file::write(&a, &other)?;
    let mut docs = Docs::default();
    let rid = docs.recover(&journal)?["id"].as_str().ok_or("id")?.to_owned();
    let e = docs.save(&rid).err().ok_or("복구 전 바깥 변경을 말없이 덮었다")?;
    assert!(code(&e), "{e}");
    Ok(())
}

#[test]
fn edge_recovered_doc_saves_quietly_when_file_unchanged() -> TestResult {
    let (_, journal) = crashed("recover-same")?;
    let mut docs = Docs::default();
    let rid = docs.recover(&journal)?["id"].as_str().ok_or("id")?.to_owned();
    docs.save(&rid)?;
    Ok(())
}
