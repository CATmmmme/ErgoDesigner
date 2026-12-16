//! 보드 4단계 결함 찾기 1회차(탐침 p1~p10)를 시험으로 옮긴 것 — 기준은 "화면에 보인 것 = 내보낸 것". 자료는 지어낸 것.
use pad_core::{Document, Validity};
use pad_file::board;
use pad_file::export::{self, Input, Pin, SelectorOut, table_view};
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn card(id: &str, kind: &str, x: i64, y: i64, regions: &[&str], view: Value) -> Value {
    json!({"id": id, "type": "card", "kind": kind, "x": x, "y": y, "width": 300, "height": 200, "regions": regions, "view": view})
}

fn open(v: &Value) -> Document {
    pad_file::from_str(&v.to_string()).expect("열린다").0
}

fn out(report: Value) -> SelectorOut {
    SelectorOut { validity: Validity::Complete, verdict_label: None, report }
}

fn doc_with(regions: Value, nodes: Value, edges: Value) -> Document {
    open(&json!({"id": "b-1", "meta": {"title": "판", "format_version": {"major": 1, "minor": 10}, "units_system": "SI"},
        "sections": [{"id": "board", "kind": "flow", "children": [], "regions": regions}],
        "board": {"v": 1, "nodes": nodes, "edges": edges}}))
}

/// (md, html, tex)
fn render(doc: &Document, reports: &[(&str, Value)], tools: &[Value], plain: bool) -> (String, String, String) {
    let ordered = if plain { doc.clone() } else { board::reading_order(doc) };
    let result = |_: &str| None::<String>;
    let selector = |id: &str| reports.iter().find(|(k, _)| *k == id).map(|(_, r)| out(r.clone()));
    let i = Input { doc: &ordered, result: &result, selector: &selector, tools, title: "보고" };
    (
        String::from_utf8(export::to_markdown(&i).bytes).expect("utf8"),
        String::from_utf8(export::to_html(&i).bytes).expect("utf8"),
        String::from_utf8(export::to_latex(&i).bytes).expect("utf8"),
    )
}

fn hb_region(used: Value) -> Value {
    json!({"id": "hb", "type": "selector", "calc_on": true, "tool_id": "bk", "inputs": {"card": "\"x\""}, "used": used})
}

fn count(s: &str, pat: &str) -> usize {
    s.matches(pat).count()
}

// ---- 1. 판정 표를 거르면 판정 열·계산 열·줄별 근거가 보이는 줄 몫으로 남는다 ------------------------------------------------

fn judged_report() -> Value {
    json!({"ok": true, "items": [], "card": {"id": "k", "title": "베어링", "tables": [
        {"title": "치수", "columns": ["호칭", "d", "D"], "rows": [["A1", "10", "30"], ["A2", "12", "32"], ["A3", "15", "35"]],
         "marks": ["충족", "미달", "판정 못 함"], "mark_notes": ["근거일", "근거이", "근거삼"], "calc": {"columns": ["수명 h"], "rows": [["100"], ["5"], [null]]}}]}})
}

