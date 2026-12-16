//! BOM 검사 판정 — 원본 `bomcheck/core.py`(글자 정리·지시선 해석·짝짓기·판정표).
//!
//! 규칙 [사용자 2026-11-09]
//! - 도면 쪽은 '검사영역' 레이어의 닫힌 폴리선 안 글자만 읽는다. 없으면 검사영역 없음으로 멈춘다.
//! - 지시선 수량은 '/nEA', 없으면 1. 같은 부품 지시선이 여러 곳이면 더한다.
//! - 가공품은 괄호 안(또는 앞말, 수량 앞 글자 통째) 품번으로, 구매품은 종류(규칙 파일 표)+규격으로 ERP 행과 짝짓는다.
//!   한 지시선이 품번과 종류+규격으로 서로 다른 ERP 행에 걸리면 둘 다에 센다.
//! - 판정은 여기 [`table`] 한 곳에서 정하고 화면·엑셀이 같이 쓴다(2026-11-11 검토 7).
//!
//! 원본과 다른 점: 파이썬 `re` 의 앞·뒤 확인(`(?<![\w.])`·`(?=\s|$)`)은 `regex` 크레이트에 없어 `_QTY2` 는 손으로 짰다([`qty2_find`]).
//! 글자 높이·상자는 cadbridge 가 주므로 옛 ezdxf 읽기(`_text_items`·`_txt`·`read_dwg_texts`, reader="ezdxf")는 옮기지 않았다 —
//! 원본도 배포판에는 넣지 않고 대조·시험 전용이다.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use super::erp::{ErpInfo, ErpRow};
use super::rules::Rules;

// ---------- 글자 정리 ----------
static RE_PHI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)%%C|Ø|ø|Φ|φ|파이").expect("정규식"));
static RE_DASH: LazyLock<Regex> = LazyLock::new(|| Regex::new("[‐‑‒–—―−﹣]").expect("정규식")); // 여러 대시 → '-' (2026-11-11 검토 9)

/// 파이썬 `str.isspace()`·`\s`(유니코드) 와 같은 공백 — Rust 의 `is_whitespace` 에 \x1c-\x1f 를 더한다.
pub(crate) fn py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// 비교용: 전각→반각(NFKC), 대시·'×' 통일, 공백 없앰, 대문자, 지름 기호 통일. 원본 `norm`.
pub fn norm(t: &str) -> String {
    let nfkc: String = t.nfkc().collect();
    let t = RE_DASH.replace_all(&nfkc, "-").replace('×', "X");
    let t: String = t.chars().filter(|c| !py_space(*c)).collect();
    RE_PHI.replace_all(&t, "Φ").to_uppercase()
}

/// 도면 규격이 ERP 규격과 같은가. ERP 는 'M3X8(SCM3(NI))' 처럼 뒤에 재질이 붙고, 도면은 'M2x6' 이 ERP 'M2X6X3' 의 앞부분일 수 있다 →
/// 'X' 로 나눈 마디가 앞에서부터 같으면 맞음. 도면 'M3x15/SUS' 의 '/' 뒤 재질은 ERP 규격 괄호부터 끝까지 안에 있어야 맞음
/// [사용자 2026-11-11]. '*' 는 'x' 와 같다('M2.5*5(NI)' ↔ 'M2.5x5') [사용자 2026-11-11]. 원본 `spec_match`.
pub fn spec_match(drw: &str, erp: &str) -> bool {
    let d = norm(drw).replace('*', "X");
    let e = norm(erp).replace('*', "X");
    if d.is_empty() || e.is_empty() {
        return false;
    }
    if d == e {
        return true;
    }
    let core = e.split('(').next().unwrap_or("");
    let (d, mat) = match d.split_once('/') {
        Some((a, b)) => (a, b),
        None => (d.as_str(), ""),
    };
    if !mat.is_empty() && !e[core.len()..].contains(mat) {
        return false;
    }
    if d == core {
        return true;
    }
    let dt: Vec<&str> = d.split('X').collect();
    let et: Vec<&str> = core.split('X').collect();
    dt.len() >= 2 && et.len() >= dt.len() && et[..dt.len()] == dt[..]
}

