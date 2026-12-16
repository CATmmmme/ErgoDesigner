//! R0716 ②-B2: 작업대(`workbench`)를 쓴 셀렉터 영역의 증빙이 다섯 형식(docx·tex·md·html·odpadz)에 인쇄와 같은 순서로 나간다 —
//! 조건 표 → 검토 표('안 봄' 포함) → 후보 수 줄(`snapshot`) → 고른 형번 → 선정 이유 → … → 항목 표 → 비교표(`used`). 작업대를 안 쓴 영역은 출력이 그대로다.
//! 엔진을 부르지 않는다: 영역 저장 상태·도구 목록·계산 보고를 건네 주는 것만으로 나가는지 본다. 자료는 지어낸 것.
use pad_core::{Document, Validity};
use pad_file::export::{self, SelectorOut};
use serde_json::{Value, json};
use std::{error::Error as StdError, io::Read};

mod tmp_dir;

type TestResult = Result<(), Box<dyn StdError>>;

fn doc(region: Value) -> Result<Document, Box<dyn StdError>> {
    let text = json!({
        "id": "d1",
        "meta": {"title": "t", "format_version": {"major": 1, "minor": 8}, "units_system": "SI"},
        "sections": [{"id": "s1", "name": "안내", "kind": "flow", "children": [], "regions": [region]}]
    });
    Ok(pad_file::from_str(&serde_json::to_string(&text)?)?.0)
}

fn used_row() -> Value {
    json!({"table": "비교", "table_index": 0, "row": 0, "columns": ["형번", "C kN"], "cells": ["SHS 25C", "31.7"]})
}

fn region(workbench: Option<Value>) -> Value {
    let mut r = json!({"id": "g", "type": "selector", "calc_on": true, "tool_id": "lmg", "inputs": {"mass_kg": "500 kg"},
        "selection": {"model": "SHS 25C"}, "reason": "레일 폭 제한 안에서 가장 가벼운 것", "used": [used_row()]});
    if let Some(w) = workbench {
        r["workbench"] = w;
    }
    r
}

fn state() -> Value {
    json!({"facets": [{"key": "series", "op": "in", "values": ["SHS", "HSR"]}, {"key": "W1", "op": "le", "text": "34 mm", "unit": "mm"}],
        "groups": ["load", "life"], "checks": ["fs"],
        "snapshot": {"total": 199, "left": 12, "pass": 7, "skipped": ["life"], "at": "2026-12-01 10:30"}})
}

fn tools() -> Vec<Value> {
    vec![json!({"id": "lmg", "title": "LM 가이드", "maker": "THK",
        "inputs": [
            {"key": "mass_kg", "label": "질량", "kind": "number", "unit": "kg", "value": 500.0},
            {"key": "stroke_mm", "label": "행정", "kind": "number", "unit": "mm", "value": 1500.0},
            {"key": "mount_type", "label": "설치", "kind": "segmented", "unit": null, "value": "4_block", "options": [{"value": "4_block", "label": "블록 4개"}]}],
        "workbench": {"kind": "pick", "family": "직선 안내",
            "facets": [{"key": "series", "label": "시리즈", "type": "enum"}, {"key": "W1", "label": "레일 폭 W1", "type": "range", "unit": "mm"}],
            "groups": [{"id": "load", "label": "설치·하중", "level": "basic", "keys": ["mount_type", "mass_kg"], "enables": ["fs"]},
                       {"id": "life", "label": "수명", "level": "more", "keys": ["stroke_mm"], "needs": ["load"], "enables": ["life"]}],
            "checks": [{"id": "fs", "label": "정적 안전율 fS"}, {"id": "life", "label": "정격수명 Lh"}]}})]
}

fn report() -> Value {
    json!({"ok": true, "verdict_label": "적합", "headline": "SHS 25C 선정",
        "items": [{"key": "fs_static", "name": "정적 안전율", "value_text": "6.1", "value_state": "finite", "allowed_text": "2.0", "comparison": "ge", "status": "pass", "status_label": "통과",
                   "source_refs": [{"formula_id": "A15-43 식(35)", "page_printed": "57", "page_pdf": 61}]}],
        "workbench": {"checks": {"fs": {"status": "pass", "text": "6.1 ≥ 2.0"}, "life": {"status": "skipped"}}, "outside": ["facet:W1"], "skipped": ["life"]}})
}

