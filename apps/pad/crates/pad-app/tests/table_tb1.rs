//! W8 표 연결(TB1) — 앱 경계: 표 영역 결과 `{text, table:{cells, columns}}`, 열 이름을 읽는 다른 영역, 저장·다시 열기, 되돌리기·다시 하기, 계산 끈 표. 창 없음.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

fn open(name: &str, regions: &Value) -> Result<(Docs, String, PathBuf), Box<dyn StdError>> {
    let text = json!({
        "id": "d1",
        "meta": { "title": "표", "format_version": { "major": 1, "minor": 7 } },
        "sections": [{ "id": "s1", "kind": "flow", "children": [], "regions": regions }]
    })
    .to_string();
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-tb1-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    fs::write(&path, text)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id, path))
}

fn table_region(id: &str, columns: &Value, cells: &Value) -> Value {
    json!({ "id": id, "type": "table", "columns": columns, "cells": cells })
}

fn set_table(docs: &mut Docs, id: &str, table: &str, columns: &Value, cells: &Value) -> Result<(), Box<dyn StdError>> {
    docs.apply(id, &json!({ "op": "kind", "kind": "table", "region": table, "spec": { "columns": columns, "cells": cells } }))?;
    Ok(())
}

#[test]
fn golden_table_result_carries_cell_text_column_errors_and_feeds_readers() -> TestResult {
    // L(mm) = [100, 200] mm, M = L*2 → 칸 글은 열 단위로 환산한 표시, x := L[1] = 0.2 m, 빈 칸은 그 칸만 오류.
    let regions = json!([
        table_region("t", &json!([{ "name": "L", "unit": "mm" }, { "name": "M", "unit": "mm" }, { "name": "E" }]), &json!([["100", "=L[ROW]*2", "1"], ["200", "=L[ROW]*2", ""]])),
        { "id": "x", "type": "math", "source": "x := L[1]" }
    ]);
    let (docs, id, _) = open("golden", &regions)?;
    let summary = docs.summary_of(&id)?;
    let shown = &summary["results"]["t"];
    assert_eq!(shown["text"], "열 3개 · 오류 1개", "{summary}");
    assert_eq!(shown["table"]["cells"][0][0], json!({ "text": "100 mm" }), "{shown}");
    assert_eq!(shown["table"]["cells"][1][1], json!({ "text": "400 mm" }), "{shown}");
    assert_eq!(shown["table"]["cells"][1][2]["code"], "empty_cell");
    assert!(shown["table"]["cells"][1][2]["error"].is_string() && shown["table"]["cells"][1][2].get("origin").is_none());
    assert_eq!(shown["table"]["cells"][0][2], json!({ "text": "1" }));
    assert_eq!(shown["table"]["columns"][0], json!({}));
    assert_eq!(shown["table"]["columns"][2]["code"], "empty_cell", "열 값도 그 오류");
    assert_eq!(summary["results"]["x"]["text"], "0.2 (SI 단위)", "{summary}");
    assert!(summary["results"].as_object().is_some_and(|r| r.keys().all(|k| !k.contains('#'))), "가상 영역 id 가 새지 않는다: {summary}");
    Ok(())
}

#[test]
fn edge_header_errors_show_in_columns() -> TestResult {
    let regions = json!([table_region("t", &json!([{ "name": "a+b" }, { "name": "r" }, { "name": "r" }, { "name": "u", "unit": "((" }, { "name": "ok" }]), &json!([["1", "1", "2", "3", "4"]]))]);
    let (docs, id, _) = open("header", &regions)?;
    let shown = docs.summary_of(&id)?["results"]["t"].clone();
    let codes: Vec<&Value> = shown["table"]["columns"].as_array().ok_or("columns")?.iter().map(|c| &c["code"]).collect();
    assert_eq!(codes, [&json!("invalid_name"), &json!("duplicate_name"), &json!("duplicate_name"), &json!("invalid_unit"), &Value::Null], "{shown}");
    assert_eq!(shown["text"], "열 5개 · 오류 4개");
    Ok(())
}

#[test]
fn regression_cycle_columns_error_every_cell_and_keep_the_rest() -> TestResult {
    let regions = json!([table_region("t", &json!([{ "name": "a" }, { "name": "b" }, { "name": "c" }]), &json!([["=b[0]", "=a[0]", "7"], ["=b[1]", "=a[1]", "8"]]))]);
    let (docs, id, _) = open("cycle", &regions)?;
    let shown = docs.summary_of(&id)?["results"]["t"].clone();
    assert_eq!(shown["table"]["cells"][1][0]["code"], "cycle", "{shown}");
    assert_eq!(shown["table"]["cells"][1][2], json!({ "text": "8" }), "{shown}");
    assert_eq!(shown["table"]["columns"][2], json!({}));
    Ok(())
}

#[test]
fn regression_save_reopen_undo_redo_follow_the_table() -> TestResult {
    let regions = json!([
        table_region("t", &json!([{ "name": "L" }]), &json!([["1"], ["2"]])),
        { "id": "x", "type": "math", "source": "x := L[1]" }
    ]);
    let (mut docs, id, path) = open("persist", &regions)?;
    let before = docs.summary_of(&id)?["results"].clone();
    assert_eq!(before["x"]["text"], "2");
    docs.save(&id)?;
    docs.close(&id)?;
    let reopened = docs.open(&path)?;
    assert_eq!(reopened["results"], before, "저장 → 다시 열기 뒤 결과가 같다");
    let id = reopened["id"].as_str().ok_or("id")?.to_owned();
    set_table(&mut docs, &id, "t", &json!([{ "name": "L" }]), &json!([["1"], ["9"]]))?;
    assert_eq!(docs.summary_of(&id)?["results"]["x"]["text"], "9");
    docs.undo(&id)?;
    assert_eq!(docs.summary_of(&id)?["results"], before, "되돌리기 뒤 옛 결과");
    docs.redo(&id)?;
    assert_eq!(docs.summary_of(&id)?["results"]["x"]["text"], "9", "다시 하기 뒤 새 결과");
    Ok(())
}

#[test]
fn edge_calc_off_table_has_no_result_and_defines_nothing() -> TestResult {
    let mut off = table_region("t", &json!([{ "name": "L" }]), &json!([["1"]]));
    off["calc_on"] = json!(false);
    let (docs, id, _) = open("off", &json!([off, { "id": "x", "type": "math", "source": "x := L" }]))?;
    let summary = docs.summary_of(&id)?;
    assert!(summary["results"].get("t").is_none(), "{summary}");
    assert_eq!(summary["results"]["x"]["text"], "0.001 (SI 단위)", "L 은 단위 리터(0.001 m³) — 표 열 이름이 아니다: {summary}");
    Ok(())
}
