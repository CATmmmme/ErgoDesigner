//! R0685 셀렉터 영역 내보내기: 카드·항목 표가 글·Markdown·Word(docx)·HTML 에 자리표시 대신 내용으로 나가는지, 결과가 없으면 한 줄과 `skipped` 가 남는지.
use pad_core::{Document, Validity};
use pad_file::export::{self, SelectorOut};
use serde_json::{Value, json};
use std::{error::Error as StdError, io::Read};

type TestResult = Result<(), Box<dyn StdError>>;

fn doc() -> Result<Document, Box<dyn StdError>> {
    let sel = |id: &str, tool: &str| json!({"id": id, "type": "selector", "calc_on": true, "tool_id": tool, "inputs": {"load": "5 kN", "speed": "300 rpm"}});
    let text = json!({
        "id": "d1",
        "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [{"id": "s1", "name": "재료", "kind": "flow", "children": [], "regions": [sel("card", "matbook"), sel("calc", "ballscrew"), sel("none", "gone")]}]
    });
    Ok(pad_file::from_str(&serde_json::to_string(&text)?)?.0)
}

fn card_report(rows: Vec<Value>) -> Value {
    json!({"ok": true, "items": [
        {"key": "attrs", "value_text": "분류 공차·거칠기"},
        {"key": "sel", "note": "찾기 조건 일부가 맞지 않습니다"}
    ], "cautions": ["표는 참고용"], "notes": ["카드 요약 메모"], "card": {
        "id": "c1", "title": "SUS304 판재", "group": "공차·거칠기", "summary": "스테인리스 판재 한 줄",
        "body": ["본문 첫 단락", "본문 둘째 단락"],
        "pros": ["내식성"], "cons": ["가격"], "uses": ["식품 설비"],
        "facts": [{"name": "밀도", "value": "7.93 g/cm³", "ref": 1}, {"name": "탄성계수", "value": 193}],
        "tables": [
            {"title": "SUS304 판재", "columns": ["두께", "허용차 | 상한"], "rows": rows, "from_user": true, "ref": 1, "note": "표 아래 주"},
            {"title": "열처리", "columns": ["온도"], "rows": [["1050"]]}
        ],
        "conflicts": [{"where": "밀도", "user": "7.9", "source": "8.0", "note": "반올림 차"}],
        "refs": [{"book": "재료 편람", "where": "p.12", "checked": true}, {"book": "사내 표", "url": "x.example", "checked": false}],
        "figure_svg": "<svg/>"
    }})
}

fn calc_report() -> Value {
    json!({"ok": true, "verdict_label": "적합", "headline": "BS-1 선정", "big_number": {"label": "수명", "text": "12000 h", "limit_text": "≥ 8000 h", "ratio": 0.667},
        "items": [
            {"key": "life", "name": "정격 수명", "value_text": "12000", "value_state": "finite", "unit": "h", "allowed_text": "8000", "comparison": "ge", "status": "pass", "status_label": "통과",
             "source_refs": [{"formula_id": "A15-43 식(35)", "page_printed": "57", "page_pdf": 61}, {"formula_id": "A15-43 식(35)", "page_printed": "57", "page_pdf": 61}]},
            {"key": "x", "name": "미정 항목", "value_state": "unavailable", "unit": "mm", "status": "pending"}
        ], "pending": ["축 길이 입력 필요"], "cautions": ["선정 범위 밖 속도"], "notes": ["해석 메모"]})
}

fn out(report: Value, validity: Validity) -> SelectorOut {
    SelectorOut { validity, verdict_label: report.get("verdict_label").and_then(Value::as_str).map(str::to_owned), report }
}

fn tools() -> Vec<Value> {
    vec![json!({"id": "ballscrew", "title": "볼나사 선정", "maker": "THK", "inputs": [{"key": "load", "label": "축 하중"}]})]
}

fn run(rows: Vec<Value>, validity: Validity, format: &str) -> Result<(String, Vec<export::Skipped>), Box<dyn StdError>> {
    let doc = doc()?;
    let result = |id: &str| (id == "calc").then(|| "BS-1 선정".to_string());
    let reports = |id: &str| match id {
        "card" => Some(out(card_report(rows.clone()), validity)),
        "calc" => Some(out(calc_report(), Validity::Complete)),
        _ => None,
    };
    let tools = tools();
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
    Ok((text, done.skipped))
}

fn has(text: &str, pieces: &[&str]) {
    for p in pieces {
        assert!(text.contains(p), "{p:?} 가 없다:\n{text}");
    }
}

