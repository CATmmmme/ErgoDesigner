//! 교재 인용 영역 내보내기(교재 팩 설계서 4-4, S4): 네 형식 모두에 출처 줄이 늘 나가고, 확인 안 된 출처에는 '원문 미확인'이 붙고,
//! 읽지 못하는 인용은 건너뜀 목록에 오른다. 표본은 지어낸 것이다.
use pad_file::{export, from_str};
use serde_json::{Value, json};
use std::{error::Error as StdError, io::Read};

type TestResult = Result<(), Box<dyn StdError>>;

fn cite(extra: Value) -> Value {
    let mut r = json!({
        "id": "c1", "type": "cite", "calc_on": true, "v": 1, "use": "접촉 응력 확인에 표본식 사용",
        "book": {"pack": "BOOK", "pack_version": "v0.0.1-test", "book": "samplebook", "book_title": "표본 교재", "chapter": "c1", "chapter_title": "① 표본 장", "chapter_sha256": "ab".repeat(32)},
        "items": [{"anchor": "step4", "kind": "step", "title": "④ 표본 단계", "text": "표본 글 한 줄 <b>&", "eqs": [{"id": "eq-a", "text": "a = (3FR/4E*)^(1/3)", "tex": "\\alert{x}", "note": "표본 메모"}], "figure_svg": "<svg viewBox=\"0 0 10 10\"><circle cx=\"5\" cy=\"5\" r=\"4\"/></svg>"}],
        "values": [{"id": "F", "label": "하중 F", "unit": "N", "value": 100, "shown": "100 N", "role": "in"}, {"id": "a", "label": "접촉 반폭 a", "unit": "mm", "value": 0.149, "shown": "0.149 mm", "role": "out"}],
        "refs": [{"book": "표본 문헌 (2000)", "where": "3장", "url": "", "checked": false, "note": ""}, {"book": "확인한 문헌", "where": "", "url": "", "checked": true, "note": ""}],
        "cited_at": "2026-12-08 09:00"
    });
    if let (Some(o), Some(e)) = (r.as_object_mut(), extra.as_object()) {
        o.extend(e.clone());
    }
    r
}

fn doc(region: Value) -> Result<pad_core::Document, Box<dyn StdError>> {
    let text = json!({"id": "d1", "meta": {"title": "t", "format_version": {"major": 1, "minor": 9}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "children": [], "regions": [region]}]});
    Ok(from_str(&serde_json::to_string(&text)?)?.0)
}

fn none(_: &str) -> Option<String> {
    None
}
fn no_sel(_: &str) -> Option<export::SelectorOut> {
    None
}

fn input(d: &pad_core::Document) -> export::Input<'_> {
    export::Input { doc: d, result: &none, selector: &no_sel, tools: &[], title: "보고서" }
}

fn text(e: &export::Export) -> Result<String, Box<dyn StdError>> {
    Ok(String::from_utf8(e.bytes.clone())?)
}

fn docx_xml(e: &export::Export) -> Result<String, Box<dyn StdError>> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(e.bytes.clone()))?;
    let mut s = String::new();
    zip.by_name("word/document.xml")?.read_to_string(&mut s)?;
    Ok(s)
}

const ALWAYS: &[&str] = &["표본 교재", "① 표본 장", "v0.0.1-test", "표본 문헌 (2000)", "원문 미확인", "접촉 응력 확인에 표본식 사용", "④ 표본 단계", "하중 F", "100 N", "a = (3FR/4E*)^(1/3)"];

#[test]
fn every_format_carries_the_source_line_and_the_unverified_mark() -> TestResult {
    let d = doc(cite(json!({})))?;
    let i = input(&d);
    for (name, e) in [("md", export::to_markdown(&i)), ("html", export::to_html(&i)), ("tex", export::to_latex(&i))] {
        assert!(e.skipped.is_empty(), "{name}: {:?}", e.skipped);
        let body = text(&e)?;
        // 출력은 이스케이프를 거치므로 한글 낱말만 맞대고, 식은 형식별로 이스케이프된 모양을 허용한다.
        for needle in ALWAYS.iter().filter(|n| !n.contains('=')) {
            assert!(body.contains(needle), "{name} 에 '{needle}' 이 없다:\n{body}");
        }
        assert!(!body.contains("\\alert"), "{name}: 믿을 수 없는 tex 는 그대로 내보내지 않는다");
    }
    let docx = export::to_docx(&i)?;
    assert!(docx.skipped.is_empty());
    let xml = docx_xml(&docx)?;
    for needle in ALWAYS.iter().filter(|n| !n.contains('=')) {
        assert!(xml.contains(needle), "docx 에 '{needle}' 이 없다");
    }
    // 확인한 출처에는 미확인 표시가 붙지 않는다(두 줄 중 한 줄에만).
    assert_eq!(text(&export::to_markdown(&i))?.matches("원문 미확인").count(), 1);
    Ok(())
}

#[test]
fn html_shows_the_figure_as_an_inert_image_and_the_others_keep_a_placeholder() -> TestResult {
    let d = doc(cite(json!({})))?;
    let i = input(&d);
    let html = text(&export::to_html(&i))?;
    assert!(html.contains("<img") && html.contains("data:image/svg+xml"), "{html}");
    assert!(!html.contains("<svg"), "그림 SVG 를 문서 안에 직접 넣지 않는다(스크립트가 돌 수 없는 그림 요소로만)");
    assert!(html.contains("&lt;b&gt;&amp;"), "인용 글의 꺾쇠·앰퍼샌드는 이스케이프된다");
    let md = text(&export::to_markdown(&i))?;
    assert!(!md.contains("<svg") && md.contains("그림"), "{md}");
    Ok(())
}

#[test]
fn an_unreadable_citation_is_listed_as_skipped_not_dropped_silently() -> TestResult {
    let d = doc(cite(json!({"items": "망가짐"})))?;
    let i = input(&d);
    for e in [export::to_markdown(&i), export::to_html(&i), export::to_latex(&i), export::to_docx(&i)?] {
        assert_eq!(e.skipped, vec![export::Skipped { region: "c1".into(), kind: "cite".into() }]);
    }
    Ok(())
}

#[test]
fn a_citation_without_refs_cannot_be_exported_without_saying_so() -> TestResult {
    // 읽기는 관대하게 열리지만, 출처 줄이 없는 인용은 내보내기에서 '읽지 못함'으로 건너뛴다 — 출처 없는 인용문이 보고서에 섞이지 않게.
    let mut r = cite(json!({}));
    if let Some(o) = r.as_object_mut() {
        o.remove("refs");
    }
    let d = doc(r)?;
    assert_eq!(export::to_markdown(&input(&d)).skipped.len(), 1);
    Ok(())
}
