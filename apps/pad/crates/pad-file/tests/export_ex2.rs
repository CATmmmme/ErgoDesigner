//! W7-8 P5-EX2 내보내기: 작은 문서의 네 형식 출력(golden), 특수 문자·묶음 왕복(regression), 빈 것·못 읽는 것(edge).
use pad_core::{Document, regions::table};
use pad_file::{assets, csvio, export};
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, io::Read, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

const PNG: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x72, 0x76];

fn prose() -> Value {
    json!({"type": "doc", "content": [
        {"type": "heading", "attrs": {"level": 1}, "content": [{"type": "text", "text": "제목 <A&B>"}]},
        {"type": "paragraph", "content": [
            {"type": "text", "text": "굵게", "marks": [{"type": "strong"}]},
            {"type": "text", "text": " 와 기울임 ", "marks": [{"type": "em"}]},
            {"type": "text", "text": "비용 $5 \\ a|b_c 그리고 "},
            {"type": "math_inline", "attrs": {"latex": "\\frac{a}{b}"}}
        ]},
        {"type": "bullet_list", "content": [
            {"type": "list_item", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "하나"}]}]},
            {"type": "list_item", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "둘"}]}]}
        ]}
    ]})
}

fn doc_text(image_id: &str) -> String {
    let math = |id: &str, src: &str| json!({"id": id, "type": "math", "calc_on": true, "source": src});
    let doc = json!({
        "id": "d1",
        "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [
            {"id": "s1", "name": "첫 구역", "kind": "flow", "children": [], "regions": [
                {"id": "t1", "type": "text", "calc_on": false, "body": prose()},
                math("m1", "x := a / b"),
                math("m2", "y := x ^ 2"),
                math("m3", "z := sqrt(x)"),
                math("m4", "M := [1, 2; 3, 4]"),
                math("m5", "x_ab := 1"),
                math("m6", "F := 3 m * 2"),
                math("m7", "F to kN ="),
                math("m8", "a == b ="),
                math("m9", "x := transpose(M) * 1.5e3"),
                math("bad", "((("),
                {"id": "tb1", "type": "table", "calc_on": true,
                 "columns": [{"name": "x<y", "unit": "mm"}, {"name": "a&b"}],
                 "cells": [["1", "say \"hi\""], ["3", "p|q_r $x \\"]]}
            ]},
            {"id": "s2", "name": "둘째 구역", "kind": "flow", "children": [], "regions": [
                {"id": "tb2", "type": "table", "calc_on": true, "columns": [{"name": "n"}, {"name": "v"}], "cells": [["1", "2.5"], ["2", "4"]]},
                {"id": "im", "type": "image", "calc_on": false, "asset_id": image_id, "alt": "그림 <1>"},
                {"id": "ctl", "type": "control", "calc_on": true, "kind": "slider", "bind": "L"}
            ]}
        ]
    });
    serde_json::to_string_pretty(&doc).unwrap_or_default() + "\n"
}

fn sample() -> Result<Document, Box<dyn StdError>> {
    Ok(pad_file::from_str(&doc_text(&"a".repeat(64)))?.0)
}

fn results(id: &str) -> Option<String> {
    (id == "m6").then(|| "6 m".to_string())
}

fn no_selector(_: &str) -> Option<export::SelectorOut> {
    None
}

fn text_of(e: &export::Export) -> Result<String, Box<dyn StdError>> {
    Ok(String::from_utf8(e.bytes.clone())?)
}

fn input<'a>(doc: &'a Document, title: &'a str) -> export::Input<'a> {
    export::Input { doc, result: &results, selector: &no_selector, tools: &[], title }
}

