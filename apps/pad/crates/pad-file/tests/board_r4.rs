//! 프로젝트 보드 4단계(내보내기, 보드 설계서 6절·7.1 4단계 줄): 거른 카드의 '본 줄' 표·쓴 줄 별표·부품 카드 표, 같은 판 → 같은 바이트, 순서(띠·x 순·묶음), `.odboardz` 왕복.
//! 거르기 읽기 규칙은 공용 사례 표 `crates/pad-app/tests/fixtures/board_filter_cases.json` 을 화면(JS) 시험과 같이 읽는다. 자료는 지어낸 것.
use pad_core::{Document, Validity};
use pad_file::export::{self, Input, Pin, SelectorOut, table_view};
use pad_file::{assets, board};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::{error::Error as StdError, fs, io::Read};

mod tmp_dir;

type TestResult = Result<(), Box<dyn StdError>>;

fn fixture() -> Result<Value, Box<dyn StdError>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../pad-app/tests/fixtures/board_filter_cases.json");
    Ok(serde_json::from_str(&fs::read_to_string(path)?)?)
}

/// 공용 사례 표 전부: 화면 `filters.js tableView` 와 같은 답(보일 줄·숨긴 수·보일 열·한 구간).
#[test]
fn shared_filter_cases_give_the_same_answers_as_the_screen() -> TestResult {
    let cases = fixture()?;
    let cases = cases["cases"].as_array().ok_or("cases")?;
    assert!(cases.len() >= 12, "사례가 읽힌다: {}", cases.len());
    for case in cases {
        let name = case["name"].as_str().unwrap_or("?");
        let tables: Vec<&Value> = case["tables"].as_array().ok_or("tables")?.iter().collect();
        for (n, table) in tables.iter().enumerate() {
            let used: BTreeSet<usize> = case["used"][n.to_string()].as_array().into_iter().flatten().filter_map(Value::as_u64).map(|i| i as usize).collect();
            let tv = table_view(&case["view"], n, table, &used, Some(&tables));
            let want = &case["expect"][n];
            let rows: Vec<u64> = tv.rows.iter().map(|r| *r as u64).collect();
            let cols: Vec<u64> = tv.cols.iter().map(|c| *c as u64).collect();
            assert_eq!(json!(rows), want["rows"], "{name} — 표 {n} 보일 줄");
            assert_eq!(json!(tv.hidden), want["hidden"], "{name} — 표 {n} 숨긴 수");
            assert_eq!(json!(cols), want["cols"], "{name} — 표 {n} 보일 열");
            assert_eq!(json!(tv.pin.as_str()), want["pin"], "{name} — 표 {n} 한 구간");
        }
    }
    Ok(())
}

/// 공용 사례 표 star_cases: 쓴 줄 스냅숏이 가리키는 줄 — 화면 `evidenceOf` 와 같은 답(스냅숏 하나당 줄 하나, 수·참거짓 칸 글 규칙).
#[test]
fn shared_star_cases_find_the_same_rows_as_the_screen() -> TestResult {
    let all = fixture()?;
    let cases = all["star_cases"].as_array().ok_or("star_cases")?;
    assert!(cases.len() >= 6, "사례가 읽힌다: {}", cases.len());
    for case in cases {
        let name = case["name"].as_str().unwrap_or("?");
        let tables: Vec<&Value> = case["tables"].as_array().ok_or("tables")?.iter().collect();
        let strs = |v: &Value| v.as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or_default().to_owned()).collect::<Vec<_>>()).unwrap_or_default();
        let used: Vec<pad_core::UsedRow> = case["used"]
            .as_array()
            .ok_or("used")?
            .iter()
            .map(|u| pad_core::UsedRow {
                table: u["table"].as_str().unwrap_or_default().to_owned(),
                table_index: u["table_index"].as_u64().unwrap_or(0) as usize,
                row: u["row"].as_u64().unwrap_or(0) as usize,
                columns: strs(&u["columns"]),
                cells: strs(&u["cells"]),
            })
            .collect();
        let refs: Vec<&pad_core::UsedRow> = used.iter().collect();
        for n in 0..tables.len() {
            let got: Vec<u64> = export::marked_rows(&refs, &tables, n).into_iter().map(|r| r as u64).collect();
            assert_eq!(json!(got), case["expect"][n], "{name} — 표 {n}");
        }
    }
    Ok(())
}

