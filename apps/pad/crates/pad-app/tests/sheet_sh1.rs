//! W8-1 SH1 시트 엔진 — 앱 경계: sheet 영역 넣기 → `kind` op 로 칸 바꾸기 → summary 결과 JSON, 저장·다시 열기, 되돌리기·다시 하기. 창 없음.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

fn open(name: &str) -> Result<(Docs, String, PathBuf), Box<dyn StdError>> {
    let text = json!({
        "id": "d1",
        "meta": { "title": "시트", "format_version": { "major": 1, "minor": 7 } },
        "sections": [{ "id": "s1", "kind": "flow", "children": [], "regions": [
            { "id": "r1", "type": "math", "source": "k := 2" },
            { "id": "r2", "type": "math", "source": "x := L*k" }
        ] }]
    })
    .to_string();
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-sh1-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    fs::write(&path, text)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id, path))
}

fn set_cells(docs: &mut Docs, id: &str, sheet: &str, cells: &Value, names: &Value) -> Result<(), Box<dyn StdError>> {
    docs.apply(id, &json!({ "op": "kind", "kind": "sheet", "region": sheet, "spec": { "cells": cells, "names": names } }))?;
    Ok(())
}

#[test]
fn golden_insert_sheet_set_cells_and_read_results_in_summary() -> TestResult {
    let (mut docs, id, _) = open("golden")?;
    let inserted = docs.apply(&id, &json!({ "op": "insert_region", "after": "r1", "kind": "sheet" }))?;
    let sheet = inserted["changed"][0]["id"].as_str().ok_or("id")?.to_owned();
    // 빈 시트: 칸 0개·오류 0개. 아직 이름 L 이 없으니 r2 의 L 은 단위 리터(0.001 m³) — L*k = 0.002 m³.
    let summary = docs.summary_of(&id)?;
    assert_eq!(summary["results"][&sheet]["text"], "칸 0개 · 오류 0개", "{summary}");
    assert_eq!(summary["results"]["r2"]["text"], "0.002 (SI 단위)", "{summary}");
    // A1 = 3 m, B1 = 4 m, C1 = sqrt(9+16) m = 5 m, D1 = 빈 칸 B2 를 읽어 오류. L → C1, r2 = L*k = 5 m * 2 = 10 m.
    set_cells(&mut docs, &id, &sheet, &json!({"A1": "3 m", "B1": "4 m", "C1": "=sqrt(A1^2+B1^2)", "D1": "=B2", "E1": "부품명"}), &json!({"L": "C1", "v": "A1:B1"}))?;
    let summary = docs.summary_of(&id)?;
    let shown = &summary["results"][&sheet];
    assert_eq!(shown["text"], "칸 5개 · 오류 1개", "{summary}");
    assert_eq!(shown["sheet"]["cells"]["C1"], json!({"text": "5 (SI 단위)"}), "{summary}");
    assert_eq!(shown["sheet"]["cells"]["E1"], json!({"text": "부품명"}));
    assert_eq!(shown["sheet"]["cells"]["D1"]["code"], "empty_cell");
    assert!(shown["sheet"]["cells"]["D1"]["error"].is_string() && shown["sheet"]["cells"]["D1"].get("origin").is_none());
    assert_eq!(shown["sheet"]["names"]["L"], json!({"text": "5 (SI 단위)"}));
    assert_eq!(shown["sheet"]["names"]["v"], json!({"text": "1×2 행렬 (SI 단위)"}));
    assert_eq!(summary["results"]["r2"]["text"], "10 (SI 단위)", "{summary}");
    Ok(())
}

#[test]
fn regression_save_reopen_undo_redo_follow_the_sheet() -> TestResult {
    let (mut docs, id, path) = open("persist")?;
    let sheet = docs.apply(&id, &json!({ "op": "insert_region", "after": "r1", "kind": "sheet" }))?["changed"][0]["id"].as_str().ok_or("id")?.to_owned();
    set_cells(&mut docs, &id, &sheet, &json!({"A1": "=6/2", "B1": "=A1*A1"}), &json!({"L": "B1"}))?;
    let before = docs.summary_of(&id)?["results"].clone();
    assert_eq!(before["r2"]["text"], "18", "L = 3*3 = 9, r2 = 9*2");
    docs.save(&id)?;
    docs.close(&id)?;
    let reopened = docs.open(&path)?;
    assert_eq!(reopened["results"], before, "저장 → 다시 열기 뒤 결과가 같다");
    let id = reopened["id"].as_str().ok_or("id")?.to_owned();
    // 칸을 고친 뒤 되돌리기·다시 하기가 결과를 따라간다: A1 = 4 → B1 = 16 → r2 = 32.
    set_cells(&mut docs, &id, &sheet, &json!({"A1": "4", "B1": "=A1*A1"}), &json!({"L": "B1"}))?;
    assert_eq!(docs.summary_of(&id)?["results"]["r2"]["text"], "32");
    docs.undo(&id)?;
    assert_eq!(docs.summary_of(&id)?["results"], before, "되돌리기 뒤 옛 결과");
    docs.redo(&id)?;
    assert_eq!(docs.summary_of(&id)?["results"]["r2"]["text"], "32", "다시 하기 뒤 새 결과");
    Ok(())
}

#[test]
fn edge_kind_call_accepts_sheet_but_still_rejects_frozen() -> TestResult {
    let (docs, id, _) = open("kinds")?;
    let unknown_kind = |kind: &str| docs.kind_call(&id, kind, "nope", &json!({})).err().is_some_and(|e| e.contains("모르는 영역 종류"));
    assert!(!unknown_kind("sheet"), "sheet 는 종류로 받는다(이름이 없는 명령 오류는 별개)");
    assert!(unknown_kind("frozen"), "frozen 은 배포용 저장만 만든다");
    assert!(unknown_kind("hologram"));
    Ok(())
}
