//! 내보내기(W7-8 P5-EX2): 문서 → docx·LaTeX·Markdown·HTML 글/바이트, 표 → CSV, 문서+자산 → `.odpadz`(zip, 판 파일은 `.odboardz`).
//! 문서를 먼저 중립 항목 목록(`items`)으로 바꾸고 네 형식이 그 목록 하나에서 나온다. 계산하지 않는다 — 결과 글은 호출자가 `Input::result` 로 준다.
//! 판(보드) 문서는 호출자가 `board::reading_order` 사본을 넘긴다 — 거른 카드의 '본 줄'·쓴 줄 별·부품 카드 표는 `boardview` 가 싣는다(보드 설계서 6절).
//! 파일을 쓰지 않는다(`to_odpadz` 의 읽기만 예외). 파일로 쓰기는 호출자가 `xlsx::save` 꼴로 한다.
mod boardview;
mod calcdoc;
mod cite;
mod docx;
mod html;
mod items;
mod mathtree;
mod md;
mod selector;
mod tex;
mod workbench;

pub use docx::to_docx;
pub use html::to_html;
pub use boardview::{Pin, TableView, table_view};
pub use items::{Block, Inline, Item, MathItem, items, items_json, region_items};
pub use mathtree::M;
pub use selector::{SelectorOut, error_out, marked_rows, hide_explain, screen_calc_cell, selector_report};
pub use md::to_markdown;
pub use tex::to_latex;

use crate::{assets, csvio, xlsx};
use pad_core::{Document, regions::table};
use std::{io::{Cursor, Write}, path::Path};
use zip::{ZipWriter, write::SimpleFileOptions};

/// 내보내기 입력. `result` 는 영역 id → 화면에 보이는 결과 글(없으면 None). `title` 은 문서 제목 줄이자 그림 폴더 이름(`<title>.assets/<id>`) —
/// 그림 링크가 풀리게 하려면 호출자가 문서 파일 이름(확장자 뺀)을 준다.
/// `selector` 는 셀렉터 영역 id → 그 영역의 계산 결과 보고(`selector_report(&평가 값)`). 카드·항목 표는 문서에 저장되지 않고 계산 때마다 엔진이 주므로 호출자가 건넨다(R0685).
pub struct Input<'a> {
    pub doc: &'a Document,
    pub result: &'a dyn Fn(&str) -> Option<String>,
    pub selector: &'a dyn Fn(&str) -> Option<SelectorOut>,
    /// 셀렉터 엔진의 도구 목록(`SelectorEngine::tool_list`: `[{id, title, maker, inputs:[{key, label}]}]`) — 도구 이름·핀 이름표용. 모르면 빈 목록(도구 id 와 핀 이름으로 낸다).
    pub tools: &'a [serde_json::Value],
    pub title: &'a str,
}

/// 옮기지 못한 영역(종류 이름은 `pad_core::regions::name`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    pub region: String,
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Export {
    pub bytes: Vec<u8>,
    pub skipped: Vec<Skipped>,
}

/// XML·HTML 글 escape: `&` `<` `>` `"`, XML 1.0 에 못 넣는 제어 문자는 뺀다.
pub(crate) fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\t' | '\n' | '\r' => o.push(c),
            c if c < ' ' || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => o.push(c),
        }
    }
    o
}

/// 표 열 머리 글: 단위가 있으면 `이름 (단위)`.
pub(crate) fn header(c: &table::Column) -> String {
    match c.unit.as_deref().map(str::trim).filter(|u| !u.is_empty()) {
        Some(u) => format!("{} ({u})", c.name),
        None => c.name.clone(),
    }
}

/// 그림이 가리키는 폴더 안 경로 `<title>.assets/<id>`(제목의 경로·태그 글자는 `_`). 보드 문서는 판의 그림 폴더 이름 `<title>.odboard.assets/<id>` 를 가리킨다 —
/// 같은 이름 계산서(`<title>.odpad`)의 `<title>.assets` 에 섞이지 않고, 판 곁에 내보내면 판 자신의 그림을 그대로 가리킨다(`assets::copy_assets` 도 같은 이름으로 옮긴다).
pub(crate) fn asset_path(input: &Input, id: &str) -> String {
    let dir: String = input.title.chars().map(|c| if matches!(c, '/' | '\\' | '<' | '>' | '\n' | '\r') { '_' } else { c }).collect();
    let board = if input.doc.board.is_empty() { "" } else { ".odboard" };
    format!("{dir}{board}.assets/{id}")
}

