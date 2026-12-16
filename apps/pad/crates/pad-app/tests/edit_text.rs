//! 편집 화면 3단계 시험(창·Tauri 런타임 없음): 글 영역 body 는 `set_body` op 하나로만 들어오고
//! undo/redo·op 저널·저장을 수식과 같은 길로 지나는지. 기대값은 지시서(p1-text)와 design-plan 1.3·2.2·8.6.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-app-text", name)
}

const SAMPLE: &str = r#"{
  "id": "d1",
  "meta": { "title": "글", "format_version": { "major": 1, "minor": 0 }, "units_system": "SI" },
  "sections": [
    { "id": "s1", "name": "본문", "kind": "flow",
      "regions": [
        { "id": "r1", "type": "math", "source": "a := 2 m" },
        { "id": "r2", "type": "text", "body": { "type": "doc", "content": [ { "type": "paragraph", "content": [ { "type": "text", "text": "안녕" } ] } ] } }
      ],
      "children": [] }
  ]
}
"#;

const NEW_BODY: &str = r#"{"type":"doc","content":[{"type":"heading","attrs":{"level":2},"content":[{"type":"text","text":"제목"}]},{"type":"bullet_list","content":[{"type":"list_item","content":[{"type":"paragraph","content":[{"type":"text","marks":[{"type":"strong"}],"text":"굵게"}]}]}]}]}"#;

fn opened(name: &str) -> Result<(Docs, String, PathBuf, PathBuf), Box<dyn StdError>> {
    let d = dir(name)?;
    let (doc, _) = pad_file::from_str(SAMPLE)?;
    let path = d.join("a.odpad");
    pad_file::write(&path, &doc)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    let jpath = PathBuf::from(format!("{}.journal", path.display()));
    Ok((docs, id, path, jpath))
}

fn text_of(docs: &Docs, id: &str) -> Result<String, Box<dyn StdError>> {
    Ok(pad_file::to_string(docs.document(id).ok_or("문서 없음")?)?)
}

fn set_body(region: &str, body: &str) -> Value {
    json!({ "op": "set_body", "region": region, "body": body })
}

fn parsed(s: &str) -> Result<Value, Box<dyn StdError>> {
    Ok(serde_json::from_str(s)?)
}

#[test]
fn regression_open_summary_carries_text_body_as_json() -> TestResult {
    let (mut docs, _, path, _) = opened("summary")?;
    let s = docs.open(&path)?;
    assert_eq!(s["regions"][1]["kind"], "text");
    assert_eq!(s["regions"][1]["body"]["content"][0]["content"][0]["text"], "안녕");
    assert_eq!(s["regions"][0].get("body"), None, "수식 영역에는 body 가 없다");
    Ok(())
}

#[test]
fn regression_set_body_changes_only_that_region_and_undo_redo_restore_bytes() -> TestResult {
    let (mut docs, id, _, _) = opened("apply")?;
    let before = text_of(&docs, &id)?;
    let u = docs.apply(&id, &set_body("r2", NEW_BODY))?;
    assert_eq!(u["changed"].as_array().map(Vec::len), Some(1), "{u}");
    assert_eq!(u["changed"][0]["id"], "r2");
    assert_eq!(u["changed"][0]["body"], parsed(NEW_BODY)?);
    assert_eq!(u["results"].as_object().map(|m| m.len()), Some(0), "글 편집은 계산 결과를 바꾸지 않는다");
    assert_eq!(u["can_undo"], true);
    assert_eq!(u["dirty"], true);
    let after = text_of(&docs, &id)?;
    assert_ne!(after, before);
    let u = docs.undo(&id)?;
    assert_eq!(u["changed"][0]["body"]["content"][0]["content"][0]["text"], "안녕");
    assert_eq!(text_of(&docs, &id)?, before, "undo 로 문서 바이트가 처음과 같다");
    docs.redo(&id)?;
    assert_eq!(text_of(&docs, &id)?, after, "redo 로 문서 바이트가 같다");
    Ok(())
}

#[test]
fn edge_bad_bodies_are_errors_and_leave_document_and_journal_alone() -> TestResult {
    let (mut docs, id, _, jpath) = opened("bad")?;
    let before = text_of(&docs, &id)?;
    let long = "x".repeat(pad_core::MAX_STRING_BYTES + 1);
    let cases = [
        set_body("r2", "{ 깨진"),
        set_body("r2", "[1, 2]"),
        set_body("r2", "3"),
        set_body("r2", "null"),
        set_body("r2", &long),
        set_body("r1", NEW_BODY),
        set_body("없음", NEW_BODY),
        json!({ "op": "set_body", "region": "r2" }),
        json!({ "op": "set_body", "region": "r2", "body": 5 }),
    ];
    for op in &cases {
        let shown: String = op.to_string().chars().take(80).collect();
        assert!(docs.apply(&id, op).is_err(), "{shown}");
    }
    assert_eq!(text_of(&docs, &id)?, before);
    assert!(!docs.undo(&id)?["can_undo"].as_bool().unwrap_or(true), "실패한 op 는 undo 에 남지 않는다");
    if jpath.exists() {
        assert_eq!(pad_file::Journal::recover(&jpath)?.ok_or("저널")?.applied, 0);
    }
    Ok(())
}

