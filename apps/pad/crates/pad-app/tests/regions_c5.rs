//! P5-C5 영역 계약 — 앱 경계: 옛 부 판(1.0~1.6)은 알림 없이 열림, 다음 판(1.11)은 알리고 보존, sheet 삽입·종류 op·View·unsupported·되돌리기. 창 없음.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

fn text(minor: u32, regions: &Value) -> String {
    json!({
        "id": "d1",
        "meta": { "title": "계약", "format_version": { "major": 1, "minor": minor } },
        "sections": [{ "id": "s1", "kind": "flow", "regions": regions, "children": [] }]
    })
    .to_string()
}

fn open(name: &str, text: &str) -> Result<(Docs, String, Value, PathBuf), Box<dyn StdError>> {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-c5-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    fs::write(&path, text)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let summary = docs.open(&path)?;
    let id = summary["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id, summary, path))
}

fn region<'a>(summary: &'a Value, id: &str) -> Result<&'a Value, Box<dyn StdError>> {
    summary["regions"].as_array().and_then(|rs| rs.iter().find(|r| r["id"] == id)).ok_or_else(|| format!("영역 {id} 없음").into())
}

#[test]
fn regression_older_minors_1_0_to_1_6_open_without_a_notice_and_save_as_1_7() -> TestResult {
    for minor in 0..=6 {
        let (mut docs, id, summary, path) = open(&format!("older{minor}"), &text(minor, &json!([{ "id": "r1", "type": "math", "source": "a := 2" }])))?;
        assert_eq!(summary["warnings"], json!([]), "1.{minor}: {summary}");
        docs.save(&id)?;
        let saved: Value = serde_json::from_str(&fs::read_to_string(path)?)?;
        assert_eq!(saved["meta"]["format_version"], json!({ "major": 1, "minor": 7 }), "1.{minor}");
    }
    Ok(())
}

#[test]
fn regression_next_minor_1_11_is_noticed_and_unknown_content_survives_a_save() -> TestResult {
    let regions = json!([
        { "id": "r1", "type": "math", "source": "a := 2" },
        { "id": "h1", "type": "hologram", "payload": [1, 2] },
        { "id": "sh", "type": "sheet", "cells": { "A1": "1" }, "merge": [1] }
    ]);
    let (mut docs, id, summary, path) = open("next", &text(11, &regions))?;
    assert!(summary["warnings"].to_string().contains("1.11"), "다음 판은 알린다: {summary}");
    assert_eq!(region(&summary, "sh")?["spec"]["cells"], json!({ "A1": "1" }), "sheet 본문이 View spec 에 실린다");
    docs.save(&id)?;
    let saved: Value = serde_json::from_str(&fs::read_to_string(path)?)?;
    assert_eq!(saved["meta"]["format_version"], json!({ "major": 1, "minor": 11 }), "더 새 부 판은 낮추지 않는다");
    assert_eq!((saved["sections"][0]["regions"][1].clone(), saved["sections"][0]["regions"][2]["merge"].clone()), (regions[1].clone(), json!([1])));
    Ok(())
}

#[test]
fn regression_sheet_insert_set_spec_undo_and_unsupported_result() -> TestResult {
    let (mut docs, id, _, _) = open("sheet", &text(6, &json!([{ "id": "r1", "type": "math", "source": "a := 2" }])))?;
    let u = docs.apply(&id, &json!({ "op": "insert_region", "after": "r1", "kind": "sheet" }))?;
    let sid = u["changed"][0]["id"].as_str().ok_or("id")?.to_owned();
    docs.apply(&id, &json!({ "op": "kind", "kind": "sheet", "region": sid, "spec": { "cells": { "A1": "=2*3" }, "names": { "L": "A1:A1" } } }))?;
    let summary = docs.summary_of(&id)?;
    assert_eq!((region(&summary, &sid)?["kind"].clone(), region(&summary, &sid)?["spec"]["names"].clone()), (json!("sheet"), json!({ "L": "A1:A1" })));
    // W8-1 SH1: 시트는 칸을 계산한다(옛 단언 `unsupported` 를 새 계약으로 바꿈) — A1 = 2*3, 이름 L = A1:A1 = 6.
    assert_eq!(summary["results"][&sid]["sheet"]["cells"]["A1"]["text"], "6", "{summary}");
    assert_eq!(summary["results"][&sid]["sheet"]["names"]["L"]["text"], "6", "{summary}");
    // 모양이 틀린 편집은 거절하고 문서는 그대로.
    let before = pad_file::to_string(docs.document(&id).ok_or("문서")?)?;
    assert!(docs.apply(&id, &json!({ "op": "kind", "kind": "sheet", "region": sid, "spec": { "cells": { "A0": "x" } } })).is_err());
    assert_eq!(pad_file::to_string(docs.document(&id).ok_or("문서")?)?, before);
    docs.undo(&id)?;
    assert_eq!(region(&docs.summary_of(&id)?, &sid)?["spec"], json!({}));
    Ok(())
}