pub(crate) fn zip_of(entries: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    let opt = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in entries {
        w.start_file(name.as_str(), opt).map_err(|e| e.to_string())?;
        w.write_all(bytes).map_err(|e| e.to_string())?;
    }
    Ok(w.finish().map_err(|e| e.to_string())?.into_inner())
}

/// 표 → csv. 1행 이름, 단위가 하나라도 있으면 2행 단위(`xlsx::to_table` 의 반대). 열이 없으면 빈 바이트.
pub fn table_csv(spec: &table::Spec) -> Result<Vec<u8>, String> {
    spec.check()?;
    if spec.columns.is_empty() {
        return Ok(Vec::new());
    }
    let mut rows = vec![spec.columns.iter().map(|c| c.name.clone()).collect::<Vec<_>>()];
    if spec.columns.iter().any(|c| c.unit.as_deref().is_some_and(|u| !u.is_empty())) {
        rows.push(spec.columns.iter().map(|c| c.unit.clone().unwrap_or_default()).collect());
    }
    rows.extend(spec.cells.iter().cloned());
    Ok(csvio::write_rows(&rows))
}

/// 표 → csv, 보이는 값으로(W7-8 잇기): `columns` 는 표 영역 결과의 열별 평가(`xlsx::shown_values` 와 같다). `=` 식 칸은 계산 결과로 쓰고 나머지 칸은 입력한 글 그대로 둔다.
/// 식 칸의 글 결과는 패드 글 상수(`"ab"`)로 써서 입력 글 칸과 같은 모양이다 — 되읽히고, `=`·`+`·`-`·`@` 로 시작하는 글이 Excel 수식으로 읽히지 않는다(`"` 로 시작).
/// 되읽기(`csv_to_table`): 수 칸·글 칸은 같은 값으로 읽힌다(식 칸은 값이 된다). 참거짓·오류 결과 칸(맨 글)과, 단위가 없는 표의 첫 자료 행이 모두 글인 경우(단위 줄로 읽힘)는 같은 표가 아니다.
/// 식 칸인데 평가가 없으면(계산을 끈 구역 등) 식 원문이 그대로 나가지 않도록 거절한다.
pub fn table_csv_shown(spec: &table::Spec, columns: Option<&[pad_core::Evaluation]>) -> Result<Vec<u8>, String> {
    let is_formula = |text: &str| text.trim_start().starts_with('=');
    let evaluated = |r: usize, c: usize| columns.and_then(|cols| cols.get(c)).and_then(|col| col.cells.as_deref()?.get(r)).is_some();
    if spec.cells.iter().enumerate().any(|(r, row)| row.iter().enumerate().any(|(c, t)| is_formula(t) && !evaluated(r, c))) {
        return Err("계산하지 않은 식 칸이 있습니다 — 계산이 꺼진 구역의 표입니다. 계산을 켠 뒤 내보내세요".into()); // [AI 제안 2026-11-20] 문구
    }
    let values = xlsx::shown_values(spec, columns);
    let mut shown = spec.clone();
    for (r, row) in shown.cells.iter_mut().enumerate() {
        for (c, text) in row.iter_mut().enumerate() {
            if is_formula(text) {
                *text = match &values[r][c] {
                    xlsx::Value::Text(s) => pad_parse::print(&pad_parse::Source::Fragment(pad_parse::Expr::Str(s.clone()))),
                    other => other.text(),
                };
            }
        }
    }
    table_csv(&shown)
}

/// 저장된 `.odpad` 파일 바이트 + 문서가 가리키는 자산만 묶은 zip(`.odpadz`, design-plan 2절).
/// 항목 이름은 `<문서 파일 이름>`·`<이름>.assets/<id>`. 가리키는 자산이 없거나 손상됐으면 오류(조용히 빼지 않는다).
pub fn to_odpadz(odpad: &Path) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(odpad).map_err(|e| e.to_string())?;
    let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
    let (doc, _) = crate::from_str(text).map_err(|e| e.to_string())?;
    let file = odpad.file_name().and_then(|n| n.to_str()).ok_or("문서 파일 이름이 올바르지 않습니다")?.to_string();
    let dir = assets::dir_of(odpad);
    let dir = dir.file_name().and_then(|n| n.to_str()).ok_or("자산 폴더 이름이 올바르지 않습니다")?.to_string();
    let mut entries = vec![(file, bytes)];
    for id in assets::referenced(&doc) {
        let data = assets::read(odpad, &id).map_err(|e| format!("자산 {id}: {e}"))?;
        entries.push((format!("{dir}/{id}"), data));
    }
    zip_of(&entries)
}