#[test]
fn card_goes_out_as_text_and_tables_in_every_format() -> TestResult {
    let rows = vec![json!(["1.5", "±0.1"]), json!(["2", 0.2])];
    for format in ["md", "docx", "html", "tex"] {
        let (t, skipped) = run(rows.clone(), Validity::Complete, format)?;
        assert!(!t.contains("옮기지 못한 영역: selector]") && !t.contains("옮기지 못한 영역: selector\\]"), "{format}:\n{t}");
        // `none` 영역(결과 없음)만 skipped 로 남는다.
        assert_eq!(skipped, vec![export::Skipped { region: "none".into(), kind: "selector".into() }], "{format}");
        has(&t, &["SUS304 판재", "스테인리스 판재 한 줄", "본문 둘째 단락", "내식성", "식품 설비", "7.93 g/cm³", "193", "1.5", "0.2", "열처리", "1050", "표 아래 주", "재료 편람", "p.12", "x.example", "반올림 차", "표는 참고용", "분류 공차·거칠기", "찾기 조건 일부가 맞지 않습니다", "그림은 옮기지 못했습니다"]);
        assert!(!t.contains("카드 요약 메모"), "카드 응답의 notes 는 요약이라 뺀다:\n{t}");
    }
    Ok(())
}

#[test]
fn card_marks_unchecked_user_tables_and_dedupes_the_same_title() -> TestResult {
    let (t, _) = run(vec![json!(["1", "2"])], Validity::Complete, "md")?;
    // 표 제목 = 카드 제목이면 제목 줄은 한 번(머리글)뿐, 표 위에는 표지만 남는다.
    assert_eq!(t.matches("SUS304 판재").count(), 1, "{t}");
    has(&t, &["**사용자 편람 표 · 확인 전**", "밀도: 7.93 g/cm³ (확인 전)", "사내 표 · x.example (확인 전)", "편람: 7.9 · 출처: 8.0 (반올림 차)", "## 재료", "### SUS304 판재"]);
    // 분류 이름이 분류 줄에 이미 있으면 따로 한 줄을 더 내지 않는다.
    assert_eq!(t.matches("공차·거칠기").count(), 1, "{t}");
    Ok(())
}

#[test]
fn unsettled_validity_is_said_in_words() -> TestResult {
    let (t, _) = run(vec![], Validity::Stale, "md")?;
    has(&t, &["묵은 값", "이 카드는 결과가 확정되지 않았습니다", "카탈로그가 바뀌어 결과가 달라질 수 있음"]);
    let (t, _) = run(vec![], Validity::Complete, "md")?;
    assert!(!t.contains("확정되지 않았습니다"));
    Ok(())
}

#[test]
fn markdown_cell_pipes_and_newlines_are_escaped_and_big_tables_keep_every_row() -> TestResult {
    let rows: Vec<Value> = (0..400).map(|r| Value::Array((0..70).map(|c| json!(if (r, c) == (7, 1) { "a|b\nc".to_string() } else { format!("r{r}c{c}") })).collect())).collect();
    let doc = doc()?;
    let mut report = card_report(vec![]);
    report["card"]["tables"] = json!([{"title": "큰 표", "columns": (0..70).map(|c| format!("열{c}")).collect::<Vec<_>>(), "rows": rows}]);
    let reports = |id: &str| (id == "card").then(|| out(report.clone(), Validity::Complete));
    let result = |_: &str| None;
    let input = export::Input { doc: &doc, result: &result, selector: &reports, tools: &[], title: "t" };
    let md = String::from_utf8(export::to_markdown(&input).bytes)?;
    let table_lines = md.lines().filter(|l| l.starts_with("| ")).count();
    assert_eq!(table_lines, 2 + 400, "머리·구분선·400줄");
    has(&md, &["a\\|b c", "r399c69", "열69"]);
    let docx = export::to_docx(&input)?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(docx.bytes))?;
    let mut xml = String::new();
    zip.by_name("word/document.xml")?.read_to_string(&mut xml)?;
    assert_eq!(xml.matches("<w:tr>").count(), 401);
    assert_eq!(xml.matches("<w:gridCol").count(), 70);
    Ok(())
}

