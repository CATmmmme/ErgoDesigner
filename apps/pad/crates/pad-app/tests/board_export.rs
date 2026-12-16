//! 프로젝트 보드 4단계(보드 설계서 6절) 앱 쪽 시험: 요약·갱신의 `board_order`(읽는 순서 번호), 인쇄 요약의 읽는 순서·카드 제목 줄,
//! 보드 파일 내보내기(md 순서·`.odboardz` 짝 검사·왕복). 창 없음. 자료는 지어낸 것.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, io::Read, path::PathBuf};

mod tmp_dir;

type TestResult = Result<(), Box<dyn StdError>>;

fn text(s: &str) -> Value {
    json!({"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": s}]}]})
}

fn card(id: &str, title: &str, x: i64, y: i64, region: &str) -> Value {
    json!({"id": id, "type": "card", "kind": "memo", "x": x, "y": y, "width": 300, "height": 120, "regions": [region], "title": title, "view": {}})
}

/// 문서 순서 a, b, c 와 읽는 순서(윗줄 오른쪽·왼쪽, 아랫줄)가 다른 판.
fn open(name: &str) -> Result<(Docs, String, PathBuf, PathBuf), Box<dyn StdError>> {
    let raw = json!({
        "id": "b-1", "meta": {"title": "판", "format_version": {"major": 1, "minor": 10}, "units_system": "SI"},
        "sections": [{"id": "board", "kind": "flow", "children": [], "regions": [
            {"id": "a", "type": "text", "body": text("가운데줄 글")},
            {"id": "b", "type": "text", "body": text("오른쪽 글")},
            {"id": "c", "type": "text", "body": text("왼쪽 글")},
            {"id": "d", "type": "math", "calc_on": true, "source": "x := 2 m"}
        ]}],
        "board": {"v": 1, "nodes": [
            card("n1", "둘째 줄", 40, 300, "a"), card("n2", "오른쪽", 400, 40, "b"), card("n3", "왼쪽", 40, 44, "c"), card("n4", "", 40, 600, "d")
        ], "edges": []}
    });
    let dir = tmp_dir::temp_dir("pad-app-board-export", name)?;
    let path = dir.join("판.odboard");
    fs::write(&path, raw.to_string())?;
    let mut docs = Docs::default();
    docs.set_data_dir(dir.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id, dir, path))
}

fn export(docs: &mut Docs, id: &str, dir: &std::path::Path, format: &str) -> Result<Value, String> {
    let path = dir.join(format!("out.{format}"));
    docs.approve_picked_any(Some(path.clone()), &[format], true)?;
    docs.export_doc(id, format, path.to_string_lossy().as_ref())
}

#[test]
fn summary_and_update_carry_the_reading_order_for_the_number_badges() -> TestResult {
    let (mut docs, id, ..) = open("order")?;
    let s = docs.summary_of(&id)?;
    assert_eq!(s["board_order"], json!(["n3", "n2", "n1", "n4"]), "윗줄 왼쪽→오른쪽, 그 아래 순서");
    // 카드를 오른쪽 카드 위쪽 띠 맨 앞으로 옮기면 번호가 바뀌고, 갱신이 새 순서를 싣는다.
    let u = docs.apply(&id, &json!({"op": "board_patch", "nodes": {"n1": card("n1", "둘째 줄", 10, 30, "a")}}))?;
    assert_eq!(u["board_order"], json!(["n1", "n3", "n2", "n4"]), "{u}");
    let u = docs.apply(&id, &json!({"op": "set_units_system", "system": "USCS"}))?;
    assert!(u.get("board_order").is_none(), "보드가 그대로인 갱신은 싣지 않는다");
    Ok(())
}

#[test]
fn old_documents_have_no_board_order() -> TestResult {
    let mut docs = Docs::default();
    let s = docs.new_doc()?;
    assert_eq!(s["board_order"], Value::Null);
    Ok(())
}

#[test]
fn print_snapshot_lists_regions_in_reading_order_with_card_titles_as_heading_regions() -> TestResult {
    let (docs, id, ..) = open("print")?;
    let snap = docs.print_snapshot(&id)?;
    let regions = snap["regions"].as_array().ok_or("regions")?;
    let ids: Vec<&str> = regions.iter().filter_map(|r| r["id"].as_str()).collect();
    assert_eq!(ids, ["board-title-1", "c", "board-title-2", "b", "board-title-3", "a", "d"], "제목 글 영역 + 영역이 읽는 순서로: {ids:?}");
    let head = &regions[0]["body"]["content"][0];
    assert_eq!((head["type"].as_str(), head["content"][0]["text"].as_str()), (Some("heading"), Some("왼쪽")), "{head}");
    assert_eq!(regions[1]["kind"], "text");
    Ok(())
}

#[test]
fn print_snapshot_of_a_document_without_a_board_is_unchanged() -> TestResult {
    let mut docs = Docs::default();
    let s = docs.new_doc()?;
    let id = s["id"].as_str().ok_or("id")?.to_owned();
    let snap = docs.print_snapshot(&id)?;
    assert!(snap["regions"].as_array().is_some_and(|r| r.iter().all(|x| !x["id"].as_str().unwrap_or("").starts_with("board-title"))));
    Ok(())
}

