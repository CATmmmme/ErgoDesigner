//! 보드 카드의 거른 모습을 내보내기에 싣는 규칙(보드 설계서 6절 4번, 9절 사용자 답 "남긴 줄은 '본 줄'로, 쓴 줄은 별표로 따로").
//! 편람·표 카드: 줄·열 칩과 한 구간(`view.rows`·`cols`·`pin`)으로 거른 상태면 "본 줄(n줄 중 m줄)" 표를 싣고 표 전체는 싣지 않는다(출처 쪽·판으로 가리킴).
//! 부품 카드: 보이는 열 × (별표한 줄 + 선정기가 고른 줄)과 조건·후보 수(조건·후보 수는 `workbench.rs`).
//! 거르기 읽기 규칙은 화면 `crates/pad-app/web/board/filters.js` 의 `tableView` 를 그대로 옮긴 것이고, 정답은 공용 사례 표 `crates/pad-app/tests/fixtures/board_filter_cases.json`
//! (JS 시험 `board_filters.test.js` 와 Rust 시험 `tests/board_r4.rs` 가 같은 표를 읽는다). 낡은 값(없는 표·열·값)은 없는 것으로 친다 — 설계서 2.4 '편람·표 거르기 읽기 규칙'.
use super::{
    Item,
    selector::{Judged, bold, bullets, grid_of, para, push},
};
use crate::board::CardInfo;
use pad_core::{SelectorSpec, UsedRow, regions::table};
use serde_json::Value as Json;
use std::collections::{BTreeSet, HashSet};

/// 부품 카드 쓴 줄 스냅숏의 표 이름(화면 `cards.js` PARTS_TABLE).
pub(super) const PARTS_TABLE: &str = "후보 형번";
/// 부품 쓴 줄의 첫 열 이름(화면 `cards.js` MODEL_COL).
const MODEL_COL: &str = "형번";

/// 영역 하나를 내보낼 때 그 영역이 든 카드의 보기 상태 + 부품 카드가 찾는 '선정기가 고른 형번'들.
pub(super) struct Ctx<'a> {
    pub info: &'a CardInfo,
    pub chosen: Vec<Chosen>,
}

/// 선정기 카드가 고른 형번 하나: 사람이 고른 것(`own`)인가 엔진 추천인가, 그 선정기 결과가 확정이 아니면 그 말(`state`).
pub(super) struct Chosen {
    pub model: String,
    pub own: bool,
    pub state: Option<&'static str>,
}

/// 선정기 결과의 유효성 글 — 확정(Complete)이 아니면 그 줄을 믿기 전에 확인해야 한다.
pub(super) fn chosen_state(v: pad_core::Validity) -> Option<&'static str> {
    match v {
        pad_core::Validity::Complete => None,
        pad_core::Validity::Stale => Some("묵은 값 — 확인 필요"),
        pad_core::Validity::Partial => Some("미완료 — 확인 필요"),
        pad_core::Validity::Unsupported => Some("지원 안 함 — 확인 필요"),
    }
}

impl Chosen {
    /// 표 맨 앞 '구분' 칸 글: `고른 줄`(사람) · `추천`(엔진) + 결과가 확정이 아니면 ` (묵은 값 — 확인 필요)`.
    fn label(&self) -> String {
        let name = if self.own { "고른 줄" } else { "추천" };
        self.state.map_or_else(|| name.to_owned(), |s| format!("{name} ({s})"))
    }
}

impl Ctx<'_> {
    fn view(&self) -> &Json {
        &self.info.view
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pin {
    None,
    Here,
    Other,
    Lost,
}

impl Pin {
    pub fn as_str(self) -> &'static str {
        match self {
            Pin::None => "none",
            Pin::Here => "here",
            Pin::Other => "other",
            Pin::Lost => "lost",
        }
    }
}

/// 표 하나를 view 대로 거른 모습(화면 `tableView` 의 `rows·hidden·cols·pin`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableView {
    /// 보일 줄 번호(표 `rows` 안 자리, 배열이 아닌 줄은 줄로 치지 않는다).
    pub rows: Vec<usize>,
    pub hidden: usize,
    /// 보일 열 번호.
    pub cols: Vec<usize>,
    pub pin: Pin,
}

