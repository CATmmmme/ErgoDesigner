//! 계산기 팩의 계산서 영역(`calcdoc`, R0768) → 중립 항목. 인쇄 계산서(`web/regions/calcdoc.js`)와 같은 조각을 같은 순서로 싣는다 — 숫자를 다시 셈하거나 반올림하지 않는다.
//! 색은 싣지 않는다(뜻은 글에도 적혀 있다). 접힌 목록은 펼친다. 못 그리는 조각은 대신 보일 글로 싣고 머리에 몇 곳인지 적는다.
use super::items::{Block, Inline, Item, plain};
use pad_core::regions::{
    calcdoc::{self, CalcDoc, Piece, Rich, Run},
    table,
};

/// 위·아래 첨자를 글로: 아래 첨자는 그대로 잇고(C0), 위 첨자는 `^` 를 붙인다(10^3) — 붙여 쓰면 다른 수로 읽힌다.
fn run_text(r: &Run) -> String {
    if r.sup && !r.text.is_empty() { format!("^{}", r.text) } else { r.text.clone() }
}

fn text(rich: &[Run]) -> String {
    rich.iter().map(run_text).collect()
}

fn inlines(rich: &[Run]) -> Vec<Inline> {
    rich.iter().map(|r| Inline::Text { text: run_text(r), bold: r.bold, italic: false }).collect()
}

fn bold(s: &str) -> Inline {
    Inline::Text { text: s.into(), bold: true, italic: false }
}

fn para(s: &str) -> Block {
    Block::Para(plain(s))
}

/// "이름: 값 — 덧글"
fn line(label: &Rich, value: Vec<Inline>, note: &Rich) -> Block {
    let mut out = Vec::new();
    if !label.is_empty() {
        out.extend(plain(&format!("{}: ", text(label))));
    }
    out.extend(value);
    if !note.is_empty() {
        out.extend(plain(&format!(" — {}", text(note))));
    }
    Block::Para(out)
}

fn piece(p: &Piece, depth: u8, items: &mut Vec<Item>) {
    let blocks = match p {
        Piece::Head { text, level } => vec![Block::Heading(depth.saturating_add(*level).min(6), inlines(text))],
        Piece::Text { text, .. } => vec![Block::Para(inlines(text))],
        Piece::Key { label, text: value, badge, note } => {
            let mut v = vec![bold(&text(value))];
            if let Some((b, _)) = badge {
                v.extend(plain(&format!(" ({})", text(b))));
            }
            vec![line(label, v, note)]
        }
        Piece::Facts(list) => list.iter().map(|f| line(&f.label, inlines(&f.text), &f.note)).collect(),
        Piece::Table { cols, rows } => {
            let columns = cols.iter().map(|(name, _)| table::Column { name: text(name), unit: None, extra: String::new() }).collect();
            let cells = rows.iter().map(|r| r.iter().map(|c| text(&c.text)).collect()).collect();
            return items.push(Item::Table(table::Spec { columns, cells }));
        }
        Piece::List { title, items: list, .. } => {
            let mut v = Vec::new();
            if !title.is_empty() {
                v.push(Block::Para(vec![bold(&text(title))]));
            }
            v.push(Block::List { ordered: false, start: 1, items: list.iter().map(|t| vec![Block::Para(inlines(t))]).collect() });
            v
        }
        Piece::Step { name, reference, expr, result, .. } => {
            let head = if reference.is_empty() { text(name) } else { format!("{} ({reference})", text(name)) };
            // 인쇄 계산서처럼 * → ×, / → ÷. 지수는 글이라 ^ 를 남긴다
            let body = [expr.replace('*', "×").replace('/', "÷"), text(result)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" → ");
            vec![Block::Para(vec![bold(&head)]), para(&body)]
        }
        // 그림은 문서 그림과 같은 검사(`svg_check`)를 지난 것만 싣는다
        Piece::Fig { svg, caption } => {
            let name = text(caption);
            if pad_core::regions::cite::svg_check(svg).is_ok() {
                return items.push(Item::Svg { name, svg: svg.clone() });
            }
            vec![para(&format!("{name} (그림을 싣지 못했습니다)"))]
        }
        Piece::Page => return,
        Piece::Other { alt, .. } => vec![para(alt)],
    };
    items.push(Item::Blocks(blocks));
}

/// 읽지 못하는 영역(손으로 고친 파일 등)도 문서에서 사라지지 않게 `Err` 로 이유를 돌려준다.
pub(super) fn region(spec: &calcdoc::Spec, depth: u8, items: &mut Vec<Item>) -> Result<(), String> {
    let c = calcdoc::parse(spec)?;
    let unknown = CalcDoc::unknown(&c.report);
    if unknown > 0 {
        items.push(Item::Blocks(vec![para(&format!("이 앱이 못 그리는 내용 {unknown}곳은 글로 보입니다."))]));
    }
    for p in &c.report {
        piece(p, depth, items);
    }
    let stamp: Vec<String> = [("팩", &c.pack), ("문서에 넣은 때", &c.saved_at)].iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| format!("{k} {v}")).collect();
    if !stamp.is_empty() {
        items.push(Item::Blocks(vec![para(&stamp.join(" · "))]));
    }
    Ok(())
}
