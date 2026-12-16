//! W9-1 SH3 앱 경계: 화면이 부르는 `doc_kind("sheet", "transform")` 가 Rust 참조 조정에 닿고, 응답 spec 이 `kind` op 하나로 저장·되돌려진다. 창 없음.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

const SAMPLE: &str = r#"{
  "id": "d1",
  "meta": { "title": "계약", "format_version": { "major": 1, "minor": 7 } },
  "sections": [
    { "id": "s1", "kind": "flow", "regions": [ { "id": "sh", "type": "sheet", "cells": { "A1": "3", "B1": "=A1*2", "A2": "1", "B2": "=A2*2", "C1": "=SUM(A1:A2)", "D4": "글" }, "names": { "v": "A1:A2", "k": "B1" }, "cols": { "A": 80 } } ], "children": [] }
  ]
}
"#;

fn opened(name: &str) -> Result<(Docs, String), Box<dyn StdError>> {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-sh3-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    pad_file::write(&path, &pad_file::from_str(SAMPLE)?.0)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id))
}

fn spec_of(update: &Value) -> Value {
    update["changed"].as_array().and_then(|r| r.iter().find(|r| r["id"] == "sh")).map_or(Value::Null, |r| r["spec"].clone())
}

fn cells_of(update: &Value) -> Value {
    spec_of(update)["cells"].clone()
}

/// 편집 하나를 적용한 뒤 되돌리면 영역 전체(칸·식·이름·크기)가 처음과 같다. 반환은 적용 직후 영역.
fn applied_then_undone(docs: &mut Docs, id: &str, args: &Value, original: &Value) -> Result<Value, Box<dyn StdError>> {
    let mut args = args.clone();
    args["spec"] = original.clone();
    let reply = docs.kind_call(id, "sheet", "transform", &args)?;
    let after = spec_of(&docs.apply(id, &json!({"op": "kind", "kind": "sheet", "region": "sh", "spec": reply["spec"]}))?);
    assert_ne!(&after, original, "편집이 실제로 무언가 바꿔야 비교가 뜻이 있다: {args}");
    assert_eq!(&spec_of(&docs.undo(id)?), original, "되돌리기 한 번으로 영역 전체가 처음과 같아야 한다: {args}");
    Ok(after)
}

#[test]
fn golden_transform_sort_then_kind_op_then_undo() -> TestResult {
    let (mut docs, id) = opened("sort")?;
    let spec = json!({"cells": {"A1": "3", "B1": "=A1*2", "A2": "1", "B2": "=A2*2"}});
    let reply = docs.kind_call(&id, "sheet", "transform", &json!({"region": "sh", "spec": spec, "action": "sort", "range": "A1:B2", "key": "A"}))?;
    assert_eq!(reply["spec"]["cells"], json!({"A1": "1", "A2": "3", "B1": "=A1*2", "B2": "=A2*2"}), "행이 옮겨 가며 같은 행 참조가 따라간다");
    let applied = docs.apply(&id, &json!({"op": "kind", "kind": "sheet", "region": "sh", "spec": reply["spec"]}))?;
    assert_eq!(cells_of(&applied)["A1"], "1");
    assert_eq!(cells_of(&docs.undo(&id)?)["A1"], "3", "되돌리기 한 번으로 정렬 전");
    Ok(())
}

#[test]
fn edge_transform_errors_reach_the_screen_as_text() -> TestResult {
    let (docs, id) = opened("errors")?;
    let bad = docs.kind_call(&id, "sheet", "transform", &json!({"spec": {"cells": {"A1": "=A1048576"}}, "action": "fill_down", "range": "A1:A2"}));
    assert!(bad.unwrap_err().contains("시트 밖"));
    assert!(docs.kind_call(&id, "sheet", "nope", &json!({})).is_err());
    Ok(())
}

#[test]
fn golden_undo_restores_the_whole_region_after_sort_fill_and_cut_paste() -> TestResult {
    let (mut docs, id) = opened("undo")?;
    let original = json!({
        "cells": {"A1": "3", "B1": "=A1*2", "A2": "1", "B2": "=A2*2", "C1": "=SUM(A1:A2)", "D4": "글"},
        "names": {"v": "A1:A2", "k": "B1"},
        "cols": {"A": 80},
    });
    for args in [
        json!({"action": "sort", "range": "A1:B2", "key": "A"}),
        json!({"action": "fill_down", "range": "B1:B3"}),
        json!({"action": "move", "range": "A1:B2", "to": "E1"}),
    ] {
        applied_then_undone(&mut docs, &id, &args, &original)?;
    }
    // 잘라 붙이기는 다른 칸의 식(C1)과 이름(v·k)까지 따라갔다가 한 번에 돌아온다.
    let moved = applied_then_undone(&mut docs, &id, &json!({"action": "move", "range": "A1:B2", "to": "E1"}), &original)?;
    assert_eq!(moved["cells"]["C1"], "=SUM(E1:E2)");
    assert_eq!([&moved["names"]["v"], &moved["names"]["k"]], ["E1:E2", "F1"]);
    assert_eq!(moved["cols"], original["cols"]);
    Ok(())
}