static RE_PNLIKE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Z0-9]+(?:-[A-Z0-9()]+)+$").expect("정규식"));

/// 품번처럼 생긴 말(영문·숫자를 '-' 로 이은 것, 숫자 포함, 8자 이상). 원본 `pn_like`.
pub fn pn_like(t: &str) -> bool {
    let n = norm(t);
    n.chars().count() >= 8 && RE_PNLIKE.is_match(&n) && n.chars().any(|c| c.is_ascii_digit())
}

// ---------- 도면 글자 ----------
/// 도면 글자 하나. 원본 `Txt`. 상자 = x0, y0, x1, y1(글자 상자 가운데가 x·y).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Txt {
    pub text: String,
    pub x: f64,
    pub y: f64,
    /// 글자 높이
    pub h: f64,
    #[serde(rename = "box")]
    pub boxed: [f64; 4],
}

impl Txt {
    pub fn new(text: &str, x: f64, y: f64, h: f64, boxed: [f64; 4]) -> Txt {
        Txt { text: text.to_string(), x, y, h, boxed }
    }
}

/// 검사영역 후보 폴리선(원본은 (레이어, 닫힘, 꼭짓점) 세 짝).
#[derive(Debug, Clone, PartialEq)]
pub struct Polyline {
    pub layer: String,
    pub closed: bool,
    pub vertices: Vec<(f64, f64)>,
}

/// 점이 다각형 안인가(짝수-홀수 규칙). 원본 `_inside`.
pub fn inside(pt: (f64, f64), poly: &[(f64, f64)]) -> bool {
    let (x, y) = pt;
    let n = poly.len();
    let mut c = false;
    for i in 0..n {
        let (x1, y1) = poly[i];
        let (x2, y2) = poly[(i + 1) % n];
        if (y1 > y) != (y2 > y) && x < (x2 - x1) * (y - y1) / (y2 - y1) + x1 {
            c = !c;
        }
    }
    c
}

/// 도면 읽기 결과 — 검사영역 안 글자, 검사영역 개수, 경고 문구.
pub type DrawingTexts = (Vec<Txt>, usize, Vec<String>);

/// 공통 검사영역 판정. 원본 `_inspection_texts`.
pub fn inspection_texts(items: Vec<Txt>, polylines: &[Polyline], layer: &str) -> DrawingTexts {
    let (mut areas, mut opened): (Vec<&Vec<(f64, f64)>>, usize) = (Vec::new(), 0);
    let want = norm(layer);
    for p in polylines {
        if norm(&p.layer) != want {
            continue;
        }
        if !p.closed {
            opened += 1;
            continue;
        }
        if p.vertices.len() >= 3 {
            areas.push(&p.vertices);
        }
    }
    let mut warns = Vec::new();
    if opened > 0 {
        // 말없이 빠지지 않게 알림(2026-11-11 검토 12)
        warns.push(format!("'{layer}' 레이어에 닫히지 않은 폴리선 {opened}개는 검사영역으로 쓰지 않았습니다. 닫아(CLOSE) 저장하세요."));
    }
    let texts: Vec<Txt> = items.into_iter().filter(|t| !t.text.is_empty() && areas.iter().any(|a| inside((t.x, t.y), a))).collect();
    if !areas.is_empty() && texts.is_empty() {
        warns.push("검사영역 안에 읽은 글자가 없습니다. 검사영역이 도면을 덮는지 확인하세요.".to_string());
    }
    (texts, areas.len(), warns)
}

static RE_PIECE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:/\s*\d+\s*EA|\d+\s*EA|[xX×]\s*\d+)\n?$").expect("정규식")); // 수량만 있는 조각
/// 수량 조각을 붙일 최대 거리 = 글자 높이 × 이 값 [사용자 2026-11-12] (2026-11-11 검토 3)
pub const PIECE_GAP: f64 = 2.0;

fn is_piece(t: &str) -> bool {
    // 파이썬 `$` 는 끝의 줄바꿈 하나 앞에서도 맞는다 — 식 끝의 `\n?$` 가 그 뜻
    RE_PIECE.is_match(t)
}