#[test]
fn filtered_judged_table_keeps_judgment_and_calc_columns_and_notes_only_for_visible_rows() {
    let nodes = |v: Value| json!([card("c1", "handbook", 0, 0, &["hb"], v)]);
    let un = doc_with(json!([hb_region(json!([]))]), nodes(json!({})), json!([]));
    let fl = doc_with(json!([hb_region(json!([]))]), nodes(json!({"rows": [{"table": 0, "col": "호칭", "at": 0, "keep": ["A2", "A3"]}]})), json!([]));
    let a = render(&un, &[("hb", judged_report())], &[], false).0;
    assert!(a.contains("| 호칭 | d | D | 판정 | 수명 h |") && a.contains("근거일"), "거르지 않은 표는 예전 그대로\n{a}");
    let b = render(&fl, &[("hb", judged_report())], &[], false);
    for (name, s) in [("md", &b.0), ("html", &b.1), ("tex", &b.2)] {
        assert!(s.contains("수명 h"), "{name}: 계산 열\n{s}");
        assert!(s.contains("✗ 미달") && s.contains("– 판정 못 함"), "{name}: 판정 칸\n{s}");
        assert!(s.contains("근거이") && s.contains("근거삼"), "{name}: 보이는 줄의 근거\n{s}");
        assert!(!s.contains("근거일"), "{name}: 안 보이는 줄의 근거는 싣지 않는다\n{s}");
    }
    assert!(b.0.contains("본 줄(3줄 중 2줄)"), "{}", b.0);
    assert!(b.0.contains("| A2 | 12 | 32 | ✗ 미달 | 5 |"), "{}", b.0);
    assert!(!b.0.contains("| A1 |"), "{}", b.0);
    assert!(b.0.contains("A2: ") && b.0.contains("A3: "), "근거 앞 이름은 보이는 첫 칸\n{}", b.0);
}

#[test]
fn filtered_judged_table_with_hidden_columns_keeps_judgment_columns_after_the_visible_ones() {
    let nodes = json!([card("c1", "handbook", 0, 0, &["hb"], json!({"cols": [{"table": 0, "keep": ["호칭", "D"], "at": [0, 2]}]}))]);
    let d = doc_with(json!([hb_region(json!([]))]), nodes, json!([]));
    let md = render(&d, &[("hb", judged_report())], &[], false).0;
    assert!(md.contains("| 호칭 | D | 판정 | 수명 h |"), "{md}");
    assert!(md.contains("근거일") && md.contains("근거이") && md.contains("근거삼"), "줄을 안 뺐으니 근거 전부\n{md}");
    assert!(!md.contains("표 전체"), "열만 숨겼다\n{md}");
    assert!(md.contains("숨긴 열 1개는 싣지 않았습니다"), "{md}");
}

// ---- 4. ★ 찾기는 화면 locateRow 와 같다 ------------------------------------------------------------------------------------

#[test]
fn star_lookup_reads_numbers_like_the_screen_and_marks_one_row_per_snapshot() {
    let report = json!({"ok": true, "items": [], "card": {"id": "k", "title": "편람", "tables": [
        {"title": "표", "columns": ["두께", "허용", "있음"], "rows": [[3.0, 2.50, true], [4.0, 0.5, false], [5.0, 0.6, true]]}]}});
    // 화면이 저장하는 칸 글: 수는 JS String, 참거짓은 빈 글(selectorview txt).
    let used = json!([{"table": "표", "table_index": 0, "row": 0, "columns": ["두께", "허용", "있음"], "cells": ["3", "2.5", ""]}]);
    let nodes = json!([card("c1", "handbook", 0, 0, &["hb"], json!({"rows": [{"table": 0, "col": "두께", "at": 0, "keep": ["5"]}]}))]);
    let d = doc_with(json!([hb_region(used)]), nodes, json!([]));
    let md = render(&d, &[("hb", report)], &[], false).0;
    assert!(md.contains("본 줄(3줄 중 2줄)"), "{md}");
    assert!(md.contains("| ★ | 3 | 2.5 |"), "수 칸도 ★ 를 찾는다\n{md}");
    assert_eq!(count(&md, "★ |"), 1, "{md}");
}

#[test]
fn identical_rows_get_one_star_only() {
    let report = json!({"ok": true, "items": [], "card": {"id": "k", "title": "편람", "tables": [
        {"title": "표", "columns": ["종류", "값"], "rows": [["가", "1"], ["나", "2"], ["가", "1"], ["다", "3"]]}]}});
    let used = json!([{"table": "표", "table_index": 0, "row": 0, "columns": ["종류", "값"], "cells": ["가", "1"]}]);
    let nodes = json!([card("c1", "handbook", 0, 0, &["hb"], json!({"rows": [{"table": 0, "col": "종류", "at": 0, "keep": ["다"]}]}))]);
    let d = doc_with(json!([hb_region(used)]), nodes, json!([]));
    let md = render(&d, &[("hb", report)], &[], false).0;
    assert!(md.contains("본 줄(4줄 중 2줄)"), "같은 칸의 둘째 줄은 쓴 줄이 아니다\n{md}");
    assert_eq!(count(&md, "★ |"), 1, "{md}");
}