/// 태그 짝 검사: 여는 태그와 닫는 태그가 스택으로 맞는지. `<?…?>`·`<!…>`·`<…/>`·HTML 빈 요소는 짝이 없다.
fn balanced(xml: &str) -> Result<(), String> {
    let mut stack: Vec<String> = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find('<') {
        let end = rest[start..].find('>').ok_or("닫히지 않은 <")? + start;
        let tag = &rest[start + 1..end];
        rest = &rest[end + 1..];
        if tag.starts_with('?') || tag.starts_with('!') || tag.ends_with('/') {
            continue;
        }
        let name_of = |t: &str| t.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("").to_string();
        if let Some(close) = tag.strip_prefix('/') {
            let name = name_of(close);
            if stack.pop().as_deref() != Some(name.as_str()) {
                return Err(format!("짝이 안 맞는 닫는 태그 </{name}>"));
            }
        } else {
            let name = name_of(tag);
            if !matches!(name.as_str(), "meta" | "img" | "br") {
                stack.push(name);
            }
        }
    }
    if stack.is_empty() { Ok(()) } else { Err(format!("안 닫힌 태그 {stack:?}")) }
}

type Parts = Vec<(String, Vec<u8>)>;

fn unzip(bytes: &[u8]) -> Result<Parts, Box<dyn StdError>> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
    let mut out = Vec::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        let mut data = Vec::new();
        f.read_to_end(&mut data)?;
        out.push((f.name()?.to_string(), data));
    }
    Ok(out)
}

