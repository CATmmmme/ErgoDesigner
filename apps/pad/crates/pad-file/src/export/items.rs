//! 문서 → 중립 항목 목록. 네 형식(md·tex·html·docx)은 이 목록 하나에서 나온다.
//! 글 영역의 ProseMirror 노드·표시 이름은 `crates/pad-app/web/textmodel.js` 스키마: paragraph·heading{level}·bullet_list·ordered_list{order}·list_item·math_inline{latex}·text(marks strong·em).
use super::{
    Input, Skipped, boardview,
    mathtree::{self, M},
    selector,
};
use crate::board::{self, CardInfo};
use std::collections::HashMap;
use pad_core::{Region, RegionBody, Section, regions, regions::image, regions::table};
use pad_parse::{Kind, parse, to_latex};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub enum Inline {
    Text { text: String, bold: bool, italic: bool },
    /// 글 안 수식: 편집기가 쥔 LaTeX(표준 명령으로 바꾼 것)와, 부분집합 안이면 수식 나무.
    Math { latex: String, tree: Option<M> },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Para(Vec<Inline>),
    /// 단계 1~6.
    Heading(u8, Vec<Inline>),
    List { ordered: bool, start: u64, items: Vec<Vec<Block>> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct MathItem {
    /// 선형 글 원문(파싱이 안 되면 이것을 코드 글꼴로 낸다).
    pub source: String,
    pub latex: Option<String>,
    pub tree: Option<M>,
    pub result: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Blocks(Vec<Block>),
    Math(MathItem),
    /// 열이 하나 이상인 표.
    Table(table::Spec),
    Figure { id: String, name: String },
    /// 교재 인용의 그림(SVG 글, `pad_core::regions::cite::svg_check` 를 통과한 것). .html 만 그림으로 싣고 나머지는 자리표시 한 줄이다(`export/cite.rs`).
    Svg { name: String, svg: String },
}

pub fn plain(text: &str) -> Vec<Inline> {
    vec![Inline::Text { text: text.into(), bold: false, italic: false }]
}

fn note(text: &str) -> Item {
    Item::Blocks(vec![Block::Para(plain(text))])
}

pub fn items(input: &Input) -> (Vec<Item>, Vec<Skipped>) {
    let (mut items, mut skipped) = (Vec::new(), Vec::new());
    // 판(보드)이면 영역이 든 카드의 보기 상태(거르기·열)를 읽는다 — 문서(보드 없음)는 빈 표라 지금 그대로다(보드 설계서 6절).
    let cards = board::region_cards(input.doc);
    walk(&input.doc.sections, 1, input, &cards, &mut items, &mut skipped);
    (items, skipped)
}

/// 영역마다의 항목(영역 id, 그 영역이 낸 항목들) — `items` 와 같은 길(`region`)로, 문서 순서 그대로. 인쇄(PDF)가 판의 영역을 내보내기와 같은 모습으로 그리려고 쓴다(결함 찾기 1회차 2).
/// 구역 제목은 싣지 않는다(영역 몫이 아니다) — 인쇄는 제목을 따로 낸다.
pub fn region_items(input: &Input) -> Vec<(String, Vec<Item>)> {
    fn each(sections: &[Section], depth: u8, input: &Input, cards: &HashMap<String, CardInfo>, out: &mut Vec<(String, Vec<Item>)>) {
        for s in sections {
            for r in &s.regions {
                let (mut items, mut skipped) = (Vec::new(), Vec::new());
                region(r, depth, input, cards, &mut items, &mut skipped);
                out.push((r.id.clone(), items));
            }
            each(&s.children, depth.saturating_add(1), input, cards, out);
        }
    }
    let cards = board::region_cards(input.doc);
    let mut out = Vec::new();
    each(&input.doc.sections, 1, input, &cards, &mut out);
    out
}

/// 항목을 인쇄 화면(`print.js drawBoardItems`)이 그대로 그리는 JSON 으로: `{t: "blocks"|"table"|"math"|"figure"|"svg", …}`. 글 조각은 `{text, bold, italic}`, 글 속 수식은 `{math: latex}`.
pub fn items_json(items: &[Item]) -> Value {
    use serde_json::json;
    fn inl(v: &[Inline]) -> Value {
        Value::Array(v.iter().map(|i| match i {
            Inline::Text { text, bold, italic } => json!({ "text": text, "bold": bold, "italic": italic }),
            Inline::Math { latex, .. } => json!({ "math": latex }),
        }).collect())
    }
    fn block(b: &Block) -> Value {
        match b {
            Block::Para(v) => json!({ "t": "p", "inl": inl(v) }),
            Block::Heading(level, v) => json!({ "t": "h", "level": level, "inl": inl(v) }),
            Block::List { ordered, start, items } => json!({ "t": "list", "ordered": ordered, "start": start, "items": items.iter().map(|i| i.iter().map(block).collect::<Vec<_>>()).collect::<Vec<_>>() }),
        }
    }
    Value::Array(items.iter().map(|i| match i {
        Item::Blocks(b) => json!({ "t": "blocks", "blocks": b.iter().map(block).collect::<Vec<_>>() }),
        Item::Math(m) => json!({ "t": "math", "source": m.source, "result": m.result }),
        Item::Table(t) => json!({ "t": "table", "columns": t.columns.iter().map(|c| json!({ "name": c.name, "unit": c.unit, "header": super::header(c) })).collect::<Vec<_>>(), "cells": t.cells }),
        Item::Figure { name, .. } => json!({ "t": "figure", "name": name }),
        Item::Svg { name, svg } => json!({ "t": "svg", "name": name, "svg": svg }),
    }).collect())
}

fn walk(sections: &[Section], depth: u8, input: &Input, cards: &HashMap<String, CardInfo>, items: &mut Vec<Item>, skipped: &mut Vec<Skipped>) {
    for s in sections {
        if let Some(n) = s.name.as_deref().filter(|n| !n.is_empty()) {
            items.push(Item::Blocks(vec![Block::Heading(depth.min(6), plain(n))]));
        }
        for r in &s.regions {
            region(r, depth, input, cards, items, skipped);
        }
        walk(&s.children, depth.saturating_add(1), input, cards, items, skipped);
    }
}

/// 부품 카드로 `pick` 선을 긋는 선정기 카드가 고른 형번들: 사람이 고른 것(`selection.model`, `own`), 없으면 엔진이 고른 것(보고 `model`) — 화면 `chosenModel` 과 같다.
/// 내보내기는 둘을 가른다(사람이 고른 것은 '고른 줄', 엔진 것은 '추천') — 화면 선정기 카드가 '고른 것'·'추천' 으로 가르는 것과 같다. 선정기 결과가 묵은 값·미완료면 그 줄에 `state` 로 남긴다.
fn chosen_models(info: &CardInfo, input: &Input) -> Vec<boardview::Chosen> {
    let mut out: Vec<boardview::Chosen> = Vec::new();
    for id in &info.pick_from {
        let own = input.doc.sections.iter().find_map(|s| find_selector(s, id)).and_then(|spec| serde_json::from_str::<Value>(&spec.selection).ok()).and_then(|v| v.get("model").and_then(Value::as_str).filter(|m| !m.is_empty()).map(str::to_owned));
        let result = (input.selector)(id);
        let state = result.as_ref().and_then(|o| boardview::chosen_state(o.validity));
        let engine = || result.as_ref().and_then(|o| o.report.get("model").and_then(Value::as_str).filter(|m| !m.is_empty()).map(str::to_owned));
        let (model, by_user) = match own {
            Some(m) => (Some(m), true),
            None => (engine(), false),
        };
        if let Some(model) = model
            && !out.iter().any(|c| c.model == model)
        {
            out.push(boardview::Chosen { model, own: by_user, state });
        }
    }
    out
}

fn find_selector<'a>(s: &'a Section, id: &str) -> Option<&'a pad_core::SelectorSpec> {
    s.regions.iter().find_map(|r| match &r.body {
        RegionBody::Selector(spec) if r.id == id => Some(spec),
        _ => None,
    }).or_else(|| s.children.iter().find_map(|c| find_selector(c, id)))
}

