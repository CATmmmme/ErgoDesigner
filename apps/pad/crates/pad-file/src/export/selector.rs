//! 셀렉터 영역 → 중립 항목(R0685). 엔진 응답 보고(`report`)가 문서에 저장돼 있지 않고 계산할 때마다 `Value::Record` 의 `report_json` 으로 오므로,
//! 호출자가 `Input::selector` 로 영역 결과를 준다(`selector_report`). 낱말·순서는 화면 `crates/pad-app/web/selectorview.js` 의 `drawCard`·`drawTable`·`drawNotes` 를 따른다.
//! 계산하지 않는다 — 보고의 글·값을 그대로 옮긴다. 카드 키는 바꾸지 않는다. 표는 자르지 않고 다 옮긴다(상한 검사 `table::Spec::check` 를 부르지 않는다).
//! 증빙(R0685): 영역이 저장한 선정 이유 `reason` 은 카드 머리(도구 영역은 띠) 바로 아래 한 줄로, 쓴 줄 `used`(저장 당시 값의 스냅숏)는 '쓴 값' 묶음으로 나간다.
//! `used` 가 가리키는 카드 표는 본문에서 전체를 다시 내지 않고 줄 수만 밝히며, 지금 팩의 같은 표에 그 줄이 없으면 '[확인 필요]' 를 붙인다.
use super::{Block, Inline, Item, boardview::{self, Ctx}, items::plain, workbench};
use pad_core::{SelectorSpec, UsedRow, Validity, Value, regions::table};
use serde_json::Value as Json;

/// 영역 결과에서 꺼낸 셀렉터 보고: 판정 이름표·validity·엔진 응답 JSON 전체.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectorOut {
    pub validity: Validity,
    pub verdict_label: Option<String>,
    pub report: Json,
}

/// 팩 결과 설명 숨기기 표지(R0749): 보고서 JSON 한 키. 숨기는 일은 그리는 단계뿐이라 값·판정·단위·주의는 그대로 두고, 이 표지가 있으면 그리는 쪽이 설명 글을 건너뛴다.
/// 숨기는 것 넷 — ① `[AI 제안]` 표지·해석 글 ② 가정 줄 ③ 출처·근거 글(항목 표 출처 열·카드 근거 목록) ④ 계산 사유·풀이 글(보고 notes 중 사유 글·계산 근거·호환 절 근거 글 — 보고 notes 의 경고·판정 글은 `is_warning_note` 로 가려 남기고, 줄별 판정 근거 `mark_notes` 는 '판정 못 함' 사유라 남긴다). 화면 `selectorview.js` 의 `explain` 과 같은 경계다.
const HIDDEN_KEY: &str = "explain_hidden";

/// 보고서에 '설명 숨김' 표지를 단다(객체가 아니면 아무것도 안 한다). 내용은 지우지 않는다.
pub fn hide_explain(report: &mut Json) {
    if let Some(o) = report.as_object_mut() {
        o.insert(HIDDEN_KEY.into(), Json::Bool(true));
    }
}

fn hidden(report: &Json) -> bool {
    report.get(HIDDEN_KEY) == Some(&Json::Bool(true))
}

/// 보고 notes 의 경고·판정 줄 가르기(R0749 결함 찾기 1회차 1). notes 에는 사유 글과 경고·판정 글이 섞여 나오고, 숨겨도 경고·판정 글(판정을 못 했다·확정하지 않았다·범위 밖·적용 한계 …)은 남아야 한다.
/// 낱말 목록은 선정기 `rust/pack-*` 의 notes 문장 240건(중복 뺀 값, 회사 전용 팩 제외)을 훑어 정했다. 헷갈리는 글은 경고로 본다. `[AI 제안]` 해석 글은 늘 숨기는 쪽이다.
/// 화면 `selectorview.js` 의 `WARN_WORDS` 와 같은 목록이어야 한다 — 시험(`explain_toggle.test.js`)이 두 목록을 맞대어 본다.
const WARN_WORDS: &[&str] = &[
    "판정 안 함", "판정 못", "판정 불가", "판정 보류", "판정 불성립", "판정은 하지", "판정하지", "판정에서 제외", "적합 판정 없", "적합 판정에서", "적합 판정이 아", "적합을 확정", "확정하지", "확정 후보", "확정 보류",
    "확정 못", "확정이 아", "미확정", "미확인", "미평가", "미입력", "미검사", "확인 불가", "확인 필요", "확인할 것", "확인 전", "확인하지", "검토 필요", "검토를 하지", "경고", "주의", "밖이", "밖입니다", "밖 입력",
    "밖 사용", "범위 밖", "검사하지 않", "적용 한계", "적용되지 않", "적용하지 않", "계산하지 않", "반영하지 않", "보장하지", "보장이 아", "보장 아", "넘는다", "넘어", "초과", "불성립", "불확실", "탈락", "후보가 없",
    "제외했", "제외한", "바람직하지", "보류", "추측하지", "못했", "불가", "아닙니다", "아니다", "넘고", "바꾸세요", "관행값", "구하지 않", "넣지 않았", "권장", "필요하다", "칸이 없다", "를 검토", "커질 수 있",
    "참고로만", "참고로 표시", "좁히세요", "도면으로", "지 확인", "미정", "확인되지 않", "뜻하지 않", "선정하지 않", "보증 아님", "보증이 아", "보증하지", "만 적용", "주십시오", "제한입니다", "보정 없음", "아닌 추정",
    "해당 없음", "정할 수 없", "미계산", "불명확", "확인 대기", "다른 칸", "위반", "없는 형번", "추천 아님", "금지", "검토 대기", "넣지 않는다",
];

fn is_warning_note(t: &str) -> bool {
    !t.contains("[AI 제안]") && WARN_WORDS.iter().any(|w| t.contains(w))
}

/// 설명을 숨길 때 보고 `notes` 에서 남길 글(경고·판정 글).
fn warning_notes(v: Option<&Json>) -> impl Iterator<Item = &Json> {
    arr(v).iter().filter(|t| t.as_str().is_some_and(is_warning_note))
}

/// 평가 값(`Value::Record`, 필드에 `report_json`)에서 셀렉터 보고를 꺼낸다. 오류 값·보고 없는 값·JSON 이 아닌 보고는 None.
pub fn selector_report(value: &Value) -> Option<SelectorOut> {
    let Value::Record { fields, validity } = value else { return None };
    let Some(Value::Str(text)) = fields.get("report_json") else { return None };
    let report: Json = serde_json::from_str(text).ok()?;
    let verdict_label = match fields.get("verdict_label") {
        Some(Value::Str(s)) => Some((**s).to_owned()),
        _ => None,
    };
    Some(SelectorOut { validity: *validity, verdict_label, report })
}

// 화면과 같은 낱말(selectorview.js STATUS·VALIDITY·STALE_WARNING·COMPARE).
const STALE_WARNING: &str = "카탈로그가 바뀌어 결과가 달라질 수 있음";
// 증빙 낱말(R0685).
const NEEDS_CHECK: &str = "[확인 필요] 팩의 지금 값과 다릅니다";
const NO_RESULT: &str = "[계산 결과 없음 — 문서에 저장된 쓴 줄만 옮겼습니다]";

fn status_text(s: &str) -> &str {
    match s {
        "pass" => "통과",
        "fail" => "부적합",
        "info" => "참고",
        "pending" => "대기",
        other => other,
    }
}

fn validity_text(v: Validity) -> Option<&'static str> {
    match v {
        Validity::Complete => None,
        Validity::Partial => Some("미완료"),
        Validity::Unsupported => Some("지원 안 함"),
        Validity::Stale => Some("묵은 값"),
    }
}

fn compare_sign(s: &str) -> &'static str {
    match s {
        "le" => "≤",
        "ge" => "≥",
        "lt" => "<",
        "gt" => ">",
        _ => "",
    }
}