#[test]
fn calc_tool_goes_out_with_inputs_conclusion_items_sources_and_notes() -> TestResult {
    let (t, _) = run(vec![], Validity::Complete, "md")?;
    has(&t, &[
        "**볼나사 선정 (THK) · 적합**", "BS-1 선정", "축 하중 (load): 5 kN", "speed: 300 rpm", "수명: 12000 h (허용 ≥ 8000 h) · 사용률 0.67", "항목 판정: 통과 1 · 대기 1",
        "| 항목 | 값 | 허용 | 상태 | 출처 |", "| 정격 수명 | 12000 h | ≥8000 h | 통과 | A15-43 식(35) · p.57(PDF 61) |", "| 미정 항목 | — |", "축 길이 입력 필요", "선정 범위 밖 속도", "해석 메모",
    ]);
    // 같은 출처 칩은 한 번만.
    assert_eq!(t.matches("A15-43").count(), 1, "{t}");
    Ok(())
}

#[test]
fn missing_result_leaves_one_visible_line_with_the_tool_id() -> TestResult {
    let (t, skipped) = run(vec![], Validity::Complete, "md")?;
    has(&t, &["옮기지 못한 영역: selector(gone) — 계산 결과가 없습니다"]);
    assert_eq!(skipped.len(), 1);
    Ok(())
}

#[test]
fn card_table_symbols_line_goes_out_under_the_table_in_every_format() -> TestResult {
    // R0737 1a: 표 아래 '기호' 줄 — 화면 symbolsLine·선정기 symbols_line 과 같은 글. symbols 없는 표는 예전과 같다.
    let doc = doc()?;
    let mut report = card_report(vec![json!(["1", "2"])]);
    report["card"]["tables"][0]["symbols"] = json!([
        {"col": "d", "sym": "d", "name": "안지름", "unit": "mm", "ref": 1, "ai": true},
        {"col": "T", "sym": "T", "name": "조립 폭", "unit": "mm", "ref": 1},
        "깨진 항목"
    ]);
    report["card"]["tables"][1]["symbols"] = json!([{"col": "*", "sym": "", "name": ""}]);
    let reports = |id: &str| (id == "card").then(|| out(report.clone(), Validity::Complete));
    let result = |_: &str| None;
    let input = export::Input { doc: &doc, result: &result, selector: &reports, tools: &[], title: "t" };
    let md = String::from_utf8(export::to_markdown(&input).bytes)?;
    has(&md, &["기호 d 안지름 (mm) \\[AI 제안\\] · T 조립 폭 (mm)", "기호 기호 없음 — 열 이름 그대로 읽는다"]);
    // 표 바로 아래: 표 마지막 줄 뒤, 표 아래 주(note) 앞
    let (grid, sym, note) = (md.find("| 1 | 2 |").ok_or("grid")?, md.find("기호 d 안지름").ok_or("sym")?, md.find("표 아래 주").ok_or("note")?);
    assert!(grid < sym && sym < note, "{md}");
    for format in ["html", "tex"] {
        let text = match format {
            "html" => String::from_utf8(export::to_html(&input).bytes)?,
            _ => String::from_utf8(export::to_latex(&input).bytes)?,
        };
        assert!(text.contains("안지름") && text.contains("AI 제안"), "{format}:\n{text}");
    }
    let docx = export::to_docx(&input)?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(docx.bytes))?;
    let mut xml = String::new();
    zip.by_name("word/document.xml")?.read_to_string(&mut xml)?;
    assert!(xml.contains("안지름") && xml.contains("조립 폭"), "{xml}");
    // symbols 가 없는 카드는 줄이 없다
    let (plain, _) = run(vec![json!(["1", "2"])], Validity::Complete, "md")?;
    assert!(!plain.contains("기호 "), "{plain}");
    Ok(())
}

#[test]
fn card_dims_figure_goes_out_as_svg_in_html_and_a_line_elsewhere() -> TestResult {
    // R0737 1a: figure_dims_svg(2D 치수 그림)는 설계 증빙이라 내보내기에 실린다. 없으면(옛 카드) 그림 항목이 없다.
    let doc = doc()?;
    let mut report = card_report(vec![json!(["1", "2"])]);
    report["card"]["figure_dims_svg"] = json!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 4 4\"><text class=\"hb-dim\" fill=\"#123456\">D 40</text></svg>");
    let reports = |id: &str| (id == "card").then(|| out(report.clone(), Validity::Complete));
    let result = |_: &str| None;
    let input = export::Input { doc: &doc, result: &result, selector: &reports, tools: &[], title: "t" };
    let html = String::from_utf8(export::to_html(&input).bytes)?;
    assert!(html.contains("data:image/svg+xml") && html.contains("SUS304 판재 치수"), "{html}");
    let md = String::from_utf8(export::to_markdown(&input).bytes)?;
    assert!(md.contains("SUS304 판재 치수"), "{md}");
    let (plain, _) = run(vec![json!(["1", "2"])], Validity::Complete, "html")?;
    assert!(!plain.contains("판재 치수"), "{plain}");
    Ok(())
}