fn gap(a: &Txt, b: &Txt) -> f64 {
    let dx = 0f64.max(a.boxed[0] - b.boxed[2]).max(b.boxed[0] - a.boxed[2]);
    let dy = 0f64.max(a.boxed[1] - b.boxed[3]).max(b.boxed[1] - a.boxed[3]);
    dx.hypot(dy)
}

/// 수량만 있는 글자 조각('/2EA')을 상자 사이 거리가 가장 가까운 다른 글자 뒤에 붙인다. 짝이 없으면 그 조각 글자를 돌려준다(경고용).
/// 원본 `join_pieces`.
pub fn join_pieces(texts: Vec<Txt>) -> (Vec<Txt>, Vec<String>) {
    let (pieces, mut rest): (Vec<Txt>, Vec<Txt>) = texts.into_iter().partition(|t| is_piece(&t.text));
    let mut lone = Vec::new();
    for p in &pieces {
        // min(..., key=gap): 같으면 앞의 것
        let mut best: Option<(usize, f64)> = None;
        for (i, t) in rest.iter().enumerate() {
            let g = gap(p, t);
            if best.is_none_or(|(_, bg)| g < bg) {
                best = Some((i, g));
            }
        }
        match best {
            Some((i, g)) if g <= PIECE_GAP * p.h.max(rest[i].h) => {
                rest[i].text.push(' ');
                rest[i].text.push_str(&p.text);
            }
            _ => lone.push(p.text.clone()),
        }
    }
    (rest, lone)
}

// ---------- 지시선 해석 ----------
/// 지시선 하나. 원본 `Callout`. `hits` = (ERP 목록 위치, 짝 방법) — 순번은 겹칠 수 있어 위치로.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Callout {
    pub text: String,
    pub qty: i64,
    pub head: String,
    pub parens: Vec<String>,
    pub x: f64,
    pub y: f64,
    pub hits: Vec<(usize, String)>,
    /// 경고 줄로 보일 문구
    pub warn: String,
}

/// 앞말과 바깥 괄호 안 말들. 닫는 괄호가 빠진 것('(XABC…-03')도 끝까지 읽는다. 원본 `_parens`.
pub fn parens(t: &str) -> (String, Vec<String>) {
    let (mut head, mut groups, mut depth, mut buf) = (String::new(), Vec::<String>::new(), 0usize, String::new());
    for ch in t.chars() {
        if ch == '(' {
            if depth > 0 {
                buf.push(ch);
            }
            depth += 1;
        } else if ch == ')' && depth > 0 {
            depth -= 1;
            if depth > 0 {
                buf.push(ch);
            } else {
                groups.push(py_strip(&buf).to_string());
                buf.clear();
            }
        } else if depth > 0 {
            buf.push(ch);
        } else if groups.is_empty() {
            head.push(ch);
        }
    }
    if depth > 0 && !buf.is_empty() {
        groups.push(py_strip(&buf).to_string());
    }
    (py_strip(&head).to_string(), groups)
}

/// 파이썬 `str.strip()` — 양끝 공백(유니코드) 제거.
pub(crate) fn py_strip(s: &str) -> &str {
    s.trim_matches(py_space)
}

static RE_QTY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)/\s*(\d+)\s*EA").expect("정규식"));
// 수량처럼 보이는 글자
static RE_QTYISH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\d\s*(?:EA|PCS|SET|개)|/\s*EA|EA\s*\d").expect("정규식"));
static RE_QTY2_A: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(\d+)\s*EA").expect("정규식"));
static RE_QTY2_B: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|\s)[xX×](\d+)").expect("정규식"));
static RE_OUTSIDE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\([^()]*(?:\([^()]*\)[^()]*)*\)?").expect("정규식"));

