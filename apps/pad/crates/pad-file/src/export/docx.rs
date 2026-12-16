//! docx(WordprocessingML, ECMA-376 Part 1): `[Content_Types].xml`·`_rels/.rels`·`word/document.xml` 세 항목만. 스타일 정의 파일이 없어
//! 제목은 `w:pStyle`(Title·Heading1~6) 이름에 더해 굵게·크기를 글자에 직접 준다. 목록은 번호 정의 없이 `• `·`1. ` 글자와 들여쓰기로 낸다.
use super::{Block, Export, Inline, Input, Item, MathItem, esc, header, items, mathtree, zip_of};
use pad_core::regions::table;

const W: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\"";
const TYPES: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>";
const RELS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>";

/// 제목 글자 크기(반 포인트): Title, 1~6단계.
const SIZES: [u32; 7] = [40, 32, 28, 26, 24, 22, 22];

fn run(text: &str, bold: bool, italic: bool, size: Option<u32>, mono: bool) -> String {
    let mut pr = String::new();
    if mono {
        pr.push_str("<w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\"/>");
    }
    if bold {
        pr.push_str("<w:b/>");
    }
    if italic {
        pr.push_str("<w:i/>");
    }
    if let Some(s) = size {
        pr.push_str(&format!("<w:sz w:val=\"{s}\"/>"));
    }
    let pr = if pr.is_empty() { pr } else { format!("<w:rPr>{pr}</w:rPr>") };
    format!("<w:r>{pr}<w:t xml:space=\"preserve\">{}</w:t></w:r>", esc(&text.replace(['\n', '\r'], " ")))
}

fn para(style: Option<&str>, indent: u32, body: &str) -> String {
    let mut pr = String::new();
    if let Some(s) = style {
        pr.push_str(&format!("<w:pStyle w:val=\"{s}\"/>"));
    }
    if indent > 0 {
        pr.push_str(&format!("<w:ind w:left=\"{}\" w:hanging=\"360\"/>", 720 * indent));
    }
    let pr = if pr.is_empty() { pr } else { format!("<w:pPr>{pr}</w:pPr>") };
    format!("<w:p>{pr}{body}</w:p>")
}

fn inlines(v: &[Inline], force_bold: bool, size: Option<u32>) -> String {
    v.iter()
        .map(|i| match i {
            Inline::Text { text, bold, italic } => run(text, *bold || force_bold, *italic, size, false),
            Inline::Math { tree: Some(m), .. } => mathtree::omml(m, false),
            Inline::Math { latex, .. } => run(latex, false, false, size, true),
        })
        .collect()
}

fn blocks(bs: &[Block], depth: u32, marker: &mut Option<String>, out: &mut String) {
    for b in bs {
        match b {
            Block::Para(v) => {
                let lead = marker.take().map(|m| run(&m, false, false, None, false)).unwrap_or_default();
                out.push_str(&para(None, depth, &format!("{lead}{}", inlines(v, false, None))));
            }
            Block::Heading(l, v) => {
                let l = (*l as usize).clamp(1, 6);
                out.push_str(&para(Some(&format!("Heading{l}")), 0, &inlines(v, true, SIZES.get(l).copied())));
            }
            Block::List { ordered, start, items } => {
                for (i, it) in items.iter().enumerate() {
                    let mut m = Some(if *ordered { format!("{}. ", start + i as u64) } else { "• ".into() });
                    blocks(it, depth + 1, &mut m, out);
                }
            }
        }
    }
}

fn table(t: &table::Spec, out: &mut String) {
    let edge = |n: &str| format!("<w:{n} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>");
    out.push_str("<w:tbl><w:tblPr><w:tblBorders>");
    for n in ["top", "left", "bottom", "right", "insideH", "insideV"] {
        out.push_str(&edge(n));
    }
    out.push_str("</w:tblBorders></w:tblPr><w:tblGrid>");
    out.push_str(&"<w:gridCol w:w=\"2000\"/>".repeat(t.columns.len()));
    out.push_str("</w:tblGrid>");
    let row = |cells: Vec<String>, bold: bool| {
        let tcs: String = cells.iter().map(|c| format!("<w:tc><w:p>{}</w:p></w:tc>", run(c, bold, false, None, false))).collect();
        format!("<w:tr>{tcs}</w:tr>")
    };
    out.push_str(&row(t.columns.iter().map(header).collect(), true));
    for r in &t.cells {
        out.push_str(&row(r.clone(), false));
    }
    // 표 바로 뒤에는 문단이 있어야 한다(Word 가 요구, 표 둘이 붙는 것도 막는다).
    out.push_str("</w:tbl><w:p/>");
}

fn math(m: &MathItem, out: &mut String) {
    match &m.tree {
        Some(t) => out.push_str(&para(None, 0, &mathtree::omml(t, true))),
        None => out.push_str(&para(None, 0, &run(&m.source, false, false, None, true))),
    }
    if let Some(r) = &m.result {
        out.push_str(&para(None, 0, &run(&format!("결과: {r}"), false, false, None, false)));
    }
}

pub fn to_docx(input: &Input) -> Result<Export, String> {
    let (list, skipped) = items(input);
    let mut body = String::new();
    if !input.title.is_empty() {
        body.push_str(&para(Some("Title"), 0, &run(input.title, true, false, SIZES.first().copied(), false)));
    }
    for it in &list {
        match it {
            Item::Blocks(b) => blocks(b, 0, &mut None, &mut body),
            Item::Math(m) => math(m, &mut body),
            Item::Table(t) => table(t, &mut body),
            Item::Figure { name, .. } | Item::Svg { name, .. } => body.push_str(&para(None, 0, &run(&format!("[그림: {name}]"), false, false, None, false))),
        }
    }
    let doc = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document {W}><w:body>{body}<w:p/></w:body></w:document>");
    let bytes = zip_of(&[
        ("[Content_Types].xml".into(), TYPES.as_bytes().to_vec()),
        ("_rels/.rels".into(), RELS.as_bytes().to_vec()),
        ("word/document.xml".into(), doc.into_bytes()),
    ])?;
    Ok(Export { bytes, skipped })
}