fn run(region: Value, format: &str, with_report: bool) -> Result<String, Box<dyn StdError>> {
    let doc = doc(region)?;
    let result = |_: &str| None;
    let rep = |_: &str| with_report.then(|| SelectorOut { validity: Validity::Complete, verdict_label: Some("적합".into()), report: report() });
    let tools = tools();
    let input = export::Input { doc: &doc, result: &result, selector: &rep, tools: &tools, title: "증빙" };
    let done = match format {
        "md" => export::to_markdown(&input),
        "html" => export::to_html(&input),
        "tex" => export::to_latex(&input),
        _ => export::to_docx(&input)?,
    };
    if format == "docx" {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(done.bytes))?;
        let mut s = String::new();
        zip.by_name("word/document.xml")?.read_to_string(&mut s)?;
        return Ok(s);
    }
    Ok(String::from_utf8(done.bytes)?)
}

/// 조각들이 이 순서로(앞 조각 뒤에서 다음 조각이) 나온다.
fn in_order(text: &str, pieces: &[&str]) {
    let mut at = 0;
    for p in pieces {
        match text[at..].find(p) {
            Some(i) => at += i + p.len(),
            None => panic!("'{p}' 가 순서대로 없다(앞 조각 뒤 {at}부터):\n{text}"),
        }
    }
}

const ORDER: [&str; 15] = [
    "조건", "레일 폭 W1", "≤ 34 mm", "블록 4개", "기본값", "직접 넣음", "검토", "안 봄", "후보 199개 가운데 조건에 맞는 12개, 충족 7개",
    "고른 형번: SHS 25C", "선정 이유", "항목", "쓴 값", "SHS 25C", "31.7",
];

#[test]
fn md_follows_the_print_order_with_conditions_reviews_snapshot_pick_reason_items_and_used() -> TestResult {
    let md = run(region(Some(state())), "md", true)?;
    in_order(&md, &ORDER);
    // 조건 표: 글자 속성은 값을 ·로 잇고, 직접 넣은 입력과 도구 기본값(켠 묶음만)을 구분해 적는다. 안 켠 묶음의 입력은 나오지 않는다.
    for p in ["| 시리즈 | SHS·HSR | 조건 |", "| 레일 폭 W1 | ≤ 34 mm | 조건 |", "| 질량 | 500 kg | 직접 넣음 |", "| 설치 | 블록 4개 | 기본값 |", "| 행정 | 1500 mm | 기본값 |"] {
        assert!(md.contains(p), "{p}:\n{md}");
    }
    // 검토 표: 켠 검토의 결과·값, 안 켠 검토는 '안 봄' 과 까닭 한 줄.
    assert!(md.contains("| 정적 안전율 fS | 충족 | 6.1 ≥ 2.0 |"), "{md}");
    assert!(md.contains("| 정격수명 Lh | 안 봄 | 조건 없음 |"), "{md}");
    // 닫을 때의 시각, 조건 밖 표시.
    assert!(md.contains("충족 7개 (2026-12-01 10:30)"), "{md}");
    assert!(md.contains("고른 형번: SHS 25C — 지금 조건 밖(레일 폭 W1)"), "{md}");
    // 증빙 앞에 띠(도구 이름·판정)가 먼저, 비교표는 항목 표 뒤.
    in_order(&md, &["LM 가이드 (THK)", "조건"]);
    Ok(())
}

#[test]
fn every_text_format_carries_the_same_lines() -> TestResult {
    for format in ["html", "tex", "docx"] {
        let text = run(region(Some(state())), format, true)?;
        for p in ["레일 폭 W1", "직접 넣음", "안 봄", "조건 없음", "후보 199개 가운데 조건에 맞는 12개, 충족 7개", "고른 형번: SHS 25C", "선정 이유: 레일 폭 제한 안에서 가장 가벼운 것"] {
            let text = if format == "tex" { text.replace("\\_", "_") } else { text.clone() };
            assert!(text.contains(p), "{format}: {p}\n{text}");
        }
    }
    Ok(())
}

