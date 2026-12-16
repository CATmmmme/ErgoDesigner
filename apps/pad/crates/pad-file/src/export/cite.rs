//! 교재 인용 영역(`cite`, 교재 팩 설계서 4-4) → 중립 항목. 화면은 간추려 보이지만 내보내기·인쇄는 전부 싣는다 — 머리(교재·장·판·인용 시각)·활용 한 줄·인용한 글·식·그림·그때 값 표·출처.
//! 출처 줄은 늘 나간다(지울 수 없다 — `pad_core::regions::cite::parse` 가 `book`·`refs` 를 요구한다). `checked` 가 아닌 출처에는 '원문 미확인'을 붙인다(선정기 영역의 '근거 확인 필요' 규칙과 같은 결).
//! 식은 글(`text`)로만 싣는다: 문서가 받은 `tex` 는 신뢰할 수 없는 글이라 .tex 로 그대로 내보내지 않는다. 그림(SVG)은 SVG→PNG 로 바꾸는 도구가 없어 .html 에만 그림으로 들어가고
//! (`<img src="data:image/svg+xml">` — 그림 안 스크립트는 안 돈다), 나머지 형식은 그림 자리표시 한 줄이다.
use super::items::{Block, Inline, Item, MathItem, plain};
use pad_core::regions::{cite, table};

fn para(s: &str) -> Block {
    Block::Para(plain(s))
}

fn bold(s: &str) -> Block {
    Block::Para(vec![Inline::Text { text: s.into(), bold: true, italic: false }])
}

fn italic(s: &str) -> Block {
    Block::Para(vec![Inline::Text { text: s.into(), bold: false, italic: true }])
}

/// 읽지 못하는 인용(손으로 고친 파일 등)도 문서에서 사라지지 않게 알아볼 줄 하나를 낸다. `Err` 는 이유 글.
pub(super) fn region(spec: &cite::Spec, depth: u8, items: &mut Vec<Item>) -> Result<(), String> {
    let c = cite::parse(spec)?;
    let mut head = vec![Block::Heading(depth.saturating_add(1).min(6), plain(&format!("교재 인용 — {} · {}", c.book.book_title, c.book.chapter_title)))];
    if !c.usage.is_empty() {
        head.push(para(&format!("활용: {}", c.usage)));
    }
    items.push(Item::Blocks(head));
    for it in &c.items {
        items.push(Item::Blocks(vec![bold(&it.title)].into_iter().chain((!it.text.is_empty()).then(|| it.text.split('\n').map(para).collect::<Vec<_>>()).into_iter().flatten()).collect()));
        for e in &it.eqs {
            items.push(Item::Math(MathItem { source: e.text.clone(), latex: None, tree: None, result: None }));
            if !e.note.is_empty() {
                items.push(Item::Blocks(vec![italic(&e.note)]));
            }
        }
        if let Some(svg) = &it.figure_svg {
            items.push(Item::Svg { name: it.title.clone(), svg: svg.clone() });
        }
    }
    if !c.values.is_empty() {
        let col = |name: &str| table::Column { name: name.into(), unit: None, extra: String::new() };
        let cells = c.values.iter().map(|v| vec![v.label.clone(), v.shown.clone(), if v.role == "in" { "입력" } else { "결과" }.to_owned()]).collect();
        items.push(Item::Blocks(vec![para("그때 값 (인용 당시 교재 화면 값 — 교재가 바뀌어도 그대로)")]));
        items.push(Item::Table(table::Spec { columns: vec![col("이름"), col("값"), col("구분")], cells }));
    }
    let mut src = vec![bold(&format!("출처: {} · {} (교재 팩 {} {}{})", c.book.book_title, c.book.chapter_title, c.book.pack, c.book.pack_version, if c.cited_at.is_empty() { String::new() } else { format!(", 인용 {}", c.cited_at) }))];
    if c.refs.is_empty() {
        src.push(para("교재가 적은 원문 출처 없음"));
    } else {
        let line = |r: &cite::Ref| {
            let mut s = r.book.clone();
            if !r.r#where.is_empty() {
                s.push_str(&format!(" — {}", r.r#where));
            }
            if !r.url.is_empty() {
                s.push_str(&format!(" <{}>", r.url));
            }
            if !r.checked {
                s.push_str(" [원문 미확인]");
            }
            if !r.note.is_empty() {
                s.push_str(&format!(" ({})", r.note));
            }
            vec![para(&s)]
        };
        src.push(Block::List { ordered: false, start: 1, items: c.refs.iter().map(line).collect() });
    }
    items.push(Item::Blocks(src));
    Ok(())
}