#[test]
fn board_export_follows_the_reading_order_and_titles_become_heading_lines() -> TestResult {
    let (mut docs, id, dir, _) = open("md")?;
    let out = export(&mut docs, &id, &dir, "md")?;
    assert_eq!(out["format"], "md");
    let md = fs::read_to_string(dir.join("out.md"))?;
    let at = |s: &str| md.find(s).unwrap_or(usize::MAX);
    assert!(at("왼쪽 글") < at("오른쪽 글") && at("오른쪽 글") < at("가운데줄 글"), "읽는 순서로 나온다\n{md}");
    assert!(md.contains("# 왼쪽") && md.contains("# 둘째 줄"), "카드 제목은 제목 줄\n{md}");
    let again = export(&mut docs, &id, &dir, "md")?;
    assert_eq!(again["bytes"], out["bytes"], "같은 판 → 같은 크기");
    Ok(())
}

#[test]
fn bundle_kind_must_match_the_file_kind_and_round_trips() -> TestResult {
    let (mut docs, id, dir, _) = open("bundle")?;
    let err = export(&mut docs, &id, &dir, "odpadz").unwrap_err();
    assert!(err.contains(".odboardz"), "보드는 odboardz 로: {err}");
    let out = export(&mut docs, &id, &dir, "odboardz")?;
    assert_eq!(out["format"], "odboardz");
    let mut zip = zip::ZipArchive::new(fs::File::open(dir.join("out.odboardz"))?)?;
    let mut names: Vec<String> = Vec::new();
    for i in 0..zip.len() {
        names.push(zip.by_index(i)?.name()?.to_string());
    }
    assert_eq!(names, ["판.odboard"], "{names:?}");
    let mut body = Vec::new();
    zip.by_name("판.odboard")?.read_to_end(&mut body)?;
    assert_eq!(body, fs::read(dir.join("판.odboard"))?, "저장된 판 파일 그대로");
    Ok(())
}

#[test]
fn odboardz_of_an_old_sheet_is_refused_and_a_dirty_board_must_be_saved_first() -> TestResult {
    let (mut docs, id, dir, _) = open("dirty")?;
    docs.apply(&id, &json!({"op": "board_patch", "nodes": {"n1": card("n1", "둘째 줄", 10, 30, "a")}}))?;
    let err = export(&mut docs, &id, &dir, "odboardz").unwrap_err();
    assert!(err.contains("저장하지 않은 변경"), "{err}");

    let d2 = tmp_dir::temp_dir("pad-app-board-export", "sheet")?;
    let p = d2.join("a.odpad");
    let mut sheets = Docs::default();
    sheets.set_data_dir(d2.join("data"));
    let s = sheets.new_doc()?;
    let sid = s["id"].as_str().ok_or("id")?.to_owned();
    sheets.save_as(&sid, &p)?;
    let err = export(&mut sheets, &sid, &d2, "odboardz").unwrap_err();
    assert!(err.contains("보드 파일"), "{err}");
    Ok(())
}

/// 결함 찾기 1회차 2: 거른 표 카드의 인쇄 영역은 내보내기와 같은 항목(`board_items`)을 싣고, 거르지 않은 표·글 영역·보드 없는 문서는 싣지 않는다.
#[test]
fn print_snapshot_carries_the_export_items_only_for_filtered_table_cards() -> TestResult {
    let raw = json!({
        "id": "b-2", "meta": {"title": "판", "format_version": {"major": 1, "minor": 10}, "units_system": "SI"},
        "sections": [{"id": "board", "kind": "flow", "children": [], "regions": [
            {"id": "t1", "type": "table", "columns": [{"name": "a"}, {"name": "b"}], "cells": [["1", "가"], ["2", "나"], ["3", "가"]]},
            {"id": "t2", "type": "table", "columns": [{"name": "a"}, {"name": "b"}], "cells": [["1", "가"], ["2", "나"]]},
            {"id": "g", "type": "text", "body": text("글")}
        ]}],
        "board": {"v": 1, "nodes": [
            {"id": "n1", "type": "card", "kind": "table", "x": 40, "y": 40, "width": 300, "height": 120, "regions": ["t1"], "title": "거른 표",
             "view": {"rows": [{"table": 0, "col": "b", "at": 1, "keep": ["가"]}]}},
            card("n2", "그대로", 400, 40, "t2"), card("n3", "글", 40, 300, "g")
        ], "edges": []}
    });
    let dir = tmp_dir::temp_dir("pad-app-board-export", "items")?;
    let path = dir.join("판.odboard");
    fs::write(&path, raw.to_string())?;
    let mut docs = Docs::default();
    docs.set_data_dir(dir.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    let snap = docs.print_snapshot(&id)?;
    let regions = snap["regions"].as_array().ok_or("regions")?;
    let of = |rid: &str| regions.iter().find(|r| r["id"] == rid).ok_or(format!("{rid} 영역 없음"));
    let items = of("t1")?["board_items"].as_array().ok_or("거른 표에 board_items 없음")?;
    let table = items.iter().find(|i| i["t"] == "table").ok_or("표 항목 없음")?;
    assert_eq!(table["cells"].as_array().map(Vec::len), Some(2), "거른 표는 본 줄 둘만: {table}");
    assert!(of("t2")?.get("board_items").is_none(), "거르지 않은 표는 지금 그리기 그대로");
    assert!(of("g")?.get("board_items").is_none(), "글 영역은 싣지 않는다");
    // 보드 없는 문서는 아무 영역에도 싣지 않는다.
    let mut plain = Docs::default();
    let s = plain.new_doc()?;
    let pid = s["id"].as_str().ok_or("id")?.to_owned();
    let psnap = plain.print_snapshot(&pid)?;
    assert!(psnap["regions"].as_array().is_some_and(|r| r.iter().all(|x| x.get("board_items").is_none())));
    Ok(())
}