/// `_QTY2` 한 번 맞은 자리 — 글자 안 바이트 위치와 수량 글자.
#[derive(Debug, Clone, PartialEq)]
pub struct Qty2 {
    pub start: usize,
    pub end: usize,
    pub num: String,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// 그 밖의 수량 표기: '2EA'·'2 EA'·' x2'·' ×2'(괄호 밖에서만, 규격 'M3x8'·'M3 x 8' 과 헷갈리지 않게 x 앞 공백·뒤 붙임) (2026-11-11 검토 5).
/// '(2)' 는 품번 끝 '(1)' 과 겹쳐 수량으로 읽지 않는다.
/// 원본 식 `(?<![\w.])(\d+)\s*EA\b|(?:^|\s)[xX×](\d+)(?=\s|$)` 를 앞·뒤 확인 없이 풀어 쓴 것 — `from` 바이트 위치부터 가장 왼쪽 맞은 자리.
pub fn qty2_find(s: &str, from: usize) -> Option<Qty2> {
    let first_a = {
        let mut pos = from;
        loop {
            let Some(m) = RE_QTY2_A.captures_at(s, pos) else { break None };
            let all = m.get(0)?;
            let prev_ok = s[..all.start()].chars().next_back().is_none_or(|c| !(is_word(c) || c == '.'));
            let after_ok = s[all.end()..].chars().next().is_none_or(|c| !is_word(c)); // `\b`
            if prev_ok && after_ok {
                break Some(Qty2 { start: all.start(), end: all.end(), num: m[1].to_string() });
            }
            pos = all.start() + s[all.start()..].chars().next().map_or(1, char::len_utf8);
            if pos > s.len() {
                break None;
            }
        }
    };
    let first_b = {
        let mut pos = from;
        loop {
            let Some(m) = RE_QTY2_B.captures_at(s, pos) else { break None };
            let all = m.get(0)?;
            let after_ok = s[all.end()..].chars().next().is_none_or(py_space); // `(?=\s|$)`
            if after_ok {
                break Some(Qty2 { start: all.start(), end: all.end(), num: m[1].to_string() });
            }
            pos = all.start() + s[all.start()..].chars().next().map_or(1, char::len_utf8);
            if pos > s.len() {
                break None;
            }
        }
    };
    match (first_a, first_b) {
        (Some(a), Some(b)) => Some(if a.start <= b.start { a } else { b }),
        (a, b) => a.or(b),
    }
}

/// `_QTY2.sub(repl, s)` — 겹치지 않게 앞에서부터 모두 바꾼다.
pub fn qty2_sub(s: &str, repl: &str) -> String {
    let (mut out, mut pos) = (String::new(), 0usize);
    while let Some(m) = qty2_find(s, pos) {
        out.push_str(&s[pos..m.start]);
        out.push_str(repl);
        pos = m.end;
        if pos >= s.len() {
            break;
        }
    }
    out.push_str(&s[pos..]);
    out
}

fn parse_qty(num: &str) -> i64 {
    num.parse::<i64>().unwrap_or(i64::MAX) // shortcut: 18자리가 넘는 수량은 i64 끝값으로(파이썬은 무제한), 실제 도면에 없음
}

/// 지시선 글자 하나를 해석한다. 원본 `parse`.
pub fn parse(text: &str, x: f64, y: f64) -> Callout {
    let t: String = text.nfkc().collect();
    let (head, groups) = parens(&t);
    let outside = RE_OUTSIDE.replace_all(&t, " ").into_owned(); // 괄호 안(겹괄호·안 닫힌 것 포함) 뺀 글
    let m = RE_QTY.captures(&t);
    let m2 = if m.is_some() { None } else { qty2_find(&outside, 0) };
    let qty = match (&m, &m2) {
        (Some(m), _) => parse_qty(&m[1]),
        (None, Some(m2)) => parse_qty(&m2.num),
        _ => 1,
    };
    let head = RE_QTY.replace_all(&head, "").into_owned();
    let head = qty2_sub(&head, " ");
    let head = head.trim_matches(|c| c == ' ' || c == '/').to_string();
    let mut c = Callout { text: text.to_string(), qty, head, parens: groups, x, y, hits: vec![], warn: String::new() };
    if m.is_none() && m2.is_none() && RE_QTYISH.is_match(&outside) {
        c.warn = "수량처럼 보이는 글자를 읽지 못해 1개로 셈".to_string();
    }
    c
}

/// 짝 방법: 지시선 품번 + 끝 괄호 하나 = ERP 품번
pub const TAIL: &str = "품번 꼬리";

/// 같은 품번 줄을 하나로 묶는 열쇠. 품번이 빈 줄은 줄마다 따로. 원본 `group_key`.
pub fn group_key(erp: &[ErpRow], i: usize) -> String {
    let n = norm(&erp[i].pn);
    if n.is_empty() { format!("#{i}") } else { n }
}

/// 앞말이 종류 말과 같거나, 구분자(공백·괄호·'/') 앞까지가 종류 말이면 (종류, 나머지). 앞글자만 같은 '모터브라켓' 은 '모터' 가 아니다
/// (2026-11-11 검토 10). 원본 `_kind`.
pub fn kind_of<'a>(head: &str, kinds: &'a [(String, Vec<String>)]) -> Option<(&'a str, String)> {
    for (k, _) in kinds {
        if norm(head) == norm(k) {
            return Some((k, String::new()));
        }
        for (i, ch) in head.char_indices() {
            if (py_space(ch) || ch == '(' || ch == '/') && norm(&head[..i]) == norm(k) {
                return Some((k, head[i..].to_string()));
            }
        }
    }
    None
}