#[test]
fn regression_card_figures_come_before_summary_and_tables_in_the_export() -> TestResult {
    // 화면 `drawCard` 와 같은 차례: 제목 → 그림(3D·치수) → 요약·설명 → 표. 도식이 표(긴 목록)보다 위.
    let doc = doc()?;
    let mut report = card_report(vec![json!(["1", "2"])]);
    report["card"]["figure_svg"] = json!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 4 4\"><rect width=\"4\" height=\"4\"/></svg>");
    report["card"]["figure_dims_svg"] = json!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 4 4\"><text class=\"hb-dim\" fill=\"#123456\">D 40</text></svg>");
    let reports = |id: &str| (id == "card").then(|| out(report.clone(), Validity::Complete));
    let result = |_: &str| None;
    let input = export::Input { doc: &doc, result: &result, selector: &reports, tools: &[], title: "t" };
    let md = String::from_utf8(export::to_markdown(&input).bytes)?;
    let at = |needle: &str| md.find(needle).ok_or_else(|| format!("{needle} 없음: {md}"));
    let (fig, dims, summary, table) = (at("그림은 옮기지 못했습니다")?, at("그림: SUS304 판재 치수")?, at("스테인리스 판재 한 줄")?, at("| 두께")?);
    assert!(fig < dims && dims < summary && summary < table, "그림 {fig} → 치수 {dims} → 요약 {summary} → 표 {table}: {md}");
    Ok(())
}

#[test]
fn card_table_judgement_and_calc_go_out_in_the_table_and_notes() -> TestResult {
    // R0737 1b: 줄 판정 열·calc 열·줄별 근거·계산 요약 — 화면 selectorview.js judgeText·drawCalc 와 같은 글. 계산 키가 없는 표는 예전과 같다.
    let doc = doc()?;
    let mut report = card_report(vec![json!(["a1", "30000"]), json!(["a2", "5000"]), json!(["a3", "9"])]);
    report["card"]["tables"][0]["marks"] = json!(["판정 못 함", "충족", "미달"]);
    report["card"]["tables"][0]["mark_parts"] = json!([{"speed": "판정 못 함"}, {"life": "충족", "speed": "충족"}, {"static": "미달"}]);
    report["card"]["tables"][0]["mark_notes"] = json!(["P 2,500 N", "수명 여유", "정적 fs 0.5 < 하한 1"]);
    report["card"]["tables"][0]["calc"] = json!({"columns": ["P (N)", "필요 Cr (N)"], "rows": [[2500.0, null], [2500.0, 1234.5678], [2500.0, 7]]});
    report["items"].as_array_mut().ok_or("items")?.extend([
        json!({"key": "bk_Fr", "name": "반경 하중 Fr", "value_text": "2,500", "unit": "N"}),
        json!({"key": "bk_basis", "name": "근거", "value_text": "P = X·Fr + Y·Fa", "note": "[AI 제안] 표시는 사용자 확인 전"}),
    ]);
    let reports = |id: &str| (id == "card").then(|| out(report.clone(), Validity::Complete));
    let result = |_: &str| None;
    let input = export::Input { doc: &doc, result: &result, selector: &reports, tools: &[], title: "t" };
    let md = String::from_utf8(export::to_markdown(&input).bytes)?;
    has(&md, &["판정 |", "P (N)", "✓ 충족", "✗ 미달", "– 판정 못 함", "1234.568", "| – |", "반경 하중 Fr 2,500 N", "계산 근거: P = X·Fr + Y·Fa", "a2: 수명 ✓ 충족 · 속도 ✓ 충족 — 수명 여유", "a3: 정적 ✗ 미달 — 정적 fs 0.5 \\< 하한 1"]);
    // 계산 키가 없는 표는 판정 열이 없다
    let (plain, _) = run(vec![json!(["1", "2"])], Validity::Complete, "md")?;
    assert!(!plain.contains("판정 |") && !plain.contains("계산 근거"), "{plain}");
    Ok(())
}

