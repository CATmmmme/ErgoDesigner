//! LaTeX(`article` + `amsmath`·`amssymb`). 수식은 `pad_parse::to_latex`(표준 명령으로 바꾼 것). 한글은 XeLaTeX·LuaLaTeX + kotex 가 필요하다.
use super::{Block, Export, Inline, Input, Item, MathItem, header, items};
use pad_core::regions::table;

fn esc(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\textbackslash{}"),
            '{' | '}' | '$' | '&' | '#' | '_' | '%' => {
                o.push('\\');
                o.push(c);
            }
            '~' => o.push_str("\\textasciitilde{}"),
            '^' => o.push_str("\\textasciicircum{}"),
            '<' => o.push_str("\\textless{}"),
            '>' => o.push_str("\\textgreater{}"),
            '|' => o.push_str("\\textbar{}"),
            // 별표(쓴 줄): kotex·라틴 글꼴에 ★ 글리프가 없을 수 있어 머리말의 amssymb 기호로 낸다(결함 찾기 1회차 확인 필요)
            '★' => o.push_str("$\\bigstar$"),
            '\n' | '\r' => o.push(' '),
            c => o.push(c),
        }
    }
    o
}

fn inlines(v: &[Inline]) -> String {
    v.iter()
        .map(|i| match i {
            Inline::Text { text, bold, italic } => {
                let mut t = esc(text);
                if *bold {
                    t = format!("\\textbf{{{t}}}");
                }
                if *italic {
                    t = format!("\\textit{{{t}}}");
                }
                t
            }
            Inline::Math { latex, .. } => format!("\\({}\\)", latex.replace('\n', " ")),
        })
        .collect()
}

fn blocks(bs: &[Block], out: &mut String) {
    for b in bs {
        match b {
            Block::Para(v) => out.push_str(&format!("{}\n\n", inlines(v))),
            Block::Heading(l, v) => {
                let cmd = ["section", "subsection", "subsubsection", "paragraph", "subparagraph", "subparagraph"][(*l as usize).clamp(1, 6) - 1];
                out.push_str(&format!("\\{cmd}{{{}}}\n\n", inlines(v)));
            }
            Block::List { ordered, start, items } => {
                let env = if *ordered { "enumerate" } else { "itemize" };
                out.push_str(&format!("\\begin{{{env}}}\n"));
                if *ordered && *start != 1 {
                    out.push_str(&format!("\\setcounter{{enumi}}{{{}}}\n", start.saturating_sub(1)));
                }
                for it in items {
                    out.push_str("\\item ");
                    blocks(it, out);
                }
                out.push_str(&format!("\\end{{{env}}}\n\n"));
            }
        }
    }
}

fn table(t: &table::Spec, out: &mut String) {
    let row = |cells: Vec<String>| format!("{} \\\\ \\hline\n", cells.join(" & "));
    out.push_str(&format!("\\begin{{tabular}}{{|{}}}\n\\hline\n", "l|".repeat(t.columns.len())));
    out.push_str(&row(t.columns.iter().map(|c| esc(&header(c))).collect()));
    for r in &t.cells {
        out.push_str(&row(r.iter().map(|c| esc(c)).collect()));
    }
    out.push_str("\\end{tabular}\n\n");
}

fn math(m: &MathItem, out: &mut String) {
    match &m.latex {
        Some(l) => out.push_str(&format!("\\[\n{l}\n\\]\n\n")),
        None => out.push_str(&format!("\\texttt{{{}}}\n\n", esc(&m.source))),
    }
    if let Some(r) = &m.result {
        out.push_str(&format!("결과: {}\n\n", esc(r)));
    }
}

pub fn to_latex(input: &Input) -> Export {
    let (list, skipped) = items(input);
    let mut out = String::from("\\documentclass{article}\n\\usepackage{amsmath}\n\\usepackage{amssymb}\n");
    if !input.title.is_empty() {
        out.push_str(&format!("\\title{{{}}}\n", esc(input.title)));
    }
    out.push_str("\\begin{document}\n");
    if !input.title.is_empty() {
        out.push_str("\\maketitle\n");
    }
    out.push('\n');
    for it in &list {
        match it {
            Item::Blocks(b) => blocks(b, &mut out),
            Item::Math(m) => math(m, &mut out),
            Item::Table(t) => table(t, &mut out),
            Item::Figure { name, .. } | Item::Svg { name, .. } => out.push_str(&format!("[그림: {}]\n\n", esc(name))),
        }
    }
    out.push_str("\\end{document}\n");
    Export { bytes: out.into_bytes(), skipped }
}