#[test]
fn star_snapshot_falls_back_to_the_first_equal_row_when_its_row_number_moved() {
    let report = json!({"ok": true, "items": [], "card": {"id": "k", "title": "편람", "tables": [
        {"title": "표", "columns": ["종류", "값"], "rows": [["가", "1"], ["나", "2"], ["가", "1"]]}]}});
    let used = json!([{"table": "표", "table_index": 0, "row": 2, "columns": ["종류", "값"], "cells": ["가", "1"]}]); // row 자리 칸이 같으면 그 줄(화면 locateRow)
    let nodes = json!([card("c1", "handbook", 0, 0, &["hb"], json!({"rows": [{"table": 0, "col": "종류", "at": 0, "keep": ["나"]}]}))]);
    let d = doc_with(json!([hb_region(used)]), nodes, json!([]));
    let md = render(&d, &[("hb", report)], &[], false).0;
    let rows: Vec<&str> = md.lines().filter(|l| l.starts_with("| ★") || l.starts_with("|  |") || l.starts_with("| 나")).collect();
    assert!(md.contains("본 줄(3줄 중 2줄)"), "{md}");
    assert!(md.lines().any(|l| l.contains("★") && l.contains("가")), "{rows:?}\n{md}");
}

// ---- 5. 수 글은 JS String 과 같다 --------------------------------------------------------------------------------------------

#[test]
fn number_text_follows_ecmascript_number_to_string() {
    let cases = r"[0.000001, 1e-7, 1.5e-6, 123456789012345680000, 1e21, -0.0, 0.1, 2.50, 3.0, 1e300, 1234.5678, -12.5, 100, 0.00000123, 12345678901234567890123]";
    let want = ["0.000001", "1e-7", "0.0000015", "123456789012345680000", "1e+21", "0", "0.1", "2.5", "3", "1e+300", "1234.5678", "-12.5", "100", "0.00000123", "1.2345678901234568e+22"];
    let rows: Vec<Value> = serde_json::from_str::<Vec<Value>>(cases).expect("수").into_iter().map(|v| json!([v])).collect();
    let table = json!({"columns": ["v"], "rows": rows});
    for (k, w) in want.iter().enumerate() {
        let view = json!({"rows": [{"table": 0, "col": "v", "at": 0, "keep": [w]}]});
        let tv = table_view(&view, 0, &table, &BTreeSet::new(), None);
        assert_eq!(tv.rows, vec![k], "keep {w}");
    }
}

#[test]
fn number_cells_print_like_the_screen() {
    let rows: Vec<Value> = serde_json::from_str::<Vec<Value>>(r"[1.5e-6, 2.50, -0.0, 3.0]").expect("수").into_iter().map(|v| json!([v, "x"])).collect();
    let report = json!({"ok": true, "items": [], "card": {"id": "k", "title": "편람", "tables": [{"title": "표", "columns": ["v", "숨김"], "rows": rows}]}});
    let nodes = json!([card("c1", "handbook", 0, 0, &["hb"], json!({"cols": [{"table": 0, "keep": ["v"], "at": [0]}]}))]);
    let d = doc_with(json!([hb_region(json!([]))]), nodes, json!([]));
    let md = render(&d, &[("hb", report)], &[], false).0;
    for l in ["| 0.0000015 |", "| 2.5 |", "| 0 |", "| 3 |"] {
        assert!(md.contains(l), "{l}\n{md}");
    }
}

// ---- 6. 다른 표의 한 구간으로 감춘 표는 싣지 않는다 ---------------------------------------------------------------------------