fn tmp(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("export-ex2-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    Ok(d)
}

fn has(text: &str, pieces: &[&str]) {
    for p in pieces {
        assert!(text.contains(p), "{p:?} 가 없다:\n{text}");
    }
}

fn lacks(text: &str, pieces: &[&str]) {
    for p in pieces {
        assert!(!text.contains(p), "{p:?} 가 있으면 안 된다:\n{text}");
    }
}

#[test]
fn golden_markdown_has_expected_pieces() -> TestResult {
    let doc = sample()?;
    let e = export::to_markdown(&input(&doc, "보고서"));
    let t = text_of(&e)?;
    has(&t, &[
        "# 보고서\n",
        "## 첫 구역\n",
        "## 제목 \\<A\\&B\\>\n",
        "**굵게**",
        "*와 기울임*",
        "$\\frac{a}{b}$",
        "- 하나\n- 둘\n",
        "$$\n",
        "\\frac{",
        "\\sqrt{x}",
        "pmatrix",
        "x_{ab}",
        "결과: 6 m",
        "| x<y (mm) | a&b |".replace('<', "\\<").replace('&', "\\&").as_str(),
        "| --- | --- |",
        "\\[옮기지 못한 영역: control\\]",
        "![그림 \\<1\\>](<보고서.assets/",
    ]);
    // 안 풀리는 수식은 코드 글.
    has(&t, &["`(((`"]);
    // 사용자 매크로는 표준 명령으로.
    lacks(&t, &["\\pto", "\\pbeq", "\\pnum", "\\ptr", "\\coloneq"]);
    has(&t, &["\\mathrel{\\mathrm{to}}", "\\mathrel{==}", ":=", "{M}^{\\mathsf{T}}", "\\mathrm{1.5e3}"]);
    assert_eq!(e.skipped, vec![export::Skipped { region: "ctl".into(), kind: "control".into() }]);
    Ok(())
}

#[test]
fn golden_latex_has_expected_pieces() -> TestResult {
    let doc = sample()?;
    let e = export::to_latex(&input(&doc, "보고서"));
    let t = text_of(&e)?;
    has(&t, &[
        "\\documentclass{article}",
        "\\usepackage{amsmath}",
        "\\title{보고서}",
        "\\maketitle",
        "\\section{첫 구역}",
        "\\section{제목 \\textless{}A\\&B\\textgreater{}}",
        "\\textbf{굵게}",
        "\\textit{ 와 기울임 }",
        "\\(\\frac{a}{b}\\)",
        "\\begin{itemize}",
        "\\item 하나",
        "\\[\n",
        "\\begin{pmatrix}",
        "결과: 6 m",
        "\\begin{tabular}{|l|l|}",
        "x\\textless{}y (mm) & a\\&b \\\\ \\hline",
        "\\texttt{(((}",
        "[그림: 그림 \\textless{}1\\textgreater{}]",
        "\\end{document}",
    ]);
    lacks(&t, &["\\pto", "\\pbeq", "\\pnum", "\\ptr", "\\coloneq"]);
    Ok(())
}

#[test]
fn golden_html_has_expected_pieces_and_balanced_tags() -> TestResult {
    let doc = sample()?;
    let e = export::to_html(&input(&doc, "보고서 <1>"));
    let t = text_of(&e)?;
    has(&t, &[
        "<title>보고서 &lt;1&gt;</title>",
        "<h1>보고서 &lt;1&gt;</h1>",
        "<h2>첫 구역</h2>",
        "<h2>제목 &lt;A&amp;B&gt;</h2>",
        "<strong>굵게</strong>",
        "<math display=\"block\">",
        "<mfrac>",
        "<msup>",
        "<msqrt>",
        "<mtable>",
        "<msub>",
        "<p>결과: 6 m</p>",
        "<th>x&lt;y (mm)</th>",
        "<td>say &quot;hi&quot;</td>",
        "<td>p|q_r $x \\</td>",
        "<code>(((</code>",
        "<img src=\"보고서 _1_.assets/",
        "[옮기지 못한 영역: control]",
    ]);
    lacks(&t, &["<script"]);
    balanced(&t)?;
    Ok(())
}

#[test]
fn golden_docx_reopens_with_three_parts_and_balanced_xml() -> TestResult {
    let doc = sample()?;
    let e = export::to_docx(&input(&doc, "보고서"))?;
    let parts = unzip(&e.bytes)?;
    let names: Vec<_> = parts.iter().map(|p| p.0.as_str()).collect();
    assert_eq!(names, ["[Content_Types].xml", "_rels/.rels", "word/document.xml"]);
    for (name, data) in &parts {
        balanced(std::str::from_utf8(data)?).map_err(|e| format!("{name}: {e}"))?;
    }
    let xml = String::from_utf8(parts[2].1.clone())?;
    has(&xml, &[
        "<w:pStyle w:val=\"Title\"/>",
        "<w:pStyle w:val=\"Heading1\"/>",
        "<w:b/>",
        "<w:i/>",
        "<m:oMathPara>",
        "<m:f>",
        "<m:sSup>",
        "<m:rad>",
        "<m:degHide m:val=\"1\"/>",
        "<m:m>",
        "<m:mr>",
        "<m:sSub>",
        "<m:d>",
        "<m:begChr m:val=\"(\"/>",
        "<w:tbl>",
        "x&lt;y (mm)",
        "say &quot;hi&quot;",
        "• ",
        "결과: 6 m",
        "[그림: 그림 &lt;1&gt;]",
        "[옮기지 못한 영역: control]",
    ]);
    // 안 풀리는 수식은 코드 글꼴 글.
    has(&xml, &["Consolas", "((("]);
    Ok(())
}

#[test]
fn regression_special_characters_survive_every_format() -> TestResult {
    let doc = sample()?;
    let i = input(&doc, "보고서");
    let md = text_of(&export::to_markdown(&i))?;
    has(&md, &["비용 \\$5 \\\\ a\\|b\\_c", "| 1 | say \"hi\" |", "| 3 | p\\|q\\_r \\$x \\\\ |"]);
    let tex = text_of(&export::to_latex(&i))?;
    has(&tex, &["비용 \\$5 \\textbackslash{} a\\textbar{}b\\_c", "3 & p\\textbar{}q\\_r \\$x \\textbackslash{} \\\\ \\hline"]);
    let html = text_of(&export::to_html(&i))?;
    has(&html, &["비용 $5 \\ a|b_c"]);
    Ok(())
}

#[test]
fn regression_odpadz_round_trips_bytes_and_leaves_out_unused_assets() -> TestResult {
    let d = tmp("odpadz")?;
    let file = d.join("보고.odpad");
    let used = assets::put(&file, PNG)?;
    let unused = assets::put(&file, b"unused-bytes")?;
    let (doc, _) = pad_file::from_str(&doc_text(&used))?;
    pad_file::write(&file, &doc)?;
    let packed = export::to_odpadz(&file)?;
    let parts = unzip(&packed)?;
    let get = |n: &str| parts.iter().find(|p| p.0 == n).map(|p| p.1.clone());
    assert_eq!(get("보고.odpad"), Some(fs::read(&file)?), "문서 바이트가 원본과 같다");
    assert_eq!(get(&format!("보고.assets/{used}")), Some(PNG.to_vec()), "자산 바이트가 원본과 같다");
    assert!(get(&format!("보고.assets/{unused}")).is_none(), "안 쓰는 자산은 없다");
    assert_eq!(parts.len(), 2);
    let _ = fs::remove_dir_all(&d);
    Ok(())
}

#[test]
fn regression_table_csv_reads_back_as_same_table() -> TestResult {
    let col = |name: &str, unit: Option<&str>| table::Column { name: name.into(), unit: unit.map(Into::into), extra: String::new() };
    let rows = |v: &[[&str; 2]]| v.iter().map(|r| r.iter().map(|s| s.to_string()).collect()).collect::<Vec<Vec<String>>>();
    for (columns, cells) in [
        (vec![col("길이, L", Some("mm")), col("힘", None)], rows(&[["1", "2.5"], ["3", "4"]])),
        (vec![col("n", None), col("v \"큰\"", None)], rows(&[["1", "2.5"], ["2", "4"]])),
    ] {
        let spec = table::Spec { columns, cells };
        let csv = export::table_csv(&spec)?;
        assert_eq!(csvio::table_of(&csv)?, spec);
    }
    let with_units = export::table_csv(&table::Spec { columns: vec![col("a", Some("mm"))], cells: vec![] })?;
    assert_eq!(String::from_utf8(with_units)?, "a\r\nmm\r\n", "단위가 있으면 2행이 단위");
    let none = export::table_csv(&table::Spec { columns: vec![col("a", None)], cells: vec![] })?;
    assert_eq!(String::from_utf8(none)?, "a\r\n", "단위가 없으면 단위 줄이 없다");
    Ok(())
}

#[test]
fn edge_empty_document_gives_valid_output_in_every_format() -> TestResult {
    let doc = Document::default();
    let i = input(&doc, "");
    assert!(export::to_markdown(&i).bytes.is_empty());
    let tex = text_of(&export::to_latex(&i))?;
    has(&tex, &["\\begin{document}", "\\end{document}"]);
    lacks(&tex, &["\\maketitle"]);
    let html = text_of(&export::to_html(&i))?;
    balanced(&html)?;
    let docx = export::to_docx(&i)?;
    let parts = unzip(&docx.bytes)?;
    assert_eq!(parts.len(), 3);
    balanced(std::str::from_utf8(&parts[2].1)?)?;
    assert!(docx.skipped.is_empty());
    Ok(())
}

#[test]
fn edge_math_without_result_and_empty_table_and_bad_text_body() -> TestResult {
    let text = serde_json::to_string(&json!({
        "id": "d1",
        "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "children": [], "regions": [
            {"id": "m1", "type": "math", "calc_on": true, "source": "x := 1/2"},
            {"id": "m0", "type": "math", "calc_on": true, "source": "  "},
            {"id": "e1", "type": "table", "calc_on": true, "columns": [], "cells": []},
            {"id": "e2", "type": "table", "calc_on": true, "columns": [{"name": "a"}], "cells": []},
            {"id": "t1", "type": "text", "calc_on": false, "body": {"type": "doc", "content": []}}
        ]}]
    }))?;
    let (doc, _) = pad_file::from_str(&text)?;
    let i = input(&doc, "");
    let md = text_of(&export::to_markdown(&i))?;
    has(&md, &["\\frac{", "\\[빈 표\\]", "| a |"]);
    lacks(&md, &["결과:"]);
    assert!(export::to_markdown(&i).skipped.is_empty());
    assert_eq!(export::table_csv(&table::Spec::default())?, Vec::<u8>::new());
    // 열 수와 다른 행은 표 검사에서 거절.
    let bad = table::Spec { columns: vec![table::Column::default()], cells: vec![vec![]] };
    assert!(export::table_csv(&bad).is_err());
    Ok(())
}

#[test]
fn edge_odpadz_reports_missing_asset_and_missing_file() -> TestResult {
    let d = tmp("missing")?;
    let file = d.join("x.odpad");
    let (doc, _) = pad_file::from_str(&doc_text(&"b".repeat(64)))?;
    pad_file::write(&file, &doc)?;
    assert!(export::to_odpadz(&file).is_err(), "가리키는 자산이 없으면 오류");
    assert!(export::to_odpadz(&d.join("none.odpad")).is_err());
    let _ = fs::remove_dir_all(&d);
    Ok(())
}