#[test]
fn edge_empty_body_is_the_empty_text() -> TestResult {
    let (mut docs, id, _, _) = opened("empty")?;
    let u = docs.apply(&id, &set_body("r2", ""))?;
    assert_eq!(u["changed"][0]["body"], Value::Null, "빈 글은 body null");
    docs.undo(&id)?;
    Ok(())
}

#[test]
fn regression_journal_recovers_set_body_ops_after_each_edit_and_undo() -> TestResult {
    let (mut docs, id, _, jpath) = opened("journal")?;
    let recovered = |jpath: &PathBuf| -> Result<String, Box<dyn StdError>> {
        let rec = pad_file::Journal::recover(jpath)?.ok_or("저널 없음")?;
        assert!(rec.warnings.is_empty(), "{:?}", rec.warnings);
        Ok(pad_file::to_string(&rec.doc)?)
    };
    docs.apply(&id, &set_body("r2", NEW_BODY))?;
    assert_eq!(recovered(&jpath)?, text_of(&docs, &id)?);
    docs.apply(&id, &json!({ "op": "insert_region", "after": "r2", "kind": "text" }))?;
    docs.apply(&id, &set_body("r3", NEW_BODY))?;
    assert_eq!(recovered(&jpath)?, text_of(&docs, &id)?);
    for _ in 0..3 {
        docs.undo(&id)?;
        assert_eq!(recovered(&jpath)?, text_of(&docs, &id)?, "undo 뒤 저널 복구 == 메모리");
    }
    docs.redo(&id)?;
    assert_eq!(recovered(&jpath)?, text_of(&docs, &id)?, "redo 뒤 저널 복구 == 메모리");
    Ok(())
}

#[test]
fn edge_journal_line_with_bad_body_stops_recovery_there() -> TestResult {
    let (mut docs, id, _, jpath) = opened("journal-bad")?;
    docs.apply(&id, &set_body("r2", NEW_BODY))?;
    let mut text = fs::read_to_string(&jpath)?;
    text.push_str("{\"op\":\"set_body\",\"region\":\"r2\",\"body\":\"[1]\"}\n");
    text.push_str("{\"op\":\"set_body\",\"region\":\"r2\",\"body\":\"{}\"}\n");
    fs::write(&jpath, text)?;
    let rec = pad_file::Journal::recover(&jpath)?.ok_or("저널 없음")?;
    assert_eq!(rec.applied, 1, "객체가 아닌 body 줄부터 뒤는 버린다");
    assert!(!rec.warnings.is_empty());
    Ok(())
}

#[test]
fn regression_save_then_open_keeps_the_text_body() -> TestResult {
    let (mut docs, id, path, _) = opened("save")?;
    docs.apply(&id, &set_body("r2", NEW_BODY))?;
    let memory = text_of(&docs, &id)?;
    docs.save(&id)?;
    let (reread, warnings) = pad_file::read(&path)?;
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(pad_file::to_string(&reread)?, memory);
    let file: Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    assert_eq!(file["sections"][0]["regions"][1]["body"], parsed(NEW_BODY)?);
    let mut again = Docs::default();
    let s = again.open(&path)?;
    assert_eq!(s["regions"][1]["body"], parsed(NEW_BODY)?);
    Ok(())
}

#[test]
fn regression_insert_region_kind_text_adds_an_empty_text_and_default_stays_math() -> TestResult {
    let (mut docs, id, _, _) = opened("insert")?;
    let u = docs.apply(&id, &json!({ "op": "insert_region", "after": "r2", "kind": "text" }))?;
    assert_eq!(u["focus"], "r3");
    assert_eq!(u["changed"][0]["kind"], "text");
    assert_eq!(u["changed"][0]["body"], Value::Null);
    let u = docs.apply(&id, &json!({ "op": "insert_region", "after": "r3" }))?;
    assert_eq!(u["changed"][0]["kind"], "math", "kind 를 안 주면 수식");
    let u = docs.apply(&id, &json!({ "op": "insert_region", "after": "r3", "kind": "math" }))?;
    assert_eq!(u["changed"][0]["kind"], "math");
    assert!(docs.apply(&id, &json!({ "op": "insert_region", "after": "r3", "kind": "그림" })).is_err());
    assert!(docs.apply(&id, &json!({ "op": "insert_region", "kind": 3 })).is_err());
    docs.undo(&id)?;
    docs.undo(&id)?;
    let u = docs.undo(&id)?;
    assert_eq!(u["order"], json!(["r1", "r2"]), "삽입 셋을 되돌리면 처음 순서");
    Ok(())
}

#[test]
fn regression_text_regions_stay_out_of_the_calculation() -> TestResult {
    let (mut docs, id, _, _) = opened("calc")?;
    let u = docs.apply(&id, &json!({ "op": "insert_region", "after": "r1", "kind": "text" }))?;
    assert_eq!(u["results"].as_object().map(|m| m.len()), Some(0));
    let s = docs.apply(&id, &set_body("r3", NEW_BODY))?;
    assert_eq!(s["results"].as_object().map(|m| m.len()), Some(0));
    let s = docs.apply(&id, &json!({ "op": "set_source", "region": "r1", "source": "a := 3 m" }))?;
    assert!(s["results"].get("r1").is_some(), "수식 편집은 글 편집 뒤에도 계산된다: {s}");
    Ok(())
}