fn two_tables() -> Value {
    json!({"ok": true, "items": [], "card": {"id": "k", "title": "편람", "tables": [
        {"title": "표A", "columns": ["a"], "rows": [["1"], ["2"]]}, {"title": "표B", "columns": ["b"], "rows": [["x"], ["y"]], "note": "표B 설명"}]}})
}

#[test]
fn table_hidden_by_a_pin_on_another_table_is_left_out_like_the_screen() {
    let nodes = json!([card("c1", "handbook", 0, 0, &["hb"], json!({"pin": {"table": 0, "row": 1, "cells": ["2"]}}))]);
    let d = doc_with(json!([hb_region(json!([]))]), nodes, json!([]));
    let r = render(&d, &[("hb", two_tables())], &[], false);
    for (name, s) in [("md", &r.0), ("html", &r.1), ("tex", &r.2)] {
        assert!(s.contains("표A"), "{name}\n{s}");
        assert!(!s.contains("표B"), "{name}: 감춘 표는 제목·설명도 없다\n{s}");
    }
    assert!(r.0.contains("본 줄(2줄 중 1줄)") && !r.0.contains("2줄 중 0줄"), "{}", r.0);
}

#[test]
fn table_with_a_used_row_stays_when_another_table_is_pinned() {
    let used = json!([{"table": "표B", "table_index": 1, "row": 0, "columns": ["b"], "cells": ["x"]}]);
    let nodes = json!([card("c1", "handbook", 0, 0, &["hb"], json!({"pin": {"table": 0, "row": 1, "cells": ["2"]}}))]);
    let d = doc_with(json!([hb_region(used)]), nodes, json!([]));
    let md = render(&d, &[("hb", two_tables())], &[], false).0;
    assert!(md.contains("표B") && md.contains("본 줄(2줄 중 1줄)"), "{md}");
    assert!(md.contains("| ★ | x |"), "{md}");
}

// ---- 7. 열만 숨기면 열 안내, 줄을 뺐을 때만 줄 안내 ------------------------------------------------------------------------------

#[test]
fn dropped_note_names_rows_only_when_rows_were_dropped() {
    let rep = json!({"ok": true, "items": [], "card": {"id": "k", "title": "편람", "tables": [{"title": "표", "columns": ["a", "b"], "rows": [["1", "x"], ["2", "y"]]}]}});
    let run = |view: Value| render(&doc_with(json!([hb_region(json!([]))]), json!([card("c1", "handbook", 0, 0, &["hb"], view)]), json!([])), &[("hb", rep.clone())], &[], false).0;
    let cols = run(json!({"cols": [{"table": 0, "keep": ["a"], "at": [0]}]}));
    assert!(!cols.contains("표 전체") && cols.contains("숨긴 열 1개는 싣지 않았습니다"), "{cols}");
    let rows = run(json!({"rows": [{"table": 0, "col": "a", "at": 0, "keep": ["2"]}]}));
    assert!(rows.contains("표 전체 2줄은 싣지 않았습니다") && !rows.contains("숨긴 열"), "{rows}");
    let both = run(json!({"rows": [{"table": 0, "col": "a", "at": 0, "keep": ["2"]}], "cols": [{"table": 0, "keep": ["a"], "at": [0]}]}));
    assert!(both.contains("표 전체 2줄은 싣지 않았습니다") && both.contains("숨긴 열 1개는 싣지 않았습니다"), "{both}");
}

#[test]
fn pin_names_stay_the_four_screen_words() {
    assert_eq!([Pin::None, Pin::Here, Pin::Other, Pin::Lost].map(Pin::as_str), ["none", "here", "other", "lost"]);
}

// ---- 3. 부품 카드: 사람이 고른 것 = 고른 줄, 엔진 것 = 추천, 결과가 확정이 아니면 그 줄에 밝힌다 ----------------------------------------