#[test]
fn pin_names_are_the_four_screen_words() {
    let words: Vec<&str> = [Pin::None, Pin::Here, Pin::Other, Pin::Lost].iter().map(|p| p.as_str()).collect();
    assert_eq!(words, ["none", "here", "other", "lost"]);
}

// ---------------------------------------------------------------------------------------------------------------------
// 판 문서

fn card(id: &str, kind: &str, x: i64, y: i64, regions: &[&str], view: Value) -> Value {
    json!({"id": id, "type": "card", "kind": kind, "x": x, "y": y, "width": 300, "height": 200, "regions": regions, "view": view})
}

fn used_hb() -> Value {
    json!({"table": "판재", "table_index": 0, "row": 1, "columns": ["두께", "허용차", "비고"], "cells": ["8", "0.3", "표준"]})
}

/// 판: 왼쪽 위 표 카드(`t1`), 오른쪽 위 편람 카드(`hb`), 가운데 아래 선정기(`ls`) → 부품 카드(`pk`, pick 선), 맨 아래 계산(`m1`).
fn board_doc(hb_view: Value, tb_view: Value, pk_view: Value) -> Value {
    json!({
        "id": "b-1", "meta": {"title": "판", "format_version": {"major": 1, "minor": 10}, "units_system": "SI"},
        "sections": [{"id": "board", "kind": "flow", "children": [], "regions": [
            {"id": "hb", "type": "selector", "calc_on": true, "tool_id": "matbook", "inputs": {"card": "\"x\""}, "used": [used_hb()], "reason": "내식성 때문에"},
            {"id": "t1", "type": "table", "columns": [{"name": "a", "unit": "mm"}, {"name": "b"}, {"name": "c"}],
             "cells": [["1", "가", "x"], ["2", "나", "y"], ["3", "가", "z"], ["4", "다", "w"]]},
            {"id": "pk", "type": "selector", "calc_on": true, "tool_id": "lmg", "inputs": {}, "selection": {},
             "workbench": {"facets": [{"key": "series", "op": "in", "values": ["SHS"]}], "snapshot": {"total": 40, "left": 9, "pass": 3, "skipped": [], "at": "2026-12-01 10:30"}},
             "used": [
                {"table": "후보 형번", "table_index": 0, "row": 0, "columns": ["형번", "시리즈", "폭 W1 mm", "질량 kg"], "cells": ["SHS 25C", "SHS", "34", "1.5"]},
                {"table": "후보 형번", "table_index": 0, "row": 3, "columns": ["형번", "시리즈", "폭 W1 mm", "질량 kg"], "cells": ["SHS 30C", "SHS", "42", "2.1"]}]},
            {"id": "ls", "type": "selector", "calc_on": true, "tool_id": "lmsel", "inputs": {"mass_kg": "40 kg"}, "selection": {"model": "SHS 30C"}},
            {"id": "m1", "type": "math", "calc_on": true, "source": "F := 3 N"}
        ]}],
        "board": {"v": 1, "nodes": [
            card("c2", "handbook", 400, 40, &["hb"], hb_view),
            card("c1", "table", 40, 44, &["t1"], tb_view),
            card("c4", "parts", 400, 300, &["pk"], pk_view),
            card("c3", "selector", 40, 300, &["ls"], json!({})),
            card("c5", "calc", 40, 600, &["m1"], json!({}))],
         "edges": [{"id": "e1", "fromNode": "c3", "toNode": "c4", "kind": "pick"}]}
    })
}

fn open(v: &Value) -> Result<Document, Box<dyn StdError>> {
    Ok(pad_file::from_str(&v.to_string())?.0)
}

fn out(report: Value) -> SelectorOut {
    SelectorOut { validity: Validity::Complete, verdict_label: report.get("verdict_label").and_then(Value::as_str).map(str::to_owned), report }
}

fn hb_report() -> Value {
    json!({"ok": true, "items": [], "card": {"id": "c1", "title": "판재 편람", "tables": [
        {"title": "판재", "columns": ["두께", "허용차", "비고"], "rows": [["6", "0.2", "얇음"], ["8", "0.3", "표준"], ["10", "0.4", "표준"], ["12", "0.5", "두꺼움"], ["16", "0.6", "두꺼움"]]},
        {"title": "열처리", "columns": ["온도"], "rows": [["1050"], ["1100"]]}],
        "refs": [{"book": "재료 편람", "where": "p.12", "checked": true}]}})
}