/// `depth` 는 영역이 든 구역의 제목 단계(카드 제목은 그 아래 단계로 낸다).
fn region(r: &Region, depth: u8, input: &Input, cards: &HashMap<String, CardInfo>, items: &mut Vec<Item>, skipped: &mut Vec<Skipped>) {
    fn miss(r: &Region, kind: &str, items: &mut Vec<Item>, skipped: &mut Vec<Skipped>) {
        skipped.push(Skipped { region: r.id.clone(), kind: kind.into() });
        items.push(note(&format!("[옮기지 못한 영역: {kind}]")));
    }
    match &r.body {
        RegionBody::Text(body) => match text_blocks(body) {
            Some(b) if b.is_empty() => {}
            Some(b) => items.push(Item::Blocks(b)),
            None => miss(r, "text", items, skipped),
        },
        RegionBody::Math { source } if source.trim().is_empty() => {}
        RegionBody::Math { source } => items.push(Item::Math(math(source, (input.result)(&r.id)))),
        RegionBody::Table(spec) if spec.columns.is_empty() => items.push(note("[빈 표]")),
        RegionBody::Table(spec) => {
            // 판의 표 카드를 칩으로 거른 상태면 '본 줄' 만 싣는다(표 전체는 안 싣는다) — 거르지 않았으면 지금처럼 표 전체.
            let seen = cards.get(&r.id).filter(|c| c.kind == "table").is_some_and(|c| boardview::table_card_items(spec, &c.view, items));
            if !seen {
                items.push(Item::Table(spec.clone()));
            }
        }
        RegionBody::Image(spec) => match image::string(spec, "asset_id").ok().flatten() {
            Some(id) => {
                let name = image::string(spec, "alt").ok().flatten().filter(|a| !a.is_empty()).unwrap_or_else(|| r.id.clone());
                items.push(Item::Figure { id, name });
            }
            None => miss(r, "image", items, skipped),
        },
        // 셀렉터: 카드·항목 표는 문서에 없고 계산 결과(엔진 응답 보고)에 있다. 결과가 없으면(팩 없음·계산 오류·계산 끔) 알아볼 수 있는 한 줄과 `skipped` 로 남긴다.
        RegionBody::Selector(spec) => {
            let ctx = cards.get(&r.id).map(|info| boardview::Ctx { info, chosen: if info.kind == "parts" { chosen_models(info, input) } else { Vec::new() } });
            // 판 문서는 화면에 보이는 것을 더 옮긴다 — 그림·입력·작업대 빈 상태·오류 글·화면과 같은 숫자 서식(결함 찾기 2회차). 판이 아닌 문서는 출력이 예전 그대로다.
            let full = !input.doc.board.is_empty();
            match (input.selector)(&r.id) {
                Some(out) => {
                    if selector::is_error_out(&out) {
                        skipped.push(Skipped { region: r.id.clone(), kind: "selector".into() });
                    }
                    selector::region(spec, &out, (input.result)(&r.id).as_deref(), input.tools, depth, ctx.as_ref(), full, items);
                }
                None => {
                    skipped.push(Skipped { region: r.id.clone(), kind: "selector".into() });
                    if !selector::without_result(spec, input.tools, ctx.as_ref(), full, items) {
                        items.push(note(&format!("[옮기지 못한 영역: selector({}) — 계산 결과가 없습니다]", spec.tool_id)));
                    }
                }
            }
        }
        RegionBody::Cite(spec) => {
            if let Err(why) = super::cite::region(spec, depth, items) {
                miss(r, "cite", items, skipped);
                items.push(note(&format!("(읽을 수 없는 인용: {why})")));
            }
        }
        RegionBody::LmCalc(spec) => {
            if let Err(why) = super::lmcalc::region(spec, depth, items) {
                miss(r, "lmcalc", items, skipped);
                items.push(note(&format!("(읽을 수 없는 LM 계산 요약: {why})")));
            }
        }
        other => miss(r, regions::name(other), items, skipped),
    }
}

