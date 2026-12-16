//! R0685 증빙: 셀렉터 영역의 선정 이유(`reason`)·쓴 줄 스냅숏(`used`)이 글·Markdown·Word(docx)·HTML·LaTeX 에 나가는지 —
//! 쓴 값 묶음·갈음 줄·'[확인 필요]'·계산 결과가 없을 때의 스냅숏. 카드 표는 가짜 엔진 응답(JSON)으로 만든다.
use pad_core::{Document, Validity};
use pad_file::export::{self, SelectorOut};
use serde_json::{Value, json};
use std::{error::Error as StdError, io::Read};

type TestResult = Result<(), Box<dyn StdError>>;

const REASON: &str = "내경 9.8 mm 가 축 외경에 맞아 P11 을 골랐다";

fn snap(table: &str, index: usize, row: usize, cells: [&str; 2]) -> Value {
    json!({"table": table, "table_index": index, "row": row, "columns": ["호칭", "내경"], "cells": cells})
}

fn doc() -> Result<Document, Box<dyn StdError>> {
    let sel = |id: &str, tool: &str, extra: Value| {
        let mut r = json!({"id": id, "type": "selector", "calc_on": true, "tool_id": tool, "inputs": {"load": "5 kN"}});
        r.as_object_mut().into_iter().for_each(|o| o.extend(extra.as_object().cloned().unwrap_or_default()));
        r
    };
    let used = json!([
        snap("치수", 0, 1, ["P11", "10.8"]),   // 지금 표 1줄과 같다
        snap("치수", 0, 0, ["P13", "12.8"]),   // 줄 번호는 달라졌지만 칸 값이 같은 줄이 있다(표가 앞에서 늘었다)
        snap("치수", 0, 9, ["P99", "1.1"]),    // 지금 표에 없다
        snap("없는 표", 3, 0, ["X", "1"]),     // 표 자체가 없다
    ]);
    let text = json!({
        "id": "d1",
        "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [{"id": "s1", "name": "구매품", "kind": "flow", "children": [], "regions": [
            sel("card", "matbook", json!({"used": used, "reason": REASON})),
            sel("calc", "ballscrew", json!({"reason": "수명 여유가 가장 커서 BS-1 선정", "used": [snap("치수", 0, 0, ["P10", "9.8"])]})),
            sel("none", "gone", json!({"used": [snap("치수", 0, 2, ["P12", "11.8"])], "reason": "팩 없이 저장된 이유"})),
            sel("bare", "gone", json!({})),
        ]}]
    });
    Ok(pad_file::from_str(&serde_json::to_string(&text)?)?.0)
}

fn card_report() -> Value {
    json!({"ok": true, "items": [], "card": {
        "id": "c1", "title": "O링 P11", "summary": "요약 한 줄",
        "tables": [
            {"title": "치수", "columns": ["호칭", "내경"], "rows": [["P10", "9.8"], ["P11", "10.8"], ["P12", "11.8"], ["P13", "12.8"]], "note": "표 아래 주"},
            {"title": "열처리", "columns": ["온도"], "rows": [["1050"], ["1100"]]}
        ],
        "refs": [{"book": "JIS B 2401", "where": "표 1", "checked": true}]
    }})
}

fn calc_report() -> Value {
    json!({"ok": true, "verdict_label": "적합", "headline": "BS-1 선정", "items": [
        {"key": "life", "name": "정격 수명", "value_text": "12000", "value_state": "finite", "unit": "h", "status": "pass", "status_label": "통과"}
    ]})
}

fn out(report: Value) -> SelectorOut {
    SelectorOut { validity: Validity::Complete, verdict_label: report.get("verdict_label").and_then(Value::as_str).map(str::to_owned), report }
}

fn run(format: &str) -> Result<(String, Vec<export::Skipped>), Box<dyn StdError>> {
    let doc = doc()?;
    let result = |_: &str| None;
    let reports = |id: &str| match id {
        "card" => Some(out(card_report())),
        "calc" => Some(out(calc_report())),
        _ => None,
    };
    let tools = vec![json!({"id": "ballscrew", "title": "볼나사 선정", "maker": "THK", "inputs": []})];
    let input = export::Input { doc: &doc, result: &result, selector: &reports, tools: &tools, title: "증빙" };
    let done = match format {
        "md" => export::to_markdown(&input),
        "html" => export::to_html(&input),
        "tex" => export::to_latex(&input),
        _ => export::to_docx(&input)?,
    };
    let text = if format == "docx" {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(done.bytes))?;
        let mut s = String::new();
        zip.by_name("word/document.xml")?.read_to_string(&mut s)?;
        s
    } else {
        String::from_utf8(done.bytes)?
    };
    // Markdown 은 대괄호를 `\[` 로 막는다 — 글 비교는 막대 없이 한다.
    let text = if format == "md" { text.replace("\\[", "[").replace("\\]", "]") } else { text };
    Ok((text, done.skipped))
}

fn has(text: &str, pieces: &[&str]) {
    for p in pieces {
        assert!(text.contains(p), "{p:?} 가 없다:\n{text}");
    }
}