fn tools() -> Vec<Value> {
    vec![json!({"id": "lmg", "title": "LM 가이드", "maker": "THK", "inputs": [],
        "workbench": {"kind": "pick", "family": "직선 안내", "facets": [
            {"key": "series", "label": "시리즈", "type": "enum"}, {"key": "W1", "label": "폭 W1", "type": "range", "unit": "mm"}, {"key": "mass", "label": "질량", "type": "range", "unit": "kg"}],
            "groups": [], "checks": []}})]
}

/// 내보내기 입력으로 `f` 를 부른다(영역 id → 지어낸 계산 결과).
fn with_input<T>(doc: &Document, f: impl FnOnce(&Input) -> T) -> T {
    let ordered = board::reading_order(doc);
    let result = |id: &str| (id == "m1").then(|| "3 N".to_owned());
    let selector = |id: &str| match id {
        "hb" => Some(out(hb_report())),
        "pk" => Some(out(json!({"ok": true, "items": [], "headline": "후보 9개"}))),
        _ => None,
    };
    let tools = tools();
    f(&Input { doc: &ordered, result: &result, selector: &selector, tools: &tools, title: "보고" })
}

fn md(doc: &Document) -> String {
    with_input(doc, |i| String::from_utf8(export::to_markdown(i).bytes).unwrap_or_default())
}

#[test]
fn same_board_gives_the_same_bytes_twice_in_every_format() -> TestResult {
    let doc = open(&board_doc(json!({"rows": [{"table": 0, "col": "두께", "at": 0, "keep": ["8"]}]}), json!({"cols": [{"table": 0, "keep": ["a", "c"], "at": [0, 2]}]}), json!({"cols": ["W1"]})))?;
    let a = with_input(&doc, |i| (export::to_markdown(i).bytes, export::to_html(i).bytes, export::to_latex(i).bytes, export::to_docx(i).map(|e| e.bytes)));
    let b = with_input(&doc, |i| (export::to_markdown(i).bytes, export::to_html(i).bytes, export::to_latex(i).bytes, export::to_docx(i).map(|e| e.bytes)));
    assert_eq!(a.0, b.0, "md");
    assert_eq!(a.1, b.1, "html");
    assert_eq!(a.2, b.2, "tex");
    assert_eq!(a.3?, b.3?, "docx");
    assert!(!a.0.is_empty());
    Ok(())
}

#[test]
fn handbook_card_filtered_carries_seen_rows_and_stars_and_not_the_whole_table() -> TestResult {
    // 두께 8·10 만 남기고(보인 줄 둘), 별표한 줄(두께 8)은 늘 보인다. 열은 셋 모두 보임.
    let doc = open(&board_doc(json!({"rows": [{"table": 0, "col": "두께", "at": 0, "keep": ["8", "10"]}]}), json!({}), json!({})))?;
    let text = md(&doc);
    assert!(text.contains("본 줄(5줄 중 2줄)"), "{text}");
    assert!(text.contains("쓴 줄(★ 별표한 줄)"), "{text}");
    assert!(text.contains("| ★ | 8 | 0.3 | 표준 |"), "별표한 줄은 ★ 열에: {text}");
    assert!(text.contains("| 10 | 0.4 | 표준 |"), "{text}");
    for hidden in ["얇음", "두꺼움"] {
        assert!(!text.contains(hidden), "거른 줄 '{hidden}' 은 싣지 않는다: {text}");
    }
    assert!(text.contains("표 전체 5줄은 싣지 않았습니다"), "{text}");
    // 거르지 않은 표(열처리)는 그대로 전부
    assert!(text.contains("1050") && text.contains("1100"), "{text}");
    // 근거(refs)는 접지 않는다
    assert!(text.contains("재료 편람"), "{text}");
    Ok(())
}

