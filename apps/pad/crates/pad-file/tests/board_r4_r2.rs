//! 보드 4단계 결함 찾기 2회차(PDF 새 그리기가 옛 PDF 보다 근거를 덜 옮김)를 시험으로 옮긴 것 — 기준: 내보내기(md·docx·html·PDF)가 화면의 증빙 + 그림을 낸다.
//! 판 문서만 더 옮기고 판이 아닌 문서는 출력이 그대로여야 한다(두 쪽을 같이 본다). 자료는 지어낸 것.
use pad_core::{Document, Validity};
use pad_file::board;
use pad_file::export::{self, Input, SelectorOut};
use serde_json::{Value, json};

fn card(id: &str, kind: &str, regions: &[&str], view: Value) -> Value {
    json!({"id": id, "type": "card", "kind": kind, "x": 0, "y": 0, "width": 300, "height": 200, "regions": regions, "view": view})
}

fn open(v: &Value) -> Document {
    pad_file::from_str(&v.to_string()).expect("열린다").0
}

fn board_doc(region: Value, view: Value) -> Document {
    open(&json!({"id": "b-1", "meta": {"title": "판", "format_version": {"major": 1, "minor": 10}, "units_system": "SI"},
        "sections": [{"id": "board", "kind": "flow", "children": [], "regions": [region]}],
        "board": {"v": 1, "nodes": [card("c1", "handbook", &["hb"], view)], "edges": []}}))
}

fn plain_of(d: &Document) -> Document {
    let mut p = d.clone();
    p.board = String::new();
    p
}

fn region(extra: Value) -> Value {
    let mut r = json!({"id": "hb", "type": "selector", "calc_on": true, "tool_id": "bk", "inputs": {"card": "\"x\"", "bk_Fr_N": "1000 N"}});
    for (k, v) in extra.as_object().expect("객체") {
        r[k] = v.clone();
    }
    r
}

fn tools() -> Vec<Value> {
    vec![json!({"id": "bk", "title": "구매품북", "maker": "",
        "inputs": [{"key": "card", "label": "카드"}, {"key": "bk_Fr_N", "label": "레이디얼 하중"}],
        "workbench": {"kind": "pick", "facets": [], "groups": [], "checks": [{"id": "fs", "label": "정적 안전율"}, {"id": "life", "label": "수명"}]}})]
}

/// (md, html, docx 글) — docx 는 압축이라 md·html 로 본다.
fn render(d: &Document, sel: Option<SelectorOut>) -> (String, String) {
    let ordered = if d.board.is_empty() { d.clone() } else { board::reading_order(d) };
    let headline = sel.as_ref().map(|_| "맞는 구매품 카드 56개".to_owned()); // 화면 결과 글(`Shown::result` 의 text)
    let result = |_: &str| headline.clone();
    let selector = |_: &str| sel.clone();
    let tools = tools();
    let i = Input { doc: &ordered, result: &result, selector: &selector, tools: &tools, title: "보고" };
    (String::from_utf8(export::to_markdown(&i).bytes).expect("utf8"), String::from_utf8(export::to_html(&i).bytes).expect("utf8"))
}

fn out(report: Value, label: Option<&str>) -> SelectorOut {
    SelectorOut { validity: Validity::Complete, verdict_label: label.map(str::to_owned), report }
}

const FIG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect x="1" y="1" width="8" height="8"/></svg>"#;

fn card_report() -> Value {
    json!({"ok": true, "items": [], "headline": "맞는 구매품 카드 56개", "card": {"id": "k", "title": "깊은 홈 볼 베어링", "figure_svg": FIG, "figure_dims_svg": FIG, "summary": "요약 글",
        "tables": [{"title": "치수", "columns": ["호칭", "C"], "rows": [["A1", 1500.0], ["A2", 14597.285]],
            "marks": ["충족", "미달"], "calc": {"columns": ["수명 h"], "rows": [[14597.285], ["1500.00"]]}}]}})
}

// ---- 1. 카드 그림: 판 문서는 그림 항목(그림 라벨 + svg), 판이 아니면 예전 안내 줄 ----------------------------------------------

#[test]
fn card_figure_becomes_a_figure_item_in_a_board_document_only() {
    let d = board_doc(region(json!({})), json!({}));
    let (md, html) = render(&d, Some(out(card_report(), Some("참고"))));
    assert!(md.contains("[그림: 깊은 홈 볼 베어링 그림 — SVG") && md.contains("[그림: 깊은 홈 볼 베어링 치수 — SVG"), "{md}");
    assert!(!md.contains("그림은 옮기지 못했습니다"), "{md}");
    assert!(html.matches("data:image/svg+xml").count() >= 2, "html 은 그림 둘");
    let (pmd, phtml) = render(&plain_of(&d), Some(out(card_report(), Some("참고"))));
    assert!(pmd.contains("그림은 옮기지 못했습니다") && !pmd.contains("[그림: 깊은 홈 볼 베어링 그림 — SVG"), "판이 아닌 문서는 예전 그대로\n{pmd}");
    assert_eq!(phtml.matches("data:image/svg+xml").count(), 1, "판이 아닌 문서는 치수 그림 하나뿐");
}

#[test]
fn a_figure_that_is_not_svg_text_keeps_the_notice_line() {
    let mut r = card_report();
    r["card"]["figure_svg"] = json!("그림 파일 이름");
    let (md, _) = render(&board_doc(region(json!({})), json!({})), Some(out(r, None)));
    assert!(md.contains("그림은 옮기지 못했습니다"), "{md}");
}