#[test]
fn evidence_goes_out_in_every_format() -> TestResult {
    for format in ["md", "docx", "html", "tex"] {
        let (t, skipped) = run(format)?;
        has(&t, &[
            "선정 이유: 내경 9.8 mm 가 축 외경에 맞아 P11 을 골랐다", "쓴 값", "P11", "P13", "P99",
            "전체 4줄 가운데 쓴 줄 3줄만 옮겼습니다", "[확인 필요]", "팩의 지금 값과 다릅니다",
            "수명 여유가 가장 커서 BS-1 선정", "계산 결과 없음", "문서에 저장된 쓴 줄만 옮겼습니다", "팩 없이 저장된 이유", "P12",
            // used 가 없는 표는 지금처럼 전부.
            "열처리", "1100", "표 아래 주",
        ]);
        // 계산 결과가 없는 영역은 그대로 skipped 로도 남는다(카드 본문은 못 옮겼다).
        let ids: Vec<&str> = skipped.iter().map(|s| s.region.as_str()).collect();
        assert_eq!(ids, ["none", "bare"], "{format}");
    }
    Ok(())
}

#[test]
fn used_table_is_replaced_by_one_line_and_changed_rows_are_flagged() -> TestResult {
    let (t, _) = run("md")?;
    // 400줄 표 같은 잡음 대신 쓴 줄만: 쓰지 않은 줄(P10·P12)은 카드 영역 어디에도 나오지 않는다(P10 은 계산 도구 영역 스냅숏에만).
    let card_part = t.split("계산 결과 없음").next().unwrap_or(&t);
    let card_part = card_part.split("볼나사 선정").next().unwrap_or(card_part);
    assert!(!card_part.contains("| P12 |") && !card_part.contains("| P10 |"), "{card_part}");
    assert_eq!(t.matches("[확인 필요] 팩의 지금 값과 다릅니다").count(), 2, "지금 표에 없는 줄 하나 + 표가 없는 줄 하나:\n{t}");
    has(&t, &["| P11 | 10.8 |", "| P13 | 12.8 |", "| P99 | 1.1 |", "10번째 줄(P99)", "1번째 줄(X)", "**없는 표**"]);
    // 줄 번호가 달라졌어도 칸 값이 같은 줄이 지금 표에 있으면 확인 필요가 아니다.
    assert!(!t.contains("P13)"), "{t}");
    // 제목과 쓴 값 묶음의 순서: 카드 제목 → 선정 이유 → … → 쓴 값 → 표 갈음 줄.
    let at = |p: &str| t.find(p).unwrap_or(usize::MAX);
    assert!(at("### O링 P11") < at("선정 이유:") && at("선정 이유:") < at("요약 한 줄") && at("요약 한 줄") < at("**쓴 값**") && at("**쓴 값**") < at("전체 4줄"), "{t}");
    Ok(())
}

#[test]
fn calc_tool_reason_follows_the_band_line_and_snapshot_is_listed() -> TestResult {
    let (t, _) = run("md")?;
    let band = t.find("**볼나사 선정 (THK) · 적합**").ok_or("띠 줄 없음")?;
    let reason = t.find("선정 이유: 수명 여유가 가장 커서 BS-1 선정").ok_or("이유 줄 없음")?;
    let headline = t.find("BS-1 선정\n").ok_or("한 줄 요약 없음")?;
    assert!(band < reason && reason < headline, "{t}");
    // 도구 영역에는 지금 결과와 겨룰 카드 표가 없어 '확인 필요' 를 붙이지 않는다.
    assert!(t[reason..].find("P10").is_some());
    Ok(())
}

#[test]
fn result_less_region_keeps_its_snapshot_and_a_bare_one_keeps_the_old_line() -> TestResult {
    let (t, _) = run("md")?;
    has(&t, &["**gone**", "[계산 결과 없음 — 문서에 저장된 쓴 줄만 옮겼습니다]", "선정 이유: 팩 없이 저장된 이유", "| P12 | 11.8 |", "옮기지 못한 영역: selector(gone) — 계산 결과가 없습니다"]);
    assert_eq!(t.matches("옮기지 못한 영역: selector(gone)").count(), 1, "증빙이 없는 영역만 옛 한 줄:\n{t}");
    Ok(())
}

#[test]
fn regions_without_evidence_export_as_before() -> TestResult {
    let text = json!({
        "id": "d1", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}},
        "sections": [{"id": "s1", "kind": "flow", "children": [], "regions": [{"id": "card", "type": "selector", "calc_on": true, "tool_id": "matbook", "inputs": {}}]}]
    });
    let doc = pad_file::from_str(&text.to_string())?.0;
    let result = |_: &str| None;
    let reports = |_: &str| Some(out(card_report()));
    let input = export::Input { doc: &doc, result: &result, selector: &reports, tools: &[], title: "t" };
    let md = String::from_utf8(export::to_markdown(&input).bytes)?;
    assert!(!md.contains("선정 이유") && !md.contains("쓴 값") && !md.contains("가운데 쓴 줄"), "{md}");
    has(&md, &["| P12 | 11.8 |", "| P10 | 9.8 |"]);
    Ok(())
}