/// 후보 줄이 한 품번이면 모두 짝짓고, 여러 품번이면 짝짓지 않고 모호 경고 [사용자 2026-11-12] (2026-11-11 검토 6).
fn add(c: &mut Callout, erp: &[ErpRow], rows: Vec<usize>, how: &str) {
    let rows: Vec<usize> = rows.into_iter().filter(|i| !c.hits.iter().any(|h| h.0 == *i)).collect();
    let mut keys: Vec<String> = rows.iter().map(|i| group_key(erp, *i)).collect();
    keys.sort();
    keys.dedup();
    if keys.len() == 1 {
        c.hits.extend(rows.into_iter().map(|i| (i, how.to_string())));
    } else if !rows.is_empty() {
        let nos: Vec<String> = rows.iter().map(|i| erp[*i].no.to_string()).collect();
        c.warn = format!("{how} 후보 {}줄(순서 {}) — 하나로 정하지 못함", rows.len(), nos.join(", "));
    }
}

/// 끝 괄호 꼬리 하나가 붙은 품번인가(`pre` + `\([^()]*\)` 전체 맞춤).
fn is_tail_of(pre: &str, pn_norm: &str) -> bool {
    pn_norm
        .strip_prefix(pre)
        .and_then(|r| r.strip_prefix('('))
        .and_then(|r| r.strip_suffix(')'))
        .is_some_and(|mid| !mid.contains(['(', ')']))
}