/// 팩 결과 설명 보이기(R0749): `hide_explain` 한 보고서는 [AI 제안]·가정·출처·근거·사유 글만 빼고 값·판정·주의는 그대로 내보낸다. 안 숨기면 옛 내보내기와 같다.
fn hidden_run(format: &str, hide: bool) -> Result<String, Box<dyn StdError>> {
    let doc = doc()?;
    let mut card = card_report(vec![json!(["a1", "30000"]), json!(["a2", "5000"])]);
    card["card"]["tables"][0]["symbols"] = json!([{"col": "d", "sym": "d", "name": "안지름", "unit": "mm", "ref": 1, "ai": true}]);
    card["card"]["tables"][0]["marks"] = json!(["판정 못 함", "충족"]);
    card["card"]["tables"][0]["mark_parts"] = json!([{"speed": "판정 못 함"}, {"life": "충족"}]);
    card["card"]["tables"][0]["mark_notes"] = json!(["P 2,500 N", "수명 여유"]);
    card["items"].as_array_mut().ok_or("items")?.extend([
        json!({"key": "bk_Fr", "name": "반경 하중 Fr", "value_text": "2,500", "unit": "N"}),
        json!({"key": "bk_basis", "name": "근거", "value_text": "P = X·Fr + Y·Fa", "note": "[AI 제안] 표시는 사용자 확인 전"}),
    ]);
    let mut calc = calc_report();
    calc["notes"] = json!(["해석 메모", "위험 속도 판정 안 함: Nc 결과 또는 최고 회전수가 없다."]); // 사유 글 하나 + 선정기 실제 경고 문장 하나
    if hide {
        export::hide_explain(&mut card);
        export::hide_explain(&mut calc);
    }
    let result = |id: &str| (id == "calc").then(|| "BS-1 선정".to_string());
    let reports = |id: &str| match id {
        "card" => Some(out(card.clone(), Validity::Complete)),
        "calc" => Some(out(calc.clone(), Validity::Complete)),
        _ => None,
    };
    let tools = tools();
    let input = export::Input { doc: &doc, result: &result, selector: &reports, tools: &tools, title: "증빙" };
    let done = match format {
        "md" => export::to_markdown(&input),
        "html" => export::to_html(&input),
        _ => export::to_latex(&input),
    };
    Ok(String::from_utf8(done.bytes)?)
}

#[test]
fn hidden_explanation_drops_only_the_four_kinds_in_every_text_format() -> TestResult {
    for format in ["md", "html", "tex"] {
        let (on, off) = (hidden_run(format, false)?, hidden_run(format, true)?);
        let clean = |t: &str| t.replace(['\\', '&'], "");
        let (on, off) = (clean(&on), clean(&off));
        // 숨김에서 빠지는 것: 항목 표 출처(식 번호 글)·보고 notes·[AI 제안] 표지·줄별 근거·계산 근거·카드 근거 목록
        for gone in ["A15-43", "해석 메모", "AI 제안", "P = X·Fr + Y·Fa", "재료 편람"] {
            assert!(on.contains(gone), "{format}: 보임에는 있어야 한다 {gone}\n{on}");
            assert!(!off.contains(gone), "{format}: 숨김에서는 빠져야 한다 {gone}\n{off}");
        }
        // 남는 것: 값·단위·판정(판정 못 함 포함)·주의·대기·확인 전·기호·표
        for kept in ["정격 수명", "12000", "통과", "미정 항목", "선정 범위 밖 속도", "축 길이 입력 필요", "판정 못 함", "충족", "안지름", "반경 하중 Fr", "2,500", "a1", "30000", "표는 참고용"] {
            assert!(off.contains(kept), "{format}: 남아야 한다 {kept}\n{off}");
        }
        // 결함 찾기 1회차: 줄별 근거(mark_notes, 판정 못 함 사유)·notes 의 경고 글·확인 전 근거 건수는 숨겨도 남는다
        for kept in ["수명 여유", "P 2,500 N", "위험 속도 판정 안 함: Nc 결과 또는 최고 회전수가 없다.", "근거 1건"] {
            assert!(off.contains(kept), "{format}: 숨김에서도 남아야 한다 {kept}\n{off}");
        }
        assert!(!on.contains("근거 1건"), "{format}: 보임은 근거 목록이 있어 건수 줄이 없다");
    }
    Ok(())
}

#[test]
fn not_hiding_gives_the_old_bytes() -> TestResult {
    // 표지(`explain_hidden`)가 없으면 새 코드가 옛 길과 같다 — 같은 보고서를 두 번 내보내도 바이트가 같고, 표지가 든 것만 다르다.
    for format in ["md", "html", "tex"] {
        assert_eq!(hidden_run(format, false)?, hidden_run(format, false)?);
        assert_ne!(hidden_run(format, false)?, hidden_run(format, true)?);
    }
    Ok(())
}