#[test]
fn handbook_and_table_cards_unfiltered_keep_the_existing_output_and_line_count() -> TestResult {
    // 편람·표 카드만 둔 판(거르지 않음)과 같은 영역을 보드 없는 문서에 넣은 내보내기는 줄 수가 같다(이름만 '쓴 값' ↔ '쓴 줄(★ …)', 영역 순서는 판의 자리대로라 같게 맞춘다).
    let mut raw = board_doc(json!({}), json!({}), json!({}));
    raw["sections"][0]["regions"] = json!([raw["sections"][0]["regions"][1].clone(), raw["sections"][0]["regions"][0].clone()]);
    raw["board"]["nodes"] = json!([raw["board"]["nodes"][1].clone(), raw["board"]["nodes"][0].clone()]);
    raw["board"]["edges"] = json!([]);
    let board = open(&raw)?;
    let mut plain = board.clone();
    plain.board = String::new();
    let (b, p) = (md(&board), md(&plain));
    // 판 문서만 카드 앞에 도구 띠·입력 줄을 더 낸다(결함 찾기 2회차 2) — 그 몫(띠 한 줄·"입력"·입력 한 줄, 문단 사이 빈 줄 포함)만 더 길다.
    let extra = "**matbook**\n\n입력\n\n- card: \"x\"\n\n";
    assert!(b.contains(extra), "{b}");
    assert_eq!(b.lines().count(), p.lines().count() + extra.lines().count(), "판:\n{b}\n문서:\n{p}");
    assert!(p.contains("쓴 값") && !p.contains("본 줄"), "{p}");
    assert!(b.contains("전체 5줄 가운데 쓴 줄 1줄만 옮겼습니다"), "별표가 있으면 표 전체는 안 싣는다(지금 규칙): {b}");
    Ok(())
}

#[test]
fn table_card_filtered_keeps_visible_columns_units_and_says_how_many_rows() -> TestResult {
    let doc = open(&board_doc(json!({}), json!({"rows": [{"table": 0, "col": "b", "at": 1, "keep": ["가"]}], "cols": [{"table": 0, "keep": ["a", "c"], "at": [0, 2]}]}), json!({})))?;
    let text = md(&doc);
    assert!(text.contains("본 줄(4줄 중 2줄)"), "{text}");
    assert!(text.contains("보인 열 2개(전체 3개)"), "{text}");
    assert!(text.contains("a (mm)") && text.contains("| 1 | x |") && text.contains("| 3 | z |"), "{text}");
    assert!(!text.contains("| 2 |") && !text.contains("| 4 |"), "거른 줄은 안 싣는다: {text}");
    Ok(())
}

#[test]
fn parts_card_lists_visible_columns_for_starred_and_chosen_rows_only() -> TestResult {
    let doc = open(&board_doc(json!({}), json!({}), json!({"cols": ["W1"]})))?;
    let text = md(&doc);
    // 별표 둘 + 선정기(ls)가 고른 SHS 30C(별표와 겹침) → 두 줄, 보이는 열은 폭 W1 mm 하나
    assert!(text.contains("부품 표 — 쓴 줄(★)과 선정기의 고른 줄·추천"), "{text}");
    assert!(text.contains("보인 열 1개(전체 3개)"), "{text}");
    assert!(text.contains("| ★ 쓴 줄 | SHS 25C | 34 |"), "{text}");
    assert!(text.contains("| ★ 쓴 줄 · 고른 줄 | SHS 30C | 42 |"), "{text}");
    assert!(!text.contains("1.5") && !text.contains("2.1"), "숨긴 열 값은 안 싣는다: {text}");
    // 조건·후보 수는 그대로(작업대 증빙)
    assert!(text.contains("40"), "{text}");
    Ok(())
}

#[test]
fn parts_card_chosen_without_star_has_no_values_and_says_so() -> TestResult {
    let mut raw = board_doc(json!({}), json!({}), json!({}));
    raw["sections"][0]["regions"][2]["used"] = json!([]);
    let text = md(&open(&raw)?);
    assert!(text.contains("| 고른 줄 | SHS 30C |"), "{text}");
    assert!(text.contains("고른 줄·추천의 값은 별표하지 않아 싣지 않았습니다"), "{text}");
    Ok(())
}

#[test]
fn reading_order_puts_bands_left_to_right_and_numbers_cards_the_same_way() -> TestResult {
    let doc = open(&board_doc(json!({}), json!({}), json!({})))?;
    // c1(40,44)·c2(400,40) 같은 띠 → 왼쪽부터 / c3(40,300)·c4(400,300) / c5
    assert_eq!(board::card_order(&doc), ["c1", "c2", "c3", "c4", "c5"]);
    let text = md(&doc);
    let at = |s: &str| text.find(s).unwrap_or(usize::MAX);
    assert!(at("a (mm)") < at("판재") && at("판재") < at("LM 가이드") && at("F") != usize::MAX, "{text}");
    // 카드 제목은 제목 줄로 나간다(근거는 접지 않으므로 `view.fold` 는 내보내기에 영향이 없다)
    let mut titled = doc.clone();
    let mut tb: Value = serde_json::from_str(&titled.board)?;
    tb["nodes"][1]["title"] = json!("이송 부품");
    tb["nodes"][1]["view"] = json!({"fold": {"evidence": true}});
    titled.board = tb.to_string();
    let t = md(&titled);
    assert!(t.contains("# 이송 부품"), "{t}");
    assert!(t.contains("선정 이유: 내식성 때문에") && t.contains("1050"), "접힘은 내보내기에 영향이 없다: {t}");
    // 카드를 옮기면(c2 를 맨 아래로) 번호도 바뀐다
    let mut moved = doc.clone();
    let mut b: Value = serde_json::from_str(&moved.board)?;
    b["nodes"][0]["y"] = json!(900);
    moved.board = b.to_string();
    assert_eq!(board::card_order(&moved), ["c1", "c3", "c4", "c5", "c2"]);
    Ok(())
}