fn parts_board(selection: &str) -> Document {
    let regions = json!([
        {"id": "pk", "type": "selector", "calc_on": true, "tool_id": "lmg", "inputs": {}, "selection": {}, "used": [
            {"table": "후보 형번", "table_index": 0, "row": 0, "columns": ["형번", "시리즈"], "cells": ["SHS 25C", "SHS"]}]},
        {"id": "ls", "type": "selector", "calc_on": true, "tool_id": "lmsel", "inputs": {}, "selection": serde_json::from_str::<Value>(selection).expect("json")}]);
    let nodes = json!([card("c1", "selector", 0, 0, &["ls"], json!({})), card("c2", "parts", 400, 0, &["pk"], json!({}))]);
    doc_with(regions, nodes, json!([{"id": "e1", "fromNode": "c1", "toNode": "c2", "kind": "pick"}]))
}

fn parts_md(d: &Document, validity: Validity, model: &str) -> String {
    let ordered = board::reading_order(d);
    let result = |_: &str| None::<String>;
    let selector = move |id: &str| match id {
        "ls" => Some(SelectorOut { validity, verdict_label: None, report: json!({"ok": true, "items": [], "model": model, "headline": "고름"}) }),
        "pk" => Some(out(json!({"ok": true, "items": [], "headline": "후보"}))),
        _ => None,
    };
    let i = Input { doc: &ordered, result: &result, selector: &selector, tools: &[], title: "보고" };
    String::from_utf8(export::to_markdown(&i).bytes).expect("utf8")
}

#[test]
fn parts_card_marks_the_engine_recommendation_as_recommended_not_chosen() {
    let md = parts_md(&parts_board("{}"), Validity::Complete, "SHS 99X");
    assert!(md.contains("| 추천 | SHS 99X |"), "{md}");
    assert!(!md.contains("| 고른 줄 | SHS 99X"), "엔진 추천을 사람이 고른 것처럼 싣지 않는다\n{md}");
}