/// 문자열·수만 글로(화면 `txt` 와 같다). 수는 원문 철자 그대로.
pub(super) fn txt(v: Option<&Json>) -> String {
    match v {
        Some(Json::String(s)) => s.clone(),
        Some(Json::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

pub(super) fn arr(v: Option<&Json>) -> &[Json] {
    v.and_then(Json::as_array).map_or(&[], Vec::as_slice)
}

pub(super) fn objs(v: Option<&Json>) -> impl Iterator<Item = &Json> {
    arr(v).iter().filter(|x| x.is_object())
}

pub(super) fn para(s: &str) -> Block {
    Block::Para(plain(s))
}

pub(super) fn bold(s: &str) -> Block {
    Block::Para(vec![Inline::Text { text: s.into(), bold: true, italic: false }])
}

pub(super) fn bullets(lines: Vec<String>) -> Block {
    Block::List { ordered: false, start: 1, items: lines.iter().map(|l| vec![para(l)]).collect() }
}

pub(super) fn push(items: &mut Vec<Item>, b: Vec<Block>) {
    if !b.is_empty() {
        items.push(Item::Blocks(b));
    }
}

/// 근거 확인 전 표지(`refs[i].checked == false` 일 때만, 화면 `unchecked`).
fn unchecked(card: &Json, i: Option<&Json>) -> bool {
    i.and_then(Json::as_u64).and_then(|i| arr(card.get("refs")).get(i as usize)).is_some_and(|r| r.get("checked") == Some(&Json::Bool(false)))
}

/// 표 하나: 열 수는 머리와 가장 긴 줄 중 큰 쪽, 짧은 줄은 빈 칸으로 채운다(모양이 틀린 카드도 자료를 잃지 않고 옮긴다). 열도 줄도 없으면 None.
/// `screen` 이면 칸 글을 화면(`txt` = JS `String(n)`)처럼 — 판 문서(결함 찾기 2회차 5: 거른 표 '1500' 과 거르지 않은 표 '1500.0' 이 달랐다).
fn grid(columns: &[Json], rows: &[Json], screen: bool) -> Option<table::Spec> {
    let cell = |c: &Json| if screen { boardview::cell_txt(Some(c)) } else { txt(Some(c)) };
    let rows = rows.iter().filter_map(Json::as_array).map(|r| r.iter().map(cell).collect()).collect();
    grid_of(columns.iter().map(|c| txt(Some(c))).collect(), rows)
}

pub(super) fn grid_of(columns: Vec<String>, rows: Vec<Vec<String>>) -> Option<table::Spec> {
    let width = rows.iter().map(Vec::len).chain([columns.len()]).max().unwrap_or(0);
    if width == 0 {
        return None;
    }
    let columns = (0..width).map(|i| table::Column { name: columns.get(i).cloned().unwrap_or_default(), unit: None, extra: String::new() }).collect();
    let cells = rows.into_iter().map(|mut r| {
        r.resize(width, String::new());
        r
    });
    Some(table::Spec { columns, cells: cells.collect() })
}

/// 선정 이유 한 줄(없으면 None).
fn reason_line(spec: &SelectorSpec) -> Option<Block> {
    let reason = spec.reason.trim();
    (!reason.is_empty()).then(|| para(&format!("선정 이유: {reason}")))
}

/// 같은 줄을 두 번 적은 항목은 한 번만(처음 자리 유지).
fn distinct_used(spec: &SelectorSpec) -> Vec<&UsedRow> {
    let mut out: Vec<&UsedRow> = Vec::new();
    for u in &spec.used {
        if !out.contains(&u) {
            out.push(u);
        }
    }
    out
}

fn row_cells(row: &Json) -> Vec<String> {
    arr(Some(row)).iter().map(|c| boardview::cell_txt(Some(c))).collect() // 화면 `cellsOf`(수는 JS 글, 참거짓은 빈 글)
}

/// 표 `index` 에서 쓴 줄로 찾은 줄 번호들(화면 `evidenceOf().forTable(n).rows`): 스냅숏 하나당 줄 하나.
pub fn marked_rows(used: &[&UsedRow], tables: &[&Json], index: usize) -> std::collections::BTreeSet<usize> {
    used.iter().filter(|u| locate(u, tables) == Some(index)).filter_map(|u| locate_row(u, tables[index])).collect()
}

/// 그 표에서 스냅숏과 칸 값이 같은 줄(화면 `locateRow`): `row` 자리 먼저, 아니면 칸이 모두 같은 첫 줄. 줄이 배열이어야 한다.
fn locate_row(u: &UsedRow, table: &Json) -> Option<usize> {
    let rows = arr(table.get("rows"));
    let eq = |r: &Json| r.is_array() && row_cells(r) == u.cells;
    if rows.get(u.row).is_some_and(eq) { Some(u.row) } else { rows.iter().position(eq) }
}

/// 쓴 줄이 지금 카드의 어느 표를 가리키는가: 제목이 있으면 제목(같은 제목이 여럿이면 순번이 맞는 쪽 먼저), 제목이 없으면 순번.
fn locate(u: &UsedRow, tables: &[&Json]) -> Option<usize> {
    if u.table.is_empty() {
        return (u.table_index < tables.len()).then_some(u.table_index);
    }
    let same = |i: usize| txt(tables[i].get("title")) == u.table;
    (u.table_index < tables.len() && same(u.table_index)).then_some(u.table_index).or_else(|| (0..tables.len()).find(|&i| same(i)))
}

/// 스냅숏 줄이 지금 표에 그대로 있는가: `row` 자리의 칸 값이 같으면 그 줄, 아니면 칸 값이 모두 같은 줄이 어디든 있으면 그 줄.
fn still_there(u: &UsedRow, table: &Json) -> bool {
    locate_row(u, table).is_some()
}

/// '쓴 값' 묶음: 표별로 (표 제목) + 열 이름 머리 + 쓴 줄들(줄 번호순). `current` 가 있으면(카드 표 목록) 지금 값과 달라진 줄마다 '[확인 필요]' 를 붙인다.
fn used_items(used: &[&UsedRow], current: Option<&[&Json]>, label: &str, items: &mut Vec<Item>) {
    if used.is_empty() {
        return;
    }
    push(items, vec![bold(label)]);
    let mut groups: Vec<Vec<&UsedRow>> = Vec::new();
    for u in used {
        match groups.iter_mut().find(|g| g[0].table == u.table && g[0].table_index == u.table_index && g[0].columns == u.columns) {
            Some(g) => g.push(u),
            None => groups.push(vec![u]),
        }
    }
    for mut g in groups {
        g.sort_by_key(|u| u.row);
        let title = if g[0].table.is_empty() { format!("표 {}", g[0].table_index + 1) } else { g[0].table.clone() };
        push(items, vec![bold(&title)]);
        items.extend(grid_of(g[0].columns.clone(), g.iter().map(|u| u.cells.clone()).collect()).map(Item::Table));
        let Some(tables) = current else { continue };
        let changed: Vec<String> = g
            .iter()
            .filter(|u| !locate(u, tables).is_some_and(|i| still_there(u, tables[i])))
            .map(|u| format!("{NEEDS_CHECK} — {}번째 줄{}", u.row + 1, u.cells.first().filter(|c| !c.is_empty()).map_or_else(String::new, |c| format!("({c})"))))
            .collect();
        if !changed.is_empty() {
            push(items, vec![bullets(changed)]);
        }
    }
}

/// 쓴 줄 묶음. 판의 카드면(`board`) 이름이 '쓴 줄(★)'이고 부품 카드는 보이는 열 × (별표 줄 + 선정기가 고른 줄) 표로 간다(보드 설계서 6절 4번). 판이 아니면 지금 그대로 '쓴 값'.
fn used_block(spec: &SelectorSpec, board: Option<&Ctx>, tools: &[Json], current: Option<&[&Json]>, items: &mut Vec<Item>) {
    let used = distinct_used(spec);
    match board {
        Some(b) if b.info.kind == "parts" => {
            boardview::parts_items(spec, &used, b, tools, items);
            let rest: Vec<&UsedRow> = used.iter().copied().filter(|u| !boardview::is_parts_row(u)).collect();
            used_items(&rest, current, BOARD_USED, items);
        }
        Some(_) => used_items(&used, current, BOARD_USED, items),
        None => used_items(&used, current, "쓴 값", items),
    }
}

/// 판 카드의 쓴 줄 묶음 이름(사용자 답 2026-12-12 "쓴 줄은 별표로 따로").
const BOARD_USED: &str = "쓴 줄(★ 별표한 줄)";

/// 표 아래 '기호' 줄 글(R0737 1a). 화면 `selectorview.js symbolsLine` · 선정기 `_handbook.symbols_line` 과 같은 글 — 모든 항목 `col` 이 "*" 면 "기호 없음 — 열 이름 그대로 읽는다",
/// 아니면 "<기호> <이름> (<단위>)[ [AI 제안]]" 을 " · " 로 잇는다. 없거나 비면(옛 카드) None, 객체가 아닌 항목은 건너뛴다.
fn symbols_line(symbols: Option<&Json>, hide: bool) -> Option<String> {
    let es: Vec<&Json> = objs(symbols).collect();
    if es.is_empty() {
        return None;
    }
    if es.iter().all(|e| txt(e.get("col")) == "*") {
        return Some("기호 없음 — 열 이름 그대로 읽는다".into());
    }
    let parts: Vec<String> = es
        .iter()
        .map(|e| {
            let name = [txt(e.get("sym")), txt(e.get("name"))].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ");
            let unit = txt(e.get("unit"));
            let ai = e.get("ai").is_some_and(|v| !matches!(v, Json::Null | Json::Bool(false)));
            format!("{name}{}{}", if unit.is_empty() { String::new() } else { format!(" ({unit})") }, if ai && !hide { " [AI 제안]" } else { "" })
        })
        .filter(|p| !p.trim().is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// 줄 판정(R0737 1b) 글 — 화면 `selectorview.js judgeText` 와 같다: 충족 ✓ · 미달 ✗ · 그 밖(판정 못 함) –.
fn judge_text(m: &str) -> String {
    let sym = match m {
        "충족" => "✓",
        "미달" => "✗",
        _ => "–",
    };
    format!("{sym} {}", if m.is_empty() { "판정 못 함" } else { m })
}

/// 줄별 세 갈래 글(`mark_parts` {life·speed·static}) — 화면 `partsText` 와 같다.
fn parts_text(parts: Option<&Json>) -> String {
    let Some(p) = parts else { return String::new() };
    [("life", "수명"), ("speed", "속도"), ("static", "정적")]
        .iter()
        .filter_map(|(k, name)| {
            let m = txt(p.get(*k));
            (!m.is_empty()).then(|| format!("{name} {}", judge_text(&m)))
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// 화면 `numShow`(`Intl.NumberFormat("en-US")`): 천 단위 쉼표, 1000 이상은 정수·그 밑은 소수 셋까지(끝의 0 은 뺀다). 반올림은 정확한 십진 전개에서 5 이상이면 올림(Intl 기본 half-expand).
/// 정수·소수가 아닌 수(무한·NaN)는 JS `String(n)` 그대로. 시험: 공용 사례 표 `num_show_cases`(JS `SV.calcCell` 과 같은 답).
pub(super) fn num_show(x: f64) -> String {
    if !x.is_finite() {
        return boardview::js_num(x);
    }
    let digits = if x.abs() >= 1000.0 { 0 } else { 3 };
    let exact = format!("{:.60}", x.abs());
    let (int, frac) = exact.split_once('.').unwrap_or((&exact, ""));
    let mut kept: Vec<u8> = int.bytes().chain(frac.bytes().take(digits)).collect();
    if frac.as_bytes().get(digits).is_some_and(|d| *d >= b'5') {
        let mut i = kept.len();
        loop {
            if i == 0 {
                kept.insert(0, b'1');
                break;
            }
            i -= 1;
            if kept[i] == b'9' {
                kept[i] = b'0';
            } else {
                kept[i] += 1;
                break;
            }
        }
    }
    let split = kept.len() - digits;
    let (int, frac) = kept.split_at(split);
    let frac = String::from_utf8_lossy(frac);
    let frac = frac.trim_end_matches('0');
    let mut grouped = String::new();
    for (i, d) in int.iter().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(*d as char);
    }
    let sign = if x.is_sign_negative() { "-" } else { "" };
    if frac.is_empty() { format!("{sign}{grouped}") } else { format!("{sign}{grouped}.{frac}") }
}

/// 화면 `calcCell`: 빈 값은 '–', 수는 `numShow`, 맨 숫자 글(`bareNum`)도 `numShow`, 그 밖은 글 그대로. `screen` 이 아니면 예전 모양(소수 셋 반올림 글)을 지킨다.
fn calc_cell(v: Option<&Json>, screen: bool) -> String {
    match v {
        Some(Json::Number(n)) if screen => n.as_f64().map_or_else(|| n.to_string(), num_show),
        Some(Json::Number(n)) => n.as_f64().map_or_else(|| n.to_string(), |x| ((x * 1000.0).round() / 1000.0).to_string()),
        Some(Json::String(s)) if screen && is_bare_num(s) => s.parse::<f64>().map_or_else(|_| s.clone(), num_show),
        Some(Json::String(s)) if !s.is_empty() => s.clone(),
        _ => "–".into(),
    }
}

/// 판 문서의 계산 열 칸 글(화면 `calcCell`) — 공용 사례 표 `num_show_cases` 시험이 JS 와 맞대어 본다.
pub fn screen_calc_cell(v: Option<&Json>) -> String {
    calc_cell(v, true)
}

/// 화면 `BARE_NUM` = `/^-?(0|[1-9]\d*)(\.\d+)?$/`.
fn is_bare_num(s: &str) -> bool {
    let s = s.strip_prefix('-').unwrap_or(s);
    let (int, frac) = s.split_once('.').map_or((s, None), |(a, b)| (a, Some(b)));
    let int_ok = int == "0" || (int.starts_with(|c: char| ('1'..='9').contains(&c)) && int.bytes().all(|b| b.is_ascii_digit()));
    int_ok && frac.is_none_or(|f| !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()))
}

/// 판정이 붙은 표의 덧붙는 열: 열 뒤에 '판정'과 `calc` 열, 줄별(원본 `rows` 자리별) 그 칸들과 판정 근거 글(세 갈래·`mark_notes`). 배열이 아닌 줄은 빈 칸·빈 근거.
pub(super) struct Judged {
    /// 덧붙는 열 이름: '판정' + calc 열들.
    pub columns: Vec<String>,
    /// 원본 줄 자리 → 덧붙는 칸들.
    pub cells: Vec<Vec<String>>,
    /// 원본 줄 자리 → 줄별 판정 근거(없으면 빈 글).
    pub detail: Vec<String>,
    /// 원본 열 수(표 열 이름 수와 줄 길이 가운데 큰 쪽) — 거르지 않은 표가 열 이름 뒤를 빈 글로 채우는 폭.
    pub base: usize,
}

/// 판정이 붙은 표(`marks` 가 비지 않은 배열)의 덧붙는 열. 없으면 None — 예전 표 그대로.
pub(super) fn judged_of(t: &Json, screen: bool) -> Option<Judged> {
    let marks = arr(t.get("marks"));
    if marks.is_empty() {
        return None;
    }
    let calc = t.get("calc");
    let calc_cols = arr(calc.and_then(|c| c.get("columns")));
    let calc_rows = arr(calc.and_then(|c| c.get("rows")));
    let base = arr(t.get("columns")).len().max(arr(t.get("rows")).iter().filter_map(Json::as_array).map(Vec::len).max().unwrap_or(0));
    let mut columns = vec!["판정".to_owned()];
    columns.extend(calc_cols.iter().map(|c| txt(Some(c))));
    let (mut cells, mut detail) = (Vec::new(), Vec::new());
    for (i, r) in arr(t.get("rows")).iter().enumerate() {
        if !r.is_array() {
            cells.push(Vec::new());
            detail.push(String::new());
            continue;
        }
        let mut extra = vec![judge_text(&txt(marks.get(i)))];
        let cv = arr(calc_rows.get(i));
        extra.extend((0..calc_cols.len()).map(|k| calc_cell(cv.get(k), screen)));
        cells.push(extra);
        detail.push([parts_text(arr(t.get("mark_parts")).get(i)), txt(arr(t.get("mark_notes")).get(i))].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" — "));
    }
    Some(Judged { columns, cells, detail, base })
}

/// 판정이 붙은 표 전체(거르지 않은 모습): 열 + 줄 + 줄별 근거 글. 없으면 None.
fn judged_grid(t: &Json, screen: bool) -> Option<(Option<table::Spec>, Vec<String>)> {
    let j = judged_of(t, screen)?;
    let mut columns: Vec<String> = arr(t.get("columns")).iter().map(|c| txt(Some(c))).collect();
    columns.resize(j.base, String::new());
    columns.extend(j.columns.iter().cloned());
    let mut notes = Vec::new();
    let mut rows = Vec::new();
    for (i, r) in arr(t.get("rows")).iter().enumerate() {
        let Some(r) = r.as_array() else { continue };
        let mut cells: Vec<String> = r.iter().map(|c| if screen { boardview::cell_txt(Some(c)) } else { txt(Some(c)) }).collect();
        cells.resize(j.base, String::new());
        if !j.detail[i].is_empty() {
            notes.push(format!("{}: {}", cells.first().cloned().unwrap_or_default(), j.detail[i]));
        }
        cells.extend(j.cells[i].iter().cloned());
        rows.push(cells);
    }
    Some((grid_of(columns, rows), notes))
}

/// 카드 위 계산 요약 줄들(항목 bk_*): 근거 없음 한 줄·값 한 줄·계산 근거 — 화면 `drawCalc` 와 같은 글.
fn calc_lines(report: &Json, hide: bool) -> Vec<Block> {
    let bk: Vec<&Json> = objs(report.get("items")).filter(|i| txt(i.get("key")).starts_with("bk_")).collect();
    let mut out = Vec::new();
    for i in bk.iter().filter(|i| txt(i.get("key")) == "bk_none") {
        let note = if hide { String::new() } else { txt(i.get("note")) };
        let head = [txt(i.get("name")), txt(i.get("value_text"))].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" — ");
        out.push(para(&if note.is_empty() { head } else { format!("{head}. {note}") }));
    }
    let vals: Vec<String> = bk
        .iter()
        .filter(|i| !matches!(txt(i.get("key")).as_str(), "bk_none" | "bk_basis"))
        .map(|i| {
            let unit = txt(i.get("unit"));
            format!("{} {}{}", txt(i.get("name")), txt(i.get("value_text")), if unit.is_empty() { String::new() } else { format!(" {unit}") })
        })
        .collect();
    if !vals.is_empty() {
        out.push(para(&vals.join(" · ")));
    }
    if let Some(b) = bk.iter().find(|i| txt(i.get("key")) == "bk_basis").filter(|_| !hide) {
        let basis = txt(b.get("value_text"));
        if !basis.is_empty() {
            out.push(para(&format!("계산 근거: {basis}")));
            let note = txt(b.get("note"));
            if !note.is_empty() {
                out.push(para(&note));
            }
        }
    }
    out
}

/// 카드 표들. `used` 가 가리키는 표는 전체를 다시 내지 않고 줄 수만 밝힌다(증빙 문서에서 수백 줄 표는 잡음 — 쓴 줄은 '쓴 값' 묶음에 있다).
fn card_tables(card: &Json, title: &str, tables: &[&Json], used: &[&UsedRow], hide: bool, view: Option<&Json>, screen: bool, items: &mut Vec<Item>) {
    for (index, t) in tables.iter().enumerate() {
        let name = txt(t.get("title"));
        let mut flags = Vec::new();
        if t.get("from_user").is_some_and(|v| !matches!(v, Json::Null | Json::Bool(false))) {
            flags.push("사용자 편람 표");
        }
        if unchecked(card, t.get("ref")) {
            flags.push("확인 전");
        }
        // 표 제목이 카드 제목과 같으면 한 번만(같은 글 되풀이).
        let head = match (name.is_empty() || name == title, flags.is_empty()) {
            (true, true) => None,
            (true, false) => Some(flags.join(" · ")),
            (false, true) => Some(name),
            (false, false) => Some(format!("{name} — {}", flags.join(" · "))),
        };
        let mut lead = head.map(|h| vec![bold(&h)]).unwrap_or_default();
        let picked = used.iter().filter(|u| locate(u, tables) == Some(index)).count();
        // 판 카드가 줄·열 칩이나 한 구간으로 거른 표는 '본 줄' 만 싣는다(표 전체는 안 싣는다). 쓴 줄은 늘 보이는 줄이고 '쓴 줄' 묶음에도 따로 있다.
        let seen = view.and_then(|v| {
            let marked = marked_rows(used, tables, index);
            let tv = boardview::table_view(v, index, t, &marked, Some(tables));
            (boardview::is_filtered(&tv, arr(t.get("columns")).len())).then_some((tv, marked))
        });
        // 다른 표의 한 구간을 걸어 이 표가 쓴 줄도 없이 감춰진 때: 화면은 표 상자 자체를 안 그린다(`drawCardTable` bv.hide) — 제목·설명도 싣지 않는다.
        if seen.as_ref().is_some_and(|(tv, _)| tv.pin == boardview::Pin::Other && tv.rows.is_empty()) {
            continue;
        }
        if let Some((tv, marked)) = seen {
            push(items, lead);
            boardview::seen_items(t, &tv, &marked, None, judged_of(t, true).as_ref(), items);
            push(items, symbols_line(t.get("symbols"), hide).map(|l| para(&format!("기호 {l}"))).into_iter().collect());
        } else if picked > 0 {
            lead.push(para(&format!("전체 {}줄 가운데 쓴 줄 {picked}줄만 옮겼습니다", arr(t.get("rows")).len())));
            push(items, lead);
        } else {
            let (grid, judge_notes) = judged_grid(t, screen).unwrap_or_else(|| (grid(arr(t.get("columns")), arr(t.get("rows")), screen), Vec::new()));
            if grid.is_none() {
                lead.push(para("(빈 표)"));
            }
            push(items, lead);
            items.extend(grid.map(Item::Table));
            push(items, if judge_notes.is_empty() { Vec::new() } else { vec![bullets(judge_notes)] }); // 줄 판정의 세 갈래·근거(R0737 1b)
            // 표 바로 아래 '기호' 줄(R0737 1a) — 인쇄·내보내기는 전부(화면의 쓴 줄 접힘과 달리 표를 낸 때만).
            push(items, symbols_line(t.get("symbols"), hide).map(|l| para(&format!("기호 {l}"))).into_iter().collect());
        }
        let note = txt(t.get("note"));
        if !note.is_empty() {
            push(items, vec![para(&note)]);
        }
    }
}

/// 카드 하나: 제목 → 선정 이유 → 분류·찾기 조건 경고 → 그림 안내 → 요약 → 설명 → 장점·단점·쓰는 곳 → 수치 → 쓴 값 → 표 → 어긋난 값 → 근거(화면 `drawCard` 순서에 증빙을 끼운 것).
fn card(card: &Json, report: &Json, depth: u8, unsure: Option<&str>, spec: &SelectorSpec, board: Option<&Ctx>, full: bool, items: &mut Vec<Item>) {
    let hide = hidden(report);
    let title = txt(card.get("title"));
    let mut head = Vec::new();
    if !title.is_empty() {
        head.push(Block::Heading(depth.clamp(1, 6), plain(&title)));
    }
    head.extend(reason_line(spec));
    let find = |key: &str| arr(report.get("items")).iter().find(|i| i.get("key").and_then(Json::as_str) == Some(key));
    let attrs = find("attrs").map(|i| txt(i.get("value_text"))).unwrap_or_default();
    let group = txt(card.get("group"));
    // 분류 이름이 분류 줄에 이미 들어 있으면 한 번만(화면은 칩과 줄이 같은 말을 두 번 보인다).
    if !group.is_empty() && !attrs.contains(&group) {
        head.push(para(&group));
    }
    if !attrs.is_empty() {
        head.push(para(&attrs));
    }
    // 묵은 값·미완료면 한 줄 먼저 밝힌다(화면은 카드를 흐리게 그린다).
    if let Some(u) = unsure {
        head.push(para(&format!("[{u}] 이 카드는 결과가 확정되지 않았습니다")));
    }
    let off = find("sel").map(|i| txt(i.get("note"))).unwrap_or_default();
    if !off.is_empty() {
        head.push(para(&off));
    }
    // 3D 등각 그림: 판 문서는 치수 그림처럼 그림 항목으로(결함 찾기 2회차 1 — PDF 가 그림을 잃었다), 판이 아닌 문서는 예전 안내 줄 그대로.
    let figure = txt(card.get("figure_svg"));
    if !figure.is_empty() {
        if full && figure.trim_start().starts_with("<svg") {
            push(items, std::mem::take(&mut head));
            items.push(Item::Svg { name: format!("{title} 그림"), svg: figure });
        } else {
            head.push(para("[그림은 옮기지 못했습니다]"));
        }
    }
    let summary = txt(card.get("summary"));
    if !summary.is_empty() && summary != title {
        head.push(para(&summary));
    }
    head.extend(arr(card.get("body")).iter().map(|t| txt(Some(t))).filter(|t| !t.is_empty()).map(|t| para(&t)));
    for (name, key) in [("장점", "pros"), ("단점", "cons"), ("쓰는 곳", "uses")] {
        let lines: Vec<String> = arr(card.get(key)).iter().map(|t| txt(Some(t))).filter(|t| !t.is_empty()).collect();
        if !lines.is_empty() {
            head.push(bold(name));
            head.push(bullets(lines));
        }
    }
    let facts: Vec<String> = objs(card.get("facts"))
        .map(|f| format!("{}: {}{}", txt(f.get("name")), txt(f.get("value")), if unchecked(card, f.get("ref")) { " (확인 전)" } else { "" }))
        .collect();
    if !facts.is_empty() {
        head.push(bold("수치")); // 앞 목록(쓰는 곳)과 붙어 한 목록으로 읽히지 않게 이름을 붙인다
        head.push(bullets(facts));
    }
    head.extend(calc_lines(report, hide)); // 계산 칸(R0737 1b)이 있으면 요약 줄들
    push(items, head);
    // 2D 치수 그림(R0737 1a, 설계 증빙) — HTML 은 그림으로, 그 밖 형식은 '[그림: 이름]' 한 줄(Item::Svg 규약). 3D 그림은 위 안내 줄 그대로.
    let dims = txt(card.get("figure_dims_svg"));
    if dims.trim_start().starts_with("<svg") {
        items.push(Item::Svg { name: format!("{title} 치수"), svg: dims });
    }
    let tables: Vec<&Json> = objs(card.get("tables")).collect();
    let used = distinct_used(spec);
    used_block(spec, board, &[], Some(&tables), items);
    card_tables(card, &title, &tables, &used, hide, board.filter(|b| b.info.kind == "handbook").map(|b| &b.info.view), full, items);
    let mut tail = Vec::new();
    let conflicts: Vec<String> = objs(card.get("conflicts"))
        .map(|c| {
            let note = txt(c.get("note"));
            format!("{} — 편람: {} · 출처: {}{}", txt(c.get("where")), txt(c.get("user")), txt(c.get("source")), if note.is_empty() { String::new() } else { format!(" ({note})") })
        })
        .collect();
    if !conflicts.is_empty() {
        tail.push(bold("어긋난 값 — 편람과 출처가 다릅니다"));
        tail.push(bullets(conflicts));
    }
    let refs: Vec<Vec<Block>> = objs(card.get("refs"))
        .map(|r| {
            let line = ["book", "where", "url"].iter().map(|k| txt(r.get(k))).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
            let line = if r.get("checked") == Some(&Json::Bool(false)) { format!("{line} (확인 전)") } else { line };
            vec![para(&line)]
        })
        .collect();
    if !refs.is_empty() && !hide {
        tail.push(bold("근거"));
        tail.push(Block::List { ordered: true, start: 1, items: refs });
    } else if hide {
        // 근거 목록을 숨겨도 '확인 전'은 주의라 남긴다 — 화면 `uncheckedRefs` 와 같은 글.
        let bad = arr(card.get("refs")).iter().filter(|r| r.is_object() && r.get("checked") == Some(&Json::Bool(false))).count();
        if bad > 0 {
            tail.push(para(&format!("[확인 전] 근거 {bad}건")));
        }
    }
    push(items, tail);
}

/// 출처 칩 글 `A15-43 식(35) · p.57(PDF 61)`(화면 `chipText`): 같은 글은 한 번만.
fn chips(item: &Json) -> String {
    let mut seen: Vec<String> = Vec::new();
    for r in arr(item.get("source_refs")) {
        let printed = txt(r.get("page_printed"));
        let printed = if !printed.is_empty() && printed.bytes().all(|b| b.is_ascii_digit()) { format!("p.{printed}") } else { printed };
        let pdf = txt(r.get("page_pdf"));
        let pdf = if pdf.is_empty() { pdf } else { format!("PDF {pdf}") };
        let page = match (printed.is_empty(), pdf.is_empty()) {
            (false, false) => format!("{printed}({pdf})"),
            (false, true) => printed,
            (true, _) => pdf,
        };
        let text = [txt(r.get("formula_id")), page].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
        if !text.is_empty() && !seen.contains(&text) {
            seen.push(text);
        }
    }
    seen.join(", ")
}

/// 카드가 아닌 응답의 항목 표 `항목·값·허용·상태·출처`(화면 `drawTable`·`itemRow`).
fn items_table(report: &Json, screen: bool) -> Option<table::Spec> {
    let hide = hidden(report);
    let list = arr(report.get("items"));
    if list.is_empty() {
        return None;
    }
    let col = |n: &str| table::Column { name: n.into(), unit: None, extra: String::new() };
    let cells = list
        .iter()
        .map(|i| {
            let unit = txt(i.get("unit"));
            let unit = if unit.is_empty() { unit } else { format!(" {unit}") };
            let has_tex = !txt(i.get("tex")).is_empty();
            let finite = i.get("value_state").and_then(Json::as_str) == Some("finite") || has_tex;
            let shown = match txt(i.get("value_text")) {
                t if !t.is_empty() => t,
                _ => txt(i.get("value")),
            };
            let value = if finite && !shown.is_empty() { format!("{shown}{}", if has_tex { "" } else { unit.as_str() }) } else { "—".into() };
            let mut allowed = txt(i.get("allowed_text"));
            // 화면은 값 없음("-")을 빈칸으로 둔다(단위만 남지 않게, `itemRow`) — 판 문서만 같게.
            if screen && allowed.trim().trim_matches(['-', '–', '—']).is_empty() {
                allowed.clear();
            }
            let leading = allowed.trim_start().starts_with(['<', '>', '≤', '≥', '=']);
            let allowed = if allowed.is_empty() {
                allowed
            } else {
                format!("{}{allowed}{unit}", if leading { "" } else { compare_sign(&txt(i.get("comparison"))) })
            };
            let status = match txt(i.get("status_label")) {
                t if !t.is_empty() => t,
                _ => status_text(&txt(i.get("status"))).to_owned(),
            };
            let name = match txt(i.get("name")) {
                t if !t.is_empty() => t,
                _ => txt(i.get("key")),
            };
            if hide { vec![name, value, allowed, status] } else { vec![name, value, allowed, status, chips(i)] }
        })
        .collect();
    let names: &[&str] = if hide { &["항목", "값", "허용", "상태"] } else { &["항목", "값", "허용", "상태", "출처"] };
    Some(table::Spec { columns: names.iter().map(|n| col(n)).collect(), cells })
}

/// 수 글(화면 `fmtNum`: 소수 셋째 자리까지, 끝의 0 은 뗀다). 수가 아니면 '—'.
fn num3(v: Option<&Json>) -> String {
    match v.and_then(Json::as_f64).filter(|x| x.is_finite()) {
        Some(x) => {
            let t = format!("{x:.3}");
            let t = t.trim_end_matches('0').trim_end_matches('.');
            if t.is_empty() || t == "-0" { "0".to_owned() } else { t.to_owned() }
        }
        None => "—".to_owned(),
    }
}

/// 입력 키(`stroke_mm`·`p1_FZ_N` 같은 엔진 내부 이름)를 도구 정의의 한글 입력 이름으로 바꾼다(결함 찾기 10 — 문서에 영문 내부 이름을 남기지 않는다).
/// 글 속 이름표 말은 식별자 단위로 찾아 바꾸므로 "P_direct_N·MA_N_mm 중 0 이 아닌 값 하나 이상" 꼴 글도 한글로 나온다. 이름표가 없는 이름은 그대로 둔다.
fn label_text(text: &str, pins: &[(String, String)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if word.is_empty() {
            return;
        }
        match pins.iter().find(|(k, _)| k == word) {
            Some((_, label)) => out.push_str(label),
            None => out.push_str(word),
        }
        word.clear();
    };
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            word.push(ch);
        } else {
            flush(&mut word, &mut out);
            out.push(ch);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// 가정한 칸 한 줄 `이름표 값`(값: 수·글·불 — 선택지 값은 도구 정의의 이름표, 없으면 불은 켬·끔). 선택지 이름표는 핀 이름표 표에 `키=값` 으로 같이 든다(식별자에 `=` 가 없어 이름표 찾기와 안 섞인다).
fn assumed_text(a: &Json, pins: &[(String, String)]) -> String {
    let key = txt(a.get("key"));
    let plain = match a.get("value") {
        Some(Json::Bool(b)) => b.to_string(),
        Some(v) if v.is_number() => num3(Some(v)),
        v => txt(v),
    };
    let named = pins.iter().find(|(k, _)| *k == format!("{key}={plain}")).map(|(_, l)| l.clone());
    let value = named.unwrap_or_else(|| match a.get("value") {
        Some(Json::Bool(true)) => "켬".to_owned(),
        Some(Json::Bool(false)) => "끔".to_owned(),
        _ => plain,
    });
    format!("{} {value}", label_text(&key, pins))
}

/// 결과 항목 가운데 유닛별 중간값(`u1_Pm` 꼴)을 뺀 것 — 호환 절 형번마다 항목 표는 fs·L·Lh 같은 대표 항목만 싣는다(유닛별 줄은 화면의 펼침에서만).
fn main_items(result: &Json, hide: bool) -> Json {
    // 유닛별 줄 키는 `u<번호>_…`(예 `u2_Lh`).
    let per_unit = |key: &str| key.strip_prefix('u').and_then(|rest| rest.split_once('_')).is_some_and(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    let keep: Vec<Json> = arr(result.get("items")).iter().filter(|i| !per_unit(i.get("key").and_then(Json::as_str).unwrap_or_default())).cloned().collect();
    let mut out = serde_json::json!({ "items": keep });
    if hide {
        hide_explain(&mut out);
    }
    out
}

/// 호환 형번 절(R0741, 화면 `drawCompat`): 형번마다 한 줄 — 같은 치수·그 밖 치수(같음/다름/짝 없음)·상대 제조사 식으로 같은 하중 조건에서 다시 계산한 판정 한 줄(또는 계산 못 한 까닭).
/// 그 아래에 형번마다 항목 표(fs·L·Lh 같은 대표 항목)와 주의·해석 메모(고른 값 포함 — 결함 찾기 2)를 싣는다. 절 전체에 같은 해석[AI 제안] 글은 표 뒤에 한 번만 싣는다.
/// 치수 칸이 비어 판정 못 하는 형번은 '호환 형번 없음' 과 가른다(결함 찾기 5). 계산하지 않는다 — 응답의 글·값을 그대로 옮긴다.
fn compat_blocks(report: &Json) -> Vec<Item> {
    let hide = hidden(report);
    let mut out = Vec::new();
    if let Some(why) = report.get("compat_error").and_then(Json::as_str) {
        push(&mut out, vec![para(&format!("호환 형번을 구하지 못했습니다: {why}"))]);
    }
    let Some(c) = report.get("compat").filter(|c| c.is_object()) else { return out };
    let to = txt(c.get("to"));
    let found: Vec<&Json> = objs(c.get("items")).collect();
    if found.is_empty() {
        let line = if c.get("undecidable") == Some(&Json::Bool(true)) {
            format!("호환 판정 못 함(치수 없음) — 이 형번은 카탈로그 치수표의 레일 치수 칸이 비어 있어 {to} 형번과 견줄 수 없습니다")
        } else {
            format!("호환 {to} 형번 없음 — 레일 폭·높이·취부 구멍이 모두 같은 {to} 형번이 카탈로그에 없습니다")
        };
        push(&mut out, vec![para(&line)]);
        return out;
    }
    let notes: Vec<String> = arr(c.get("notes")).iter().map(|t| txt(Some(t))).filter(|t| !t.is_empty()).collect();
    let (ai, basis): (Vec<String>, Vec<String>) = notes.iter().cloned().partition(|t| t.contains("[AI 제안]"));
    let mut head = vec![bold(&format!("호환 {to} 형번 · {}개 (레일 치수 같음)", found.len()))];
    head.extend(basis.iter().filter(|t| !hide || is_warning_note(t)).map(|t| para(t))); // 호환 판정 근거 글(사유) — 설명 숨김이면 경고·판정 글만 남긴다
    push(&mut out, head);
    let rows = found
        .iter()
        .map(|it| {
            let dims: Vec<String> = objs(it.get("compared"))
                .map(|k| format!("{} {}={} {} mm", txt(k.get("label")), txt(k.get("thk_symbol")), txt(k.get("iko_symbol")), num3(k.get("value"))))
                .collect();
            let others: Vec<String> = objs(it.get("others"))
                .map(|o| {
                    let mark = match o.get("same") {
                        Some(Json::Bool(true)) => "같음",
                        Some(Json::Bool(false)) => "다름",
                        _ => "짝 없음",
                    };
                    let thk = o.get("thk").filter(|t| t.is_object()).map(|t| format!("THK {} {}", txt(t.get("symbol")), num3(t.get("value"))));
                    let iko = o.get("iko").filter(|k| k.is_object()).map(|k| {
                        let syms: Vec<String> = arr(k.get("symbols")).iter().map(|s| format!("{} {}", txt(Some(s)), num3(s.as_str().and_then(|n| k.get("values").and_then(|v| v.get(n)))))).collect();
                        format!("IKO {}", syms.join(" · "))
                    });
                    format!("{} {} ({})", txt(o.get("name")), mark, thk.into_iter().chain(iko).collect::<Vec<_>>().join(" / "))
                })
                .collect();
            let (verdict, line) = match it.get("result").filter(|r| r.is_object()) {
                Some(r) => (Some(txt(r.get("verdict_label"))).filter(|l| !l.is_empty()).unwrap_or_else(|| txt(r.get("verdict"))), txt(r.get("headline"))),
                None => (String::new(), format!("계산 못 함: {}", txt(it.get("error")))),
            };
            let aliases: Vec<String> = arr(it.get("aliases")).iter().map(|a| txt(Some(a))).filter(|a| !a.is_empty()).collect();
            let model = if aliases.is_empty() { txt(it.get("model")) } else { format!("{} ({})", txt(it.get("model")), aliases.join(", ")) };
            vec![model, dims.join(" · "), others.join(" · "), verdict, line]
        })
        .collect();
    out.extend(grid_of(["형번", "같은 치수", "그 밖 치수", "판정", "같은 조건 계산"].map(String::from).to_vec(), rows).map(Item::Table));
    // 형번마다: 대표 항목 표 + 주의 + 이 형번에만 해당하는 해석 메모(절 전체에 같은 글은 위·아래에 이미 있다).
    for it in &found {
        let Some(r) = it.get("result").filter(|r| r.is_object()) else { continue };
        push(&mut out, vec![bold(&format!("{} 같은 조건 계산", txt(it.get("model"))))]);
        out.extend(items_table(&main_items(r, hide), false).map(Item::Table));
        let lines: Vec<String> = arr(r.get("cautions"))
            .iter()
            .chain(arr(r.get("notes")).iter().filter(|n| (!hide || n.as_str().is_some_and(is_warning_note)) && !notes.iter().any(|t| Some(t.as_str()) == n.as_str())))
            .map(|t| t.as_str().map_or_else(|| t.to_string(), str::to_owned))
            .collect();
        push(&mut out, if lines.is_empty() { Vec::new() } else { vec![bullets(lines)] });
    }
    push(&mut out, if ai.is_empty() || hide { Vec::new() } else { vec![bullets(ai)] });
    out
}

/// 후보 목록(R0741 결함 찾기 8, 화면 `drawCandidateList`): 인쇄·내보내기는 화면과 달리 전부 싣는다. 머리(넣은 조건 수·계열 좁힘·가정한 칸·모자란 조건) + 형번 표(판정·여유·사유).
/// 입력 키는 도구 정의의 한글 이름으로(결함 찾기 10). 정렬·여유 계산은 엔진 몫 — 엔진이 정렬한 순서 그대로 옮긴다.
fn cand_blocks(report: &Json, pins: &[(String, String)]) -> Vec<Item> {
    let hide = hidden(report);
    let mut out = Vec::new();
    if let Some(why) = report.get("cand_list_error").and_then(Json::as_str) {
        push(&mut out, vec![para(&format!("후보 목록을 구하지 못했습니다: {why}"))]);
    }
    let Some(c) = report.get("cand_list").filter(|c| c.is_object()) else { return out };
    let rows: Vec<&Json> = objs(c.get("rows")).collect();
    let info = c.get("partial").filter(|p| p.is_object());
    let names = |v: Option<&Json>| arr(v).iter().map(|k| label_text(&txt(Some(k)), pins)).collect::<Vec<_>>().join(", ");
    let mut head = vec![bold(&format!("후보 목록 · {}개", rows.len()))];
    let given = info.map_or(0, |i| arr(i.get("given")).len());
    head.push(para(&format!("넣은 조건 {given}칸 · 여유(1/사용률)가 작은 순 — 1 에 가까울수록 딱 맞고, 넣지 않은 조건은 판정하지 않습니다")));
    if let Some(series) = info.map(|i| txt(i.get("series"))).filter(|s| !s.is_empty()) {
        head.push(para(&format!("계열 {series} 만")));
    }
    if let Some(i) = info {
        let assumed: Vec<String> = objs(i.get("assumed")).map(|a| assumed_text(a, pins)).collect();
        if !assumed.is_empty() && !hide {
            head.push(para(&format!("가정: {} — 안 넣은 칸을 이 값으로 채워 계산했고, 그 값에 기대는 판정은 '일부만 판정' 입니다", assumed.join(" · "))));
        }
        let missing = i.get("missing");
        let load = names(missing.and_then(|m| m.get("load")));
        let life = names(missing.and_then(|m| m.get("life")));
        if !load.is_empty() {
            head.push(para(&format!("하중 조건이 모자라 판정 못 함: {load}")));
        } else if !life.is_empty() {
            head.push(para(&format!("수명 조건이 모자라 수명 항목은 판정 못 함: {life}")));
        }
    }
    push(&mut out, head);
    let body = rows
        .iter()
        .map(|r| {
            let verdict = Some(txt(r.get("verdict_label"))).filter(|l| !l.is_empty()).unwrap_or_else(|| txt(r.get("verdict")));
            let margin = r.get("margin").and_then(Json::as_f64).filter(|m| m.is_finite()).map_or_else(String::new, |m| format!("{m:.2}"));
            let why = match r.get("error").filter(|e| e.is_object()) {
                Some(e) => Some(txt(e.get("message"))).filter(|m| !m.is_empty()).unwrap_or_else(|| "계산 거절".into()),
                None if !arr(r.get("missing")).is_empty() => format!("판정 못 함: {}", names(r.get("missing"))),
                None => String::new(),
            };
            vec![txt(r.get("model")), verdict, margin, why]
        })
        .collect();
    out.extend(grid_of(["형번", "판정", "여유", "사유"].map(String::from).to_vec(), body).map(Item::Table));
    out
}

/// 영역 아래 주의 목록(화면 `drawNotes`): 묵은 값 경고·대기·주의·메모. `notes_too` 가 거짓이면 메모는 뺀다(카드 응답의 notes 는 요약이라 카드에 이미 있다).
fn notes(out: &SelectorOut, notes_too: bool) -> Option<Block> {
    let mut lines = Vec::new();
    if out.validity == Validity::Stale {
        lines.push(STALE_WARNING.to_owned());
    }
    // 보고 notes 는 사유 글과 경고·판정 글이 섞여 있다 — 설명 숨김이면 경고·판정 글만 남긴다. 대기·주의는 그대로.
    let text = |t: &Json| t.as_str().map_or_else(|| t.to_string(), str::to_owned);
    for key in ["pending", "cautions"] {
        lines.extend(arr(out.report.get(key)).iter().map(text));
    }
    if notes_too {
        if hidden(&out.report) {
            lines.extend(warning_notes(out.report.get("notes")).map(text));
        } else {
            lines.extend(arr(out.report.get("notes")).iter().map(text));
        }
    }
    (!lines.is_empty()).then(|| bullets(lines))
}

/// 도구 목록에서 이름(`title`, 만든 곳 `maker` 가 이름에 없으면 덧붙임)과 핀 이름표.
fn tool_text(tools: &[Json], id: &str) -> (String, Vec<(String, String)>) {
    let Some(t) = tools.iter().find(|t| t.get("id").and_then(Json::as_str) == Some(id)) else { return (id.to_owned(), Vec::new()) };
    let (title, maker) = (txt(t.get("title")), txt(t.get("maker")));
    let name = match (title.is_empty(), maker.is_empty() || title.contains(&maker)) {
        (true, _) => id.to_owned(),
        (false, true) => title,
        (false, false) => format!("{title} ({maker})"),
    };
    let mut pins: Vec<(String, String)> = objs(t.get("inputs")).map(|i| (txt(i.get("key")), txt(i.get("label")))).filter(|(_, l)| !l.is_empty()).collect();
    // 선택지 값의 이름표(`키=값` → 이름표)도 같은 표에 둔다 — 가정 줄의 값을 한글로 쓴다(R0741 2회차 6).
    for input in objs(t.get("inputs")) {
        let key = txt(input.get("key"));
        for option in objs(input.get("options")) {
            let (value, label) = (option.get("value"), txt(option.get("label")));
            let value = match value {
                Some(Json::Bool(b)) => b.to_string(),
                Some(v) if v.is_number() => num3(Some(v)),
                v => txt(v),
            };
            if !key.is_empty() && !label.is_empty() && !value.is_empty() {
                pins.push((format!("{key}={value}"), label));
            }
        }
    }
    (name, pins)
}

/// 결론(화면 `drawConclusion`): 대표 항목 `big_number` 와 항목 판정 개수. 엔진이 준 것만 옮긴다.
fn conclusion(report: &Json) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(big) = report.get("big_number").filter(|b| b.is_object()) {
        let text = txt(big.get("text"));
        if !text.is_empty() {
            let (label, limit) = (txt(big.get("label")), txt(big.get("limit_text")));
            let mut line = if label.is_empty() { text } else { format!("{label}: {text}") };
            if !limit.is_empty() {
                line.push_str(&format!(" (허용 {limit})"));
            }
            if let Some(r) = big.get("ratio").and_then(Json::as_f64).filter(|r| r.is_finite()) {
                line.push_str(&format!(" · 사용률 {r:.2}"));
            }
            lines.push(line);
        }
    }
    let mut tally: Vec<(String, usize)> = Vec::new();
    for i in objs(report.get("items")) {
        let status = txt(i.get("status"));
        if !["pass", "fail", "pending"].contains(&status.as_str()) {
            continue;
        }
        let label = Some(txt(i.get("status_label"))).filter(|l| !l.is_empty()).unwrap_or_else(|| status_text(&status).to_owned());
        match tally.iter_mut().find(|(l, _)| *l == label) {
            Some(t) => t.1 += 1,
            None => tally.push((label, 1)),
        }
    }
    if !tally.is_empty() {
        lines.push(format!("항목 판정: {}", tally.iter().map(|(l, n)| format!("{l} {n}")).collect::<Vec<_>>().join(" · ")));
    }
    lines
}

/// 영역이 저장해 둔 엔진·카탈로그 판(`pins`) — 어느 판으로 계산했는지의 증빙. 없으면 None.
fn pins_line(spec: &SelectorSpec) -> Option<Block> {
    let p = spec.pins.as_ref()?;
    let sha: String = p.catalog_sha256.chars().take(12).collect();
    Some(para(&format!("계산 판: 엔진 {} · 카탈로그 sha256 {sha}", p.selector_version)))
}

/// 셀렉터 영역 하나를 항목으로 옮긴다. `headline` 은 화면 결과 글, `tools` 는 엔진 도구 목록, `depth` 는 영역이 든 구역의 제목 단계.
/// 작업대(`workbench`)를 쓴 영역은 띠 바로 아래에 증빙(조건·검토·후보 수·고른 형번)이 들고, 비교표(`used`)는 항목 표 뒤로 간다(인쇄 순서, `workbench.rs`). 쓰지 않은 영역은 출력이 그대로다.
/// 도구 검증 상태가 '검증 완료' 가 아니면 그 글(화면 `drawBand` 의 상태 칩) — 판 문서의 띠가 같이 옮긴다.
fn tool_status(tools: &[Json], id: &str) -> Option<String> {
    let status = tools.iter().find(|t| t.get("id").and_then(Json::as_str) == Some(id)).map(|t| txt(t.get("status")))?;
    (!status.is_empty() && status != "검증 완료").then_some(status)
}

/// 입력 줄들: "입력" + 핀 이름표(`라벨 (핀)`)와 쓴 글. 입력이 없으면 빈 목록.
fn input_blocks(spec: &SelectorSpec, pin_labels: &[(String, String)]) -> Vec<Block> {
    if spec.inputs.is_empty() {
        return Vec::new();
    }
    let label = |pin: &str| pin_labels.iter().find(|(k, _)| k == pin).map_or_else(|| pin.to_owned(), |(_, l)| format!("{l} ({pin})"));
    vec![para("입력"), bullets(spec.inputs.iter().map(|(pin, text)| format!("{}: {text}", label(pin))).collect())]
}

/// 계산이 오류로 끝난 영역의 결과(`Value::Error`): 화면이 '오류' 칩과 그 글(`result.error`)을 보이는 것을 내보내기도 보이려고, 오류 글만 든 보고를 만든다. 판 문서의 내보내기·인쇄만 쓴다(결함 찾기 2회차 4).
pub fn error_out(message: &str) -> SelectorOut {
    SelectorOut { validity: Validity::Complete, verdict_label: None, report: serde_json::json!({ "ok": false, "error": message, "calc_error": true }) }
}

/// `error_out` 이 만든 오류만 든 보고인가.
pub(super) fn is_error_out(out: &SelectorOut) -> bool {
    out.report.get("calc_error") == Some(&Json::Bool(true))
}

pub(super) fn region(spec: &SelectorSpec, out: &SelectorOut, headline: Option<&str>, tools: &[Json], depth: u8, board: Option<&Ctx>, full: bool, items: &mut Vec<Item>) {
    let report = &out.report;
    let unsure = validity_text(out.validity);
    let (tool, pin_labels) = tool_text(tools, &spec.tool_id);
    let proof = workbench::evidence(spec, tools, Some(report), full);
    let error = if is_error_out(out) { txt(report.get("error")) } else { String::new() };
    match report.get("card").filter(|c| c.is_object()) {
        Some(c) => {
            // 판 문서: 카드 앞에 띠(도구 이름 · 판정) · 한 줄 요약 · 입력 — 화면 머리띠와 입력 칸이 보이는 것(결함 찾기 2회차 2). 묵은 값·미완료는 카드 안에서 밝힌다.
            if full {
                let mut band = vec![tool];
                band.extend(out.verdict_label.clone().filter(|l| !l.is_empty()));
                band.extend(tool_status(tools, &spec.tool_id));
                let mut head = vec![bold(&band.join(" · "))];
                head.extend(headline.filter(|h| !h.is_empty()).map(para));
                head.extend(input_blocks(spec, &pin_labels));
                push(items, head);
            }
            items.extend(proof);
            card(c, report, depth.saturating_add(1), unsure, spec, board, full, items);
            push(items, notes(out, false).into_iter().chain(pins_line(spec)).collect());
        }
        None => {
            // 띠(도구 이름 · 판정 · 상태) → [작업대 증빙] → 한 줄 요약 → 입력 → 결론 → 항목 표 → 쓴 값(작업대 영역만 표 뒤) → 주의.
            let mut band = vec![tool];
            band.extend(out.verdict_label.clone().filter(|l| !l.is_empty()));
            band.extend(unsure.map(str::to_owned));
            if !error.is_empty() {
                band.push("오류".to_owned()); // 화면 `drawBand` 의 오류 칩
            }
            if full {
                band.extend(tool_status(tools, &spec.tool_id));
            }
            let mut head = vec![bold(&band.join(" · "))];
            let used_last = !proof.is_empty();
            if used_last {
                push(items, std::mem::take(&mut head));
                items.extend(proof);
            }
            head.extend(reason_line(spec));
            head.extend(headline.filter(|h| !h.is_empty()).map(para));
            if !error.is_empty() {
                head.push(para(&error));
            }
            head.extend(input_blocks(spec, &pin_labels));
            let concl = conclusion(report);
            if !concl.is_empty() {
                head.push(para("결론"));
                head.push(bullets(concl));
            }
            push(items, head);
            if !used_last {
                used_block(spec, board, tools, None, items);
            }
            items.extend(items_table(report, full).map(Item::Table));
            if used_last {
                used_block(spec, board, tools, None, items);
            }
            push(items, notes(out, true).into_iter().chain(pins_line(spec)).collect());
            items.extend(compat_blocks(report));
            items.extend(cand_blocks(report, &pin_labels));
        }
    }
}

/// 계산 결과가 없는 영역(팩 없음·신뢰 안 한 문서·계산 끔)도 문서에 저장된 선정 이유·쓴 줄은 옮긴다. 옮길 것이 없으면 false(호출자가 '옮기지 못함' 한 줄을 낸다).
pub(super) fn without_result(spec: &SelectorSpec, tools: &[Json], board: Option<&Ctx>, full: bool, items: &mut Vec<Item>) -> bool {
    let used = distinct_used(spec);
    let reason = reason_line(spec);
    let proof = workbench::evidence(spec, tools, None, full);
    let chosen = board.is_some_and(|b| b.info.kind == "parts" && !b.chosen.is_empty());
    if used.is_empty() && reason.is_none() && proof.is_empty() && !chosen {
        return false;
    }
    let (tool, pin_labels) = tool_text(tools, &spec.tool_id);
    let mut head = vec![bold(&tool), para(NO_RESULT)];
    let inputs = if full { input_blocks(spec, &pin_labels) } else { Vec::new() }; // 결과가 없어도 입력은 화면에 보인다(판 문서)
    if proof.is_empty() {
        head.extend(reason);
        head.extend(inputs);
        push(items, head);
    } else {
        push(items, head);
        items.extend(proof);
        push(items, reason.into_iter().chain(inputs).collect());
    }
    used_block(spec, board, tools, None, items);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 경고 규칙(R0749 결함 찾기 1회차 1): 선정기 `rust/pack-*` notes 문장 훑은 값(`tests/fixtures/pack_notes_survey.json`)에서
    /// 경고·판정 글은 모두 남고 사유 글은 모두 빠진다. 화면 `selectorview.js` 의 `isWarnNote` 와 같은 낱말 목록인지는 `explain_toggle.test.js` 가 맞대어 본다.
    #[test]
    fn warning_rule_keeps_every_surveyed_warning_and_hides_every_surveyed_reason() {
        let survey: Json = serde_json::from_str(include_str!("../../tests/fixtures/pack_notes_survey.json")).expect("훑은 문장 파일");
        let list = |k: &str| -> Vec<String> { arr(survey.get(k)).iter().map(|t| txt(Some(t))).collect() };
        let (warn, reason) = (list("warn"), list("reason"));
        assert!(warn.len() > 100 && reason.len() > 100, "훑은 문장이 들어 있다: {} / {}", warn.len(), reason.len());
        let missed: Vec<&String> = warn.iter().filter(|t| !is_warning_note(t)).collect();
        assert!(missed.is_empty(), "놓친 경고 글: {missed:?}");
        let wrong: Vec<&String> = reason.iter().filter(|t| is_warning_note(t)).collect();
        assert!(wrong.is_empty(), "경고로 잘못 남는 사유 글: {wrong:?}");
        assert!(!is_warning_note("판정 안 함: 허용 하중 [AI 제안]"), "[AI 제안] 해석 글은 늘 숨긴다");
    }
}
