//! P2-C1 영역 계약 — 앱 경계: 새 종류 삽입·종류 op·set_layout·View 새 키·확장자 목록 대화상자·종류 명령 자리. 창 없음.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

const SAMPLE: &str = r#"{
  "id": "d1",
  "meta": { "title": "계약", "format_version": { "major": 1, "minor": 7 } },
  "sections": [
    { "id": "s1", "kind": "flow", "regions": [ { "id": "r1", "type": "math", "source": "a := 2 m", "tags": ["x"], "memo": "메모" } ], "children": [] }
  ]
}
"#;

fn opened(name: &str) -> Result<(Docs, String, PathBuf), Box<dyn StdError>> {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-c1-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    pad_file::write(&path, &pad_file::from_str(SAMPLE)?.0)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id, d))
}

fn region<'a>(summary: &'a Value, id: &str) -> Result<&'a Value, Box<dyn StdError>> {
    summary["regions"].as_array().and_then(|rs| rs.iter().find(|r| r["id"] == id)).ok_or_else(|| format!("영역 {id} 없음").into())
}

#[test]
fn golden_view_carries_common_keys_and_math_names() -> TestResult {
    let (docs, id, _) = opened("view")?;
    let r1 = region(&docs.summary_of(&id)?, "r1")?.clone();
    assert_eq!((r1["tags"].clone(), r1["memo"].clone(), r1["canvas"].clone()), (json!(["x"]), json!("메모"), Value::Null));
    assert_eq!(r1["defines"], json!(["a"]));
    assert_eq!(r1["kind"], "math");
    Ok(())
}

#[test]
fn regression_insert_set_spec_layout_roundtrip_with_undo() -> TestResult {
    let (mut docs, id, _) = opened("ops")?;
    let u = docs.apply(&id, &json!({ "op": "insert_region", "after": "r1", "kind": "table" }))?;
    let t = u["changed"].as_array().and_then(|c| c.iter().find(|r| r["kind"] == "table")).ok_or("표 영역 없음")?.clone();
    let tid = t["id"].as_str().ok_or("id")?.to_owned();
    assert_eq!(t["spec"], json!({ "columns": [], "cells": [] }));

    let spec = json!({ "columns": [{ "name": "L", "unit": "m" }, { "name": "F" }], "cells": [["1", "2"]] });
    docs.apply(&id, &json!({ "op": "kind", "kind": "table", "region": tid, "spec": spec }))?;
    let v = region(&docs.summary_of(&id)?, &tid)?.clone();
    assert_eq!(v["spec"]["cells"], json!([["1", "2"]]));
    assert_eq!(v["defines"], json!(["L", "F"]));

    docs.apply(&id, &json!({ "op": "set_layout", "region": tid, "canvas": { "x": 10, "y": 20, "w": 80, "h": 40 } }))?;
    assert_eq!(region(&docs.summary_of(&id)?, &tid)?["canvas"], json!({ "x": 10.0, "y": 20.0, "w": 80.0, "h": 40.0 }));

    docs.undo(&id)?;
    assert_eq!(region(&docs.summary_of(&id)?, &tid)?["canvas"], Value::Null);
    docs.undo(&id)?;
    assert_eq!(region(&docs.summary_of(&id)?, &tid)?["spec"]["cells"], json!([]));
    Ok(())
}

#[test]
fn regression_raw_kind_keeps_spec_and_evaluates_unsupported() -> TestResult {
    let (mut docs, id, _) = opened("raw")?;
    let u = docs.apply(&id, &json!({ "op": "insert_region", "after": "r1", "kind": "image" }))?;
    let rid = u["changed"][0]["id"].as_str().ok_or("id")?.to_owned();
    docs.apply(&id, &json!({ "op": "kind", "kind": "image", "region": rid, "spec": { "asset_id": "a1", "alt": "그림" } }))?;
    let v = region(&docs.summary_of(&id)?, &rid)?.clone();
    assert_eq!((v["kind"].clone(), v["spec"]["asset_id"].clone()), (json!("image"), json!("a1")));
    let res = docs.summary_of(&id)?["results"][&rid].clone();
    assert_eq!(res["code"], "unsupported", "새 종류는 아직 계산하지 않는다: {res}");
    Ok(())
}

