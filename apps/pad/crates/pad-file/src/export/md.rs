//! Markdown(CommonMark + `$$` 수식 + 파이프 표). 수식은 `pad_parse::to_latex`(표준 명령으로 바꾼 것).
use super::{Block, Export, Inline, Input, Item, asset_path, header, items};
use pad_core::regions::table;

/// 글자 그대로 보이게 할 글자 앞에 `\` 를 둔다(줄바꿈은 공백).
fn esc(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '\n' | '\r' => o.push(' '),
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '|' | '$' | '#' | '&' => {
                o.push('\\');
                o.push(c);
            }
            c => o.push(c),
        }
    }
    o
}

/// 블록 첫머리가 목록 표지(`- ` `+ ` `1.`)로 읽히지 않게 막는다.
fn guard_start(s: String) -> String {
    let d = s.bytes().take_while(u8::is_ascii_digit).count();
    if (d > 0 && matches!(s[d..].chars().next(), Some('.' | ')'))) || s.starts_with(['-', '+']) {
        format!("{}\\{}", &s[..d], &s[d..])
    } else {
        s
    }
}

/// 강조 표지는 글 안쪽에 붙여야 하므로 앞뒤 공백은 바깥에 둔다.
fn emph(text: &str, mark: &str) -> String {
    let core = text.trim();
    if core.is_empty() {
        return text.into();
    }
    let (lead, tail) = (&text[..text.len() - text.trim_start().len()], &text[text.trim_end().len()..]);
    format!("{lead}{mark}{core}{mark}{tail}")
}

fn code(s: &str) -> String {
    let s = s.replace(['\n', '\r'], " ");
    let run = s.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(run + 1);
    let pad = if s.starts_with('`') || s.ends_with('`') { " " } else { "" };
    format!("{fence}{pad}{s}{pad}{fence}")
}

fn inlines(v: &[Inline]) -> String {
    v.iter()
        .map(|i| match i {
            Inline::Text { text, bold, italic } => {
                let t = esc(text);
                match (bold, italic) {
                    (true, true) => emph(&t, "***"),
                    (true, false) => emph(&t, "**"),
                    (false, true) => emph(&t, "*"),
                    _ => t,
                }
            }
            Inline::Math { latex, .. } => format!("${}$", latex.replace('\n', " ")),
        })
        .collect()
}

fn blocks(bs: &[Block], out: &mut String) {
    for b in bs {
        match b {
            Block::Para(v) => out.push_str(&format!("{}\n\n", guard_start(inlines(v)))),
            Block::Heading(l, v) => out.push_str(&format!("{} {}\n\n", "#".repeat((*l as usize + 1).min(6)), inlines(v))),
            Block::List { ordered, start, items } => {
                for (i, it) in items.iter().enumerate() {
                    let mut s = String::new();
                    blocks(it, &mut s);
                    let marker = if *ordered { format!("{}. ", start + i as u64) } else { "- ".into() };
                    let pad = " ".repeat(marker.len());
                    let body = s.trim_end();
                    if body.is_empty() {
                        out.push_str(&format!("{}\n", marker.trim_end()));
                    }
                    for (n, line) in body.lines().enumerate() {
                        out.push_str(if n == 0 { &marker } else if line.is_empty() { "" } else { &pad });
                        out.push_str(line);
                        out.push('\n');
                    }
                }
                out.push('\n');
            }
        }
    }
}

fn table(t: &table::Spec, out: &mut String) {
    let line = |cells: Vec<String>| format!("| {} |\n", cells.join(" | "));
    out.push_str(&line(t.columns.iter().map(|c| esc(&header(c))).collect()));
    out.push_str(&line(t.columns.iter().map(|_| "---".to_string()).collect()));
    for r in &t.cells {
        out.push_str(&line(r.iter().map(|c| esc(c)).collect()));
    }
    out.push('\n');
}

pub fn to_markdown(input: &Input) -> Export {
    let (list, skipped) = items(input);
    let mut out = String::new();
    if !input.title.is_empty() {
        out.push_str(&format!("# {}\n\n", esc(input.title)));
    }
    for it in &list {
        match it {
            Item::Blocks(b) => blocks(b, &mut out),
            Item::Math(m) => {
                match &m.latex {
                    Some(l) => out.push_str(&format!("$$\n{l}\n$$\n\n")),
                    None => out.push_str(&format!("{}\n\n", code(&m.source))),
                }
                if let Some(r) = &m.result {
                    out.push_str(&format!("결과: {}\n\n", esc(r)));
                }
            }
            Item::Table(t) => table(t, &mut out),
            Item::Figure { id, name } => out.push_str(&format!("![{}](<{}>)\n\n", esc(name), asset_path(input, id))),
            Item::Svg { name, .. } => out.push_str(&format!("*[그림: {} — SVG 그림은 HTML 내보내기에 들어갑니다]*\n\n", esc(name))),
        }
    }
    Export { bytes: out.into_bytes(), skipped }
}