fn math(source: &str, result: Option<String>) -> MathItem {
    let parsed = parse(source, Kind::Statement).or_else(|_| parse(source, Kind::Fragment)).ok();
    // is_unit 은 단위 표 해소(pad-core 몫)라 모른다 — 단위도 이탤릭으로 나온다.
    let latex = parsed.as_ref().and_then(|s| to_latex(s, &|_| false).ok()).map(|t| mathtree::standard_latex(&t));
    let tree = parsed.as_ref().and_then(mathtree::of_source);
    MathItem { source: source.into(), latex, tree, result }
}

/// 글 영역 body(ProseMirror JSON 원문) → 블록. JSON 이 아니면 None.
fn text_blocks(body: &str) -> Option<Vec<Block>> {
    if body.trim().is_empty() {
        return Some(Vec::new());
    }
    let mut out = Vec::new();
    blocks(&serde_json::from_str::<Value>(body).ok()?, &mut out);
    Some(out)
}

fn children(node: &Value) -> &[Value] {
    node.get("content").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn blocks(node: &Value, out: &mut Vec<Block>) {
    let kids = children(node);
    let attr = |k: &str| node.get("attrs").and_then(|a| a.get(k)).and_then(Value::as_u64);
    match node.get("type").and_then(Value::as_str) {
        Some("paragraph") => out.push(Block::Para(inlines(kids))),
        Some("heading") => out.push(Block::Heading(attr("level").unwrap_or(1).clamp(1, 6) as u8, inlines(kids))),
        Some(t @ ("bullet_list" | "ordered_list")) => out.push(Block::List {
            ordered: t == "ordered_list",
            start: attr("order").unwrap_or(1),
            items: kids
                .iter()
                .map(|li| {
                    let mut v = Vec::new();
                    children(li).iter().for_each(|c| blocks(c, &mut v));
                    v
                })
                .collect(),
        }),
        // doc·모르는 상자: 안의 블록만 낸다.
        _ => kids.iter().for_each(|k| blocks(k, out)),
    }
}

fn inlines(kids: &[Value]) -> Vec<Inline> {
    let mut out = Vec::new();
    for k in kids {
        match k.get("type").and_then(Value::as_str) {
            Some("text") => {
                let has = |m: &str| {
                    k.get("marks").and_then(Value::as_array).is_some_and(|ms| ms.iter().any(|x| x.get("type").and_then(Value::as_str) == Some(m)))
                };
                let text = k.get("text").and_then(Value::as_str).unwrap_or_default();
                out.push(Inline::Text { text: text.into(), bold: has("strong"), italic: has("em") });
            }
            Some("math_inline") => {
                let latex = k.get("attrs").and_then(|a| a.get("latex")).and_then(Value::as_str).unwrap_or_default();
                out.push(Inline::Math { latex: mathtree::standard_latex(latex), tree: mathtree::of_latex(latex) });
            }
            Some("hard_break") => out.extend(plain(" ")),
            _ => {}
        }
    }
    out
}