// ---- 2. 카드형 결과: 도구 띠·판정·한 줄 요약·입력 ------------------------------------------------------------------------

#[test]
fn card_result_keeps_the_tool_band_the_summary_line_and_the_inputs_in_a_board_document() {
    let d = board_doc(region(json!({})), json!({}));
    let (md, html) = render(&d, Some(out(card_report(), Some("참고"))));
    for want in ["**구매품북 · 참고**", "맞는 구매품 카드 56개", "입력", "레이디얼 하중 (bk\\_Fr\\_N): 1000 N", "카드 (card): \"x\""] {
        assert!(md.contains(want), "'{want}' 없음\n{md}");
    }
    assert!(html.contains("레이디얼 하중 (bk_Fr_N): 1000 N"), "docx·html 도 같은 항목");
    let (pmd, _) = render(&plain_of(&d), Some(out(card_report(), Some("참고"))));
    assert!(!pmd.contains("레이디얼 하중") && !pmd.contains("**구매품북"), "판이 아닌 문서는 출력 그대로\n{pmd}");
}

// ---- 3. 작업대를 안 쓴 작업대 영역 ----------------------------------------------------------------------------------------

#[test]
fn a_selector_without_saved_workbench_state_still_shows_the_empty_review_lines() {
    let d = board_doc(region(json!({})), json!({}));
    let rep = json!({"ok": true, "items": [], "headline": "SHS 25C"});
    let (md, _) = render(&d, Some(out(rep.clone(), None)));
    assert!(md.contains("조건 없음"), "{md}");
    assert!(md.contains("| 정적 안전율 | 안 봄 | 조건 없음 |") && md.contains("| 수명 | 안 봄 | 조건 없음 |"), "{md}");
    let (pmd, _) = render(&plain_of(&d), Some(out(rep, None)));
    assert!(!pmd.contains("안 봄") && !pmd.contains("조건 없음"), "판이 아닌 문서는 그대로\n{pmd}");
}

// ---- 4. 계산 오류 영역은 화면처럼 오류 글 ----------------------------------------------------------------------------------

#[test]
fn a_calc_error_region_carries_the_real_message_and_the_inputs() {
    let d = board_doc(region(json!({"reason": "이유 글"})), json!({}));
    let (md, _) = render(&d, Some(export::error_out("selection 은 {series model} 객체여야 합니다")));
    assert!(md.contains("**구매품북 · 오류**"), "{md}");
    assert!(md.contains("selection 은 {series model} 객체여야 합니다"), "{md}");
    assert!(md.contains("선정 이유: 이유 글") && md.contains("레이디얼 하중 (bk\\_Fr\\_N): 1000 N"), "{md}");
    assert!(!md.contains("계산 결과 없음"), "{md}");
}

#[test]
fn a_region_without_any_result_names_its_inputs_only_in_a_board_document() {
    let d = board_doc(region(json!({"reason": "이유 글"})), json!({}));
    let (md, _) = render(&d, None);
    assert!(md.contains("계산 결과 없음") && md.contains("레이디얼 하중 (bk\\_Fr\\_N): 1000 N"), "{md}");
    let (pmd, _) = render(&plain_of(&d), None);
    assert!(pmd.contains("계산 결과 없음") && !pmd.contains("레이디얼 하중"), "{pmd}");
}

// ---- 5. 숫자 서식: 화면과 같은 한 함수 -------------------------------------------------------------------------------------

#[test]
fn judged_table_numbers_read_like_the_screen_in_filtered_and_unfiltered_cards() {
    let un = board_doc(region(json!({})), json!({}));
    let fl = board_doc(region(json!({})), json!({"rows": [{"table": 0, "col": "호칭", "at": 0, "keep": ["A1", "A2"]}], "cols": [{"table": 0, "keep": ["호칭", "C"], "at": [0, 1]}]}));
    for (name, d) in [("거르지 않음", &un), ("거름", &fl)] {
        let md = render(d, Some(out(card_report(), None))).0;
        assert!(md.contains("| A1 | 1500 | ✓ 충족 | 14,597 |") || md.contains("| A1 | 1500 |"), "{name}: 칸 글은 JS String(n)\n{md}");
        assert!(md.contains("| A2 | 14597.285 |"), "{name}\n{md}");
        assert!(md.contains("14,597") && md.contains("1,500"), "{name}: 계산 열은 화면 서식(쉼표·정수)\n{md}");
        assert!(!md.contains("1500.0") && !md.contains("14597.285 |  "), "{name}: '1500.0' 이 남지 않는다\n{md}");
    }
    let pmd = render(&plain_of(&un), Some(out(card_report(), None))).0;
    assert!(pmd.contains("1500.0") && pmd.contains("14597.285"), "판이 아닌 문서는 예전 서식 그대로\n{pmd}");
}

#[test]
fn shared_num_show_cases_match_the_screen_text() {
    let cases: Value = serde_json::from_str(include_str!("../../pad-app/tests/fixtures/board_filter_cases.json")).expect("json");
    let list = cases["num_show_cases"]["cases"].as_array().expect("사례");
    assert!(list.len() >= 18);
    for c in list {
        assert_eq!(export::screen_calc_cell(Some(&c["cell"])), c["text"].as_str().expect("글"), "{}", c["cell"]);
    }
}
