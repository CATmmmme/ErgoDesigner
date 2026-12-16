//! HTML 한 파일(스크립트 없음). 수식은 MathML Core, 표는 `<table>`, 글은 escape.
use super::{Block, Export, Inline, Input, Item, MathItem, asset_path, esc, header, items, mathtree};
use pad_core::regions::table;

fn inlines(v: &[Inline]) -> String {
    v.iter()
        .map(|i| match i {
            Inline::Text { text, bold, italic } => {
                let mut t = esc(&text.replace(['\n', '\r'], " "));
                if *bold {
                    t = format!("<strong>{t}</strong>");
                }
                if *italic {
                    t = format!("<em>{t}</em>");
                }
                t
            }
            Inline::Math { tree: Some(m), .. } => mathtree::mathml(m, false),
            Inline::Math { latex, .. } => format!("<code>{}</code>", esc(latex)),
        })
        .collect()
}

fn blocks(bs: &[Block], out: &mut String) {
    for b in bs {
        match b {
            Block::Para(v) => out.push_str(&format!("<p>{}</p>\n", inlines(v))),
            Block::Heading(l, v) => {
                let n = (*l as usize + 1).min(6);
                out.push_str(&format!("<h{n}>{}</h{n}>\n", inlines(v)));
            }
            Block::List { ordered, start, items } => {
                let (tag, attr) = if *ordered { ("ol", if *start != 1 { format!(" start=\"{start}\"") } else { String::new() }) } else { ("ul", String::new()) };
                out.push_str(&format!("<{tag}{attr}>\n"));
                for it in items {
                    out.push_str("<li>");
                    blocks(it, out);
                    out.push_str("</li>\n");
                }
                out.push_str(&format!("</{tag}>\n"));
            }
        }
    }
}

fn table(t: &table::Spec, out: &mut String) {
    out.push_str("<table>\n<thead><tr>");
    for c in &t.columns {
        out.push_str(&format!("<th>{}</th>", esc(&header(c))));
    }
    out.push_str("</tr></thead>\n<tbody>\n");
    for r in &t.cells {
        out.push_str("<tr>");
        for c in r {
            out.push_str(&format!("<td>{}</td>", esc(&c.replace(['\n', '\r'], " "))));
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</tbody>\n</table>\n");
}

fn math(m: &MathItem, out: &mut String) {
    match &m.tree {
        Some(t) => out.push_str(&format!("<div class=\"math\">{}</div>\n", mathtree::mathml(t, true))),
        None => out.push_str(&format!("<pre><code>{}</code></pre>\n", esc(&m.source))),
    }
    if let Some(r) = &m.result {
        out.push_str(&format!("<p>결과: {}</p>\n", esc(r)));
    }
}

/// 데이터 주소용 퍼센트 인코딩(영문·숫자·`-_.~` 만 그대로) — 따옴표·꺾쇠가 속성 밖으로 새지 못한다.
fn pct(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

pub fn to_html(input: &Input) -> Export {
    let (list, skipped) = items(input);
    let mut out = format!(
        "<!DOCTYPE html>\n<html lang=\"ko\">\n<head>\n<meta charset=\"utf-8\">\n<title>{}</title>\n<style>body{{font-family:sans-serif;max-width:50em;margin:2em auto}}table{{border-collapse:collapse}}th,td{{border:1px solid #888;padding:.2em .6em}}</style>\n</head>\n<body>\n",
        esc(input.title)
    );
    if !input.title.is_empty() {
        out.push_str(&format!("<h1>{}</h1>\n", esc(input.title)));
    }
    for it in &list {
        match it {
            Item::Blocks(b) => blocks(b, &mut out),
            Item::Math(m) => math(m, &mut out),
            Item::Table(t) => table(t, &mut out),
            Item::Svg { name, svg } => out.push_str(&format!("<figure><img src=\"data:image/svg+xml;charset=utf-8,{}\" alt=\"{}\"><figcaption>{}</figcaption></figure>\n", pct(svg), esc(name), esc(name))),
            Item::Figure { id, name } => {
                out.push_str(&format!("<figure><img src=\"{}\" alt=\"{}\"><figcaption>{}</figcaption></figure>\n", esc(&asset_path(input, id)), esc(name), esc(name)))
            }
        }
    }
    out.push_str("</body>\n</html>\n");
    Export { bytes: out.into_bytes(), skipped }
}