/// `c.hits` 를 채운다. 부품 지시선이면 true(짝이 없어도), 부품이 아닌 글자면 false. 원본 `match`.
pub fn match_callout(c: &mut Callout, erp: &[ErpRow], kinds: &[(String, Vec<String>)]) -> bool {
    // 수량 앞 글자 통째('PN(20)/2EA' 의 'PN(20)')도 품번 후보 — 괄호를 규격으로 떼지 않음 [사용자 2026-11-11]
    let t: String = c.text.nfkc().collect();
    let cut = RE_QTY.find(&t).map(|m| m.start()).or_else(|| qty2_find(&t, 0).map(|m| m.start));
    let pre = norm(&t[..cut.unwrap_or(t.len())]);
    let mut cands: Vec<String> = c.parens.iter().filter(|g| !g.is_empty()).cloned().collect();
    if !c.head.is_empty() {
        cands.push(c.head.clone());
    }
    if !pre.is_empty() {
        cands.push(pre.clone());
    }
    let mut by_pn: HashMap<String, Vec<usize>> = HashMap::new(); // 같은 품번이 여러 줄이면 모두(2026-11-11 검토 2)
    for (i, r) in erp.iter().enumerate() {
        let n = norm(&r.pn);
        if !n.is_empty() {
            by_pn.entry(n).or_default().push(i);
        }
    }
    for s in &cands {
        if let Some(rows) = by_pn.get(&norm(s)) {
            for &i in rows {
                if !c.hits.iter().any(|h| h.0 == i && h.1 == "품번") {
                    c.hits.push((i, "품번".to_string()));
                }
            }
        }
    }
    if c.hits.is_empty() && !pre.is_empty() {
        // ERP 품번에서 끝 괄호 꼬리 하나만 빠진 것('PN' ↔ 'PN(20)') [사용자 2026-11-11]
        let rows: Vec<usize> = erp.iter().enumerate().filter(|(_, r)| is_tail_of(&pre, &norm(&r.pn))).map(|(i, _)| i).collect();
        add(c, erp, rows, TAIL);
    }
    let kind = kind_of(&c.head, kinds);
    if let Some((kind_key, rest)) = &kind {
        let names: Vec<String> = kinds.iter().find(|(k, _)| k == kind_key).map(|(_, v)| v.iter().map(|n| norm(n)).collect()).unwrap_or_default();
        let mut specs: Vec<&str> = c.parens.iter().map(String::as_str).collect();
        specs.push(rest);
        let rows: Vec<usize> = erp
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                let nm = norm(&r.name);
                names.iter().any(|n| nm.starts_with(n.as_str())) && specs.iter().any(|s| spec_match(s, &r.spec))
            })
            .map(|(i, _)| i)
            .collect();
        add(c, erp, rows, "종류+규격");
    }
    if c.hits.is_empty() && kind.is_none() && !c.head.is_empty() {
        // 앞말 자체가 규격인 지시선('MR84ZZ/8EA', 'PM-R25 /2EA')만 규격으로 짝짓는다.
        // '육각렌치/4EA(M3x8)' 처럼 표에 없는 종류 말이 붙은 것은 괄호 규격만으로 짝짓지 않음 [사용자 2026-11-09 종류+규격]
        let rs: Vec<usize> = erp.iter().enumerate().filter(|(_, r)| spec_match(&c.head, &r.spec)).map(|(i, _)| i).collect();
        let mut keys: Vec<String> = rs.iter().map(|i| group_key(erp, *i)).collect();
        keys.sort();
        keys.dedup();
        if keys.len() == 1 {
            // ERP 에 그 규격이 한 품번일 때만
            c.hits.extend(rs.into_iter().map(|i| (i, "규격".to_string())));
        }
    }
    // 원본은 여기서 NFKC 전 글자(`c.text`)를 본다
    let has_qty = RE_QTY.is_match(&c.text) || qty2_find(&c.text, 0).is_some();
    !c.hits.is_empty() || has_qty || !c.warn.is_empty() || kind.is_some() || c.parens.iter().any(|g| pn_like(g))
}

/// 검사 결과. 원본 `Result`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckResult {
    pub dwg: String,
    pub erp: Vec<ErpRow>,
    pub info: ErpInfo,
    pub callouts: Vec<Callout>,
    pub areas: usize,
    /// '검사함' | '검사영역 없음'
    pub status: String,
    /// 도면 읽기 경고(줄마다 '경고' 판정으로 보임)
    pub warnings: Vec<String>,
    pub rules: Rules,
}

/// 도면 글자를 이미 읽은 뒤의 검사. 원본 `check` 의 뒤쪽 — 읽기(`read_drawing`)는 호출하는 쪽이 한다.
pub fn check_texts(dwg_name: &str, read: DrawingTexts, erp: &[ErpRow], info: &ErpInfo, rules: &Rules) -> CheckResult {
    let (texts, n, warns) = read;
    // 기존 순서: 변환 경고 → ERP 경고 → 검사영역 경고.
    let (conversion, others): (Vec<String>, Vec<String>) = warns.into_iter().partition(|w| w.starts_with("경고:"));
    let mut warns = conversion;
    warns.extend(info.warnings.iter().cloned());
    warns.extend(others);
    if n == 0 {
        return CheckResult { dwg: dwg_name.to_string(), erp: erp.to_vec(), info: info.clone(), callouts: vec![], areas: 0, status: "검사영역 없음".into(), warnings: warns, rules: rules.clone() };
    }
    let pairs = rules.kinds.iter().filter(|(_, names)| !names.is_empty()).count();
    if rules.base_missing {
        warns.push(format!("DrawBOM 의 기본 부품 종류 짝 파일(기본규칙.yaml)이 없어 규칙.yaml 의 '종류' 에 적은 짝 {pairs}개만 썼습니다. [규칙 폴더 열기]로 기본규칙.yaml 을 넣거나 빠진 짝을 규칙.yaml 에 적으세요"));
    } else if pairs == 0 {
        warns.push("부품 종류 짝이 없습니다. [규칙 폴더 열기]로 규칙.yaml 의 '종류' 에 적으세요".to_string());
    }
    let (texts, lone) = join_pieces(texts);
    warns.extend(lone.iter().map(|t| format!("짝 없는 수량 조각 '{t}' — 가까운 지시선 글자가 없음")));
    let mut calls = Vec::new();
    for t in &texts {
        let mut c = parse(&t.text, t.x, t.y);
        if match_callout(&mut c, erp, &rules.kinds) {
            calls.push(c);
        }
    }
    // 정렬 열쇠 (-y, x) — 안정 정렬
    calls.sort_by(|a, b| (-a.y).partial_cmp(&(-b.y)).unwrap_or(std::cmp::Ordering::Equal).then(a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal)));
    CheckResult { dwg: dwg_name.to_string(), erp: erp.to_vec(), info: info.clone(), callouts: calls, areas: n, status: "검사함".into(), warnings: warns, rules: rules.clone() }
}