#[test]
fn edge_bad_ops_are_rejected_and_leave_the_document() -> TestResult {
    let (mut docs, id, _) = opened("bad")?;
    let before = pad_file::to_string(docs.document(&id).ok_or("문서")?)?;
    for op in [
        json!({ "op": "insert_region", "after": "r1", "kind": "nope" }),
        json!({ "op": "kind", "kind": "table", "region": "r1", "spec": { "columns": [{ "name": "a" }], "cells": [["1", "2"]] } }),
        json!({ "op": "kind", "kind": "table", "region": "없음", "spec": {} }),
        json!({ "op": "kind", "kind": "nope", "region": "r1", "spec": {} }),
        json!({ "op": "set_layout", "region": "r1", "canvas": { "x": 0, "y": 0, "w": -1, "h": 1 } }),
        json!({ "op": "set_layout", "region": "r1", "canvas": { "x": 0 } }),
    ] {
        assert!(docs.apply(&id, &op).is_err(), "거부해야 함: {op}");
    }
    assert_eq!(pad_file::to_string(docs.document(&id).ok_or("문서")?)?, before);
    Ok(())
}

#[test]
fn regression_picker_scope_takes_extension_list() -> TestResult {
    let (mut docs, _, d) = opened("pick")?;
    let png = d.join("p.png");
    assert!(docs.approve_picked_any(Some(png.clone()), &["png", "jpg"], false)?.is_some());
    assert!(docs.approve_picked_any(Some(d.join("p.txt")), &["png", "jpg"], false).is_err(), "목록 밖 확장자는 인정하지 않음");
    assert!(docs.approve_picked_any(Some(d.join("p.JPG")), &["png", "jpg"], false)?.is_some(), "대소문자 무시");
    let saved = docs.approve_picked_any(Some(d.join("new")), &["csv", "txt"], true)?;
    assert!(saved.is_some_and(|p| p.ends_with("new.csv")), "저장은 첫 확장자를 덧붙임");
    assert!(docs.approve_picked_any(Some(d.join("a")), &[], false).is_err());
    Ok(())
}

#[test]
fn edge_kind_call_checks_doc_and_kind() -> TestResult {
    let (docs, id, _) = opened("call")?;
    assert!(docs.kind_call("없음", "table", "x", &json!({})).unwrap_err().contains("열려"));
    assert!(docs.kind_call(&id, "nope", "x", &json!({})).unwrap_err().contains("모르는 영역 종류"));
    assert!(docs.kind_call(&id, "table", "x", &json!({})).unwrap_err().contains("명령 'x' 이 없습니다"));
    assert!(docs.kind_call_bin(&id, "image", "x", &json!({})).is_err());
    Ok(())
}

/// pad-c1 1 결함 1: View spec 의 열에 모르는 키가 실려, 셀만 바꾼 kind op 를 저장해도 열의 `fmt` 가 남는다.
#[test]
fn regression_table_column_unknown_keys_survive_view_spec_edit_and_save() -> TestResult {
    let (mut docs, _, d) = opened("col-extra")?;
    let path = d.join("t.odpad");
    let text = SAMPLE.replace(
        r#"{ "id": "r1", "type": "math", "source": "a := 2 m", "tags": ["x"], "memo": "메모" }"#,
        r#"{ "id": "t", "type": "table", "columns": [{ "name": "x", "unit": "m", "fmt": "0.00" }, { "name": "y" }], "cells": [["1", "2"]] }"#,
    );
    fs::write(&path, text)?;
    let tid = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    let mut spec = region(&docs.summary_of(&tid)?, "t")?["spec"].clone();
    assert_eq!(spec["columns"][0]["fmt"], "0.00");
    spec["cells"][0][0] = json!("3");
    docs.apply(&tid, &json!({ "op": "kind", "kind": "table", "region": "t", "spec": spec }))?;
    docs.save(&tid)?;
    let saved: Value = serde_json::from_str(&pad_file::to_string(&pad_file::read(&path)?.0)?)?;
    let table = &saved["sections"][0]["regions"][0];
    assert_eq!(table["columns"][0], json!({ "name": "x", "unit": "m", "fmt": "0.00" }));
    assert_eq!(table["columns"][1], json!({ "name": "y" }));
    assert_eq!(table["cells"], json!([["3", "2"]]));
    Ok(())
}