#[test]
fn parts_card_puts_the_selector_result_state_on_the_row() {
    for (v, word) in [(Validity::Stale, "묵은 값"), (Validity::Partial, "미완료"), (Validity::Unsupported, "지원 안 함")] {
        let md = parts_md(&parts_board("{}"), v, "SHS 99X");
        assert!(md.contains(&format!("| 추천 ({word} — 확인 필요) | SHS 99X |")), "{md}");
    }
    let own = parts_md(&parts_board(r#"{"model": "SHS 77Y"}"#), Validity::Stale, "SHS 99X");
    assert!(own.contains("| 고른 줄 (묵은 값 — 확인 필요) | SHS 77Y |") && !own.contains("SHS 99X"), "{own}");
    let ok = parts_md(&parts_board(r#"{"model": "SHS 77Y"}"#), Validity::Complete, "SHS 99X");
    assert!(ok.contains("| 고른 줄 | SHS 77Y |"), "{ok}");
}

#[test]
fn parts_card_starred_row_that_is_also_picked_says_so() {
    let md = parts_md(&parts_board(r#"{"model": "SHS 25C"}"#), Validity::Complete, "SHS 99X");
    assert!(md.contains("| ★ 쓴 줄 · 고른 줄 | SHS 25C |"), "{md}");
    let rec = parts_md(&parts_board("{}"), Validity::Stale, "SHS 25C");
    assert!(rec.contains("| ★ 쓴 줄 · 추천 (묵은 값 — 확인 필요) | SHS 25C |"), "{rec}");
}

// ---- 8. 영역 없는 카드는 번호에도 내보내기에도 없다(같은 목록) -----------------------------------------------------------------

#[test]
fn empty_titled_card_is_left_out_of_both_the_numbering_and_the_export() {
    let mut empty = card("c9", "memo", 0, 0, &[], json!({}));
    empty["title"] = json!("빈 카드 제목");
    let mut c1 = card("c1", "calc", 400, 0, &["m1"], json!({}));
    c1["title"] = json!("계산 카드");
    let mut c2 = card("c2", "memo", 0, 400, &["tx"], json!({}));
    c2["title"] = json!("메모 카드");
    let regions = json!([{"id": "m1", "type": "math", "calc_on": true, "source": "F := 3 N"}, {"id": "tx", "type": "text", "body": {"blocks": []}}]);
    let d = doc_with(regions, json!([empty, c1, c2]), json!([]));
    let order = board::card_order(&d);
    let md = render(&d, &[], &[], false).0;
    let heads: Vec<&str> = md.lines().filter(|l| l.starts_with("## ")).collect(); // 카드 제목 줄(문서 제목은 `# `)
    assert!(!md.contains("빈 카드 제목"), "{heads:?}");
    assert!(md.contains("계산 카드"), "{heads:?}");
    assert_eq!(order.first().map(String::as_str), Some("c1"), "{order:?}");
    assert!(!order.contains(&"c9".to_owned()), "{order:?}");
    // 제목 줄 개수 = 번호 붙은 카드 가운데 제목 있는 것(번호와 글의 차례가 같은 목록).
    let titled = ["c1", "c2"].iter().filter(|id| order.contains(&(**id).to_owned())).count();
    assert_eq!(heads.len(), titled, "{heads:?} {order:?}");
}

// ---- LaTeX: ★ 는 머리말의 amssymb 기호로(글꼴에 글리프가 없어도 나온다) ---------------------------------------------------------

#[test]
fn latex_writes_the_star_with_an_amssymb_symbol_not_a_raw_glyph() {
    let report = json!({"ok": true, "items": [], "card": {"id": "k", "title": "편람", "tables": [{"title": "표", "columns": ["a", "b"], "rows": [["1", "x"], ["2", "y"]]}]}});
    let used = json!([{"table": "표", "table_index": 0, "row": 1, "columns": ["a", "b"], "cells": ["2", "y"]}]);
    let nodes = json!([card("c1", "handbook", 0, 0, &["hb"], json!({"cols": [{"table": 0, "keep": ["a"], "at": [0]}]}))]);
    let tex = render(&doc_with(json!([hb_region(used)]), nodes, json!([])), &[("hb", report)], &[], false).2;
    assert!(tex.contains("\\usepackage{amssymb}"), "{tex}");
    assert!(tex.contains("$\\bigstar$"), "{tex}");
    assert!(!tex.contains('★'), "{tex}");
}

// ---- 판이 아닌 문서는 바이트 그대로 ------------------------------------------------------------------------------------------------

/// 기준 커밋(76192214, 이 고침 전)이 같은 문서에서 낸 md·html·tex 바이트(`fixtures/plain_doc_r1.*`) — 판 쪽 고침이 옛 계산서 내보내기를 바꾸지 않는다.
#[test]
fn plain_document_export_bytes_are_unchanged() {
    let report = json!({"ok": true, "items": [], "card": {"id": "k", "title": "편람", "tables": [{"title": "표", "columns": ["a"], "rows": [["1"], ["2"]]}]}});
    let v = json!({"id": "b-1", "meta": {"title": "문서", "format_version": {"major": 1, "minor": 10}, "units_system": "SI"},
        "sections": [{"id": "s", "kind": "flow", "children": [], "regions": [hb_region(json!([{"table": "표", "table_index": 0, "row": 0, "columns": ["a"], "cells": ["1"]}])),
          {"id": "t1", "type": "table", "columns": [{"name": "c"}], "cells": [["1"], ["2"]]}]}]});
    let (md, html, tex) = render(&open(&v), &[("hb", report)], &[], true);
    assert_eq!(md, include_str!("fixtures/plain_doc_r1.md"));
    assert_eq!(html, include_str!("fixtures/plain_doc_r1.html"));
    assert_eq!(tex, include_str!("fixtures/plain_doc_r1.tex"));
}