#[test]
fn card_order_skips_cards_with_no_regions_and_counts_multi_line_cards_once() -> TestResult {
    let mut raw = board_doc(json!({}), json!({}), json!({}));
    raw["board"]["nodes"].as_array_mut().ok_or("nodes")?.push(card("c9", "memo", 700, 40, &[], json!({})));
    raw["sections"][0]["regions"].as_array_mut().ok_or("regions")?.push(json!({"id": "m2", "type": "math", "source": "G := 4 N"}));
    raw["board"]["nodes"][4]["regions"] = json!(["m1", "m2"]);
    let doc = open(&raw)?;
    assert_eq!(board::card_order(&doc), ["c1", "c2", "c3", "c4", "c5"]);
    Ok(())
}

#[test]
fn board_without_a_view_exports_like_a_plain_document() -> TestResult {
    let mut raw = board_doc(json!({}), json!({}), json!({}));
    for n in raw["board"]["nodes"].as_array_mut().ok_or("nodes")? {
        n.as_object_mut().ok_or("node")?.remove("view");
    }
    let doc = open(&raw)?;
    let text = md(&doc);
    assert!(!text.contains("본 줄"), "{text}");
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------------
// .odboardz

fn unzip(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, Box<dyn StdError>> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
    let mut out = Vec::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i)?;
        let mut data = Vec::new();
        f.read_to_end(&mut data)?;
        out.push((f.name()?.to_string(), data));
    }
    Ok(out)
}

const PNG: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x72, 0x76];

#[test]
fn odboardz_round_trips_the_board_file_and_its_used_assets() -> TestResult {
    let dir = tmp_dir::temp_dir("pad-board-r4", "odboardz")?;
    let file = dir.join("이송.odboard");
    let used = assets::put(&file, PNG)?;
    let unused = assets::put(&file, b"unused-bytes")?;
    let mut raw = board_doc(json!({}), json!({}), json!({}));
    raw["sections"][0]["regions"].as_array_mut().ok_or("regions")?.push(json!({"id": "im", "type": "image", "calc_on": false, "asset_id": used, "alt": "그림"}));
    raw["board"]["nodes"].as_array_mut().ok_or("nodes")?.push(card("c6", "image", 40, 900, &["im"], json!({})));
    let doc = open(&raw)?;
    pad_file::write(&file, &doc)?;
    let packed = export::to_odpadz(&file)?;
    assert_eq!(export::to_odpadz(&file)?, packed, "같은 판 → 같은 묶음 바이트");
    let parts = unzip(&packed)?;
    let get = |n: &str| parts.iter().find(|p| p.0 == n).map(|p| p.1.clone());
    assert_eq!(get("이송.odboard"), Some(fs::read(&file)?), "판 파일 바이트가 원본과 같다");
    assert_eq!(get(&format!("이송.odboard.assets/{used}")), Some(PNG.to_vec()), "쓰는 자산은 판 이름의 그림 폴더로");
    assert!(get(&format!("이송.odboard.assets/{unused}")).is_none(), "안 쓰는 자산은 없다");
    assert_eq!(parts.len(), 2);
    // 풀어서 다시 열면 같은 판·같은 자산
    let out = dir.join("풀기");
    fs::create_dir_all(out.join("이송.odboard.assets"))?;
    fs::write(out.join("이송.odboard"), get("이송.odboard").ok_or("판")?)?;
    fs::write(out.join(format!("이송.odboard.assets/{used}")), get(&format!("이송.odboard.assets/{used}")).ok_or("자산")?)?;
    let (again, _) = pad_file::read(&out.join("이송.odboard"))?;
    assert_eq!(again, doc, "같은 판");
    assert_eq!(assets::read(&out.join("이송.odboard"), &used)?, PNG.to_vec(), "같은 자산");
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