#[test]
fn no_snapshot_no_pick_means_those_lines_are_left_out_not_invented() -> TestResult {
    let mut r = region(Some(json!({"facets": [], "groups": [], "checks": []})));
    r.as_object_mut().map(|o| o.remove("selection"));
    let md = run(r, "md", true)?;
    assert!(md.contains("조건 없음"), "{md}");
    assert!(md.contains("| 정적 안전율 fS | 안 봄 | 조건 없음 |") && md.contains("| 정격수명 Lh | 안 봄 | 조건 없음 |"), "{md}");
    assert!(!md.contains("후보 ") && !md.contains("고른 형번"), "{md}");
    Ok(())
}

#[test]
fn a_judged_check_without_the_calc_cell_reads_the_item_keys_and_a_missing_one_is_pending() -> TestResult {
    let mut st = state();
    st["checks"] = json!(["fs", "life"]);
    let md = run(region(Some(st)), "md", true)?;
    // report.workbench.checks.life 는 skipped 이고 `life_` 로 시작하는 항목도 없으므로 대기.
    assert!(md.contains("| 정격수명 Lh | 대기 |  |"), "{md}");
    Ok(())
}

#[test]
fn without_a_result_the_saved_state_still_goes_out() -> TestResult {
    let md = run(region(Some(state())), "md", false)?;
    in_order(&md, &["계산 결과 없음", "조건", "검토", "후보 199개 가운데 조건에 맞는 12개", "선정 이유", "쓴 값"]);
    Ok(())
}

/// 작업대를 안 쓴 영역의 출력 바이트 잠금: `fixtures/export_workbench/*` 는 이 기능을 넣기 전 커밋(0b2e031)의 코드가 같은 입력으로 낸 것이다.
#[test]
fn a_region_without_workbench_keeps_the_old_output_byte_for_byte() -> TestResult {
    let golden = |name: &str| std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/export_workbench").join(name));
    for format in ["md", "html", "tex"] {
        assert_eq!(run(region(None), format, true)?, golden(&format!("with-result.{format}"))?, "{format}: 결과가 있는 영역");
        assert_eq!(run(region(None), format, false)?, golden(&format!("no-result.{format}"))?, "{format}: 결과가 없는 영역");
    }
    // docx 도 증빙 낱말이 하나도 없다.
    let docx = run(region(None), "docx", true)?;
    for p in ["안 봄", "후보 199", "고른 형번", "직접 넣음"] {
        assert!(!docx.contains(p), "docx: {p}");
    }
    Ok(())
}

#[test]
fn workbench_state_survives_the_odpadz_bundle() -> TestResult {
    // 묶음은 저장된 문서 파일 바이트를 그대로 담는다 — 작업대 상태(`workbench`)와 snapshot 이 되읽힌다.
    let dir = tmp_dir::temp_dir("pad-export-wb", "odpadz")?;
    let path = dir.join("a.odpad");
    pad_file::write(&path, &doc(region(Some(state())))?)?;
    let zip_bytes = export::to_odpadz(&path)?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes))?;
    let mut text = String::new();
    zip.by_name("a.odpad")?.read_to_string(&mut text)?;
    let (back, _) = pad_file::from_str(&text)?;
    let again = run_doc(&back)?;
    assert!(again.contains("후보 199개 가운데 조건에 맞는 12개, 충족 7개"), "{again}");
    Ok(())
}

fn run_doc(doc: &Document) -> Result<String, Box<dyn StdError>> {
    let result = |_: &str| None;
    let rep = |_: &str| Some(SelectorOut { validity: Validity::Complete, verdict_label: Some("적합".into()), report: report() });
    let tools = tools();
    Ok(String::from_utf8(export::to_markdown(&export::Input { doc, result: &result, selector: &rep, tools: &tools, title: "증빙" }).bytes)?)
}