/// 판정 이름과 걸림 여부. 화면·엑셀이 이것을 그대로 쓴다(2026-11-11 검토 7)
pub const VERDICTS: [&str; 7] = ["맞음", "수량 다름", "도면에 없음", "ERP 에 없음", "수량 읽기 실패", "경고", "비교 안 함"];
/// 걸림 수에 안 셈. 경고·ERP 0 인데 도면에 있음(수량 다름)은 걸림 [사용자 2026-11-12]
pub const OK: [&str; 2] = ["맞음", "비교 안 함"];

/// 한 품번의 판정. 원본 `verdict`.
pub fn verdict(erp_qty: Option<f64>, drw: f64, skip: bool) -> &'static str {
    if skip {
        return "비교 안 함";
    }
    match erp_qty {
        None => "수량 읽기 실패",
        Some(e) if drw == e => "맞음",
        Some(_) if drw == 0.0 => "도면에 없음",
        Some(_) => "수량 다름",
    }
}

/// 규칙 파일의 '비교 안 하는 분류·단위' 에 든 줄 [사용자 2026-11-11]. 원본 `_skipped`.
fn skipped(r: &ErpRow, rules: &Rules) -> bool {
    let kinds: Vec<String> = rules.skip_kinds.iter().map(|v| norm(v)).collect();
    let units: Vec<String> = rules.skip_units.iter().map(|v| norm(v)).collect();
    kinds.contains(&norm(&r.kind)) || units.contains(&norm(&r.unit))
}

/// 화면·엑셀용 비교 줄 하나. 원본 `table()` 의 dict.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub no: Option<i64>,
    pub pn: String,
    pub name: String,
    pub spec: String,
    pub erp: Option<f64>,
    pub drw: Option<i64>,
    pub verdict: String,
    pub note: String,
    pub bad: bool,
}