/// JS `String(number)` 와 같은 글(ECMAScript Number::toString 규칙, ES2023 6.1.6.1.20): 가장 짧게 되돌려 읽히는 열 글자들과 소수점 자리 `n` 으로
/// `k ≤ n ≤ 21` 이면 정수 글, `0 < n ≤ 21` 이면 소수 글, `-6 < n ≤ 0` 이면 `0.000ddd`, 그 밖은 `d.ddde±x`. `-0` 은 "0".
pub(super) fn js_num(f: f64) -> String {
    if f.is_nan() {
        return "NaN".into();
    }
    if f.is_infinite() {
        return if f < 0.0 { "-Infinity" } else { "Infinity" }.into();
    }
    if f == 0.0 {
        return "0".into();
    }
    let sci = format!("{:e}", f.abs()); // 가장 짧은 열 글자들 + 지수: "1.5e-6"
    let (mant, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let k = digits.len() as i32;
    let n = exp.parse::<i32>().unwrap_or(0) + 1;
    let body = if k <= n && n <= 21 {
        format!("{digits}{}", "0".repeat((n - k) as usize))
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &digits[..n as usize], &digits[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{digits}", "0".repeat((-n) as usize))
    } else {
        let e = n - 1;
        let sign = if e < 0 { '-' } else { '+' };
        if k == 1 { format!("{digits}e{sign}{}", e.abs()) } else { format!("{}.{}e{sign}{}", &digits[..1], &digits[1..], e.abs()) }
    };
    if f < 0.0 { format!("-{body}") } else { body }
}

/// JS `String(v)` 와 같은 글(null·없음 = 빈 글, 수는 `js_num`).
pub(super) fn js_txt(v: Option<&Json>) -> String {
    match v {
        None | Some(Json::Null) => String::new(),
        Some(Json::String(s)) => s.clone(),
        Some(Json::Bool(b)) => b.to_string(),
        Some(Json::Number(n)) => n.as_f64().map_or_else(|| n.to_string(), js_num),
        Some(Json::Array(a)) => a.iter().map(|x| js_txt(Some(x))).collect::<Vec<_>>().join(","),
        Some(Json::Object(_)) => "[object Object]".into(),
    }
}

/// 화면 `selectorview.js txt`(쓴 줄 찾기·칸 그리기가 쓰는 글): 글·수만 글로, 그 밖(참거짓·null·목록)은 빈 글. 수는 `js_num`.
pub(super) fn cell_txt(v: Option<&Json>) -> String {
    match v {
        Some(Json::String(s)) => s.clone(),
        Some(Json::Number(n)) => n.as_f64().map_or_else(|| n.to_string(), js_num),
        _ => String::new(),
    }
}

fn arr(v: Option<&Json>) -> &[Json] {
    v.and_then(Json::as_array).map_or(&[], Vec::as_slice)
}

/// 정수인 수(JS `Number.isInteger`).
fn int_of(v: Option<&Json>) -> Option<i64> {
    v.and_then(Json::as_f64).filter(|f| f.is_finite() && f.fract() == 0.0 && f.abs() < 9e15).map(|f| f as i64)
}

fn names_of(table: &Json) -> Vec<String> {
    arr(table.get("columns")).iter().map(|c| js_txt(Some(c))).collect()
}

/// 항목 목록에서 `table === n` 인 첫 객체(JS `entryOf` — 엄격 같음이라 글 "0" 은 맞지 않는다).
fn entry_of(list: Option<&Json>, n: usize) -> Option<&Json> {
    arr(list).iter().find(|e| e.is_object() && e.get("table").is_some_and(Json::is_number) && int_of(e.get("table")) == Some(n as i64))
}

/// 저장된 열(번호 `at` · 이름 `name`)을 지금 표의 열 번호로: 번호 자리 이름이 같으면 그 번호, 아니면 같은 이름의 (아직 안 쓴) 첫 열.
fn col_index(names: &[String], at: Option<i64>, name: &str, taken: &HashSet<usize>) -> Option<usize> {
    if let Some(a) = at.filter(|a| *a >= 0).map(|a| a as usize)
        && names.get(a).is_some_and(|x| x == name)
        && !taken.contains(&a)
    {
        return Some(a);
    }
    names.iter().enumerate().position(|(i, x)| x == name && !taken.contains(&i))
}

fn values_of(table: &Json, c: usize) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for r in arr(table.get("rows")).iter().filter_map(Json::as_array) {
        let v = js_txt(r.get(c));
        if seen.insert(v.clone()) {
            out.push(v);
        }
    }
    out
}

/// 줄 거르기 항목을 지금 표에 맞춰 읽은 것: (열 번호 또는 None = 열 없음, 켠 값 또는 None = 거르지 않음).
fn row_filter(view: &Json, n: usize, table: &Json) -> (Option<usize>, Option<Vec<String>>) {
    let names = names_of(table);
    let first = (!names.is_empty()).then_some(0);
    let Some(e) = entry_of(view.get("rows"), n) else { return (first, None) };
    let Some(c) = col_index(&names, int_of(e.get("at")), &js_txt(e.get("col")), &HashSet::new()) else { return (first, None) };
    let have: HashSet<String> = values_of(table, c).into_iter().collect();
    let keep: Vec<String> = arr(e.get("keep")).iter().map(|v| js_txt(Some(v))).filter(|v| have.contains(v)).collect();
    (Some(c), (!keep.is_empty()).then_some(keep))
}

/// 보일 열 번호(저장된 짝 중 지금 표에 있는 것, 하나도 없으면 전부).
fn visible_cols(view: &Json, n: usize, table: &Json) -> Vec<usize> {
    let names = names_of(table);
    let all: Vec<usize> = (0..names.len()).collect();
    let Some(e) = entry_of(view.get("cols"), n) else { return all };
    let Some(keep) = e.get("keep").and_then(Json::as_array) else { return all };
    let at = arr(e.get("at"));
    let mut taken = HashSet::new();
    for (k, name) in keep.iter().enumerate() {
        if let Some(i) = col_index(&names, int_of(at.get(k)), &js_txt(Some(name)), &taken) {
            taken.insert(i);
        }
    }
    if taken.is_empty() { all } else { all.into_iter().filter(|i| taken.contains(i)).collect() }
}

fn same_cells(row: &[Json], cells: &[Json]) -> bool {
    row.len() == cells.len() && row.iter().zip(cells).all(|(a, b)| js_txt(Some(a)) == js_txt(Some(b)))
}

/// 고정한 줄(`view.pin`)이 표 `n` 의 몇째 줄인지: `row` 자리의 칸이 같으면 그 줄, 아니면 칸이 모두 같은 첫 줄.
fn pin_index(view: &Json, n: usize, table: &Json) -> Option<usize> {
    let p = view.get("pin").filter(|p| p.is_object())?;
    if int_of(p.get("table")) != Some(n as i64) {
        return None;
    }
    let cells = p.get("cells").and_then(Json::as_array)?;
    let rows = arr(table.get("rows"));
    let eq = |r: &Json| r.as_array().is_some_and(|r| same_cells(r, cells));
    match int_of(p.get("row")).filter(|r| *r >= 0).map(|r| r as usize) {
        Some(r) if rows.get(r).is_some_and(eq) => Some(r),
        _ => rows.iter().position(eq),
    }
}

fn pinned_table(view: &Json) -> Option<usize> {
    let p = view.get("pin").filter(|p| p.is_object())?;
    int_of(p.get("table")).filter(|t| *t >= 0).map(|t| t as usize)
}

/// 한 구간이 지금 살아 있는가: 고정한 표가 있고 그 표에서 줄을 찾음. 카드 표 전부(`tables`)를 모르면 살아 있는지 알 수 없어 다른 표를 가리지 않는다.
fn pin_live(view: &Json, tables: Option<&[&Json]>) -> bool {
    let (Some(t), Some(tables)) = (pinned_table(view), tables) else { return false };
    tables.get(t).is_some_and(|table| table.is_object() && pin_index(view, t, table).is_some())
}

/// 표 `n` 을 view 대로 거른 모습. `used` = 쓴 줄 번호(늘 보임), `tables` = 카드의 표 전부(없으면 한 구간이 다른 표를 가리지 않는다).
pub fn table_view(view: &Json, n: usize, table: &Json, used: &BTreeSet<usize>, tables: Option<&[&Json]>) -> TableView {
    let all: Vec<usize> = arr(table.get("rows")).iter().enumerate().filter(|(_, r)| r.is_array()).map(|(i, _)| i).collect();
    let (c, keep) = row_filter(view, n, table);
    let mut pin = Pin::None;
    let mut rows: Option<Vec<usize>> = None;
    if let Some(pt) = pinned_table(view) {
        if pt == n {
            match pin_index(view, n, table) {
                Some(at) => {
                    pin = Pin::Here;
                    rows = Some(all.iter().copied().filter(|i| *i == at || used.contains(i)).collect());
                }
                None => pin = Pin::Lost,
            }
        } else if pin_live(view, tables) {
            pin = Pin::Other;
            rows = Some(all.iter().copied().filter(|i| used.contains(i)).collect());
        }
    }
    let rows = rows.unwrap_or_else(|| match (&keep, c) {
        (Some(keep), Some(c)) => all
            .iter()
            .copied()
            .filter(|i| used.contains(i) || arr(table.get("rows"))[*i].as_array().is_some_and(|r| keep.contains(&js_txt(r.get(c)))))
            .collect(),
        _ => all.clone(),
    });
    TableView { hidden: all.len() - rows.len(), rows, cols: visible_cols(view, n, table), pin }
}

/// 거른 상태인가(숨은 줄·열이 있거나 한 구간이 살아 있다) — 이때만 '본 줄' 표를 싣는다.
pub fn is_filtered(tv: &TableView, ncols: usize) -> bool {
    tv.hidden > 0 || tv.cols.len() < ncols || matches!(tv.pin, Pin::Here | Pin::Other)
}

fn text_cell(row: &Json, c: usize) -> String {
    cell_txt(row.as_array().and_then(|r| r.get(c)))
}

/// '본 줄(n줄 중 m줄)' 묶음: 머리 줄 + (보일 열 × 보일 줄) 표 + 싣지 않은 것 안내. 쓴 줄이 보이는 줄에 있으면 맨 앞 '쓴 줄' 열에 ★ 를 단다.
/// 판정이 붙은 표(`judged`)는 화면처럼 판정 열·계산 열을 뒤에 붙이고, 줄별 판정 근거는 보이는 줄 몫만 싣는다(화면 `drawCardTable` — 판정 열은 열 거르기 밖).
pub(super) fn seen_items(table: &Json, tv: &TableView, used: &BTreeSet<usize>, spec_columns: Option<&[table::Column]>, judged: Option<&Judged>, items: &mut Vec<Item>) {
    let names = names_of(table);
    let total = arr(table.get("rows")).iter().filter(|r| r.is_array()).count();
    let mut head = vec![bold(&format!("본 줄({total}줄 중 {}줄)", tv.rows.len()))];
    if tv.cols.len() < names.len() {
        head.push(para(&format!("보인 열 {}개(전체 {}개)", tv.cols.len(), names.len())));
    }
    match tv.pin {
        Pin::Here => head.push(para("한 구간 — 표의 한 줄만 고정해 봅니다")),
        Pin::Other => head.push(para("한 구간 — 다른 표의 한 줄을 고정해 이 표는 쓴 줄만 봅니다")),
        _ => {}
    }
    push(items, head);
    let star = tv.rows.iter().any(|i| used.contains(i));
    let mut columns: Vec<String> = if star { vec!["쓴 줄".into()] } else { Vec::new() };
    columns.extend(tv.cols.iter().map(|i| names[*i].clone()));
    if let Some(j) = judged {
        columns.extend(j.columns.iter().cloned());
    }
    let source = arr(table.get("rows"));
    let mut notes = Vec::new();
    let rows: Vec<Vec<String>> = tv
        .rows
        .iter()
        .map(|r| {
            let mut cells: Vec<String> = if star { vec![if used.contains(r) { "★".into() } else { String::new() }] } else { Vec::new() };
            let first = cells.len();
            cells.extend(tv.cols.iter().map(|c| text_cell(&source[*r], *c)));
            if let Some(j) = judged {
                if let Some(d) = j.detail.get(*r).filter(|d| !d.is_empty()) {
                    notes.push(format!("{}: {d}", cells.get(first).cloned().unwrap_or_default()));
                }
                cells.extend(j.cells.get(*r).cloned().unwrap_or_default());
            }
            cells
        })
        .collect();
    if !rows.is_empty() && let Some(mut grid) = grid_of(columns, rows) {
        // 표 영역(`spec_columns`)은 열 단위를 그대로 지닌다 — 맨 앞 '쓴 줄' 열이 끼면 한 칸 밀린다.
        if let Some(src) = spec_columns {
            let shift = usize::from(star);
            for (k, c) in tv.cols.iter().enumerate() {
                if let (Some(dst), Some(from)) = (grid.columns.get_mut(shift + k), src.get(*c)) {
                    *dst = from.clone();
                }
            }
        }
        items.push(Item::Table(grid));
    }
    push(items, if notes.is_empty() { Vec::new() } else { vec![bullets(notes)] }); // 줄 판정의 세 갈래·근거(R0737 1b) — 보이는 줄 몫만
    // 안내는 실제로 뺀 것에 맞춘다: 줄을 뺐으면 줄, 열만 숨겼으면 열(결함 찾기 1회차 7).
    let mut dropped = Vec::new();
    if tv.hidden > 0 {
        dropped.push(format!("표 전체 {total}줄은 싣지 않았습니다 — 출처 쪽은 근거 목록에, 전체 표는 판의 카드에 있습니다"));
    }
    if tv.cols.len() < names.len() {
        dropped.push(format!("숨긴 열 {}개는 싣지 않았습니다 — 전체 열은 판의 카드에 있습니다", names.len() - tv.cols.len()));
    }
    for d in dropped {
        push(items, vec![para(&d)]);
    }
}

/// 표 카드(표 영역 하나)의 거른 모습. 거르지 않은 상태면 None(표 전체를 지금처럼 싣는다).
pub(super) fn table_card_items(spec: &table::Spec, view: &Json, items: &mut Vec<Item>) -> bool {
    let table = serde_json::json!({
        "columns": spec.columns.iter().map(|c| c.name.clone()).collect::<Vec<_>>(),
        "rows": spec.cells,
    });
    let tv = table_view(view, 0, &table, &BTreeSet::new(), None);
    if !is_filtered(&tv, spec.columns.len()) {
        return false;
    }
    seen_items(&table, &tv, &BTreeSet::new(), Some(&spec.columns), None, items);
    true
}

// ---------------------------------------------------------------------------------------------------------------------
// 부품 카드

/// 도구 목록에서 이 도구의 부품 열(화면 `partsColumns`): 도구 facets 차례의 (키, 이름 [단위]) — 화면이 별표 스냅숏 열 이름으로 쓴 글과 같다.
fn facet_labels(tools: &[Json], tool_id: &str) -> Vec<(String, String)> {
    let facets = tools.iter().find(|t| t.get("id").and_then(Json::as_str) == Some(tool_id)).and_then(|t| t.get("workbench")).and_then(|w| w.get("facets"));
    arr(facets)
        .iter()
        .filter_map(|f| {
            let key = f.get("key").and_then(Json::as_str)?;
            let label = f.get("label").and_then(Json::as_str).filter(|l| !l.is_empty()).unwrap_or(key);
            let unit = f.get("unit").and_then(Json::as_str).filter(|u| !u.is_empty());
            Some((key.to_owned(), unit.map_or_else(|| label.to_owned(), |u| format!("{label} {u}"))))
        })
        .collect()
}

/// 부품 쓴 줄(별표) 스냅숏인가.
pub(super) fn is_parts_row(u: &UsedRow) -> bool {
    u.table == PARTS_TABLE && !u.cells.is_empty()
}

/// 보일 열 이름들(화면 `partsVisible`): `view.cols`(attrs 키)가 있으면 그 키의 이름, 스냅숏 열에 하나도 없으면 전부.
fn visible_labels(view: &Json, labels: &[(String, String)], snapshot_cols: &[String]) -> Vec<String> {
    let want: Vec<String> = arr(view.get("cols"))
        .iter()
        .filter_map(Json::as_str)
        .map(|k| labels.iter().find(|(key, _)| key == k).map_or_else(|| k.to_owned(), |(_, l)| l.clone()))
        .filter(|l| snapshot_cols.contains(l))
        .collect();
    if want.is_empty() { snapshot_cols.to_vec() } else { snapshot_cols.iter().filter(|c| want.contains(c)).cloned().collect() }
}

/// 부품 카드 표: 보이는 열 × (별표한 줄 + 선정기가 고른 줄). 별표 스냅숏이 부품 줄이 아니면(`rest`) 호출한 쪽이 지금처럼 '쓴 값' 으로 싣는다.
pub(super) fn parts_items(spec: &SelectorSpec, used: &[&UsedRow], ctx: &Ctx, tools: &[Json], items: &mut Vec<Item>) {
    let starred: Vec<&UsedRow> = {
        let mut seen = HashSet::new();
        used.iter().copied().filter(|u| is_parts_row(u) && seen.insert(u.cells[0].clone())).collect()
    };
    let chosen: Vec<&Chosen> = ctx.chosen.iter().filter(|m| !m.model.is_empty()).collect();
    if starred.is_empty() && chosen.is_empty() {
        return;
    }
    // 별표 스냅숏이 가진 열(첫 열 형번 빼고, 처음 나온 차례) — 화면이 별표할 때 모든 열을 담는다.
    let mut snapshot_cols: Vec<String> = Vec::new();
    for u in &starred {
        for name in u.columns.iter().skip(1) {
            if !snapshot_cols.contains(name) {
                snapshot_cols.push(name.clone());
            }
        }
    }
    let visible = visible_labels(ctx.view(), &facet_labels(tools, &spec.tool_id), &snapshot_cols);
    let mut head = vec![bold("부품 표 — 쓴 줄(★)과 선정기의 고른 줄·추천")];
    if visible.len() < snapshot_cols.len() {
        head.push(para(&format!("보인 열 {}개(전체 {}개)", visible.len(), snapshot_cols.len())));
    }
    push(items, head);
    let mut columns = vec!["구분".to_owned(), MODEL_COL.to_owned()];
    columns.extend(visible.iter().cloned());
    let mut rows: Vec<Vec<String>> = Vec::new();
    for u in &starred {
        let model = &u.cells[0];
        let mut mark = "★ 쓴 줄".to_owned();
        if let Some(c) = chosen.iter().find(|c| &c.model == model) {
            mark.push_str(&format!(" · {}", c.label()));
        }
        let mut row = vec![mark, model.clone()];
        for name in &visible {
            let at = u.columns.iter().position(|c| c == name);
            row.push(at.and_then(|k| u.cells.get(k)).filter(|c| !c.is_empty()).cloned().unwrap_or_else(|| "–".into()));
        }
        rows.push(row);
    }
    let mut valueless = false;
    for c in chosen.iter().filter(|c| !starred.iter().any(|u| u.cells[0] == c.model)) {
        valueless = true;
        let mut row = vec![c.label(), c.model.clone()];
        row.extend(visible.iter().map(|_| "–".to_owned()));
        rows.push(row);
    }
    items.extend(grid_of(columns, rows).map(Item::Table));
    if valueless {
        push(items, vec![para("고른 줄·추천의 값은 별표하지 않아 싣지 않았습니다 — 판의 부품 카드에서 별표하면 그때의 값이 증빙으로 남습니다")]);
    }
}