/// 화면·엑셀용 비교 줄. 품번별 한 줄(같은 품번 ERP 여러 줄은 수량을 합쳐 한 줄 [사용자 2026-11-12]) + 짝 없는 지시선 + 경고. 원본 `table`.
pub fn table(res: &CheckResult) -> Vec<Row> {
    let mut order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    for i in 0..res.erp.len() {
        let k = group_key(&res.erp, i);
        if !groups.contains_key(&k) {
            order.push(k.clone());
        }
        groups.entry(k).or_default().push(i);
    }
    let mut drw: HashMap<String, i64> = HashMap::new();
    for c in &res.callouts {
        // 한 지시선은 한 품번 묶음에 한 번만 센다
        let mut gs: Vec<String> = c.hits.iter().map(|(i, _)| group_key(&res.erp, *i)).collect();
        gs.sort();
        gs.dedup();
        for g in gs {
            let e = drw.entry(g).or_insert(0);
            *e = e.saturating_add(c.qty);
        }
    }
    let tails: Vec<String> = res.callouts.iter().flat_map(|c| c.hits.iter().filter(|(_, how)| how == TAIL).map(|(i, _)| group_key(&res.erp, *i))).collect();
    let dpn: Vec<String> = res
        .callouts
        .iter()
        .filter(|c| c.hits.is_empty())
        .flat_map(|c| c.parens.iter().cloned().chain(std::iter::once(c.head.clone())))
        .filter(|g| pn_like(g))
        .collect();
    let mut out: Vec<Row> = Vec::new();
    for g in &order {
        let rows: Vec<&ErpRow> = groups[g].iter().map(|i| &res.erp[*i]).collect();
        let r = rows[0];
        let d = drw.get(g).copied().unwrap_or(0);
        let e: Option<f64> = if rows.iter().any(|x| x.qty.is_none()) { None } else { Some(rows.iter().fold(0.0, |s, x| s + x.qty.unwrap_or(0.0))) };
        let v = verdict(e, d as f64, rows.iter().all(|x| skipped(x, &res.rules)));
        let mut notes: Vec<String> = Vec::new();
        if rows.len() > 1 {
            let nos: Vec<String> = rows.iter().map(|x| x.no.to_string()).collect();
            notes.push(format!("같은 품번 ERP {}줄(순서 {}) 수량 합침", rows.len(), nos.join(", ")));
        }
        let sim = if d == 0 { similar_pn(&r.pn, &dpn) } else { String::new() };
        if !sim.is_empty() {
            notes.push(format!("도면에 비슷한 품번 {sim}"));
        }
        if tails.contains(g) {
            notes.push(format!("품번 끝 괄호 꼬리 다름 {}", r.pn));
        }
        out.push(Row { no: Some(r.no), pn: r.pn.clone(), name: r.name.clone(), spec: r.spec.clone(), erp: e, drw: Some(d), verdict: v.to_string(), note: notes.join("; "), bad: false });
    }
    let epn: Vec<String> = res.erp.iter().map(|r| r.pn.clone()).collect();
    let mut lone: Vec<Row> = Vec::new(); // 짝 없는 지시선: 같은 글자는 한 줄로 더함
    let mut lone_idx: HashMap<String, usize> = HashMap::new();
    for c in &res.callouts {
        if !c.warn.is_empty() {
            out.push(Row { no: None, pn: String::new(), name: c.text.clone(), spec: String::new(), erp: None, drw: Some(c.qty), verdict: "경고".into(), note: c.warn.clone(), bad: false });
        }
        if c.hits.is_empty() && c.warn.is_empty() {
            let k = norm(&c.text);
            if let Some(&ix) = lone_idx.get(&k) {
                let d = lone[ix].drw.unwrap_or(0);
                lone[ix].drw = Some(d.saturating_add(c.qty));
                continue;
            }
            let sim = c.parens.iter().chain(std::iter::once(&c.head)).map(|g| similar_pn(g, &epn)).find(|s| !s.is_empty()).unwrap_or_default();
            lone_idx.insert(k, lone.len());
            lone.push(Row {
                no: None,
                pn: String::new(),
                name: c.text.clone(),
                spec: String::new(),
                erp: Some(0.0),
                drw: Some(c.qty),
                verdict: "ERP 에 없음".into(),
                note: if sim.is_empty() { String::new() } else { format!("ERP 에 비슷한 품번 {sim}") },
                bad: false,
            });
        }
    }
    let warns = res.warnings.iter().map(|w| Row { no: None, pn: String::new(), name: "(도면)".into(), spec: String::new(), erp: None, drw: None, verdict: "경고".into(), note: w.clone(), bad: false });
    let mut all: Vec<Row> = out.into_iter().chain(lone).chain(warns).collect();
    for t in &mut all {
        t.bad = !OK.contains(&t.verdict.as_str());
    }
    all
}

/// 'ABCD1234-M7-09(1)' 와 'ABCD1234-M7-09' 처럼 한쪽이 다른 쪽 앞부분인 품번. 원본 `similar_pn`.
pub fn similar_pn(pn: &str, others: &[String]) -> String {
    let a = norm(pn);
    for o in others {
        let b = norm(o);
        let shorter = a.chars().count().min(b.chars().count());
        if a != b && shorter >= 8 && (a.starts_with(&b) || b.starts_with(&a)) {
            return o.clone();
        }
    }
    String::new()
}
